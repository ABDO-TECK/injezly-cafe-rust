#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod diagnostics;
mod embedded_pg;
mod silent_print;

use cafe_api::AppState;
use cafe_printer::{
    detect_lan_ipv4_addresses, dispatch_escpos, HtmlPrintBackend, PrinterConnectionType,
};
use cafe_security::activation::{
    generate_serial, read_hardware_fingerprint, verify_serial_constant_time,
};
use cafe_security::password::hash_password;
use cafe_security::production::assert_safe_production_config;
use diagnostics::{classify_db_diagnosis, DesktopDiagnostics, DiagnosticsStore};
use embedded_pg::{mask_database_url, EmbeddedPgOutcome, ManagedPgHandle};
use serde::Serialize;
use silent_print::{start_silent_print_worker, DesktopSilentPrintBackend, PRINT_WORKER_LABEL};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Manager, RunEvent, WindowEvent};
use tokio::sync::oneshot;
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
fn get_desktop_diagnostics(state: tauri::State<'_, DiagnosticsStore>) -> DesktopDiagnostics {
    state.snapshot_with_logs()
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

fn is_dir_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".injezly_write_probe");
    if std::fs::write(&probe, b"ok").is_ok() {
        let _ = std::fs::remove_file(&probe);
        true
    } else {
        false
    }
}

