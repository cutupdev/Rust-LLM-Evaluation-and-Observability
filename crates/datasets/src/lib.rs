use csv::{ReaderBuilder, Writer};
use domain::*;
use persistence::Store;
use serde_json::Value;

#[derive(Clone)]
pub struct DatasetService {
    store: Store,
}

impl DatasetService {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    pub async fn import_bytes(
        &self,
        organisation_id: OrganisationId,
        dataset_id: DatasetId,
        format: &str,
        bytes: &[u8],
    ) -> Result<usize, DomainError> {
        let items = parse_dataset(format, bytes)?;
        let mut count = 0;
        for item in items {
            self.store
                .add_dataset_item(organisation_id, dataset_id, &item)
                .await
                .map_err(DomainError::from)?;
            count += 1;
        }
        Ok(count)
    }

    pub async fn export(
        &self,
        organisation_id: OrganisationId,
        dataset_id: DatasetId,
        format: &str,
    ) -> Result<String, DomainError> {
        let items = self
            .store
            .list_dataset_items(organisation_id, dataset_id)
            .await
            .map_err(DomainError::from)?;
        match format {
            "csv" => export_csv(&items),
            _ => export_jsonl(&items),
        }
    }
}

pub fn parse_dataset(
    format: &str,
    bytes: &[u8],
) -> Result<Vec<UpsertDatasetItemRequest>, DomainError> {
    match format {
        "csv" => parse_csv(bytes),
        "jsonl" | "json" => parse_jsonl(bytes),
        other => Err(DomainError::Validation(format!(
            "unsupported format {other}"
        ))),
    }
}

fn parse_jsonl(bytes: &[u8]) -> Result<Vec<UpsertDatasetItemRequest>, DomainError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| DomainError::Validation("dataset must be utf-8".into()))?;
    let mut items = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line).map_err(|err| {
            DomainError::Validation(format!("invalid JSONL on line {}: {err}", idx + 1))
        })?;
        items.push(item_from_value(&value)?);
    }
    Ok(items)
}

fn parse_csv(bytes: &[u8]) -> Result<Vec<UpsertDatasetItemRequest>, DomainError> {
    let mut reader = ReaderBuilder::new().flexible(true).from_reader(bytes);
    let mut items = Vec::new();
    for record in reader.deserialize::<CsvRow>() {
        let row = record.map_err(|err| DomainError::Validation(err.to_string()))?;
        items.push(UpsertDatasetItemRequest {
            input: row.input,
            expected_output: row.expected_output,
            reference_context: row.reference_context,
            metadata: Some(serde_json::json!({})),
            tags: row.tags.map(|value| {
                value
                    .split('|')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            }),
        });
    }
    Ok(items)
}

fn item_from_value(value: &Value) -> Result<UpsertDatasetItemRequest, DomainError> {
    let input = value
        .get("input")
        .and_then(Value::as_str)
        .ok_or_else(|| DomainError::Validation("dataset item requires input".into()))?;
    Ok(UpsertDatasetItemRequest {
        input: input.to_string(),
        expected_output: value
            .get("expected_output")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        reference_context: value
            .get("reference_context")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        metadata: value.get("metadata").cloned(),
        tags: value.get("tags").and_then(Value::as_array).map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        }),
    })
}

fn export_jsonl(items: &[DatasetItem]) -> Result<String, DomainError> {
    let mut out = String::new();
    for item in items {
        out.push_str(
            &serde_json::to_string(item).map_err(|err| DomainError::Internal(err.to_string()))?,
        );
        out.push('\n');
    }
    Ok(out)
}

fn export_csv(items: &[DatasetItem]) -> Result<String, DomainError> {
    let mut writer = Writer::from_writer(Vec::new());
    writer
        .write_record(["input", "expected_output", "reference_context", "tags"])
        .map_err(|err| DomainError::Internal(err.to_string()))?;
    for item in items {
        writer
            .write_record([
                item.input.as_str(),
                item.expected_output.as_deref().unwrap_or(""),
                item.reference_context.as_deref().unwrap_or(""),
                &item.tags.join("|"),
            ])
            .map_err(|err| DomainError::Internal(err.to_string()))?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|err| DomainError::Internal(err.to_string()))?;
    String::from_utf8(bytes).map_err(|err| DomainError::Internal(err.to_string()))
}

#[derive(serde::Deserialize)]
struct CsvRow {
    input: String,
    expected_output: Option<String>,
    reference_context: Option<String>,
    tags: Option<String>,
}

pub fn render_prompt(template: &str, values: &Value) -> Result<String, DomainError> {
    persistence::render_prompt(template, values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jsonl_items() {
        let data = br#"{"input":"q","expected_output":"a"}"#;
        let items = parse_dataset("jsonl", data).unwrap();
        assert_eq!(items[0].input, "q");
    }

    #[test]
    fn renders_prompt_variables() {
        let rendered = render_prompt("Hello {{name}}", &serde_json::json!({"name":"Ada"})).unwrap();
        assert_eq!(rendered, "Hello Ada");
    }
}
