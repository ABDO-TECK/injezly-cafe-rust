use crate::error::ApiError;
use crate::remote_access::{
    classify_client_ip, enforce_remote_access_for_role, extract_client_ip, load_remote_policy,
};
use crate::AppState;
use axum::extract::{ConnectInfo, FromRequestParts, State};
use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use cafe_db::auth_repo::{
    check_email_taken_by_other, create_session, delete_all_user_sessions,
    delete_other_user_sessions, delete_session, find_active_user_by_username, find_session_user,
    find_user_password_hash, get_user_profile, list_branches_for_user, log_activity,
    update_user_password, update_user_profile_info, AuthUser, BranchSummary, UserProfilePayload,
};
use cafe_db::system_repo::{
    activate_system, apply_clock_unlock_key, apply_signed_license, check_and_update_clock_v2,
    evaluate_or_provision_license, LicenseApplyError, LicenseEvaluation,
};
use cafe_domain::UserRole;
use cafe_security::activation::{
    generate_serial, read_hardware_fingerprint_for_paths, verify_serial_constant_time,
};
use cafe_security::anchors::{
    read_merged_external_anchors, reset_external_anchors_clock, write_external_anchors,
};
use cafe_security::clock::ClockVerdict;
use cafe_security::hardware::HardwareFingerprint;
use cafe_security::license::{
    extract_serial_from_input, is_v2_serial_prefix, unix_to_utc, verify_signed_license,
};
use cafe_security::password::{hash_password, verify_password};
use cafe_security::tokens::{generate_session_token, hash_session_token};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration as StdDuration, Instant};

pub const SESSION_COOKIE_NAME: &str = "injezly_session";

pub fn role_redirect_path(role: UserRole) -> &'static str {
    match role {
        UserRole::Owner => "/admin",
        UserRole::BranchManager => "/branch-manager",
        UserRole::Cashier => "/cashier",
        UserRole::Waiter => "/waiter",
        UserRole::Employee => "/employee",
    }
}

pub(crate) async fn verify_password_async(
    plain: String,
    stored_hash: String,
) -> Result<cafe_security::password::VerifyOutcome, ApiError> {
    tokio::task::spawn_blocking(move || verify_password(&plain, &stored_hash))
        .await
        .map_err(|e| ApiError::Internal(format!("password verification task failed: {e}")))?
        .map_err(|e| ApiError::Internal(e.to_string()))
}

pub(crate) async fn hash_password_async(plain: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || hash_password(&plain))
        .await
        .map_err(|e| ApiError::Internal(format!("password hashing task failed: {e}")))?
        .map_err(|e| ApiError::Internal(e.to_string()))
}

pub(crate) fn extract_token_from_headers(headers: &HeaderMap) -> Option<String> {
    if let Some(auth) = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(token) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            let trimmed = token.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }

    if let Some(cookie_hdr) = headers.get(COOKIE).and_then(|v| v.to_str().ok()) {
        for pair in cookie_hdr.split(';') {
            let trimmed = pair.trim();
            if let Some(val) = trimmed.strip_prefix("injezly_session=") {
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }

    None
}

#[derive(Debug, Clone, Copy)]
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let peer_ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip());
        Ok(Self(extract_client_ip(peer_ip, &parts.headers)))
    }
}

pub struct AuthenticatedUser(pub AuthUser);

impl AuthenticatedUser {
    pub fn require_role(&self, expected: UserRole) -> Result<(), ApiError> {
        if self.0.role == expected {
            Ok(())
        } else {
            Err(ApiError::Forbidden(
                "ليس لديك صلاحية للوصول إلى هذا المورد".to_string(),
            ))
        }
    }

    pub fn require_branch_id(&self) -> Result<i64, ApiError> {
        self.0
            .branch_id
            .ok_or_else(|| ApiError::Forbidden("هذا الحساب غير مرتبط بأي فرع نشط".to_string()))
    }
}

pub async fn get_cached_hardware_fingerprint(
    state: &AppState,
    force_refresh: bool,
) -> HardwareFingerprint {
    let use_cache = !force_refresh && !cfg!(test);
    if use_cache {
        let guard = state.hw_cache.read().await;
        if let Some((captured_at, ref fp)) = *guard {
            if captured_at.elapsed() < StdDuration::from_secs(60) {
                return fp.clone();
            }
        }
    }
    let install_dir = state.install_dir.clone();
    let data_dir = state.data_dir.clone();
    let fp = read_hardware_fingerprint_for_paths(&install_dir, &data_dir);
    if !cfg!(test) {
        let mut guard = state.hw_cache.write().await;
        *guard = Some((Instant::now(), fp.clone()));
    }
    fp
}

