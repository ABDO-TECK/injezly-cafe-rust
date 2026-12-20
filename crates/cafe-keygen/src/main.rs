use axum::{
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use cafe_security::license::{
    generate_ed25519_keypair, normalize_machine_code, parse_key_hex, sign_license_payload,
    utc_to_day_index, LicenseFileEnvelope, LicensePlan,
};
use chrono::Utc;
use ed25519_dalek::SigningKey;
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

const UI_HTML: &str = include_str!("ui.html");

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LedgerEntry {
    key_id: u32,
    machine_code: String,
    plan_code: String,
    plan_label_ar: String,
    duration_days: u16,
    issued_at: String,
    customer_name: String,
    phone: String,
    notes: String,
    serial_key: String,
}

#[derive(Clone)]
struct KeygenState {
    key_path: PathBuf,
    pub_path: PathBuf,
    ledger_path: PathBuf,
    lock: Arc<Mutex<()>>,
}

fn load_private_key(path: &Path) -> Result<[u8; 32], String> {
    let raw =
        std::fs::read_to_string(path).map_err(|e| format!("تعذر قراءة المفتاح الخاص: {e}"))?;
    parse_key_hex(&raw).map_err(|e| format!("المفتاح الخاص غير صالح: {e}"))
}

fn public_key_hex_from_private(sk: &[u8; 32]) -> String {
    let signing = SigningKey::from_bytes(sk);
    hex::encode(signing.verifying_key().to_bytes())
}

fn load_ledger(path: &Path) -> Vec<LedgerEntry> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<LedgerEntry>>(&s).ok())
        .unwrap_or_default()
}

fn append_ledger(path: &Path, entry: LedgerEntry) -> Result<(), String> {
    let mut rows = load_ledger(path);
    rows.push(entry);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?;
    std::fs::write(path, body).map_err(|e| e.to_string())
}

fn random_key_id() -> u32 {
    let mut id = OsRng.next_u32();
    if id == 0 {
        id = 1;
    }
    id
}

fn init_keys_to_disk(key_path: &Path, pub_path: &Path) -> Result<String, String> {
    if key_path.exists() {
        return Err(
            "ملف المفتاح الخاص موجود بالفعل — لن يتم استبداله لحماية تراخيص عملائك.".to_string(),
        );
    }
    if let Some(parent) = key_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let (sk, pk) = generate_ed25519_keypair();
    let sk_hex = hex::encode(sk);
    let pk_hex = hex::encode(pk);
    std::fs::write(key_path, &sk_hex).map_err(|e| e.to_string())?;
    std::fs::write(pub_path, &pk_hex).map_err(|e| e.to_string())?;
    Ok(pk_hex)
}

fn resolve_plan(plan_str: &str, custom_days: Option<u16>) -> Result<(LicensePlan, u16), String> {
    let plan = LicensePlan::from_code(plan_str)
        .filter(|p| *p != LicensePlan::Trial14d && *p != LicensePlan::ClockUnlockOnce)
        .ok_or_else(|| {
            "الباقة غير صالحة (1m | 3m | 6m | 1y | 2y | custom | lifetime)".to_string()
        })?;
    let days = if plan == LicensePlan::CustomDays {
        custom_days.unwrap_or(30).clamp(1, 3650)
    } else {
        plan.default_days()
    };
    Ok((plan, days))
}

async fn ui_index() -> Html<&'static str> {
    Html(UI_HTML)
}

async fn api_status(State(st): State<KeygenState>) -> impl IntoResponse {
    let (has_key, public_key_hex) = match load_private_key(&st.key_path) {
        Ok(sk) => (true, Some(public_key_hex_from_private(&sk))),
        Err(_) => (false, None),
    };
    Json(json!({
        "has_key": has_key,
        "public_key_hex": public_key_hex,
        "key_path": st.key_path.display().to_string(),
        "ledger_path": st.ledger_path.display().to_string(),
    }))
}

async fn api_init_keys(State(st): State<KeygenState>) -> impl IntoResponse {
    let _g = st.lock.lock().await;
    match init_keys_to_disk(&st.key_path, &st.pub_path) {
        Ok(pk_hex) => (StatusCode::OK, Json(json!({ "public_key_hex": pk_hex }))),
        Err(msg) => (StatusCode::CONFLICT, Json(json!({ "error": msg }))),
    }
}

