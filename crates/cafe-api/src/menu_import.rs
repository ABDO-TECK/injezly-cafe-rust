use crate::auth::AuthenticatedUser;
use crate::error::ApiError;
use crate::pos::resolve_branch_scope;
use crate::AppState;
use axum::extract::State;
use axum::Json;
use cafe_db::auth_repo::log_activity;
use cafe_db::menu_import_repo::{
    commit_menu_import, load_existing_catalog_hints, ExistingCatalogHints, MenuImportCommitInput,
    MenuImportCommitResult,
};
use cafe_db::system_repo::{get_system_setting_value, upsert_system_setting_value};
use cafe_domain::UserRole;
use cafe_security::backup::{decrypt_secret_string, encrypt_secret_string, mask_secret_preview};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use std::time::{Duration, Instant};

pub const AI_SETTINGS_KEY: &str = "ai_menu_import_config";
const MAX_UPLOAD_FILES: usize = 8;
const MAX_FILE_BASE64_BYTES: usize = 14 * 1024 * 1024;
const GEMINI_DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com";
const GEMINI_DEFAULT_MODEL: &str = "gemini-helium";
const OPENAI_DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";
const OPENAI_DEFAULT_MODEL: &str = "gpt-4o-mini";
const OLLAMA_DEFAULT_BASE_URL: &str = "http://127.0.0.1:11434";
const OLLAMA_DEFAULT_MODEL: &str = "qwen2.5vl";

fn is_english_ui(ui_lang: Option<&str>) -> bool {
    let raw = ui_lang.unwrap_or("ar").trim().to_ascii_lowercase();
    raw == "en" || raw.starts_with("en-") || raw.starts_with("en_")
}

fn loc(en: bool, ar: &str, en_msg: &str) -> String {
    if en { en_msg } else { ar }.to_string()
}

fn env_proxy_url() -> String {
    let runtime = std::env::var("INJEZLY_AI_PROXY_URL").ok();
    let candidate = runtime
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| option_env!("INJEZLY_AI_PROXY_URL").map(str::trim))
        .unwrap_or("");
    let cleaned = candidate.trim_end_matches('/');
    if cleaned.starts_with("http://") || cleaned.starts_with("https://") {
        cleaned.to_string()
    } else {
        String::new()
    }
}

fn env_proxy_token() -> Option<String> {
    let runtime = std::env::var("INJEZLY_AI_PROXY_TOKEN").ok();
    runtime
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            option_env!("INJEZLY_AI_PROXY_TOKEN")
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .map(ToString::to_string)
}

fn format_provider_http_error(
    en: bool,
    provider_label: &str,
    status: reqwest::StatusCode,
    body_text: &str,
) -> String {
    if let Ok(val) = serde_json::from_str::<Value>(body_text) {
        let key = if en { "message_en" } else { "message_ar" };
        if let Some(msg) = val
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return msg.to_string();
        }
    }
    match status.as_u16() {
        400 => loc(
            en,
            &format!("رفض {provider_label} الطلب (HTTP 400) — تحقق من اسم الموديل وصيغة الصور المرفوعة"),
            &format!("{provider_label} rejected the request (HTTP 400) — check the model name and uploaded files"),
        ),
        401 | 403 => loc(
            en,
            &format!("مفتاح API غير صالح أو غير مصرح به لدى {provider_label} (HTTP {})", status.as_u16()),
            &format!("Invalid or unauthorized API key for {provider_label} (HTTP {})", status.as_u16()),
        ),
        404 => loc(
            en,
            &format!("الموديل أو الرابط غير موجود لدى {provider_label} (HTTP 404) — راجع إعدادات المزوّد"),
            &format!("Model or endpoint not found on {provider_label} (HTTP 404) — check provider settings"),
        ),
        413 => loc(
            en,
            "حجم الصور المرفوعة أكبر من الحد المسموح — قلّل عدد الصور في المرة الواحدة",
            "Uploaded files are too large — reduce the number of pages per analysis",
        ),
        429 => loc(
            en,
            &format!("تم تجاوز حد الطلبات المؤقت لدى {provider_label} (HTTP 429) — انتظر دقيقة أو جرّب موديل gemini-3.5-flash-lite"),
            &format!("Rate limit or quota reached on {provider_label} (HTTP 429) — wait a minute or try gemini-3.5-flash-lite"),
        ),
        500 | 502 | 503 | 504 => loc(
            en,
            &format!("خدمة {provider_label} غير متاحة مؤقتاً (HTTP {}) — أعد المحاولة بعد قليل", status.as_u16()),
            &format!("{provider_label} is temporarily unavailable (HTTP {}) — please retry shortly", status.as_u16()),
        ),
        code => loc(
            en,
            &format!("فشل تحليل المنيو لدى {provider_label} (HTTP {code}) — تحقق من الإعدادات أو أعد المحاولة"),
            &format!("{provider_label} failed to analyze menu (HTTP {code}) — check settings or retry"),
        ),
    }
}

fn format_reqwest_error(en: bool, provider_label: &str, err: &reqwest::Error) -> String {
    if err.is_timeout() {
        loc(
            en,
            &format!("انتهت مهلة الاتصال بـ {provider_label} — جرّب تقليل عدد الصور في المرة الواحدة أو التأكد من سرعة الإنترنت"),
            &format!("Connection to {provider_label} timed out — try analyzing fewer pages at once or check internet speed"),
        )
    } else if err.is_connect() {
        loc(
            en,
            &format!("تعذر الاتصال بخادم {provider_label} — تحقق من الإنترنت أو رابط المزوّد"),
            &format!("Unable to connect to {provider_label} — verify internet connection or provider URL"),
        )
    } else {
        loc(
            en,
            &format!("حدث خطأ في الشبكة أثناء الاتصال بـ {provider_label} — أعد المحاولة"),
            &format!("Network error while contacting {provider_label} — please retry"),
        )
    }
}

fn require_owner_or_manager(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner | UserRole::BranchManager => Ok(()),
        _ => Err(ApiError::Forbidden(
            "استيراد المنيو الذكي مخصص للمالك ومدير الفرع فقط".to_string(),
        )),
    }
}

fn secret_master_key(state: &AppState) -> String {
    std::env::var("CAFE_SECRET_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| state.activation_salt.clone())
}

fn normalize_provider(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "openai_compatible" | "openai" => "openai_compatible".to_string(),
        "ollama" | "local" => "ollama".to_string(),
        "injezly_proxy" | "proxy" => "injezly_proxy".to_string(),
        _ => "gemini".to_string(),
    }
}

fn default_base_url_for(provider: &str) -> String {
    match provider {
        "openai_compatible" => OPENAI_DEFAULT_BASE_URL.to_string(),
        "ollama" => OLLAMA_DEFAULT_BASE_URL.to_string(),
        "injezly_proxy" => env_proxy_url(),
        _ => GEMINI_DEFAULT_BASE_URL.to_string(),
    }
}

