use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;

use crate::cost::{estimate_cost, usage_from_text, ModelPrice};
use crate::openai::{map_reqwest, normalise_status};
use crate::{
    ChatRequest, ChatResponse, LlmProvider, ProviderCapabilities, ProviderError, TokenUsage,
};

#[derive(Clone)]
pub struct AnthropicProvider {
    client: Client,
    base_url: String,
    api_key: String,
}

impl AnthropicProvider {
    pub fn new(
        base_url: String,
        api_key: String,
        timeout: Duration,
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
        })
    }
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    fn id(&self) -> &'static str {
        "anthropic"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            chat: true,
            streaming: true,
            embeddings: false,
            token_usage: true,
        }
    }

    async fn chat(&self, request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        let started = Instant::now();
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
        let response = self
            .client
            .post(format!("{}/v1/messages", self.base_url))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model": request.model,
                "max_tokens": request.max_tokens.unwrap_or(1024),
                "temperature": request.temperature,
                "system": system,
                "messages": messages,
            }))
            .send()
            .await
            .map_err(map_reqwest)?;
        let status = response.status();
        let body: serde_json::Value = response.json().await.map_err(map_reqwest)?;
        if !status.is_success() {
            return Err(normalise_status(status.as_u16(), &body));
        }
        let parsed: AnthropicResponse = serde_json::from_value(body.clone())
            .map_err(|err| ProviderError::Normalised(err.to_string()))?;
        let output = parsed
            .content
            .into_iter()
            .filter_map(|block| block.text)
            .collect::<Vec<_>>()
            .join("");
        let prompt = request
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let reported = parsed.usage.map(|usage| TokenUsage {
            input_tokens: usage.input_tokens.unwrap_or(0),
            output_tokens: usage.output_tokens.unwrap_or(0),
            cached_tokens: usage.cache_read_input_tokens.unwrap_or(0),
            total_tokens: usage.input_tokens.unwrap_or(0) + usage.output_tokens.unwrap_or(0),
            estimated: false,
        });
        let usage = usage_from_text(&prompt, &output, reported);
        let price = ModelPrice::builtin("anthropic", &request.model);
        Ok(ChatResponse {
            provider: "anthropic".into(),
            model: request.model,
            output_text: output,
            estimated_cost: estimate_cost(&price, &usage),
            usage,
            latency_ms: started.elapsed().as_millis() as u64,
            raw: body,
        })
    }
}

#[derive(Deserialize)]
struct AnthropicResponse {
    content: Vec<AnthropicBlock>,
    usage: Option<AnthropicUsage>,
}

#[derive(Deserialize)]
struct AnthropicBlock {
    text: Option<String>,
}

#[derive(Deserialize)]
struct AnthropicUsage {
    input_tokens: Option<u32>,
    output_tokens: Option<u32>,
    cache_read_input_tokens: Option<u32>,
}
