use axum::extract::{Multipart, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::{Duration, Utc};
use domain::*;
use security::{
    generate_api_key, hash_api_key, hash_password, hash_refresh, rotate_refresh_token,
    validate_provider_url, verify_password, SsrfPolicy,
};
use serde::Deserialize;
use serde_json::{json, Value};
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;
use uuid::Uuid;
use validator::Validate;

use crate::auth::{require_project, AuthUser};
use crate::error::ApiError;
use crate::state::AppState;

#[derive(OpenApi)]
#[openapi(
    paths(
        health_live,
        health_ready,
        register,
        login,
        list_projects,
        create_project
    ),
    components(schemas(Project, CreateProjectRequest, TokenResponse, RegisterRequest, LoginRequest, ErrorBody)),
    tags((name = "llm-eval", description = "LLM evaluation and observability API"))
)]
struct ApiDoc;

pub fn router(state: AppState) -> Router {
    Router::new()
        .merge(SwaggerUi::new("/docs").url("/api/v1/openapi.json", ApiDoc::openapi()))
        .route("/health/live", get(health_live))
        .route("/health/ready", get(health_ready))
        .route("/metrics", get(metrics))
        .route("/api/v1/auth/register", post(register))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/refresh", post(refresh))
        .route("/api/v1/projects", get(list_projects).post(create_project))
        .route(
            "/api/v1/projects/{id}",
            get(get_project).patch(update_project),
        )
        .route(
            "/api/v1/projects/{id}/api-keys",
            get(list_keys).post(create_key),
        )
        .route(
            "/api/v1/projects/{id}/providers",
            get(list_providers).post(upsert_provider),
        )
        .route(
            "/api/v1/projects/{id}/alerts",
            get(list_alerts).post(upsert_alert),
        )
        .route(
            "/api/v1/evaluations",
            get(list_evaluations).post(create_evaluation),
        )
        .route("/api/v1/evaluations/batch", post(create_batch_evaluation))
        .route("/api/v1/evaluations/{id}", get(get_evaluation))
        .route("/api/v1/evaluations/{id}/cancel", post(cancel_evaluation))
        .route("/api/v1/traces", get(list_traces).post(ingest_trace))
        .route("/api/v1/traces/batch", post(ingest_trace_batch))
        .route("/api/v1/traces/{id}", get(get_trace))
        .route("/api/v1/spans", post(ingest_span))
        .route("/api/v1/datasets", get(list_datasets).post(create_dataset))
        .route("/api/v1/datasets/{id}", get(get_dataset))
        .route(
            "/api/v1/datasets/{id}/items",
            get(list_dataset_items).post(add_dataset_item),
        )
        .route(
            "/api/v1/datasets/{id}/items/{item_id}",
            patch(update_dataset_item),
        )
        .route(
            "/api/v1/datasets/{id}/versions",
            get(list_versions).post(create_version),
        )
        .route("/api/v1/datasets/{id}/import", post(import_dataset))
        .route("/api/v1/datasets/{id}/export", get(export_dataset))
        .route(
            "/api/v1/experiments",
            get(list_experiments).post(create_experiment),
        )
        .route("/api/v1/experiments/compare", post(compare_experiments))
        .route("/api/v1/experiments/{id}", get(get_experiment))
        .route("/api/v1/experiments/{id}/results", get(experiment_results))
        .route("/api/v1/experiments/{id}/cancel", post(cancel_experiment))
        .route("/api/v1/prompts", get(list_prompts).post(create_prompt))
        .route("/api/v1/prompts/{id}", get(get_prompt))
        .route("/api/v1/prompts/{id}/versions", post(create_prompt_version))
        .route("/api/v1/prompts/{id}/compare", get(compare_prompt_versions))
        .route("/api/v1/prompts/{id}/render", post(render_prompt))
        .route("/api/v1/analytics/overview", get(analytics_overview))
        .route("/api/v1/analytics/latency", get(analytics_latency))
        .route("/api/v1/analytics/token-usage", get(analytics_tokens))
        .route("/api/v1/analytics/costs", get(analytics_costs))
        .route(
            "/api/v1/analytics/evaluation-quality",
            get(analytics_quality),
        )
        .route("/api/v1/analytics/errors", get(analytics_errors))
        .with_state(state)
}

