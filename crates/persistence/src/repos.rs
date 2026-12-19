use chrono::{DateTime, Utc};
use domain::*;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::PersistenceError;

#[derive(Clone)]
pub struct Store {
    pub pool: PgPool,
}

impl Store {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn create_user_org(
        &self,
        email: &str,
        password_hash: &str,
        display_name: &str,
        organisation_name: &str,
    ) -> Result<(User, Organisation, Role), PersistenceError> {
        let mut tx = self.pool.begin().await?;
        let user_id = UserId::new();
        let org_id = OrganisationId::new();
        let slug = slugify(organisation_name);
        sqlx::query(
            "INSERT INTO users (id, email, password_hash, display_name) VALUES ($1,$2,$3,$4)",
        )
        .bind(user_id.as_uuid())
        .bind(email)
        .bind(password_hash)
        .bind(display_name)
        .execute(&mut *tx)
        .await
        .map_err(map_unique("email already registered"))?;
        sqlx::query("INSERT INTO organisations (id, name, slug) VALUES ($1,$2,$3)")
            .bind(org_id.as_uuid())
            .bind(organisation_name)
            .bind(&slug)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO organisation_members (organisation_id, user_id, role) VALUES ($1,$2,'owner')",
        )
        .bind(org_id.as_uuid())
        .bind(user_id.as_uuid())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok((
            User {
                id: user_id,
                email: email.to_string(),
                display_name: display_name.to_string(),
                created_at: Utc::now(),
            },
            Organisation {
                id: org_id,
                name: organisation_name.to_string(),
                slug,
                created_at: Utc::now(),
            },
            Role::Owner,
        ))
    }

    pub async fn find_user_by_email(
        &self,
        email: &str,
    ) -> Result<Option<(User, String, OrganisationId, Role)>, PersistenceError> {
        let row = sqlx::query_as::<_, UserAuthRow>(
            r#"
            SELECT u.id, u.email, u.display_name, u.password_hash, u.created_at,
                   m.organisation_id, m.role
            FROM users u
            JOIN organisation_members m ON m.user_id = u.id
            WHERE u.email = $1
            LIMIT 1
            "#,
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| {
            (
                User {
                    id: UserId::from(row.id),
                    email: row.email,
                    display_name: row.display_name,
                    created_at: row.created_at,
                },
                row.password_hash,
                OrganisationId::from(row.organisation_id),
                Role::parse(&row.role).unwrap_or(Role::Viewer),
            )
        }))
    }

    pub async fn store_refresh_token(
        &self,
        user_id: UserId,
        organisation_id: OrganisationId,
        token_hash: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), PersistenceError> {
        sqlx::query(
            "INSERT INTO refresh_tokens (id, user_id, organisation_id, token_hash, expires_at) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(Uuid::now_v7())
        .bind(user_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(token_hash)
        .bind(expires_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn take_refresh_token(
        &self,
        token_hash: &str,
    ) -> Result<Option<(UserId, OrganisationId, Role)>, PersistenceError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as::<_, RefreshRow>(
            r#"
            SELECT r.user_id, r.organisation_id, m.role
            FROM refresh_tokens r
            JOIN organisation_members m ON m.user_id = r.user_id AND m.organisation_id = r.organisation_id
            WHERE r.token_hash = $1 AND r.revoked_at IS NULL AND r.expires_at > NOW()
            "#,
        )
        .bind(token_hash)
        .fetch_optional(&mut *tx)
        .await?;
        if row.is_some() {
            sqlx::query("UPDATE refresh_tokens SET revoked_at = NOW() WHERE token_hash = $1")
                .bind(token_hash)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(row.map(|row| {
            (
                UserId::from(row.user_id),
                OrganisationId::from(row.organisation_id),
                Role::parse(&row.role).unwrap_or(Role::Viewer),
            )
        }))
    }

    pub async fn membership(
        &self,
        user_id: UserId,
        organisation_id: OrganisationId,
    ) -> Result<Role, PersistenceError> {
        let role: Option<String> = sqlx::query_scalar(
            "SELECT role FROM organisation_members WHERE user_id = $1 AND organisation_id = $2",
        )
        .bind(user_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?;
        role.and_then(|value| Role::parse(&value)).ok_or_else(|| {
            DomainError::Forbidden("not a member of this organisation".into()).into()
        })
    }

    pub async fn create_project(
        &self,
        organisation_id: OrganisationId,
        req: &CreateProjectRequest,
    ) -> Result<Project, PersistenceError> {
        let id = ProjectId::new();
        let slug = req
            .slug
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| slugify(&req.name));
        sqlx::query(
            "INSERT INTO projects (id, organisation_id, name, slug, description) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(&req.name)
        .bind(&slug)
        .bind(&req.description)
        .execute(&self.pool)
        .await
        .map_err(map_unique("project slug already exists"))?;
        self.get_project(organisation_id, id).await
    }

    pub async fn list_projects(
        &self,
        organisation_id: OrganisationId,
        limit: i64,
        cursor: Option<Uuid>,
    ) -> Result<Page<Project>, PersistenceError> {
        let rows = sqlx::query_as::<_, ProjectRow>(
            r#"
            SELECT * FROM projects
            WHERE organisation_id = $1 AND ($2::uuid IS NULL OR id < $2)
            ORDER BY id DESC
            LIMIT $3
            "#,
        )
        .bind(organisation_id.as_uuid())
        .bind(cursor)
        .bind(limit + 1)
        .fetch_all(&self.pool)
        .await?;
        Ok(page_from(rows, limit, |row| row.id, Project::from))
    }

    pub async fn get_project(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
    ) -> Result<Project, PersistenceError> {
        let row = sqlx::query_as::<_, ProjectRow>(
            "SELECT * FROM projects WHERE id = $1 AND organisation_id = $2",
        )
        .bind(project_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DomainError::NotFound("project not found".into()))?;
        Ok(row.into())
    }

    pub async fn update_project(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        req: &UpdateProjectRequest,
    ) -> Result<Project, PersistenceError> {
        sqlx::query(
            r#"
            UPDATE projects
            SET name = COALESCE($3, name),
                description = COALESCE($4, description),
                updated_at = NOW()
            WHERE id = $1 AND organisation_id = $2
            "#,
        )
        .bind(project_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(&req.name)
        .bind(&req.description)
        .execute(&self.pool)
        .await?;
        self.get_project(organisation_id, project_id).await
    }

    pub async fn insert_api_key(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        name: &str,
        prefix: &str,
        key_hash: &str,
        created_by: Option<UserId>,
    ) -> Result<ApiKeyRecord, PersistenceError> {
        let id = ApiKeyId::new();
        sqlx::query(
            r#"
            INSERT INTO api_keys (id, organisation_id, project_id, name, prefix, key_hash, created_by)
            VALUES ($1,$2,$3,$4,$5,$6,$7)
            "#,
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(name)
        .bind(prefix)
        .bind(key_hash)
        .bind(created_by.map(|id| id.as_uuid()))
        .execute(&self.pool)
        .await?;
        Ok(ApiKeyRecord {
            id,
            project_id,
            name: name.to_string(),
            prefix: prefix.to_string(),
            created_at: Utc::now(),
            last_used_at: None,
            revoked_at: None,
        })
    }

    pub async fn list_api_keys(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
    ) -> Result<Vec<ApiKeyRecord>, PersistenceError> {
        let rows = sqlx::query_as::<_, ApiKeyRow>(
            "SELECT * FROM api_keys WHERE organisation_id = $1 AND project_id = $2 ORDER BY created_at DESC",
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn find_api_key(
        &self,
        key_hash: &str,
    ) -> Result<Option<(ApiKeyRecord, OrganisationId, Role)>, PersistenceError> {
        let row = sqlx::query_as::<_, ApiKeyAuthRow>(
            r#"
            SELECT k.*, p.organisation_id
            FROM api_keys k
            JOIN projects p ON p.id = k.project_id
            WHERE k.key_hash = $1 AND k.revoked_at IS NULL
            "#,
        )
        .bind(key_hash)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(row) = row {
            sqlx::query("UPDATE api_keys SET last_used_at = NOW() WHERE id = $1")
                .bind(row.id)
                .execute(&self.pool)
                .await?;
            Ok(Some((
                ApiKeyRecord {
                    id: ApiKeyId::from(row.id),
                    project_id: ProjectId::from(row.project_id),
                    name: row.name,
                    prefix: row.prefix,
                    created_at: row.created_at,
                    last_used_at: row.last_used_at,
                    revoked_at: row.revoked_at,
                },
                OrganisationId::from(row.organisation_id),
                Role::Developer,
            )))
        } else {
            Ok(None)
        }
    }

    pub async fn audit(
        &self,
        organisation_id: OrganisationId,
        actor: Option<UserId>,
        action: &str,
        resource_type: &str,
        resource_id: Option<&str>,
        metadata: Value,
    ) -> Result<(), PersistenceError> {
        sqlx::query(
            r#"
            INSERT INTO audit_logs (id, organisation_id, actor_user_id, action, resource_type, resource_id, metadata)
            VALUES ($1,$2,$3,$4,$5,$6,$7)
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(organisation_id.as_uuid())
        .bind(actor.map(|id| id.as_uuid()))
        .bind(action)
        .bind(resource_type)
        .bind(resource_id)
        .bind(metadata)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

fn slugify(value: &str) -> String {
    let slug: String = value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    slug.trim_matches('-').to_string()
}

fn map_unique(message: &'static str) -> impl Fn(sqlx::Error) -> PersistenceError {
    move |err| {
        if let sqlx::Error::Database(db) = &err {
            if db.constraint().is_some() {
                return PersistenceError::Domain(DomainError::Conflict(message.into()));
            }
        }
        PersistenceError::Sqlx(err)
    }
}

fn page_from<R, T>(
    mut rows: Vec<R>,
    limit: i64,
    id_of: impl Fn(&R) -> Uuid,
    map: impl Fn(R) -> T,
) -> Page<T> {
    let next = if rows.len() as i64 > limit {
        rows.pop();
        rows.last().map(|row| encode_cursor(id_of(row)))
    } else {
        None
    };
    Page::new(rows.into_iter().map(map).collect(), next)
}

#[derive(sqlx::FromRow)]
struct UserAuthRow {
    id: Uuid,
    email: String,
    display_name: String,
    password_hash: String,
    created_at: DateTime<Utc>,
    organisation_id: Uuid,
    role: String,
}

#[derive(sqlx::FromRow)]
struct RefreshRow {
    user_id: Uuid,
    organisation_id: Uuid,
    role: String,
}

#[derive(sqlx::FromRow)]
struct ProjectRow {
    id: Uuid,
    organisation_id: Uuid,
    name: String,
    slug: String,
    description: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<ProjectRow> for Project {
    fn from(row: ProjectRow) -> Self {
        Self {
            id: ProjectId::from(row.id),
            organisation_id: OrganisationId::from(row.organisation_id),
            name: row.name,
            slug: row.slug,
            description: row.description,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct ApiKeyRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    name: String,
    prefix: String,
    key_hash: String,
    created_by: Option<Uuid>,
    last_used_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl From<ApiKeyRow> for ApiKeyRecord {
    fn from(row: ApiKeyRow) -> Self {
        Self {
            id: ApiKeyId::from(row.id),
            project_id: ProjectId::from(row.project_id),
            name: row.name,
            prefix: row.prefix,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
            revoked_at: row.revoked_at,
        }
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct ApiKeyAuthRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    name: String,
    prefix: String,
    key_hash: String,
    created_by: Option<Uuid>,
    last_used_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}
