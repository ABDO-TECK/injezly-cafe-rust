#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cafe_api::AppState;
use std::net::SocketAddr;
use std::path::PathBuf;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

fn spawn_embedded_server() {
    std::thread::spawn(|| {
        let rt = tokio::runtime::Runtime::new().expect("create Tokio runtime");
        rt.block_on(async {
            let db = match std::env::var("DATABASE_URL") {
                Ok(url) if !url.trim().is_empty() => cafe_db::create_pool(&url).await.ok(),
                _ => None,
            };

            let host = std::env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
            let port: u16 = std::env::var("APP_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8080);

            let addr: SocketAddr = format!("{host}:{port}")
                .parse()
                .expect("valid embedded server address");

            let app = cafe_api::build_router(
                AppState {
                    db,
                    version: env!("CARGO_PKG_VERSION"),
                },
                Some(PathBuf::from("web/dist")),
            );

            match tokio::net::TcpListener::bind(addr).await {
                Ok(listener) => {
                    tracing::info!("embedded LAN server listening on http://{addr}");
                    if let Err(err) = axum::serve(listener, app).await {
                        tracing::error!("embedded Axum server stopped: {err}");
                    }
                }
                Err(err) => {
                    tracing::error!("failed to bind embedded LAN server on {addr}: {err}");
                }
            }
        });
    });
}

fn main() {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,cafe_api=debug,cafe_db=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    spawn_embedded_server();

    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Injezly Cafe desktop application");
}
