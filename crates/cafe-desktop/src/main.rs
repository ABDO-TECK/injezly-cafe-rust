#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod embedded_pg;

use cafe_api::AppState;
use cafe_printer::{detect_lan_ipv4_addresses, dispatch_escpos, PrinterConnectionType};
use cafe_security::activation::{
    generate_serial, read_hardware_fingerprint, verify_serial_constant_time,
};
use cafe_security::password::hash_password;
use cafe_security::production::assert_safe_production_config;
use embedded_pg::ManagedPgHandle;
use serde::Serialize;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use tauri::RunEvent;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Clone, Serialize)]
struct DesktopNodeInfo {
    version: &'static str,
    mode: &'static str,
    platform: &'static str,
    bind_host: String,
    bind_port: u16,
    lan_urls: Vec<String>,
    data_dir: String,
    backup_dir: String,
}

#[derive(Clone)]
struct DesktopRuntimeState {
    bind_host: String,
    bind_port: u16,
    data_dir: PathBuf,
    backup_dir: PathBuf,
}

#[tauri::command]
fn desktop_node_info(state: tauri::State<'_, DesktopRuntimeState>) -> DesktopNodeInfo {
    let mut lan_urls: Vec<String> = detect_lan_ipv4_addresses()
        .into_iter()
        .map(|ip| format!("http://{ip}:{}", state.bind_port))
        .collect();
    let local_url = format!("http://127.0.0.1:{}", state.bind_port);
    if !lan_urls.contains(&local_url) {
        lan_urls.push(local_url);
    }

    DesktopNodeInfo {
        version: env!("CARGO_PKG_VERSION"),
        mode: "desktop-master",
        platform: std::env::consts::OS,
        bind_host: state.bind_host.clone(),
        bind_port: state.bind_port,
        lan_urls,
        data_dir: state.data_dir.to_string_lossy().to_string(),
        backup_dir: state.backup_dir.to_string_lossy().to_string(),
    }
}

#[tauri::command]
fn list_system_printers() -> Vec<String> {
    cafe_printer::discover_system_printers()
}

#[tauri::command]
async fn dispatch_raw_escpos_bytes(
    connection_type: String,
    target: String,
    bytes: Vec<u8>,
    copies: Option<u8>,
) -> Result<usize, String> {
    let conn = PrinterConnectionType::from_str(&connection_type).map_err(|e| e.to_string())?;
    let outcome = dispatch_escpos(conn, &target, &bytes, copies.unwrap_or(1))
        .await
        .map_err(|e| e.to_string())?;
    Ok(outcome.bytes_sent)
}

fn resolve_app_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return PathBuf::from(local).join("InjezlyCafe");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".injezly_cafe");
        }
    }
    std::env::temp_dir().join("InjezlyCafe")
}

fn resolve_static_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("STATIC_DIR") {
        let p = PathBuf::from(dir);
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let candidate = parent.join("web").join("dist");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    let workspace_dist = PathBuf::from("web/dist");
    if workspace_dist.exists() {
        Some(workspace_dist)
    } else {
        None
    }
}

fn spawn_embedded_server(
    is_production: bool,
    activation_salt: String,
    admin_pwd: Option<String>,
    runtime: DesktopRuntimeState,
    pg_handle_slot: Arc<Mutex<Option<ManagedPgHandle>>>,
) {
    std::thread::spawn(move || {
        let mut effective_db_url = std::env::var("DATABASE_URL")
            .ok()
            .filter(|s| !s.trim().is_empty());

        if let Some((managed_url, handle)) =
            embedded_pg::ensure_embedded_postgres(&runtime.data_dir)
        {
            if let Ok(mut guard) = pg_handle_slot.lock() {
                *guard = Some(handle);
            }
            effective_db_url = Some(managed_url);
        }

        let rt = tokio::runtime::Runtime::new().expect("create Tokio runtime");
        rt.block_on(async {
            let db = match effective_db_url {
                Some(url) => match cafe_db::create_pool(&url).await {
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
                                let expected =
                                    generate_serial(&fp.processor_id, &fp.hdd_id, &activation_salt);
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
                None => None,
            };

            let addr: SocketAddr = format!("{}:{}", runtime.bind_host, runtime.bind_port)
                .parse()
                .expect("valid embedded server address");

            let app_state = AppState::new(
                db,
                env!("CARGO_PKG_VERSION"),
                activation_salt,
                is_production,
            )
            .with_backup_dir(runtime.backup_dir.clone())
            .with_node_meta(
                "desktop-master",
                runtime.bind_host.clone(),
                runtime.bind_port,
            );

            let app = cafe_api::build_router(app_state, resolve_static_dir());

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
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let _ = dotenvy::from_path(parent.join(".env"));
        }
    }

    let data_dir = resolve_app_data_dir();
    let backup_dir = std::env::var("CAFE_BACKUP_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir.join("backups"));
    let _ = std::fs::create_dir_all(&data_dir);
    let _ = std::fs::create_dir_all(&backup_dir);
    let _ = dotenvy::from_path(data_dir.join(".env"));

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,cafe_api=debug,cafe_db=info,cafe_printer=info".into()),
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

    let host = std::env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let port: u16 = std::env::var("APP_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8080);

    let runtime = DesktopRuntimeState {
        bind_host: host,
        bind_port: port,
        data_dir,
        backup_dir,
    };

    let pg_handle_slot: Arc<Mutex<Option<ManagedPgHandle>>> = Arc::new(Mutex::new(None));
    spawn_embedded_server(
        is_production,
        activation_salt,
        admin_default_password,
        runtime.clone(),
        pg_handle_slot.clone(),
    );

    let app = tauri::Builder::default()
        .manage(runtime)
        .invoke_handler(tauri::generate_handler![
            desktop_node_info,
            list_system_printers,
            dispatch_raw_escpos_bytes
        ])
        .build(tauri::generate_context!())
        .expect("error while building Injezly Cafe desktop application");

    app.run(move |_app_handle, event| {
        if let RunEvent::Exit = event {
            if let Ok(guard) = pg_handle_slot.lock() {
                if let Some(ref handle) = *guard {
                    embedded_pg::stop_embedded_postgres(handle);
                }
            }
        }
    });
}
