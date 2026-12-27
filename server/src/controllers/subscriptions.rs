use braintrust_core::{
    OpenAiConnectStart, SubscriptionProvider, SubscriptionStatus, XaiDeviceStart,
};
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::crypto::CredentialCipher;
use crate::models::store;
use crate::oauth::{
    exchange_openai_code, new_state, openai_authorize_url, pkce_challenge, poll_xai_token,
    random_urlsafe, start_xai_device, PkcePending, TokenBundle, XaiPending, OPENAI_REDIRECT,
};

fn cipher(ctx: &AppContext) -> Result<CredentialCipher> {
    ctx.shared_store
        .get::<CredentialCipher>()
        .ok_or_else(|| Error::Message("cipher missing".into()))
}

#[debug_handler]
async fn list(State(ctx): State<AppContext>) -> Result<Response> {
    format::json(store::list_subscriptions(&ctx.db).await?)
}

#[debug_handler]
async fn openai_start(State(ctx): State<AppContext>) -> Result<Response> {
    if std::env::var("BRAINTRUST_MOCK_PROVIDERS").ok().as_deref() == Some("1") {
        store::upsert_subscription(
            &ctx.db,
            &cipher(&ctx)?,
            SubscriptionProvider::OpenAi,
            SubscriptionStatus::Connected,
            Some("mock-openai".into()),
            Some(r#"{"access_token":"mock"}"#.into()),
            None,
        )
        .await?;
        return format::json(OpenAiConnectStart {
            authorize_url: "https://auth.openai.com/mock".into(),
            redirect_uri: OPENAI_REDIRECT.into(),
        });
    }
    let cipher = cipher(&ctx)?;
    let host_id = store::host_id(&ctx.db).await?;
    let existing =
        store::subscription_tokens(&ctx.db, &cipher, SubscriptionProvider::OpenAi).await?;
    let saved_client = existing
        .as_ref()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .and_then(|v| {
            v.get("client_id")
                .and_then(|c| c.as_str())
                .map(str::to_string)
        });
    let first = saved_client.is_none();
    let client_id = saved_client.unwrap_or_else(|| "dynamic_agent_client".into());
    let verifier = random_urlsafe(32);
    let nonce = random_urlsafe(16);
    let state = new_state();
    let pending = PkcePending {
        verifier: verifier.clone(),
        nonce: nonce.clone(),
        redirect_uri: OPENAI_REDIRECT.into(),
        client_id: client_id.clone(),
        host_id: host_id.clone(),
    };
    store::save_oauth_pending(
        &ctx.db,
        &cipher,
        "openai",
        &state,
        &serde_json::to_string(&pending).unwrap_or_default(),
    )
    .await?;
    store::upsert_subscription(
        &ctx.db,
        &cipher,
        SubscriptionProvider::OpenAi,
        SubscriptionStatus::Pending,
        None,
        None,
        None,
    )
    .await?;
    format::json(OpenAiConnectStart {
        authorize_url: openai_authorize_url(
            &client_id,
            &host_id,
            &state,
            &nonce,
            &pkce_challenge(&verifier),
            OPENAI_REDIRECT,
            first,
        ),
        redirect_uri: OPENAI_REDIRECT.into(),
    })
}

#[derive(Debug, Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    client_id: Option<String>,
    error: Option<String>,
}

