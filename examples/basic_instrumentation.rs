use domain::{IngestSpanRequest, IngestTraceRequest};
use sdk::{ClientConfig, EvalClient};
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = std::env::var("API_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".into());
    let api_key = std::env::var("API_KEY").expect("API_KEY");
    let project_id = std::env::var("PROJECT_ID")
        .ok()
        .and_then(|v| Uuid::parse_str(&v).ok());
    let mut client = EvalClient::new(ClientConfig::new(base, api_key))?;
    if let Some(project_id) = project_id {
        client = client.with_project(project_id);
    }
    let trace_id = Uuid::now_v7();
    let span_id = Uuid::now_v7();
    let detail = client
        .create_trace(IngestTraceRequest {
            id: Some(trace_id),
            session_id: Some("demo-session".into()),
            request_id: Some(Uuid::now_v7().to_string()),
            name: "basic-llm-app".into(),
            status: Some("ok".into()),
            started_at: None,
            ended_at: None,
            metadata: Some(serde_json::json!({"example": true})),
            spans: Some(vec![IngestSpanRequest {
                id: Some(span_id),
                trace_id: Some(trace_id),
                parent_span_id: None,
                name: "chat.completion".into(),
                kind: "llm_generation".into(),
                provider: Some("mock".into()),
                model: Some("mock-small".into()),
                input: Some(serde_json::json!({"prompt": "Hello"})),
                output: Some(serde_json::json!({"text": "Hi"})),
                started_at: None,
                ended_at: None,
                time_to_first_token_ms: Some(12),
                input_tokens: Some(4),
                output_tokens: Some(2),
                status: Some("ok".into()),
                error: None,
                metadata: None,
            }]),
        })
        .await?;
    println!("ingested trace {}", detail.trace.id);
    client.flush().await?;
    Ok(())
}
