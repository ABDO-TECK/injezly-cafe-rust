use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const EMBEDDED_PG_PORT: u16 = 15432;
const CANDIDATE_PG_PORTS: &[u16] = &[15432, 15433, 15434, 15435, 25432, 25433, 35432];
const EMBEDDED_PG_USER: &str = "postgres";
const EMBEDDED_PG_PASSWORD: &str = "injezly_local";
const EMBEDDED_PG_DB: &str = "injezly_cafe";

pub struct ManagedPgHandle {
    pub bin_dir: PathBuf,
    pub data_dir: PathBuf,
    pub port: u16,
}

pub enum EmbeddedPgOutcome {
    ExternalUrl,
    Managed {
        url: String,
        handle: ManagedPgHandle,
    },
    Failed {
        code: &'static str,
        message: String,
    },
}

fn new_cmd(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

pub fn mask_database_url(url: &str) -> String {
    let trimmed = url.trim();
    let Some(scheme_pos) = trimmed.find("://") else {
        return trimmed.to_string();
    };
    let after_scheme = scheme_pos + 3;
    let Some(at_rel) = trimmed[after_scheme..].find('@') else {
        return trimmed.to_string();
    };
    let at_pos = after_scheme + at_rel;
    let user_info = &trimmed[after_scheme..at_pos];
    if let Some(colon_rel) = user_info.find(':') {
        let colon_pos = after_scheme + colon_rel;
        format!("{}:***@{}", &trimmed[..colon_pos], &trimmed[at_pos + 1..])
    } else {
        trimmed.to_string()
    }
}

pub fn append_boot_log(app_data_dir: &Path, message: &str) {
    let _ = fs::create_dir_all(app_data_dir);
    let log_path = app_data_dir.join("boot.log");
    let ts = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(f, "[{ts}] {message}");
    }
}

pub fn read_log_tail_lines(path: &Path, max_lines: usize) -> Vec<String> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            if line.len() <= 300 {
                line.to_string()
            } else {
                let mut end = 300;
                while !line.is_char_boundary(end) && end > 0 {
                    end -= 1;
                }
                format!("{}...", &line[..end])
            }
        })
        .collect();
    if lines.len() > max_lines {
        let drain_count = lines.len() - max_lines;
        lines.drain(0..drain_count);
    }
    lines
}

fn tail_file(path: &Path, max_chars: usize) -> String {
    let Ok(text) = fs::read_to_string(path) else {
        return String::new();
    };
    let trimmed = text.trim();
    if trimmed.len() <= max_chars {
        trimmed.to_string()
    } else {
        let mut idx = trimmed.len().saturating_sub(max_chars);
        while !trimmed.is_char_boundary(idx) && idx < trimmed.len() {
            idx += 1;
        }
        trimmed[idx..].to_string()
    }
}

fn candidate_pg_bin_dirs(app_data_dir: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("pgsql").join("bin"));
        }
    }
    candidates.push(app_data_dir.join("pgsql").join("bin"));
    candidates
}

pub fn locate_bundled_pg_bin(app_data_dir: &Path) -> Option<PathBuf> {
    for dir in candidate_pg_bin_dirs(app_data_dir) {
        let server_bin = dir.join(exe_name("postgres"));
        if server_bin.is_file() {
            return Some(dir);
        }
    }
    None
}

fn read_postmaster_pid_and_port(data_dir: &Path) -> Option<(u32, u16)> {
    let pid_file = data_dir.join("postmaster.pid");
    let content = fs::read_to_string(pid_file).ok()?;
    let lines: Vec<&str> = content.lines().collect();
    let pid = lines.first()?.trim().parse::<u32>().ok()?;
    let port = lines.get(3)?.trim().parse::<u16>().ok()?;
    Some((pid, port))
}

