use braintrust_core::{
    ApiKeyRecord, AppSettings, Conversation, ConversationSummary, CreateApiKeyRequest, Message,
    OpenAiConnectStart, SendMessageResponse, SubscriptionRecord, UpdateApiKeyRequest,
    XaiDeviceStart,
};
use serde::de::DeserializeOwned;
use uuid::Uuid;

fn api_base() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window();
        if let Some(window) = window {
            if let Ok(origin) = window.location().origin() {
                if origin.contains("localhost") || origin.contains("127.0.0.1") {
                    // dx serve uses a different port than Loco in development.
                    if origin.contains(":5150") {
                        return origin;
                    }
                    return "http://127.0.0.1:5150".into();
                }
                return origin;
            }
        }
        "http://127.0.0.1:5150".into()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("BRAINTRUST_API_BASE").unwrap_or_else(|_| "http://10.0.2.2:5150".into())
    }
}

async fn get_json<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let url = format!("{}{path}", api_base());
    reqwest::Client::new()
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())
}

async fn send_json<T: DeserializeOwned, B: serde::Serialize>(
    method: reqwest::Method,
    path: &str,
    body: &B,
) -> Result<T, String> {
    let url = format!("{}{path}", api_base());
    reqwest::Client::new()
        .request(method, url)
        .json(body)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())
}

pub async fn list_conversations(q: &str) -> Result<Vec<ConversationSummary>, String> {
    let path = if q.trim().is_empty() {
        "/api/conversations".into()
    } else {
        format!("/api/conversations?q={}", urlencoding_lite(q))
    };
    get_json(&path).await
}

pub async fn create_conversation() -> Result<Conversation, String> {
    send_json(
        reqwest::Method::POST,
        "/api/conversations",
        &serde_json::json!({ "title": "New conversation" }),
    )
    .await
}

pub async fn rename_conversation(id: Uuid, title: &str) -> Result<Conversation, String> {
    send_json(
        reqwest::Method::PATCH,
        &format!("/api/conversations/{id}"),
        &serde_json::json!({ "title": title }),
    )
    .await
}

pub async fn delete_conversation(id: Uuid) -> Result<(), String> {
    let url = format!("{}/api/conversations/{id}", api_base());
    reqwest::Client::new()
        .delete(url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn list_messages(id: Uuid) -> Result<Vec<Message>, String> {
    get_json(&format!("/api/conversations/{id}/messages")).await
}

pub async fn send_message(id: Uuid, content: &str) -> Result<SendMessageResponse, String> {
    send_json(
        reqwest::Method::POST,
        &format!("/api/conversations/{id}/messages"),
        &serde_json::json!({ "content": content }),
    )
    .await
}

pub async fn stop_run(run_id: Uuid) -> Result<(), String> {
    let url = format!("{}/api/runs/{run_id}/stop", api_base());
    reqwest::Client::new()
        .post(url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn events_url(run_id: Uuid) -> String {
    format!("{}/api/runs/{run_id}/events", api_base())
}

pub async fn list_keys() -> Result<Vec<ApiKeyRecord>, String> {
    get_json("/api/api-keys").await
}

pub async fn create_key(req: CreateApiKeyRequest) -> Result<ApiKeyRecord, String> {
    send_json(reqwest::Method::POST, "/api/api-keys", &req).await
}

pub async fn update_key(id: Uuid, req: UpdateApiKeyRequest) -> Result<ApiKeyRecord, String> {
    send_json(reqwest::Method::PATCH, &format!("/api/api-keys/{id}"), &req).await
}

pub async fn delete_key(id: Uuid) -> Result<(), String> {
    let url = format!("{}/api/api-keys/{id}", api_base());
    reqwest::Client::new()
        .delete(url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn test_key(id: Uuid) -> Result<braintrust_core::TestApiKeyResponse, String> {
    send_json(
        reqwest::Method::POST,
        &format!("/api/api-keys/{id}/test"),
        &serde_json::json!({}),
    )
    .await
}

pub async fn load_settings() -> Result<AppSettings, String> {
    get_json("/api/settings").await
}

pub async fn save_settings(settings: &AppSettings) -> Result<AppSettings, String> {
    send_json(reqwest::Method::PUT, "/api/settings", settings).await
}

pub async fn list_subscriptions() -> Result<Vec<SubscriptionRecord>, String> {
    get_json("/api/subscriptions").await
}

pub async fn openai_start() -> Result<OpenAiConnectStart, String> {
    send_json(reqwest::Method::POST, "/api/subscriptions/openai/start", &serde_json::json!({})).await
}

pub async fn openai_paste(callback_url: &str) -> Result<(), String> {
    let _: serde_json::Value = send_json(
        reqwest::Method::POST,
        "/api/subscriptions/openai/paste",
        &serde_json::json!({ "callback_url": callback_url }),
    )
    .await?;
    Ok(())
}

pub async fn openai_disconnect() -> Result<(), String> {
    let _: serde_json::Value = send_json(
        reqwest::Method::POST,
        "/api/subscriptions/openai/disconnect",
        &serde_json::json!({}),
    )
    .await?;
    Ok(())
}

pub async fn xai_start() -> Result<XaiDeviceStart, String> {
    send_json(reqwest::Method::POST, "/api/subscriptions/xai/start", &serde_json::json!({})).await
}

pub async fn xai_poll() -> Result<serde_json::Value, String> {
    send_json(reqwest::Method::POST, "/api/subscriptions/xai/poll", &serde_json::json!({})).await
}

pub async fn xai_disconnect() -> Result<(), String> {
    let _: serde_json::Value = send_json(
        reqwest::Method::POST,
        "/api/subscriptions/xai/disconnect",
        &serde_json::json!({}),
    )
    .await?;
    Ok(())
}

fn urlencoding_lite(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' => c.to_string(),
            ' ' => "%20".into(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}
