use std::time::Instant;

use async_trait::async_trait;
use braintrust_core::{
    AppSettings, ChatTurn, CompletionRequest, CompletionResponse, ModelClient, ProviderError,
    ProviderKind, RosterMember, SubscriptionProvider, TokenUsage,
};
use loco_rs::prelude::*;
use serde::Deserialize;
use serde_json::json;

use crate::crypto::CredentialCipher;
use crate::models::store;

#[derive(Clone)]
pub struct RoutedClient {
    db: DatabaseConnection,
    cipher: CredentialCipher,
    http: reqwest::Client,
    mock: bool,
}

impl RoutedClient {
    pub fn new(db: DatabaseConnection, cipher: CredentialCipher) -> Self {
        let mock = std::env::var("BRAINTRUST_MOCK_PROVIDERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        Self {
            db,
            cipher,
            http: reqwest::Client::new(),
            mock,
        }
    }
}

#[async_trait]
impl ModelClient for RoutedClient {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse, ProviderError> {
        if self.mock {
            return Ok(mock_complete(&request));
        }
        let started = Instant::now();
        let settings = store::load_settings(&self.db)
            .await
            .map_err(|e| ProviderError::Request(e.to_string()))?;
        let target = resolve_target(&self.db, &self.cipher, &settings, &request.model)
            .await
            .map_err(|e| ProviderError::Request(e.to_string()))?;
        let content = match target.kind {
            TargetKind::Anthropic => {
                anthropic_complete(&self.http, &target, &request).await?
            }
            TargetKind::OpenAiResponses => {
                responses_complete(&self.http, &target, &request).await?
            }
            TargetKind::OpenAiChat => chat_complete(&self.http, &target, &request).await?,
        };
        if content.trim().is_empty() {
            return Err(ProviderError::Empty);
        }
        Ok(CompletionResponse {
            model: request.model,
            content,
            latency_ms: started.elapsed().as_millis() as i64,
            usage: TokenUsage::default(),
        })
    }
}

fn mock_complete(request: &CompletionRequest) -> CompletionResponse {
    let last = request
        .messages
        .last()
        .map(|m| m.content.as_str())
        .unwrap_or("");
    let content = if last.contains("JSON only") || request.model.contains("openrouter") && last.len() < 40
    {
        r#"{"mode":"direct","reason":"mock orchestrator chose direct","direct_model":"grok-4","participants":[]}"#.into()
    } else if last.contains("orchestrator") || last.contains("JSON only") {
        r#"{"mode":"direct","reason":"mock","direct_model":"grok-4","participants":[]}"#.into()
    } else {
        format!("Mock answer from {}:\n\n{}", request.model, last.chars().take(400).collect::<String>())
    };
    // Orchestrator instructions are sent as a system message; detect that path.
    let is_plan = request
        .messages
        .iter()
        .any(|m| m.content.contains("Braintrust orchestrator"));
    CompletionResponse {
        model: request.model.clone(),
        content: if is_plan {
            r#"{"mode":"direct","reason":"mock orchestrator chose direct","direct_model":"grok-4","participants":[]}"#.into()
        } else {
            content
        },
        latency_ms: 1,
        usage: TokenUsage {
            prompt_tokens: Some(8),
            completion_tokens: Some(16),
        },
    }
}

#[derive(Clone)]
struct Target {
    kind: TargetKind,
    base_url: String,
    api_key: String,
    extra_headers: Vec<(String, String)>,
}

#[derive(Clone, Copy)]
enum TargetKind {
    OpenAiChat,
    OpenAiResponses,
    Anthropic,
}

