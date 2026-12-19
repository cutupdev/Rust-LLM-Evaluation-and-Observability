mod auth;
mod error;
mod routes;
mod seed;
mod state;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use anyhow::Context;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderName, HeaderValue, Method};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::Router;
use config::AppConfig;
use tokio::net::TcpListener;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing::info;
use uuid::Uuid;

use crate::state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = AppConfig::from_env().context("failed to load configuration")?;

    let pool = persistence::connect_postgres(&config.database_url)
        .await
        .context("failed to connect to postgres")?;
    persistence::migrate(&pool)
        .await
        .context("failed to run migrations")?;
    let redis = persistence::connect_redis(&config.redis_url)
        .await
        .context("failed to connect to redis")?;
    redis
        .ensure_group("jobs", "workers")
        .await
        .context("failed to create redis consumer group")?;

    let state = AppState::new(config.clone(), pool, redis)?;
    if config.demo_mode {
        seed::ensure_demo(&state).await?;
    }

    let metrics = observability::init(&config);
    info!(
        metrics_enabled = metrics.enabled(),
        "observability initialised"
    );
    let app = build_router(state, &config);
    let addr: SocketAddr = config.bind_addr;
    info!(%addr, "api server listening");
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

pub fn build_router(state: AppState, config: &AppConfig) -> Router {
    let origins = config
        .cors_origins
        .iter()
        .filter_map(|origin| origin.parse::<HeaderValue>().ok())
        .collect::<Vec<_>>();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ACCEPT,
            HeaderName::from_static("x-api-key"),
            HeaderName::from_static("x-request-id"),
        ])
        .allow_credentials(true);

    routes::router(state.clone())
        .layer(middleware::from_fn_with_state(state, rate_limit_middleware))
        .layer(middleware::from_fn(observe_request))
        .layer(DefaultBodyLimit::max(config.request_body_limit_bytes))
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            config.request_timeout.max(Duration::from_secs(1)),
        ))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
}

async fn observe_request(mut request: Request<Body>, next: Next) -> Response {
    let started = Instant::now();
    let method = request.method().as_str().to_string();
    let route = normalise_route(request.uri().path());
    let request_id = request
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    if let Ok(value) = request_id.parse() {
        request.headers_mut().insert("x-request-id", value);
    }
    let mut response = next.run(request).await;
    if let Ok(value) = request_id.parse() {
        response.headers_mut().insert("x-request-id", value);
    }
    observability::record_http(&method, &route, response.status().as_u16(), started);
    response
}

async fn rate_limit_middleware(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Result<Response, crate::error::ApiError> {
    if !request.uri().path().starts_with("/api/v1") {
        return Ok(next.run(request).await);
    }
    let request_id = request
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("unknown")
        .to_string();
    let client = request
        .headers()
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("local");
    let identity = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(|value| {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            value.hash(&mut hasher);
            format!("{:x}", hasher.finish())
        })
        .unwrap_or_else(|| client.to_string());
    let count = state
        .redis
        .incr_rate_limit(&format!("rl:{identity}"), 60)
        .await
        .map_err(|err| crate::error::ApiError::new(err.into(), request_id.clone()))?;
    if count > state.config.rate_limit_per_minute {
        return Err(crate::error::ApiError::new(
            domain::DomainError::RateLimited("too many requests".into()),
            request_id,
        ));
    }
    Ok(next.run(request).await)
}

fn normalise_route(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if Uuid::parse_str(segment).is_ok() {
                "{id}"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    info!("shutdown signal received");
}
