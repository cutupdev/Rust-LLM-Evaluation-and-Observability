use std::sync::Arc;
use std::time::Duration;

use config::AppConfig;

use crate::anthropic::AnthropicProvider;
use crate::mock::MockProvider;
use crate::ollama::OllamaProvider;
use crate::openai::OpenAiProvider;
use crate::retry::{retry_with_backoff, CircuitBreaker};
use crate::{
    ChatRequest, ChatResponse, EmbeddingRequest, EmbeddingResponse, LlmProvider, ProviderError,
};

#[derive(Clone)]
pub struct ProviderRouter {
    mock: Arc<MockProvider>,
    openai: Option<Arc<OpenAiProvider>>,
    compatible: Option<Arc<OpenAiProvider>>,
    anthropic: Option<Arc<AnthropicProvider>>,
    ollama: Option<Arc<OllamaProvider>>,
    default_provider: String,
    max_retries: u32,
    breaker: Arc<CircuitBreaker>,
}

impl ProviderRouter {
    pub fn from_config(config: &AppConfig) -> Result<Self, ProviderError> {
        let openai = if config.openai_api_key.is_some() || config.default_provider == "openai" {
            Some(Arc::new(OpenAiProvider::new(
                config.openai_base_url.clone(),
                config.openai_api_key.clone(),
                config.provider_timeout,
                false,
            )?))
        } else {
            None
        };
        let compatible = Some(Arc::new(OpenAiProvider::new(
            config.openai_base_url.clone(),
            config.openai_api_key.clone(),
            config.provider_timeout,
            true,
        )?));
        let anthropic = config.anthropic_api_key.clone().map(|key| {
            Arc::new(
                AnthropicProvider::new(
                    config.anthropic_base_url.clone(),
                    key,
                    config.provider_timeout,
                )
                .expect("anthropic client"),
            )
        });
        let ollama = Some(Arc::new(OllamaProvider::new(
            config.ollama_base_url.clone(),
            config.provider_timeout,
        )?));
        Ok(Self {
            mock: Arc::new(MockProvider::default()),
            openai,
            compatible,
            anthropic,
            ollama,
            default_provider: config.default_provider.clone(),
            max_retries: config.provider_max_retries,
            breaker: Arc::new(CircuitBreaker::new(5, Duration::from_secs(20))),
        })
    }

    pub fn resolve(&self, provider: Option<&str>) -> Result<Arc<dyn LlmProvider>, ProviderError> {
        let name = provider.unwrap_or(&self.default_provider);
        match name {
            "mock" => Ok(self.mock.clone()),
            "openai" => self
                .openai
                .clone()
                .map(|p| p as Arc<dyn LlmProvider>)
                .ok_or_else(|| ProviderError::Invalid("openai is not configured".into())),
            "openai_compatible" | "openai-compatible" => self
                .compatible
                .clone()
                .map(|p| p as Arc<dyn LlmProvider>)
                .ok_or_else(|| ProviderError::Invalid("openai compatible provider missing".into())),
            "anthropic" => self
                .anthropic
                .clone()
                .map(|p| p as Arc<dyn LlmProvider>)
                .ok_or_else(|| ProviderError::Invalid("anthropic is not configured".into())),
            "ollama" => self
                .ollama
                .clone()
                .map(|p| p as Arc<dyn LlmProvider>)
                .ok_or_else(|| ProviderError::Invalid("ollama is not configured".into())),
            other => Err(ProviderError::Invalid(format!("unknown provider {other}"))),
        }
    }

    pub async fn chat_with_fallback(
        &self,
        provider: Option<&str>,
        fallback: Option<&str>,
        request: ChatRequest,
    ) -> Result<ChatResponse, ProviderError> {
        if !self.breaker.allow() {
            return Err(ProviderError::Unavailable(
                "provider circuit is open".into(),
            ));
        }
        let primary = self.resolve(provider)?;
        let result = retry_with_backoff(self.max_retries, || {
            let provider = primary.clone();
            let request = request.clone();
            async move { provider.chat(request).await }
        })
        .await;
        match result {
            Ok(response) => {
                self.breaker.on_success();
                Ok(response)
            }
            Err(err) => {
                self.breaker.on_failure();
                if let Some(name) = fallback {
                    let secondary = self.resolve(Some(name))?;
                    secondary.chat(request).await
                } else {
                    Err(err)
                }
            }
        }
    }

    pub async fn embed(
        &self,
        provider: Option<&str>,
        request: EmbeddingRequest,
    ) -> Result<EmbeddingResponse, ProviderError> {
        self.resolve(provider)?.embed(request).await
    }
}
