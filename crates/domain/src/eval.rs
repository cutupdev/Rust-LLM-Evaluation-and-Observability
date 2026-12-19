use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClaimClassification {
    Supported,
    Contradicted,
    Unsupported,
    InsufficientEvidence,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HallucinationClaim {
    pub claim: String,
    pub supporting_evidence: Option<String>,
    pub source_reference: Option<String>,
    pub classification: ClaimClassification,
    pub confidence: f64,
    pub method: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HallucinationReport {
    pub groundedness: f64,
    pub claims: Vec<HallucinationClaim>,
    pub insufficient_evidence: bool,
    pub method: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct JudgeScore {
    pub criterion: String,
    pub score: f64,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct JudgeReport {
    pub scores: Vec<JudgeScore>,
    pub weighted_score: f64,
    pub model: String,
    pub rubric_version: String,
    pub prompt_version: String,
    pub estimate: bool,
}

pub const DEFAULT_METRICS: &[&str] = &[
    "exact_match",
    "normalised_exact_match",
    "contains_match",
    "rouge_l",
    "token_f1",
    "json_validity",
    "response_length",
];
