use cafe_api::AppState;
use cafe_security::activation::{
    generate_serial, read_hardware_fingerprint, verify_serial_constant_time,
};
use cafe_security::password::hash_password;
use cafe_security::production::assert_safe_production_config;
use std::net::SocketAddr;
use std::path::PathBuf;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let _ = dotenvy::from_path(parent.join(".env"));
        }
    }
    let program_data_dir = std::env::var("PROGRAMDATA")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| PathBuf::from(s).join("InjezlyCafe"));
    if let Some(ref pd) = program_data_dir {
        let _ = dotenvy::from_path(pd.join(".env"));
    }
    let has_program_data_dir = program_data_dir
        .as_ref()
        .map(|p| p.exists())
        .unwrap_or(false);
    if !has_program_data_dir {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if !local.trim().is_empty() {
                let _ = dotenvy::from_path(PathBuf::from(local).join("InjezlyCafe").join(".env"));
            }
        }
    }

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

    let mut db_error: Option<String> = None;
    let mut db_error_code: Option<String> = None;
    let mut db_fix_ar: Option<String> = None;
    let mut db_fix_en: Option<String> = None;
    let db = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => match cafe_db::create_pool(&url).await {
            Ok(pool) => {
                tracing::info!("connected to PostgreSQL");
                cafe_db::run_migrations(&pool)
                    .await
                    .expect("run PostgreSQL migrations");

                let pwd_plain = admin_default_password
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("admin123");
                let pwd_hash = hash_password(pwd_plain).expect("hash admin password");
                cafe_db::seed::seed_defaults(&pool, &pwd_hash)
                    .await
                    .expect("seed defaults");

                if !is_production {
                    let fp = read_hardware_fingerprint();
                    let expected = generate_serial(&fp.processor_id, &fp.hdd_id, &activation_salt);
                    let _ = cafe_db::system_repo::ensure_dev_activation(
                        &pool,
                        &expected,
                        &fp.processor_id,
                        &fp.hdd_id,
                        verify_serial_constant_time,
                    )
                    .await;
                }

                Some(pool)
            }
            Err(err) => {
                tracing::warn!("PostgreSQL unavailable at startup: {err}");
                db_error = Some(format!("PostgreSQL connection error: {err}"));
                db_error_code = Some("EXTERNAL_DB_UNREACHABLE".to_string());
                db_fix_ar = Some(
                    "تأكد من تشغيل خدمة PostgreSQL وصحة DATABASE_URL في ملف .env.".to_string(),
                );
                db_fix_en = Some(
                    "Verify the PostgreSQL service is running and DATABASE_URL in .env is valid."
                        .to_string(),
                );
                None
            }
        },
        _ => {
            tracing::warn!("DATABASE_URL is not configured; running in unconfigured DB mode");
            db_error =
                Some("DATABASE_URL environment variable or .env file is missing.".to_string());
            db_error_code = Some("DB_UNCONFIGURED".to_string());
            db_fix_ar = Some("أضف DATABASE_URL صالح إلى ملف .env ثم أعد تشغيل الخادم.".to_string());
            db_fix_en =
                Some("Configure a valid DATABASE_URL in .env and restart the server.".to_string());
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
        .ok()
        .filter(|p| p.exists())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|p| p.join("web").join("dist")))
                .filter(|p| p.exists())
        })
        .unwrap_or_else(|| PathBuf::from("web/dist"));

    let addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .expect("valid APP_HOST:APP_PORT socket address");

    let server_state = AppState::new(
        db,
        env!("CARGO_PKG_VERSION"),
        activation_salt,
        is_production,
    )
    .with_db_error(db_error)
    .with_db_diagnostic(
        db_error_code,
        Some("lan-server-env".to_string()),
        db_fix_ar,
        db_fix_en,
    )
    .with_external_anchors(is_production)
    .with_node_meta("lan-server", host.clone(), port);

    if is_production {
        cafe_api::auth::bootstrap_license_and_watchdog(server_state.clone()).await;
    }
    cafe_api::owner::spawn_auto_backup_scheduler(server_state.clone());

    let app = cafe_api::build_router(server_state, Some(static_dir));

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind HTTP listener");
    tracing::info!("injezly-cafe-rust listening on http://{addr}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("run Axum HTTP server");
}
