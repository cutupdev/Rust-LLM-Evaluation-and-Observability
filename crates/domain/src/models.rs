use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;
use validator::Validate;

use crate::{
    ApiKeyId, DatasetId, DatasetItemId, DatasetVersionId, EvaluationRunId, ExperimentId,
    OrganisationId, ProjectId, PromptId, PromptVersionId, Role, UserId,
};

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct User {
    pub id: UserId,
    pub email: String,
    pub display_name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Organisation {
    pub id: OrganisationId,
    pub name: String,
    pub slug: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Project {
    pub id: ProjectId,
    pub organisation_id: OrganisationId,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreateProjectRequest {
    #[validate(length(min = 1, max = 120))]
    pub name: String,
    #[validate(length(min = 1, max = 80))]
    pub slug: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct UpdateProjectRequest {
    #[validate(length(min = 1, max = 120))]
    pub name: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApiKeyRecord {
    pub id: ApiKeyId,
    pub project_id: ProjectId,
    pub name: String,
    pub prefix: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreatedApiKey {
    pub key: ApiKeyRecord,
    pub secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct RegisterRequest {
    #[validate(email)]
    pub email: String,
    #[validate(length(min = 10, max = 128))]
    pub password: String,
    #[validate(length(min = 1, max = 120))]
    pub display_name: String,
    #[validate(length(min = 1, max = 120))]
    pub organisation_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct LoginRequest {
    #[validate(email)]
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub user: User,
    pub organisation_id: OrganisationId,
    pub role: Role,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Dataset {
    pub id: DatasetId,
    pub project_id: ProjectId,
    pub name: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreateDatasetRequest {
    #[validate(length(min = 1, max = 160))]
    pub name: String,
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DatasetVersion {
    pub id: DatasetVersionId,
    pub dataset_id: DatasetId,
    pub version: i32,
    pub item_count: i32,
    pub immutable: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DatasetItem {
    pub id: DatasetItemId,
    pub dataset_id: DatasetId,
    pub input: String,
    pub expected_output: Option<String>,
    pub reference_context: Option<String>,
    pub metadata: Value,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct UpsertDatasetItemRequest {
    #[validate(length(min = 1))]
    pub input: String,
    pub expected_output: Option<String>,
    pub reference_context: Option<String>,
    pub metadata: Option<Value>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Prompt {
    pub id: PromptId,
    pub project_id: ProjectId,
    pub name: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PromptVersion {
    pub id: PromptVersionId,
    pub prompt_id: PromptId,
    pub version: i32,
    pub template: String,
    pub variables: Vec<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreatePromptRequest {
    #[validate(length(min = 1, max = 160))]
    pub name: String,
    pub description: Option<String>,
    #[validate(length(min = 1))]
    pub template: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreatePromptVersionRequest {
    #[validate(length(min = 1))]
    pub template: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Experiment {
    pub id: ExperimentId,
    pub project_id: ProjectId,
    pub name: String,
    pub dataset_version_id: DatasetVersionId,
    pub prompt_version_id: Option<PromptVersionId>,
    pub baseline_experiment_id: Option<ExperimentId>,
    pub status: String,
    pub model_config: Value,
    pub evaluation_config: Value,
    pub retrieval_config: Value,
    pub aggregate_scores: Value,
    pub latency_stats: Value,
    pub token_usage: Value,
    pub estimated_cost: Decimal,
    pub failure_rate: f64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Validate, ToSchema)]
pub struct CreateExperimentRequest {
    #[validate(length(min = 1, max = 160))]
    pub name: String,
    pub dataset_version_id: Uuid,
    pub prompt_version_id: Option<Uuid>,
    pub baseline_experiment_id: Option<Uuid>,
    pub model_config: Value,
    pub evaluation_config: Value,
    pub retrieval_config: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CompareExperimentsRequest {
    pub experiment_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ExperimentComparison {
    pub experiments: Vec<Experiment>,
    pub quality_latency: Vec<Value>,
    pub quality_cost: Vec<Value>,
    pub regressions: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EvaluationRun {
    pub id: EvaluationRunId,
    pub project_id: ProjectId,
    pub status: String,
    pub mode: String,
    pub config: Value,
    pub summary: Value,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateEvaluationRequest {
    pub input: String,
    pub output: String,
    pub expected_output: Option<String>,
    pub reference_context: Option<String>,
    pub metrics: Option<Vec<String>>,
    pub config: Option<Value>,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchEvaluationRequest {
    pub items: Vec<CreateEvaluationRequest>,
    pub dataset_id: Option<Uuid>,
    pub dataset_version_id: Option<Uuid>,
    pub metrics: Option<Vec<String>>,
    pub config: Option<Value>,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EvaluationResult {
    pub id: crate::EvaluationResultId,
    pub run_id: EvaluationRunId,
    pub input: String,
    pub output: String,
    pub expected_output: Option<String>,
    pub passed: bool,
    pub aggregate_score: f64,
    pub metrics: Vec<MetricResult>,
    pub hallucination: Option<Value>,
    pub judge: Option<Value>,
    pub latency_ms: Option<i64>,
    pub token_usage: Option<Value>,
    pub estimated_cost: Option<Decimal>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MetricResult {
    pub name: String,
    pub score: f64,
    pub passed: bool,
    pub threshold: Option<f64>,
    pub details: Value,
    pub method: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProviderConfiguration {
    pub id: Uuid,
    pub project_id: ProjectId,
    pub provider: String,
    pub display_name: String,
    pub base_url: Option<String>,
    pub default_model: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpsertProviderRequest {
    pub provider: String,
    pub display_name: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub default_model: String,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AlertRule {
    pub id: crate::AlertRuleId,
    pub project_id: ProjectId,
    pub name: String,
    pub kind: String,
    pub threshold: f64,
    pub window_minutes: i32,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpsertAlertRuleRequest {
    pub name: String,
    pub kind: String,
    pub threshold: f64,
    pub window_minutes: i32,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AnalyticsOverview {
    pub total_requests: i64,
    pub average_evaluation_score: f64,
    pub hallucination_rate: f64,
    pub failure_rate: f64,
    pub p50_latency_ms: f64,
    pub p95_latency_ms: f64,
    pub p99_latency_ms: f64,
    pub total_tokens: i64,
    pub estimated_cost: Decimal,
    pub model_usage: Vec<ModelUsage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ModelUsage {
    pub provider: String,
    pub model: String,
    pub requests: i64,
    pub tokens: i64,
    pub cost: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HealthStatus {
    pub status: String,
    pub checks: Value,
}
