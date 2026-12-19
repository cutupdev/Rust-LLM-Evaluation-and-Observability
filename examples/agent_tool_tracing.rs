use domain::{IngestSpanRequest, IngestTraceRequest};
use sdk::{ClientConfig, EvalClient};
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = client_from_env()?;
    let trace_id = Uuid::now_v7();
    let agent_span = Uuid::now_v7();
    let tool_span = Uuid::now_v7();
    client
        .create_trace(IngestTraceRequest {
            id: Some(trace_id),
            session_id: Some("agent-session".into()),
            request_id: None,
            name: "support-agent".into(),
            status: Some("ok".into()),
            started_at: None,
            ended_at: None,
            metadata: Some(serde_json::json!({"decision": "lookup_order"})),
            spans: Some(vec![
                IngestSpanRequest {
                    id: Some(agent_span),
                    trace_id: Some(trace_id),
                    parent_span_id: None,
                    name: "agent.run".into(),
                    kind: "agent_execution".into(),
                    provider: Some("mock".into()),
                    model: Some("mock-small".into()),
                    input: Some(serde_json::json!({"goal": "find order status"})),
                    output: Some(serde_json::json!({"tool": "lookup_order"})),
                    started_at: None,
                    ended_at: None,
                    time_to_first_token_ms: None,
                    input_tokens: Some(20),
                    output_tokens: Some(8),
                    status: Some("ok".into()),
                    error: None,
                    metadata: Some(serde_json::json!({"selected_tool": "lookup_order"})),
                },
                IngestSpanRequest {
                    id: Some(tool_span),
                    trace_id: Some(trace_id),
                    parent_span_id: Some(agent_span),
                    name: "tool.lookup_order".into(),
                    kind: "tool_execution".into(),
                    provider: None,
                    model: None,
                    input: Some(serde_json::json!({"order_id": 42})),
                    output: Some(serde_json::json!({"status": "shipped"})),
                    started_at: None,
                    ended_at: None,
                    time_to_first_token_ms: None,
                    input_tokens: None,
                    output_tokens: None,
                    status: Some("ok".into()),
                    error: None,
                    metadata: None,
                },
            ]),
        })
        .await?;
    println!("agent trace {trace_id}");
    Ok(())
}

fn client_from_env() -> Result<EvalClient, Box<dyn std::error::Error>> {
    let base = std::env::var("API_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".into());
    let api_key = std::env::var("API_KEY")?;
    let mut client = EvalClient::new(ClientConfig::new(base, api_key))?;
    if let Ok(project_id) = std::env::var("PROJECT_ID") {
        client = client.with_project(Uuid::parse_str(&project_id)?);
    }
    Ok(client)
}
