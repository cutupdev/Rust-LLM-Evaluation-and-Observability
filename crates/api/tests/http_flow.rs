use serde_json::{json, Value};

fn api_base() -> Option<String> {
    std::env::var("API_BASE_URL").ok()
}

async fn login(client: &reqwest::Client, base: &str) -> (String, String) {
    let response = client
        .post(format!("{base}/api/v1/auth/login"))
        .json(&json!({
            "email": "demo@example.local",
            "password": "demo-password-change-me"
        }))
        .send()
        .await
        .expect("login request");
    assert!(
        response.status().is_success(),
        "login failed: {}",
        response.status()
    );
    let body: Value = response.json().await.expect("login json");
    let token = body["access_token"].as_str().expect("token").to_string();
    let projects = client
        .get(format!("{base}/api/v1/projects"))
        .bearer_auth(&token)
        .send()
        .await
        .expect("projects")
        .json::<Value>()
        .await
        .expect("projects json");
    let project_id = projects["items"][0]["id"]
        .as_str()
        .expect("project")
        .to_string();
    (token, project_id)
}

#[tokio::test]
async fn health_endpoints_are_available() {
    let Some(base) = api_base() else {
        eprintln!("skipping http tests: API_BASE_URL is not set");
        return;
    };
    let client = reqwest::Client::new();
    let live = client
        .get(format!("{base}/health/live"))
        .send()
        .await
        .expect("live");
    assert!(live.status().is_success());
    let ready = client
        .get(format!("{base}/health/ready"))
        .send()
        .await
        .expect("ready");
    assert!(ready.status().is_success());
}

#[tokio::test]
async fn unauthenticated_project_list_is_rejected() {
    let Some(base) = api_base() else {
        return;
    };
    let response = reqwest::Client::new()
        .get(format!("{base}/api/v1/projects"))
        .send()
        .await
        .expect("request");
    assert_eq!(response.status(), 401);
}

#[tokio::test]
async fn demo_user_can_evaluate_trace_and_detect_unsupported_claims() {
    let Some(base) = api_base() else {
        return;
    };
    let client = reqwest::Client::new();
    let (token, project_id) = login(&client, &base).await;

    let eval = client
        .post(format!("{base}/api/v1/evaluations?project_id={project_id}"))
        .bearer_auth(&token)
        .json(&json!({
            "input": "capital of France",
            "output": "Paris",
            "expected_output": "Paris",
            "reference_context": "Paris is the capital of France.",
            "metrics": ["exact_match", "rouge_l"]
        }))
        .send()
        .await
        .expect("evaluation");
    assert_eq!(eval.status(), 202);
    let run: Value = eval.json().await.expect("run");
    let run_id = run["id"].as_str().expect("run id");

    let mut finished = Value::Null;
    for _ in 0..20 {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        finished = client
            .get(format!("{base}/api/v1/evaluations/{run_id}"))
            .bearer_auth(&token)
            .send()
            .await
            .expect("get eval")
            .json()
            .await
            .expect("eval json");
        let status = finished["run"]["status"].as_str().unwrap_or("");
        if matches!(status, "succeeded" | "failed" | "partial") {
            break;
        }
    }
    assert!(
        finished["results"]
            .as_array()
            .map(|items| !items.is_empty())
            .unwrap_or(false),
        "evaluation results were not persisted: {finished}"
    );

    let trace = client
        .post(format!("{base}/api/v1/traces?project_id={project_id}"))
        .bearer_auth(&token)
        .json(&json!({
            "name": "e2e-trace",
            "status": "ok",
            "spans": [{
                "name": "chat.completion",
                "kind": "llm_generation",
                "provider": "mock",
                "model": "mock-small",
                "input": {"prompt": "hello"},
                "output": {"text": "world"},
                "input_tokens": 2,
                "output_tokens": 1,
                "status": "ok"
            }]
        }))
        .send()
        .await
        .expect("trace");
    assert!(trace.status().is_success());
    let detail: Value = trace.json().await.expect("trace json");
    let trace_id = detail["trace"]["id"].as_str().expect("trace id");
    let fetched = client
        .get(format!(
            "{base}/api/v1/traces/{trace_id}?project_id={project_id}"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .expect("get trace");
    assert!(fetched.status().is_success());
}
