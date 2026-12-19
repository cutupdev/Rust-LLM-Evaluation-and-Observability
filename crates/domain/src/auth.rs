use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Administrator,
    Developer,
    Viewer,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Administrator => "administrator",
            Self::Developer => "developer",
            Self::Viewer => "viewer",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "owner" => Some(Self::Owner),
            "administrator" | "admin" => Some(Self::Administrator),
            "developer" => Some(Self::Developer),
            "viewer" => Some(Self::Viewer),
            _ => None,
        }
    }

    pub fn can_write(self) -> bool {
        matches!(self, Self::Owner | Self::Administrator | Self::Developer)
    }

    pub fn can_admin(self) -> bool {
        matches!(self, Self::Owner | Self::Administrator)
    }

    pub fn can_manage_org(self) -> bool {
        matches!(self, Self::Owner)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AuthContext {
    pub user_id: Option<crate::UserId>,
    pub organisation_id: crate::OrganisationId,
    pub project_id: Option<crate::ProjectId>,
    pub role: Role,
    pub api_key_id: Option<crate::ApiKeyId>,
}

impl AuthContext {
    pub fn require_write(&self) -> Result<(), crate::DomainError> {
        if self.role.can_write() {
            Ok(())
        } else {
            Err(crate::DomainError::Forbidden(
                "developer role or higher is required".into(),
            ))
        }
    }

    pub fn require_admin(&self) -> Result<(), crate::DomainError> {
        if self.role.can_admin() {
            Ok(())
        } else {
            Err(crate::DomainError::Forbidden(
                "administrator role or higher is required".into(),
            ))
        }
    }
}
