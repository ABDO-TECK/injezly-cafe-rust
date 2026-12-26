#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod diagnostics;
mod embedded_pg;
mod ipc_bridge;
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
use ipc_bridge::{DesktopApiResponse, EmbeddedRouterBridge};
use serde::Serialize;
use silent_print::{start_silent_print_worker, DesktopSilentPrintBackend, PRINT_WORKER_LABEL};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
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
    preferred_port: u16,
    actual_port: Arc<AtomicU16>,
    data_dir: PathBuf,
    backup_dir: PathBuf,
}

#[tauri::command]
fn desktop_node_info(state: tauri::State<'_, DesktopRuntimeState>) -> DesktopNodeInfo {
    let active_port = state.actual_port.load(Ordering::Relaxed);
    let mut lan_urls: Vec<String> = detect_lan_ipv4_addresses()
        .into_iter()
        .map(|ip| format!("http://{ip}:{active_port}"))
        .collect();
    let local_url = format!("http://127.0.0.1:{active_port}");
    if !lan_urls.contains(&local_url) {
        lan_urls.push(local_url);
    }

    DesktopNodeInfo {
        version: env!("CARGO_PKG_VERSION"),
        mode: "desktop-master",
        platform: std::env::consts::OS,
        bind_host: state.bind_host.clone(),
        bind_port: active_port,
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
async fn desktop_api_request(
    bridge: tauri::State<'_, EmbeddedRouterBridge>,
    method: String,
    path: String,
    headers: Option<HashMap<String, String>>,
    body: Option<String>,
) -> Result<DesktopApiResponse, String> {
    bridge
        .dispatch(&method, &path, headers.unwrap_or_default(), body.as_deref())
        .await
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

struct EmbeddedServerContext {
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
    router_bridge: EmbeddedRouterBridge,
    app_handle_slot: Arc<Mutex<Option<AppHandle>>>,
}

async fn is_loopback_port_shadowed(port: u16) -> bool {
    if port == 0 {
        return false;
    }
    matches!(
        tokio::time::timeout(
            Duration::from_millis(160),
            tokio::net::TcpStream::connect(("127.0.0.1", port)),
        )
        .await,
        Ok(Ok(_))
    )
}

async fn probe_loopback_injezly_health(port: u16) -> bool {
    let probe = async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .ok()?;
        let req = format!(
            "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await.ok()?;
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.ok()?;
        let text = String::from_utf8_lossy(&buf);
        Some(text.lines().any(|l| {
            l.trim()
                .to_ascii_lowercase()
                .starts_with("x-injezly-instance-id:")
        }))
    };
    matches!(
        tokio::time::timeout(Duration::from_millis(250), probe).await,
        Ok(Some(true))
    )
}

async fn bind_smart_listener(
    bind_host: &str,
    preferred_port: u16,
    data_dir: &Path,
) -> Result<(tokio::net::TcpListener, u16), std::io::Error> {
    let mut last_err: Option<std::io::Error> = None;

    if preferred_port != 0 {
        for attempt in 0..12 {
            let shadowed =
                bind_host == "0.0.0.0" && is_loopback_port_shadowed(preferred_port).await;
            if shadowed {
                let is_previous_injezly = probe_loopback_injezly_health(preferred_port).await;
                let msg = format!(
                    "Port 127.0.0.1:{preferred_port} occupied (attempt {}/12, injezly_instance={is_previous_injezly})",
                    attempt + 1
                );
                embedded_pg::append_boot_log(data_dir, &msg);
                last_err = Some(std::io::Error::new(
                    std::io::ErrorKind::AddrInUse,
                    format!("127.0.0.1:{preferred_port} occupied by another process"),
                ));
                if !is_previous_injezly && attempt >= 1 {
                    // Third-party service holds the preferred port permanently; switch deterministically.
                    break;
                }
                if attempt < 11 {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
                break;
            }

            let addr_str = format!("{bind_host}:{preferred_port}");
            let addr: SocketAddr = addr_str.parse().map_err(|err| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!("Invalid bind address {addr_str}: {err}"),
                )
            })?;

            match tokio::net::TcpListener::bind(addr).await {
                Ok(listener) => {
                    let bound_port = listener
                        .local_addr()
                        .map(|a| a.port())
                        .unwrap_or(preferred_port);
                    return Ok((listener, bound_port));
                }
                Err(err) => {
                    embedded_pg::append_boot_log(
                        data_dir,
                        &format!(
                            "Preferred port bind {addr} attempt {}/12 failed: {err}",
                            attempt + 1
                        ),
                    );
                    let retryable = err.kind() == std::io::ErrorKind::AddrInUse;
                    last_err = Some(err);
                    if retryable && attempt < 11 {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        continue;
                    }
                    break;
                }
            }
        }
    }

    // Deterministic fixed fallback ports only (never ephemeral port 0 so LAN URLs stay predictable).
    for fallback in [18080u16, 28080, 38080] {
        if fallback == preferred_port {
            continue;
        }
        if bind_host == "0.0.0.0" && is_loopback_port_shadowed(fallback).await {
            let msg = format!(
                "Fallback port 127.0.0.1:{fallback} is already occupied; trying next fixed candidate"
            );
            embedded_pg::append_boot_log(data_dir, &msg);
            last_err = Some(std::io::Error::new(
                std::io::ErrorKind::AddrInUse,
                format!("127.0.0.1:{fallback} occupied"),
            ));
            continue;
        }

        let addr_str = format!("{bind_host}:{fallback}");
        let addr: SocketAddr = addr_str.parse().map_err(|err| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Invalid bind address {addr_str}: {err}"),
            )
        })?;

        match tokio::net::TcpListener::bind(addr).await {
            Ok(listener) => {
                let bound_port = listener.local_addr().map(|a| a.port()).unwrap_or(fallback);
                return Ok((listener, bound_port));
            }
            Err(err) => {
                embedded_pg::append_boot_log(
                    data_dir,
                    &format!("Candidate bind {addr} failed: {err}"),
                );
                last_err = Some(err);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            "All candidate LAN HTTP ports failed to bind",
        )
    }))
}

