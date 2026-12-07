use crate::error::ApiError;
use crate::AppState;
use axum::extract::{FromRequestParts, State};
use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use cafe_db::auth_repo::{
    check_email_taken_by_other, create_session, delete_session, find_active_user_by_username,
    find_session_user, find_user_password_hash, get_user_profile, list_branches_for_user,
    log_activity, update_user_password, update_user_profile_info, AuthUser, BranchSummary,
    UserProfilePayload,
};
use cafe_db::system_repo::{
    activate_system, is_system_activated, validate_and_update_monotonic_clock, ClockStatus,
};
use cafe_domain::UserRole;
use cafe_security::activation::{
    generate_serial, read_hardware_fingerprint, verify_serial_constant_time,
};
use cafe_security::password::{hash_password, verify_password};
use cafe_security::tokens::{generate_session_token, hash_session_token};
use chrono::Utc;
use serde::{Deserialize, Serialize};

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

fn extract_client_key(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "local-client".to_string())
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

impl FromRequestParts<AppState> for AuthenticatedUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

        let fp = read_hardware_fingerprint();
        let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, &state.activation_salt);
        let activated = is_system_activated(
            pool,
            &expected_serial,
            &fp.processor_id,
            &fp.hdd_id,
            verify_serial_constant_time,
        )
        .await?;
        if !activated {
            return Err(ApiError::NotActivated);
        }

        let clock = validate_and_update_monotonic_clock(pool, Utc::now().timestamp()).await?;
        if matches!(clock, ClockStatus::RolledBack { .. }) {
            return Err(ApiError::ClockTampered);
        }

        let raw_token = extract_token_from_headers(&parts.headers)
            .ok_or_else(|| ApiError::Unauthorized("يجب تسجيل الدخول أولاً".to_string()))?;
        let token_hash = hash_session_token(&raw_token);

        let user = find_session_user(pool, &token_hash)
            .await?
            .ok_or_else(|| ApiError::Unauthorized("انتهت صلاحية الجلسة أو غير صالحة".to_string()))?;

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
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let client_key = extract_client_key(&headers);

    if state.login_limiter.is_blocked(&client_key).await {
        return Err(ApiError::TooManyRequests(
            "لقد تجاوزت عدد المحاولات المسموح بها. يرجى الانتظار دقيقة واحدة.".to_string(),
        ));
    }

    let username = payload.username.trim();
    if username.is_empty() || payload.password.is_empty() {
        return Err(ApiError::Unprocessable(
            "اسم المستخدم وكلمة المرور مطلوبان".to_string(),
        ));
    }

    let Some(record) = find_active_user_by_username(pool, username).await? else {
        state.login_limiter.record_failure(&client_key).await;
        return Err(ApiError::Unauthorized(
            "اسم المستخدم أو كلمة المرور غير صحيحة".to_string(),
        ));
    };

    let verification = verify_password(&payload.password, &record.password)
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    if !verification.valid {
        state.login_limiter.record_failure(&client_key).await;
        return Err(ApiError::Unauthorized(
            "اسم المستخدم أو كلمة المرور غير صحيحة".to_string(),
        ));
    }

    if verification.needs_rehash {
        if let Ok(upgraded) = hash_password(&payload.password) {
            let _ = update_user_password(pool, record.id, &upgraded).await;
        }
    }

    let user = record
        .into_auth_user()
        .ok_or_else(|| ApiError::Internal("دور المستخدم غير معروف".to_string()))?;

    state.login_limiter.clear(&client_key).await;

    let raw_token = generate_session_token();
    let token_hash = hash_session_token(&raw_token);
    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok());
    let _ = create_session(pool, user.id, &token_hash, Some(&client_key), ua, 12).await?;
    let _ = log_activity(
        pool,
        user.id,
        "تسجيل دخول",
        Some("عبر نظام Rust"),
        Some(&client_key),
    )
    .await;

    let secure_attr = if state.is_production { "; Secure" } else { "" };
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
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    if let Some(raw_token) = extract_token_from_headers(&headers) {
        let token_hash = hash_session_token(&raw_token);
        if let Ok(Some(user)) = find_session_user(pool, &token_hash).await {
            let _ = log_activity(
                pool,
                user.id,
                "تسجيل خروج",
                Some("عبر نظام Rust"),
                Some(&extract_client_key(&headers)),
            )
            .await;
        }
        delete_session(pool, &token_hash).await?;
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
}