async fn api_ledger(State(st): State<KeygenState>) -> impl IntoResponse {
    let _g = st.lock.lock().await;
    Json(load_ledger(&st.ledger_path))
}

#[derive(Deserialize)]
struct IssuePayload {
    machine_code: String,
    plan: String,
    #[serde(default)]
    custom_days: Option<u16>,
    #[serde(default)]
    customer_name: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    notes: String,
}

async fn api_issue(
    State(st): State<KeygenState>,
    Json(payload): Json<IssuePayload>,
) -> impl IntoResponse {
    let _g = st.lock.lock().await;
    let mc = normalize_machine_code(&payload.machine_code);
    if !mc.starts_with("MC-") || mc.len() < 16 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "يرجى إدخال كود جهاز صحيح يبدأ بـ MC-" })),
        );
    }
    let sk = match load_private_key(&st.key_path) {
        Ok(k) => k,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))),
    };
    let (plan, days) = match resolve_plan(&payload.plan, payload.custom_days) {
        Ok(v) => v,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))),
    };
    let now = Utc::now();
    let issued_day = utc_to_day_index(now);
    let key_id = random_key_id();
    let serial = sign_license_payload(&sk, &mc, plan, days, issued_day, key_id);

    let envelope = LicenseFileEnvelope {
        format: "injezly-license".to_string(),
        version: 2,
        machine_code: mc.clone(),
        plan_code: plan.plan_code().to_string(),
        duration_days: days,
        key_id,
        issued_at: now.to_rfc3339(),
        customer_name: if payload.customer_name.trim().is_empty() {
            None
        } else {
            Some(payload.customer_name.trim().to_string())
        },
        serial_key: serial.clone(),
    };

    let entry = LedgerEntry {
        key_id,
        machine_code: mc,
        plan_code: plan.plan_code().to_string(),
        plan_label_ar: plan.label_ar().to_string(),
        duration_days: days,
        issued_at: now.to_rfc3339(),
        customer_name: payload.customer_name.trim().to_string(),
        phone: payload.phone.trim().to_string(),
        notes: payload.notes.trim().to_string(),
        serial_key: serial,
    };
    if let Err(e) = append_ledger(&st.ledger_path, entry) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e })),
        );
    }

    (StatusCode::OK, Json(json!({ "envelope": envelope })))
}

#[derive(Deserialize)]
struct ClockUnlockPayload {
    machine_code: String,
    #[serde(default)]
    customer_name: String,
}

async fn api_clock_unlock(
    State(st): State<KeygenState>,
    Json(payload): Json<ClockUnlockPayload>,
) -> impl IntoResponse {
    let _g = st.lock.lock().await;
    let mc = normalize_machine_code(&payload.machine_code);
    if !mc.starts_with("MC-") || mc.len() < 16 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "يرجى إدخال كود جهاز صحيح يبدأ بـ MC-" })),
        );
    }
    let sk = match load_private_key(&st.key_path) {
        Ok(k) => k,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))),
    };
    let now = Utc::now();
    let issued_day = utc_to_day_index(now);
    let key_id = random_key_id();
    let serial = sign_license_payload(
        &sk,
        &mc,
        LicensePlan::ClockUnlockOnce,
        0,
        issued_day,
        key_id,
    );

    let entry = LedgerEntry {
        key_id,
        machine_code: mc,
        plan_code: LicensePlan::ClockUnlockOnce.plan_code().to_string(),
        plan_label_ar: LicensePlan::ClockUnlockOnce.label_ar().to_string(),
        duration_days: 0,
        issued_at: now.to_rfc3339(),
        customer_name: payload.customer_name.trim().to_string(),
        phone: String::new(),
        notes: "Clock unlock".to_string(),
        serial_key: serial.clone(),
    };
    let _ = append_ledger(&st.ledger_path, entry);

    (StatusCode::OK, Json(json!({ "serial_key": serial })))
}