pub async fn probe_network_utc() -> Option<i64> {
    let client = reqwest::Client::builder()
        .timeout(StdDuration::from_secs(4))
        .build()
        .ok()?;
    for url in ["https://www.cloudflare.com", "https://www.google.com"] {
        if let Ok(resp) = client.head(url).send().await {
            if let Some(date_hdr) = resp.headers().get(reqwest::header::DATE) {
                if let Ok(s) = date_hdr.to_str() {
                    if let Ok(dt) = DateTime::parse_from_rfc2822(s.trim()) {
                        return Some(dt.with_timezone(&Utc).timestamp());
                    }
                }
            }
        }
    }
    None
}

async fn current_now_and_drift(state: &AppState) -> (i64, i64, Option<i64>, i64) {
    let guard = state.clock_runtime.read().await;
    let now_unix = guard
        .test_now_unix_override
        .unwrap_or_else(|| Utc::now().timestamp());
    let live_drift = guard.test_live_drift_override.unwrap_or_else(|| {
        let wall_elapsed = now_unix.saturating_sub(guard.boot_wall_unix);
        let mono_elapsed = guard.boot_mono.elapsed().as_secs() as i64;
        wall_elapsed.saturating_sub(mono_elapsed)
    });
    let cached_ntp = guard.last_ntp_utc.and_then(|(at, ts)| {
        if at.elapsed() < StdDuration::from_secs(1800) {
            Some(ts.saturating_add(at.elapsed().as_secs() as i64))
        } else {
            None
        }
    });
    (now_unix, live_drift, cached_ntp, guard.forward_limit_secs)
}

pub async fn enforce_license_and_clock(
    state: &AppState,
    pool: &PgPool,
) -> Result<LicenseEvaluation, ApiError> {
    let fp = get_cached_hardware_fingerprint(state, false).await;
    let legacy_expected = generate_serial(&fp.processor_id, &fp.hdd_id, &state.activation_salt);
    let anchor = if state.use_external_anchors {
        read_merged_external_anchors(&state.data_dir, &fp)
    } else {
        None
    };

    let (now_unix, live_drift, cached_ntp, forward_limit) = current_now_and_drift(state).await;
    let now_utc = unix_to_utc(now_unix);

    let eval = evaluate_or_provision_license(
        pool,
        &fp,
        &legacy_expected,
        state.is_production,
        anchor.as_ref(),
        now_utc,
        verify_serial_constant_time,
        &state.license_public_key,
    )
    .await?;

    if !eval.activated {
        if let Some(reason) = eval.lock_reason {
            return Err(ApiError::LicenseLocked(reason));
        }
        return Err(ApiError::NotActivated);
    }

    let anchor_max = anchor.as_ref().map(|a| a.max_seen_utc).unwrap_or(0);
    let verdict = check_and_update_clock_v2(
        pool,
        now_unix,
        anchor_max,
        live_drift,
        cached_ntp,
        forward_limit,
    )
    .await?;
    {
        let mut guard = state.clock_runtime.write().await;
        guard.last_verdict = verdict.clone();
    }

    if !verdict.is_valid() {
        return Err(ApiError::ClockTamperedDetail(verdict.message_ar()));
    }

    if state.use_external_anchors {
        write_external_anchors(&state.data_dir, &fp, &eval.to_anchor(now_unix));
    }

    Ok(eval)
}

pub async fn bootstrap_license_and_watchdog(state: AppState) {
    if let Some(pool) = state.db.as_ref() {
        let fp = get_cached_hardware_fingerprint(&state, true).await;
        let legacy_expected = generate_serial(&fp.processor_id, &fp.hdd_id, &state.activation_salt);
        let anchor = if state.use_external_anchors {
            read_merged_external_anchors(&state.data_dir, &fp)
        } else {
            None
        };
        let (now_unix, _, _, _) = current_now_and_drift(&state).await;
        if let Ok(eval) = evaluate_or_provision_license(
            pool,
            &fp,
            &legacy_expected,
            state.is_production,
            anchor.as_ref(),
            unix_to_utc(now_unix),
            verify_serial_constant_time,
            &state.license_public_key,
        )
        .await
        {
            if state.use_external_anchors {
                write_external_anchors(&state.data_dir, &fp, &eval.to_anchor(now_unix));
            }
        }
    }
    spawn_security_watchdog(state);
}

