use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const EMBEDDED_PG_PORT: u16 = 54329;
const EMBEDDED_PG_USER: &str = "postgres";
const EMBEDDED_PG_PASSWORD: &str = "injezly_local";
const EMBEDDED_PG_DB: &str = "injezly_cafe";

pub struct ManagedPgHandle {
    pub bin_dir: PathBuf,
    pub data_dir: PathBuf,
    pub port: u16,
    pub child: Option<Child>,
}

pub enum EmbeddedPgOutcome {
    ExternalUrl,
    Managed {
        url: String,
        handle: ManagedPgHandle,
    },
    Failed(String),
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

pub fn append_boot_log(app_data_dir: &Path, message: &str) {
    let _ = fs::create_dir_all(app_data_dir);
    let log_path = app_data_dir.join("boot.log");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(f, "{message}");
    }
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

fn is_pg_ready(bin_dir: &Path) -> bool {
    let pg_isready = bin_dir.join(exe_name("pg_isready"));
    let port_str = EMBEDDED_PG_PORT.to_string();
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

/// Ensures bundled PostgreSQL 16 is initialized and running when no external `DATABASE_URL`
/// overrides it. Persists bootstrap diagnostics to `<app_data_dir>/boot.log`.
pub fn ensure_embedded_postgres(app_data_dir: &Path) -> EmbeddedPgOutcome {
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
        if !trimmed.is_empty() && !trimmed.contains(&format!(":{EMBEDDED_PG_PORT}/")) {
            append_boot_log(
                app_data_dir,
                "External DATABASE_URL detected; skipping bundled PostgreSQL.",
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
            return EmbeddedPgOutcome::Failed(msg);
        }
    };

    let data_dir = app_data_dir.join("pgdata");
    let log_file = app_data_dir.join("pg.log");
    let tmp_dir = app_data_dir.join("tmp");
    if let Err(err) = fs::create_dir_all(&tmp_dir) {
        let msg = format!(
            "Failed creating data directory {}: {err}",
            tmp_dir.display()
        );
        append_boot_log(app_data_dir, &msg);
        return EmbeddedPgOutcome::Failed(msg);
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
            return EmbeddedPgOutcome::Failed(msg);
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
                return EmbeddedPgOutcome::Failed(msg.chars().take(420).collect());
            }
            Err(err) => {
                let msg = format!("Failed executing initdb.exe (missing MSVC runtime?): {err}");
                append_boot_log(app_data_dir, &msg);
                tracing::error!("{msg}");
                return EmbeddedPgOutcome::Failed(msg);
            }
        }
    }

    let mut child_handle: Option<Child> = None;

    if !is_pg_ready(&bin_dir) {
        let postgres_bin = bin_dir.join(exe_name("postgres"));
        let port_str = EMBEDDED_PG_PORT.to_string();
        append_boot_log(
            app_data_dir,
            &format!("Starting postgres.exe directly on 127.0.0.1:{EMBEDDED_PG_PORT}..."),
        );

        let mut cmd = new_cmd(&postgres_bin);
        cmd.env("LC_ALL", "C")
            .arg("-D")
            .arg(&data_dir)
            .args(["-h", "127.0.0.1", "-p", &port_str]);

        if let Ok(log_out) = OpenOptions::new().create(true).append(true).open(&log_file) {
            if let Ok(log_err) = log_out.try_clone() {
                cmd.stdout(Stdio::from(log_out))
                    .stderr(Stdio::from(log_err));
            } else {
                cmd.stdout(Stdio::from(log_out)).stderr(Stdio::null());
            }
        } else {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }

        let mut spawned = match cmd.spawn() {
            Ok(child) => child,
            Err(err) => {
                let msg =
                    format!("Failed spawning postgres.exe (install VC++ Redistributable?): {err}");
                append_boot_log(app_data_dir, &msg);
                tracing::error!("{msg}");
                return EmbeddedPgOutcome::Failed(msg);
            }
        };

        let mut ready = false;
        for _ in 0..40 {
            if is_pg_ready(&bin_dir) {
                ready = true;
                break;
            }
            if let Ok(Some(exit_status)) = spawned.try_wait() {
                std::thread::sleep(Duration::from_millis(80));
                let log_tail = tail_file(&log_file, 400);
                let msg = format!("postgres.exe exited prematurely ({exit_status}): {log_tail}");
                append_boot_log(app_data_dir, &msg);
                tracing::error!("{msg}");
                return EmbeddedPgOutcome::Failed(msg.chars().take(420).collect());
            }
            std::thread::sleep(Duration::from_millis(500));
        }

        if !ready {
            let log_tail = tail_file(&log_file, 400);
            let _ = spawned.kill();
            let _ = spawned.wait();
            let msg = format!(
                "Bundled PostgreSQL timed out waiting for port {EMBEDDED_PG_PORT}. {log_tail}"
            );
            append_boot_log(app_data_dir, &msg);
            tracing::error!("{msg}");
            return EmbeddedPgOutcome::Failed(msg.chars().take(420).collect());
        }

        child_handle = Some(spawned);
        append_boot_log(app_data_dir, "postgres.exe is accepting connections.");
    } else {
        append_boot_log(
            app_data_dir,
            &format!("PostgreSQL already running on port {EMBEDDED_PG_PORT}."),
        );
    }

    let port_str = EMBEDDED_PG_PORT.to_string();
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
            &format!("Creating database '{EMBEDDED_PG_DB}'..."),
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
                return EmbeddedPgOutcome::Failed(msg.chars().take(420).collect());
            }
            Err(err) => {
                let msg = format!("Failed invoking createdb.exe: {err}");
                append_boot_log(app_data_dir, &msg);
                tracing::error!("{msg}");
                return EmbeddedPgOutcome::Failed(msg);
            }
        }
    }

    let db_url = format!(
        "postgres://{EMBEDDED_PG_USER}:{EMBEDDED_PG_PASSWORD}@127.0.0.1:{EMBEDDED_PG_PORT}/{EMBEDDED_PG_DB}"
    );

    let env_path = app_data_dir.join(".env");
    if !env_path.is_file() {
        let content = format!(
            "DATABASE_URL={db_url}\nAPP_ENV=development\nAPP_HOST=0.0.0.0\nAPP_PORT=8080\n"
        );
        let _ = fs::write(&env_path, content);
    }

    append_boot_log(app_data_dir, "Embedded PostgreSQL bootstrap succeeded.");

    EmbeddedPgOutcome::Managed {
        url: db_url,
        handle: ManagedPgHandle {
            bin_dir,
            data_dir,
            port: EMBEDDED_PG_PORT,
            child: child_handle,
        },
    }
}

pub fn stop_embedded_postgres(handle: &mut ManagedPgHandle) {
    let pg_ctl = handle.bin_dir.join(exe_name("pg_ctl"));
    if pg_ctl.is_file() {
        tracing::info!("stopping bundled PostgreSQL on port {}", handle.port);
        let _ = new_cmd(&pg_ctl)
            .arg("-D")
            .arg(&handle.data_dir)
            .args(["-m", "fast", "stop"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    if let Some(ref mut child) = handle.child {
        if let Ok(None) = child.try_wait() {
            std::thread::sleep(Duration::from_millis(300));
            if let Ok(None) = child.try_wait() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}