fn find_flag(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn default_secrets_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let is_secrets = exe_dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("secrets"));
    if is_secrets {
        exe_dir
    } else {
        exe_dir.join("secrets")
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("serve");
    let default_dir = default_secrets_dir();

    let key_path = find_flag(&args, "--key")
        .map(PathBuf::from)
        .unwrap_or_else(|| default_dir.join("injezly-private.key"));
    let pub_path = key_path.with_file_name("injezly-public.key");
    let ledger_path = find_flag(&args, "--ledger")
        .map(PathBuf::from)
        .unwrap_or_else(|| default_dir.join("keygen-ledger.json"));

    match cmd {
        "init-keys" => {
            let out_dir = find_flag(&args, "--out-dir")
                .map(PathBuf::from)
                .unwrap_or(default_dir);
            let kp = out_dir.join("injezly-private.key");
            let pp = out_dir.join("injezly-public.key");
            match init_keys_to_disk(&kp, &pp) {
                Ok(pk_hex) => {
                    println!("Private key saved: {}", kp.display());
                    println!("Public key saved : {}", pp.display());
                    println!("INJEZLY_LICENSE_PUBLIC_KEY_HEX={pk_hex}");
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    std::process::exit(1);
                }
            }
        }
        "issue" => {
            let mc = find_flag(&args, "--machine").unwrap_or_default();
            let plan_str = find_flag(&args, "--plan").unwrap_or_else(|| "1y".to_string());
            let days = find_flag(&args, "--days").and_then(|s| s.parse::<u16>().ok());
            let customer = find_flag(&args, "--customer").unwrap_or_default();
            let phone = find_flag(&args, "--phone").unwrap_or_default();
            let out_file = find_flag(&args, "--out-file").map(PathBuf::from);
            let sk = load_private_key(&key_path).unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(1);
            });
            let (plan, resolved_days) = resolve_plan(&plan_str, days).unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(1);
            });
            let norm_mc = normalize_machine_code(&mc);
            let now = Utc::now();
            let key_id = random_key_id();
            let serial = sign_license_payload(
                &sk,
                &norm_mc,
                plan,
                resolved_days,
                utc_to_day_index(now),
                key_id,
            );
            let env = LicenseFileEnvelope {
                format: "injezly-license".to_string(),
                version: 2,
                machine_code: norm_mc.clone(),
                plan_code: plan.plan_code().to_string(),
                duration_days: resolved_days,
                key_id,
                issued_at: now.to_rfc3339(),
                customer_name: if customer.is_empty() {
                    None
                } else {
                    Some(customer.clone())
                },
                serial_key: serial.clone(),
            };
            if let Some(p) = out_file {
                std::fs::write(p, serde_json::to_string_pretty(&env).unwrap()).unwrap();
            }
            let _ = append_ledger(
                &ledger_path,
                LedgerEntry {
                    key_id,
                    machine_code: norm_mc,
                    plan_code: plan.plan_code().to_string(),
                    plan_label_ar: plan.label_ar().to_string(),
                    duration_days: resolved_days,
                    issued_at: now.to_rfc3339(),
                    customer_name: customer,
                    phone,
                    notes: "CLI".to_string(),
                    serial_key: serial.clone(),
                },
            );
            println!("{serial}");
        }
        "clock-unlock" => {
            let mc = find_flag(&args, "--machine").unwrap_or_default();
            let sk = load_private_key(&key_path).unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(1);
            });
            let serial = sign_license_payload(
                &sk,
                &normalize_machine_code(&mc),
                LicensePlan::ClockUnlockOnce,
                0,
                utc_to_day_index(Utc::now()),
                random_key_id(),
            );
            println!("{serial}");
        }
        _ => {
            let port: u16 = find_flag(&args, "--port")
                .and_then(|s| s.parse().ok())
                .unwrap_or(9090);
            let st = KeygenState {
                key_path,
                pub_path,
                ledger_path,
                lock: Arc::new(Mutex::new(())),
            };
            let app = Router::new()
                .route("/", get(ui_index))
                .route("/api/status", get(api_status))
                .route("/api/init-keys", post(api_init_keys))
                .route("/api/ledger", get(api_ledger))
                .route("/api/issue", post(api_issue))
                .route("/api/clock-unlock", post(api_clock_unlock))
                .with_state(st);
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .expect("bind keygen localhost port");
            let url = format!("http://{addr}");
            println!("Injezly License Studio running on {url}");
            println!("Keys directory: {}", default_dir.display());
            let open_browser = !args.iter().any(|a| a == "--no-open");
            if open_browser {
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", &url])
                        .spawn();
                }
            }
            axum::serve(listener, app).await.expect("run keygen server");
        }
    }
}
