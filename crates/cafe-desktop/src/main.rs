#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cafe_api::AppState;
use cafe_security::activation::{
    generate_serial, read_hardware_fingerprint, verify_serial_constant_time,
};
use cafe_security::password::hash_password;
use cafe_security::production::assert_safe_production_config;
use std::net::SocketAddr;
use std::path::PathBuf;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

fn spawn_embedded_server(is_production: bool, activation_salt: String, admin_pwd: Option<String>) {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("create Tokio runtime");
        rt.block_on(async {
            let db = match std::env::var("DATABASE_URL") {
                Ok(url) if !url.trim().is_empty() => match cafe_db::create_pool(&url).await {
                    Ok(pool) => {
                        if let Err(err) = cafe_db::run_migrations(&pool).await {
                            tracing::error!("migration error: {err}");
                        } else {
                            let pwd_plain = admin_pwd
                                .as_deref()
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or("admin123");
                            if let Ok(pwd_hash) = hash_password(pwd_plain) {
                                let _ = cafe_db::seed::seed_defaults(&pool, &pwd_hash).await;
                            }
                            if !is_production {
                                let fp = read_hardware_fingerprint();
                                let expected = generate_serial(
                                    &fp.processor_id,
                                    &fp.hdd_id,
                                    &activation_salt,
                                );
                                let _ = cafe_db::system_repo::ensure_dev_activation(
                                    &pool,
                                    &expected,
                                    &fp.processor_id,
                                    &fp.hdd_id,
                                    verify_serial_constant_time,
                                )
                                .await;
                            }
                        }
                        Some(pool)
                    }
                    Err(err) => {
                        tracing::warn!("PostgreSQL unavailable: {err}");
                        None
                    }
                },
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
                AppState::new(
                    db,
                    env!("CARGO_PKG_VERSION"),
                    activation_salt,
                    is_production,
                ),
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

    let is_production = std::env::var("APP_ENV")
        .map(|v| v.eq_ignore_ascii_case("production"))
        .unwrap_or(false);
    let secret_key = std::env::var("CAFE_SECRET_KEY").unwrap_or_default();
    let admin_default_password = std::env::var("ADMIN_DEFAULT_PASSWORD").ok();
    let activation_salt =
        std::env::var("CAFE_ACTIVATION_SALT").unwrap_or_else(|_| "INJEZLY_CAFE_2024".to_string());

    assert_safe_production_config(
        is_production,
        &secret_key,
        admin_default_password.as_deref(),
    )
    .expect("safe production security configuration");

    spawn_embedded_server(is_production, activation_salt, admin_default_password);

    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running Injezly Cafe desktop application");
}
