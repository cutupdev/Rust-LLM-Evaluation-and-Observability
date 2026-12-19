use domain::CreateEvaluationRequest;
use sdk::{ClientConfig, EvalClient};
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = client_from_env()?;
    for (input, output) in [("2+2", "4"), ("capital of France", "Paris")] {
        let run = client
            .submit_evaluation(CreateEvaluationRequest {
                input: input.into(),
                output: output.into(),
                expected_output: Some(output.into()),
                reference_context: None,
                metrics: Some(vec!["normalised_exact_match".into(), "token_f1".into()]),
                config: None,
                idempotency_key: Some(format!("example-{input}")),
            })
            .await?;
        println!("submitted {}", run.id);
    }
    client.flush().await?;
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
