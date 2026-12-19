use std::time::{Duration, Instant};

use anyhow::Context;
use config::AppConfig;
use domain::{
    BatchEvaluationRequest, CreateEvaluationRequest, EvaluationRunId, ExperimentId, JobKind,
    JobStatus,
};
use evaluation::{to_result, EvaluationEngine, EvaluationInput};
use persistence::{connect_postgres, connect_redis, migrate, JobStore, Store};
use providers::{ChatMessage, ChatRequest, ProviderRouter};
use serde_json::{json, Value};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use uuid::Uuid;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = AppConfig::from_env().context("config")?;
    observability::init(&config);
    let pool = connect_postgres(&config.database_url).await?;
    migrate(&pool).await?;
    let redis = connect_redis(&config.redis_url).await?;
    redis.ensure_group("jobs", "workers").await?;

    let shutdown = CancellationToken::new();
    let shutdown_clone = shutdown.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        shutdown_clone.cancel();
    });

    let worker_id = format!("worker-{}", Uuid::now_v7());
    let store = Store::new(pool.clone());
    let jobs = JobStore::new(pool);
    let providers = ProviderRouter::from_config(&config)?;
    let engine = EvaluationEngine::new(providers.clone(), config.evaluation_concurrency);
    let semaphore = std::sync::Arc::new(Semaphore::new(config.worker_concurrency.max(1)));

    info!(%worker_id, "evaluation worker started");
    let mut recover_ticks = tokio::time::interval(Duration::from_secs(15));

    loop {
        tokio::select! {
            _ = shutdown.cancelled() => {
                info!("worker shutting down");
                break;
            }
            _ = recover_ticks.tick() => {
                redis.heartbeat(&worker_id, 20).await.ok();
                if let Ok(stale) = jobs.recover_stale(45).await {
                    for job in stale {
                        let _ = redis.xadd_job("jobs", &job.id.to_string(), job.kind.as_str()).await;
                    }
                }
                if let Ok(retries) = jobs.due_retries().await {
                    for job in retries {
                        let _ = redis.xadd_job("jobs", &job.id.to_string(), job.kind.as_str()).await;
                    }
                }
                if let Ok(depth) = redis.stream_len("jobs").await {
                    observability::record_evaluation_queue_depth(depth as f64);
                }
                let _ = store.apply_retention(config.trace_retention_days, config.evaluation_retention_days).await;
            }
            message = redis.xread_group("jobs", "workers", &worker_id, 1, 2000) => {
                let entries = message.unwrap_or_default();
                for (entry_id, job_id, _kind) in entries {
                    let permit = semaphore.clone().acquire_owned().await?;
                    let jobs = jobs.clone();
                    let store = store.clone();
                    let redis = redis.clone();
                    let engine = engine.clone();
                    let providers = providers.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        if let Err(err) = process_job(&jobs, &store, &engine, &providers, &job_id).await {
                            error!(%job_id, error = %err, "job failed");
                        }
                        let _ = redis.xack("jobs", "workers", &entry_id).await;
                    });
                }
            }
        }
    }
    Ok(())
}

async fn process_job(
    jobs: &JobStore,
    store: &Store,
    engine: &EvaluationEngine,
    providers: &ProviderRouter,
    job_id: &str,
) -> anyhow::Result<()> {
    let id = domain::JobId::from(Uuid::parse_str(job_id)?);
    let Some(job) = jobs.claim(id).await? else {
        return Ok(());
    };
    if job.status == JobStatus::Cancelled {
        return Ok(());
    }
    let started = Instant::now();
    jobs.heartbeat(id).await?;
    let result = match job.kind {
        JobKind::Evaluation => {
            run_evaluation(
                store,
                engine,
                &job.payload,
                job.organisation_id,
                job.project_id,
            )
            .await
        }
        JobKind::BatchExperiment => {
            run_experiment(store, engine, providers, &job.payload, job.organisation_id).await
        }
        JobKind::TraceAggregation | JobKind::Retention => Ok(()),
    };
    observability::record_job_duration(job.kind.as_str(), started.elapsed().as_secs_f64());
    match result {
        Ok(()) => {
            jobs.succeed(id).await?;
            Ok(())
        }
        Err(err) => {
            let status = jobs.fail(id, &err.to_string()).await?;
            if status == JobStatus::DeadLetter {
                warn!(%job_id, "job moved to dead letter");
            }
            Err(err)
        }
    }
}