fn rid(headers: &HeaderMap) -> String {
    headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::now_v7().to_string())
}

fn map_err(err: impl Into<DomainError>, headers: &HeaderMap) -> ApiError {
    ApiError::new(err.into(), rid(headers))
}

#[utoipa::path(get, path = "/health/live", responses((status = 200, body = HealthStatus)))]
async fn health_live() -> Json<HealthStatus> {
    Json(HealthStatus {
        status: "ok".into(),
        checks: json!({}),
    })
}

#[utoipa::path(get, path = "/health/ready", responses((status = 200, body = HealthStatus)))]
async fn health_ready(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<HealthStatus>, ApiError> {
    persistence::ping_postgres(&state.pool)
        .await
        .map_err(|err| map_err(err, &headers))?;
    persistence::ping_redis(&state.redis)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(HealthStatus {
        status: "ok".into(),
        checks: json!({"postgres": "ok", "redis": "ok"}),
    }))
}

async fn metrics() -> String {
    observability::render_prometheus()
}

#[utoipa::path(post, path = "/api/v1/auth/register", request_body = RegisterRequest, responses((status = 200, body = TokenResponse)))]
async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RegisterRequest>,
) -> Result<Json<TokenResponse>, ApiError> {
    req.validate()
        .map_err(|err| map_err(DomainError::Validation(err.to_string()), &headers))?;
    rate_limit(&state, &headers).await?;
    let password_hash = hash_password(&req.password)
        .map_err(|err| map_err(DomainError::Internal(err.to_string()), &headers))?;
    let (user, org, role) = state
        .store
        .create_user_org(
            &req.email,
            &password_hash,
            &req.display_name,
            &req.organisation_name,
        )
        .await
        .map_err(|err| map_err(err, &headers))?;
    issue_session(&state, user, org.id, role, &headers).await
}

#[utoipa::path(post, path = "/api/v1/auth/login", request_body = LoginRequest, responses((status = 200, body = TokenResponse)))]
async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Result<Json<TokenResponse>, ApiError> {
    rate_limit(&state, &headers).await?;
    let found = state
        .store
        .find_user_by_email(&req.email)
        .await
        .map_err(|err| map_err(err, &headers))?
        .ok_or_else(|| {
            map_err(
                DomainError::Unauthorised("invalid credentials".into()),
                &headers,
            )
        })?;
    let (user, hash, org, role) = found;
    let ok = verify_password(&req.password, &hash)
        .map_err(|err| map_err(DomainError::Internal(err.to_string()), &headers))?;
    if !ok {
        return Err(map_err(
            DomainError::Unauthorised("invalid credentials".into()),
            &headers,
        ));
    }
    issue_session(&state, user, org, role, &headers).await
}

async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RefreshRequest>,
) -> Result<Json<TokenResponse>, ApiError> {
    let taken = state
        .store
        .take_refresh_token(&hash_refresh(&req.refresh_token))
        .await
        .map_err(|err| map_err(err, &headers))?
        .ok_or_else(|| {
            map_err(
                DomainError::Unauthorised("invalid refresh token".into()),
                &headers,
            )
        })?;
    let (user_id, org, role) = taken;
    let user = User {
        id: user_id,
        email: String::new(),
        display_name: String::new(),
        created_at: Utc::now(),
    };
    issue_session(&state, user, org, role, &headers).await
}

async fn issue_session(
    state: &AppState,
    user: User,
    org: OrganisationId,
    role: Role,
    headers: &HeaderMap,
) -> Result<Json<TokenResponse>, ApiError> {
    let pair = state
        .tokens
        .issue(user.id, org, role)
        .map_err(|err| map_err(DomainError::Internal(err.to_string()), headers))?;
    let (refresh_token, refresh_token_hash) = rotate_refresh_token();
    state
        .store
        .store_refresh_token(
            user.id,
            org,
            &refresh_token_hash,
            Utc::now() + Duration::seconds(state.tokens.refresh_ttl_secs()),
        )
        .await
        .map_err(|err| map_err(err, headers))?;
    Ok(Json(TokenResponse {
        access_token: pair.access_token,
        refresh_token,
        token_type: "Bearer".into(),
        expires_in: pair.expires_in,
        user,
        organisation_id: org,
        role,
    }))
}