fn default_model_for(provider: &str) -> &'static str {
    match provider {
        "openai_compatible" => OPENAI_DEFAULT_MODEL,
        "ollama" => OLLAMA_DEFAULT_MODEL,
        "injezly_proxy" => "default",
        _ => GEMINI_DEFAULT_MODEL,
    }
}

fn validate_base_url(url: &str) -> Result<String, ApiError> {
    let trimmed = url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(ApiError::Unprocessable(
            "رابط المزوّد غير صالح (يجب أن يبدأ بـ http:// أو https://)".to_string(),
        ));
    }
    let Some((_, after_scheme)) = trimmed.split_once("://") else {
        return Err(ApiError::Unprocessable("رابط المزوّد غير صالح".to_string()));
    };
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(ApiError::Unprocessable(
            "رابط المزوّد غير صالح أو يحتوي على بيانات مصادقة غير مسموحة".to_string(),
        ));
    }
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    }
    .to_ascii_lowercase();
    if matches!(
        host.as_str(),
        "169.254.169.254"
            | "169.254.170.2"
            | "metadata.google.internal"
            | "metadata.goog"
            | "fd00:ec2::254"
            | "0.0.0.0"
    ) {
        return Err(ApiError::Unprocessable(
            "رابط المزوّد مرفوض لأسباب أمنية".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredAiConfig {
    pub enabled: bool,
    pub provider: String,
    pub model: String,
    pub base_url: String,
    #[serde(default)]
    pub api_key_encrypted: Option<String>,
    #[serde(default)]
    pub api_key_masked: Option<String>,
}

impl Default for StoredAiConfig {
    fn default() -> Self {
        let proxy_url = env_proxy_url();
        if !proxy_url.is_empty() {
            return Self {
                enabled: true,
                provider: "injezly_proxy".to_string(),
                model: "default".to_string(),
                base_url: proxy_url,
                api_key_encrypted: None,
                api_key_masked: None,
            };
        }
        Self {
            enabled: true,
            provider: "gemini".to_string(),
            model: GEMINI_DEFAULT_MODEL.to_string(),
            base_url: GEMINI_DEFAULT_BASE_URL.to_string(),
            api_key_encrypted: None,
            api_key_masked: None,
        }
    }
}

async fn load_stored_ai_config(pool: &sqlx::PgPool) -> Result<StoredAiConfig, ApiError> {
    let raw = get_system_setting_value(pool, AI_SETTINGS_KEY).await?;
    let mut cfg = match raw.as_deref() {
        Some(text) if !text.trim().is_empty() => {
            serde_json::from_str::<StoredAiConfig>(text).unwrap_or_default()
        }
        _ => StoredAiConfig::default(),
    };
    let has_key = cfg
        .api_key_encrypted
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let default_proxy = env_proxy_url();
    if cfg.enabled && cfg.provider == "gemini" && !has_key && !default_proxy.is_empty() {
        cfg.provider = "injezly_proxy".to_string();
        cfg.model = "default".to_string();
        cfg.base_url = default_proxy;
    }
    Ok(cfg)
}

fn resolve_decrypted_key(cfg: &StoredAiConfig, state: &AppState) -> Option<String> {
    let enc = cfg.api_key_encrypted.as_deref()?.trim();
    if enc.is_empty() {
        return None;
    }
    decrypt_secret_string(enc, &secret_master_key(state)).ok()
}

fn is_config_ready_for_vision(cfg: &StoredAiConfig, has_key: bool) -> bool {
    if !cfg.enabled {
        return false;
    }
    match cfg.provider.as_str() {
        "ollama" => !cfg.base_url.trim().is_empty(),
        "injezly_proxy" => !cfg.base_url.trim().is_empty(),
        _ => has_key,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct OwnerAiSettingsResponse {
    pub enabled: bool,
    pub provider: String,
    pub model: String,
    pub base_url: String,
    pub has_api_key: bool,
    pub api_key_masked: Option<String>,
    pub ready_for_vision: bool,
    pub supports_direct_pdf: bool,
}

impl From<&StoredAiConfig> for OwnerAiSettingsResponse {
    fn from(cfg: &StoredAiConfig) -> Self {
        let has_key = cfg
            .api_key_encrypted
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        Self {
            enabled: cfg.enabled,
            provider: cfg.provider.clone(),
            model: cfg.model.clone(),
            base_url: cfg.base_url.clone(),
            has_api_key: has_key,
            api_key_masked: if has_key {
                cfg.api_key_masked.clone()
            } else {
                None
            },
            ready_for_vision: is_config_ready_for_vision(cfg, has_key),
            supports_direct_pdf: cfg.provider == "gemini" || cfg.provider == "injezly_proxy",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateOwnerAiSettingsPayload {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub provider: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_api_key: bool,
    #[serde(default)]
    pub ui_lang: Option<String>,
}

fn default_true() -> bool {
    true
}

pub async fn get_owner_ai_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<OwnerAiSettingsResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let cfg = load_stored_ai_config(pool).await?;
    Ok(Json(OwnerAiSettingsResponse::from(&cfg)))
}

pub async fn post_owner_ai_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<UpdateOwnerAiSettingsPayload>,
) -> Result<Json<OwnerAiSettingsResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let mut cfg = load_stored_ai_config(pool).await?;

    let provider = normalize_provider(&payload.provider);
    let model = payload
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_model_for(&provider))
        .to_string();

    let raw_url = payload
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| default_base_url_for(&provider));
    let base_url = validate_base_url(&raw_url)?;

    cfg.enabled = payload.enabled;
    cfg.provider = provider;
    cfg.model = model;
    cfg.base_url = base_url;

    if payload.clear_api_key {
        cfg.api_key_encrypted = None;
        cfg.api_key_masked = None;
    } else if let Some(new_key) = payload
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let master = secret_master_key(&state);
        let encrypted = encrypt_secret_string(new_key, &master)
            .map_err(|e| ApiError::Internal(format!("فشل تشفير مفتاح API: {e}")))?;
        cfg.api_key_encrypted = Some(encrypted);
        cfg.api_key_masked = Some(mask_secret_preview(new_key));
    }

    let serialized = serde_json::to_string(&cfg)
        .map_err(|e| ApiError::Internal(format!("تعذر حفظ إعدادات الذكاء الاصطناعي: {e}")))?;
    upsert_system_setting_value(
        pool,
        AI_SETTINGS_KEY,
        &serialized,
        "إعدادات استيراد المنيو بالذكاء الاصطناعي (مفتاح مشفر AES-256-GCM)",
    )
    .await?;

    let details = format!(
        "تحديث مزوّد الذكاء الاصطناعي: {} / {}",
        cfg.provider, cfg.model
    );
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحديث إعدادات الذكاء الاصطناعي",
        Some(&details),
        None,
    )
    .await;

    Ok(Json(OwnerAiSettingsResponse::from(&cfg)))
}

#[derive(Debug, Clone, Serialize)]
pub struct AiConnectionTestResponse {
    pub ok: bool,
    pub latency_ms: u64,
    pub provider: String,
    pub model: String,
    pub message_ar: String,
    pub message_en: String,
}

pub async fn post_test_owner_ai_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    body: Option<Json<UpdateOwnerAiSettingsPayload>>,
) -> Result<Json<AiConnectionTestResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let stored = load_stored_ai_config(pool).await?;

    let (en, provider, model, base_url, api_key) = if let Some(Json(p)) = body {
        let is_en = is_english_ui(p.ui_lang.as_deref());
        let prov = normalize_provider(&p.provider);
        let mdl = p
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default_model_for(&prov))
            .to_string();
        let raw_url = p
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| default_base_url_for(&prov));
        let url = validate_base_url(&raw_url)?;
        let key = p
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| {
                if p.clear_api_key {
                    None
                } else {
                    resolve_decrypted_key(&stored, &state)
                }
            });
        (is_en, prov, mdl, url, key)
    } else {
        let key = resolve_decrypted_key(&stored, &state);
        (false, stored.provider, stored.model, stored.base_url, key)
    };

    if base_url.trim().is_empty() {
        return Ok(Json(AiConnectionTestResponse {
            ok: false,
            latency_ms: 0,
            provider,
            model,
            message_ar: "يرجى إدخال رابط المزوّد أولاً".to_string(),
            message_en: "Please enter a provider Base URL first".to_string(),
        }));
    }

    if matches!(provider.as_str(), "gemini" | "openai_compatible")
        && api_key.as_deref().unwrap_or("").is_empty()
    {
        return Ok(Json(AiConnectionTestResponse {
            ok: false,
            latency_ms: 0,
            provider,
            model,
            message_ar: "مفتاح API مطلوب لاختبار هذا المزوّد".to_string(),
            message_en: "API key is required to test this provider".to_string(),
        }));
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| ApiError::Internal(format!("HTTP client error: {e}")))?;

    let start = Instant::now();
    let res = match provider.as_str() {
        "gemini" => {
            let endpoint = format!("{base_url}/v1beta/interactions");
            let req_body = json!({
                "model": model,
                "input": [{ "type": "text", "text": "Reply with OK" }]
            });
            client
                .post(&endpoint)
                .header("x-goog-api-key", api_key.unwrap_or_default())
                .header("Api-Revision", "2026-05-20")
                .json(&req_body)
                .send()
                .await
        }
        "openai_compatible" => {
            let endpoint = format!("{base_url}/chat/completions");
            let req_body = json!({
                "model": model,
                "messages": [{ "role": "user", "content": "Reply with OK" }],
                "max_tokens": 8
            });
            client
                .post(&endpoint)
                .bearer_auth(api_key.unwrap_or_default())
                .json(&req_body)
                .send()
                .await
        }
        "ollama" => {
            let endpoint = format!("{base_url}/api/tags");
            client.get(&endpoint).send().await
        }
        _ => {
            let hw = cafe_security::activation::read_hardware_fingerprint();
            let mut req = client
                .post(&base_url)
                .header("X-Injezly-App-Version", state.version)
                .header("X-Injezly-Lang", if en { "en" } else { "ar" })
                .header("X-Injezly-Machine-Code", hw.machine_code)
                .json(&json!({ "ping": true, "ui_lang": if en { "en" } else { "ar" } }));
            if let Some(k) = api_key.or_else(env_proxy_token) {
                req = req.bearer_auth(k);
            }
            req.send().await
        }
    };

    let elapsed = start.elapsed().as_millis() as u64;
    let provider_label = match provider.as_str() {
        "gemini" => "Gemini",
        "openai_compatible" => "OpenAI",
        "ollama" => "Ollama",
        _ => "Injezly AI Proxy",
    };
    match res {
        Ok(resp) if resp.status().is_success() => Ok(Json(AiConnectionTestResponse {
            ok: true,
            latency_ms: elapsed,
            provider,
            model,
            message_ar: format!("الاتصال ناجح ({elapsed} مللي ثانية)"),
            message_en: format!("Connection succeeded ({elapsed} ms)"),
        })),
        Ok(resp) => {
            let code = resp.status();
            let body_txt = resp.text().await.unwrap_or_default();
            Ok(Json(AiConnectionTestResponse {
                ok: false,
                latency_ms: elapsed,
                provider,
                model,
                message_ar: format_provider_http_error(false, provider_label, code, &body_txt),
                message_en: format_provider_http_error(true, provider_label, code, &body_txt),
            }))
        }
        Err(err) => Ok(Json(AiConnectionTestResponse {
            ok: false,
            latency_ms: elapsed,
            provider,
            model,
            message_ar: format_reqwest_error(false, provider_label, &err),
            message_en: format_reqwest_error(true, provider_label, &err),
        })),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MenuImportStatusResponse {
    pub enabled: bool,
    pub provider: String,
    pub model: String,
    pub ready_for_vision: bool,
    pub supports_direct_pdf: bool,
    pub offline_text_supported: bool,
}

pub async fn get_menu_import_status(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<MenuImportStatusResponse>, ApiError> {
    require_owner_or_manager(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let cfg = load_stored_ai_config(pool).await?;
    let has_key = cfg
        .api_key_encrypted
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    Ok(Json(MenuImportStatusResponse {
        enabled: cfg.enabled,
        provider: cfg.provider.clone(),
        model: cfg.model.clone(),
        ready_for_vision: is_config_ready_for_vision(&cfg, has_key),
        supports_direct_pdf: cfg.provider == "gemini" || cfg.provider == "injezly_proxy",
        offline_text_supported: true,
    }))
}

#[derive(Debug, Clone, Deserialize)]
pub struct MenuImportFileInput {
    pub mime_type: String,
    pub data_base64: String,
    #[serde(default)]
    pub filename: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnalyzeMenuRequest {
    #[serde(default)]
    pub files: Vec<MenuImportFileInput>,
    #[serde(default)]
    pub raw_text: Option<String>,
    #[serde(default)]
    pub language_hint: Option<String>,
    #[serde(default)]
    pub ui_lang: Option<String>,
    #[serde(default)]
    pub use_ai_for_text: bool,
    #[serde(default)]
    pub branch_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuImportDraftCategory {
    pub temp_id: String,
    pub name: String,
    #[serde(default)]
    pub name_ar: Option<String>,
    #[serde(default)]
    pub name_en: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub existing_category_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuImportDraftVariant {
    pub size: String,
    pub price: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuImportDraftProduct {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category_temp_id: Option<String>,
    #[serde(default)]
    pub category_name: Option<String>,
    #[serde(default)]
    pub price: Decimal,
    #[serde(default)]
    pub use_variants: bool,
    #[serde(default)]
    pub variants: Vec<MenuImportDraftVariant>,
    #[serde(default = "default_true")]
    pub requires_barista: bool,
    #[serde(default)]
    pub existing_product_id: Option<i64>,
    #[serde(default)]
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuImportDraftModifierOption {
    pub name: String,
    #[serde(default)]
    pub price: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuImportDraftModifierGroup {
    pub name: String,
    #[serde(default)]
    pub selection_mode: String,
    #[serde(default)]
    pub is_required: bool,
    #[serde(default)]
    pub options: Vec<MenuImportDraftModifierOption>,
    #[serde(default)]
    pub category_temp_ids: Vec<String>,
    #[serde(default)]
    pub product_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MenuImportDraftResponse {
    pub source_mode: String,
    pub provider_used: String,
    pub model_used: String,
    pub categories: Vec<MenuImportDraftCategory>,
    pub products: Vec<MenuImportDraftProduct>,
    pub modifier_groups: Vec<MenuImportDraftModifierGroup>,
    pub warnings: Vec<String>,
}

fn validate_uploaded_files(files: &[MenuImportFileInput], en: bool) -> Result<(), ApiError> {
    if files.len() > MAX_UPLOAD_FILES {
        return Err(ApiError::Unprocessable(loc(
            en,
            &format!("الحد الأقصى هو {MAX_UPLOAD_FILES} ملفات في المرة الواحدة"),
            &format!("Maximum {MAX_UPLOAD_FILES} files are allowed per analysis"),
        )));
    }
    for f in files {
        let mime = f.mime_type.trim().to_ascii_lowercase();
        let allowed = matches!(
            mime.as_str(),
            "image/jpeg" | "image/png" | "image/webp" | "application/pdf"
        );
        if !allowed {
            return Err(ApiError::Unprocessable(loc(
                en,
                &format!("نوع الملف غير مدعوم: {mime} (المدعوم: JPG / PNG / WebP / PDF)"),
                &format!("Unsupported file type: {mime} (Allowed: JPG / PNG / WebP / PDF)"),
            )));
        }
        let b64 = f.data_base64.trim();
        if b64.is_empty() || b64.len() > MAX_FILE_BASE64_BYTES {
            return Err(ApiError::Unprocessable(loc(
                en,
                "حجم أحد الملفات غير صالح أو يتجاوز الحد المسموح (10 ميجابايت)",
                "One of the files is invalid or exceeds the maximum size (10 MB)",
            )));
        }
        if !b64
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'\n' | b'\r'))
        {
            return Err(ApiError::Unprocessable(loc(
                en,
                "ترميز الملف غير صالح",
                "Invalid base64 file encoding",
            )));
        }
    }
    Ok(())
}

fn menu_extraction_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "categories": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "name_ar": { "type": "string" },
                        "name_en": { "type": "string" },
                        "description": { "type": "string" }
                    },
                    "required": ["name"]
                }
            },
            "products": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "description": { "type": "string" },
                        "category_name": { "type": "string" },
                        "price": { "type": "number" },
                        "use_variants": { "type": "boolean" },
                        "variants": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "size": { "type": "string" },
                                    "price": { "type": "number" }
                                },
                                "required": ["size", "price"]
                            }
                        },
                        "requires_barista": { "type": "boolean" },
                        "warning": { "type": "string" }
                    },
                    "required": ["name"]
                }
            },
            "modifier_groups": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "selection_mode": { "type": "string" },
                        "is_required": { "type": "boolean" },
                        "category_names": {
                            "type": "array",
                            "items": { "type": "string" }
                        },
                        "product_names": {
                            "type": "array",
                            "items": { "type": "string" }
                        },
                        "options": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": { "type": "string" },
                                    "price": { "type": "number" }
                                },
                                "required": ["name", "price"]
                            }
                        }
                    },
                    "required": ["name", "options"]
                }
            },
            "warnings": {
                "type": "array",
                "items": { "type": "string" }
            }
        },
        "required": ["categories", "products", "modifier_groups", "warnings"]
    })
}

