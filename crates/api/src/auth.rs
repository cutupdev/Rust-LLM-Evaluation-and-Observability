use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use domain::{AuthContext, DomainError, OrganisationId, ProjectId, UserId};
use security::hash_api_key;
use uuid::Uuid;

use crate::error::ApiError;
use crate::state::AppState;

pub struct AuthUser(pub AuthContext);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let request_id = request_id(parts);
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
            .or_else(|| {
                parts
                    .headers
                    .get("x-api-key")
                    .and_then(|value| value.to_str().ok())
                    .map(|value| format!("Bearer {value}"))
            })
            .ok_or_else(|| {
                ApiError::new(
                    DomainError::Unauthorised("missing credentials".into()),
                    request_id.clone(),
                )
            })?;

        let token = header
            .strip_prefix("Bearer ")
            .unwrap_or(header.as_str())
            .trim()
            .to_string();

        if token.starts_with("leo_") {
            let found = state
                .store
                .find_api_key(&hash_api_key(&token))
                .await
                .map_err(|err| ApiError::new(err.into(), request_id.clone()))?;
            let (key, organisation_id, role) = found.ok_or_else(|| {
                ApiError::new(
                    DomainError::Unauthorised("invalid api key".into()),
                    request_id.clone(),
                )
            })?;
            return Ok(AuthUser(AuthContext {
                user_id: None,
                organisation_id,
                project_id: Some(key.project_id),
                role,
                api_key_id: Some(key.id),
            }));
        }

        let claims = state.tokens.verify_access(&token).map_err(|_| {
            ApiError::new(
                DomainError::Unauthorised("invalid access token".into()),
                request_id.clone(),
            )
        })?;
        let user_id = UserId::from(claims.sub);
        let organisation_id = OrganisationId::from(claims.org);
        let role = state
            .store
            .membership(user_id, organisation_id)
            .await
            .map_err(|err| ApiError::new(err.into(), request_id))?;
        Ok(AuthUser(AuthContext {
            user_id: Some(user_id),
            organisation_id,
            project_id: None,
            role,
            api_key_id: None,
        }))
    }
}

pub fn request_id(parts: &Parts) -> String {
    parts
        .headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::now_v7().to_string())
}

pub fn require_project(auth: &AuthContext, project_id: ProjectId) -> Result<(), DomainError> {
    if let Some(scoped) = auth.project_id {
        if scoped != project_id {
            return Err(DomainError::NotFound("project not found".into()));
        }
    }
    Ok(())
}
