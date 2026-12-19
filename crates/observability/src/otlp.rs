use domain::TraceDetail;
use serde_json::{json, Value};

pub async fn export_trace(endpoint: &str, detail: &TraceDetail) {
    let url = format!("{}/v1/traces", endpoint.trim_end_matches('/'));
    let payload = to_otlp(detail);
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
    {
        Ok(client) => client,
        Err(_) => return,
    };
    let _ = client.post(url).json(&payload).send().await;
}

fn to_otlp(detail: &TraceDetail) -> Value {
    let spans = detail
        .spans
        .iter()
        .map(|span| {
            json!({
                "traceId": detail.trace.id.as_uuid().simple().to_string(),
                "spanId": span.id.as_uuid().simple().to_string()[..16],
                "parentSpanId": span.parent_span_id.map(|id| id.as_uuid().simple().to_string()[..16].to_string()),
                "name": span.name,
                "kind": 1,
                "startTimeUnixNano": span.started_at.timestamp_nanos_opt().unwrap_or(0).to_string(),
                "endTimeUnixNano": span.ended_at.and_then(|ts| ts.timestamp_nanos_opt()).unwrap_or(0).to_string(),
                "attributes": [
                    {"key": "span.kind", "value": {"stringValue": span.kind.as_str()}},
                    {"key": "llm.provider", "value": {"stringValue": span.provider.clone().unwrap_or_default()}},
                    {"key": "llm.model", "value": {"stringValue": span.model.clone().unwrap_or_default()}},
                    {"key": "llm.status", "value": {"stringValue": span.status.clone()}}
                ]
            })
        })
        .collect::<Vec<_>>();
    json!({
        "resourceSpans": [{
            "resource": {
                "attributes": [
                    {"key": "service.name", "value": {"stringValue": "llm-eval"}}
                ]
            },
            "scopeSpans": [{
                "scope": {"name": "llm-eval"},
                "spans": spans
            }]
        }]
    })
}
