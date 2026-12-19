use domain::MetricResult;
use regex::Regex;
use serde_json::Value;

pub fn exact_match(output: &str, expected: &str) -> MetricResult {
    metric(
        "exact_match",
        if output == expected { 1.0 } else { 0.0 },
        1.0,
        "deterministic",
    )
}

pub fn normalised_exact_match(output: &str, expected: &str) -> MetricResult {
    let score = if normalise(output) == normalise(expected) {
        1.0
    } else {
        0.0
    };
    metric("normalised_exact_match", score, 1.0, "deterministic")
}

pub fn contains_match(output: &str, expected: &str) -> MetricResult {
    let score = if normalise(output).contains(&normalise(expected)) {
        1.0
    } else {
        0.0
    };
    metric("contains_match", score, 1.0, "deterministic")
}

pub fn regex_validation(output: &str, pattern: &str) -> MetricResult {
    let passed = Regex::new(pattern)
        .map(|regex| regex.is_match(output))
        .unwrap_or(false);
    metric(
        "regex_validation",
        if passed { 1.0 } else { 0.0 },
        1.0,
        "deterministic",
    )
}

pub fn json_validity(output: &str) -> MetricResult {
    let score = if serde_json::from_str::<Value>(output).is_ok() {
        1.0
    } else {
        0.0
    };
    metric("json_validity", score, 1.0, "deterministic")
}

pub fn json_schema_compliance(output: &str, schema: &Value) -> MetricResult {
    let parsed = serde_json::from_str::<Value>(output);
    let score = match parsed {
        Ok(value) if schema_matches(&value, schema) => 1.0,
        _ => 0.0,
    };
    metric("json_schema_compliance", score, 1.0, "deterministic")
}

pub fn required_fields(output: &str, fields: &[String]) -> MetricResult {
    let parsed = serde_json::from_str::<Value>(output).ok();
    let present = parsed
        .as_ref()
        .and_then(Value::as_object)
        .map(|map| {
            fields
                .iter()
                .filter(|field| map.contains_key(*field))
                .count()
        })
        .unwrap_or(0);
    let score = if fields.is_empty() {
        1.0
    } else {
        present as f64 / fields.len() as f64
    };
    metric("required_fields", score, 1.0, "deterministic")
}

pub fn response_length(output: &str, min: usize, max: usize) -> MetricResult {
    let len = output.chars().count();
    let score = if len >= min && len <= max { 1.0 } else { 0.0 };
    let mut result = metric("response_length", score, 1.0, "deterministic");
    result.details = serde_json::json!({"length": len, "min": min, "max": max});
    result
}

pub fn token_threshold(total_tokens: u32, max_tokens: u32) -> MetricResult {
    let score = if total_tokens <= max_tokens { 1.0 } else { 0.0 };
    metric("token_usage_threshold", score, 1.0, "deterministic")
}

pub fn latency_threshold(latency_ms: u64, max_latency_ms: u64) -> MetricResult {
    let score = if latency_ms <= max_latency_ms {
        1.0
    } else {
        0.0
    };
    metric("latency_threshold", score, 1.0, "deterministic")
}

pub fn rouge_l(output: &str, expected: &str) -> MetricResult {
    let candidate = tokens(output);
    let reference = tokens(expected);
    let lcs = lcs_len(&candidate, &reference) as f64;
    let precision = if candidate.is_empty() {
        0.0
    } else {
        lcs / candidate.len() as f64
    };
    let recall = if reference.is_empty() {
        0.0
    } else {
        lcs / reference.len() as f64
    };
    let score = f1(precision, recall);
    let mut result = metric("rouge_l", score, 0.5, "deterministic");
    result.details = serde_json::json!({"precision": precision, "recall": recall, "lcs": lcs});
    result
}

