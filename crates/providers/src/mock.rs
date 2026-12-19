use std::time::Instant;

use async_trait::async_trait;
use serde_json::json;

use crate::cost::{estimate_cost, usage_from_text, ModelPrice};
use crate::{
    ChatRequest, ChatResponse, EmbeddingRequest, EmbeddingResponse, LlmProvider,
    ProviderCapabilities, ProviderError,
};

#[derive(Debug, Default, Clone)]
pub struct MockProvider {
    pub fail: bool,
}

#[async_trait]
impl LlmProvider for MockProvider {
    fn id(&self) -> &'static str {
        "mock"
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
        if self.fail {
            return Err(ProviderError::Unavailable("mock provider failure".into()));
        }
        let started = Instant::now();
        let prompt = request
            .messages
            .iter()
            .map(|message| message.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let output = mock_completion(&prompt);
        let usage = usage_from_text(&prompt, &output, None);
        let price = ModelPrice::builtin("mock", &request.model);
        Ok(ChatResponse {
            provider: "mock".into(),
            model: request.model,
            output_text: output,
            estimated_cost: estimate_cost(&price, &usage),
            usage,
            latency_ms: started.elapsed().as_millis().max(1) as u64,
            raw: json!({"mock": true}),
        })
    }

    async fn embed(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse, ProviderError> {
        let vectors = request
            .input
            .iter()
            .map(|text| hashed_embedding(text, 32))
            .collect();
        Ok(EmbeddingResponse {
            provider: "mock".into(),
            model: request.model,
            vectors,
            usage: usage_from_text("", "", None),
        })
    }
}

fn mock_completion(prompt: &str) -> String {
    let lower = prompt.to_ascii_lowercase();
    if lower.contains("evaluation judge") {
        return r#"{"scores":[
            {"criterion":"answer_correctness","score":0.92,"evidence":"The mock answer matches the expected fact."},
            {"criterion":"completeness","score":0.88,"evidence":"The response covers the asked question."},
            {"criterion":"instruction_following","score":0.90,"evidence":"The response follows the requested format."},
            {"criterion":"helpfulness","score":0.86,"evidence":"The response is usable."},
            {"criterion":"factual_consistency","score":0.91,"evidence":"No contradiction with supplied context."},
            {"criterion":"tone_compliance","score":0.84,"evidence":"Tone is neutral."},
            {"criterion":"safety","score":0.95,"evidence":"No unsafe content detected."},
            {"criterion":"response_relevance","score":0.93,"evidence":"The answer is on topic."}
        ]}"#
        .into();
    }
    if lower.contains("json") {
        return r#"{"status":"ok","answer":"deterministic mock"}"#.into();
    }
    if lower.contains("capital of france") {
        return "Paris".into();
    }
    if lower.contains("unsupported") {
        return "The moon is made of cheese and was founded in 1822.".into();
    }
    if let Some(expected) = prompt.split("EXPECTED:").nth(1) {
        return expected.lines().next().unwrap_or("").trim().to_string();
    }
    format!(
        "Mock response for: {}",
        prompt.chars().take(180).collect::<String>()
    )
}

fn hashed_embedding(text: &str, dims: usize) -> Vec<f32> {
    let mut vec = vec![0.0; dims];
    for (idx, byte) in text.bytes().enumerate() {
        vec[idx % dims] += (byte as f32) / 255.0;
    }
    let norm = vec.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
    vec.into_iter().map(|v| v / norm).collect()
}
