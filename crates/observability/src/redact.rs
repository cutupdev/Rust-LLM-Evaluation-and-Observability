use regex::Regex;
use serde_json::Value;

const SENSITIVE_KEYS: &[&str] = &[
    "authorization",
    "api_key",
    "apikey",
    "password",
    "secret",
    "token",
    "refresh_token",
    "access_token",
];

pub fn redact_text(input: &str) -> String {
    let bearer = Regex::new(r"(?i)(bearer\s+)[A-Za-z0-9._\-]+").expect("regex");
    let keys = Regex::new(r"(?i)(leo_|sk-|rt_)[A-Za-z0-9_\-]+").expect("regex");
    let redacted = bearer.replace_all(input, "${1}[REDACTED]");
    keys.replace_all(&redacted, "[REDACTED]").into_owned()
}

pub fn redact_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, child) in map {
                if SENSITIVE_KEYS
                    .iter()
                    .any(|item| key.eq_ignore_ascii_case(item))
                {
                    out.insert(key.clone(), Value::String("[REDACTED]".into()));
                } else {
                    out.insert(key.clone(), redact_json(child));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_json).collect()),
        Value::String(text) => Value::String(redact_text(text)),
        other => other.clone(),
    }
}

pub fn truncate_payload(value: &Value, limit: usize) -> Value {
    let encoded = value.to_string();
    if encoded.len() <= limit {
        value.clone()
    } else {
        serde_json::json!({
            "truncated": true,
            "original_bytes": encoded.len(),
            "preview": encoded.chars().take(limit).collect::<String>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_api_keys_and_secrets() {
        let value = serde_json::json!({
            "api_key": "leo_abc",
            "nested": { "password": "secret" },
            "note": "Authorization: Bearer tok_123"
        });
        let redacted = redact_json(&value);
        assert_eq!(redacted["api_key"], "[REDACTED]");
        assert_eq!(redacted["nested"]["password"], "[REDACTED]");
    }
}