async fn resolve_target(
    db: &DatabaseConnection,
    cipher: &CredentialCipher,
    settings: &AppSettings,
    model: &str,
) -> Result<Target> {
    let roster_member = settings.roster.iter().find(|m| m.model == model);
    let provider_hint = roster_member
        .map(|m| m.provider.as_str())
        .unwrap_or_else(|| infer_provider(model));

    if provider_hint == "openai" {
        if let Some(tokens) =
            store::subscription_tokens(db, cipher, SubscriptionProvider::OpenAi).await?
        {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&tokens) {
                if let Some(access) = parsed.get("access_token").and_then(|v| v.as_str()) {
                    return Ok(Target {
                        kind: TargetKind::OpenAiResponses,
                        base_url: "https://api.openai.com/v1".into(),
                        api_key: access.to_string(),
                        extra_headers: vec![],
                    });
                }
            }
        }
    }

    if provider_hint == "xai" {
        if let Some(tokens) = store::subscription_tokens(db, cipher, SubscriptionProvider::Xai).await?
        {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&tokens) {
                if let Some(access) = parsed.get("access_token").and_then(|v| v.as_str()) {
                    return Ok(Target {
                        kind: TargetKind::OpenAiChat,
                        base_url: "https://cli-chat-proxy.grok.com/v1".into(),
                        api_key: access.to_string(),
                        extra_headers: vec![
                            ("x-grok-client".into(), "braintrust".into()),
                        ],
                    });
                }
            }
        }
    }

    let keys = store::enabled_api_keys(db, cipher).await?;
    if let Some(member) = roster_member {
        if let Some(target) = key_for_provider(&keys, &member.provider) {
            return Ok(target);
        }
    } else if let Some(target) = key_for_provider(&keys, provider_hint) {
        return Ok(target);
    }

    if let Some(target) = key_for_provider(&keys, "openrouter") {
        return Ok(Target {
            kind: TargetKind::OpenAiChat,
            base_url: target.base_url,
            api_key: target.api_key,
            extra_headers: vec![
                ("HTTP-Referer".into(), "https://braintrust.local".into()),
                ("X-Title".into(), "Braintrust".into()),
            ],
        });
    }

    Err(Error::Message(format!(
        "no credential available for model {model}"
    )))
}

fn key_for_provider(
    keys: &[(crate::models::_entities::api_keys::Model, String)],
    provider: &str,
) -> Option<Target> {
    keys.iter().find_map(|(row, secret)| {
        if row.provider == provider {
            let kind = if provider == "anthropic" {
                TargetKind::Anthropic
            } else {
                TargetKind::OpenAiChat
            };
            let default = ProviderKind::parse(provider)
                .map(|p| p.default_base_url().to_string())
                .unwrap_or_default();
            Some(Target {
                kind,
                base_url: row
                    .base_url
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(default),
                api_key: secret.clone(),
                extra_headers: vec![],
            })
        } else {
            None
        }
    })
}

fn infer_provider(model: &str) -> &'static str {
    let m = model.to_ascii_lowercase();
    if m.contains("claude") {
        "anthropic"
    } else if m.contains("grok") {
        "xai"
    } else if m.contains("gpt") || m.contains("o1") || m.contains("o3") {
        "openai"
    } else {
        "openrouter"
    }
}

async fn chat_complete(
    http: &reqwest::Client,
    target: &Target,
    request: &CompletionRequest,
) -> Result<String, ProviderError> {
    let url = format!("{}/chat/completions", target.base_url.trim_end_matches('/'));
    let mut builder = http
        .post(url)
        .bearer_auth(&target.api_key)
        .json(&json!({
            "model": request.model,
            "messages": request.messages,
            "temperature": request.temperature.unwrap_or(0.4),
        }));
    for (k, v) in &target.extra_headers {
        builder = builder.header(k, v);
    }
    let response = builder
        .send()
        .await
        .map_err(|e| ProviderError::Request(e.to_string()))?;
    let status = response.status();
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|e| ProviderError::Request(e.to_string()))?;
    if !status.is_success() {
        return Err(ProviderError::Request(body.to_string()));
    }
    body.pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| ProviderError::Request("missing chat completion content".into()))
}

