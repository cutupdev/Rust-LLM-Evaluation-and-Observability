use std::sync::Arc;
use std::time::Duration;

use domain::{EvaluationResult, EvaluationResultId, EvaluationRunId, MetricResult};
use providers::ProviderRouter;
use serde_json::{json, Value};
use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::judge::judge_response;
use crate::metrics::*;
use crate::rag::*;
use crate::semantic::{answer_relevance, context_relevance, embedding_similarity};

#[derive(Debug, Clone)]
pub struct EvaluationInput {
    pub input: String,
    pub output: String,
    pub expected_output: Option<String>,
    pub reference_context: Option<String>,
    pub metrics: Vec<String>,
    pub config: Value,
    pub latency_ms: Option<u64>,
    pub total_tokens: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct EvaluationOutput {
    pub metrics: Vec<MetricResult>,
    pub aggregate_score: f64,
    pub passed: bool,
    pub judge: Option<Value>,
}

#[derive(Clone)]
pub struct EvaluationEngine {
    router: ProviderRouter,
    concurrency: usize,
}

impl EvaluationEngine {
    pub fn new(router: ProviderRouter, concurrency: usize) -> Self {
        Self {
            router,
            concurrency: concurrency.max(1),
        }
    }

    pub async fn evaluate(&self, input: EvaluationInput) -> EvaluationOutput {
        evaluate_one(&self.router, input).await
    }