fn build_extraction_prompt(
    hints: &ExistingCatalogHints,
    raw_text: Option<&str>,
    language_hint: Option<&str>,
    en: bool,
) -> String {
    let existing_cats: Vec<String> = hints.categories.iter().map(|c| c.name.clone()).collect();
    let cats_note = if existing_cats.is_empty() {
        "None yet".to_string()
    } else {
        existing_cats.join(" | ")
    };
    let lang = language_hint.unwrap_or("ar/en");
    let warning_lang_rule = if en {
        "7. MANDATORY LANGUAGE RULE: Write EVERY string inside 'warnings' and EVERY per-product 'warning' strictly in clear English."
    } else {
        "7. MANDATORY LANGUAGE RULE: Write EVERY string inside 'warnings' and EVERY per-product 'warning' strictly in natural Arabic (العربية). Never write English explanations or notes."
    };
    let extra_text = raw_text
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| format!("\nAdditional menu text provided:\n{t}\n"))
        .unwrap_or_default();

    format!(
        "You are an expert cafe/restaurant menu parser for a POS system.\n\
         Extract EVERY category, product, price, size variant, and add-on/modifier group \
         from the provided menu image(s)/PDF(s)/text.\n\
         Language preference: {lang}. Keep Arabic names in Arabic and include English names \
         in name_en when visible on the menu.\n\
         Existing categories in the POS (reuse exact name if matching): {cats_note}\n\
         Rules:\n\
         1. Return ONLY valid JSON matching the schema: categories, products, modifier_groups, warnings.\n\
         2. If an item has multiple sizes/portions (e.g. Small/Medium/Large or وسط/كبير), set \
            use_variants=true and list each size & price in variants; set price to the lowest variant price.\n\
         3. Put paid/free extras (extra shot, syrups, sauces, milk options) in modifier_groups \
            with selection_mode ('single' or 'multiple'), linked category_names, and options.\n\
         4. Convert Arabic-Indic digits (٠١٢٣٤٥٦٧٨٩) to Western numeric prices.\n\
         5. Set requires_barista=true for drinks/prepared items and false for packaged/ready goods.\n\
         6. Never invent items or prices. If a price is missing or blurry, use 0 and add a short warning.\n\
         {warning_lang_rule}\n\
         {extra_text}"
    )
}