pub fn spawn_security_watchdog(state: AppState) {
    tokio::spawn(async move {
        let mut tick: u64 = 0;
        let mut last_locked_reason: Option<String> = None;
        loop {
            tokio::time::sleep(StdDuration::from_secs(30)).await;
            tick = tick.wrapping_add(1);
            let Some(pool) = state.db.as_ref() else {
                continue;
            };

            // Refresh network UTC every ~15 minutes (30 * 30s) or on first tick
            if tick == 1 || tick.is_multiple_of(30) {
                if let Some(net_utc) = probe_network_utc().await {
                    let mut guard = state.clock_runtime.write().await;
                    guard.last_ntp_utc = Some((Instant::now(), net_utc));
                }
            }

            let force_hw = tick.is_multiple_of(2);
            let fp = get_cached_hardware_fingerprint(&state, force_hw).await;
            let legacy_expected =
                generate_serial(&fp.processor_id, &fp.hdd_id, &state.activation_salt);
            let anchor = if state.use_external_anchors {
                read_merged_external_anchors(&state.data_dir, &fp)
            } else {
                None
            };
            let (now_unix, live_drift, cached_ntp, forward_limit) =
                current_now_and_drift(&state).await;

            let lock_reason = match evaluate_or_provision_license(
                pool,
                &fp,
                &legacy_expected,
                state.is_production,
                anchor.as_ref(),
                unix_to_utc(now_unix),
                verify_serial_constant_time,
                &state.license_public_key,
            )
            .await
            {
                Ok(eval) if !eval.activated => Some(eval.license_mode),
                Ok(eval) => {
                    let anchor_max = anchor.as_ref().map(|a| a.max_seen_utc).unwrap_or(0);
                    match check_and_update_clock_v2(
                        pool,
                        now_unix,
                        anchor_max,
                        live_drift,
                        cached_ntp,
                        forward_limit,
                    )
                    .await
                    {
                        Ok(verdict) => {
                            {
                                let mut guard = state.clock_runtime.write().await;
                                guard.last_verdict = verdict.clone();
                            }
                            if !verdict.is_valid() {
                                Some(format!("clock:{}", verdict.code()))
                            } else {
                                if state.use_external_anchors {
                                    write_external_anchors(
                                        &state.data_dir,
                                        &fp,
                                        &eval.to_anchor(now_unix),
                                    );
                                }
                                None
                            }
                        }
                        Err(_) => None,
                    }
                }
                Err(_) => None,
            };

            if let Some(reason) = lock_reason {
                if last_locked_reason.as_deref() != Some(reason.as_str()) {
                    state
                        .realtime
                        .publish_global("security_locked", 0, Some(&reason))
                        .await;
                    last_locked_reason = Some(reason);
                }
            } else {
                last_locked_reason = None;
            }
        }
    });
}

