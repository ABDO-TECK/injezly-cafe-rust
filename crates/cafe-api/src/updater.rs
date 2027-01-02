use crate::auth::AuthenticatedUser;
use crate::error::ApiError;
use crate::AppState;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::Json;
use cafe_db::auth_repo::log_activity;
use cafe_db::system_repo::{get_system_setting_value, upsert_system_setting_value};
use cafe_domain::UserRole;
use cafe_security::backup::{decrypt_secret_string, encrypt_secret_string};
use cafe_updater::applier::{launch_staged_update, ApplyLaunchResult};
use cafe_updater::client::{
    download_and_stage_update, fetch_update_check, validate_download_filename, validate_feed_url,
    validate_github_repo, UpdateFeedConfig,
};
use cafe_updater::manifest::{
    default_channel_for_version, StagedUpdateInfo, UpdateChannel, UpdateCheckResult,
};
use cafe_updater::patch::{
    apply_delta_patch_to_staging, stage_app_bundle_diff, validate_version_segment,
};
use cafe_updater::UpdaterError;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::fs;
use std::path::Path;
use std::time::Duration;

const DEFAULT_GITHUB_REPO: &str = "ABDO-TECK/injezly-cafe-rust";

const KEY_CHANNEL: &str = "update_channel";
const KEY_GITHUB_REPO: &str = "update_github_repo";
const KEY_CUSTOM_FEED_URL: &str = "update_custom_feed_url";
const KEY_GITHUB_TOKEN: &str = "update_github_token";
const KEY_AUTO_CHECK: &str = "update_auto_check";
const KEY_LAST_CHECKED_AT: &str = "update_last_checked_at";

fn map_updater_err(err: UpdaterError) -> ApiError {
    match err {
        UpdaterError::Config(msg) | UpdaterError::InvalidPath(msg) | UpdaterError::Patch(msg) => {
            ApiError::Unprocessable(msg)
        }
        other => ApiError::Internal(other.to_string()),
    }
}

fn is_delta_patch_archive(path: &Path, raw_name: &str) -> bool {
    if raw_name.to_ascii_lowercase().ends_with(".injzpatch") {
        return true;
    }
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return false;
    };
    let found = zip.by_name("patch-meta.json").is_ok();
    drop(zip);
    found
}

#[derive(Serialize)]
pub struct UpdateConfigResponse {
    pub current_version: &'static str,
    pub channel: UpdateChannel,
    pub github_repo: String,
    pub custom_feed_url: String,
    pub has_github_token: bool,
    pub auto_check: bool,
    pub last_checked_at: Option<String>,
    pub staged: Option<StagedUpdateInfo>,
    pub install_dir: String,
    pub updates_dir: String,
}

#[derive(Deserialize)]
pub struct UpdateConfigPayload {
    pub channel: Option<String>,
    pub github_repo: Option<String>,
    pub custom_feed_url: Option<String>,
    pub github_token: Option<String>,
    pub auto_check: Option<bool>,
}