pub async fn me(auth: AuthenticatedUser) -> Json<MeResponse> {
    let redirect_path = role_redirect_path(auth.0.role);
    Json(MeResponse {
        user: auth.0,
        redirect_path,
    })
}

#[derive(Serialize)]
pub struct ActivationStatusResponse {
    pub activated: bool,
    pub processor_id: String,
    pub hdd_id: String,
}

pub async fn get_activation_status(
    State(state): State<AppState>,
) -> Result<Json<ActivationStatusResponse>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let fp = read_hardware_fingerprint();
    let expected = generate_serial(&fp.processor_id, &fp.hdd_id, &state.activation_salt);
    let activated = is_system_activated(
        pool,
        &expected,
        &fp.processor_id,
        &fp.hdd_id,
        verify_serial_constant_time,
    )
    .await?;

    Ok(Json(ActivationStatusResponse {
        activated,
        processor_id: fp.processor_id,
        hdd_id: fp.hdd_id,
    }))
}

#[derive(Deserialize)]
pub struct ActivateRequest {
    pub serial_key: String,
}

pub async fn post_activate(
    State(state): State<AppState>,
    Json(payload): Json<ActivateRequest>,
) -> Result<Json<ActivationStatusResponse>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let fp = read_hardware_fingerprint();
    let expected = generate_serial(&fp.processor_id, &fp.hdd_id, &state.activation_salt);

    if !verify_serial_constant_time(&payload.serial_key, &expected) {
        return Err(ApiError::Unprocessable(
            "مفتاح التفعيل غير صحيح".to_string(),
        ));
    }

    activate_system(pool, &expected, &fp.processor_id, &fp.hdd_id).await?;
    Ok(Json(ActivationStatusResponse {
        activated: true,
        processor_id: fp.processor_id,
        hdd_id: fp.hdd_id,
    }))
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
    auth: AuthenticatedUser,
    headers: HeaderMap,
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

    update_user_profile_info(pool, auth.0.id, name, email, phone).await?;
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحديث الملف الشخصي",
        Some(&format!("تحديث الاسم/البريد للحساب {}", auth.0.username)),
        Some(&extract_client_key(&headers)),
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
    auth: AuthenticatedUser,
    headers: HeaderMap,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<Json<ChangePasswordResponse>, ApiError> {
    if payload.new_password.len() < 8 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور الجديدة يجب أن تتكون من 8 أحرف على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let current_hash = find_user_password_hash(pool, auth.0.id)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("الحساب غير موجود أو غير نشط".to_string()))?;

    let ok = verify_password(&payload.current_password, &current_hash)
        .map_err(|_| ApiError::Internal("تعذر التحقق من كلمة المرور الحالية".to_string()))?;
    if !ok.valid {
        return Err(ApiError::Unprocessable(
            "كلمة المرور الحالية غير صحيحة".to_string(),
        ));
    }

    let new_hash = hash_password(&payload.new_password)
        .map_err(|_| ApiError::Internal("تعذر تشفير كلمة المرور الجديدة".to_string()))?;
    update_user_password(pool, auth.0.id, &new_hash).await?;

    let _ = log_activity(
        pool,
        auth.0.id,
        "تغيير كلمة المرور",
        Some("تم تغيير كلمة المرور من الملف الشخصي"),
        Some(&extract_client_key(&headers)),
    )
    .await;

    state
        .realtime
        .publish_global("profile_updated", auth.0.id, Some("password_changed"))
        .await;

    Ok(Json(ChangePasswordResponse { success: true }))
}
