use cafe_api::AppState;
use std::net::SocketAddr;
use std::path::PathBuf;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,cafe_api=debug,cafe_db=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let db = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => match cafe_db::create_pool(&url).await {
            Ok(pool) => {
                tracing::info!("connected to PostgreSQL");
                Some(pool)
            }
            Err(err) => {
                tracing::warn!("PostgreSQL unavailable at startup: {err}");
                None
            }
        },
        _ => {
            tracing::warn!("DATABASE_URL is not configured; running in unconfigured DB mode");
            None
        }
    };

    let host = std::env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let port: u16 = std::env::var("APP_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8080);

    let static_dir = std::env::var("STATIC_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("web/dist"));

    let addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .expect("valid APP_HOST:APP_PORT socket address");

    let app = cafe_api::build_router(
        AppState {
            db,
            version: env!("CARGO_PKG_VERSION"),
        },
        Some(static_dir),
    );

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind HTTP listener");
    tracing::info!("injezly-cafe-rust listening on http://{addr}");
    axum::serve(listener, app)
        .await
        .expect("run Axum HTTP server");
}
