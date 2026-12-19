mod api_keys;
mod passwords;
mod rbac;
mod ssrf;
mod tokens;

pub use api_keys::{generate_api_key, hash_api_key, ApiKeyMaterial};
pub use passwords::{hash_password, verify_password};
pub use rbac::ensure_same_tenant;
pub use ssrf::{validate_provider_url, SsrfPolicy};
pub use tokens::{
    hash_refresh, issue_tokens, rotate_refresh_token, verify_access_token, TokenPair, TokenService,
};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("{0}")]
    InvalidCredentials(String),
    #[error("{0}")]
    InvalidToken(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    Ssrf(String),
    #[error("{0}")]
    Crypto(String),
}