#[debug_handler]
async fn openai_callback(
    State(ctx): State<AppContext>,
    Query(query): Query<CallbackQuery>,
) -> Result<Response> {
    if let Some(error) = query.error {
        return format::json(serde_json::json!({ "ok": false, "error": error }));
    }
    let state = query
        .state
        .ok_or_else(|| Error::Message("missing state".into()))?;
    let code = query
        .code
        .ok_or_else(|| Error::Message("missing code".into()))?;
    let cipher = cipher(&ctx)?;
    let (_provider, payload) = store::take_oauth_pending(&ctx.db, &cipher, &state)
        .await?
        .ok_or_else(|| Error::Message("unknown oauth state".into()))?;
    let pending: PkcePending =
        serde_json::from_str(&payload).map_err(|e| Error::Message(e.to_string()))?;
    let client_id = query.client_id.unwrap_or(pending.client_id);
    let tokens =
        exchange_openai_code(&client_id, &code, &pending.verifier, &pending.redirect_uri).await?;
    store::upsert_subscription(
        &ctx.db,
        &cipher,
        SubscriptionProvider::OpenAi,
        SubscriptionStatus::Connected,
        Some("ChatGPT".into()),
        Some(serde_json::to_string(&tokens).unwrap_or_default()),
        None,
    )
    .await?;
    format::json(serde_json::json!({ "ok": true }))
}

#[derive(Debug, Deserialize)]
struct PasteCallback {
    callback_url: String,
}

#[debug_handler]
async fn openai_paste(
    State(ctx): State<AppContext>,
    Json(params): Json<PasteCallback>,
) -> Result<Response> {
    let url = url::Url::parse(&params.callback_url).map_err(|e| Error::Message(e.to_string()))?;
    let mut query = CallbackQuery {
        code: None,
        state: None,
        client_id: None,
        error: None,
    };
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "code" => query.code = Some(v.into_owned()),
            "state" => query.state = Some(v.into_owned()),
            "client_id" => query.client_id = Some(v.into_owned()),
            "error" => query.error = Some(v.into_owned()),
            _ => {}
        }
    }
    openai_callback(State(ctx), Query(query)).await
}

#[debug_handler]
async fn openai_disconnect(State(ctx): State<AppContext>) -> Result<Response> {
    store::upsert_subscription(
        &ctx.db,
        &cipher(&ctx)?,
        SubscriptionProvider::OpenAi,
        SubscriptionStatus::Disconnected,
        None,
        None,
        None,
    )
    .await?;
    format::json(serde_json::json!({ "ok": true }))
}

#[debug_handler]
async fn xai_start(State(ctx): State<AppContext>) -> Result<Response> {
    let cipher = cipher(&ctx)?;
    let settings = store::load_settings(&ctx.db).await?;
    if std::env::var("BRAINTRUST_MOCK_PROVIDERS").ok().as_deref() == Some("1") {
        store::upsert_subscription(
            &ctx.db,
            &cipher,
            SubscriptionProvider::Xai,
            SubscriptionStatus::Pending,
            None,
            None,
            None,
        )
        .await?;
        return format::json(XaiDeviceStart {
            verification_uri: "https://auth.x.ai/device".into(),
            verification_uri_complete: Some("https://auth.x.ai/device?user_code=MOCK-CODE".into()),
            user_code: "MOCK-CODE".into(),
            interval_secs: 1,
            expires_in: 600,
        });
    }
    let device = start_xai_device(&settings.xai_client_id).await?;
    let state = new_state();
    let pending = XaiPending {
        device_code: device.device_code.clone(),
        interval_secs: device.interval.unwrap_or(5),
        client_id: settings.xai_client_id.clone(),
    };
    store::save_oauth_pending(
        &ctx.db,
        &cipher,
        "xai",
        &state,
        &serde_json::to_string(&pending).unwrap_or_default(),
    )
    .await?;
    store::upsert_subscription(
        &ctx.db,
        &cipher,
        SubscriptionProvider::Xai,
        SubscriptionStatus::Pending,
        None,
        None,
        Some(serde_json::json!({ "state": state })),
    )
    .await?;
    format::json(XaiDeviceStart {
        verification_uri: device.verification_uri,
        verification_uri_complete: device.verification_uri_complete,
        user_code: device.user_code,
        interval_secs: pending.interval_secs,
        expires_in: device.expires_in,
    })
}