    pub async fn evaluate_batch(
        &self,
        inputs: Vec<EvaluationInput>,
        timeout_per_item: Duration,
    ) -> Vec<Result<EvaluationOutput, String>> {
        let semaphore = Arc::new(Semaphore::new(self.concurrency));
        let mut handles = Vec::new();
        for input in inputs {
            let permit = semaphore.clone();
            let engine = self.clone();
            handles.push(tokio::spawn(async move {
                let _guard = permit
                    .acquire_owned()
                    .await
                    .map_err(|err| err.to_string())?;
                timeout(timeout_per_item, engine.evaluate(input))
                    .await
                    .map_err(|_| "evaluation timed out".to_string())
            }));
        }
        let mut results = Vec::new();
        for handle in handles {
            results.push(handle.await.unwrap_or_else(|err| Err(err.to_string())));
        }
        results
    }
}

pub async fn evaluate_one(router: &ProviderRouter, input: EvaluationInput) -> EvaluationOutput {
    let expected = input.expected_output.clone().unwrap_or_default();
    let metrics = if input.metrics.is_empty() {
        domain::DEFAULT_METRICS
            .iter()
            .map(|item| item.to_string())
            .collect()
    } else {
        input.metrics.clone()
    };
    let mut results = Vec::new();
    for name in metrics {
        let metric = match name.as_str() {
            "exact_match" => exact_match(&input.output, &expected),
            "normalised_exact_match" => normalised_exact_match(&input.output, &expected),
            "contains_match" => contains_match(&input.output, &expected),
            "regex_validation" => regex_validation(
                &input.output,
                input
                    .config
                    .get("regex")
                    .and_then(Value::as_str)
                    .unwrap_or(".*"),
            ),
            "json_validity" => json_validity(&input.output),
            "json_schema_compliance" => json_schema_compliance(
                &input.output,
                input
                    .config
                    .get("schema")
                    .unwrap_or(&json!({"type":"object"})),
            ),
            "required_fields" | "required_field_validation" => {
                let fields = input
                    .config
                    .get("required_fields")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                required_fields(&input.output, &fields)
            }
            "response_length" | "response_length_validation" => response_length(
                &input.output,
                input
                    .config
                    .get("min_length")
                    .and_then(Value::as_u64)
                    .unwrap_or(1) as usize,
                input
                    .config
                    .get("max_length")
                    .and_then(Value::as_u64)
                    .unwrap_or(8_000) as usize,
            ),
            "token_usage_thresholds" | "token_usage_threshold" => token_threshold(
                input.total_tokens.unwrap_or(0),
                input
                    .config
                    .get("max_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(4_096) as u32,
            ),
            "latency_thresholds" | "latency_threshold" => latency_threshold(
                input.latency_ms.unwrap_or(0),
                input
                    .config
                    .get("max_latency_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(30_000),
            ),
            "rouge_l" => rouge_l(&input.output, &expected),
            "token_f1" | "token_level_f1" => token_f1(&input.output, &expected),
            "embedding_cosine_similarity" | "semantic_answer_similarity" => {
                embedding_similarity(
                    router,
                    input.config.get("provider").and_then(Value::as_str),
                    input
                        .config
                        .get("embedding_model")
                        .and_then(Value::as_str)
                        .unwrap_or("mock-embed"),
                    &input.output,
                    &expected,
                )
                .await
            }
            "answer_relevance" => answer_relevance(&input.input, &input.output),
            "context_relevance" => context_relevance(
                &input.input,
                input.reference_context.as_deref().unwrap_or(""),
            ),
            "context_precision" => context_precision(
                &input.output,
                &split_contexts(input.reference_context.as_deref()),
            ),
            "context_recall" => context_recall(
                &expected,
                &split_contexts(input.reference_context.as_deref()),
            ),
            "answer_faithfulness" => faithfulness(
                &input.output,
                input.reference_context.as_deref().unwrap_or(""),
            ),
            "retrieval_relevance" => retrieval_relevance(
                &input.input,
                &split_contexts(input.reference_context.as_deref()),
            ),
            "citation_correctness" => citation_correctness(
                &input.output,
                &split_contexts(input.reference_context.as_deref()),
            ),
            other => MetricResult {
                name: other.into(),
                score: 0.0,
                passed: false,
                threshold: None,
                details: json!({"error": "unknown metric"}),
                method: "unknown".into(),
            },
        };
        results.push(metric);
    }

    let mut judge_value = None;
    if input
        .config
        .get("enable_judge")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || input.metrics.iter().any(|m| m == "llm_judge")
    {
        let report = judge_response(
            router,
            input.config.get("judge_provider").and_then(Value::as_str),
            input
                .config
                .get("judge_model")
                .and_then(Value::as_str)
                .unwrap_or("mock-small"),
            &input.input,
            &input.output,
            input.reference_context.as_deref(),
        )
        .await;
        results.push(MetricResult {
            name: "llm_judge".into(),
            score: report.weighted_score,
            passed: report.weighted_score >= 0.6,
            threshold: Some(0.6),
            details: serde_json::to_value(&report).unwrap_or(json!({})),
            method: "llm_as_judge_estimate".into(),
        });
        judge_value = serde_json::to_value(&report).ok();
    }

    let aggregate = if results.is_empty() {
        0.0
    } else {
        results.iter().map(|item| item.score).sum::<f64>() / results.len() as f64
    };
    let threshold = input
        .config
        .get("pass_threshold")
        .and_then(Value::as_f64)
        .unwrap_or(0.6);
    EvaluationOutput {
        passed: aggregate >= threshold
            && results
                .iter()
                .all(|item| item.passed || item.threshold.is_none()),
        aggregate_score: aggregate,
        metrics: results,
        judge: judge_value,
    }
}

pub fn to_result(
    run_id: EvaluationRunId,
    input: &EvaluationInput,
    output: EvaluationOutput,
    hallucination: Option<Value>,
) -> EvaluationResult {
    EvaluationResult {
        id: EvaluationResultId::new(),
        run_id,
        input: input.input.clone(),
        output: input.output.clone(),
        expected_output: input.expected_output.clone(),
        passed: output.passed,
        aggregate_score: output.aggregate_score,
        metrics: output.metrics,
        hallucination,
        judge: output.judge,
        latency_ms: input.latency_ms.map(|v| v as i64),
        token_usage: input
            .total_tokens
            .map(|tokens| json!({"total_tokens": tokens})),
        estimated_cost: None,
        created_at: chrono::Utc::now(),
    }
}

fn split_contexts(context: Option<&str>) -> Vec<String> {
    context
        .unwrap_or("")
        .split("\n\n")
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}