#[utoipa::path(get, path = "/api/v1/projects", responses((status = 200)))]
async fn list_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(page): Query<PageQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Page<Project>>, ApiError> {
    let cursor = page
        .cursor
        .as_deref()
        .map(decode_cursor)
        .transpose()
        .map_err(|err| map_err(err, &headers))?;
    let projects = state
        .store
        .list_projects(auth.organisation_id, page.limit(), cursor)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(projects))
}

#[utoipa::path(post, path = "/api/v1/projects", request_body = CreateProjectRequest, responses((status = 200, body = Project)))]
async fn create_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    AuthUser(auth): AuthUser,
    Json(req): Json<CreateProjectRequest>,
) -> Result<Json<Project>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    req.validate()
        .map_err(|err| map_err(DomainError::Validation(err.to_string()), &headers))?;
    let project = state
        .store
        .create_project(auth.organisation_id, &req)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(project))
}

async fn get_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Project>, ApiError> {
    let project_id = ProjectId::from(id);
    require_project(&auth, project_id).map_err(|err| map_err(err, &headers))?;
    let project = state
        .store
        .get_project(auth.organisation_id, project_id)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(project))
}

async fn update_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
    Json(req): Json<UpdateProjectRequest>,
) -> Result<Json<Project>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let project = state
        .store
        .update_project(auth.organisation_id, ProjectId::from(id), &req)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(project))
}

async fn list_keys(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Vec<ApiKeyRecord>>, ApiError> {
    auth.require_admin().map_err(|err| map_err(err, &headers))?;
    let keys = state
        .store
        .list_api_keys(auth.organisation_id, ProjectId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(keys))
}

#[derive(Deserialize)]
struct CreateKeyRequest {
    name: String,
}

async fn create_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
    Json(req): Json<CreateKeyRequest>,
) -> Result<Json<CreatedApiKey>, ApiError> {
    auth.require_admin().map_err(|err| map_err(err, &headers))?;
    let material = generate_api_key();
    let record = state
        .store
        .insert_api_key(
            auth.organisation_id,
            ProjectId::from(id),
            &req.name,
            &material.prefix,
            &material.hash,
            auth.user_id,
        )
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(CreatedApiKey {
        key: record,
        secret: material.secret,
    }))
}

async fn list_providers(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Vec<ProviderConfiguration>>, ApiError> {
    let items = state
        .store
        .list_providers(auth.organisation_id, ProjectId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(items))
}

async fn upsert_provider(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
    Json(req): Json<UpsertProviderRequest>,
) -> Result<Json<ProviderConfiguration>, ApiError> {
    auth.require_admin().map_err(|err| map_err(err, &headers))?;
    if let Some(url) = &req.base_url {
        validate_provider_url(
            url,
            &SsrfPolicy {
                allow_local: state.config.allow_local_providers,
                trusted_hosts: state.config.trusted_provider_hosts.clone(),
            },
        )
        .map_err(|err| map_err(DomainError::Validation(err.to_string()), &headers))?;
    }
    let encrypted = req.api_key.as_ref().map(|key| hash_api_key(key));
    let saved = state
        .store
        .upsert_provider(auth.organisation_id, ProjectId::from(id), &req, encrypted)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(saved))
}

async fn list_alerts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Vec<AlertRule>>, ApiError> {
    let items = state
        .store
        .list_alert_rules(auth.organisation_id, ProjectId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(items))
}

async fn upsert_alert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
    Json(req): Json<UpsertAlertRuleRequest>,
) -> Result<Json<AlertRule>, ApiError> {
    auth.require_admin().map_err(|err| map_err(err, &headers))?;
    let rule = state
        .store
        .upsert_alert_rule(auth.organisation_id, ProjectId::from(id), &req)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(rule))
}

#[derive(Deserialize)]
struct ProjectQuery {
    project_id: Option<Uuid>,
    limit: Option<i64>,
    cursor: Option<String>,
    status: Option<String>,
    q: Option<String>,
    format: Option<String>,
}