async fn run_evaluation(
    store: &Store,
    engine: &EvaluationEngine,
    payload: &Value,
    organisation_id: domain::OrganisationId,
    project_id: domain::ProjectId,
) -> anyhow::Result<()> {
    let run_id = payload
        .get("run_id")
        .and_then(Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
        .map(EvaluationRunId::from)
        .ok_or_else(|| anyhow::anyhow!("missing run_id"))?;
    let run = store.get_evaluation_run(organisation_id, run_id).await?;
    if run.status == "cancelled" {
        return Ok(());
    }
    store.set_evaluation_status(run_id, "running", None).await?;

    let mut items = Vec::new();
    if let Some(batch) = payload.get("batch") {
        let batch: BatchEvaluationRequest = serde_json::from_value(batch.clone())?;
        if let Some(version_id) = batch.dataset_version_id {
            let (_version, dataset_items) = store
                .get_dataset_version(organisation_id, domain::DatasetVersionId::from(version_id))
                .await?;
            for item in dataset_items {
                items.push(CreateEvaluationRequest {
                    input: item.input,
                    output: item.expected_output.clone().unwrap_or_default(),
                    expected_output: item.expected_output,
                    reference_context: item.reference_context,
                    metrics: batch.metrics.clone(),
                    config: batch.config.clone(),
                    idempotency_key: None,
                });
            }
        } else {
            items = batch.items;
        }
    } else if let Some(raw_items) = payload.get("items").and_then(Value::as_array) {
        for item in raw_items {
            items.push(serde_json::from_value(item.clone())?);
        }
    }

    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut scores = Vec::new();
    for item in items {
        let current = store.get_evaluation_run(organisation_id, run_id).await?;
        if current.status == "cancelled" {
            return Ok(());
        }
        let eval_input = EvaluationInput {
            input: item.input.clone(),
            output: item.output.clone(),
            expected_output: item.expected_output.clone(),
            reference_context: item.reference_context.clone(),
            metrics: item.metrics.clone().unwrap_or_default(),
            config: item.config.clone().unwrap_or_else(|| json!({})),
            latency_ms: None,
            total_tokens: None,
        };
        let output = engine.evaluate(eval_input.clone()).await;
        let hallucination = hallucination::detect_hallucinations(
            &item.output,
            item.reference_context.as_deref(),
            &[],
            0.35,
        );
        if output.passed {
            passed += 1;
        } else {
            failed += 1;
        }
        scores.push(output.aggregate_score);
        let result = to_result(
            run_id,
            &eval_input,
            output,
            serde_json::to_value(hallucination).ok(),
        );
        store
            .insert_evaluation_result(
                organisation_id,
                project_id,
                &result,
                item.reference_context.as_deref(),
            )
            .await?;
    }
    let mean = if scores.is_empty() {
        0.0
    } else {
        scores.iter().sum::<f64>() / scores.len() as f64
    };
    let status = if failed == 0 {
        "succeeded"
    } else if passed == 0 {
        "failed"
    } else {
        "partial"
    };
    store
        .set_evaluation_status(
            run_id,
            status,
            Some(json!({"passed": passed, "failed": failed, "mean_score": mean})),
        )
        .await?;
    Ok(())
}

async fn run_experiment(
    store: &Store,
    engine: &EvaluationEngine,
    providers: &ProviderRouter,
    payload: &Value,
    organisation_id: domain::OrganisationId,
) -> anyhow::Result<()> {
    let experiment_id = payload
        .get("experiment_id")
        .and_then(Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
        .map(ExperimentId::from)
        .ok_or_else(|| anyhow::anyhow!("missing experiment_id"))?;
    let experiment = store.get_experiment(organisation_id, experiment_id).await?;
    if experiment.status == "cancelled" {
        return Ok(());
    }
    store
        .set_experiment_status(experiment_id, "running")
        .await?;
    let (_version, items) = store
        .get_dataset_version(organisation_id, experiment.dataset_version_id)
        .await?;
    let provider = experiment
        .model_config
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("mock");
    let model = experiment
        .model_config
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("mock-small");
    let temperature = experiment
        .model_config
        .get("temperature")
        .and_then(Value::as_f64)
        .unwrap_or(0.0) as f32;

    let mut prompt_template = "{{input}}".to_string();
    if let Some(prompt_version_id) = experiment.prompt_version_id {
        prompt_template = store
            .get_prompt_version(organisation_id, prompt_version_id)
            .await?
            .template;
    }

    let mut scores = Vec::new();
    let mut latencies = Vec::new();
    let mut failures = 0usize;
    let mut total_cost = rust_decimal::Decimal::ZERO;
    let mut input_tokens = 0i32;
    let mut output_tokens = 0i32;

    for item in items {
        let current = store.get_experiment(organisation_id, experiment_id).await?;
        if current.status == "cancelled" {
            return Ok(());
        }
        let rendered = persistence::render_prompt(
            &prompt_template,
            &json!({"input": item.input, "question": item.input}),
        )
        .unwrap_or_else(|_| item.input.clone());
        match providers
            .chat_with_fallback(
                Some(provider),
                Some("mock"),
                ChatRequest {
                    model: model.into(),
                    messages: vec![ChatMessage {
                        role: "user".into(),
                        content: rendered,
                    }],
                    temperature: Some(temperature),
                    max_tokens: Some(512),
                    timeout_ms: None,
                },
            )
            .await
        {
            Ok(chat) => {
                let eval_input = EvaluationInput {
                    input: item.input.clone(),
                    output: chat.output_text.clone(),
                    expected_output: item.expected_output.clone(),
                    reference_context: item.reference_context.clone(),
                    metrics: experiment
                        .evaluation_config
                        .get("metrics")
                        .and_then(Value::as_array)
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(Value::as_str)
                                .map(ToOwned::to_owned)
                                .collect()
                        })
                        .unwrap_or_default(),
                    config: experiment.evaluation_config.clone(),
                    latency_ms: Some(chat.latency_ms),
                    total_tokens: Some(chat.usage.total_tokens),
                };
                let output = engine.evaluate(eval_input).await;
                scores.push(output.aggregate_score);
                latencies.push(chat.latency_ms as f64);
                total_cost += chat.estimated_cost;
                input_tokens += chat.usage.input_tokens as i32;
                output_tokens += chat.usage.output_tokens as i32;
                store
                    .record_usage(
                        organisation_id,
                        experiment.project_id,
                        &chat.provider,
                        &chat.model,
                        chat.usage.input_tokens as i32,
                        chat.usage.output_tokens as i32,
                        chat.usage.cached_tokens as i32,
                        chat.usage.estimated,
                        chat.estimated_cost,
                        Some("2026-01"),
                    )
                    .await?;
                store
                    .insert_experiment_result(
                        organisation_id,
                        experiment_id,
                        Some(item.id.as_uuid()),
                        None,
                        Some(&chat.output_text),
                        json!({"aggregate": output.aggregate_score, "passed": output.passed}),
                        Some(chat.latency_ms as i64),
                        Some(chat.usage.input_tokens as i32),
                        Some(chat.usage.output_tokens as i32),
                        Some(chat.estimated_cost),
                        "succeeded",
                        None,
                    )
                    .await?;
            }
            Err(err) => {
                failures += 1;
                store
                    .insert_experiment_result(
                        organisation_id,
                        experiment_id,
                        Some(item.id.as_uuid()),
                        None,
                        None,
                        json!({}),
                        None,
                        None,
                        None,
                        None,
                        "failed",
                        Some(&err.to_string()),
                    )
                    .await?;
            }
        }
    }

    let total = scores.len() + failures;
    let mean = if scores.is_empty() {
        0.0
    } else {
        scores.iter().sum::<f64>() / scores.len() as f64
    };
    store
        .finish_experiment(
            experiment_id,
            if failures == 0 {
                "succeeded"
            } else {
                "partial"
            },
            json!({"mean": mean, "count": scores.len()}),
            json!({
                "p50": experiments::percentile(latencies.clone(), 0.50),
                "p95": experiments::percentile(latencies.clone(), 0.95),
                "p99": experiments::percentile(latencies, 0.99),
            }),
            json!({"input_tokens": input_tokens, "output_tokens": output_tokens}),
            total_cost,
            if total == 0 {
                0.0
            } else {
                failures as f64 / total as f64
            },
        )
        .await?;
    Ok(())
}
