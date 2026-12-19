use chrono::{DateTime, Utc};
use domain::*;
use serde_json::Value;
use uuid::Uuid;

use crate::{PersistenceError, Store};

impl Store {
    pub async fn create_dataset(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        req: &CreateDatasetRequest,
    ) -> Result<Dataset, PersistenceError> {
        let id = DatasetId::new();
        sqlx::query(
            "INSERT INTO datasets (id, organisation_id, project_id, name, description, tags) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(&req.name)
        .bind(&req.description)
        .bind(req.tags.clone().unwrap_or_default())
        .execute(&self.pool)
        .await?;
        self.get_dataset(organisation_id, id).await
    }

    pub async fn list_datasets(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        query: Option<&str>,
    ) -> Result<Vec<Dataset>, PersistenceError> {
        let rows = sqlx::query_as::<_, DatasetRow>(
            r#"
            SELECT * FROM datasets
            WHERE organisation_id = $1 AND project_id = $2
              AND ($3::text IS NULL OR name ILIKE '%' || $3 || '%' OR $3 = ANY(tags))
            ORDER BY created_at DESC
            "#,
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(query)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_dataset(
        &self,
        organisation_id: OrganisationId,
        dataset_id: DatasetId,
    ) -> Result<Dataset, PersistenceError> {
        let row = sqlx::query_as::<_, DatasetRow>(
            "SELECT * FROM datasets WHERE id = $1 AND organisation_id = $2",
        )
        .bind(dataset_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DomainError::NotFound("dataset not found".into()))?;
        Ok(row.into())
    }

    pub async fn add_dataset_item(
        &self,
        organisation_id: OrganisationId,
        dataset_id: DatasetId,
        req: &UpsertDatasetItemRequest,
    ) -> Result<DatasetItem, PersistenceError> {
        self.get_dataset(organisation_id, dataset_id).await?;
        let id = DatasetItemId::new();
        sqlx::query(
            r#"
            INSERT INTO dataset_items (id, organisation_id, dataset_id, input, expected_output, reference_context, metadata, tags)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
            "#,
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(dataset_id.as_uuid())
        .bind(&req.input)
        .bind(&req.expected_output)
        .bind(&req.reference_context)
        .bind(req.metadata.clone().unwrap_or_else(|| serde_json::json!({})))
        .bind(req.tags.clone().unwrap_or_default())
        .execute(&self.pool)
        .await?;
        self.get_dataset_item(organisation_id, id).await
    }

    pub async fn update_dataset_item(
        &self,
        organisation_id: OrganisationId,
        dataset_id: DatasetId,
        item_id: DatasetItemId,
        req: &UpsertDatasetItemRequest,
    ) -> Result<DatasetItem, PersistenceError> {
        self.get_dataset(organisation_id, dataset_id).await?;
        let updated = sqlx::query(
            r#"
            UPDATE dataset_items
            SET input = $4,
                expected_output = $5,
                reference_context = $6,
                metadata = $7,
                tags = $8,
                updated_at = NOW()
            WHERE id = $1 AND organisation_id = $2 AND dataset_id = $3
            "#,
        )
        .bind(item_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(dataset_id.as_uuid())
        .bind(&req.input)
        .bind(&req.expected_output)
        .bind(&req.reference_context)
        .bind(
            req.metadata
                .clone()
                .unwrap_or_else(|| serde_json::json!({})),
        )
        .bind(req.tags.clone().unwrap_or_default())
        .execute(&self.pool)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(DomainError::NotFound("dataset item not found".into()).into());
        }
        self.get_dataset_item(organisation_id, item_id).await
    }

    pub async fn list_dataset_items(
        &self,
        organisation_id: OrganisationId,
        dataset_id: DatasetId,
    ) -> Result<Vec<DatasetItem>, PersistenceError> {
        let rows = sqlx::query_as::<_, DatasetItemRow>(
            "SELECT * FROM dataset_items WHERE organisation_id = $1 AND dataset_id = $2 ORDER BY created_at",
        )
        .bind(organisation_id.as_uuid())
        .bind(dataset_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_dataset_item(
        &self,
        organisation_id: OrganisationId,
        item_id: DatasetItemId,
    ) -> Result<DatasetItem, PersistenceError> {
        let row = sqlx::query_as::<_, DatasetItemRow>(
            "SELECT * FROM dataset_items WHERE id = $1 AND organisation_id = $2",
        )
        .bind(item_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DomainError::NotFound("dataset item not found".into()))?;
        Ok(row.into())
    }

    pub async fn create_dataset_version(
        &self,
        organisation_id: OrganisationId,
        dataset_id: DatasetId,
        immutable: bool,
    ) -> Result<DatasetVersion, PersistenceError> {
        let items = self.list_dataset_items(organisation_id, dataset_id).await?;
        let version: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM dataset_versions WHERE dataset_id = $1",
        )
        .bind(dataset_id.as_uuid())
        .fetch_one(&self.pool)
        .await?;
        let id = DatasetVersionId::new();
        let snapshot = serde_json::to_value(&items).unwrap_or_else(|_| serde_json::json!([]));
        sqlx::query(
            r#"
            INSERT INTO dataset_versions (id, organisation_id, dataset_id, version, item_count, immutable, snapshot)
            VALUES ($1,$2,$3,$4,$5,$6,$7)
            "#,
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(dataset_id.as_uuid())
        .bind(version)
        .bind(items.len() as i32)
        .bind(immutable)
        .bind(snapshot)
        .execute(&self.pool)
        .await?;
        Ok(DatasetVersion {
            id,
            dataset_id,
            version,
            item_count: items.len() as i32,
            immutable,
            created_at: Utc::now(),
        })
    }

    pub async fn list_dataset_versions(
        &self,
        organisation_id: OrganisationId,
        dataset_id: DatasetId,
    ) -> Result<Vec<DatasetVersion>, PersistenceError> {
        let rows = sqlx::query_as::<_, DatasetVersionRow>(
            "SELECT * FROM dataset_versions WHERE organisation_id = $1 AND dataset_id = $2 ORDER BY version DESC",
        )
        .bind(organisation_id.as_uuid())
        .bind(dataset_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_dataset_version(
        &self,
        organisation_id: OrganisationId,
        version_id: DatasetVersionId,
    ) -> Result<(DatasetVersion, Vec<DatasetItem>), PersistenceError> {
        let row = sqlx::query_as::<_, DatasetVersionRow>(
            "SELECT * FROM dataset_versions WHERE id = $1 AND organisation_id = $2",
        )
        .bind(version_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DomainError::NotFound("dataset version not found".into()))?;
        let items: Vec<DatasetItem> =
            serde_json::from_value(row.snapshot.clone()).unwrap_or_default();
        Ok((row.into(), items))
    }

    pub async fn mark_version_immutable(
        &self,
        version_id: DatasetVersionId,
    ) -> Result<(), PersistenceError> {
        sqlx::query("UPDATE dataset_versions SET immutable = TRUE WHERE id = $1")
            .bind(version_id.as_uuid())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn create_prompt(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
        req: &CreatePromptRequest,
    ) -> Result<(Prompt, PromptVersion), PersistenceError> {
        let prompt_id = PromptId::new();
        sqlx::query(
            "INSERT INTO prompts (id, organisation_id, project_id, name, description) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(prompt_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .bind(&req.name)
        .bind(&req.description)
        .execute(&self.pool)
        .await?;
        let version = self
            .insert_prompt_version(organisation_id, prompt_id, &req.template)
            .await?;
        let prompt = self.get_prompt(organisation_id, prompt_id).await?;
        Ok((prompt, version))
    }

    pub async fn insert_prompt_version(
        &self,
        organisation_id: OrganisationId,
        prompt_id: PromptId,
        template: &str,
    ) -> Result<PromptVersion, PersistenceError> {
        let version: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM prompt_versions WHERE prompt_id = $1",
        )
        .bind(prompt_id.as_uuid())
        .fetch_one(&self.pool)
        .await?;
        let id = PromptVersionId::new();
        let variables = extract_variables(template);
        sqlx::query(
            "INSERT INTO prompt_versions (id, organisation_id, prompt_id, version, template, variables) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id.as_uuid())
        .bind(organisation_id.as_uuid())
        .bind(prompt_id.as_uuid())
        .bind(version)
        .bind(template)
        .bind(&variables)
        .execute(&self.pool)
        .await?;
        Ok(PromptVersion {
            id,
            prompt_id,
            version,
            template: template.to_string(),
            variables,
            created_at: Utc::now(),
        })
    }

    pub async fn list_prompts(
        &self,
        organisation_id: OrganisationId,
        project_id: ProjectId,
    ) -> Result<Vec<Prompt>, PersistenceError> {
        let rows = sqlx::query_as::<_, PromptRow>(
            "SELECT * FROM prompts WHERE organisation_id = $1 AND project_id = $2 ORDER BY created_at DESC",
        )
        .bind(organisation_id.as_uuid())
        .bind(project_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_prompt(
        &self,
        organisation_id: OrganisationId,
        prompt_id: PromptId,
    ) -> Result<Prompt, PersistenceError> {
        let row = sqlx::query_as::<_, PromptRow>(
            "SELECT * FROM prompts WHERE id = $1 AND organisation_id = $2",
        )
        .bind(prompt_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DomainError::NotFound("prompt not found".into()))?;
        Ok(row.into())
    }

    pub async fn list_prompt_versions(
        &self,
        organisation_id: OrganisationId,
        prompt_id: PromptId,
    ) -> Result<Vec<PromptVersion>, PersistenceError> {
        let rows = sqlx::query_as::<_, PromptVersionRow>(
            "SELECT * FROM prompt_versions WHERE organisation_id = $1 AND prompt_id = $2 ORDER BY version DESC",
        )
        .bind(organisation_id.as_uuid())
        .bind(prompt_id.as_uuid())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_prompt_version(
        &self,
        organisation_id: OrganisationId,
        version_id: PromptVersionId,
    ) -> Result<PromptVersion, PersistenceError> {
        let row = sqlx::query_as::<_, PromptVersionRow>(
            "SELECT * FROM prompt_versions WHERE id = $1 AND organisation_id = $2",
        )
        .bind(version_id.as_uuid())
        .bind(organisation_id.as_uuid())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DomainError::NotFound("prompt version not found".into()))?;
        Ok(row.into())
    }
}

pub fn extract_variables(template: &str) -> Vec<String> {
    let mut vars = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        rest = &rest[start + 2..];
        if let Some(end) = rest.find("}}") {
            let name = rest[..end].trim().to_string();
            if !name.is_empty() && !vars.contains(&name) {
                vars.push(name);
            }
            rest = &rest[end + 2..];
        } else {
            break;
        }
    }
    vars
}

pub fn render_prompt(template: &str, values: &Value) -> Result<String, DomainError> {
    let mut rendered = template.to_string();
    for variable in extract_variables(template) {
        let replacement = values
            .get(&variable)
            .and_then(Value::as_str)
            .ok_or_else(|| {
                DomainError::Validation(format!("missing prompt variable {variable}"))
            })?;
        rendered = rendered.replace(&format!("{{{{{variable}}}}}"), replacement);
        rendered = rendered.replace(&format!("{{{{ {variable} }}}}"), replacement);
    }
    Ok(rendered)
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct DatasetRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    name: String,
    description: Option<String>,
    tags: Vec<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<DatasetRow> for Dataset {
    fn from(row: DatasetRow) -> Self {
        Self {
            id: DatasetId::from(row.id),
            project_id: ProjectId::from(row.project_id),
            name: row.name,
            description: row.description,
            tags: row.tags,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct DatasetItemRow {
    id: Uuid,
    organisation_id: Uuid,
    dataset_id: Uuid,
    input: String,
    expected_output: Option<String>,
    reference_context: Option<String>,
    metadata: Value,
    tags: Vec<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<DatasetItemRow> for DatasetItem {
    fn from(row: DatasetItemRow) -> Self {
        Self {
            id: DatasetItemId::from(row.id),
            dataset_id: DatasetId::from(row.dataset_id),
            input: row.input,
            expected_output: row.expected_output,
            reference_context: row.reference_context,
            metadata: row.metadata,
            tags: row.tags,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct DatasetVersionRow {
    id: Uuid,
    organisation_id: Uuid,
    dataset_id: Uuid,
    version: i32,
    item_count: i32,
    immutable: bool,
    snapshot: Value,
    created_at: DateTime<Utc>,
}

impl From<DatasetVersionRow> for DatasetVersion {
    fn from(row: DatasetVersionRow) -> Self {
        Self {
            id: DatasetVersionId::from(row.id),
            dataset_id: DatasetId::from(row.dataset_id),
            version: row.version,
            item_count: row.item_count,
            immutable: row.immutable,
            created_at: row.created_at,
        }
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct PromptRow {
    id: Uuid,
    organisation_id: Uuid,
    project_id: Uuid,
    name: String,
    description: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<PromptRow> for Prompt {
    fn from(row: PromptRow) -> Self {
        Self {
            id: PromptId::from(row.id),
            project_id: ProjectId::from(row.project_id),
            name: row.name,
            description: row.description,
            created_at: row.created_at,
        }
    }
}

#[allow(dead_code)]
#[derive(sqlx::FromRow)]
struct PromptVersionRow {
    id: Uuid,
    organisation_id: Uuid,
    prompt_id: Uuid,
    version: i32,
    template: String,
    variables: Vec<String>,
    created_at: DateTime<Utc>,
}

impl From<PromptVersionRow> for PromptVersion {
    fn from(row: PromptVersionRow) -> Self {
        Self {
            id: PromptVersionId::from(row.id),
            prompt_id: PromptId::from(row.prompt_id),
            version: row.version,
            template: row.template,
            variables: row.variables,
            created_at: row.created_at,
        }
    }
}