impl FromRequestParts<AppState> for AuthenticatedUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

        let _ = enforce_license_and_clock(state, pool).await?;

        let raw_token = extract_token_from_headers(&parts.headers)
            .ok_or_else(|| ApiError::Unauthorized("يجب تسجيل الدخول أولاً".to_string()))?;
        let token_hash = hash_session_token(&raw_token);

        let user = find_session_user(pool, &token_hash)
            .await?
            .ok_or_else(|| ApiError::Unauthorized("انتهت صلاحية الجلسة أو غير صالحة".to_string()))?;

        let peer_ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip());
        let client_ip = extract_client_ip(peer_ip, &parts.headers);
        let policy = load_remote_policy(state).await?;
        let origin = classify_client_ip(client_ip, &policy.custom_cidrs);
        enforce_remote_access_for_role(
            origin,
            &policy,
            user.role,
            &parts.method,
            parts.uri.path(),
        )?;

        Ok(Self(user))
    }
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub user: AuthUser,
    pub token: String,
    pub redirect_path: &'static str,
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let policy = load_remote_policy(&state).await?;
    let origin = classify_client_ip(client_ip, &policy.custom_cidrs);
    if origin.is_remote() && !policy.settings.remote_access_enabled {
        return Err(ApiError::Forbidden(
            "الوصول عن بُعد غير مُفعّل من إعدادات المالك".to_string(),
        ));
    }

    let client_ip_str = client_ip.to_string();
    let username = payload.username.trim();
    let username_lower = username.to_ascii_lowercase();
    let ip_rate_key = format!("ip:{client_ip_str}");
    let user_rate_key = format!("user:{client_ip_str}:{username_lower}");

    if state.login_limiter.is_blocked(&ip_rate_key).await
        || (!username_lower.is_empty() && state.login_limiter.is_blocked(&user_rate_key).await)
    {
        return Err(ApiError::TooManyRequests(
            "لقد تجاوزت عدد المحاولات المسموح بها. يرجى الانتظار دقيقة واحدة.".to_string(),
        ));
    }

    if username.is_empty() || payload.password.is_empty() {
        return Err(ApiError::Unprocessable(
            "اسم المستخدم وكلمة المرور مطلوبان".to_string(),
        ));
    }

    let Some(record) = find_active_user_by_username(pool, username).await? else {
        state.login_limiter.record_failure(&ip_rate_key).await;
        state.login_limiter.record_failure(&user_rate_key).await;
        return Err(ApiError::Unauthorized(
            "اسم المستخدم أو كلمة المرور غير صحيحة".to_string(),
        ));
    };

    let verification =
        verify_password_async(payload.password.clone(), record.password.clone()).await?;

    if !verification.valid {
        state.login_limiter.record_failure(&ip_rate_key).await;
        state.login_limiter.record_failure(&user_rate_key).await;
        return Err(ApiError::Unauthorized(
            "اسم المستخدم أو كلمة المرور غير صحيحة".to_string(),
        ));
    }

    if verification.needs_rehash {
        if let Ok(upgraded) = hash_password_async(payload.password.clone()).await {
            let _ = update_user_password(pool, record.id, &upgraded).await;
        }
    }

    let user = record
        .into_auth_user()
        .ok_or_else(|| ApiError::Internal("دور المستخدم غير معروف".to_string()))?;

    if origin.is_remote() {
        if let Err(err) = enforce_remote_access_for_role(
            origin,
            &policy,
            user.role,
            &axum::http::Method::POST,
            "/api/v1/auth/login",
        ) {
            let role_detail = format!("الدور: {}", user.role.as_str());
            let _ = log_activity(
                pool,
                user.id,
                "محاولة دخول عن بُعد مرفوضة",
                Some(&role_detail),
                Some(&client_ip_str),
            )
            .await;
            return Err(err);
        }
    }

    state.login_limiter.clear(&ip_rate_key).await;
    state.login_limiter.clear(&user_rate_key).await;

    let raw_token = generate_session_token();
    let token_hash = hash_session_token(&raw_token);
    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok());
    let _ = create_session(pool, user.id, &token_hash, Some(&client_ip_str), ua, 12).await?;
    let login_source = if origin.is_remote() {
        "دخول عن بُعد عبر VPN"
    } else {
        "عبر نظام Rust"
    };
    let _ = log_activity(
        pool,
        user.id,
        "تسجيل دخول",
        Some(login_source),
        Some(&client_ip_str),
    )
    .await;

    let is_https = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("https"));
    let secure_attr = if state.is_production || is_https {
        "; Secure"
    } else {
        ""
    };
    let cookie_val = format!(
        "{SESSION_COOKIE_NAME}={raw_token}; HttpOnly; SameSite=Lax; Path=/; Max-Age=43200{secure_attr}"
    );
    let mut resp_headers = HeaderMap::new();
    if let Ok(hv) = HeaderValue::from_str(&cookie_val) {
        resp_headers.insert(SET_COOKIE, hv);
    }

    let redirect_path = role_redirect_path(user.role);
    Ok((
        StatusCode::OK,
        resp_headers,
        Json(LoginResponse {
            user,
            token: raw_token,
            redirect_path,
        }),
    ))
}

#[derive(Serialize)]
pub struct LogoutResponse {
    pub success: bool,
}