async fn verify_loopback_self_probe(port: u16, expected_instance_id: &str) -> (bool, String) {
    let probe_fut = async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .map_err(|err| format!("TCP connect to 127.0.0.1:{port} failed: {err}"))?;
        let req = format!(
            "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|err| format!("Write self-probe request failed: {err}"))?;
        let mut buf = Vec::new();
        stream
            .read_to_end(&mut buf)
            .await
            .map_err(|err| format!("Read self-probe response failed: {err}"))?;
        let response_text = String::from_utf8_lossy(&buf);
        let expected_lower = expected_instance_id.to_ascii_lowercase();
        let matched = response_text.lines().any(|line| {
            let lower = line.trim().to_ascii_lowercase();
            lower.starts_with("x-injezly-instance-id:") && lower.contains(&expected_lower)
        });
        if matched {
            Ok(format!(
                "HTTP 127.0.0.1:{port} verified instance {expected_instance_id}"
            ))
        } else {
            let status_line = response_text.lines().next().unwrap_or("<empty>");
            Err(format!(
                "127.0.0.1:{port} answered ({status_line}) without matching x-injezly-instance-id {expected_instance_id}"
            ))
        }
    };

    match tokio::time::timeout(Duration::from_millis(1800), probe_fut).await {
        Ok(Ok(detail)) => (true, detail),
        Ok(Err(detail)) => (false, detail),
        Err(_) => (
            false,
            format!("HTTP self-probe to 127.0.0.1:{port} timed out"),
        ),
    }
}

