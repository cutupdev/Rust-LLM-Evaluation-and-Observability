mod anthropic;
mod cost;
mod mock;
mod ollama;
mod openai;
mod retry;
mod router;
mod types;

pub use cost::{estimate_cost, estimate_tokens, ModelPrice};
pub use mock::MockProvider;
pub use retry::{retry_with_backoff, CircuitBreaker};
pub use router::ProviderRouter;
pub use types::*;

use async_trait::async_trait;
use domain::DomainError;

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn capabilities(&self) -> ProviderCapabilities;
    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, ProviderError>;
    async fn stream_chat(
        &self,
        request: ChatRequest,
    ) -> Result<Vec<ChatStreamChunk>, ProviderError> {
        let response = self.chat(request).await?;
        Ok(vec![ChatStreamChunk {
            delta: response.output_text.clone(),
            done: true,
            usage: Some(response.usage.clone()),
        }])
    }
    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse, ProviderError> {
        let _ = request;
        Err(ProviderError::Unsupported(
            "embeddings are not supported by this provider".into(),
        ))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("{0}")]
    Timeout(String),
    #[error("{0}")]
    RateLimited(String),
    #[error("{0}")]
    Auth(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    Normalised(String),
}

impl From<ProviderError> for DomainError {
    fn from(value: ProviderError) -> Self {
        match value {
            ProviderError::Timeout(msg) => DomainError::Timeout(msg),
            ProviderError::RateLimited(msg) => DomainError::RateLimited(msg),
            ProviderError::Invalid(msg) | ProviderError::Unsupported(msg) => {
                DomainError::Validation(msg)
            }
            other => DomainError::Provider(other.to_string()),
        }
    }
}
