use base64::Engine;
use loco_rs::prelude::*;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const OPENAI_AUTHORIZE: &str = "https://auth.openai.com/api/accounts/authorize";
pub const OPENAI_TOKEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
pub const OPENAI_REDIRECT: &str = "http://127.0.0.1:1455/auth/callback";
pub const OPENAI_SCOPE: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
pub const OPENAI_RESOURCE: &str = "https://api.openai.com/v1";

pub const XAI_DEVICE: &str = "https://auth.x.ai/oauth2/device/code";
pub const XAI_TOKEN: &str = "https://auth.x.ai/oauth2/token";
pub const XAI_SCOPE: &str = "openid profile email offline_access grok-cli:access api:access conversations:read conversations:write";

#[derive(Debug, Serialize, Deserialize)]
pub struct PkcePending {
    pub verifier: String,
    pub nonce: String,
    pub redirect_uri: String,
    pub client_id: String,
    pub host_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct XaiPending {
    pub device_code: String,
    pub interval_secs: u64,
    pub client_id: String,
}

#[derive(Debug, Deserialize)]
pub struct DeviceCodeResponse {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: Option<String>,
    pub expires_in: u64,
    pub interval: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TokenBundle {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub expires_in: Option<u64>,
    pub scope: Option<String>,
    pub client_id: Option<String>,
}

pub fn random_urlsafe(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf)
}

pub fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

pub fn openai_authorize_url(
    client_id: &str,
    host_id: &str,
    state: &str,
    nonce: &str,
    challenge: &str,
    redirect_uri: &str,
    first_registration: bool,
) -> String {
    let mut url = format!(
        "{OPENAI_AUTHORIZE}?response_type=code&client_id={}&redirect_uri={}&scope={}&resource={}&state={}&nonce={}&code_challenge={}&code_challenge_method=S256&ext_agent_host_id={}",
        urlencoding::encode(client_id),
        urlencoding::encode(redirect_uri),
        urlencoding::encode(OPENAI_SCOPE),
        urlencoding::encode(OPENAI_RESOURCE),
        urlencoding::encode(state),
        urlencoding::encode(nonce),
        urlencoding::encode(challenge),
        urlencoding::encode(host_id),
    );
    if first_registration {
        url.push_str("&agent_name_hint=");
        url.push_str(&urlencoding::encode("Braintrust"));
    }
    url
}

pub async fn exchange_openai_code(
    client_id: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<TokenBundle> {
    let http = reqwest::Client::new();
    let response = http
        .post(OPENAI_TOKEN)
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", client_id),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect_uri),
            ("resource", OPENAI_RESOURCE),
        ])
        .send()
        .await
        .map_err(|e| Error::Message(e.to_string()))?;
    let status = response.status();
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|e| Error::Message(e.to_string()))?;
    if !status.is_success() {
        return Err(Error::Message(body.to_string()));
    }
    Ok(TokenBundle {
        access_token: body
            .get("access_token")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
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
        client_id: Some(client_id.to_string()),
    })
}

pub async fn refresh_openai(client_id: &str, refresh_token: &str) -> Result<TokenBundle> {
    let http = reqwest::Client::new();
    let response = http
        .post(OPENAI_TOKEN)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("resource", OPENAI_RESOURCE),
        ])
        .send()
        .await
        .map_err(|e| Error::Message(e.to_string()))?;
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|e| Error::Message(e.to_string()))?;
    Ok(TokenBundle {
        access_token: body
            .get("access_token")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        refresh_token: body
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| Some(refresh_token.to_string())),
        id_token: body
            .get("id_token")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        expires_in: body.get("expires_in").and_then(|v| v.as_u64()),
        scope: body
            .get("scope")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        client_id: Some(client_id.to_string()),
    })
}

pub async fn start_xai_device(client_id: &str) -> Result<DeviceCodeResponse> {
    let http = reqwest::Client::new();
    let response = http
        .post(XAI_DEVICE)
        .header("Accept", "application/json")
        .form(&[("client_id", client_id), ("scope", XAI_SCOPE)])
        .send()
        .await
        .map_err(|e| Error::Message(e.to_string()))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|e| Error::Message(e.to_string()))?;
    if !status.is_success() {
        return Err(Error::Message(body));
    }
    serde_json::from_str(&body).map_err(|e| Error::Message(e.to_string()))
}