fn resolve_project(auth: &AuthContext, query: &ProjectQuery) -> Result<ProjectId, DomainError> {
    if let Some(scoped) = auth.project_id {
        return Ok(scoped);
    }
    query
        .project_id
        .map(ProjectId::from)
        .ok_or_else(|| DomainError::Validation("project_id is required".into()))
}

async fn create_evaluation(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
    Json(req): Json<CreateEvaluationRequest>,
) -> Result<(StatusCode, Json<EvaluationRun>), ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    state
        .store
        .get_project(auth.organisation_id, project_id)
        .await
        .map_err(|err| map_err(err, &headers))?;
    let run = state
        .store
        .create_evaluation_run(
            auth.organisation_id,
            project_id,
            "single",
            json!({"request": req, "metrics": req.metrics, "config": req.config}),
            req.idempotency_key.clone(),
        )
        .await
        .map_err(|err| map_err(err, &headers))?;
    enqueue(
        &state,
        &auth,
        project_id,
        JobKind::Evaluation,
        json!({"run_id": run.id, "items": [req]}),
        &headers,
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(run)))
}

async fn create_batch_evaluation(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
    Json(req): Json<BatchEvaluationRequest>,
) -> Result<(StatusCode, Json<EvaluationRun>), ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let run = state
        .store
        .create_evaluation_run(
            auth.organisation_id,
            project_id,
            "batch",
            json!({"metrics": req.metrics, "config": req.config}),
            req.idempotency_key.clone(),
        )
        .await
        .map_err(|err| map_err(err, &headers))?;
    enqueue(
        &state,
        &auth,
        project_id,
        JobKind::Evaluation,
        json!({"run_id": run.id, "batch": req}),
        &headers,
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(run)))
}

async fn list_evaluations(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Page<EvaluationRun>>, ApiError> {
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let cursor = query
        .cursor
        .as_deref()
        .map(decode_cursor)
        .transpose()
        .map_err(|err| map_err(err, &headers))?;
    let page = state
        .store
        .list_evaluation_runs(
            auth.organisation_id,
            project_id,
            query.limit.unwrap_or(50).clamp(1, 200),
            cursor,
        )
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(page))
}

async fn get_evaluation(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Value>, ApiError> {
    let run = state
        .store
        .get_evaluation_run(auth.organisation_id, EvaluationRunId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    let results = state
        .store
        .list_evaluation_results(auth.organisation_id, run.id)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(json!({"run": run, "results": results})))
}

async fn cancel_evaluation(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<EvaluationRun>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    state
        .store
        .set_evaluation_status(EvaluationRunId::from(id), "cancelled", None)
        .await
        .map_err(|err| map_err(err, &headers))?;
    let run = state
        .store
        .get_evaluation_run(auth.organisation_id, EvaluationRunId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(run))
}

async fn ingest_trace(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
    Json(req): Json<IngestTraceRequest>,
) -> Result<Json<TraceDetail>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    if rand_sample(state.config.trace_sample_ratio) {
        let detail = persist_trace(&state, &auth, project_id, req, &headers).await?;
        observability::record_trace_ingest(1);
        Ok(Json(detail))
    } else {
        Ok(Json(TraceDetail {
            trace: TraceRecord {
                id: TraceId::new(),
                project_id,
                session_id: req.session_id,
                request_id: req.request_id,
                name: req.name,
                status: "sampled_out".into(),
                started_at: Utc::now(),
                ended_at: None,
                duration_ms: None,
                metadata: json!({"sampled": false}),
            },
            spans: vec![],
        }))
    }
}

async fn ingest_trace_batch(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
    Json(req): Json<BatchTraceRequest>,
) -> Result<Json<Vec<TraceDetail>>, ApiError> {
    let mut out = Vec::new();
    for trace in req.traces {
        let Json(detail) = ingest_trace(
            State(state.clone()),
            headers.clone(),
            Query(ProjectQuery {
                project_id: query.project_id,
                limit: None,
                cursor: None,
                status: None,
                q: None,
                format: None,
            }),
            AuthUser(auth.clone()),
            Json(trace),
        )
        .await?;
        out.push(detail);
    }
    Ok(Json(out))
}