#[debug_handler]
async fn xai_poll(State(ctx): State<AppContext>) -> Result<Response> {
    let cipher = cipher(&ctx)?;
    if std::env::var("BRAINTRUST_MOCK_PROVIDERS").ok().as_deref() == Some("1") {
        store::upsert_subscription(
            &ctx.db,
            &cipher,
            SubscriptionProvider::Xai,
            SubscriptionStatus::Connected,
            Some("mock-xai".into()),
            Some(r#"{"access_token":"mock"}"#.into()),
            None,
        )
        .await?;
        return format::json(serde_json::json!({ "status": "connected" }));
    }
    let rows = store::list_subscriptions(&ctx.db).await?;
    let _ = rows;
    // Recover latest pending payload by scanning is not available; keep device code in metadata via a dedicated pending state stored at start.
    // For robustness, look up the most recent xai pending row by trying known flow: client polls until connected.
    let settings = store::load_settings(&ctx.db).await?;
    let pending_row = crate::models::_entities::oauth_pending::Entity::find()
        .filter(crate::models::_entities::oauth_pending::Column::Provider.eq("xai"))
        .one(&ctx.db)
        .await?;
    let Some(row) = pending_row else {
        return format::json(serde_json::json!({ "status": "idle" }));
    };
    let payload = cipher
        .decrypt(&row.payload_ciphertext)
        .map_err(Error::Message)?;
    let pending: XaiPending =
        serde_json::from_str(&payload).map_err(|e| Error::Message(e.to_string()))?;
    let body = poll_xai_token(&pending.client_id, &pending.device_code).await?;
    if let Some(error) = body.get("error").and_then(|v| v.as_str()) {
        if error == "authorization_pending" || error == "slow_down" {
            return format::json(serde_json::json!({ "status": "pending" }));
        }
        store::upsert_subscription(
            &ctx.db,
            &cipher,
            SubscriptionProvider::Xai,
            SubscriptionStatus::Error,
            Some(error.into()),
            None,
            None,
        )
        .await?;
        return format::json(serde_json::json!({ "status": "error", "error": error }));
    }
    let tokens = TokenBundle {
        access_token: body
            .get("access_token")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .into(),
        refresh_token: body
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        id_token: body
            .get("id_token")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        expires_in: body.get("expires_in").and_then(|v| v.as_u64()),
        scope: body
            .get("scope")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        client_id: Some(settings.xai_client_id),
    };
    crate::models::_entities::oauth_pending::Entity::delete_by_id(row.id)
        .exec(&ctx.db)
        .await?;
    store::upsert_subscription(
        &ctx.db,
        &cipher,
        SubscriptionProvider::Xai,
        SubscriptionStatus::Connected,
        Some("xAI".into()),
        Some(serde_json::to_string(&tokens).unwrap_or_default()),
        None,
    )
    .await?;
    format::json(serde_json::json!({ "status": "connected" }))
}

#[debug_handler]
async fn xai_disconnect(State(ctx): State<AppContext>) -> Result<Response> {
    store::upsert_subscription(
        &ctx.db,
        &cipher(&ctx)?,
        SubscriptionProvider::Xai,
        SubscriptionStatus::Disconnected,
        None,
        None,
        None,
    )
    .await?;
    format::json(serde_json::json!({ "ok": true }))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/subscriptions")
        .add("/", get(list))
        .add("/openai/start", post(openai_start))
        .add("/openai/callback", get(openai_callback))
        .add("/openai/paste", post(openai_paste))
        .add("/openai/disconnect", post(openai_disconnect))
        .add("/xai/start", post(xai_start))
        .add("/xai/poll", post(xai_poll))
        .add("/xai/disconnect", post(xai_disconnect))
}

// Loopback callback for Sign in with ChatGPT is also served on the main app at
// `/auth/callback` so a reverse-proxied paste/deep-link flow can complete.
pub fn loopback_routes() -> Routes {
    Routes::new().add("/auth/callback", get(openai_callback))
}