pub async fn logout(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let client_ip_str = client_ip.to_string();
    if let Some(raw_token) = extract_token_from_headers(&headers) {
        let token_hash = hash_session_token(&raw_token);
        let revoked_user_id = if let Ok(Some(user)) = find_session_user(pool, &token_hash).await {
            let _ = log_activity(
                pool,
                user.id,
                "تسجيل خروج",
                Some("عبر نظام Rust"),
                Some(&client_ip_str),
            )
            .await;
            Some(user.id)
        } else {
            None
        };
        delete_session(pool, &token_hash).await?;
        if let Some(uid) = revoked_user_id {
            state
                .realtime
                .publish_global("session_revoked", uid, Some("logout"))
                .await;
        }
    }

    let mut resp_headers = HeaderMap::new();
    if let Ok(hv) = HeaderValue::from_str(&format!(
        "{SESSION_COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0"
    )) {
        resp_headers.insert(SET_COOKIE, hv);
    }

    Ok((
        StatusCode::OK,
        resp_headers,
        Json(LogoutResponse { success: true }),
    ))
}

#[derive(Serialize)]
pub struct MeResponse {
    pub user: AuthUser,
    pub redirect_path: &'static str,
    pub access_mode: &'static str,
    pub remote_read_only: bool,
    pub client_ip: String,
}

pub async fn me(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    auth: AuthenticatedUser,
) -> Result<Json<MeResponse>, ApiError> {
    let policy = load_remote_policy(&state).await?;
    let origin = classify_client_ip(client_ip, &policy.custom_cidrs);
    let access_mode = origin.as_str();
    let remote_read_only = origin.is_remote() && policy.settings.remote_read_only;
    let redirect_path = role_redirect_path(auth.0.role);
    Ok(Json(MeResponse {
        user: auth.0,
        redirect_path,
        access_mode,
        remote_read_only,
        client_ip: client_ip.to_string(),
    }))
}

#[derive(Serialize)]
pub struct ActivationStatusResponse {
    pub activated: bool,
    pub license_mode: String,
    pub plan_code: String,
    pub plan_label_ar: String,
    pub plan_label_en: String,
    pub machine_code: String,
    pub processor_id: String,
    pub hdd_id: String,
    pub install_volume_id: String,
    pub data_volume_id: String,
    pub expires_at: Option<String>,
    pub days_remaining: Option<i64>,
    pub trial_used: bool,
    pub lock_reason: Option<String>,
    pub clock_status: String,
    pub clock_message: Option<String>,
    pub clock_diff_secs: i64,
}

fn build_activation_response(
    eval: LicenseEvaluation,
    verdict: &ClockVerdict,
) -> ActivationStatusResponse {
    ActivationStatusResponse {
        activated: eval.activated,
        license_mode: eval.license_mode,
        plan_code: eval.plan_code,
        plan_label_ar: eval.plan_label_ar,
        plan_label_en: eval.plan_label_en,
        machine_code: eval.machine_code,
        processor_id: eval.processor_id,
        hdd_id: eval.hdd_id,
        install_volume_id: eval.install_volume_id,
        data_volume_id: eval.data_volume_id,
        expires_at: eval.expires_at.map(|d| d.to_rfc3339()),
        days_remaining: eval.days_remaining,
        trial_used: eval.trial_used,
        lock_reason: eval.lock_reason,
        clock_status: verdict.code().to_string(),
        clock_message: if verdict.is_valid() {
            None
        } else {
            Some(verdict.message_ar())
        },
        clock_diff_secs: verdict.diff_secs(),
    }
}

pub async fn get_activation_status(
    State(state): State<AppState>,
) -> Result<Json<ActivationStatusResponse>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let fp = get_cached_hardware_fingerprint(&state, false).await;
    let legacy_expected = generate_serial(&fp.processor_id, &fp.hdd_id, &state.activation_salt);
    let anchor = if state.use_external_anchors {
        read_merged_external_anchors(&state.data_dir, &fp)
    } else {
        None
    };
    let (now_unix, live_drift, cached_ntp, forward_limit) = current_now_and_drift(&state).await;

    let eval = evaluate_or_provision_license(
        pool,
        &fp,
        &legacy_expected,
        state.is_production,
        anchor.as_ref(),
        unix_to_utc(now_unix),
        verify_serial_constant_time,
        &state.license_public_key,
    )
    .await?;

    let anchor_max = anchor.as_ref().map(|a| a.max_seen_utc).unwrap_or(0);
    let verdict = check_and_update_clock_v2(
        pool,
        now_unix,
        anchor_max,
        live_drift,
        cached_ntp,
        forward_limit,
    )
    .await?;

    if state.use_external_anchors && verdict.is_valid() {
        write_external_anchors(&state.data_dir, &fp, &eval.to_anchor(now_unix));
    }

    Ok(Json(build_activation_response(eval, &verdict)))
}

