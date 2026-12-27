use braintrust_core::{CreateApiKeyRequest, ProviderKind, TestApiKeyResponse, UpdateApiKeyRequest};
use loco_rs::prelude::*;
use uuid::Uuid;

use crate::crypto::CredentialCipher;
use crate::models::store;
use crate::providers::test_api_key;

fn cipher(ctx: &AppContext) -> Result<CredentialCipher> {
    ctx.shared_store
        .get::<CredentialCipher>()
        .ok_or_else(|| Error::Message("cipher missing".into()))
}

#[debug_handler]
async fn list(State(ctx): State<AppContext>) -> Result<Response> {
    format::json(store::list_api_keys(&ctx.db).await?)
}

#[debug_handler]
async fn create(
    State(ctx): State<AppContext>,
    Json(params): Json<CreateApiKeyRequest>,
) -> Result<Response> {
    let cipher = cipher(&ctx)?;
    format::json(
        store::create_api_key(
            &ctx.db,
            &cipher,
            params.name,
            params.provider,
            params.secret,
            params.base_url,
        )
        .await?,
    )
}

#[debug_handler]
async fn update(
    Path(id): Path<Uuid>,
    State(ctx): State<AppContext>,
    Json(params): Json<UpdateApiKeyRequest>,
) -> Result<Response> {
    let cipher = cipher(&ctx)?;
    format::json(
        store::update_api_key(
            &ctx.db,
            &cipher,
            id,
            params.name,
            params.secret,
            params.base_url,
            params.enabled,
        )
        .await?,
    )
}

#[debug_handler]
async fn destroy(Path(id): Path<Uuid>, State(ctx): State<AppContext>) -> Result<Response> {
    store::delete_api_key(&ctx.db, id).await?;
    format::json(serde_json::json!({ "ok": true }))
}

#[debug_handler]
async fn test(Path(id): Path<Uuid>, State(ctx): State<AppContext>) -> Result<Response> {
    let cipher = cipher(&ctx)?;
    let (row, secret) = store::decrypt_api_key(&ctx.db, &cipher, id).await?;
    let provider = ProviderKind::parse(&row.provider).unwrap_or(ProviderKind::Custom);
    let (ok, message) = test_api_key(provider, row.base_url.clone(), &secret).await;
    store::mark_api_key_test(&ctx.db, id, ok).await?;
    format::json(TestApiKeyResponse { ok, message })
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/api-keys")
        .add("/", get(list))
        .add("/", post(create))
        .add("/{id}", patch(update))
        .add("/{id}", delete(destroy))
        .add("/{id}/test", post(test))
}
