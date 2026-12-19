use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{ProjectId, SpanId, TraceId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SpanKind {
    LlmGeneration,
    EmbeddingGeneration,
    Retrieval,
    ToolExecution,
    AgentExecution,
    ChainExecution,
    Evaluation,
    ExternalApiRequest,
}

impl SpanKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LlmGeneration => "llm_generation",
            Self::EmbeddingGeneration => "embedding_generation",
            Self::Retrieval => "retrieval",
            Self::ToolExecution => "tool_execution",
            Self::AgentExecution => "agent_execution",
            Self::ChainExecution => "chain_execution",
            Self::Evaluation => "evaluation",
            Self::ExternalApiRequest => "external_api_request",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "llm_generation" => Some(Self::LlmGeneration),
            "embedding_generation" => Some(Self::EmbeddingGeneration),
            "retrieval" => Some(Self::Retrieval),
            "tool_execution" => Some(Self::ToolExecution),
            "agent_execution" => Some(Self::AgentExecution),
            "chain_execution" => Some(Self::ChainExecution),
            "evaluation" => Some(Self::Evaluation),
            "external_api_request" => Some(Self::ExternalApiRequest),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TraceRecord {
    pub id: TraceId,
    pub project_id: ProjectId,
    pub session_id: Option<String>,
    pub request_id: Option<String>,
    pub name: String,
    pub status: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<i64>,
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SpanRecord {
    pub id: SpanId,
    pub trace_id: TraceId,
    pub parent_span_id: Option<SpanId>,
    pub project_id: ProjectId,
    pub name: String,
    pub kind: SpanKind,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub input: Option<Value>,
    pub output: Option<Value>,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<i64>,
    pub time_to_first_token_ms: Option<i64>,
    pub input_tokens: Option<i32>,
    pub output_tokens: Option<i32>,
    pub estimated_cost: Option<Decimal>,
    pub status: String,
    pub error: Option<String>,
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IngestTraceRequest {
    pub id: Option<Uuid>,
    pub session_id: Option<String>,
    pub request_id: Option<String>,
    pub name: String,
    pub status: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub metadata: Option<Value>,
    pub spans: Option<Vec<IngestSpanRequest>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct IngestSpanRequest {
    pub id: Option<Uuid>,
    pub trace_id: Option<Uuid>,
    pub parent_span_id: Option<Uuid>,
    pub name: String,
    pub kind: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub input: Option<Value>,
    pub output: Option<Value>,
    pub started_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub time_to_first_token_ms: Option<i64>,
    pub input_tokens: Option<i32>,
    pub output_tokens: Option<i32>,
    pub status: Option<String>,
    pub error: Option<String>,
    pub metadata: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchTraceRequest {
    pub traces: Vec<IngestTraceRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TraceDetail {
    pub trace: TraceRecord,
    pub spans: Vec<SpanRecord>,
}
