use std::time::Instant;

use metrics::{counter, gauge, histogram};
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use once_cell::sync::OnceCell;

static HANDLE: OnceCell<PrometheusHandle> = OnceCell::new();

#[derive(Clone)]
pub struct MetricsHandle {
    enabled: bool,
}

impl MetricsHandle {
    pub fn install(enabled: bool) -> Self {
        if enabled {
            let handle = PrometheusBuilder::new()
                .install_recorder()
                .expect("prometheus recorder");
            let _ = HANDLE.set(handle);
        }
        Self { enabled }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }
}

pub fn render_prometheus() -> String {
    HANDLE
        .get()
        .map(PrometheusHandle::render)
        .unwrap_or_else(|| "# metrics disabled\n".into())
}

pub fn record_http(method: &str, route: &str, status: u16, started: Instant) {
    let status_label = status.to_string();
    counter!("http_requests_total", "method" => method.to_string(), "route" => route.to_string(), "status" => status_label.clone()).increment(1);
    histogram!("http_request_duration_seconds", "method" => method.to_string(), "route" => route.to_string())
        .record(started.elapsed().as_secs_f64());
    if status >= 500 {
        counter!("http_errors_total", "route" => route.to_string(), "status" => status_label)
            .increment(1);
    }
}

pub fn record_trace_ingest(count: u64) {
    counter!("trace_ingest_total").increment(count);
}

pub fn record_evaluation_queue_depth(depth: f64) {
    gauge!("evaluation_queue_depth").set(depth);
}

pub fn record_worker_utilisation(value: f64) {
    gauge!("worker_utilisation").set(value);
}

pub fn record_job_duration(kind: &str, seconds: f64) {
    histogram!("job_processing_duration_seconds", "kind" => kind.to_string()).record(seconds);
}

pub fn record_provider_failure(provider: &str) {
    counter!("provider_request_failures_total", "provider" => provider.to_string()).increment(1);
}

pub fn record_retry(provider: &str) {
    counter!("provider_retries_total", "provider" => provider.to_string()).increment(1);
}

pub fn record_db_pool(idle: u32, size: u32) {
    gauge!("db_pool_idle").set(idle as f64);
    gauge!("db_pool_size").set(size as f64);
}