#[derive(Deserialize, Default)]
pub struct UpdateActionPayload {
    pub channel: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct StageLocalQuery {
    pub filename: Option<String>,
    pub target_version: Option<String>,
}

fn read_staged_info(updates_dir: &Path) -> Option<StagedUpdateInfo> {
    let meta_path = updates_dir.join("staged").join("staged-meta.json");
    let bytes = fs::read(meta_path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn secret_master_key(state: &AppState) -> String {
    std::env::var("CAFE_SECRET_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| state.activation_salt.clone())
}

async fn load_feed_config(
    pool: &PgPool,
    state: &AppState,
) -> Result<(UpdateFeedConfig, Option<String>), ApiError> {
    let current_version = state.version;
    let ch_raw = get_system_setting_value(pool, KEY_CHANNEL).await?;
    let channel = ch_raw
        .as_deref()
        .and_then(UpdateChannel::parse)
        .unwrap_or_else(|| default_channel_for_version(current_version));

    let github_repo = get_system_setting_value(pool, KEY_GITHUB_REPO)
        .await?
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_string());

    let custom_feed_url = get_system_setting_value(pool, KEY_CUSTOM_FEED_URL)
        .await?
        .unwrap_or_default();

    let raw_token = get_system_setting_value(pool, KEY_GITHUB_TOKEN)
        .await?
        .unwrap_or_default();
    let github_token = if raw_token.trim().starts_with("INJZSEC1:") {
        decrypt_secret_string(&raw_token, &secret_master_key(state)).unwrap_or_default()
    } else {
        raw_token
    };

    let auto_check = get_system_setting_value(pool, KEY_AUTO_CHECK)
        .await?
        .map(|v| !v.eq_ignore_ascii_case("false") && v != "0")
        .unwrap_or(true);

    let last_checked_at = get_system_setting_value(pool, KEY_LAST_CHECKED_AT).await?;

    Ok((
        UpdateFeedConfig {
            channel,
            github_repo,
            custom_feed_url,
            github_token,
            auto_check,
        },
        last_checked_at,
    ))
}

fn build_config_response(
    state: &AppState,
    cfg: &UpdateFeedConfig,
    last_checked_at: Option<String>,
) -> UpdateConfigResponse {
    UpdateConfigResponse {
        current_version: state.version,
        channel: cfg.channel,
        github_repo: cfg.github_repo.clone(),
        custom_feed_url: cfg.custom_feed_url.clone(),
        has_github_token: !cfg.github_token.trim().is_empty(),
        auto_check: cfg.auto_check,
        last_checked_at,
        staged: read_staged_info(&state.updates_dir),
        install_dir: state.install_dir.to_string_lossy().to_string(),
        updates_dir: state.updates_dir.to_string_lossy().to_string(),
    }
}

pub async fn get_config(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<UpdateConfigResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (cfg, last_checked_at) = load_feed_config(pool, &state).await?;
    Ok(Json(build_config_response(&state, &cfg, last_checked_at)))
}

pub async fn post_config(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<UpdateConfigPayload>,
) -> Result<Json<UpdateConfigResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (mut cfg, last_checked_at) = load_feed_config(pool, &state).await?;

    if let Some(ch_raw) = payload.channel {
        let parsed = UpdateChannel::parse(&ch_raw).ok_or_else(|| {
            ApiError::Unprocessable("قناة التحديث غير صالحة (beta أو stable)".into())
        })?;
        cfg.channel = parsed;
        upsert_system_setting_value(
            pool,
            KEY_CHANNEL,
            parsed.as_str(),
            "قناة تحديثات النظام النشطة",
        )
        .await?;
    }

    if let Some(repo) = payload.github_repo {
        let trimmed = repo.trim().to_string();
        cfg.github_repo = if trimmed.is_empty() {
            DEFAULT_GITHUB_REPO.to_string()
        } else {
            validate_github_repo(&trimmed).map_err(map_updater_err)?
        };
        upsert_system_setting_value(
            pool,
            KEY_GITHUB_REPO,
            &cfg.github_repo,
            "مستودع تحديثات GitHub",
        )
        .await?;
    }

    if let Some(feed_url) = payload.custom_feed_url {
        cfg.custom_feed_url = validate_feed_url(&feed_url).map_err(map_updater_err)?;
        upsert_system_setting_value(
            pool,
            KEY_CUSTOM_FEED_URL,
            &cfg.custom_feed_url,
            "رابط خادم التحديثات المخصص",
        )
        .await?;
    }

    if let Some(token) = payload.github_token {
        let trimmed = token.trim().to_string();
        cfg.github_token = trimmed.clone();
        let stored_value = if trimmed.is_empty() {
            String::new()
        } else {
            encrypt_secret_string(&trimmed, &secret_master_key(&state))
                .map_err(|e| ApiError::Internal(format!("فشل تشفير رمز التحديثات: {e}")))?
        };
        upsert_system_setting_value(
            pool,
            KEY_GITHUB_TOKEN,
            &stored_value,
            "رمز وصول القراءة للتحديثات (مشفر AES-256-GCM)",
        )
        .await?;
    }

    if let Some(auto) = payload.auto_check {
        cfg.auto_check = auto;
        upsert_system_setting_value(
            pool,
            KEY_AUTO_CHECK,
            if auto { "true" } else { "false" },
            "فحص التحديثات تلقائياً",
        )
        .await?;
    }

    let _ = log_activity(
        pool,
        auth.0.id,
        "update_config_updated",
        Some(&format!(
            "تحديث إعدادات التحديث إلى قناة {}",
            cfg.channel.as_str()
        )),
        None,
    )
    .await;

    state
        .realtime
        .publish_global("updater_updated", 0, Some("config"))
        .await;

    Ok(Json(build_config_response(&state, &cfg, last_checked_at)))
}

pub async fn post_check(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    body: Option<Json<UpdateActionPayload>>,
) -> Result<Json<UpdateCheckResult>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (mut cfg, _) = load_feed_config(pool, &state).await?;

    if let Some(Json(payload)) = body {
        if let Some(ref ch_raw) = payload.channel {
            if let Some(parsed) = UpdateChannel::parse(ch_raw) {
                cfg.channel = parsed;
            }
        }
    }

    let check = fetch_update_check(state.version, &cfg)
        .await
        .map_err(map_updater_err)?;

    let now_str = chrono::Utc::now().to_rfc3339();
    let _ = upsert_system_setting_value(
        pool,
        KEY_LAST_CHECKED_AT,
        &now_str,
        "آخر وقت لفحص التحديثات",
    )
    .await;

    state
        .realtime
        .publish_global("updater_updated", 0, Some("checked"))
        .await;

    Ok(Json(check))
}

pub async fn post_download(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    body: Option<Json<UpdateActionPayload>>,
) -> Result<Json<StagedUpdateInfo>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (mut cfg, _) = load_feed_config(pool, &state).await?;