pub async fn poll_xai_token(client_id: &str, device_code: &str) -> Result<serde_json::Value> {
    let http = reqwest::Client::new();
    let response = http
        .post(XAI_TOKEN)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("client_id", client_id),
            ("device_code", device_code),
        ])
        .send()
        .await
        .map_err(|e| Error::Message(e.to_string()))?;
    response
        .json()
        .await
        .map_err(|e| Error::Message(e.to_string()))
}

pub async fn refresh_xai(client_id: &str, refresh_token: &str) -> Result<TokenBundle> {
    let http = reqwest::Client::new();
    let response = http
        .post(XAI_TOKEN)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
        ])
        .send()
        .await
        .map_err(|e| Error::Message(e.to_string()))?;
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|e| Error::Message(e.to_string()))?;
    Ok(TokenBundle {
        access_token: body
            .get("access_token")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        refresh_token: body
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| Some(refresh_token.to_string())),
        id_token: body
            .get("id_token")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        expires_in: body.get("expires_in").and_then(|v| v.as_u64()),
        scope: body
            .get("scope")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        client_id: Some(client_id.to_string()),
    })
}

pub fn new_state() -> String {
    format!("{}{}", Uuid::new_v4(), random_urlsafe(8))
}

pub fn spawn_loopback_callback(ctx: loco_rs::prelude::AppContext) {
    tokio::spawn(async move {
        let listener = match tokio::net::TcpListener::bind("127.0.0.1:1455").await {
            Ok(listener) => listener,
            Err(err) => {
                tracing::warn!(error = %err, "could not bind Sign in with ChatGPT loopback callback on 127.0.0.1:1455");
                return;
            }
        };
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                continue;
            };
            let ctx = ctx.clone();
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = vec![0u8; 8192];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/");
                let body = if path.starts_with("/auth/callback") {
                    match complete_openai_from_path(&ctx, path).await {
                        Ok(_) => "<html><body><h1>Braintrust connected</h1><p>You can close this window.</p></body></html>".to_string(),
                        Err(err) => format!("<html><body><h1>Sign-in failed</h1><pre>{err}</pre></body></html>"),
                    }
                } else {
                    "not found".into()
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
}

async fn complete_openai_from_path(
    ctx: &loco_rs::prelude::AppContext,
    path: &str,
) -> loco_rs::Result<()> {
    use loco_rs::prelude::*;
    let url = url::Url::parse(&format!("http://127.0.0.1{path}"))
        .map_err(|e| Error::Message(e.to_string()))?;
    let mut code = None;
    let mut state = None;
    let mut client_id = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "client_id" => client_id = Some(v.into_owned()),
            _ => {}
        }
    }
    let state = state.ok_or_else(|| Error::Message("missing state".into()))?;
    let code = code.ok_or_else(|| Error::Message("missing code".into()))?;
    let cipher = ctx
        .shared_store
        .get::<crate::crypto::CredentialCipher>()
        .ok_or_else(|| Error::Message("cipher missing".into()))?;
    let (_provider, payload) = crate::models::store::take_oauth_pending(&ctx.db, &cipher, &state)
        .await?
        .ok_or_else(|| Error::Message("unknown oauth state".into()))?;
    let pending: PkcePending =
        serde_json::from_str(&payload).map_err(|e| Error::Message(e.to_string()))?;
    let client_id = client_id.unwrap_or(pending.client_id);
    let tokens = exchange_openai_code(&client_id, &code, &pending.verifier, &pending.redirect_uri)
        .await?;
    crate::models::store::upsert_subscription(
        &ctx.db,
        &cipher,
        braintrust_core::SubscriptionProvider::OpenAi,
        braintrust_core::SubscriptionStatus::Connected,
        Some("ChatGPT".into()),
        Some(serde_json::to_string(&tokens).unwrap_or_default()),
        None,
    )
    .await?;
    Ok(())
}