async fn persist_trace(
    state: &AppState,
    auth: &AuthContext,
    project_id: ProjectId,
    mut req: IngestTraceRequest,
    headers: &HeaderMap,
) -> Result<TraceDetail, ApiError> {
    if let Some(meta) = req.metadata.as_mut() {
        *meta = observability::truncate_payload(
            &observability::redact_json(meta),
            state.config.trace_payload_limit_bytes,
        );
    }
    if let Some(spans) = req.spans.as_mut() {
        for span in spans {
            if let Some(input) = span.input.as_mut() {
                *input = observability::truncate_payload(
                    &observability::redact_json(input),
                    state.config.trace_payload_limit_bytes,
                );
            }
            if let Some(output) = span.output.as_mut() {
                *output = observability::truncate_payload(
                    &observability::redact_json(output),
                    state.config.trace_payload_limit_bytes,
                );
            }
        }
    }
    let detail = state
        .store
        .insert_trace(auth.organisation_id, project_id, &req)
        .await
        .map_err(|err| map_err(err, headers))?;
    if let Some(endpoint) = &state.config.otlp_endpoint {
        let endpoint = endpoint.clone();
        let exported = detail.clone();
        tokio::spawn(async move {
            observability::export_trace(&endpoint, &exported).await;
        });
    }
    Ok(detail)
}

async fn list_traces(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Page<TraceRecord>>, ApiError> {
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let cursor = query
        .cursor
        .as_deref()
        .map(decode_cursor)
        .transpose()
        .map_err(|err| map_err(err, &headers))?;
    let page = state
        .store
        .list_traces(
            auth.organisation_id,
            project_id,
            query.limit.unwrap_or(50).clamp(1, 200),
            cursor,
            query.status.as_deref(),
        )
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(page))
}

async fn get_trace(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<TraceDetail>, ApiError> {
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let detail = state
        .store
        .get_trace(auth.organisation_id, project_id, TraceId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(detail))
}

async fn ingest_span(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
    Json(req): Json<IngestSpanRequest>,
) -> Result<Json<SpanRecord>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let trace_id = req.trace_id.map(TraceId::from).ok_or_else(|| {
        map_err(
            DomainError::Validation("trace_id is required".into()),
            &headers,
        )
    })?;
    let span = state
        .store
        .insert_span(auth.organisation_id, project_id, trace_id, &req)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(span))
}

async fn create_dataset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
    Json(req): Json<CreateDatasetRequest>,
) -> Result<Json<Dataset>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let dataset = state
        .store
        .create_dataset(auth.organisation_id, project_id, &req)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(dataset))
}

async fn list_datasets(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Vec<Dataset>>, ApiError> {
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let items = state
        .store
        .list_datasets(auth.organisation_id, project_id, query.q.as_deref())
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(items))
}

async fn get_dataset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Value>, ApiError> {
    let dataset = state
        .store
        .get_dataset(auth.organisation_id, DatasetId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    let items = state
        .store
        .list_dataset_items(auth.organisation_id, dataset.id)
        .await
        .map_err(|err| map_err(err, &headers))?;
    let versions = state
        .store
        .list_dataset_versions(auth.organisation_id, dataset.id)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(
        json!({"dataset": dataset, "items": items, "versions": versions}),
    ))
}

async fn add_dataset_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
    Json(req): Json<UpsertDatasetItemRequest>,
) -> Result<Json<DatasetItem>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let item = state
        .store
        .add_dataset_item(auth.organisation_id, DatasetId::from(id), &req)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(item))
}

async fn update_dataset_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    AuthUser(auth): AuthUser,
    Json(req): Json<UpsertDatasetItemRequest>,
) -> Result<Json<DatasetItem>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    req.validate()
        .map_err(|err| map_err(DomainError::Validation(err.to_string()), &headers))?;
    let item = state
        .store
        .update_dataset_item(
            auth.organisation_id,
            DatasetId::from(id),
            DatasetItemId::from(item_id),
            &req,
        )
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(item))
}

