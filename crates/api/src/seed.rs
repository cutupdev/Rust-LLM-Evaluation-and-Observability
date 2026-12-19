use domain::{CreateProjectRequest, UpsertDatasetItemRequest};
use security::{generate_api_key, hash_password};
use tracing::info;

use crate::state::AppState;

pub async fn ensure_demo(state: &AppState) -> anyhow::Result<()> {
    if state
        .store
        .find_user_by_email(&state.config.demo_email)
        .await?
        .is_some()
    {
        return Ok(());
    }

    let password_hash = hash_password(&state.config.demo_password)?;
    let (_user, org, _) = state
        .store
        .create_user_org(
            &state.config.demo_email,
            &password_hash,
            "Demo User",
            "Demo Organisation",
        )
        .await?;
    let project = state
        .store
        .create_project(
            org.id,
            &CreateProjectRequest {
                name: "Demo Project".into(),
                slug: Some("demo".into()),
                description: Some("Seeded demonstration project".into()),
            },
        )
        .await?;

    let key = generate_api_key();
    state
        .store
        .insert_api_key(org.id, project.id, "demo", &key.prefix, &key.hash, None)
        .await?;

    seed_datasets(state, org.id, project.id).await?;
    info!(
        email = %state.config.demo_email,
        api_key_prefix = %key.prefix,
        "seeded demo organisation; api key secret is printed once"
    );
    println!("DEMO_API_KEY={}", key.secret);
    Ok(())
}

async fn seed_datasets(
    state: &AppState,
    org: domain::OrganisationId,
    project: domain::ProjectId,
) -> anyhow::Result<()> {
    let datasets = [
        (
            "Customer support",
            vec![
                (
                    "How do I reset my password?",
                    "Use the reset link on the sign-in page.",
                    "Password resets are sent from the sign-in page.",
                ),
                (
                    "Where is my invoice?",
                    "Invoices are listed under Billing.",
                    "Billing history is available in account settings.",
                ),
            ],
        ),
        (
            "RAG question answering",
            vec![(
                "What is the capital of France?",
                "Paris",
                "France is a country in Europe. Paris is the capital of France.",
            )],
        ),
        (
            "Structured JSON generation",
            vec![(
                "Return JSON with status and answer",
                r#"{"status":"ok","answer":"deterministic mock"}"#,
                "The service returns a JSON object.",
            )],
        ),
        (
            "Tool calling",
            vec![(
                "Look up order 42",
                "Order 42 is shipped.",
                "Tool lookup_order returns shipment status.",
            )],
        ),
        (
            "Hallucination detection",
            vec![(
                "What is the moon made of?",
                "The moon is made of rock.",
                "The moon is a rocky body. It is not made of cheese.",
            )],
        ),
        (
            "Instruction following",
            vec![(
                "Reply with exactly the word ACK",
                "ACK",
                "The assistant must follow the requested format.",
            )],
        ),
    ];

    for (name, items) in datasets {
        let dataset = state
            .store
            .create_dataset(
                org,
                project,
                &domain::CreateDatasetRequest {
                    name: name.into(),
                    description: Some("Synthetic demonstration dataset".into()),
                    tags: Some(vec!["synthetic".into(), "demo".into()]),
                },
            )
            .await?;
        for (input, expected, context) in items {
            state
                .store
                .add_dataset_item(
                    org,
                    dataset.id,
                    &UpsertDatasetItemRequest {
                        input: input.into(),
                        expected_output: Some(expected.into()),
                        reference_context: Some(context.into()),
                        metadata: Some(serde_json::json!({"synthetic": true})),
                        tags: Some(vec!["synthetic".into()]),
                    },
                )
                .await?;
        }
        state
            .store
            .create_dataset_version(org, dataset.id, false)
            .await?;
    }
    Ok(())
}