fn parse_decimal_value(val: Option<&Value>) -> Decimal {
    let Some(v) = val else {
        return Decimal::ZERO;
    };
    match v {
        Value::Number(n) => Decimal::from_str(&n.to_string()).unwrap_or(Decimal::ZERO),
        Value::String(s) => {
            let normalized = normalize_digits_str(s);
            let cleaned: String = normalized
                .chars()
                .filter(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            Decimal::from_str(&cleaned).unwrap_or(Decimal::ZERO)
        }
        _ => Decimal::ZERO,
    }
    .max(Decimal::ZERO)
    .round_dp(2)
}

fn normalize_digits_str(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '٠' => '0',
            '١' => '1',
            '٢' => '2',
            '٣' => '3',
            '٤' => '4',
            '٥' => '5',
            '٦' => '6',
            '٧' => '7',
            '٨' => '8',
            '٩' => '9',
            '٫' | ',' => '.',
            other => other,
        })
        .collect()
}

fn strip_code_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else if let Some(rest) = trimmed.strip_prefix("```") {
        rest.trim().strip_suffix("```").unwrap_or(rest).trim()
    } else {
        trimmed
    }
}

fn extract_gemini_text(json_resp: &Value) -> Option<String> {
    if let Some(text) = json_resp.get("output_text").and_then(Value::as_str) {
        if !text.trim().is_empty() {
            return Some(text.to_string());
        }
    }
    if let Some(outputs) = json_resp.get("outputs").and_then(Value::as_array) {
        for out in outputs.iter().rev() {
            if let Some(t) = out.get("text").and_then(Value::as_str) {
                if !t.trim().is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    if let Some(steps) = json_resp.get("steps").and_then(Value::as_array) {
        for step in steps.iter().rev() {
            if let Some(parts) = step.get("content").and_then(Value::as_array) {
                for p in parts.iter().rev() {
                    if let Some(t) = p.get("text").and_then(Value::as_str) {
                        if !t.trim().is_empty() {
                            return Some(t.to_string());
                        }
                    }
                }
            }
            if let Some(t) = step.get("text").and_then(Value::as_str) {
                if !t.trim().is_empty() {
                    return Some(t.to_string());
                }
            }
        }
    }
    if let Some(cands) = json_resp.get("candidates").and_then(Value::as_array) {
        if let Some(parts) = cands
            .first()
            .and_then(|c| c.get("content"))
            .and_then(|c| c.get("parts"))
            .and_then(Value::as_array)
        {
            for p in parts {
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    if !t.trim().is_empty() {
                        return Some(t.to_string());
                    }
                }
            }
        }
    }
    None
}

fn sanitize_ai_json_to_draft(
    parsed: &Value,
    hints: &ExistingCatalogHints,
    source_mode: &str,
    provider_used: &str,
    model_used: &str,
    en: bool,
) -> MenuImportDraftResponse {
    let mut existing_cat_lookup: HashMap<String, i64> = HashMap::new();
    for c in &hints.categories {
        existing_cat_lookup.insert(c.name.trim().to_lowercase(), c.id);
        if let Some(ref ar) = c.name_ar {
            if !ar.trim().is_empty() {
                existing_cat_lookup.insert(ar.trim().to_lowercase(), c.id);
            }
        }
        if let Some(ref en) = c.name_en {
            if !en.trim().is_empty() {
                existing_cat_lookup.insert(en.trim().to_lowercase(), c.id);
            }
        }
    }

    let mut existing_prod_lookup: HashMap<String, i64> = HashMap::new();
    for p in &hints.products {
        existing_prod_lookup.insert(p.name.trim().to_lowercase(), p.id);
    }

    let mut categories: Vec<MenuImportDraftCategory> = Vec::new();
    let mut cat_temp_by_name: HashMap<String, String> = HashMap::new();

    if let Some(arr) = parsed.get("categories").and_then(Value::as_array) {
        for item in arr {
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let key = name.to_lowercase();
            if cat_temp_by_name.contains_key(&key) {
                continue;
            }
            let temp_id = format!("cat-{}", categories.len() + 1);
            let name_ar = item
                .get("name_ar")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let name_en = item
                .get("name_en")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let description = item
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let existing_category_id = existing_cat_lookup
                .get(&key)
                .or_else(|| {
                    name_ar
                        .as_deref()
                        .and_then(|s| existing_cat_lookup.get(&s.to_lowercase()))
                })
                .or_else(|| {
                    name_en
                        .as_deref()
                        .and_then(|s| existing_cat_lookup.get(&s.to_lowercase()))
                })
                .copied();

            cat_temp_by_name.insert(key, temp_id.clone());
            if let Some(ref ar) = name_ar {
                cat_temp_by_name.insert(ar.to_lowercase(), temp_id.clone());
            }
            if let Some(ref en) = name_en {
                cat_temp_by_name.insert(en.to_lowercase(), temp_id.clone());
            }
            categories.push(MenuImportDraftCategory {
                temp_id,
                name,
                name_ar,
                name_en,
                description,
                existing_category_id,
            });
        }
    }

    let mut warnings: Vec<String> = parsed
        .get("warnings")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    let mut products: Vec<MenuImportDraftProduct> = Vec::new();
    if let Some(arr) = parsed.get("products").and_then(Value::as_array) {
        for item in arr {
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let cat_name_raw = item
                .get("category_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);

            let category_temp_id = if let Some(ref cname) = cat_name_raw {
                let ck = cname.to_lowercase();
                if let Some(tid) = cat_temp_by_name.get(&ck) {
                    Some(tid.clone())
                } else {
                    let tid = format!("cat-{}", categories.len() + 1);
                    let existing_category_id = existing_cat_lookup.get(&ck).copied();
                    cat_temp_by_name.insert(ck, tid.clone());
                    categories.push(MenuImportDraftCategory {
                        temp_id: tid.clone(),
                        name: cname.clone(),
                        name_ar: None,
                        name_en: None,
                        description: None,
                        existing_category_id,
                    });
                    Some(tid)
                }
            } else {
                None
            };

            let mut variants: Vec<MenuImportDraftVariant> = Vec::new();
            let mut seen_sizes = HashSet::new();
            if let Some(varr) = item.get("variants").and_then(Value::as_array) {
                for v in varr {
                    let size = v
                        .get("size")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if size.is_empty() || !seen_sizes.insert(size.to_lowercase()) {
                        continue;
                    }
                    variants.push(MenuImportDraftVariant {
                        size,
                        price: parse_decimal_value(v.get("price")),
                    });
                }
            }

            let raw_price = parse_decimal_value(item.get("price"));
            let use_variants = variants.len() > 1
                || (item.get("use_variants").and_then(Value::as_bool) == Some(true)
                    && !variants.is_empty());
            let price = if !variants.is_empty() {
                variants.iter().map(|v| v.price).min().unwrap_or(raw_price)
            } else {
                raw_price
            };

            let mut warning = item
                .get("warning")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            if price == Decimal::ZERO && warning.is_none() {
                warning = Some(loc(
                    en,
                    "يرجى مراجعة السعر (0.00)",
                    "Please review price (0.00)",
                ));
            }

            let existing_product_id = existing_prod_lookup.get(&name.to_lowercase()).copied();
            products.push(MenuImportDraftProduct {
                name,
                description: item
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string),
                category_temp_id,
                category_name: cat_name_raw,
                price,
                use_variants,
                variants,
                requires_barista: item
                    .get("requires_barista")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                existing_product_id,
                warning,
            });
        }
    }

    let mut modifier_groups: Vec<MenuImportDraftModifierGroup> = Vec::new();
    if let Some(arr) = parsed.get("modifier_groups").and_then(Value::as_array) {
        for grp in arr {
            let gname = grp
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if gname.is_empty() {
                continue;
            }
            let mut options = Vec::new();
            if let Some(oarr) = grp.get("options").and_then(Value::as_array) {
                for opt in oarr {
                    let oname = opt
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if oname.is_empty() {
                        continue;
                    }
                    options.push(MenuImportDraftModifierOption {
                        name: oname,
                        price: parse_decimal_value(opt.get("price")),
                    });
                }
            }
            if options.is_empty() {
                continue;
            }
            let mut category_temp_ids = Vec::new();
            if let Some(carr) = grp.get("category_names").and_then(Value::as_array) {
                for cn in carr.iter().filter_map(Value::as_str) {
                    if let Some(tid) = cat_temp_by_name.get(&cn.trim().to_lowercase()) {
                        category_temp_ids.push(tid.clone());
                    }
                }
            }
            let product_names = grp
                .get("product_names")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .collect()
                })
                .unwrap_or_default();

            let selection_mode = if grp
                .get("selection_mode")
                .and_then(Value::as_str)
                .unwrap_or("multiple")
                .trim()
                .eq_ignore_ascii_case("single")
            {
                "single".to_string()
            } else {
                "multiple".to_string()
            };

            modifier_groups.push(MenuImportDraftModifierGroup {
                name: gname,
                selection_mode,
                is_required: grp
                    .get("is_required")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                options,
                category_temp_ids,
                product_names,
            });
        }
    }

    if products.is_empty() && warnings.is_empty() {
        warnings.push(loc(
            en,
            "لم يتم العثور على أصناف واضحة — جرّب صورة أوضح أو النص المباشر",
            "No clear items detected — try a sharper photo or direct text input",
        ));
    }

    MenuImportDraftResponse {
        source_mode: source_mode.to_string(),
        provider_used: provider_used.to_string(),
        model_used: model_used.to_string(),
        categories,
        products,
        modifier_groups,
        warnings,
    }
}

