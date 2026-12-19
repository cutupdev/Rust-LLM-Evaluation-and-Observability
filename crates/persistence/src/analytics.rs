use domain::*;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{PersistenceError, Store};

impl Store {
    pub async fn analytics_overview(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
    ) -> Result<AnalyticsOverview, PersistenceError> {
        let total_requests: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM traces WHERE organisation_id = $1 AND project_id = $2",
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_one(&self.pool)
        .await?;
        let failure_rate: f64 = sqlx::query_scalar(
            r#"
            SELECT COALESCE(AVG(CASE WHEN status <> 'ok' THEN 1.0 ELSE 0.0 END), 0)::float8
            FROM traces WHERE organisation_id = $1 AND project_id = $2
            "#,
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_one(&self.pool)
        .await?;
        let average_evaluation_score: f64 = sqlx::query_scalar(
            "SELECT COALESCE(AVG(aggregate_score), 0)::float8 FROM evaluation_results WHERE organisation_id = $1 AND project_id = $2",
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_one(&self.pool)
        .await?;
        let hallucination_rate: f64 = sqlx::query_scalar(
            r#"
            SELECT COALESCE(AVG(CASE WHEN (hallucination->>'groundedness')::float < 0.6 THEN 1.0 ELSE 0.0 END), 0)::float8
            FROM evaluation_results
            WHERE organisation_id = $1 AND project_id = $2 AND hallucination IS NOT NULL
            "#,
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_one(&self.pool)
        .await?;
        let percentiles = sqlx::query_as::<_, (Option<f64>, Option<f64>, Option<f64>)>(
            r#"
            SELECT
              percentile_cont(0.50) WITHIN GROUP (ORDER BY duration_ms)::float8,
              percentile_cont(0.95) WITHIN GROUP (ORDER BY duration_ms)::float8,
              percentile_cont(0.99) WITHIN GROUP (ORDER BY duration_ms)::float8
            FROM traces
            WHERE organisation_id = $1 AND project_id = $2 AND duration_ms IS NOT NULL
            "#,
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_one(&self.pool)
        .await?;
        let total_tokens: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(total_tokens), 0) FROM usage_records WHERE organisation_id = $1 AND project_id = $2",
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_one(&self.pool)
        .await?;
        let estimated_cost: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(cost), 0) FROM usage_records WHERE organisation_id = $1 AND project_id = $2",
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_one(&self.pool)
        .await?;
        let usage_rows = sqlx::query_as::<_, (String, String, i64, i64, Decimal)>(
            r#"
            SELECT provider, model, COUNT(*)::bigint, COALESCE(SUM(total_tokens),0)::bigint, COALESCE(SUM(cost),0)
            FROM usage_records
            WHERE organisation_id = $1 AND project_id = $2
            GROUP BY provider, model
            ORDER BY COUNT(*) DESC
            "#,
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;

        Ok(AnalyticsOverview {
            total_requests,
            average_evaluation_score,
            hallucination_rate,
            failure_rate,
            p50_latency_ms: percentiles.0.unwrap_or(0.0),
            p95_latency_ms: percentiles.1.unwrap_or(0.0),
            p99_latency_ms: percentiles.2.unwrap_or(0.0),
            total_tokens,
            estimated_cost,
            model_usage: usage_rows
                .into_iter()
                .map(|(provider, model, requests, tokens, cost)| ModelUsage {
                    provider,
                    model,
                    requests,
                    tokens,
                    cost,
                })
                .collect(),
        })
    }

    pub async fn analytics_series(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        kind: &str,
    ) -> Result<Value, PersistenceError> {
        match kind {
            "latency" => {
                let rows = sqlx::query_as::<_, (chrono::DateTime<chrono::Utc>, Option<f64>)>(
                    r#"
                    SELECT date_trunc('hour', started_at) AS bucket, AVG(duration_ms)::float8
                    FROM traces
                    WHERE organisation_id = $1 AND project_id = $2
                    GROUP BY 1 ORDER BY 1
                    "#,
                )
                .bind(organisation_id.as_uuid())
                .bind(project_id.as_uuid())
                .fetch_all(&self.pool)
                .await?;
                Ok(json!(rows
                    .into_iter()
                    .map(|(bucket, avg)| json!({"bucket": bucket, "avg_latency_ms": avg.unwrap_or(0.0)}))
                    .collect::<Vec<_>>()))
            }
            "token-usage" => {
                let rows = sqlx::query_as::<_, (chrono::DateTime<chrono::Utc>, i64, i64)>(
                    r#"
                    SELECT date_trunc('day', created_at), COALESCE(SUM(input_tokens),0)::bigint, COALESCE(SUM(output_tokens),0)::bigint
                    FROM usage_records
                    WHERE organisation_id = $1 AND project_id = $2
                    GROUP BY 1 ORDER BY 1
                    "#,
                )
                .bind(organisation_id.as_uuid())
                .bind(project_id.as_uuid())
                .fetch_all(&self.pool)
                .await?;
                Ok(json!(rows
                    .into_iter()
                    .map(|(bucket, input, output)| json!({"bucket": bucket, "input_tokens": input, "output_tokens": output}))
                    .collect::<Vec<_>>()))
            }
            "costs" => {
                let daily: Decimal = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(cost),0) FROM usage_records WHERE organisation_id = $1 AND project_id = $2 AND created_at >= NOW() - INTERVAL '1 day'",
                )
                .bind(organisation_id.as_uuid())
                .bind(project_id.as_uuid())
                .fetch_one(&self.pool)
                .await?;
                let monthly: Decimal = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(cost),0) FROM usage_records WHERE organisation_id = $1 AND project_id = $2 AND created_at >= NOW() - INTERVAL '30 day'",
                )
                .bind(organisation_id.as_uuid())
                .bind(project_id.as_uuid())
                .fetch_one(&self.pool)
                .await?;
                let by_provider = sqlx::query_as::<_, (String, Decimal)>(
                    "SELECT provider, COALESCE(SUM(cost),0) FROM usage_records WHERE organisation_id = $1 AND project_id = $2 GROUP BY provider",
                )
                .bind(organisation_id.as_uuid())
                .bind(project_id.as_uuid())
                .fetch_all(&self.pool)
                .await?;
                Ok(json!({
                    "daily": daily,
                    "monthly": monthly,
                    "by_provider": by_provider.into_iter().map(|(provider, cost)| json!({"provider": provider, "cost": cost})).collect::<Vec<_>>()
                }))
            }
            "evaluation-quality" => {
                let rows = sqlx::query_as::<_, (chrono::DateTime<chrono::Utc>, Option<f64>)>(
                    r#"
                    SELECT date_trunc('day', created_at), AVG(aggregate_score)::float8
                    FROM evaluation_results
                    WHERE organisation_id = $1 AND project_id = $2
                    GROUP BY 1 ORDER BY 1
                    "#,
                )
                .bind(organisation_id.as_uuid())
                .bind(project_id.as_uuid())
                .fetch_all(&self.pool)
                .await?;
                Ok(json!(rows
                    .into_iter()
                    .map(|(bucket, avg)| json!({"bucket": bucket, "average_score": avg.unwrap_or(0.0)}))
                    .collect::<Vec<_>>()))
            }
            "errors" => {
                let rows = sqlx::query_as::<_, (String, i64)>(
                    r#"
                    SELECT COALESCE(error, 'unknown'), COUNT(*)
                    FROM spans
                    WHERE organisation_id = $1 AND project_id = $2 AND status <> 'ok'
                    GROUP BY 1 ORDER BY 2 DESC
                    LIMIT 50
                    "#,
                )
                .bind(organisation_id.as_uuid())
                .bind(project_id.as_uuid())
                .fetch_all(&self.pool)
                .await?;
                Ok(json!(rows
                    .into_iter()
                    .map(|(error, count)| json!({"error": error, "count": count}))
                    .collect::<Vec<_>>()))
            }
            _ => Ok(json!([])),
        }
    }

    pub async fn upsert_provider(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        req: &UpsertProviderRequest,
        api_key_encrypted: Option<String>,
    ) -> Result<ProviderConfiguration, PersistenceError> {
        let id = Uuid::now_v7();
        sqlx::query(
            r#"
            INSERT INTO provider_configurations (
                id, organisation_id, project_id, provider, display_name, base_url, api_key_encrypted, default_model, enabled
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
            ON CONFLICT (project_id, provider, display_name) DO UPDATE SET
                base_url = EXCLUDED.base_url,
                api_key_encrypted = COALESCE(EXCLUDED.api_key_encrypted, provider_configurations.api_key_encrypted),
                default_model = EXCLUDED.default_model,
                enabled = EXCLUDED.enabled,
                updated_at = NOW()
            "#,
        )
        .bind(id)
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(&req.provider)
        .bind(&req.display_name)
        .bind(&req.base_url)
        .bind(api_key_encrypted)
        .bind(&req.default_model)
        .bind(req.enabled.unwrap_or(true))
        .execute(&self.pool)
        .await?;
        Ok(ProviderConfiguration {
            id,
            project_id,
            provider: req.provider.clone(),
            display_name: req.display_name.clone(),
            base_url: req.base_url.clone(),
            default_model: req.default_model.clone(),
            enabled: req.enabled.unwrap_or(true),
        })
    }

    pub async fn list_providers(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
    ) -> Result<Vec<ProviderConfiguration>, PersistenceError> {
        let rows = sqlx::query_as::<_, (Uuid, Uuid, String, String, Option<String>, String, bool)>(
            "SELECT id, project_id, provider, display_name, base_url, default_model, enabled FROM provider_configurations WHERE organisation_id = $1 AND project_id = $2",
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, project_id, provider, display_name, base_url, default_model, enabled)| {
                    ProviderConfiguration {
                        id,
                        project_id: ProjectId::from(project_id),
                        provider,
                        display_name,
                        base_url,
                        default_model,
                        enabled,
                    }
                },
            )
            .collect())
    }

    pub async fn upsert_alert_rule(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        req: &UpsertAlertRuleRequest,
    ) -> Result<AlertRule, PersistenceError> {
        let id = AlertRuleId::new();
        sqlx::query(
            "INSERT INTO alert_rules (id, organisation_id, project_id, name, kind, threshold, window_minutes, enabled) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(&req.name)
        .bind(&req.kind)
        .bind(req.threshold)
        .bind(req.window_minutes)
        .bind(req.enabled.unwrap_or(true))
        .execute(&self.pool)
        .await?;
        Ok(AlertRule {
            id,
            project_id,
            name: req.name.clone(),
            kind: req.kind.clone(),
            threshold: req.threshold,
            window_minutes: req.window_minutes,
            enabled: req.enabled.unwrap_or(true),
        })
    }

    pub async fn list_alert_rules(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
    ) -> Result<Vec<AlertRule>, PersistenceError> {
        let rows = sqlx::query_as::<_, (Uuid, Uuid, String, String, f64, i32, bool)>(
            "SELECT id, project_id, name, kind, threshold, window_minutes, enabled FROM alert_rules WHERE organisation_id = $1 AND project_id = $2",
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, project_id, name, kind, threshold, window_minutes, enabled)| AlertRule {
                    id: AlertRuleId::from(id),
                    project_id: ProjectId::from(project_id),
                    name,
                    kind,
                    threshold,
                    window_minutes,
                    enabled,
                },
            )
            .collect())
    }

    pub async fn apply_retention(
        &self,
        trace_days: i64,
        evaluation_days: i64,
    ) -> Result<(), PersistenceError> {
        sqlx::query("DELETE FROM traces WHERE created_at < NOW() - ($1 || ' days')::interval")
            .bind(trace_days.to_string())
            .execute(&self.pool)
            .await?;
        sqlx::query(
            "DELETE FROM evaluation_runs WHERE created_at < NOW() - ($1 || ' days')::interval",
        )
        .bind(evaluation_days.to_string())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
