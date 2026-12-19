use domain::{DomainError, Experiment, ExperimentComparison};
use persistence::Store;
use serde_json::json;

#[derive(Clone)]
pub struct ExperimentService {
    store: Store,
}

impl ExperimentService {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    pub async fn compare(
        &self,
        organisation_id: domain::OrganisationId,
        ids: &[uuid::Uuid],
    ) -> Result<ExperimentComparison, DomainError> {
        if ids.len() < 2 {
            return Err(DomainError::Validation(
                "comparison requires at least two experiments".into(),
            ));
        }
        let mut experiments = Vec::new();
        for id in ids {
            experiments.push(
                self.store
                    .get_experiment(organisation_id, domain::ExperimentId::from(*id))
                    .await
                    .map_err(DomainError::from)?,
            );
        }
        Ok(build_comparison(experiments, 0.05))
    }
}

pub fn build_comparison(
    experiments: Vec<Experiment>,
    regression_threshold: f64,
) -> ExperimentComparison {
    let quality_latency = experiments
        .iter()
        .map(|experiment| {
            json!({
                "id": experiment.id,
                "name": experiment.name,
                "quality": experiment.aggregate_scores.get("mean").and_then(|v| v.as_f64()).unwrap_or(0.0),
                "p95_latency_ms": experiment.latency_stats.get("p95").and_then(|v| v.as_f64()).unwrap_or(0.0),
            })
        })
        .collect();
    let quality_cost = experiments
        .iter()
        .map(|experiment| {
            json!({
                "id": experiment.id,
                "name": experiment.name,
                "quality": experiment.aggregate_scores.get("mean").and_then(|v| v.as_f64()).unwrap_or(0.0),
                "estimated_cost": experiment.estimated_cost,
            })
        })
        .collect();

    let mut regressions = Vec::new();
    if let Some(baseline) = experiments.first() {
        let baseline_quality = baseline
            .aggregate_scores
            .get("mean")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        for experiment in experiments.iter().skip(1) {
            let quality = experiment
                .aggregate_scores
                .get("mean")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            if baseline_quality - quality > regression_threshold {
                regressions.push(json!({
                    "experiment_id": experiment.id,
                    "baseline_id": baseline.id,
                    "quality_drop": baseline_quality - quality,
                    "threshold": regression_threshold,
                }));
            }
        }
    }

    ExperimentComparison {
        experiments,
        quality_latency,
        quality_cost,
        regressions,
    }
}

pub fn percentile(mut values: Vec<f64>, pct: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((values.len() as f64 - 1.0) * pct).round() as usize;
    values[idx.min(values.len() - 1)]
}
