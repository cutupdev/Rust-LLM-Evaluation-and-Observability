use domain::MetricResult;
use providers::{EmbeddingRequest, ProviderRouter};

use crate::metrics::cosine_similarity;

pub async fn embedding_similarity(
    router: &ProviderRouter,
    provider: Option<&str>,
    model: &str,
    output: &str,
    expected: &str,
) -> MetricResult {
    match router
        .embed(
            provider,
            EmbeddingRequest {
                model: model.into(),
                input: vec![output.into(), expected.into()],
            },
        )
        .await
    {
        Ok(response) if response.vectors.len() == 2 => {
            let score = cosine_similarity(&response.vectors[0], &response.vectors[1]);
            MetricResult {
                name: "embedding_cosine_similarity".into(),
                score,
                passed: score >= 0.75,
                threshold: Some(0.75),
                details: serde_json::json!({"dims": response.vectors[0].len()}),
                method: "semantic".into(),
            }
        }
        Ok(_) | Err(_) => MetricResult {
            name: "embedding_cosine_similarity".into(),
            score: 0.0,
            passed: false,
            threshold: Some(0.75),
            details: serde_json::json!({"error": "embedding unavailable"}),
            method: "semantic".into(),
        },
    }
}

pub fn lexical_overlap(a: &str, b: &str) -> f64 {
    crate::metrics::token_f1(a, b).score
}

pub fn answer_relevance(question: &str, answer: &str) -> MetricResult {
    let score = lexical_overlap(question, answer);
    MetricResult {
        name: "answer_relevance".into(),
        score,
        passed: score >= 0.1,
        threshold: Some(0.1),
        details: serde_json::json!({"note": "lexical overlap proxy; embedding similarity is preferred when available"}),
        method: "semantic".into(),
    }
}

pub fn context_relevance(question: &str, context: &str) -> MetricResult {
    let score = lexical_overlap(question, context);
    MetricResult {
        name: "context_relevance".into(),
        score,
        passed: score >= 0.05,
        threshold: Some(0.05),
        details: serde_json::json!({}),
        method: "semantic".into(),
    }
}