fn parse_offline_text_menu(
    raw_text: &str,
    hints: &ExistingCatalogHints,
    en: bool,
) -> MenuImportDraftResponse {
    let mut existing_cat_lookup: HashMap<String, i64> = HashMap::new();
    for c in &hints.categories {
        existing_cat_lookup.insert(c.name.trim().to_lowercase(), c.id);
    }
    let mut existing_prod_lookup: HashMap<String, i64> = HashMap::new();
    for p in &hints.products {
        existing_prod_lookup.insert(p.name.trim().to_lowercase(), p.id);
    }

    let mut categories: Vec<MenuImportDraftCategory> = Vec::new();
    let mut cat_temp_by_name: HashMap<String, String> = HashMap::new();
    let mut products: Vec<MenuImportDraftProduct> = Vec::new();
    let mut modifiers: Vec<MenuImportDraftModifierOption> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut current_cat_temp: Option<String> = None;
    let mut current_cat_name: Option<String> = None;

    let ensure_cat = |name: &str,
                      cats: &mut Vec<MenuImportDraftCategory>,
                      map: &mut HashMap<String, String>|
     -> (String, String) {
        let trimmed = name.trim();
        let key = trimmed.to_lowercase();
        if let Some(tid) = map.get(&key) {
            return (tid.clone(), trimmed.to_string());
        }
        let tid = format!("cat-{}", cats.len() + 1);
        let existing_category_id = existing_cat_lookup.get(&key).copied();
        map.insert(key, tid.clone());
        cats.push(MenuImportDraftCategory {
            temp_id: tid.clone(),
            name: trimmed.to_string(),
            name_ar: None,
            name_en: None,
            description: None,
            existing_category_id,
        });
        (tid, trimmed.to_string())
    };

    for raw_line in raw_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        // Skip common CSV header line
        let lower = line.to_lowercase();
        if lower.starts_with("category,") || lower.starts_with("الفئة,") {
            continue;
        }

        // Modifier line: "+ Extra Shot: 15" or "+ شوت إضافي - 15"
        if let Some(rest) = line.strip_prefix('+') {
            let (mname, mprice) = split_name_and_price(rest);
            if !mname.is_empty() {
                modifiers.push(MenuImportDraftModifierOption {
                    name: mname,
                    price: mprice,
                });
            }
            continue;
        }

        // Heading line: "# Category" or "[Category]" or "=== Category ==="
        if line.starts_with('#')
            || (line.starts_with('[') && line.ends_with(']'))
            || line.ends_with(':') && !line.chars().any(|c| c.is_ascii_digit())
        {
            let h = line
                .trim_matches(|c: char| matches!(c, '#' | '[' | ']' | ':' | '='))
                .trim();
            if !h.is_empty() {
                let (tid, cname) = ensure_cat(h, &mut categories, &mut cat_temp_by_name);
                current_cat_temp = Some(tid);
                current_cat_name = Some(cname);
            }
            continue;
        }

        // CSV line with 3+ comma-separated parts: category,name,price[,description]
        if line.contains(',') && !line.contains('/') {
            let parts: Vec<&str> = line.split(',').map(str::trim).collect();
            if parts.len() >= 3 {
                let (tid, cname) = ensure_cat(parts[0], &mut categories, &mut cat_temp_by_name);
                let pname = parts[1].to_string();
                let price = parse_decimal_value(Some(&Value::String(parts[2].to_string())));
                let desc = parts
                    .get(3)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
                if !pname.is_empty() {
                    let existing_product_id =
                        existing_prod_lookup.get(&pname.to_lowercase()).copied();
                    let warning = if price == Decimal::ZERO {
                        Some(loc(
                            en,
                            "يرجى مراجعة السعر (0.00)",
                            "Please review price (0.00)",
                        ))
                    } else {
                        None
                    };
                    products.push(MenuImportDraftProduct {
                        name: pname,
                        description: desc,
                        category_temp_id: Some(tid),
                        category_name: Some(cname),
                        price,
                        use_variants: false,
                        variants: Vec::new(),
                        requires_barista: true,
                        existing_product_id,
                        warning,
                    });
                }
                continue;
            }
        }

        // Multi-variant line: "Cappuccino: وسط 75 / كبير 95" or "Latte | S 60 / L 80"
        if line.contains('/') && (line.contains(':') || line.contains('|') || line.contains('-')) {
            let sep_idx = line.find([':', '|', '-']).unwrap_or(0);
            let pname = line[..sep_idx].trim().to_string();
            let rhs = line[sep_idx + 1..].trim();
            let mut variants = Vec::new();
            for chunk in rhs.split('/') {
                let (sz, vp) = split_name_and_price(chunk);
                if !sz.is_empty() {
                    variants.push(MenuImportDraftVariant {
                        size: sz,
                        price: vp,
                    });
                }
            }
            if !pname.is_empty() && !variants.is_empty() {
                let min_p = variants
                    .iter()
                    .map(|v| v.price)
                    .min()
                    .unwrap_or(Decimal::ZERO);
                let existing_product_id = existing_prod_lookup.get(&pname.to_lowercase()).copied();
                products.push(MenuImportDraftProduct {
                    name: pname,
                    description: None,
                    category_temp_id: current_cat_temp.clone(),
                    category_name: current_cat_name.clone(),
                    price: min_p,
                    use_variants: variants.len() > 1,
                    variants,
                    requires_barista: true,
                    existing_product_id,
                    warning: None,
                });
                continue;
            }
        }

        // Simple item line: "Flat White - 90" or "إسبريسو 55"
        let (pname, price) = split_name_and_price(line);
        if !pname.is_empty() {
            let existing_product_id = existing_prod_lookup.get(&pname.to_lowercase()).copied();
            let warning = if price == Decimal::ZERO {
                Some(loc(
                    en,
                    "يرجى مراجعة السعر (0.00)",
                    "Please review price (0.00)",
                ))
            } else {
                None
            };
            products.push(MenuImportDraftProduct {
                name: pname,
                description: None,
                category_temp_id: current_cat_temp.clone(),
                category_name: current_cat_name.clone(),
                price,
                use_variants: false,
                variants: Vec::new(),
                requires_barista: true,
                existing_product_id,
                warning,
            });
        }
    }

    let modifier_groups = if modifiers.is_empty() {
        Vec::new()
    } else {
        vec![MenuImportDraftModifierGroup {
            name: loc(en, "إضافات المنيو", "Menu Add-ons"),
            selection_mode: "multiple".to_string(),
            is_required: false,
            options: modifiers,
            category_temp_ids: categories.iter().map(|c| c.temp_id.clone()).collect(),
            product_names: Vec::new(),
        }]
    };

    if products.is_empty() {
        warnings.push(loc(
            en,
            "لم يتم التعرف على أصناف — استخدم صيغة 'اسم الصنف - السعر'",
            "No items recognized — use the format 'Item Name - Price'",
        ));
    }

    MenuImportDraftResponse {
        source_mode: "offline_text".to_string(),
        provider_used: "offline".to_string(),
        model_used: "text-parser-v1".to_string(),
        categories,
        products,
        modifier_groups,
        warnings,
    }
}

