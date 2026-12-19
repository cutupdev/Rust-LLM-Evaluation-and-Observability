use config::AppConfig;
use evaluation::EvaluationEngine;
use persistence::{JobStore, PgPool, RedisStore, Store};
use providers::ProviderRouter;
use security::TokenService;

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub pool: PgPool,
    pub store: Store,
    pub jobs: JobStore,
    pub redis: RedisStore,
    pub tokens: TokenService,
    pub providers: ProviderRouter,
    pub evaluation: EvaluationEngine,
}

impl AppState {
    pub fn new(config: AppConfig, pool: PgPool, redis: RedisStore) -> anyhow::Result<Self> {
        let providers = ProviderRouter::from_config(&config)?;
        let evaluation = EvaluationEngine::new(providers.clone(), config.evaluation_concurrency);
        Ok(Self {
            tokens: TokenService::new(
                config.jwt_secret.clone(),
                config.jwt_access_ttl.as_secs() as i64,
                config.jwt_refresh_ttl.as_secs() as i64,
            ),
            store: Store::new(pool.clone()),
            jobs: JobStore::new(pool.clone()),
            evaluation,
            providers,
            redis,
            pool,
            config,
        })
    }
}