    if let Some(Json(payload)) = body {
        if let Some(ref ch_raw) = payload.channel {
            if let Some(parsed) = UpdateChannel::parse(ch_raw) {
                cfg.channel = parsed;
            }
        }
    }

    let check = fetch_update_check(state.version, &cfg)
        .await
        .map_err(map_updater_err)?;

    let staged = download_and_stage_update(
        state.version,
        &check,
        &cfg,
        &state.install_dir,
        &state.updates_dir,
    )
    .await
    .map_err(map_updater_err)?;

    let _ = log_activity(
        pool,
        auth.0.id,
        "update_staged",
        Some(&format!(
            "تم تجهيز التحديث {} -> {} ({} ملف)",
            staged.from_version, staged.target_version, staged.reconstructed_files
        )),
        None,
    )
    .await;

    state
        .realtime
        .publish_global("updater_updated", 0, Some("staged"))
        .await;

    Ok(Json(staged))
}

pub async fn post_stage_local(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<StageLocalQuery>,
    body: Bytes,
) -> Result<Json<StagedUpdateInfo>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    if body.is_empty() {
        return Err(ApiError::Unprocessable("ملف التحديث المرفق فارغ".into()));
    }

    let uploads_dir = state.updates_dir.join("uploads");
    let staging_dir = state.updates_dir.join("staged");
    fs::create_dir_all(&uploads_dir).map_err(|e| ApiError::Internal(e.to_string()))?;

    let raw_name = match query.filename.as_deref() {
        Some(n) if !n.trim().is_empty() => {
            validate_download_filename(n).map_err(map_updater_err)?
        }
        _ => "local-update.bin",
    };
    let uploaded_path = uploads_dir.join(raw_name);
    fs::write(&uploaded_path, &body).map_err(|e| ApiError::Internal(e.to_string()))?;

    let staged = if is_delta_patch_archive(&uploaded_path, raw_name) {
        apply_delta_patch_to_staging(&state.install_dir, &uploaded_path, &staging_dir)
            .map_err(map_updater_err)?
    } else {
        let target_ver = query
            .target_version
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "local-bundle".to_string());
        let safe_target_ver = validate_version_segment(&target_ver)
            .map_err(map_updater_err)?
            .to_string();
        let (cfg, _) = load_feed_config(pool, &state).await?;
        stage_app_bundle_diff(
            &state.install_dir,
            &uploaded_path,
            &safe_target_ver,
            state.version,
            cfg.channel,
            &[],
            &staging_dir,
        )
        .map_err(map_updater_err)?
    };

    let _ = log_activity(
        pool,
        auth.0.id,
        "update_staged_local",
        Some(&format!(
            "تجهيز حزمة تحديث محلية {} ({} ملف)",
            raw_name, staged.reconstructed_files
        )),
        None,
    )
    .await;

    state
        .realtime
        .publish_global("updater_updated", 0, Some("staged_local"))
        .await;

    Ok(Json(staged))
}

pub async fn post_apply(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<ApplyLaunchResult>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

    let relaunch_exe =
        std::env::current_exe().unwrap_or_else(|_| state.install_dir.join("InjezlyCafe.exe"));
    let launched = launch_staged_update(&state.install_dir, &state.updates_dir, &relaunch_exe)
        .map_err(map_updater_err)?;

    let _ = log_activity(
        pool,
        auth.0.id,
        "update_applied",
        Some(&format!(
            "بدء تطبيق التحديث إلى {}",
            launched.target_version
        )),
        None,
    )
    .await;

    state
        .realtime
        .publish_global("updater_updated", 0, Some("applying"))
        .await;

    if let Some(ref slot) = state.restart_tx {
        let slot_clone = slot.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(450)).await;
            if let Ok(mut guard) = slot_clone.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(());
                }
            }
        });
    }

    Ok(Json(launched))
}
