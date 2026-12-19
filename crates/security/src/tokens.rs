use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::SecurityError;
use domain::{OrganisationId, Role, UserId};

#[derive(Debug, Clone)]
pub struct TokenService {
    secret: String,
    access_ttl_secs: i64,
    refresh_ttl_secs: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessClaims {
    pub sub: Uuid,
    pub org: Uuid,
    pub role: String,
    pub exp: i64,
    pub iat: i64,
    pub jti: Uuid,
}

#[derive(Debug, Clone)]
pub struct TokenPair {
    pub access_token: String,
    pub refresh_token: String,
    pub refresh_token_hash: String,
    pub expires_in: i64,
}

impl TokenService {
    pub fn new(secret: impl Into<String>, access_ttl_secs: i64, refresh_ttl_secs: i64) -> Self {
        Self {
            secret: secret.into(),
            access_ttl_secs,
            refresh_ttl_secs,
        }
    }

    pub fn issue(
        &self,
        user_id: UserId,
        organisation_id: OrganisationId,
        role: Role,
    ) -> Result<TokenPair, SecurityError> {
        issue_tokens(self, user_id, organisation_id, role)
    }

    pub fn verify_access(&self, token: &str) -> Result<AccessClaims, SecurityError> {
        verify_access_token(self, token)
    }

    pub fn refresh_ttl_secs(&self) -> i64 {
        self.refresh_ttl_secs
    }
}

pub fn issue_tokens(
    service: &TokenService,
    user_id: UserId,
    organisation_id: OrganisationId,
    role: Role,
) -> Result<TokenPair, SecurityError> {
    let now = Utc::now();
    let claims = AccessClaims {
        sub: user_id.as_uuid(),
        org: organisation_id.as_uuid(),
        role: role.as_str().to_string(),
        iat: now.timestamp(),
        exp: (now + Duration::seconds(service.access_ttl_secs)).timestamp(),
        jti: Uuid::now_v7(),
    };
    let access_token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(service.secret.as_bytes()),
    )
    .map_err(|err| SecurityError::InvalidToken(err.to_string()))?;

    let refresh_token = format!("rt_{}", Uuid::now_v7());
    let refresh_token_hash = hash_refresh(&refresh_token);
    Ok(TokenPair {
        access_token,
        refresh_token,
        refresh_token_hash,
        expires_in: service.access_ttl_secs,
    })
}

pub fn verify_access_token(
    service: &TokenService,
    token: &str,
) -> Result<AccessClaims, SecurityError> {
    decode::<AccessClaims>(
        token,
        &DecodingKey::from_secret(service.secret.as_bytes()),
        &Validation::default(),
    )
    .map(|data| data.claims)
    .map_err(|err| SecurityError::InvalidToken(err.to_string()))
}

pub fn rotate_refresh_token() -> (String, String) {
    let refresh_token = format!("rt_{}", Uuid::now_v7());
    let hash = hash_refresh(&refresh_token);
    (refresh_token, hash)
}

pub fn hash_refresh(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{OrganisationId, Role, UserId};

    #[test]
    fn issues_and_verifies_access_token() {
        let service = TokenService::new("dev-only-jwt-secret-change-me-32b!", 900, 3600);
        let pair = service
            .issue(UserId::new(), OrganisationId::new(), Role::Developer)
            .unwrap();
        let claims = service.verify_access(&pair.access_token).unwrap();
        assert_eq!(claims.role, "developer");
    }
}
