use chrono::Utc;
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone, Serialize)]
pub struct DesktopDiagnostics {
    pub version: &'static str,
    pub stage: String,
    pub server_listening: bool,
    pub bind_address: String,
    pub actual_port: u16,
    pub bind_error: Option<String>,
    pub ipc_bridge_ready: bool,
    pub self_probe_ok: Option<bool>,
    pub self_probe_detail: Option<String>,
    pub windows_proxy: Option<String>,
    pub database_mode: String,
    pub database_source: String,
    pub database_url_masked: Option<String>,
    pub database_connected: bool,
    pub database_error: Option<String>,
    pub error_code: Option<String>,
    pub summary_ar: Option<String>,
    pub summary_en: Option<String>,
    pub suggested_fix_ar: Option<String>,
    pub suggested_fix_en: Option<String>,
    pub data_dir: String,
    pub install_dir: String,
    pub boot_log_path: String,
    pub boot_log_tail: Vec<String>,
    pub pg_log_tail: Vec<String>,
    pub legacy_env_detected: Option<String>,
    pub updated_at: String,
}

#[derive(Clone)]
pub struct DiagnosticsStore(Arc<Mutex<DesktopDiagnostics>>);

impl DiagnosticsStore {
    pub fn new(
        bind_address: String,
        data_dir: &Path,
        install_dir: &Path,
        legacy_env_detected: Option<String>,
    ) -> Self {
        let boot_log_path = data_dir.join("boot.log");
        let snapshot = DesktopDiagnostics {
            version: env!("CARGO_PKG_VERSION"),
            stage: "initializing".to_string(),
            server_listening: false,
            bind_address,
            actual_port: 0,
            bind_error: None,
            ipc_bridge_ready: false,
            self_probe_ok: None,
            self_probe_detail: None,
            windows_proxy: detect_windows_proxy(),
            database_mode: "unknown".to_string(),
            database_source: "pending".to_string(),
            database_url_masked: None,
            database_connected: false,
            database_error: None,
            error_code: None,
            summary_ar: None,
            summary_en: None,
            suggested_fix_ar: None,
            suggested_fix_en: None,
            data_dir: data_dir.display().to_string(),
            install_dir: install_dir.display().to_string(),
            boot_log_path: boot_log_path.display().to_string(),
            boot_log_tail: Vec::new(),
            pg_log_tail: Vec::new(),
            legacy_env_detected,
            updated_at: Utc::now().to_rfc3339(),
        };
        Self(Arc::new(Mutex::new(snapshot)))
    }

    pub fn set_stage(&self, stage: &str) {
        if let Ok(mut guard) = self.0.lock() {
            guard.stage = stage.to_string();
            guard.updated_at = Utc::now().to_rfc3339();
        }
    }

    pub fn set_database_source(&self, mode: &str, source: String, url_masked: Option<String>) {
        if let Ok(mut guard) = self.0.lock() {
            guard.database_mode = mode.to_string();
            guard.database_source = source;
            guard.database_url_masked = url_masked;
            guard.updated_at = Utc::now().to_rfc3339();
        }
    }