fn resolve_app_data_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("INJEZLY_DATA_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    if cfg!(windows) {
        if let Ok(program_data) = std::env::var("PROGRAMDATA") {
            let trimmed = program_data.trim();
            if !trimmed.is_empty() && trimmed.is_ascii() {
                let candidate = PathBuf::from(trimmed).join("InjezlyCafe");
                if is_dir_writable(&candidate) {
                    return candidate;
                }
            }
        }

        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let trimmed = local.trim();
            if !trimmed.is_empty() && trimmed.is_ascii() {
                return PathBuf::from(trimmed).join("InjezlyCafe");
            }
        }

        return PathBuf::from(r"C:\InjezlyCafeData");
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
    shutdown_rx: oneshot::Receiver<()>,
    restart_tx_slot: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    html_printer: Arc<dyn HtmlPrintBackend>,
    initial_db_source: String,
    diagnostics: DiagnosticsStore,
) {
    std::thread::spawn(move || {
        diagnostics.set_stage("starting_postgres");

        let mut effective_db_url = std::env::var("DATABASE_URL")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let mut db_error: Option<String> = None;
        let mut db_error_code: Option<String> = None;
        let mut is_external_db = false;
        let mut diag_source = initial_db_source.clone();

        match embedded_pg::ensure_embedded_postgres(&runtime.data_dir, &initial_db_source) {
            EmbeddedPgOutcome::Managed { url, handle } => {
                if let Ok(mut guard) = pg_handle_slot.lock() {
                    *guard = Some(handle);
                }
                diag_source = "bundled-postgres".to_string();
                diagnostics.set_database_source(
                    "embedded",
                    diag_source.clone(),
                    Some(mask_database_url(&url)),
                );
                effective_db_url = Some(url);
            }
            EmbeddedPgOutcome::ExternalUrl => {
                is_external_db = true;
                diagnostics.set_database_source(
                    "external",
                    diag_source.clone(),
                    effective_db_url.as_deref().map(mask_database_url),
                );
            }
            EmbeddedPgOutcome::Failed { code, message } => {
                diag_source = "bundled-postgres".to_string();
                diagnostics.set_database_source("embedded", diag_source.clone(), None);
                diagnostics.set_database_failure(code, message.clone(), false);
                db_error_code = Some(code.to_string());
                db_error = Some(message);
            }
        }

        let rt = tokio::runtime::Runtime::new().expect("create Tokio runtime");
        rt.block_on(async {
            diagnostics.set_stage("connecting_db");
            let masked_url = effective_db_url.as_deref().map(mask_database_url);

            let db = match effective_db_url {
                Some(url) => {
                    let max_attempts: usize = if is_external_db { 2 } else { 4 };
                    let mut pool_result = Err("not attempted".to_string());
                    for attempt in 0..max_attempts {
                        match cafe_db::create_pool(&url).await {
                            Ok(pool) => {
                                pool_result = Ok(pool);
                                break;
                            }
                            Err(err) => {
                                let err_text = err.to_string();
                                let lower = err_text.to_ascii_lowercase();
                                let fast_fail = is_external_db
                                    && (lower.contains("refused") || lower.contains("10061"));
                                pool_result = Err(err_text);
                                if fast_fail || attempt + 1 >= max_attempts {
                                    break;
                                }
                                tokio::time::sleep(Duration::from_millis(350)).await;
                            }
                        }
                    }

                    match pool_result {
                        Ok(pool) => {
                            diagnostics.set_stage("running_migrations");
                            if let Err(err) = cafe_db::run_migrations(&pool).await {
                                let msg = format!("PostgreSQL migration error: {err}");
                                embedded_pg::append_boot_log(&runtime.data_dir, &msg);
                                tracing::error!("{msg}");
                                db_error_code = Some("DB_MIGRATION_FAILED".to_string());
                                db_error = Some(msg.clone());
                                diagnostics.set_database_failure(
                                    "DB_MIGRATION_FAILED",
                                    msg,
                                    is_external_db,
                                );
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
                                diagnostics.set_database_connected(masked_url.clone());
                            }
                            Some(pool)
                        }
                        Err(err) => {
                            let code = if is_external_db {
                                "EXTERNAL_DB_UNREACHABLE"
                            } else {
                                "DB_CONNECTION_FAILED"
                            };
                            let msg = format!("PostgreSQL connection error: {err}");
                            embedded_pg::append_boot_log(&runtime.data_dir, &msg);
                            tracing::warn!("{msg}");
                            db_error_code = Some(code.to_string());
                            db_error = Some(msg.clone());
                            diagnostics.set_database_failure(code, msg, is_external_db);
                            None
                        }
                    }
                }
                None => {
                    if db_error.is_none() {
                        let msg =
                            "DATABASE_URL is not configured and bundled PostgreSQL could not start."
                                .to_string();
                        db_error_code = Some("DB_UNCONFIGURED".to_string());
                        db_error = Some(msg.clone());
                        diagnostics.set_database_failure("DB_UNCONFIGURED", msg, false);
                    }
                    None
                }
            };

            let addr: SocketAddr = format!("{}:{}", runtime.bind_host, runtime.bind_port)
                .parse()
                .expect("valid embedded server address");

            let install_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(PathBuf::from))
                .unwrap_or_else(|| runtime.data_dir.clone());

            let mut app_state = AppState::new(
                db,
                env!("CARGO_PKG_VERSION"),
                activation_salt,
                is_production,
            )
            .with_db_error(db_error.clone())
            .with_backup_dir(runtime.backup_dir.clone())
            .with_update_paths(install_dir, runtime.data_dir.join("updates"))
            .with_restart_trigger(restart_tx_slot)
            .with_html_printer(html_printer)
            .with_node_meta(
                "desktop-master",
                runtime.bind_host.clone(),
                runtime.bind_port,
            );

            if db_error.is_some() {
                let code = db_error_code
                    .clone()
                    .unwrap_or_else(|| "DB_CONNECTION_FAILED".to_string());
                let (_, _, fix_ar, fix_en) =
                    classify_db_diagnosis(&code, &diag_source, masked_url.as_deref());
                app_state = app_state.with_db_diagnostic(
                    Some(code),
                    Some(diag_source.clone()),
                    Some(fix_ar),
                    Some(fix_en),
                );
            }

            let app = cafe_api::build_router(app_state, resolve_static_dir());

            diagnostics.set_stage("binding_server");
            match tokio::net::TcpListener::bind(addr).await {
                Ok(listener) => {
                    embedded_pg::append_boot_log(
                        &runtime.data_dir,
                        &format!("Embedded LAN server listening on http://{addr}"),
                    );
                    diagnostics.set_server_listening();
                    tracing::info!("embedded LAN server listening on http://{addr}");
                    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
                        let _ = shutdown_rx.await;
                    });
                    if let Err(err) = server.await {
                        tracing::error!("embedded Axum server stopped: {err}");
                    }
                }
                Err(err) => {
                    embedded_pg::append_boot_log(
                        &runtime.data_dir,
                        &format!("Failed to bind embedded LAN server on {addr}: {err}"),
                    );
                    diagnostics.set_bind_failure(&err);
                    tracing::error!("failed to bind embedded LAN server on {addr}: {err}");
                }
            }
        });
    });
}

fn perform_clean_shutdown(
    shutdown_once: &AtomicBool,
    shutdown_tx_slot: &Arc<Mutex<Option<oneshot::Sender<()>>>>,
    pg_handle_slot: &Arc<Mutex<Option<ManagedPgHandle>>>,
    data_dir: &Path,
) {
    if shutdown_once.swap(true, Ordering::SeqCst) {
        return;
    }

    if let Ok(mut guard) = shutdown_tx_slot.lock() {
        if let Some(tx) = guard.take() {
            let _ = tx.send(());
        }
    }

    if let Ok(mut guard) = pg_handle_slot.lock() {
        if let Some(mut handle) = guard.take() {
            embedded_pg::stop_embedded_postgres(&mut handle);
        } else {
            embedded_pg::stop_embedded_postgres_by_dir(data_dir);
        }
    }
}