async fn list_dataset_items(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Vec<DatasetItem>>, ApiError> {
    let items = state
        .store
        .list_dataset_items(auth.organisation_id, DatasetId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(items))
}

async fn create_version(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<DatasetVersion>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let version = state
        .store
        .create_dataset_version(auth.organisation_id, DatasetId::from(id), false)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(version))
}

async fn list_versions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Vec<DatasetVersion>>, ApiError> {
    let versions = state
        .store
        .list_dataset_versions(auth.organisation_id, DatasetId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(versions))
}

async fn import_dataset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
    mut multipart: Multipart,
) -> Result<Json<Value>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let mut bytes = Vec::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|err| map_err(DomainError::Validation(err.to_string()), &headers))?
    {
        bytes = field
            .bytes()
            .await
            .map_err(|err| map_err(DomainError::Validation(err.to_string()), &headers))?
            .to_vec();
    }
    let service = datasets::DatasetService::new(state.store.clone());
    let count = service
        .import_bytes(
            auth.organisation_id,
            DatasetId::from(id),
            query.format.as_deref().unwrap_or("jsonl"),
            &bytes,
        )
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(json!({"imported": count})))
}

async fn export_dataset(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<String, ApiError> {
    let service = datasets::DatasetService::new(state.store.clone());
    service
        .export(
            auth.organisation_id,
            DatasetId::from(id),
            query.format.as_deref().unwrap_or("jsonl"),
        )
        .await
        .map_err(|err| map_err(err, &headers))
}

async fn create_experiment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
    Json(req): Json<CreateExperimentRequest>,
) -> Result<(StatusCode, Json<Experiment>), ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let experiment = state
        .store
        .create_experiment(auth.organisation_id, project_id, &req)
        .await
        .map_err(|err| map_err(err, &headers))?;
    enqueue(
        &state,
        &auth,
        project_id,
        JobKind::BatchExperiment,
        json!({"experiment_id": experiment.id}),
        &headers,
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(experiment)))
}

async fn list_experiments(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Vec<Experiment>>, ApiError> {
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let items = state
        .store
        .list_experiments(auth.organisation_id, project_id)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(items))
}

async fn get_experiment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Experiment>, ApiError> {
    let experiment = state
        .store
        .get_experiment(auth.organisation_id, ExperimentId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(experiment))
}

async fn experiment_results(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Vec<Value>>, ApiError> {
    let results = state
        .store
        .list_experiment_results(auth.organisation_id, ExperimentId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(results))
}

async fn cancel_experiment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Experiment>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    state
        .store
        .set_experiment_status(ExperimentId::from(id), "cancelled")
        .await
        .map_err(|err| map_err(err, &headers))?;
    get_experiment(State(state), headers, Path(id), AuthUser(auth)).await
}

async fn compare_experiments(
    State(state): State<AppState>,
    headers: HeaderMap,
    AuthUser(auth): AuthUser,
    Json(req): Json<CompareExperimentsRequest>,
) -> Result<Json<ExperimentComparison>, ApiError> {
    let service = experiments::ExperimentService::new(state.store.clone());
    let comparison = service
        .compare(auth.organisation_id, &req.experiment_ids)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(comparison))
}

async fn create_prompt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
    Json(req): Json<CreatePromptRequest>,
) -> Result<Json<Value>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let (prompt, version) = state
        .store
        .create_prompt(auth.organisation_id, project_id, &req)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(json!({"prompt": prompt, "version": version})))
}

async fn list_prompts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Vec<Prompt>>, ApiError> {
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let items = state
        .store
        .list_prompts(auth.organisation_id, project_id)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(items))
}

async fn get_prompt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Value>, ApiError> {
    let prompt = state
        .store
        .get_prompt(auth.organisation_id, PromptId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    let versions = state
        .store
        .list_prompt_versions(auth.organisation_id, prompt.id)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(json!({"prompt": prompt, "versions": versions})))
}

async fn create_prompt_version(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    AuthUser(auth): AuthUser,
    Json(req): Json<CreatePromptVersionRequest>,
) -> Result<Json<PromptVersion>, ApiError> {
    auth.require_write().map_err(|err| map_err(err, &headers))?;
    let version = state
        .store
        .insert_prompt_version(auth.organisation_id, PromptId::from(id), &req.template)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(version))
}

