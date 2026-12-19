use std::env;
use std::net::SocketAddr;
use std::time::Duration;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable {0}")]
    Missing(&'static str),
    #[error("invalid value for {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub app_env: String,
    pub demo_mode: bool,
    pub bind_addr: SocketAddr,
    pub database_url: String,
    pub redis_url: String,
    pub jwt_secret: String,
    pub jwt_access_ttl: Duration,
    pub jwt_refresh_ttl: Duration,
    pub cors_origins: Vec<String>,
    pub request_body_limit_bytes: usize,
    pub request_timeout: Duration,
    pub rate_limit_per_minute: u32,
    pub worker_concurrency: usize,
    pub evaluation_concurrency: usize,
    pub provider_timeout: Duration,
    pub provider_max_retries: u32,
    pub allow_local_providers: bool,
    pub trusted_provider_hosts: Vec<String>,
    pub default_provider: String,
    pub openai_api_key: Option<String>,
    pub openai_base_url: String,
    pub anthropic_api_key: Option<String>,
    pub anthropic_base_url: String,
    pub ollama_base_url: String,
    pub otlp_endpoint: Option<String>,
    pub trace_sample_ratio: f64,
    pub trace_payload_limit_bytes: usize,
    pub trace_retention_days: i64,
    pub evaluation_retention_days: i64,
    pub log_json: bool,
    pub rust_log: String,
    pub metrics_enabled: bool,
    pub demo_email: String,
    pub demo_password: String,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let _ = dotenvy::dotenv();

        let app_env = env_or("APP_ENV", "development");
        let demo_mode = parse_bool("DEMO_MODE", true)?;
        let bind_addr =
            env_or("BIND_ADDR", "0.0.0.0:8080")
                .parse()
                .map_err(|err| ConfigError::Invalid {
                    name: "BIND_ADDR",
                    reason: format!("{err}"),
                })?;

        let jwt_secret = match env::var("JWT_SECRET") {
            Ok(value) if value.len() >= 32 => value,
            Ok(_) => {
                return Err(ConfigError::Invalid {
                    name: "JWT_SECRET",
                    reason: "must be at least 32 characters".into(),
                })
            }
            Err(_) if demo_mode || app_env == "development" || app_env == "test" => {
                "dev-only-jwt-secret-change-me-32b!".into()
            }
            Err(_) => return Err(ConfigError::Missing("JWT_SECRET")),
        };

        Ok(Self {
            app_env,
            demo_mode,
            bind_addr,
            database_url: env_or(
                "DATABASE_URL",
                "postgres://eval:eval@127.0.0.1:5432/llm_eval",
            ),
            redis_url: env_or("REDIS_URL", "redis://127.0.0.1:6379"),
            jwt_secret,
            jwt_access_ttl: Duration::from_secs(parse_u64("JWT_ACCESS_TTL_SECS", 900)?),
            jwt_refresh_ttl: Duration::from_secs(parse_u64("JWT_REFRESH_TTL_SECS", 604_800)?),
            cors_origins: split_csv(&env_or(
                "CORS_ORIGINS",
                "http://localhost:3000,http://127.0.0.1:3000",
            )),
            request_body_limit_bytes: parse_usize("REQUEST_BODY_LIMIT_BYTES", 1_048_576)?,
            request_timeout: Duration::from_secs(parse_u64("REQUEST_TIMEOUT_SECS", 30)?),
            rate_limit_per_minute: parse_u32("RATE_LIMIT_PER_MINUTE", 120)?,
            worker_concurrency: parse_usize("WORKER_CONCURRENCY", 4)?,
            evaluation_concurrency: parse_usize("EVALUATION_CONCURRENCY", 8)?,
            provider_timeout: Duration::from_secs(parse_u64("PROVIDER_TIMEOUT_SECS", 60)?),
            provider_max_retries: parse_u32("PROVIDER_MAX_RETRIES", 3)?,
            allow_local_providers: parse_bool("ALLOW_LOCAL_PROVIDERS", true)?,
            trusted_provider_hosts: split_csv(&env_or(
                "TRUSTED_PROVIDER_HOSTS",
                "api.openai.com,api.anthropic.com,localhost,127.0.0.1",
            )),
            default_provider: env_or("DEFAULT_PROVIDER", "mock"),
            openai_api_key: optional_env("OPENAI_API_KEY"),
            openai_base_url: env_or("OPENAI_BASE_URL", "https://api.openai.com/v1"),
            anthropic_api_key: optional_env("ANTHROPIC_API_KEY"),
            anthropic_base_url: env_or("ANTHROPIC_BASE_URL", "https://api.anthropic.com"),
            ollama_base_url: env_or("OLLAMA_BASE_URL", "http://127.0.0.1:11434"),
            otlp_endpoint: optional_env("OTEL_EXPORTER_OTLP_ENDPOINT"),
            trace_sample_ratio: parse_f64("TRACE_SAMPLE_RATIO", 1.0)?,
            trace_payload_limit_bytes: parse_usize("TRACE_PAYLOAD_LIMIT_BYTES", 65_536)?,
            trace_retention_days: parse_i64("TRACE_RETENTION_DAYS", 30)?,
            evaluation_retention_days: parse_i64("EVALUATION_RETENTION_DAYS", 90)?,
            log_json: parse_bool("LOG_JSON", true)?,
            rust_log: env_or("RUST_LOG", "info,api=debug,worker=debug,sqlx=warn"),
            metrics_enabled: parse_bool("METRICS_ENABLED", true)?,
            demo_email: env_or("DEMO_EMAIL", "demo@example.local"),
            demo_password: env_or("DEMO_PASSWORD", "demo-password-change-me"),
        })
    }

    pub fn is_production(&self) -> bool {
        self.app_env == "production"
    }
}

fn env_or(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_string())
}

fn optional_env(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn split_csv(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn parse_bool(name: &'static str, default: bool) -> Result<bool, ConfigError> {
    match env::var(name) {
        Ok(value) => match value.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" => Ok(false),
            other => Err(ConfigError::Invalid {
                name,
                reason: format!("expected boolean, got {other}"),
            }),
        },
        Err(_) => Ok(default),
    }
}

fn parse_u64(name: &'static str, default: u64) -> Result<u64, ConfigError> {
    parse_number(name, default, str::parse)
}

fn parse_u32(name: &'static str, default: u32) -> Result<u32, ConfigError> {
    parse_number(name, default, str::parse)
}

fn parse_usize(name: &'static str, default: usize) -> Result<usize, ConfigError> {
    parse_number(name, default, str::parse)
}

fn parse_i64(name: &'static str, default: i64) -> Result<i64, ConfigError> {
    parse_number(name, default, str::parse)
}

fn parse_f64(name: &'static str, default: f64) -> Result<f64, ConfigError> {
    parse_number(name, default, str::parse)
}

fn parse_number<T, E: std::fmt::Display>(
    name: &'static str,
    default: T,
    parse: impl Fn(&str) -> Result<T, E>,
) -> Result<T, ConfigError> {
    match env::var(name) {
        Ok(value) => parse(&value).map_err(|err| ConfigError::Invalid {
            name,
            reason: err.to_string(),
        }),
        Err(_) => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_csv_trims_and_drops_empty() {
        assert_eq!(
            split_csv(" api.openai.com, localhost ,,"),
            vec!["api.openai.com", "localhost"]
        );
    }
}