/// Probes candidate ports outside Windows Hyper-V / WinNAT excluded ranges (49152-65535)
/// via `TcpListener::bind` so excluded or occupied ports are skipped immediately.
fn pick_bindable_ports() -> Vec<u16> {
    let mut bindable = Vec::new();
    for &port in CANDIDATE_PG_PORTS {
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            bindable.push(port);
        }
    }
    if let Ok(ephemeral) = TcpListener::bind(("127.0.0.1", 0)) {
        if let Ok(addr) = ephemeral.local_addr() {
            let p = addr.port();
            if !bindable.contains(&p) {
                bindable.push(p);
            }
        }
    }
    bindable
}

fn is_pg_ready(bin_dir: &Path, port: u16) -> bool {
    let pg_isready = bin_dir.join(exe_name("pg_isready"));
    let port_str = port.to_string();
    new_cmd(&pg_isready)
        .args([
            "-h",
            "127.0.0.1",
            "-p",
            &port_str,
            "-U",
            EMBEDDED_PG_USER,
            "-q",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn generate_secret_key() -> String {
    cafe_security::tokens::generate_session_token()
}

fn is_weak_secret(val: &str) -> bool {
    let trimmed = val.trim();
    trimmed.len() < 32
        || trimmed.eq_ignore_ascii_case("CHANGE_ME_TO_LONG_RANDOM")
        || trimmed.eq_ignore_ascii_case("replace-with-64-char-random-secret-in-production")
}

/// Ensures customer desktop builds run with `APP_ENV=production` and a random
/// 64-char `CAFE_SECRET_KEY` persisted in `<app_data_dir>/.env`, upgrading legacy
/// `APP_ENV=development` files automatically without wiping `DATABASE_URL`.
pub fn ensure_desktop_production_env(app_data_dir: &Path) {
    let env_path = app_data_dir.join(".env");
    let mut updated_lines: Vec<String> = Vec::new();
    let mut has_app_env = false;
    let mut secret_key: Option<String> = None;
    let mut modified = false;

    if let Ok(existing) = fs::read_to_string(&env_path) {
        for line in existing.lines() {
            let trimmed = line.trim_start();
            if let Some(val) = trimmed.strip_prefix("APP_ENV=") {
                has_app_env = true;
                if !val.trim().eq_ignore_ascii_case("production") {
                    updated_lines.push("APP_ENV=production".to_string());
                    modified = true;
                } else {
                    updated_lines.push(line.to_string());
                }
            } else if let Some(val) = trimmed.strip_prefix("CAFE_SECRET_KEY=") {
                let v = val.trim().to_string();
                if is_weak_secret(&v) {
                    let fresh = generate_secret_key();
                    updated_lines.push(format!("CAFE_SECRET_KEY={fresh}"));
                    secret_key = Some(fresh);
                    modified = true;
                } else {
                    secret_key = Some(v);
                    updated_lines.push(line.to_string());
                }
            } else if let Some(val) = trimmed.strip_prefix("ADMIN_DEFAULT_PASSWORD=") {
                let v = val.trim();
                if v == "admin123" || v == "change-me-before-production" {
                    modified = true;
                    continue;
                }
                updated_lines.push(line.to_string());
            } else {
                updated_lines.push(line.to_string());
            }
        }
        if !has_app_env {
            updated_lines.push("APP_ENV=production".to_string());
            modified = true;
        }
        if secret_key.is_none() {
            let fresh = generate_secret_key();
            updated_lines.push(format!("CAFE_SECRET_KEY={fresh}"));
            secret_key = Some(fresh);
            modified = true;
        }
    } else {
        let fresh = generate_secret_key();
        updated_lines.push("APP_ENV=production".to_string());
        updated_lines.push(format!("CAFE_SECRET_KEY={fresh}"));
        updated_lines.push("APP_HOST=0.0.0.0".to_string());
        updated_lines.push("APP_PORT=8080".to_string());
        secret_key = Some(fresh);
        modified = true;
    }

    if modified {
        let _ = fs::create_dir_all(app_data_dir);
        let mut out = updated_lines.join("\n");
        out.push('\n');
        let _ = fs::write(&env_path, out);
    }

    let final_secret = secret_key.unwrap_or_else(generate_secret_key);
    std::env::set_var("APP_ENV", "production");
    std::env::set_var("CAFE_SECRET_KEY", final_secret);
    if let Ok(pwd) = std::env::var("ADMIN_DEFAULT_PASSWORD") {
        let p = pwd.trim();
        if p == "admin123" || p == "change-me-before-production" {
            std::env::remove_var("ADMIN_DEFAULT_PASSWORD");
        }
    }
}

fn write_managed_env_file(app_data_dir: &Path, db_url: &str) {
    let env_path = app_data_dir.join(".env");
    if let Ok(existing) = fs::read_to_string(&env_path) {
        let mut updated_lines: Vec<String> = Vec::new();
        let mut replaced = false;
        let mut has_app_env = false;
        let mut has_valid_secret = false;
        for line in existing.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("DATABASE_URL=") {
                updated_lines.push(format!("DATABASE_URL={db_url}"));
                replaced = true;
            } else if trimmed.starts_with("APP_ENV=") {
                has_app_env = true;
                if !cfg!(debug_assertions) {
                    updated_lines.push("APP_ENV=production".to_string());
                } else {
                    updated_lines.push(line.to_string());
                }
            } else if let Some(val) = trimmed.strip_prefix("CAFE_SECRET_KEY=") {
                if !is_weak_secret(val) {
                    has_valid_secret = true;
                    updated_lines.push(line.to_string());
                } else {
                    let fresh = generate_secret_key();
                    updated_lines.push(format!("CAFE_SECRET_KEY={fresh}"));
                    has_valid_secret = true;
                }
            } else {
                updated_lines.push(line.to_string());
            }
        }
        if !replaced {
            updated_lines.insert(0, format!("DATABASE_URL={db_url}"));
        }
        if !has_app_env {
            updated_lines.push(if cfg!(debug_assertions) {
                "APP_ENV=development".to_string()
            } else {
                "APP_ENV=production".to_string()
            });
        }
        if !has_valid_secret && !cfg!(debug_assertions) {
            updated_lines.push(format!("CAFE_SECRET_KEY={}", generate_secret_key()));
        }
        let mut out = updated_lines.join("\n");
        out.push('\n');
        let _ = fs::write(&env_path, out);
    } else if cfg!(debug_assertions) {
        let content = format!(
            "DATABASE_URL={db_url}\nAPP_ENV=development\nAPP_HOST=0.0.0.0\nAPP_PORT=8080\n"
        );
        let _ = fs::write(&env_path, content);
    } else {
        let secret = generate_secret_key();
        let content = format!(
            "DATABASE_URL={db_url}\nAPP_ENV=production\nCAFE_SECRET_KEY={secret}\nAPP_HOST=0.0.0.0\nAPP_PORT=8080\n"
        );
        let _ = fs::write(&env_path, content);
    }
}

/// Ensures bundled PostgreSQL 16 is initialized and running when no external `DATABASE_URL`
/// overrides it. Uses safe bindable ports outside Windows TCP exclusion ranges and pipe-free
/// `pg_ctl.exe` logging so local Administrator accounts and fresh Windows installs work reliably.
pub fn ensure_embedded_postgres(app_data_dir: &Path, db_source: &str) -> EmbeddedPgOutcome {
    append_boot_log(
        app_data_dir,
        &format!(
            "--- Booting embedded PostgreSQL (data_dir={}) ---",
            app_data_dir.display()
        ),
    );

    let configured = std::env::var("DATABASE_URL").ok();
    if let Some(ref existing) = configured {
        let trimmed = existing.trim();
        let is_managed = trimmed.starts_with("postgres://postgres:injezly_local@127.0.0.1:");
        if !trimmed.is_empty() && !is_managed {
            let masked = mask_database_url(trimmed);
            append_boot_log(
                app_data_dir,
                &format!(
                    "External DATABASE_URL detected from {db_source} ({masked}); skipping bundled PostgreSQL."
                ),
            );
            return EmbeddedPgOutcome::ExternalUrl;
        }
    }

    let bin_dir = match locate_bundled_pg_bin(app_data_dir) {
        Some(dir) => {
            append_boot_log(
                app_data_dir,
                &format!("Found PostgreSQL binaries: {}", dir.display()),
            );
            dir
        }
        None => {
            let searched: Vec<String> = candidate_pg_bin_dirs(app_data_dir)
                .into_iter()
                .map(|p| p.display().to_string())
                .collect();
            let msg = format!(
                "Bundled PostgreSQL binaries (pgsql/bin/postgres.exe) not found. Checked: {}",
                searched.join(", ")
            );
            append_boot_log(app_data_dir, &msg);
            tracing::error!("{msg}");
            return EmbeddedPgOutcome::Failed {
                code: "PG_BIN_MISSING",
                message: msg,
            };
        }
    };

    let data_dir = app_data_dir.join("pgdata");
    let log_file = app_data_dir.join("pg.log");
    let pg_ctl_log = app_data_dir.join("pg_ctl.log");
    let tmp_dir = app_data_dir.join("tmp");
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        let msg = format!(
            "Failed creating data directory {}: {err}",
            tmp_dir.display()
        );
        append_boot_log(app_data_dir, &msg);
        return EmbeddedPgOutcome::Failed {
            code: "PG_DATA_DIR_FAILED",
            message: msg,
        };
    }

    if !data_dir.join("PG_VERSION").is_file() {
        if data_dir.exists() {
            let _ = fs::remove_dir_all(&data_dir);
        }
        let pw_file = tmp_dir.join("injezly_pw.txt");
        if let Err(err) = fs::write(&pw_file, EMBEDDED_PG_PASSWORD) {
            let msg = format!("Failed writing PostgreSQL initdb password file: {err}");
            append_boot_log(app_data_dir, &msg);
            tracing::error!("{msg}");
            return EmbeddedPgOutcome::Failed {
                code: "PG_INITDB_FAILED",
                message: msg,
            };
        }

        let initdb = bin_dir.join(exe_name("initdb"));
        append_boot_log(
            app_data_dir,
            &format!("Running initdb -> {}", data_dir.display()),
        );
        let status = new_cmd(&initdb)
            .env("LC_ALL", "C")
            .env("PGCLIENTENCODING", "UTF8")
            .arg("-D")
            .arg(&data_dir)
            .args(["-U", EMBEDDED_PG_USER])
            .arg(format!("--pwfile={}", pw_file.display()))
            .args(["-E", "UTF8", "--locale=C", "-A", "scram-sha-256"])
            .output();
        let _ = fs::remove_file(&pw_file);

        match status {
            Ok(out) if out.status.success() => {
                append_boot_log(app_data_dir, "initdb completed successfully.");
                tracing::info!("initialized bundled PostgreSQL cluster at {:?}", data_dir);
            }
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let stderr = String::from_utf8_lossy(&out.stderr);
                let msg = format!(
                    "initdb failed ({}): {} {}",
                    out.status,
                    stderr.trim(),
                    stdout.trim()
                );
                append_boot_log(app_data_dir, &msg);
                tracing::error!("{msg}");
                return EmbeddedPgOutcome::Failed {
                    code: "PG_INITDB_FAILED",
                    message: msg.chars().take(420).collect(),
                };
            }
            Err(err) => {
                let msg = format!("Failed executing initdb.exe (missing MSVC runtime?): {err}");
                append_boot_log(app_data_dir, &msg);
                tracing::error!("{msg}");
                return EmbeddedPgOutcome::Failed {
                    code: "PG_INITDB_FAILED",
                    message: msg,
                };
            }
        }
    }

    let mut active_port: Option<u16> = None;
    if let Some((_, existing_port)) = read_postmaster_pid_and_port(&data_dir) {
        if is_pg_ready(&bin_dir, existing_port) {
            append_boot_log(
                app_data_dir,
                &format!("PostgreSQL already running on port {existing_port}."),
            );
            active_port = Some(existing_port);
        }
    }

    if active_port.is_none() {
        let candidate_ports = pick_bindable_ports();
        if candidate_ports.is_empty() {
            let msg =
                "No bindable TCP loopback port found on 127.0.0.1 for PostgreSQL.".to_string();
            append_boot_log(app_data_dir, &msg);
            tracing::error!("{msg}");
            return EmbeddedPgOutcome::Failed {
                code: "PG_NO_PORT",
                message: msg,
            };
        }

        let pg_ctl = bin_dir.join(exe_name("pg_ctl"));
        let mut last_error = String::new();

        for port in candidate_ports.into_iter().take(3) {
            let opts = format!("-h 127.0.0.1 -p {port}");
            append_boot_log(
                app_data_dir,
                &format!("Starting PostgreSQL via pg_ctl.exe on 127.0.0.1:{port}..."),
            );

            let mut cmd = new_cmd(&pg_ctl);
            cmd.env("LC_ALL", "C")
                .arg("-D")
                .arg(&data_dir)
                .arg("-l")
                .arg(&log_file)
                .args(["-o", &opts, "-w", "-t", "25", "start"]);

            if let Ok(ctl_out) = File::create(&pg_ctl_log) {
                if let Ok(ctl_err) = ctl_out.try_clone() {
                    cmd.stdout(Stdio::from(ctl_out))
                        .stderr(Stdio::from(ctl_err));
                } else {
                    cmd.stdout(Stdio::from(ctl_out)).stderr(Stdio::null());
                }
            } else {
                cmd.stdout(Stdio::null()).stderr(Stdio::null());
            }

            match cmd.status() {
                Ok(exit_status) if exit_status.success() => {
                    let mut ready = false;
                    for _ in 0..10 {
                        if is_pg_ready(&bin_dir, port) {
                            ready = true;
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    if ready {
                        append_boot_log(
                            app_data_dir,
                            &format!("PostgreSQL is accepting connections on port {port}."),
                        );
                        active_port = Some(port);
                        break;
                    }
                    let pg_tail = tail_file(&log_file, 400);
                    last_error = format!(
                        "Bundled PostgreSQL did not accept connections on port {port}: {pg_tail}"
                    );
                    append_boot_log(app_data_dir, &last_error);
                }
                Ok(exit_status) => {
                    let ctl_tail = tail_file(&pg_ctl_log, 220);
                    let pg_tail = tail_file(&log_file, 400);
                    last_error =
                        format!("pg_ctl start failed ({exit_status}): {ctl_tail} {pg_tail}");
                    append_boot_log(app_data_dir, &last_error);
                }
                Err(err) => {
                    last_error = format!(
                        "Failed invoking pg_ctl.exe (install VC++ Redistributable?): {err}"
                    );
                    append_boot_log(app_data_dir, &last_error);
                    break;
                }
            }
        }

        if active_port.is_none() {
            tracing::error!("{last_error}");
            return EmbeddedPgOutcome::Failed {
                code: "PG_START_FAILED",
                message: last_error.chars().take(420).collect(),
            };
        }
    }

    let port = active_port.unwrap_or(EMBEDDED_PG_PORT);
    let port_str = port.to_string();
    let psql = bin_dir.join(exe_name("psql"));
    let db_check = new_cmd(&psql)
        .env("PGPASSWORD", EMBEDDED_PG_PASSWORD)
        .env("PGCLIENTENCODING", "UTF8")
        .args([
            "-h",
            "127.0.0.1",
            "-p",
            &port_str,
            "-U",
            EMBEDDED_PG_USER,
            "-d",
            "postgres",
            "-tAc",
            &format!("SELECT 1 FROM pg_database WHERE datname='{EMBEDDED_PG_DB}'"),
        ])
        .output();

    let exists = db_check
        .as_ref()
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "1")
        .unwrap_or(false);

    if !exists {
        let createdb = bin_dir.join(exe_name("createdb"));
        append_boot_log(
            app_data_dir,
            &format!("Creating database '{EMBEDDED_PG_DB}' on port {port}..."),
        );
        match new_cmd(&createdb)
            .env("PGPASSWORD", EMBEDDED_PG_PASSWORD)
            .env("PGCLIENTENCODING", "UTF8")
            .args([
                "-h",
                "127.0.0.1",
                "-p",
                &port_str,
                "-U",
                EMBEDDED_PG_USER,
                EMBEDDED_PG_DB,
            ])
            .output()
        {
            Ok(out) if out.status.success() => {
                append_boot_log(app_data_dir, "Database created successfully.");
                tracing::info!("created database '{EMBEDDED_PG_DB}' on bundled PostgreSQL");
            }
            Ok(out) => {
                let err_txt = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let msg = format!("createdb failed ({}): {err_txt}", out.status);
                append_boot_log(app_data_dir, &msg);
                tracing::error!("{msg}");
                return EmbeddedPgOutcome::Failed {
                    code: "PG_CREATEDB_FAILED",
                    message: msg.chars().take(420).collect(),
                };
            }
            Err(err) => {
                let msg = format!("Failed invoking createdb.exe: {err}");
                append_boot_log(app_data_dir, &msg);
                tracing::error!("{msg}");
                return EmbeddedPgOutcome::Failed {
                    code: "PG_CREATEDB_FAILED",
                    message: msg,
                };
            }
        }
    }

    let db_url = format!(
        "postgres://{EMBEDDED_PG_USER}:{EMBEDDED_PG_PASSWORD}@127.0.0.1:{port}/{EMBEDDED_PG_DB}"
    );
    write_managed_env_file(app_data_dir, &db_url);
    append_boot_log(
        app_data_dir,
        &format!("Embedded PostgreSQL bootstrap succeeded on 127.0.0.1:{port}."),
    );

    EmbeddedPgOutcome::Managed {
        url: db_url,
        handle: ManagedPgHandle {
            bin_dir,
            data_dir,
            port,
        },
    }
}

fn force_kill_pid_if_needed(data_dir: &Path, known_pid: Option<u32>) {
    #[cfg(windows)]
    {
        if !data_dir.join("postmaster.pid").is_file() {
            return;
        }
        let pid = read_postmaster_pid_and_port(data_dir)
            .map(|(p, _)| p)
            .or(known_pid);
        if let Some(pid) = pid {
            let mut cmd = Command::new("taskkill.exe");
            cmd.creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .args(["/F", "/T", "/PID", &pid.to_string()]);
            let _ = cmd.status();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (data_dir, known_pid);
    }
}

pub fn stop_embedded_postgres(handle: &mut ManagedPgHandle) {
    let pg_ctl = handle.bin_dir.join(exe_name("pg_ctl"));
    let known_pid = read_postmaster_pid_and_port(&handle.data_dir).map(|(p, _)| p);
    if pg_ctl.is_file() && handle.data_dir.join("postmaster.pid").is_file() {
        tracing::info!("stopping bundled PostgreSQL on port {}", handle.port);
        let _ = new_cmd(&pg_ctl)
            .arg("-D")
            .arg(&handle.data_dir)
            .args(["-m", "fast", "-w", "-t", "10", "stop"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    force_kill_pid_if_needed(&handle.data_dir, known_pid);
}

pub fn stop_embedded_postgres_by_dir(app_data_dir: &Path) {
    let data_dir = app_data_dir.join("pgdata");
    if !data_dir.join("postmaster.pid").is_file() {
        return;
    }
    let known_pid = read_postmaster_pid_and_port(&data_dir).map(|(p, _)| p);
    if let Some(bin_dir) = locate_bundled_pg_bin(app_data_dir) {
        let pg_ctl = bin_dir.join(exe_name("pg_ctl"));
        if pg_ctl.is_file() {
            let _ = new_cmd(&pg_ctl)
                .arg("-D")
                .arg(&data_dir)
                .args(["-m", "fast", "-w", "-t", "10", "stop"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    force_kill_pid_if_needed(&data_dir, known_pid);
}