pub fn token_f1(output: &str, expected: &str) -> MetricResult {
    let candidate = tokens(output);
    let reference = tokens(expected);
    let mut overlap = 0usize;
    let mut ref_counts = std::collections::HashMap::<String, usize>::new();
    for token in &reference {
        *ref_counts.entry(token.clone()).or_default() += 1;
    }
    for token in &candidate {
        if let Some(count) = ref_counts.get_mut(token) {
            if *count > 0 {
                overlap += 1;
                *count -= 1;
            }
        }
    }
    let precision = if candidate.is_empty() {
        0.0
    } else {
        overlap as f64 / candidate.len() as f64
    };
    let recall = if reference.is_empty() {
        0.0
    } else {
        overlap as f64 / reference.len() as f64
    };
    let mut result = metric("token_f1", f1(precision, recall), 0.5, "deterministic");
    result.details = serde_json::json!({"precision": precision, "recall": recall});
    result
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    if a.is_empty() || b.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0;
    let mut na = 0.0;
    let mut nb = 0.0;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += (*x as f64) * (*y as f64);
        na += (*x as f64) * (*x as f64);
        nb += (*y as f64) * (*y as f64);
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        (dot / (na.sqrt() * nb.sqrt())).clamp(-1.0, 1.0)
    }
}

fn schema_matches(value: &Value, schema: &Value) -> bool {
    if let Some(expected_type) = schema.get("type").and_then(Value::as_str) {
        let ok = match expected_type {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "number" => value.is_number(),
            "integer" => value.as_i64().is_some(),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    if let (Some(required), Some(map)) = (
        schema.get("required").and_then(Value::as_array),
        value.as_object(),
    ) {
        for field in required {
            if let Some(name) = field.as_str() {
                if !map.contains_key(name) {
                    return false;
                }
            }
        }
    }
    if let (Some(properties), Some(map)) = (
        schema.get("properties").and_then(Value::as_object),
        value.as_object(),
    ) {
        for (key, child_schema) in properties {
            if let Some(child) = map.get(key) {
                if !schema_matches(child, child_schema) {
                    return false;
                }
            }
        }
    }
    true
}

fn metric(name: &str, score: f64, threshold: f64, method: &str) -> MetricResult {
    MetricResult {
        name: name.into(),
        score,
        passed: score + f64::EPSILON >= threshold,
        threshold: Some(threshold),
        details: serde_json::json!({}),
        method: method.into(),
    }
}

fn normalise(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn tokens(value: &str) -> Vec<String> {
    normalise(value)
        .split_whitespace()
        .map(ToOwned::to_owned)
        .collect()
}

fn lcs_len(a: &[String], b: &[String]) -> usize {
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            dp[i][j] = if a[i - 1] == b[j - 1] {
                dp[i - 1][j - 1] + 1
            } else {
                dp[i - 1][j].max(dp[i][j - 1])
            };
        }
    }
    dp[a.len()][b.len()]
}

fn f1(precision: f64, recall: f64) -> f64 {
    if precision + recall == 0.0 {
        0.0
    } else {
        2.0 * precision * recall / (precision + recall)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_normalised_match() {
        assert_eq!(exact_match("Paris", "Paris").score, 1.0);
        assert_eq!(normalised_exact_match("Paris!", "paris").score, 1.0);
        assert_eq!(contains_match("The capital is Paris.", "paris").score, 1.0);
    }

    #[test]
    fn rouge_and_f1_are_one_for_identical_text() {
        assert!((rouge_l("the cat sat", "the cat sat").score - 1.0).abs() < 1e-9);
        assert!((token_f1("the cat sat", "the cat sat").score - 1.0).abs() < 1e-9);
    }

    #[test]
    fn json_schema_requires_fields() {
        let schema = serde_json::json!({"type":"object","required":["answer"]});
        assert_eq!(
            json_schema_compliance(r#"{"answer":"ok"}"#, &schema).score,
            1.0
        );
        assert_eq!(
            json_schema_compliance(r#"{"nope":true}"#, &schema).score,
            0.0
        );
    }
}