async fn anthropic_complete(
    http: &reqwest::Client,
    target: &Target,
    request: &CompletionRequest,
) -> Result<String, ProviderError> {
    let url = format!("{}/messages", target.base_url.trim_end_matches('/'));
    let system = request
        .messages
        .iter()
        .filter(|m| m.role == "system")
        .map(|m| m.content.clone())
        .collect::<Vec<_>>()
        .join("\n");
    let messages: Vec<_> = request
        .messages
        .iter()
        .filter(|m| m.role != "system")
        .map(|m| json!({"role": m.role, "content": m.content}))
        .collect();
    let response = http
        .post(url)
        .header("x-api-key", &target.api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&json!({
            "model": request.model,
            "max_tokens": 4096,
            "system": system,
            "messages": messages,
        }))
        .send()
        .await
        .map_err(|e| ProviderError::Request(e.to_string()))?;
    let status = response.status();
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|e| ProviderError::Request(e.to_string()))?;
    if !status.is_success() {
        return Err(ProviderError::Request(body.to_string()));
    }
    body.pointer("/content/0/text")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| ProviderError::Request("missing anthropic content".into()))
}

async fn responses_complete(
    http: &reqwest::Client,
    target: &Target,
    request: &CompletionRequest,
) -> Result<String, ProviderError> {
    let url = format!("{}/responses", target.base_url.trim_end_matches('/'));
    let input: Vec<_> = request
        .messages
        .iter()
        .map(|m| json!({"role": m.role, "content": m.content}))
        .collect();
    let response = http
        .post(url)
        .bearer_auth(&target.api_key)
        .json(&json!({
            "model": request.model,
            "input": input,
            "store": false,
            "stream": false,
        }))
        .send()
        .await
        .map_err(|e| ProviderError::Request(e.to_string()))?;
    let status = response.status();
    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|e| ProviderError::Request(e.to_string()))?;
    if !status.is_success() {
        return Err(ProviderError::Request(body.to_string()));
    }
    if let Some(text) = body.get("output_text").and_then(|v| v.as_str()) {
        return Ok(text.to_string());
    }
    extract_responses_text(&body).ok_or_else(|| ProviderError::Request("missing responses text".into()))
}

fn extract_responses_text(body: &serde_json::Value) -> Option<String> {
    let output = body.get("output")?.as_array()?;
    let mut buf = String::new();
    for item in output {
        if let Some(content) = item.get("content").and_then(|v| v.as_array()) {
            for part in content {
                if let Some(text) = part.get("text").and_then(|v| v.as_str()) {
                    buf.push_str(text);
                }
            }
        }
    }
    if buf.is_empty() {
        None
    } else {
        Some(buf)
    }
}

pub async fn test_api_key(
    provider: ProviderKind,
    base_url: Option<String>,
    secret: &str,
) -> (bool, String) {
    if std::env::var("BRAINTRUST_MOCK_PROVIDERS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return (true, "mock provider accepted the key".into());
    }
    let http = reqwest::Client::new();
    let base = base_url
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| provider.default_base_url().to_string());
    let result = if provider == ProviderKind::Anthropic {
        http.get(format!("{}/models", base.trim_end_matches('/')))
            .header("x-api-key", secret)
            .header("anthropic-version", "2023-06-01")
            .send()
            .await
    } else {
        http.get(format!("{}/models", base.trim_end_matches('/')))
            .bearer_auth(secret)
            .send()
            .await
    };
    match result {
        Ok(resp) if resp.status().is_success() => (true, "credential accepted".into()),
        Ok(resp) => (false, format!("provider returned {}", resp.status())),
        Err(err) => (false, err.to_string()),
    }
}

#[allow(dead_code)]
fn _keep(_: (ChatTurn, RosterMember, DeserializeHelper)) {}

#[derive(Deserialize)]
struct DeserializeHelper {
    #[allow(dead_code)]
    unused: Option<String>,
}