fn spawn_embedded_server(ctx: EmbeddedServerContext) {
    let EmbeddedServerContext {
        is_production,
        activation_salt,
        admin_pwd,
        runtime,
        pg_handle_slot,
        shutdown_rx,
        restart_tx_slot,
        html_printer,
        initial_db_source,
        diagnostics,
        router_bridge,
        app_handle_slot,
    } = ctx;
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

            diagnostics.set_stage("binding_server");
            let bind_result =
                bind_smart_listener(&runtime.bind_host, runtime.preferred_port, &runtime.data_dir)
                    .await;
            let active_port = match &bind_result {
                Ok((_, bound_port)) => *bound_port,
                Err(_) => runtime.actual_port.load(Ordering::Relaxed),
            };
            runtime.actual_port.store(active_port, Ordering::Relaxed);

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
            .with_data_dir(runtime.data_dir.clone())
            .with_external_anchors(is_production)
            .with_restart_trigger(restart_tx_slot)
            .with_html_printer(html_printer)
            .with_node_meta("desktop-master", runtime.bind_host.clone(), active_port)
            .with_preferred_port(runtime.preferred_port);

            if is_production {
                cafe_api::auth::bootstrap_license_and_watchdog(app_state.clone()).await;
            }
            cafe_api::owner::spawn_auto_backup_scheduler(app_state.clone());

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

            let expected_instance_id = app_state.instance_id.clone();
            let realtime_hub = app_state.realtime.clone();
            let app = cafe_api::build_router(app_state, resolve_static_dir());

            router_bridge.set(app.clone(), tokio::runtime::Handle::current());
            diagnostics.set_ipc_bridge_ready(true);
            embedded_pg::append_boot_log(
                &runtime.data_dir,
                "In-process Tauri IPC API bridge ready (loopback-independent fallback active)",
            );

            let mut rt_rx = realtime_hub.subscribe_all_branches();
            let rt_app_slot = app_handle_slot.clone();
            tokio::spawn(async move {
                loop {
                    match rt_rx.recv().await {
                        Ok(ev) => {
                            let Ok(json) = serde_json::to_string(&ev) else {
                                continue;
                            };
                            let script = format!(
                                "window.dispatchEvent(new CustomEvent('injezly:realtime', {{ detail: {json} }}));"
                            );
                            let maybe_handle = rt_app_slot.lock().ok().and_then(|g| g.clone());
                            if let Some(handle) = maybe_handle {
                                if let Some(win) = handle.get_webview_window("main") {
                                    let _ = win.eval(&script);
                                }
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });

            match bind_result {
                Ok((listener, chosen_port)) => {
                    let bound_display = format!("{}:{chosen_port}", runtime.bind_host);
                    embedded_pg::append_boot_log(
                        &runtime.data_dir,
                        &format!("Embedded LAN server listening on http://{bound_display}"),
                    );
                    diagnostics.set_server_listening_at(bound_display.clone(), chosen_port);
                    tracing::info!("embedded LAN server listening on http://{bound_display}");

                    let probe_diag = diagnostics.clone();
                    let probe_data_dir = runtime.data_dir.clone();
                    let probe_id = expected_instance_id.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(120)).await;
                        let (ok, detail) = verify_loopback_self_probe(chosen_port, &probe_id).await;
                        probe_diag.set_self_probe(ok, Some(detail.clone()));
                        if ok {
                            embedded_pg::append_boot_log(
                                &probe_data_dir,
                                &format!("Self-probe OK: {detail}"),
                            );
                        } else {
                            embedded_pg::append_boot_log(
                                &probe_data_dir,
                                &format!(
                                    "Self-probe WARNING ({detail}); desktop will operate via in-process IPC bridge"
                                ),
                            );
                            tracing::warn!("Loopback HTTP self-probe failed: {detail}");
                        }
                    });

                    let server = axum::serve(
                        listener,
                        app.into_make_service_with_connect_info::<SocketAddr>(),
                    )
                    .with_graceful_shutdown(async move {
                        let _ = shutdown_rx.await;
                    });
                    if let Err(err) = server.await {
                        tracing::error!("embedded Axum server stopped: {err}");
                    }
                }
                Err(err) => {
                    let failed_target = format!("{}:{}", runtime.bind_host, runtime.preferred_port);
                    embedded_pg::append_boot_log(
                        &runtime.data_dir,
                        &format!(
                            "Failed to bind embedded LAN server on {failed_target} (fallback ports also unavailable): {err}; continuing with in-process IPC bridge"
                        ),
                    );
                    diagnostics.set_bind_failure(&err);
                    diagnostics.set_self_probe(
                        false,
                        Some(format!("LAN listener bind failed: {err}")),
                    );
                    tracing::error!("failed to bind embedded LAN server: {err}");
                    let _ = shutdown_rx.await;
                }
            }
        });
    });
}