#[derive(Deserialize)]
pub struct ActivateRequest {
    pub serial_key: String,
}

fn map_apply_err(err: LicenseApplyError) -> ApiError {
    match err {
        LicenseApplyError::KeyAlreadyUsed => ApiError::Conflict(err.to_string()),
        LicenseApplyError::WrongKeyKind
        | LicenseApplyError::ExpiredClockUnlockKey
        | LicenseApplyError::MachineMismatch => ApiError::Unprocessable(err.to_string()),
        LicenseApplyError::Database(e) => ApiError::from(e),
    }
}

async fn apply_serial_for_machine(
    state: &AppState,
    pool: &PgPool,
    raw_input: &str,
) -> Result<ActivationStatusResponse, ApiError> {
    let fp = get_cached_hardware_fingerprint(state, true).await;
    let anchor = if state.use_external_anchors {
        read_merged_external_anchors(&state.data_dir, &fp)
    } else {
        None
    };
    let (now_unix, live_drift, cached_ntp, forward_limit) = current_now_and_drift(state).await;
    let now_utc = unix_to_utc(now_unix);

    let extracted = extract_serial_from_input(raw_input);
    if is_v2_serial_prefix(&extracted) {
        let verified =
            verify_signed_license(&extracted, &fp.machine_code, &state.license_public_key)
                .map_err(|e| ApiError::Unprocessable(e.to_string()))?;
        let eval = apply_signed_license(pool, &fp, &verified, &extracted, anchor.as_ref(), now_utc)
            .await
            .map_err(map_apply_err)?;
        if state.use_external_anchors {
            write_external_anchors(&state.data_dir, &fp, &eval.to_anchor(now_unix));
        }
        let anchor_max = anchor.as_ref().map(|a| a.max_seen_utc).unwrap_or(0);
        let verdict = check_and_update_clock_v2(
            pool,
            now_unix,
            anchor_max,
            live_drift,
            cached_ntp,
            forward_limit,
        )
        .await?;
        state
            .realtime
            .publish_global("license_updated", 0, Some(&eval.plan_code))
            .await;
        return Ok(build_activation_response(eval, &verdict));
    }

    if state.is_production {
        return Err(ApiError::Unprocessable(
            "مفتاح التفعيل غير صالح. يرجى إدخال مفتاح تفعيل رسمي يبدأ بـ INJ2- أو استيراد ملف .injzlic."
                .to_string(),
        ));
    }

    // Legacy HMAC compatibility strictly for non-production tests (stage1..stage24)
    let expected = generate_serial(&fp.processor_id, &fp.hdd_id, &state.activation_salt);
    if !verify_serial_constant_time(&extracted, &expected) {
        return Err(ApiError::Unprocessable(
            "مفتاح التفعيل غير صحيح".to_string(),
        ));
    }
    activate_system(pool, &expected, &fp.processor_id, &fp.hdd_id).await?;
    let eval = evaluate_or_provision_license(
        pool,
        &fp,
        &expected,
        false,
        None,
        now_utc,
        verify_serial_constant_time,
        &state.license_public_key,
    )
    .await?;
    Ok(build_activation_response(eval, &ClockVerdict::Valid))
}

async fn enforce_remote_license_write_allowed(
    state: &AppState,
    client_ip: IpAddr,
) -> Result<(), ApiError> {
    let policy = load_remote_policy(state).await?;
    let origin = classify_client_ip(client_ip, &policy.custom_cidrs);
    if origin.is_remote()
        && (!policy.settings.remote_access_enabled || policy.settings.remote_read_only)
    {
        return Err(ApiError::Forbidden(
            "لا يُسمح بتعديل التفعيل أو الوقت عن بُعد في الوضع الحالي".to_string(),
        ));
    }
    Ok(())
}

pub async fn post_activate(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    Json(payload): Json<ActivateRequest>,
) -> Result<Json<ActivationStatusResponse>, ApiError> {
    enforce_remote_license_write_allowed(&state, client_ip).await?;
    let rate_key = format!("act:{client_ip}");
    if state.login_limiter.is_blocked(&rate_key).await {
        return Err(ApiError::TooManyRequests(
            "تم تجاوز عدد محاولات التفعيل المسموح بها. يرجى الانتظار دقيقة واحدة.".to_string(),
        ));
    }
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    match apply_serial_for_machine(&state, pool, &payload.serial_key).await {
        Ok(resp) => {
            state.login_limiter.clear(&rate_key).await;
            Ok(Json(resp))
        }
        Err(err) => {
            if matches!(err, ApiError::Unprocessable(_) | ApiError::Conflict(_)) {
                state.login_limiter.record_failure(&rate_key).await;
            }
            Err(err)
        }
    }
}