#[derive(Deserialize)]
struct PromptCompareQuery {
    left: Uuid,
    right: Uuid,
}

async fn compare_prompt_versions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<PromptCompareQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Value>, ApiError> {
    let prompt = state
        .store
        .get_prompt(auth.organisation_id, PromptId::from(id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    let left = state
        .store
        .get_prompt_version(auth.organisation_id, PromptVersionId::from(query.left))
        .await
        .map_err(|err| map_err(err, &headers))?;
    let right = state
        .store
        .get_prompt_version(auth.organisation_id, PromptVersionId::from(query.right))
        .await
        .map_err(|err| map_err(err, &headers))?;
    if left.prompt_id != prompt.id || right.prompt_id != prompt.id {
        return Err(map_err(
            DomainError::Validation("prompt versions must belong to the requested prompt".into()),
            &headers,
        ));
    }
    Ok(Json(json!({
        "prompt_id": prompt.id,
        "left": left,
        "right": right,
        "template_changed": left.template != right.template,
        "variables_changed": left.variables != right.variables,
    })))
}

#[derive(Deserialize)]
struct RenderRequest {
    version_id: Uuid,
    variables: Value,
}

async fn render_prompt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(_id): Path<Uuid>,
    AuthUser(auth): AuthUser,
    Json(req): Json<RenderRequest>,
) -> Result<Json<Value>, ApiError> {
    let version = state
        .store
        .get_prompt_version(auth.organisation_id, PromptVersionId::from(req.version_id))
        .await
        .map_err(|err| map_err(err, &headers))?;
    let rendered = persistence::render_prompt(&version.template, &req.variables)
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(
        json!({"rendered": rendered, "variables": version.variables}),
    ))
}

async fn analytics_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<AnalyticsOverview>, ApiError> {
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let overview = state
        .store
        .analytics_overview(auth.organisation_id, project_id)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(overview))
}

async fn analytics_latency(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Value>, ApiError> {
    analytics_kind(state, headers, query, auth, "latency").await
}
async fn analytics_tokens(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Value>, ApiError> {
    analytics_kind(state, headers, query, auth, "token-usage").await
}
async fn analytics_costs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Value>, ApiError> {
    analytics_kind(state, headers, query, auth, "costs").await
}
async fn analytics_quality(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Value>, ApiError> {
    analytics_kind(state, headers, query, auth, "evaluation-quality").await
}
async fn analytics_errors(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ProjectQuery>,
    AuthUser(auth): AuthUser,
) -> Result<Json<Value>, ApiError> {
    analytics_kind(state, headers, query, auth, "errors").await
}

async fn analytics_kind(
    state: AppState,
    headers: HeaderMap,
    query: ProjectQuery,
    auth: AuthContext,
    kind: &str,
) -> Result<Json<Value>, ApiError> {
    let project_id = resolve_project(&auth, &query).map_err(|err| map_err(err, &headers))?;
    let series = state
        .store
        .analytics_series(auth.organisation_id, project_id, kind)
        .await
        .map_err(|err| map_err(err, &headers))?;
    Ok(Json(series))
}

async fn enqueue(
    state: &AppState,
    auth: &AuthContext,
    project_id: ProjectId,
    kind: JobKind,
    payload: Value,
    headers: &HeaderMap,
) -> Result<(), ApiError> {
    let job = state
        .jobs
        .enqueue(auth.organisation_id, project_id, kind, payload, None)
        .await
        .map_err(|err| map_err(err, headers))?;
    state
        .redis
        .xadd_job("jobs", &job.id.to_string(), kind.as_str())
        .await
        .map_err(|err| map_err(err, headers))?;
    Ok(())
}

async fn rate_limit(_state: &AppState, _headers: &HeaderMap) -> Result<(), ApiError> {
    Ok(())
}

fn rand_sample(ratio: f64) -> bool {
    if ratio >= 1.0 {
        true
    } else if ratio <= 0.0 {
        false
    } else {
        rand_like() < ratio
    }
}

fn rand_like() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    (nanos % 10_000) as f64 / 10_000.0
}
