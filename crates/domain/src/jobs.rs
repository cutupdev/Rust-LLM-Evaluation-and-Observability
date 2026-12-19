use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{JobId, OrganisationId, ProjectId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Evaluation,
    BatchExperiment,
    TraceAggregation,
    Retention,
}

impl JobKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Evaluation => "evaluation",
            Self::BatchExperiment => "batch_experiment",
            Self::TraceAggregation => "trace_aggregation",
            Self::Retention => "retention",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "evaluation" => Some(Self::Evaluation),
            "batch_experiment" => Some(Self::BatchExperiment),
            "trace_aggregation" => Some(Self::TraceAggregation),
            "retention" => Some(Self::Retention),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    DeadLetter,
}

impl JobStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::DeadLetter => "dead_letter",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BackgroundJob {
    pub id: JobId,
    pub organisation_id: OrganisationId,
    pub project_id: ProjectId,
    pub kind: JobKind,
    pub status: JobStatus,
    pub payload: Value,
    pub idempotency_key: Option<String>,
    pub attempts: i32,
    pub max_attempts: i32,
    pub last_error: Option<String>,
    pub heartbeat_at: Option<DateTime<Utc>>,
    pub available_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobMessage {
    pub job_id: Uuid,
    pub kind: String,
}
