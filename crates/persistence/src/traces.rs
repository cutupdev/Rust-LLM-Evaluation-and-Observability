use chrono::{DateTime, Utc};
use domain::*;
use rust_decimal::Decimal;
use serde_json::Value;
use uuid::Uuid;

use crate::{PersistenceError, Store};

impl Store {
    pub async fn insert_trace(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        req: &IngestTraceRequest,
    ) -> Result<TraceDetail, PersistenceError> {
        let trace_id = req.id.map(TraceId::from).unwrap_or_default();
        let started = req.started_at.unwrap_or_else(Utc::now);
        let ended = req
            .ended_at
            .or_else(|| {
                req.spans
                    .as_ref()
                    .and_then(|spans| spans.iter().filter_map(|span| span.ended_at).max())
            })
            .or(Some(Utc::now()));
        let duration = ended.map(|end| (end - started).num_milliseconds().max(0));
        sqlx::query(
            r#"
            INSERT INTO traces (id, organisation_id, project_id, session_id, request_id, name, status, started_at, ended_at, duration_ms, metadata)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
            ON CONFLICT (id) DO UPDATE SET
                status = EXCLUDED.status,
                ended_at = EXCLUDED.ended_at,
                duration_ms = EXCLUDED.duration_ms,
                metadata = EXCLUDED.metadata
            "#,
        )
        .bind(trace_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(&req.session_id)
        .bind(&req.request_id)
        .bind(&req.name)
        .bind(req.status.clone().unwrap_or_else(|| "ok".into()))
        .bind(started)
        .bind(ended)
        .bind(duration)
        .bind(req.metadata.clone().unwrap_or_else(|| serde_json::json!({})))
        .execute(&self.pool)
        .await?;

        if let Some(spans) = &req.spans {
            for span in spans {
                self.insert_span(organisation_id, project_id, trace_id, span)
                    .await?;
            }
        }
        self.get_trace(organisation_id, project_id, trace_id).await
    }

    pub async fn insert_span(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        trace_id: TraceId,
        req: &IngestSpanRequest,
    ) -> Result<SpanRecord, PersistenceError> {
        let kind = SpanKind::parse(&req.kind)
            .ok_or_else(|| DomainError::Validation(format!("unknown span kind {}", req.kind)))?;
        let id = req.id.map(SpanId::from).unwrap_or_default();
        let started = req.started_at.unwrap_or_else(Utc::now);
        let ended = req.ended_at;
        let duration = ended.map(|end| (end - started).num_milliseconds());
        sqlx::query(
            r#"
            INSERT INTO spans (
                id, organisation_id, project_id, trace_id, parent_span_id, name, kind, provider, model,
                input, output, started_at, ended_at, duration_ms, time_to_first_token_ms,
                input_tokens, output_tokens, status, error, metadata
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20)
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(trace_id.as_uuid())
        .bind(req.parent_span_id)
        .bind(&req.name)
        .bind(kind.as_str())
        .bind(&req.provider)
        .bind(&req.model)
        .bind(&req.input)
        .bind(&req.output)
        .bind(started)
        .bind(ended)
        .bind(duration)
        .bind(req.time_to_first_token_ms)
        .bind(req.input_tokens)
        .bind(req.output_tokens)
        .bind(req.status.clone().unwrap_or_else(|| "ok".into()))
        .bind(&req.error)
        .bind(req.metadata.clone().unwrap_or_else(|| serde_json::json!({})))
        .execute(&self.pool)
        .await?;
        Ok(SpanRecord {
            id,
            trace_id,
            parent_span_id: req.parent_span_id.map(SpanId::from),
            project_id,
            name: req.name.clone(),
            kind,
            provider: req.provider.clone(),
            model: req.model.clone(),
            input: req.input.clone(),
            output: req.output.clone(),
            started_at: started,
            ended_at: ended,
            duration_ms: duration,
            time_to_first_token_ms: req.time_to_first_token_ms,
            input_tokens: req.input_tokens,
            output_tokens: req.output_tokens,
            estimated_cost: None,
            status: req.status.clone().unwrap_or_else(|| "ok".into()),
            error: req.error.clone(),
            metadata: req
                .metadata
                .clone()
                .unwrap_or_else(|| serde_json::json!({})),
        })
    }

    pub async fn list_traces(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        limit: i64,
        cursor: Option<Uuid>,
        status: Option<&str>,
    ) -> Result<Page<TraceRecord>, PersistenceError> {
        let rows = sqlx::query_as::<_, TraceRow>(
            r#"
            SELECT * FROM traces
            WHERE organisation_id = $1 AND project_id = $2
              AND ($3::text IS NULL OR status = $3)
              AND ($4::uuid IS NULL OR id < $4)
            ORDER BY id DESC
            LIMIT $5
            "#,
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(status)
        .bind(cursor)
        .bind(limit + 1)
        .fetch_all(&self.pool)
        .await?;
        let mut items: Vec<TraceRecord> = rows.into_iter().map(Into::into).collect();
        let next = if items.len() as i64 > limit {
            items.pop();
            items.last().map(|item| encode_cursor(item.id.as_uuid()))
        } else {
            None
        };
        Ok(Page::new(items, next))
    }

    pub async fn get_trace(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        trace_id: TraceId,
    ) -> Result<TraceDetail, PersistenceError> {
        let trace = sqlx::query_as::<_, TraceRow>(
            "SELECT * FROM traces WHERE id = $1 AND organisation_id = $2 AND project_id = $3",
        )
        .bind(trace_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DomainError::NotFound("trace not found".into()))?;
        let spans = sqlx::query_as::<_, SpanRow>(
            "SELECT * FROM spans WHERE trace_id = $1 AND organisation_id = $2 ORDER BY started_at",
        )
        .bind(trace_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(TraceDetail {
            trace: trace.into(),
            spans: spans.into_iter().map(Into::into).collect(),
        })
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct TraceRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    session_id: Option<String>,
    request_id: Option<String>,
    name: String,
    status: String,
    started_at: DateTime<Utc>,
    ended_at: Option<DateTime<Utc>>,
    duration_ms: Option<i64>,
    metadata: Value,
    created_at: DateTime<Utc>,
}

impl From<TraceRow> for TraceRecord {
    fn from(row: TraceRow) -> Self {
        Self {
            id: TraceId::from(row.id),
            project_id: ProjectId::from(row.project_id),
            session_id: row.session_id,
            request_id: row.request_id,
            name: row.name,
            status: row.status,
            started_at: row.started_at,
            ended_at: row.ended_at,
            duration_ms: row.duration_ms,
            metadata: row.metadata,
        }
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct SpanRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    trace_id: Uuid,
    parent_span_id: Option<Uuid>,
    name: String,
    kind: String,
    provider: Option<String>,
    model: Option<String>,
    input: Option<Value>,
    output: Option<Value>,
    started_at: DateTime<Utc>,
    ended_at: Option<DateTime<Utc>>,
    duration_ms: Option<i64>,
    time_to_first_token_ms: Option<i64>,
    input_tokens: Option<i32>,
    output_tokens: Option<i32>,
    cached_tokens: Option<i32>,
    token_counts_estimated: bool,
    estimated_cost: Option<Decimal>,
    status: String,
    error: Option<String>,
    metadata: Value,
    created_at: DateTime<Utc>,
}

impl From<SpanRow> for SpanRecord {
    fn from(row: SpanRow) -> Self {
        Self {
            id: SpanId::from(row.id),
            trace_id: TraceId::from(row.trace_id),
            parent_span_id: row.parent_span_id.map(SpanId::from),
            project_id: ProjectId::from(row.project_id),
            name: row.name,
            kind: SpanKind::parse(&row.kind).unwrap_or(SpanKind::ChainExecution),
            provider: row.provider,
            model: row.model,
            input: row.input,
            output: row.output,
            started_at: row.started_at,
            ended_at: row.ended_at,
            duration_ms: row.duration_ms,
            time_to_first_token_ms: row.time_to_first_token_ms,
            input_tokens: row.input_tokens,
            output_tokens: row.output_tokens,
            estimated_cost: row.estimated_cost,
            status: row.status,
            error: row.error,
            metadata: row.metadata,
        }
    }
}
