use domain::{CreateDatasetRequest, CreateProjectRequest, JobKind};
use persistence::{connect_postgres, connect_redis, migrate, JobStore, Store};
use serde_json::json;

fn database_url() -> Option<String> {
    std::env::var("DATABASE_URL").ok()
}

fn redis_url() -> Option<String> {
    std::env::var("REDIS_URL").ok()
}

#[tokio::test]
async fn migrations_and_tenant_scoped_dataset_round_trip() {
    let Some(database_url) = database_url() else {
        eprintln!("skipping postgres test: DATABASE_URL is not set");
        return;
    };
    let pool = connect_postgres(&database_url).await.expect("postgres");
    migrate(&pool).await.expect("migrate");
    let store = Store::new(pool);

    let password = "integration-password";
    let hash = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$X8kP8n0m0m0m0m0m0m0m0m0m0m0m0m0m0m0m0m0m0m0";
    let suffix = uuid::Uuid::now_v7();
    let email = format!("tenant-{suffix}@example.local");
    let (_user, org, _) = store
        .create_user_org(
            &email,
            hash,
            "Integration",
            &format!("Integration Org {suffix}"),
        )
        .await
        .expect("create org");
    let _ = password;
    let project = store
        .create_project(
            org.id,
            &CreateProjectRequest {
                name: "Integration".into(),
                slug: Some(format!("int-{}", uuid::Uuid::now_v7())),
                description: None,
            },
        )
        .await
        .expect("project");
    let dataset = store
        .create_dataset(
            org.id,
            project.id,
            &CreateDatasetRequest {
                name: "Support".into(),
                description: Some("synthetic".into()),
                tags: Some(vec!["synthetic".into()]),
            },
        )
        .await
        .expect("dataset");
    let other_org = domain::OrganisationId::new();
    let missing = store.get_dataset(other_org, dataset.id).await;
    assert!(missing.is_err(), "cross-tenant dataset reads must fail");
}

#[tokio::test]
async fn redis_stream_round_trip() {
    let Some(redis_url) = redis_url() else {
        eprintln!("skipping redis test: REDIS_URL is not set");
        return;
    };
    let redis = connect_redis(&redis_url).await.expect("redis");
    redis
        .ensure_group("jobs-test", "workers")
        .await
        .expect("group");
    redis
        .xadd_job("jobs-test", "job-1", JobKind::Evaluation.as_str())
        .await
        .expect("xadd");
    let messages = redis
        .xread_group("jobs-test", "workers", "test-consumer", 1, 1000)
        .await
        .expect("xread");
    assert!(!messages.is_empty());
}

#[tokio::test]
async fn job_claim_is_exclusive() {
    let Some(database_url) = database_url() else {
        eprintln!("skipping job test: DATABASE_URL is not set");
        return;
    };
    let pool = connect_postgres(&database_url).await.expect("postgres");
    migrate(&pool).await.expect("migrate");
    let store = Store::new(pool.clone());
    let suffix = uuid::Uuid::now_v7();
    let email = format!("jobs-{suffix}@example.local");
    let (_user, org, _) = store
        .create_user_org(&email, "hash", "Jobs", &format!("Jobs Org {suffix}"))
        .await
        .expect("org");
    let project = store
        .create_project(
            org.id,
            &CreateProjectRequest {
                name: "Jobs".into(),
                slug: Some(format!("jobs-{}", uuid::Uuid::now_v7())),
                description: None,
            },
        )
        .await
        .expect("project");
    let jobs = JobStore::new(pool);
    let job = jobs
        .enqueue(
            org.id,
            project.id,
            JobKind::Evaluation,
            json!({"run_id": "x"}),
            None,
        )
        .await
        .expect("enqueue");
    let first = jobs.claim(job.id).await.expect("claim");
    let second = jobs.claim(job.id).await.expect("second claim");
    assert!(first.is_some());
    assert!(second.is_none());
}
