use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;

use crate::cost::{estimate_cost, usage_from_text, ModelPrice};
use crate::openai::{map_reqwest, normalise_status};
use crate::{
    ChatRequest, ChatResponse, EmbeddingRequest, EmbeddingResponse, LlmProvider,
    ProviderCapabilities, ProviderError, TokenUsage,
};

#[derive(Clone)]
pub struct OllamaProvider {
    client: Client,
    base_url: String,
}

impl OllamaProvider {
    pub fn new(base_url: String, timeout: Duration) -> Result<Self, ProviderError> {
        let client = Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|err| ProviderError::Unavailable(err.to_string()))?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
        })
    }
}

#[async_trait]
impl LlmProvider for OllamaProvider {
    fn id(&self) -> &'static str {
        "ollama"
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
        let response = self
            .client
            .post(format!("{}/api/chat", self.base_url))
            .json(&json!({
                "model": request.model,
                "messages": request.messages,
                "stream": false,
                "options": { "temperature": request.temperature }
            }))
            .send()
            .await
            .map_err(map_reqwest)?;
        let status = response.status();
        let body: serde_json::Value = response.json().await.map_err(map_reqwest)?;
        if !status.is_success() {
            return Err(normalise_status(status.as_u16(), &body));
        }
        let parsed: OllamaChat = serde_json::from_value(body.clone())
            .map_err(|err| ProviderError::Normalised(err.to_string()))?;
        let output = parsed.message.map(|m| m.content).unwrap_or_default();
        let prompt = request
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let reported = Some(TokenUsage {
            input_tokens: parsed.prompt_eval_count.unwrap_or(0),
            output_tokens: parsed.eval_count.unwrap_or(0),
            cached_tokens: 0,
            total_tokens: parsed.prompt_eval_count.unwrap_or(0) + parsed.eval_count.unwrap_or(0),
            estimated: parsed.prompt_eval_count.is_none(),
        });
        let usage = usage_from_text(&prompt, &output, reported);
        let price = ModelPrice::builtin("ollama", &request.model);
        Ok(ChatResponse {
            provider: "ollama".into(),
            model: request.model,
            output_text: output,
            estimated_cost: estimate_cost(&price, &usage),
            usage,
            latency_ms: started.elapsed().as_millis() as u64,
            raw: body,
        })
    }

    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse, ProviderError> {
        let mut vectors = Vec::new();
        for input in request.input {
            let response = self
                .client
                .post(format!("{}/api/embeddings", self.base_url))
                .json(&json!({"model": request.model, "prompt": input}))
                .send()
                .await
                .map_err(map_reqwest)?;
            let body: serde_json::Value = response.json().await.map_err(map_reqwest)?;
            let embedding = body
                .get("embedding")
                .and_then(|v| serde_json::from_value::<Vec<f32>>(v.clone()).ok())
                .unwrap_or_default();
            vectors.push(embedding);
        }
        Ok(EmbeddingResponse {
            provider: "ollama".into(),
            model: request.model,
            vectors,
            usage: TokenUsage::default(),
        })
    }
}

#[derive(Deserialize)]
struct OllamaChat {
    message: Option<OllamaMessage>,
    prompt_eval_count: Option<u32>,
    eval_count: Option<u32>,
}

#[derive(Deserialize)]
struct OllamaMessage {
    content: String,
}
