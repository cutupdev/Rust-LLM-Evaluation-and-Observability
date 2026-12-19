use domain::CreateEvaluationRequest;
use sdk::{ClientConfig, EvalClient};
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = client_from_env()?;
    let run = client
        .submit_evaluation(CreateEvaluationRequest {
            input: "What is the capital of France?".into(),
            output: "Paris".into(),
            expected_output: Some("Paris".into()),
            reference_context: Some("Paris is the capital of France.".into()),
            metrics: Some(vec![
                "exact_match".into(),
                "answer_faithfulness".into(),
                "context_relevance".into(),
            ]),
            config: Some(serde_json::json!({"pass_threshold": 0.6})),
            idempotency_key: None,
        })
        .await?;
    println!("evaluation run {}", run.id);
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
