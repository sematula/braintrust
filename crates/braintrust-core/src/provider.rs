use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatTurn {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionRequest {
    pub model: String,
    pub messages: Vec<ChatTurn>,
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TokenUsage {
    pub prompt_tokens: Option<i32>,
    pub completion_tokens: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionResponse {
    pub model: String,
    pub content: String,
    pub latency_ms: i64,
    pub usage: TokenUsage,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("no credential available for model {0}")]
    MissingCredential(String),
    #[error("provider request failed: {0}")]
    Request(String),
    #[error("provider returned an empty completion")]
    Empty,
}

/// Callback invoked for each streamed token (or fallback whole-answer chunk).
pub type TokenCallback<'a> = &'a (dyn Fn(&str) + Send + Sync);

#[async_trait]
pub trait ModelClient: Send + Sync {
    async fn complete(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, ProviderError>;

    /// Stream a completion token-by-token. The default implementation falls back
    /// to [`complete`] and emits the finished answer as a single chunk so mocks
    /// and non-streaming providers keep working.
    async fn complete_stream(
        &self,
        request: CompletionRequest,
        on_token: TokenCallback<'_>,
    ) -> Result<CompletionResponse, ProviderError> {
        let response = self.complete(request).await?;
        if !response.content.is_empty() {
            on_token(&response.content);
        }
        Ok(response)
    }
}