#[derive(Deserialize)]
pub struct ClockRecheckRequest {
    #[serde(default)]
    pub unlock_code: Option<String>,
}

pub async fn post_clock_recheck(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    body: Option<Json<ClockRecheckRequest>>,
) -> Result<Json<ActivationStatusResponse>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let fp = get_cached_hardware_fingerprint(&state, true).await;
    let now_unix = {
        let g = state.clock_runtime.read().await;
        g.test_now_unix_override
            .unwrap_or_else(|| Utc::now().timestamp())
    };

    if let Some(code) = body
        .and_then(|Json(b)| b.unlock_code)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        enforce_remote_license_write_allowed(&state, client_ip).await?;
        let rate_key = format!("clk:{client_ip}");
        if state.login_limiter.is_blocked(&rate_key).await {
            return Err(ApiError::TooManyRequests(
                "تم تجاوز عدد محاولات فك قفل الوقت المسموح بها. يرجى الانتظار دقيقة واحدة."
                    .to_string(),
            ));
        }
        let verified =
            match verify_signed_license(&code, &fp.machine_code, &state.license_public_key) {
                Ok(v) => v,
                Err(e) => {
                    state.login_limiter.record_failure(&rate_key).await;
                    return Err(ApiError::Unprocessable(e.to_string()));
                }
            };
        if let Err(e) = apply_clock_unlock_key(pool, &fp, &verified, now_unix).await {
            state.login_limiter.record_failure(&rate_key).await;
            return Err(map_apply_err(e));
        }
        state.login_limiter.clear(&rate_key).await;
        if state.use_external_anchors {
            reset_external_anchors_clock(&state.data_dir, &fp, now_unix, verified.key_id);
        }
        {
            let mut guard = state.clock_runtime.write().await;
            guard.boot_wall_unix = now_unix;
            guard.boot_mono = Instant::now();
            guard.last_verdict = ClockVerdict::Valid;
        }
        return get_activation_status(State(state)).await;
    }

    if let Some(net_utc) = probe_network_utc().await {
        let mut guard = state.clock_runtime.write().await;
        guard.last_ntp_utc = Some((Instant::now(), net_utc));
        if now_unix.saturating_sub(net_utc).abs() <= cafe_security::clock::NTP_DRIFT_TOLERANCE_SECS
        {
            guard.boot_wall_unix = now_unix;
            guard.boot_mono = Instant::now();
            guard.last_verdict = ClockVerdict::Valid;
        }
    }

    get_activation_status(State(state)).await
}

pub async fn get_owner_license(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<ActivationStatusResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    get_activation_status(State(state)).await
}

pub async fn post_owner_license_renew(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<ActivateRequest>,
) -> Result<Json<ActivationStatusResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let resp = apply_serial_for_machine(&state, pool, &payload.serial_key).await?;
    let _ = log_activity(
        pool,
        auth.0.id,
        "تجديد أو ترقية ترخيص النظام",
        Some(&format!(
            "الباقة: {} ({})",
            resp.plan_label_ar, resp.plan_code
        )),
        None,
    )
    .await;
    Ok(Json(resp))
}

#[derive(Serialize)]
pub struct OwnerPingResponse {
    pub ok: bool,
    pub role: &'static str,
}

pub async fn owner_ping(auth: AuthenticatedUser) -> Result<Json<OwnerPingResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    Ok(Json(OwnerPingResponse {
        ok: true,
        role: "owner",
    }))
}

#[derive(Serialize)]
pub struct BranchScopeResponse {
    pub ok: bool,
    pub branch_id: i64,
    pub role: UserRole,
}

pub async fn branch_scope_check(
    auth: AuthenticatedUser,
) -> Result<Json<BranchScopeResponse>, ApiError> {
    let branch_id = auth.require_branch_id()?;
    Ok(Json(BranchScopeResponse {
        ok: true,
        branch_id,
        role: auth.0.role,
    }))
}

