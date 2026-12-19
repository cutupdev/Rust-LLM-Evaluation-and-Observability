mod logging;
mod metrics;
mod otlp;
mod redact;

pub use logging::init_tracing;
pub use metrics::{
    record_db_pool, record_evaluation_queue_depth, record_http, record_job_duration,
    record_provider_failure, record_retry, record_trace_ingest, record_worker_utilisation,
    render_prometheus, MetricsHandle,
};
pub use otlp::export_trace;
pub use redact::{redact_json, redact_text, truncate_payload};

use config::AppConfig;

pub fn init(config: &AppConfig) -> MetricsHandle {
    init_tracing(config);
    MetricsHandle::install(config.metrics_enabled)
}