fn split_name_and_price(raw: &str) -> (String, Decimal) {
    let cleaned = normalize_digits_str(raw.trim());
    for sep in ['|', '—', '–', '-', ':'] {
        if let Some(pos) = cleaned.rfind(sep) {
            let left = cleaned[..pos].trim();
            let right = cleaned[pos + 1..].trim();
            if right.chars().any(|c| c.is_ascii_digit()) {
                let p = parse_decimal_value(Some(&Value::String(right.to_string())));
                return (left.to_string(), p);
            }
        }
    }
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    if tokens.len() >= 2 {
        let last = tokens[tokens.len() - 1];
        if last.chars().any(|c| c.is_ascii_digit()) {
            let p = parse_decimal_value(Some(&Value::String(last.to_string())));
            return (tokens[..tokens.len() - 1].join(" "), p);
        }
    }
    (raw.trim().to_string(), Decimal::ZERO)
}

pub async fn post_analyze_menu(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<AnalyzeMenuRequest>,
) -> Result<Json<MenuImportDraftResponse>, ApiError> {
    require_owner_or_manager(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    if let Some(bid) = payload.branch_id {
        let _ = resolve_branch_scope(&auth, Some(bid))?;
    }

    let en = is_english_ui(payload.ui_lang.as_deref());
    validate_uploaded_files(&payload.files, en)?;
    let hints = load_existing_catalog_hints(pool).await?;
    let raw_text_trimmed = payload
        .raw_text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if payload.files.is_empty() && raw_text_trimmed.is_none() {
        return Err(ApiError::Unprocessable(loc(
            en,
            "يرجى رفع صورة/PDF للمنيو أو لصق نص القائمة أولاً",
            "Please upload a menu image/PDF or paste menu text first",
        )));
    }

    // Mode A: Offline text/CSV parser
    if payload.files.is_empty() && !payload.use_ai_for_text {
        let draft = parse_offline_text_menu(raw_text_trimmed.unwrap_or(""), &hints, en);
        return Ok(Json(draft));
    }

    // Mode B: Vision AI extraction
    let cfg = load_stored_ai_config(pool).await?;
    let api_key = resolve_decrypted_key(&cfg, &state);
    if !is_config_ready_for_vision(&cfg, api_key.is_some()) {
        return Err(ApiError::Unprocessable(loc(
            en,
            "مزوّد الذكاء الاصطناعي غير مفعّل أو ينقصه مفتاح API — أضفه مباشرة من هذه النافذة أو من إعدادات المالك، أو استخدم تبويب النص/CSV بدون إنترنت",
            "Vision AI is not configured or missing an API key — add it right inside this modal or in Owner Settings, or use the offline Text/CSV tab",
        )));
    }

    let prompt = build_extraction_prompt(
        &hints,
        raw_text_trimmed,
        payload.language_hint.as_deref(),
        en,
    );
    let schema = menu_extraction_schema();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|_| {
            ApiError::Internal(loc(
                en,
                "تعذر تهيئة عميل الاتصال بالإنترنت",
                "Failed to initialize HTTP client",
            ))
        })?;

    let raw_json_text = match cfg.provider.as_str() {
        "gemini" => {
            let mut input_parts: Vec<Value> = Vec::with_capacity(payload.files.len() + 1);
            for f in &payload.files {
                let mime = f.mime_type.trim().to_ascii_lowercase();
                let part_type = if mime == "application/pdf" {
                    "document"
                } else {
                    "image"
                };
                input_parts.push(json!({
                    "type": part_type,
                    "data": f.data_base64.trim().replace(['\n', '\r'], ""),
                    "mime_type": mime
                }));
            }
            input_parts.push(json!({ "type": "text", "text": prompt }));

            let req_body = json!({
                "model": cfg.model,
                "input": input_parts,
                "response_format": {
                    "type": "text",
                    "mime_type": "application/json",
                    "schema": schema
                }
            });

            let endpoint = format!("{}/v1beta/interactions", cfg.base_url);
            let resp = client
                .post(&endpoint)
                .header("x-goog-api-key", api_key.unwrap_or_default())
                .header("Api-Revision", "2026-05-20")
                .json(&req_body)
                .send()
                .await
                .map_err(|e| ApiError::Internal(format_reqwest_error(en, "Gemini", &e)))?;

            if !resp.status().is_success() {
                let status = resp.status();
                let err_text = resp.text().await.unwrap_or_default();
                return Err(ApiError::Internal(format_provider_http_error(
                    en, "Gemini", status, &err_text,
                )));
            }
            let body_val: Value = resp.json().await.map_err(|_| {
                ApiError::Internal(loc(
                    en,
                    "تعذر قراءة رد Gemini — أعد المحاولة",
                    "Failed to read Gemini response — please retry",
                ))
            })?;
            extract_gemini_text(&body_val).ok_or_else(|| {
                ApiError::Internal(loc(
                    en,
                    "لم يرجع Gemini بيانات JSON صالحة لتحليل المنيو",
                    "Gemini did not return valid menu JSON",
                ))
            })?
        }
        "openai_compatible" => {
            if payload
                .files
                .iter()
                .any(|f| f.mime_type.trim().eq_ignore_ascii_case("application/pdf"))
            {
                return Err(ApiError::Unprocessable(loc(
                    en,
                    "هذا المزوّد يقبل الصور فقط (JPG/PNG/WebP) — حوّل ملف PDF إلى صور أو استخدم Gemini لدعم PDF المباشر",
                    "This provider accepts images only (JPG/PNG/WebP) — convert PDF to images or switch to Gemini for direct PDF support",
                )));
            }
            let mut content_parts: Vec<Value> = vec![json!({ "type": "text", "text": prompt })];
            for f in &payload.files {
                let mime = f.mime_type.trim().to_ascii_lowercase();
                let b64 = f.data_base64.trim().replace(['\n', '\r'], "");
                content_parts.push(json!({
                    "type": "image_url",
                    "image_url": { "url": format!("data:{mime};base64,{b64}") }
                }));
            }
            let req_body = json!({
                "model": cfg.model,
                "messages": [{ "role": "user", "content": content_parts }],
                "response_format": { "type": "json_object" }
            });
            let endpoint = format!("{}/chat/completions", cfg.base_url);
            let resp = client
                .post(&endpoint)
                .bearer_auth(api_key.unwrap_or_default())
                .json(&req_body)
                .send()
                .await
                .map_err(|e| ApiError::Internal(format_reqwest_error(en, "OpenAI", &e)))?;
            if !resp.status().is_success() {
                let status = resp.status();
                let err_text = resp.text().await.unwrap_or_default();
                return Err(ApiError::Internal(format_provider_http_error(
                    en, "OpenAI", status, &err_text,
                )));
            }
            let body_val: Value = resp.json().await.map_err(|_| {
                ApiError::Internal(loc(
                    en,
                    "تعذر قراءة رد المزوّد — أعد المحاولة",
                    "Failed to read provider response — please retry",
                ))
            })?;
            body_val["choices"][0]["message"]["content"]
                .as_str()
                .map(ToString::to_string)
                .ok_or_else(|| {
                    ApiError::Internal(loc(
                        en,
                        "أرجع المزوّد رداً فارغاً",
                        "Provider returned an empty response",
                    ))
                })?
        }
        "ollama" => {
            if payload
                .files
                .iter()
                .any(|f| f.mime_type.trim().eq_ignore_ascii_case("application/pdf"))
            {
                return Err(ApiError::Unprocessable(loc(
                    en,
                    "Ollama المحلي يقبل الصور فقط — التقط صورة للمنيو أو استخدم Gemini لملفات PDF",
                    "Local Ollama accepts images only — capture a photo or use Gemini for PDF files",
                )));
            }
            let images: Vec<String> = payload
                .files
                .iter()
                .map(|f| f.data_base64.trim().replace(['\n', '\r'], ""))
                .collect();
            let req_body = json!({
                "model": cfg.model,
                "stream": false,
                "format": "json",
                "messages": [{
                    "role": "user",
                    "content": prompt,
                    "images": images
                }]
            });
            let endpoint = format!("{}/api/chat", cfg.base_url);
            let resp = client
                .post(&endpoint)
                .json(&req_body)
                .send()
                .await
                .map_err(|e| ApiError::Internal(format_reqwest_error(en, "Ollama", &e)))?;
            if !resp.status().is_success() {
                let status = resp.status();
                let err_text = resp.text().await.unwrap_or_default();
                return Err(ApiError::Internal(format_provider_http_error(
                    en, "Ollama", status, &err_text,
                )));
            }
            let body_val: Value = resp.json().await.map_err(|_| {
                ApiError::Internal(loc(
                    en,
                    "تعذر قراءة رد Ollama المحلي",
                    "Failed to read local Ollama response",
                ))
            })?;
            body_val["message"]["content"]
                .as_str()
                .map(ToString::to_string)
                .ok_or_else(|| {
                    ApiError::Internal(loc(
                        en,
                        "أرجع Ollama رداً فارغاً",
                        "Ollama returned an empty response",
                    ))
                })?
        }
        _ => {
            let hw = cafe_security::activation::read_hardware_fingerprint();
            let mut req = client
                .post(&cfg.base_url)
                .header("X-Injezly-App-Version", state.version)
                .header("X-Injezly-Lang", if en { "en" } else { "ar" })
                .header("X-Injezly-Machine-Code", hw.machine_code)
                .json(&json!({
                    "prompt": prompt,
                    "schema": schema,
                    "ui_lang": if en { "en" } else { "ar" },
                    "files": payload.files.iter().map(|f| json!({
                        "mime_type": f.mime_type,
                        "data_base64": f.data_base64,
                        "filename": f.filename
                    })).collect::<Vec<_>>(),
                    "raw_text": raw_text_trimmed,
                    "language_hint": payload.language_hint
                }));
            if let Some(k) = api_key.or_else(env_proxy_token) {
                req = req.bearer_auth(k);
            }
            let resp = req.send().await.map_err(|e| {
                ApiError::Internal(format_reqwest_error(en, "Injezly AI Proxy", &e))
            })?;
            if !resp.status().is_success() {
                let status = resp.status();
                let err_text = resp.text().await.unwrap_or_default();
                return Err(ApiError::Internal(format_provider_http_error(
                    en,
                    "Injezly AI Proxy",
                    status,
                    &err_text,
                )));
            }
            let text_body = resp.text().await.map_err(|_| {
                ApiError::Internal(loc(
                    en,
                    "تعذر قراءة رد بوابة Injezly AI Proxy",
                    "Failed to read Injezly AI Proxy response",
                ))
            })?;
            if let Ok(wrapped) = serde_json::from_str::<Value>(&text_body) {
                if let Some(inner_text) = wrapped.get("text").and_then(Value::as_str) {
                    inner_text.to_string()
                } else if let Some(inner_data) = wrapped.get("data") {
                    inner_data.to_string()
                } else {
                    text_body
                }
            } else {
                text_body
            }
        }
    };

    let cleaned = strip_code_fences(&raw_json_text);
    let parsed: Value = serde_json::from_str(cleaned).map_err(|_| {
        ApiError::Internal(loc(
            en,
            "تعذر قراءة البيانات المستخرجة من الذكاء الاصطناعي — جرّب صورة أوضح أو أعد المحاولة",
            "Could not parse structured JSON returned by the AI model — try a clearer image or retry",
        ))
    })?;

    Ok(Json(sanitize_ai_json_to_draft(
        &parsed,
        &hints,
        "vision_ai",
        &cfg.provider,
        &cfg.model,
        en,
    )))
}