#[derive(Serialize)]
pub struct BranchesResponse {
    pub branches: Vec<BranchSummary>,
    pub assigned_branch_id: Option<i64>,
}

pub async fn list_branches(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<BranchesResponse>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branches = list_branches_for_user(pool, auth.0.role, auth.0.branch_id).await?;
    Ok(Json(BranchesResponse {
        branches,
        assigned_branch_id: auth.0.branch_id,
    }))
}

pub async fn get_profile(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<UserProfilePayload>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let profile = get_user_profile(pool, auth.0.id)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("الحساب غير موجود أو غير نشط".to_string()))?;
    Ok(Json(profile))
}

#[derive(Deserialize)]
pub struct UpdateProfileRequest {
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
}

pub async fn post_update_profile(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    auth: AuthenticatedUser,
    Json(payload): Json<UpdateProfileRequest>,
) -> Result<Json<UserProfilePayload>, ApiError> {
    let name = payload.name.trim();
    let email = payload.email.trim();
    if name.is_empty() {
        return Err(ApiError::Unprocessable("الاسم الكامل مطلوب".to_string()));
    }
    if email.is_empty() || !email.contains('@') {
        return Err(ApiError::Unprocessable(
            "البريد الإلكتروني غير صالح".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    if check_email_taken_by_other(pool, email, auth.0.id).await? {
        return Err(ApiError::Conflict(
            "البريد الإلكتروني مستخدم بالفعل لحساب آخر".to_string(),
        ));
    }

    let phone = payload
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let client_ip_str = client_ip.to_string();
    update_user_profile_info(pool, auth.0.id, name, email, phone).await?;
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحديث الملف الشخصي",
        Some(&format!("تحديث الاسم/البريد للحساب {}", auth.0.username)),
        Some(&client_ip_str),
    )
    .await;

    let profile = get_user_profile(pool, auth.0.id)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("الحساب غير موجود أو غير نشط".to_string()))?;
    state
        .realtime
        .publish_global("profile_updated", auth.0.id, Some("updated"))
        .await;
    if let Some(bid) = auth.0.branch_id {
        state
            .realtime
            .publish(bid, "staff_updated", auth.0.id, Some("profile_updated"))
            .await;
    }
    Ok(Json(profile))
}

#[derive(Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Serialize)]
pub struct ChangePasswordResponse {
    pub success: bool,
}

pub async fn post_change_password(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<Json<ChangePasswordResponse>, ApiError> {
    let rate_key = format!("chpw:{}", auth.0.id);
    if state.login_limiter.is_blocked(&rate_key).await {
        return Err(ApiError::TooManyRequests(
            "لقد تجاوزت عدد محاولات تغيير كلمة المرور المسموح بها. يرجى الانتظار دقيقة واحدة."
                .to_string(),
        ));
    }

    if payload.new_password.len() < 4 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور الجديدة يجب أن تتكون من 4 أحرف أو أرقام على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let current_hash = find_user_password_hash(pool, auth.0.id)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("الحساب غير موجود أو غير نشط".to_string()))?;

    let ok = verify_password_async(payload.current_password, current_hash).await?;
    if !ok.valid {
        state.login_limiter.record_failure(&rate_key).await;
        return Err(ApiError::Unprocessable(
            "كلمة المرور الحالية غير صحيحة".to_string(),
        ));
    }
    state.login_limiter.clear(&rate_key).await;

    let new_hash = hash_password_async(payload.new_password).await?;
    update_user_password(pool, auth.0.id, &new_hash).await?;

    if let Some(raw_token) = extract_token_from_headers(&headers) {
        let keep_hash = hash_session_token(&raw_token);
        let _ = delete_other_user_sessions(pool, auth.0.id, &keep_hash).await?;
    } else {
        let _ = delete_all_user_sessions(pool, auth.0.id).await?;
    }

    let client_ip_str = client_ip.to_string();
    let _ = log_activity(
        pool,
        auth.0.id,
        "تغيير كلمة المرور",
        Some("تم تغيير كلمة المرور من الملف الشخصي وإنهاء الجلسات الأخرى"),
        Some(&client_ip_str),
    )
    .await;

    state
        .realtime
        .publish_global("session_revoked", auth.0.id, Some("password_changed"))
        .await;
    state
        .realtime
        .publish_global("profile_updated", auth.0.id, Some("password_changed"))
        .await;

    Ok(Json(ChangePasswordResponse { success: true }))
}
