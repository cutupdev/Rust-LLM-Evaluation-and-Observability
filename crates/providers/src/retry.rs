use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rand::Rng;
use tokio::time::sleep;

use crate::ProviderError;

pub async fn retry_with_backoff<T, F, Fut>(
    max_retries: u32,
    mut operation: F,
) -> Result<T, ProviderError>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, ProviderError>>,
{
    let mut attempt = 0;
    loop {
        match operation().await {
            Ok(value) => return Ok(value),
            Err(err) if attempt < max_retries && is_retryable(&err) => {
                let backoff = 100u64 * 2u64.pow(attempt);
                let jitter = rand::thread_rng().gen_range(0..50);
                sleep(Duration::from_millis(backoff + jitter)).await;
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

fn is_retryable(err: &ProviderError) -> bool {
    matches!(
        err,
        ProviderError::Timeout(_) | ProviderError::RateLimited(_) | ProviderError::Unavailable(_)
    )
}

#[derive(Debug)]
pub struct CircuitBreaker {
    failures: AtomicU32,
    opened_at_ms: AtomicU64,
    threshold: u32,
    cool_down: Duration,
    started: Instant,
}

impl CircuitBreaker {
    pub fn new(threshold: u32, cool_down: Duration) -> Self {
        Self {
            failures: AtomicU32::new(0),
            opened_at_ms: AtomicU64::new(0),
            threshold,
            cool_down,
            started: Instant::now(),
        }
    }

    pub fn allow(&self) -> bool {
        let opened = self.opened_at_ms.load(Ordering::Relaxed);
        if opened == 0 {
            return true;
        }
        let elapsed = self.started.elapsed().as_millis() as u64;
        elapsed.saturating_sub(opened) >= self.cool_down.as_millis() as u64
    }

    pub fn on_success(&self) {
        self.failures.store(0, Ordering::Relaxed);
        self.opened_at_ms.store(0, Ordering::Relaxed);
    }

    pub fn on_failure(&self) {
        let failures = self.failures.fetch_add(1, Ordering::Relaxed) + 1;
        if failures >= self.threshold {
            self.opened_at_ms
                .store(self.started.elapsed().as_millis() as u64, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    #[tokio::test]
    async fn retries_transient_failures() {
        let attempts = AtomicU32::new(0);
        let result = retry_with_backoff(3, || {
            let current = attempts.fetch_add(1, Ordering::SeqCst);
            async move {
                if current < 2 {
                    Err(ProviderError::Unavailable("boom".into()))
                } else {
                    Ok(7)
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(result, 7);
    }
}