    pub fn set_database_connected(&self, url_masked: Option<String>) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(masked) = url_masked {
                guard.database_url_masked = Some(masked);
            }
            guard.database_connected = true;
            guard.database_error = None;
            guard.error_code = None;
            guard.summary_ar = None;
            guard.summary_en = None;
            guard.suggested_fix_ar = None;
            guard.suggested_fix_en = None;
            guard.updated_at = Utc::now().to_rfc3339();
        }
    }

    pub fn set_database_failure(&self, code: &str, raw_error: String, is_external: bool) {
        if let Ok(mut guard) = self.0.lock() {
            guard.database_connected = false;
            guard.database_error = Some(raw_error);
            guard.error_code = Some(code.to_string());
            if is_external {
                guard.database_mode = "external".to_string();
            } else if guard.database_mode == "unknown" {
                guard.database_mode = "embedded".to_string();
            }
            let (sum_ar, sum_en, fix_ar, fix_en) = classify_db_diagnosis(
                code,
                &guard.database_source,
                guard.database_url_masked.as_deref(),
            );
            guard.summary_ar = Some(sum_ar);
            guard.summary_en = Some(sum_en);
            guard.suggested_fix_ar = Some(fix_ar);
            guard.suggested_fix_en = Some(fix_en);
            guard.updated_at = Utc::now().to_rfc3339();
        }
    }

    pub fn set_ipc_bridge_ready(&self, ready: bool) {
        if let Ok(mut guard) = self.0.lock() {
            guard.ipc_bridge_ready = ready;
            if ready && guard.stage == "initializing" {
                guard.stage = "ipc_ready".to_string();
            }
            guard.updated_at = Utc::now().to_rfc3339();
        }
    }

    pub fn set_self_probe(&self, ok: bool, detail: Option<String>) {
        if let Ok(mut guard) = self.0.lock() {
            guard.self_probe_ok = Some(ok);
            guard.self_probe_detail = detail;
            guard.updated_at = Utc::now().to_rfc3339();
        }
    }

    pub fn set_server_listening_at(&self, bind_address: String, actual_port: u16) {
        if let Ok(mut guard) = self.0.lock() {
            guard.server_listening = true;
            guard.bind_address = bind_address;
            guard.actual_port = actual_port;
            guard.bind_error = None;
            guard.stage = if guard.database_connected {
                "ready".to_string()
            } else {
                "db_error".to_string()
            };
            guard.updated_at = Utc::now().to_rfc3339();
        }
    }

    pub fn set_bind_failure(&self, err: &std::io::Error) {
        if let Ok(mut guard) = self.0.lock() {
            guard.server_listening = false;
            guard.stage = "error".to_string();
            guard.bind_error = Some(err.to_string());
            if err.kind() == std::io::ErrorKind::AddrInUse {
                guard.error_code = Some("PORT_IN_USE".to_string());
                guard.summary_ar = Some(format!(
                    "المنفذ {} مستخدم حالياً من عملية أخرى (مثل نسخة قديمة من التطبيق أو cafe-server.exe).",
                    guard.bind_address
                ));
                guard.summary_en = Some(format!(
                    "Port {} is already in use by another process (e.g. a lingering InjezlyCafe.exe or cafe-server.exe).",
                    guard.bind_address
                ));
                guard.suggested_fix_ar = Some(
                    "أغلق أي نافذة أو عملية قديمة للنظام من إدارة المهام ثم أعد التشغيل، أو غيّر APP_PORT في ملف .env."
                        .to_string(),
                );
                guard.suggested_fix_en = Some(
                    "Terminate any lingering InjezlyCafe.exe / cafe-server.exe processes from Task Manager and relaunch, or set a different APP_PORT in .env."
                        .to_string(),
                );
            } else {
                guard.error_code = Some("SERVER_BIND_FAILED".to_string());
                guard.summary_ar = Some(format!(
                    "فشل فتح خادم Rust المحلي على العنوان {} ({err}).",
                    guard.bind_address
                ));
                guard.summary_en = Some(format!(
                    "Failed to bind local Rust HTTP server on {} ({err}).",
                    guard.bind_address
                ));
                guard.suggested_fix_ar = Some(
                    "تحقق من إعدادات الشبكة أو جدار حماية ويندوز أو قيمة APP_HOST / APP_PORT ثم أعد تشغيل التطبيق."
                        .to_string(),
                );
                guard.suggested_fix_en = Some(
                    "Check Windows Firewall, network permissions, or APP_HOST / APP_PORT configuration and relaunch."
                        .to_string(),
                );
            }
            guard.updated_at = Utc::now().to_rfc3339();
        }
    }

    pub fn snapshot_with_logs(&self) -> DesktopDiagnostics {
        let mut snap = match self.0.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        let data_path = Path::new(&snap.data_dir);
        snap.boot_log_tail =
            crate::embedded_pg::read_log_tail_lines(&data_path.join("boot.log"), 30);
        snap.pg_log_tail = crate::embedded_pg::read_log_tail_lines(&data_path.join("pg.log"), 20);
        snap
    }
}