fn main() {
    let mut db_source = if std::env::var("DATABASE_URL")
        .ok()
        .is_some_and(|v| !v.trim().is_empty())
    {
        "env:DATABASE_URL".to_string()
    } else {
        "none".to_string()
    };

    if db_source == "none" {
        dotenvy::dotenv().ok();
        if std::env::var("DATABASE_URL")
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
        {
            db_source = "file:.env (working-dir)".to_string();
        }
    } else {
        dotenvy::dotenv().ok();
    }

    let install_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let exe_env = parent.join(".env");
            if exe_env.is_file() {
                let _ = dotenvy::from_path(&exe_env);
                if db_source == "none"
                    && std::env::var("DATABASE_URL")
                        .ok()
                        .is_some_and(|v| !v.trim().is_empty())
                {
                    db_source = format!("file:{}", exe_env.display());
                }
            }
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

    let data_env = data_dir.join(".env");
    if data_env.is_file() {
        let _ = dotenvy::from_path(&data_env);
        if db_source == "none"
            && std::env::var("DATABASE_URL")
                .ok()
                .is_some_and(|v| !v.trim().is_empty())
        {
            db_source = format!("file:{}", data_env.display());
        }
    }

    let mut legacy_env_detected: Option<String> = None;
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            let legacy_dir = PathBuf::from(local).join("InjezlyCafe");
            let legacy_env = legacy_dir.join(".env");
            if legacy_dir != data_dir && legacy_env.is_file() {
                let path_str = legacy_env.display().to_string();
                embedded_pg::append_boot_log(
                    &data_dir,
                    &format!(
                        "Ignored stale legacy .env at {path_str} because active data_dir is {}.",
                        data_dir.display()
                    ),
                );
                legacy_env_detected = Some(path_str);
            }
        }
    }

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

    let diagnostics_store = DiagnosticsStore::new(
        format!("{}:{}", runtime.bind_host, runtime.bind_port),
        &runtime.data_dir,
        &install_dir,
        legacy_env_detected,
    );

    let pg_handle_slot: Arc<Mutex<Option<ManagedPgHandle>>> = Arc::new(Mutex::new(None));
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let shutdown_tx_slot: Arc<Mutex<Option<oneshot::Sender<()>>>> =
        Arc::new(Mutex::new(Some(shutdown_tx)));
    let (restart_tx, restart_rx) = oneshot::channel::<()>();
    let restart_tx_slot: Arc<Mutex<Option<oneshot::Sender<()>>>> =
        Arc::new(Mutex::new(Some(restart_tx)));
    let shutdown_once = Arc::new(AtomicBool::new(false));
    let app_data_dir = runtime.data_dir.clone();

    let shutdown_for_restart = shutdown_once.clone();
    let tx_for_restart = shutdown_tx_slot.clone();
    let pg_for_restart = pg_handle_slot.clone();
    let data_for_restart = app_data_dir.clone();
    std::thread::spawn(move || {
        if restart_rx.blocking_recv().is_ok() {
            perform_clean_shutdown(
                &shutdown_for_restart,
                &tx_for_restart,
                &pg_for_restart,
                &data_for_restart,
            );
            std::process::exit(0);
        }
    });

    let (silent_printer_backend, silent_print_rx) = DesktopSilentPrintBackend::new();
    let html_printer: Arc<dyn HtmlPrintBackend> = Arc::new(silent_printer_backend);

    spawn_embedded_server(
        is_production,
        activation_salt,
        admin_default_password,
        runtime.clone(),
        pg_handle_slot.clone(),
        shutdown_rx,
        restart_tx_slot,
        html_printer,
        db_source,
        diagnostics_store.clone(),
    );

    let shutdown_for_window = shutdown_once.clone();
    let tx_for_window = shutdown_tx_slot.clone();
    let pg_for_window = pg_handle_slot.clone();
    let data_for_window = app_data_dir.clone();
    let mut print_rx_slot = Some(silent_print_rx);

    let app = tauri::Builder::default()
        .manage(runtime)
        .manage(diagnostics_store)
        .setup(move |app| {
            if let Some(rx) = print_rx_slot.take() {
                start_silent_print_worker(app.handle().clone(), rx);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_node_info,
            get_desktop_diagnostics,
            list_system_printers,
            dispatch_raw_escpos_bytes
        ])
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                if window.label() == "main" {
                    if let Some(worker) = window.app_handle().get_webview_window(PRINT_WORKER_LABEL)
                    {
                        let _ = worker.destroy();
                    }
                    perform_clean_shutdown(
                        &shutdown_for_window,
                        &tx_for_window,
                        &pg_for_window,
                        &data_for_window,
                    );
                    window.app_handle().exit(0);
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Injezly Cafe desktop application");

    app.run(move |_app_handle, event| {
        if let RunEvent::Exit = event {
            perform_clean_shutdown(
                &shutdown_once,
                &shutdown_tx_slot,
                &pg_handle_slot,
                &app_data_dir,
            );
            std::process::exit(0);
        }
    });
}
