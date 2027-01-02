pub mod approval_repo;
pub mod auth_repo;
pub mod diagnostics_repo;
pub mod manager_repo;
pub mod menu_import_repo;
pub mod modifier_repo;
pub mod ops_repo;
pub mod owner_repo;
pub mod pos_repo;
pub mod printer_repo;
pub mod seed;
pub mod system_repo;

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::time::Duration;

pub async fn create_pool(database_url: &str) -> Result<PgPool, sqlx::Error> {
    let max_conns: u32 = std::env::var("CAFE_DB_MAX_CONNECTIONS")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
        .map(|n| n.clamp(8, 64))
        .unwrap_or(32);

    PgPoolOptions::new()
        .max_connections(max_conns)
        .min_connections(2)
        .acquire_timeout(Duration::from_secs(8))
        .connect(database_url)
        .await
}

pub async fn check_health(pool: &PgPool) -> Result<bool, sqlx::Error> {
    let row: (i32,) = sqlx::query_as("SELECT 1").fetch_one(pool).await?;
    Ok(row.0 == 1)
}

pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("./migrations").run(pool).await
}
