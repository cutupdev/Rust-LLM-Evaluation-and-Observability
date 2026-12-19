use chrono::{Duration, Utc};
use domain::{BackgroundJob, DomainError, JobId, JobKind, JobStatus, OrganisationId, ProjectId};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::PersistenceError;

#[derive(Clone)]
pub struct JobStore {
    pool: PgPool,
}

impl JobStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn enqueue(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        kind: JobKind,
        payload: Value,
        idempotency_key: Option<String>,
    ) -> Result<BackgroundJob, PersistenceError> {
        if let Some(key) = idempotency_key.as_deref() {
            if let Some(existing) = self.find_by_idempotency(project_id, key).await? {
                return Ok(existing);
            }
        }

        let id = JobId::new();
        sqlx::query(
            r#"
            INSERT INTO background_jobs (
                id, organisation_id, project_id, kind, status, payload, idempotency_key
            ) VALUES ($1,$2,$3,$4,'queued',$5,$6)
            "#,
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(kind.as_str())
        .bind(payload)
        .bind(idempotency_key)
        .execute(&self.pool)
        .await?;
        self.get(id).await
    }

    pub async fn get(&self, id: JobId) -> Result<BackgroundJob, PersistenceError> {
        let row = sqlx::query_as::<_, JobRow>("SELECT * FROM background_jobs WHERE id = $1")
            .bind(id.as_uuid())
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| DomainError::NotFound("job not found".into()))?;
        Ok(row.into())
    }

    pub async fn find_by_idempotency(
        &self,
        project_id: ProjectId,
        key: &str,
    ) -> Result<Option<BackgroundJob>, PersistenceError> {
        let row = sqlx::query_as::<_, JobRow>(
            "SELECT * FROM background_jobs WHERE project_id = $1 AND idempotency_key = $2",
        )
        .bind(project_id.as_uuid())
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Into::into))
    }

    pub async fn claim(&self, id: JobId) -> Result<Option<BackgroundJob>, PersistenceError> {
        let row = sqlx::query_as::<_, JobRow>(
            r#"
            UPDATE background_jobs
            SET status = 'running', attempts = attempts + 1, heartbeat_at = NOW(), updated_at = NOW()
            WHERE id = $1 AND status IN ('queued', 'failed')
            RETURNING *
            "#,
        )
        .bind(id.as_uuid())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Into::into))
    }

    pub async fn mark_running(&self, id: JobId) -> Result<BackgroundJob, PersistenceError> {
        self.claim(id)
            .await?
            .ok_or_else(|| DomainError::Conflict("job is not claimable".into()).into())
    }

    pub async fn heartbeat(&self, id: JobId) -> Result<(), PersistenceError> {
        sqlx::query(
            "UPDATE background_jobs SET heartbeat_at = NOW(), updated_at = NOW() WHERE id = $1",
        )
        .bind(id.as_uuid())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn succeed(&self, id: JobId) -> Result<(), PersistenceError> {
        sqlx::query(
            "UPDATE background_jobs SET status = 'succeeded', updated_at = NOW() WHERE id = $1",
        )
        .bind(id.as_uuid())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn fail(&self, id: JobId, error: &str) -> Result<JobStatus, PersistenceError> {
        let job = self.get(id).await?;
        let status = if job.attempts >= job.max_attempts {
            JobStatus::DeadLetter
        } else {
            JobStatus::Failed
        };
        let delay = 2_i64.pow(job.attempts.min(6) as u32);
        sqlx::query(
            r#"
            UPDATE background_jobs
            SET status = $2, last_error = $3, available_at = NOW() + ($4 || ' seconds')::interval, updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(id.as_uuid())
        .bind(status.as_str())
        .bind(error)
        .bind(delay.to_string())
        .execute(&self.pool)
        .await?;
        Ok(status)
    }

    pub async fn cancel(&self, id: JobId) -> Result<(), PersistenceError> {
        sqlx::query(
            "UPDATE background_jobs SET status = 'cancelled', updated_at = NOW() WHERE id = $1 AND status IN ('queued','running','failed')",
        )
        .bind(id.as_uuid())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn recover_stale(
        &self,
        stale_after_secs: i64,
    ) -> Result<Vec<BackgroundJob>, PersistenceError> {
        let cutoff = Utc::now() - Duration::seconds(stale_after_secs);
        let rows = sqlx::query_as::<_, JobRow>(
            r#"
            UPDATE background_jobs
            SET status = 'queued', updated_at = NOW()
            WHERE status = 'running' AND (heartbeat_at IS NULL OR heartbeat_at < $1)
            RETURNING *
            "#,
        )
        .bind(cutoff)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn due_retries(&self) -> Result<Vec<BackgroundJob>, PersistenceError> {
        let rows = sqlx::query_as::<_, JobRow>(
            r#"
            UPDATE background_jobs
            SET status = 'queued', updated_at = NOW()
            WHERE id IN (
                SELECT id FROM background_jobs
                WHERE status = 'failed' AND available_at <= NOW()
                ORDER BY available_at
                LIMIT 50
            )
            RETURNING *
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }
}

#[derive(sqlx::FromRow)]
struct JobRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    kind: String,
    status: String,
    payload: Value,
    idempotency_key: Option<String>,
    attempts: i32,
    max_attempts: i32,
    last_error: Option<String>,
    heartbeat_at: Option<chrono::DateTime<Utc>>,
    available_at: chrono::DateTime<Utc>,
    created_at: chrono::DateTime<Utc>,
    updated_at: chrono::DateTime<Utc>,
}

impl From<JobRow> for BackgroundJob {
    fn from(row: JobRow) -> Self {
        Self {
            id: JobId::from(row.id),
            organisation_id: OrganisationId::from(row.organisation_id),
            project_id: ProjectId::from(row.project_id),
            kind: JobKind::parse(&row.kind).unwrap_or(JobKind::Evaluation),
            status: match row.status.as_str() {
                "running" => JobStatus::Running,
                "succeeded" => JobStatus::Succeeded,
                "failed" => JobStatus::Failed,
                "cancelled" => JobStatus::Cancelled,
                "dead_letter" => JobStatus::DeadLetter,
                _ => JobStatus::Queued,
            },
            payload: row.payload,
            idempotency_key: row.idempotency_key,
            attempts: row.attempts,
            max_attempts: row.max_attempts,
            last_error: row.last_error,
            heartbeat_at: row.heartbeat_at,
            available_at: row.available_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}
