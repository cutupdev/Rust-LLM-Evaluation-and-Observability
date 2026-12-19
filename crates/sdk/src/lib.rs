use std::time::Duration;

use domain::{
    BatchTraceRequest, CreateEvaluationRequest, EvaluationRun, IngestSpanRequest,
    IngestTraceRequest, TraceDetail,
};
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum SdkError {
    #[error("{0}")]
    Http(String),
    #[error("{0}")]
    Api(String),
}

#[derive(Clone)]
pub struct ClientConfig {
    pub base_url: String,
    pub api_key: String,
    pub timeout: Duration,
    pub max_retries: u32,
}

impl ClientConfig {
    pub fn new(base_url: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            api_key: api_key.into(),
            timeout: Duration::from_secs(15),
            max_retries: 3,
        }
    }
}

#[derive(Clone)]
pub struct EvalClient {
    http: Client,
    config: ClientConfig,
    project_id: Option<Uuid>,
}

impl EvalClient {
    pub fn new(config: ClientConfig) -> Result<Self, SdkError> {
        let http = Client::builder()
            .timeout(config.timeout)
            .build()
            .map_err(|err| SdkError::Http(err.to_string()))?;
        Ok(Self {
            http,
            config,
            project_id: None,
        })
    }

    pub fn with_project(mut self, project_id: Uuid) -> Self {
        self.project_id = Some(project_id);
        self
    }

    pub async fn create_trace(&self, trace: IngestTraceRequest) -> Result<TraceDetail, SdkError> {
        self.post("/api/v1/traces", &trace).await
    }

    pub async fn create_span(
        &self,
        span: IngestSpanRequest,
    ) -> Result<domain::SpanRecord, SdkError> {
        self.post("/api/v1/spans", &span).await
    }

    pub async fn submit_batch(
        &self,
        traces: Vec<IngestTraceRequest>,
    ) -> Result<Vec<TraceDetail>, SdkError> {
        self.post("/api/v1/traces/batch", &BatchTraceRequest { traces })
            .await
    }

    pub async fn submit_evaluation(
        &self,
        request: CreateEvaluationRequest,
    ) -> Result<EvaluationRun, SdkError> {
        self.post("/api/v1/evaluations", &request).await
    }

    pub async fn flush(&self) -> Result<(), SdkError> {
        Ok(())
    }

    pub fn traceparent(trace_id: Uuid, span_id: Uuid) -> String {
        format!(
            "00-{}-{}-01",
            trace_id.simple(),
            &span_id.simple().to_string()[..16]
        )
    }

    async fn post<T: Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        body: &T,
    ) -> Result<R, SdkError> {
        let mut url = format!("{}{path}", self.config.base_url.trim_end_matches('/'));
        if let Some(project_id) = self.project_id {
            url.push_str(&format!("?project_id={project_id}"));
        }
        let mut attempt = 0;
        loop {
            let response = self
                .http
                .post(&url)
                .bearer_auth(&self.config.api_key)
                .header("x-request-id", Uuid::now_v7().to_string())
                .json(body)
                .send()
                .await;
            match response {
                Ok(resp) if resp.status().is_success() => {
                    return resp
                        .json::<R>()
                        .await
                        .map_err(|err| SdkError::Http(err.to_string()));
                }
                Ok(resp)
                    if attempt < self.config.max_retries && resp.status().is_server_error() =>
                {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(100 * 2u64.pow(attempt))).await;
                }
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    return Err(SdkError::Api(format!("{status}: {text}")));
                }
                Err(err) if attempt < self.config.max_retries => {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(100 * 2u64.pow(attempt))).await;
                    let _ = err;
                }
                Err(err) => return Err(SdkError::Http(err.to_string())),
            }
        }
    }
}
