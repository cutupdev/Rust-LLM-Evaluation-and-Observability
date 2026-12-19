use domain::{DomainError, OrganisationId};

pub fn ensure_same_tenant(
    actor_org: OrganisationId,
    resource_org: OrganisationId,
) -> Result<(), DomainError> {
    if actor_org == resource_org {
        Ok(())
    } else {
        Err(DomainError::NotFound("resource not found".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{OrganisationId, Role};

    #[test]
    fn viewer_cannot_write() {
        assert!(!Role::Viewer.can_write());
        assert!(Role::Developer.can_write());
        assert!(Role::Administrator.can_admin());
        assert!(!Role::Developer.can_admin());
    }

    #[test]
    fn cross_tenant_is_hidden() {
        let err = ensure_same_tenant(OrganisationId::new(), OrganisationId::new()).unwrap_err();
        assert_eq!(err.status_code(), 404);
    }
}
