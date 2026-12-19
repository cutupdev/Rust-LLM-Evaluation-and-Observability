mod analytics;
mod datasets;
mod db;
mod evaluations;
mod experiments;
mod jobs;
mod redis_store;
mod repos;
mod traces;

pub use datasets::{extract_variables, render_prompt};
pub use db::{connect_postgres, migrate, ping_postgres, PgPool};
pub use jobs::JobStore;
pub use redis_store::{connect_redis, ping_redis, RedisStore};
pub use repos::Store;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PersistenceError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Redis(#[from] redis::RedisError),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("{0}")]
    Domain(#[from] domain::DomainError),
    #[error("{0}")]
    Other(String),
}

impl From<PersistenceError> for domain::DomainError {
    fn from(value: PersistenceError) -> Self {
        match value {
            PersistenceError::Domain(err) => err,
            other => domain::DomainError::Internal(other.to_string()),
        }
    }
}