fn show_and_focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.maximize();
        let _ = window.set_focus();
    }
}

fn open_in_default_browser(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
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

#[cfg(target_os = "windows")]
fn ensure_webview2_proxy_bypass() {
    const BYPASS_FLAG: &str = "--proxy-bypass-list=127.0.0.1;localhost;[::1]";
    let current = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default();
    if !current.contains("--proxy-bypass-list") {
        let updated = if current.trim().is_empty() {
            BYPASS_FLAG.to_string()
        } else {
            format!("{} {BYPASS_FLAG}", current.trim())
        };
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", updated);
    }
}

fn main() {
    #[cfg(target_os = "windows")]
    ensure_webview2_proxy_bypass();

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

    let force_production = !cfg!(debug_assertions);
    if force_production {
        embedded_pg::ensure_desktop_production_env(&data_dir);
    }
    let is_production = force_production
        || std::env::var("APP_ENV")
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
        preferred_port: port,
        actual_port: Arc::new(AtomicU16::new(port)),
        data_dir,
        backup_dir,
    };

    let diagnostics_store = DiagnosticsStore::new(
        format!("{}:{}", runtime.bind_host, runtime.preferred_port),
        &runtime.data_dir,
        &install_dir,
        legacy_env_detected,
    );
    let router_bridge = EmbeddedRouterBridge::default();
    let app_handle_slot: Arc<Mutex<Option<AppHandle>>> = Arc::new(Mutex::new(None));

    let pg_handle_slot: Arc<Mutex<Option<ManagedPgHandle>>> = Arc::new(Mutex::new(None));
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let shutdown_tx_slot: Arc<Mutex<Option<oneshot::Sender<()>>>> =
        Arc::new(Mutex::new(Some(shutdown_tx)));
    let (restart_tx, restart_rx) = oneshot::channel::<()>();
    let restart_tx_slot: Arc<Mutex<Option<oneshot::Sender<()>>>> =
        Arc::new(Mutex::new(Some(restart_tx)));
    let shutdown_once = Arc::new(AtomicBool::new(false));
    let allow_exit = Arc::new(AtomicBool::new(false));
    let app_data_dir = runtime.data_dir.clone();

    let shutdown_for_restart = shutdown_once.clone();
    let tx_for_restart = shutdown_tx_slot.clone();
    let pg_for_restart = pg_handle_slot.clone();
    let data_for_restart = app_data_dir.clone();
    let allow_exit_restart = allow_exit.clone();
    std::thread::spawn(move || {
        if restart_rx.blocking_recv().is_ok() {
            allow_exit_restart.store(true, Ordering::SeqCst);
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

    let setup_app_handle_slot = app_handle_slot.clone();
    let mut server_ctx_slot = Some(EmbeddedServerContext {
        is_production,
        activation_salt,
        admin_pwd: admin_default_password,
        runtime: runtime.clone(),
        pg_handle_slot: pg_handle_slot.clone(),
        shutdown_rx,
        restart_tx_slot,
        html_printer,
        initial_db_source: db_source,
        diagnostics: diagnostics_store.clone(),
        router_bridge: router_bridge.clone(),
        app_handle_slot,
    });

    let shutdown_for_menu = shutdown_once.clone();
    let tx_for_menu = shutdown_tx_slot.clone();
    let pg_for_menu = pg_handle_slot.clone();
    let data_for_menu = app_data_dir.clone();
    let allow_exit_menu = allow_exit.clone();
    let allow_exit_window = allow_exit.clone();
    let allow_exit_run = allow_exit.clone();
    let mut print_rx_slot = Some(silent_print_rx);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_and_focus_main_window(app);
        }))
        .manage(runtime)
        .manage(diagnostics_store)
        .manage(router_bridge)
        .setup(move |app| {
            if let Ok(mut guard) = setup_app_handle_slot.lock() {
                *guard = Some(app.handle().clone());
            }
            if let Some(ctx) = server_ctx_slot.take() {
                spawn_embedded_server(ctx);
            }
            if let Some(rx) = print_rx_slot.take() {
                start_silent_print_worker(app.handle().clone(), rx);
            }
            if let Some(main_win) = app.get_webview_window("main") {
                let _ = main_win.maximize();
            }

            let tray_open = MenuItem::with_id(
                app,
                "tray_open",
                "فتح النظام — Injezly Cafe",
                true,
                None::<&str>,
            )?;
            let tray_fullscreen = MenuItem::with_id(
                app,
                "tray_fullscreen",
                "تبديل ملء الشاشة",
                true,
                None::<&str>,
            )?;
            let tray_browser =
                MenuItem::with_id(app, "tray_browser", "فتح في المتصفح", true, None::<&str>)?;
            let tray_hide = MenuItem::with_id(
                app,
                "tray_hide",
                "إخفاء إلى شريط المهام",
                true,
                None::<&str>,
            )?;
            let tray_quit =
                MenuItem::with_id(app, "tray_quit", "إغلاق النظام نهائياً", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(
                app,
                &[
                    &tray_open,
                    &tray_fullscreen,
                    &tray_browser,
                    &sep1,
                    &tray_hide,
                    &sep2,
                    &tray_quit,
                ],
            )?;

            let mut tray_builder = TrayIconBuilder::with_id("injezly-tray")
                .tooltip("Injezly Cafe — النظام يعمل في الخلفية")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "tray_open" => {
                        show_and_focus_main_window(app);
                    }
                    "tray_fullscreen" => {
                        show_and_focus_main_window(app);
                        if let Some(win) = app.get_webview_window("main") {
                            let is_fs = win.is_fullscreen().unwrap_or(false);
                            let _ = win.set_fullscreen(!is_fs);
                        }
                    }
                    "tray_browser" => {
                        let port = {
                            let rt = app.state::<DesktopRuntimeState>();
                            rt.actual_port.load(Ordering::Relaxed)
                        };
                        open_in_default_browser(&format!("http://127.0.0.1:{port}"));
                    }
                    "tray_hide" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.hide();
                        }
                    }
                    "tray_quit" => {
                        allow_exit_menu.store(true, Ordering::SeqCst);
                        if let Some(worker) = app.get_webview_window(PRINT_WORKER_LABEL) {
                            let _ = worker.destroy();
                        }
                        perform_clean_shutdown(
                            &shutdown_for_menu,
                            &tx_for_menu,
                            &pg_for_menu,
                            &data_for_menu,
                        );
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_and_focus_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            let _tray = tray_builder.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_node_info,
            get_desktop_diagnostics,
            desktop_api_request,
            list_system_printers,
            dispatch_raw_escpos_bytes
        ])
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && !allow_exit_window.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Injezly Cafe desktop application");

    app.run(move |_app_handle, event| match event {
        RunEvent::ExitRequested { api, .. } => {
            if !allow_exit_run.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            perform_clean_shutdown(
                &shutdown_once,
                &shutdown_tx_slot,
                &pg_handle_slot,
                &app_data_dir,
            );
            std::process::exit(0);
        }
        _ => {}
    });
}