#[cfg(target_os = "windows")]
fn detect_windows_proxy() -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
    let enable_out = std::process::Command::new("reg")
        .args(["query", key, "/v", "ProxyEnable"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let enable_text = String::from_utf8_lossy(&enable_out.stdout);
    if !enable_text.contains("0x1") {
        return None;
    }
    let server = std::process::Command::new("reg")
        .args(["query", key, "/v", "ProxyServer"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .and_then(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .find(|line| line.contains("ProxyServer"))
                .and_then(|line| line.split_whitespace().last())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "enabled".to_string());
    Some(format!("enabled ({server})"))
}

#[cfg(not(target_os = "windows"))]
fn detect_windows_proxy() -> Option<String> {
    None
}

pub fn classify_db_diagnosis(
    code: &str,
    source: &str,
    url_masked: Option<&str>,
) -> (String, String, String, String) {
    let url_hint = url_masked.unwrap_or("DATABASE_URL");
    match code {
        "EXTERNAL_DB_UNREACHABLE" => (
            format!("تم تجاوز PostgreSQL المدمج لأن متغيراً خارجياً ({source}) يوجّه النظام إلى {url_hint} ولكنه غير متاح."),
            format!("Bundled PostgreSQL was skipped because {source} points to {url_hint}, which is unreachable."),
            "إذا كنت تستخدم قاعدة البيانات المدمجة احذف DATABASE_URL من ملف .env أو متغيرات البيئة، أو شغّل خادم PostgreSQL الخارجي.".to_string(),
            "To use bundled PostgreSQL, remove DATABASE_URL from .env / environment variables, or ensure the external PostgreSQL service is running.".to_string(),
        ),
        "PG_BIN_MISSING" => (
            "لم يتم العثور على ملفات خادم PostgreSQL المدمجة (pgsql/bin/postgres.exe).".to_string(),
            "Bundled PostgreSQL binaries (pgsql/bin/postgres.exe) were not found.".to_string(),
            "أعد تثبيت النظام عبر ملف Setup.exe الكامل لاستعادة مجلد pgsql.".to_string(),
            "Reinstall using the full Setup.exe installer to restore the pgsql directory.".to_string(),
        ),
        "PG_DATA_DIR_FAILED" => (
            "تعذر إنشاء مجلد بيانات قاعدة البيانات المحلية بسبب الصلاحيات أو القرص.".to_string(),
            "Failed to create the local PostgreSQL data directory due to filesystem permissions or path error.".to_string(),
            "شغّل التطبيق كمسؤول أو تأكد من صلاحية الكتابة في C:\\ProgramData\\InjezlyCafe.".to_string(),
            "Ensure write permissions on C:\\ProgramData\\InjezlyCafe or run as Administrator.".to_string(),
        ),
        "PG_INITDB_FAILED" => (
            "فشلت تهيئة قاعدة البيانات المدمجة (initdb.exe).".to_string(),
            "Bundled PostgreSQL cluster initialization (initdb.exe) failed.".to_string(),
            "تحقق من تثبيت حزمة Visual C++ Redistributable (x64) وراجع سجل boot.log / pg.log أدناه ثم أعد التشغيل.".to_string(),
            "Ensure Visual C++ Redistributable (x64) is installed and review boot.log / pg.log below.".to_string(),
        ),
        "PG_NO_PORT" => (
            "لا توجد منافذ محلية متاحة على 127.0.0.1 لتشغيل قاعدة البيانات المدمجة.".to_string(),
            "No loopback TCP port is available on 127.0.0.1 for bundled PostgreSQL.".to_string(),
            "أغلق البرامج التي تحجز المنافذ (15432-35432) أو أعد تشغيل الجهاز.".to_string(),
            "Free loopback ports (15432-35432) or reboot Windows and try again.".to_string(),
        ),
        "PG_START_FAILED" => (
            "تعذر بدء تشغيل خادم PostgreSQL المدمج (pg_ctl.exe).".to_string(),
            "Failed to start bundled PostgreSQL via pg_ctl.exe.".to_string(),
            "راجع سجل pg.log أدناه للتحقق من السبب (قد يكون قفل postmaster.pid عالقاً أو منفذ محجوز أو نقص VC++ Runtime).".to_string(),
            "Inspect pg.log below for details (stale postmaster.pid lock, port conflict, or missing VC++ Runtime).".to_string(),
        ),
        "PG_CREATEDB_FAILED" => (
            "تعذر إنشاء قاعدة البيانات injezly_cafe داخل PostgreSQL المدمج.".to_string(),
            "Failed to create database 'injezly_cafe' inside bundled PostgreSQL.".to_string(),
            "راجع سجل boot.log وpg.log أدناه وتأكد من صلاحية القرص والذاكرة.".to_string(),
            "Check boot.log and pg.log below and verify disk space and permissions.".to_string(),
        ),
        "DB_MIGRATION_FAILED" => (
            "تم الاتصال بقاعدة البيانات لكن تنفيذ التحديثات التلقائية للجداول (Migrations) فشل.".to_string(),
            "Connected to PostgreSQL, but schema migrations failed.".to_string(),
            "راجع تفاصيل الخطأ وسجل boot.log أدناه؛ قد توجد قاعدة بيانات أقدم غير متوافقة.".to_string(),
            "Review the exact migration error and boot.log below; the database schema may be out of sync.".to_string(),
        ),
        "DB_UNCONFIGURED" => (
            "لم يتم ضبط DATABASE_URL كما تعذر تشغيل قاعدة البيانات المدمجة.".to_string(),
            "DATABASE_URL is not configured and bundled PostgreSQL could not start.".to_string(),
            "تأكد من وجود مجلد pgsql أو أضف DATABASE_URL صالح في .env.".to_string(),
            "Ensure the bundled pgsql folder is present or configure a valid DATABASE_URL in .env.".to_string(),
        ),
        _ => (
            format!("تعذر الاتصال بقاعدة بيانات PostgreSQL ({source}: {url_hint})."),
            format!("Unable to connect to PostgreSQL ({source}: {url_hint})."),
            "راجع تفاصيل خطأ PostgreSQL وسجلات التشغيل أدناه ثم أعد المحاولة.".to_string(),
            "Inspect the PostgreSQL error details and logs below, then retry.".to_string(),
        ),
    }
}
