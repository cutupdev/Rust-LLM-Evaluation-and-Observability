use chrono::{DateTime, Utc};
use domain::*;
use rust_decimal::Decimal;
use serde_json::Value;
use uuid::Uuid;

use crate::{PersistenceError, Store};

impl Store {
    pub async fn create_evaluation_run(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        mode: &str,
        config: Value,
        idempotency_key: Option<String>,
    ) -> Result<EvaluationRun, PersistenceError> {
        if let Some(key) = idempotency_key.as_deref() {
            if let Some(existing) = sqlx::query_as::<_, EvalRunRow>(
                "SELECT * FROM evaluation_runs WHERE project_id = $1 AND idempotency_key = $2",
            )
            .bind(project_id.as_uuid())
            .bind(key)
            .fetch_optional(&self.pool)
            .await?
            {
                return Ok(existing.into());
            }
        }
        let id = EvaluationRunId::new();
        sqlx::query(
            r#"
            INSERT INTO evaluation_runs (id, organisation_id, project_id, status, mode, config, idempotency_key)
            VALUES ($1,$2,$3,'queued',$4,$5,$6)
            "#,
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(mode)
        .bind(config)
        .bind(idempotency_key)
        .execute(&self.pool)
        .await?;
        self.get_evaluation_run(organisation_id, id).await
    }

    pub async fn get_evaluation_run(
        &self,
        organisation_id: OrganisationId,
        run_id: EvaluationRunId,
    ) -> Result<EvaluationRun, PersistenceError> {
        let row = sqlx::query_as::<_, EvalRunRow>(
            "SELECT * FROM evaluation_runs WHERE id = $1 AND organisation_id = $2",
        )
        .bind(run_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DomainError::NotFound("evaluation not found".into()))?;
        Ok(row.into())
    }

    pub async fn list_evaluation_runs(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        limit: i64,
        cursor: Option<Uuid>,
    ) -> Result<Page<EvaluationRun>, PersistenceError> {
        let rows = sqlx::query_as::<_, EvalRunRow>(
            r#"
            SELECT * FROM evaluation_runs
            WHERE organisation_id = $1 AND project_id = $2 AND ($3::uuid IS NULL OR id < $3)
            ORDER BY id DESC
            LIMIT $4
            "#,
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(cursor)
        .bind(limit + 1)
        .fetch_all(&self.pool)
        .await?;
        let mut items: Vec<EvaluationRun> = rows.into_iter().map(Into::into).collect();
        let next = if items.len() as i64 > limit {
            items.pop();
            items.last().map(|item| encode_cursor(item.id.as_uuid()))
        } else {
            None
        };
        Ok(Page::new(items, next))
    }

    pub async fn set_evaluation_status(
        &self,
        run_id: EvaluationRunId,
        status: &str,
        summary: Option<Value>,
    ) -> Result<(), PersistenceError> {
        sqlx::query(
            r#"
            UPDATE evaluation_runs
            SET status = $2,
                summary = COALESCE($3, summary),
                started_at = CASE WHEN $2 = 'running' THEN NOW() ELSE started_at END,
                finished_at = CASE WHEN $2 IN ('succeeded','failed','cancelled','partial') THEN NOW() ELSE finished_at END
            WHERE id = $1
            "#,
        )
        .bind(run_id.as_uuid())
        .bind(status)
        .bind(summary)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn insert_evaluation_result(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        result: &EvaluationResult,
        reference_context: Option<&str>,
    ) -> Result<(), PersistenceError> {
        sqlx::query(
            r#"
            INSERT INTO evaluation_results (
                id, organisation_id, project_id, run_id, input, output, expected_output, reference_context,
                passed, aggregate_score, hallucination, judge, latency_ms, token_usage, estimated_cost
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)
            "#,
        )
        .bind(result.id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(result.run_id.as_uuid())
        .bind(&result.input)
        .bind(&result.output)
        .bind(&result.expected_output)
        .bind(reference_context)
        .bind(result.passed)
        .bind(result.aggregate_score)
        .bind(&result.hallucination)
        .bind(&result.judge)
        .bind(result.latency_ms)
        .bind(&result.token_usage)
        .bind(result.estimated_cost)
        .execute(&self.pool)
        .await?;
        for metric in &result.metrics {
            sqlx::query(
                r#"
                INSERT INTO evaluation_metrics (id, organisation_id, result_id, name, score, passed, threshold, method, details)
                VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
                "#,
            )
            .bind(Uuid::now_v7())
            .bind(organisation_id.as_uuid())
            .bind(result.id.as_uuid())
            .bind(&metric.name)
            .bind(metric.score)
            .bind(metric.passed)
            .bind(metric.threshold)
            .bind(&metric.method)
            .bind(&metric.details)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    pub async fn list_evaluation_results(
        &self,
        organisation_id: OrganisationId,
        run_id: EvaluationRunId,
    ) -> Result<Vec<EvaluationResult>, PersistenceError> {
        let rows = sqlx::query_as::<_, EvalResultRow>(
            "SELECT * FROM evaluation_results WHERE organisation_id = $1 AND run_id = $2 ORDER BY created_at",
        )
        .bind(organisation_id.as_uuid())
        .bind(run_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        let mut results = Vec::new();
        for row in rows {
            let metrics = sqlx::query_as::<_, MetricRow>(
                "SELECT * FROM evaluation_metrics WHERE result_id = $1",
            )
            .bind(row.id)
            .fetch_all(&self.pool)
            .await?;
            results.push(EvaluationResult {
                id: EvaluationResultId::from(row.id),
                run_id: EvaluationRunId::from(row.run_id),
                input: row.input,
                output: row.output,
                expected_output: row.expected_output,
                passed: row.passed,
                aggregate_score: row.aggregate_score,
                metrics: metrics.into_iter().map(Into::into).collect(),
                hallucination: row.hallucination,
                judge: row.judge,
                latency_ms: row.latency_ms,
                token_usage: row.token_usage,
                estimated_cost: row.estimated_cost,
                created_at: row.created_at,
            });
        }
        Ok(results)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_usage(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        provider: &str,
        model: &str,
        input_tokens: i32,
        output_tokens: i32,
        cached_tokens: i32,
        estimated: bool,
        cost: Decimal,
        pricing_version: Option<&str>,
    ) -> Result<(), PersistenceError> {
        sqlx::query(
            r#"
            INSERT INTO usage_records (
                id, organisation_id, project_id, provider, model, input_tokens, output_tokens,
                cached_tokens, total_tokens, estimated, cost, pricing_version
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(provider)
        .bind(model)
        .bind(input_tokens)
        .bind(output_tokens)
        .bind(cached_tokens)
        .bind(input_tokens + output_tokens)
        .bind(estimated)
        .bind(cost)
        .bind(pricing_version)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct EvalRunRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    status: String,
    mode: String,
    config: Value,
    summary: Value,
    idempotency_key: Option<String>,
    created_at: DateTime<Utc>,
    started_at: Option<DateTime<Utc>>,
    finished_at: Option<DateTime<Utc>>,
}

impl From<EvalRunRow> for EvaluationRun {
    fn from(row: EvalRunRow) -> Self {
        Self {
            id: EvaluationRunId::from(row.id),
            project_id: ProjectId::from(row.project_id),
            status: row.status,
            mode: row.mode,
            config: row.config,
            summary: row.summary,
            created_at: row.created_at,
            started_at: row.started_at,
            finished_at: row.finished_at,
        }
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct EvalResultRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    run_id: Uuid,
    input: String,
    output: String,
    expected_output: Option<String>,
    reference_context: Option<String>,
    passed: bool,
    aggregate_score: f64,
    hallucination: Option<Value>,
    judge: Option<Value>,
    latency_ms: Option<i64>,
    token_usage: Option<Value>,
    estimated_cost: Option<Decimal>,
    created_at: DateTime<Utc>,
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct MetricRow {
    id: Uuid,
    organisation_id: Uuid,
    result_id: Uuid,
    name: String,
    score: f64,
    passed: bool,
    threshold: Option<f64>,
    method: String,
    details: Value,
}

impl From<MetricRow> for MetricResult {
    fn from(row: MetricRow) -> Self {
        Self {
            name: row.name,
            score: row.score,
            passed: row.passed,
            threshold: row.threshold,
            details: row.details,
            method: row.method,
        }
    }
}
