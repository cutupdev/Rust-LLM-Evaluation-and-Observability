use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;

use crate::cost::{estimate_cost, usage_from_text, ModelPrice};
use crate::{
    ChatRequest, ChatResponse, EmbeddingRequest, EmbeddingResponse, LlmProvider,
    ProviderCapabilities, ProviderError, TokenUsage,
};

#[derive(Clone)]
pub struct OpenAiProvider {
    client: Client,
    base_url: String,
    api_key: Option<String>,
    provider_id: &'static str,
}

impl OpenAiProvider {
    pub fn new(
        base_url: String,
        api_key: Option<String>,
        timeout: Duration,
        compatible: bool,
    ) -> Result<Self, ProviderError> {
        let client = Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| ProviderError::Unavailable(err.to_string()))?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            provider_id: if compatible {
                "openai_compatible"
            } else {
                "openai"
            },
        })
    }
}

#[async_trait]
impl LlmProvider for OpenAiProvider {
    fn id(&self) -> &'static str {
        self.provider_id
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            chat: true,
            streaming: true,
            embeddings: true,
            token_usage: true,
        }
    }

    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        let started = Instant::now();
        let mut builder = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .json(&json!({
                "model": request.model,
                "messages": request.messages,
                "temperature": request.temperature,
                "max_tokens": request.max_tokens,
            }));
        if let Some(key) = &self.api_key {
            builder = builder.bearer_auth(key);
        }
        let response = builder.send().await.map_err(map_reqwest)?;
        let status = response.status();
        let body: serde_json::Value = response.json().await.map_err(map_reqwest)?;
        if !status.is_success() {
            return Err(normalise_status(status.as_u16(), &body));
        }
        let parsed: OpenAiChat = serde_json::from_value(body.clone())
            .map_err(|err| ProviderError::Normalised(err.to_string()))?;
        let output = parsed
            .choices
            .first()
            .map(|choice| choice.message.content.clone())
            .unwrap_or_default();
        let prompt = request
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let reported = parsed.usage.map(|usage| TokenUsage {
            input_tokens: usage.prompt_tokens.unwrap_or(0),
            output_tokens: usage.completion_tokens.unwrap_or(0),
            cached_tokens: usage
                .prompt_tokens_details
                .and_then(|d| d.cached_tokens)
                .unwrap_or(0),
            total_tokens: usage.total_tokens.unwrap_or(0),
            estimated: false,
        });
        let usage = usage_from_text(&prompt, &output, reported);
        let price = ModelPrice::builtin(self.provider_id, &request.model);
        Ok(ChatResponse {
            provider: self.provider_id.into(),
            model: request.model,
            output_text: output,
            estimated_cost: estimate_cost(&price, &usage),
            usage,
            latency_ms: started.elapsed().as_millis() as u64,
            raw: body,
        })
    }

    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse, ProviderError> {
        let mut builder = self
            .client
            .post(format!("{}/embeddings", self.base_url))
            .json(&json!({"model": request.model, "input": request.input}));
        if let Some(key) = &self.api_key {
            builder = builder.bearer_auth(key);
        }
        let response = builder.send().await.map_err(map_reqwest)?;
        let status = response.status();
        let body: serde_json::Value = response.json().await.map_err(map_reqwest)?;
        if !status.is_success() {
            return Err(normalise_status(status.as_u16(), &body));
        }
        let parsed: OpenAiEmbed = serde_json::from_value(body)
            .map_err(|err| ProviderError::Normalised(err.to_string()))?;
        Ok(EmbeddingResponse {
            provider: self.provider_id.into(),
            model: request.model,
            vectors: parsed.data.into_iter().map(|item| item.embedding).collect(),
            usage: TokenUsage::default(),
        })
    }
}

#[derive(Deserialize)]
struct OpenAiChat {
    choices: Vec<OpenAiChoice>,
    usage: Option<OpenAiUsage>,
}

#[derive(Deserialize)]
struct OpenAiChoice {
    message: OpenAiMessage,
}

#[derive(Deserialize)]
struct OpenAiMessage {
    content: String,
}

#[derive(Deserialize)]
struct OpenAiUsage {
    prompt_tokens: Option<u32>,
    completion_tokens: Option<u32>,
    total_tokens: Option<u32>,
    prompt_tokens_details: Option<PromptDetails>,
}

#[derive(Deserialize)]
struct PromptDetails {
    cached_tokens: Option<u32>,
}

#[derive(Deserialize)]
struct OpenAiEmbed {
    data: Vec<OpenAiEmbedItem>,
}

#[derive(Deserialize)]
struct OpenAiEmbedItem {
    embedding: Vec<f32>,
}

pub fn map_reqwest(err: reqwest::Error) -> ProviderError {
    if err.is_timeout() {
        ProviderError::Timeout(err.to_string())
    } else {
        ProviderError::Unavailable(err.to_string())
    }
}

pub fn normalise_status(status: u16, body: &serde_json::Value) -> ProviderError {
    let message = body.to_string();
    match status {
        401 | 403 => ProviderError::Auth(message),
        408 => ProviderError::Timeout(message),
        429 => ProviderError::RateLimited(message),
        400 | 404 | 422 => ProviderError::Invalid(message),
        _ => ProviderError::Unavailable(message),
    }
}