pub async fn post_commit_menu(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(mut payload): Json<MenuImportCommitInput>,
) -> Result<Json<MenuImportCommitResult>, ApiError> {
    require_owner_or_manager(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

    if auth.0.role == UserRole::BranchManager {
        if payload.branch_ids.is_empty() {
            let assigned = resolve_branch_scope(&auth, None)?;
            payload.branch_ids = vec![assigned];
        } else {
            let mut verified = Vec::with_capacity(payload.branch_ids.len());
            for bid in payload.branch_ids {
                verified.push(resolve_branch_scope(&auth, Some(bid))?);
            }
            payload.branch_ids = verified;
        }
    }

    let result = commit_menu_import(pool, payload).await?;

    for &bid in &result.branch_ids {
        state
            .realtime
            .publish(bid, "catalog_updated", 0, None)
            .await;
    }

    let details = format!(
        "استيراد منيو ذكي: {} فئة جديدة / {} صنف جديد / {} محدّث / {} متخطى / {} مجموعة إضافات جديدة",
        result.categories_created,
        result.products_created,
        result.products_updated,
        result.products_skipped,
        result.modifier_groups_created
    );
    let _ = log_activity(pool, auth.0.id, "استيراد منيو ذكي", Some(&details), None).await;

    Ok(Json(result))
}
