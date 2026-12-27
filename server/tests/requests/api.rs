use braintrust_core::{CreateApiKeyRequest, ProviderKind, SwarmMode};
use loco_rs::prelude::*;
use serial_test::serial;

use braintrust_server::app::App;

fn mock_env() {
    std::env::set_var("BRAINTRUST_MOCK_PROVIDERS", "1");
    std::env::set_var("BRAINTRUST_MASTER_KEY", "test-master-key-for-braintrust");
}

#[tokio::test]
#[serial]
async fn health_endpoint_ok() {
    mock_env();
    request::<App, _, _>(|request, _ctx| async move {
        let response = request.get("/api/health").await;
        assert_eq!(response.status_code(), 200);
        assert!(response.text().contains("braintrust"));
    })
    .await;
}

#[tokio::test]
#[serial]
async fn conversation_crud_and_search() {
    mock_env();
    request::<App, _, _>(|request, _ctx| async move {
        let created = request
            .post("/api/conversations")
            .json(&serde_json::json!({ "title": "Swarm planning" }))
            .await;
        assert_eq!(created.status_code(), 200);
        let body: serde_json::Value = serde_json::from_str(&created.text()).unwrap();
        let id = body["id"].as_str().unwrap();

        let listed = request.get("/api/conversations?q=Swarm").await;
        assert_eq!(listed.status_code(), 200);
        assert!(listed.text().contains("Swarm planning"));

        let renamed = request
            .patch(&format!("/api/conversations/{id}"))
            .json(&serde_json::json!({ "title": "Renamed" }))
            .await;
        assert_eq!(renamed.status_code(), 200);
        assert!(renamed.text().contains("Renamed"));

        let deleted = request.delete(&format!("/api/conversations/{id}")).await;
        assert_eq!(deleted.status_code(), 200);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn api_keys_are_encrypted_at_rest() {
    mock_env();
    request::<App, _, _>(|request, ctx| async move {
        let created = request
            .post("/api/api-keys")
            .json(&CreateApiKeyRequest {
                name: "OpenRouter primary".into(),
                provider: ProviderKind::OpenRouter,
                secret: "sk-or-secret-value".into(),
                base_url: None,
            })
            .await;
        assert_eq!(created.status_code(), 200);
        assert!(!created.text().contains("sk-or-secret-value"));

        let rows = braintrust_server::models::_entities::api_keys::Entity::find()
            .all(&ctx.db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_ne!(rows[0].secret_ciphertext, "sk-or-secret-value");
        assert!(!rows[0].secret_ciphertext.contains("sk-or-secret-value"));

        let cipher = braintrust_server::crypto::CredentialCipher::from_secret(
            "test-master-key-for-braintrust",
            false,
        );
        assert_eq!(
            cipher.decrypt(&rows[0].secret_ciphertext).unwrap(),
            "sk-or-secret-value"
        );

        let id = rows[0].id;
        let tested = request.post(&format!("/api/api-keys/{id}/test")).await;
        assert_eq!(tested.status_code(), 200);
        assert!(tested.text().contains("\"ok\":true") || tested.text().contains("\"ok\": true"));
    })
    .await;
}

#[tokio::test]
#[serial]
async fn settings_round_trip() {
    mock_env();
    request::<App, _, _>(|request, _ctx| async move {
        let current = request.get("/api/settings").await;
        assert_eq!(current.status_code(), 200);
        let mut settings: serde_json::Value = serde_json::from_str(&current.text()).unwrap();
        settings["default_mode"] = serde_json::json!("compete");
        settings["orchestrator_model"] = serde_json::json!("openrouter/auto");
        let saved = request.put("/api/settings").json(&settings).await;
        assert_eq!(saved.status_code(), 200);
        let parsed: braintrust_core::AppSettings = serde_json::from_str(&saved.text()).unwrap();
        assert_eq!(parsed.default_mode, SwarmMode::Compete);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn send_message_runs_mock_swarm() {
    mock_env();
    request::<App, _, _>(|request, ctx| async move {
        let created = request
            .post("/api/conversations")
            .json(&serde_json::json!({ "title": "Hello" }))
            .await;
        let body: serde_json::Value = serde_json::from_str(&created.text()).unwrap();
        let id = body["id"].as_str().unwrap();
        let sent = request
            .post(&format!("/api/conversations/{id}/messages"))
            .json(&serde_json::json!({ "content": "Hi" }))
            .await;
        assert_eq!(sent.status_code(), 200);
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        let messages = request
            .get(&format!("/api/conversations/{id}/messages"))
            .await;
        assert_eq!(messages.status_code(), 200);
        let parsed: Vec<braintrust_core::Message> = serde_json::from_str(&messages.text()).unwrap();
        assert!(parsed.iter().any(|m| m.role == braintrust_core::MessageRole::User));
        assert!(parsed
            .iter()
            .any(|m| m.role == braintrust_core::MessageRole::Assistant && m.swarm_trace.is_some()));
        let _ = ctx;
    })
    .await;
}
