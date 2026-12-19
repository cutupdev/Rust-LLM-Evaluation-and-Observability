use std::time::Duration;

use sqlx::postgres::PgPoolOptions;
pub use sqlx::PgPool;

use crate::PersistenceError;

pub async fn connect_postgres(database_url: &str) -> Result<PgPool, PersistenceError> {
    let pool = PgPoolOptions::new()
        .max_connections(20)
        .min_connections(1)
        .acquire_timeout(Duration::from_secs(10))
        .connect(database_url)
        .await?;
    Ok(pool)
}

pub async fn migrate(pool: &PgPool) -> Result<(), PersistenceError> {
    sqlx::migrate!("../../migrations").run(pool).await?;
    Ok(())
}

pub async fn ping_postgres(pool: &PgPool) -> Result<(), PersistenceError> {
    sqlx::query("SELECT 1").execute(pool).await?;
    Ok(())
}
