use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const EMBEDDED_PG_PORT: u16 = 54329;
const EMBEDDED_PG_USER: &str = "postgres";
const EMBEDDED_PG_PASSWORD: &str = "injezly_local";
const EMBEDDED_PG_DB: &str = "injezly_cafe";

#[derive(Clone)]
pub struct ManagedPgHandle {
    pub bin_dir: PathBuf,
    pub data_dir: PathBuf,
    pub port: u16,
}

fn new_cmd(program: &Path) -> Command {
    let mut cmd = Command::new(program);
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

pub fn locate_bundled_pg_bin(app_data_dir: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("pgsql").join("bin"));
        }
    }
    candidates.push(app_data_dir.join("pgsql").join("bin"));

    for dir in candidates {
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
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Ensures bundled PostgreSQL 16 is initialized and running when no external `DATABASE_URL`
/// overrides it. Returns `(database_url, ManagedPgHandle)` when managed locally.
pub fn ensure_embedded_postgres(app_data_dir: &Path) -> Option<(String, ManagedPgHandle)> {
    let configured = std::env::var("DATABASE_URL").ok();
    if let Some(ref existing) = configured {
        let trimmed = existing.trim();
        if !trimmed.is_empty() && !trimmed.contains(&format!(":{EMBEDDED_PG_PORT}/")) {
            return None;
        }
    }

    let bin_dir = locate_bundled_pg_bin(app_data_dir)?;
    let data_dir = app_data_dir.join("pgdata");
    let log_file = app_data_dir.join("pg.log");
    let tmp_dir = app_data_dir.join("tmp");
    let _ = std::fs::create_dir_all(&tmp_dir);

    if !data_dir.join("PG_VERSION").is_file() {
        let _ = std::fs::create_dir_all(&data_dir);
        let pw_file = tmp_dir.join("injezly_pw.txt");
        if let Err(err) = std::fs::write(&pw_file, EMBEDDED_PG_PASSWORD) {
            tracing::error!("failed writing temporary PostgreSQL initdb password file: {err}");
            return None;
        }

        let initdb = bin_dir.join(exe_name("initdb"));
        let status = new_cmd(&initdb)
            .arg("-D")
            .arg(&data_dir)
            .args(["-U", EMBEDDED_PG_USER])
            .arg(format!("--pwfile={}", pw_file.display()))
            .args(["-E", "UTF8", "--locale=C", "-A", "scram-sha-256"])
            .output();
        let _ = std::fs::remove_file(&pw_file);

        match status {
            Ok(out) if out.status.success() => {
                tracing::info!("initialized bundled PostgreSQL cluster at {:?}", data_dir);
            }
            Ok(out) => {
                tracing::error!(
                    "initdb failed: stdout={} stderr={}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                return None;
            }
            Err(err) => {
                tracing::error!("failed executing initdb: {err}");
                return None;
            }
        }
    }

    if !is_pg_ready(&bin_dir) {
        let pg_ctl = bin_dir.join(exe_name("pg_ctl"));
        let opts = format!("-h 127.0.0.1 -p {EMBEDDED_PG_PORT}");
        let start_out = new_cmd(&pg_ctl)
            .arg("-D")
            .arg(&data_dir)
            .arg("-l")
            .arg(&log_file)
            .args(["-o", &opts, "start"])
            .output();

        match start_out {
            Ok(out) if out.status.success() => {}
            Ok(out) => {
                tracing::error!(
                    "pg_ctl start failed: stdout={} stderr={}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                return None;
            }
            Err(err) => {
                tracing::error!("failed invoking pg_ctl: {err}");
                return None;
            }
        }

        let mut ready = false;
        for _ in 0..30 {
            if is_pg_ready(&bin_dir) {
                ready = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if !ready {
            tracing::error!("bundled PostgreSQL did not become ready on port {EMBEDDED_PG_PORT}");
            return None;
        }
    }

    let port_str = EMBEDDED_PG_PORT.to_string();
    let psql = bin_dir.join(exe_name("psql"));
    let db_check = new_cmd(&psql)
        .env("PGPASSWORD", EMBEDDED_PG_PASSWORD)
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
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "1")
        .unwrap_or(false);

    if !exists {
        let createdb = bin_dir.join(exe_name("createdb"));
        match new_cmd(&createdb)
            .env("PGPASSWORD", EMBEDDED_PG_PASSWORD)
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
                tracing::info!("created database '{EMBEDDED_PG_DB}' on bundled PostgreSQL");
            }
            Ok(out) => {
                tracing::error!(
                    "createdb failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
                return None;
            }
            Err(err) => {
                tracing::error!("failed invoking createdb: {err}");
                return None;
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
        let _ = std::fs::write(&env_path, content);
    }

    Some((
        db_url,
        ManagedPgHandle {
            bin_dir,
            data_dir,
            port: EMBEDDED_PG_PORT,
        },
    ))
}

pub fn stop_embedded_postgres(handle: &ManagedPgHandle) {
    let pg_ctl = handle.bin_dir.join(exe_name("pg_ctl"));
    if !pg_ctl.is_file() {
        return;
    }
    tracing::info!("stopping bundled PostgreSQL on port {}", handle.port);
    let _ = new_cmd(&pg_ctl)
        .arg("-D")
        .arg(&handle.data_dir)
        .args(["-m", "fast", "stop"])
        .output();
}
