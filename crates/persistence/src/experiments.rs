use chrono::{DateTime, Utc};
use domain::*;
use rust_decimal::Decimal;
use serde_json::Value;
use uuid::Uuid;

use crate::{PersistenceError, Store};

impl Store {
    pub async fn create_experiment(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        req: &CreateExperimentRequest,
    ) -> Result<Experiment, PersistenceError> {
        let id = ExperimentId::new();
        sqlx::query(
            r#"
            INSERT INTO experiments (
                id, organisation_id, project_id, name, dataset_version_id, prompt_version_id,
                baseline_experiment_id, status, model_config, evaluation_config, retrieval_config
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,'queued',$8,$9,$10)
            "#,
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(&req.name)
        .bind(req.dataset_version_id)
        .bind(req.prompt_version_id)
        .bind(req.baseline_experiment_id)
        .bind(&req.model_config)
        .bind(&req.evaluation_config)
        .bind(
            req.retrieval_config
                .clone()
                .unwrap_or_else(|| serde_json::json!({})),
        )
        .execute(&self.pool)
        .await?;
        self.mark_version_immutable(DatasetVersionId::from(req.dataset_version_id))
            .await?;
        self.get_experiment(organisation_id, id).await
    }

    pub async fn list_experiments(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
    ) -> Result<Vec<Experiment>, PersistenceError> {
        let rows = sqlx::query_as::<_, ExperimentRow>(
            "SELECT * FROM experiments WHERE organisation_id = $1 AND project_id = $2 ORDER BY created_at DESC",
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_experiment(
        &self,
        organisation_id: OrganisationId,
        experiment_id: ExperimentId,
    ) -> Result<Experiment, PersistenceError> {
        let row = sqlx::query_as::<_, ExperimentRow>(
            "SELECT * FROM experiments WHERE id = $1 AND organisation_id = $2",
        )
        .bind(experiment_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DomainError::NotFound("experiment not found".into()))?;
        Ok(row.into())
    }

    pub async fn set_experiment_status(
        &self,
        experiment_id: ExperimentId,
        status: &str,
    ) -> Result<(), PersistenceError> {
        sqlx::query("UPDATE experiments SET status = $2, updated_at = NOW() WHERE id = $1")
            .bind(experiment_id.as_uuid())
            .bind(status)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn finish_experiment(
        &self,
        experiment_id: ExperimentId,
        status: &str,
        aggregate_scores: Value,
        latency_stats: Value,
        token_usage: Value,
        estimated_cost: Decimal,
        failure_rate: f64,
    ) -> Result<(), PersistenceError> {
        sqlx::query(
            r#"
            UPDATE experiments
            SET status = $2, aggregate_scores = $3, latency_stats = $4, token_usage = $5,
                estimated_cost = $6, failure_rate = $7, updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(experiment_id.as_uuid())
        .bind(status)
        .bind(aggregate_scores)
        .bind(latency_stats)
        .bind(token_usage)
        .bind(estimated_cost)
        .bind(failure_rate)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn insert_experiment_result(
        &self,
        organisation_id: OrganisationId,
        experiment_id: ExperimentId,
        dataset_item_id: Option<Uuid>,
        evaluation_result_id: Option<Uuid>,
        output: Option<&str>,
        scores: Value,
        latency_ms: Option<i64>,
        input_tokens: Option<i32>,
        output_tokens: Option<i32>,
        estimated_cost: Option<Decimal>,
        status: &str,
        error: Option<&str>,
    ) -> Result<(), PersistenceError> {
        sqlx::query(
            r#"
            INSERT INTO experiment_results (
                id, organisation_id, experiment_id, dataset_item_id, evaluation_result_id, output, scores,
                latency_ms, input_tokens, output_tokens, estimated_cost, status, error
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(organisation_id.as_uuid())
        .bind(experiment_id.as_uuid())
        .bind(dataset_item_id)
        .bind(evaluation_result_id)
        .bind(output)
        .bind(scores)
        .bind(latency_ms)
        .bind(input_tokens)
        .bind(output_tokens)
        .bind(estimated_cost)
        .bind(status)
        .bind(error)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_experiment_results(
        &self,
        organisation_id: OrganisationId,
        experiment_id: ExperimentId,
    ) -> Result<Vec<Value>, PersistenceError> {
        let rows = sqlx::query_as::<_, ExperimentResultRow>(
            "SELECT * FROM experiment_results WHERE organisation_id = $1 AND experiment_id = $2 ORDER BY created_at",
        )
        .bind(organisation_id.as_uuid())
        .bind(experiment_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                serde_json::json!({
                    "id": row.id,
                    "dataset_item_id": row.dataset_item_id,
                    "evaluation_result_id": row.evaluation_result_id,
                    "output": row.output,
                    "scores": row.scores,
                    "latency_ms": row.latency_ms,
                    "input_tokens": row.input_tokens,
                    "output_tokens": row.output_tokens,
                    "estimated_cost": row.estimated_cost,
                    "status": row.status,
                    "error": row.error,
                    "created_at": row.created_at,
                })
            })
            .collect())
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct ExperimentRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    name: String,
    dataset_version_id: Uuid,
    prompt_version_id: Option<Uuid>,
    baseline_experiment_id: Option<Uuid>,
    status: String,
    model_config: Value,
    evaluation_config: Value,
    retrieval_config: Value,
    aggregate_scores: Value,
    latency_stats: Value,
    token_usage: Value,
    estimated_cost: Decimal,
    failure_rate: f64,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<ExperimentRow> for Experiment {
    fn from(row: ExperimentRow) -> Self {
        Self {
            id: ExperimentId::from(row.id),
            project_id: ProjectId::from(row.project_id),
            name: row.name,
            dataset_version_id: DatasetVersionId::from(row.dataset_version_id),
            prompt_version_id: row.prompt_version_id.map(PromptVersionId::from),
            baseline_experiment_id: row.baseline_experiment_id.map(ExperimentId::from),
            status: row.status,
            model_config: row.model_config,
            evaluation_config: row.evaluation_config,
            retrieval_config: row.retrieval_config,
            aggregate_scores: row.aggregate_scores,
            latency_stats: row.latency_stats,
            token_usage: row.token_usage,
            estimated_cost: row.estimated_cost,
            failure_rate: row.failure_rate,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct ExperimentResultRow {
    id: Uuid,
    organisation_id: Uuid,
    experiment_id: Uuid,
    dataset_item_id: Option<Uuid>,
    evaluation_result_id: Option<Uuid>,
    output: Option<String>,
    scores: Value,
    latency_ms: Option<i64>,
    input_tokens: Option<i32>,
    output_tokens: Option<i32>,
    estimated_cost: Option<Decimal>,
    status: String,
    error: Option<String>,
    created_at: DateTime<Utc>,
}
