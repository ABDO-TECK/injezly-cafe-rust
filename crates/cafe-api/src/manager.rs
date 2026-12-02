use crate::auth::AuthenticatedUser;
use crate::error::ApiError;
use crate::pos::{resolve_branch_scope, BranchQuery};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use cafe_db::auth_repo::log_activity;
use cafe_db::manager_repo::{
    adjust_inventory as db_adjust_inventory, create_branch_staff as db_create_branch_staff,
    delete_branch_staff as db_delete_branch_staff, get_branch_overview, list_branch_availability,
    list_branch_inventory, list_branch_staff, list_inventory_history,
    reset_branch_staff_password as db_reset_staff_password, set_category_availability,
    set_product_availability, set_variant_availability,
    update_branch_staff as db_update_branch_staff, AdjustInventoryInput, BranchAvailabilityCatalog,
    BranchOverview, CreateBranchStaffInput, InventoryAdjustMode, InventoryHistoryRow,
    InventoryItemRow, StaffMemberRow, UpdateBranchStaffInput,
};
use cafe_domain::UserRole;
use cafe_security::password::hash_password;
use serde::{Deserialize, Serialize};

fn ensure_manager_or_owner(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner | UserRole::BranchManager => Ok(()),
        _ => Err(ApiError::Forbidden(
            "لوحة مدير الفرع مخصصة لمدير الفرع أو المالك فقط".to_string(),
        )),
    }
}

pub async fn get_overview(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<BranchOverview>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let overview = get_branch_overview(pool, branch_id).await?;
    Ok(Json(overview))
}

pub async fn get_inventory(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<InventoryItemRow>>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let items = list_branch_inventory(pool, branch_id).await?;
    Ok(Json(items))
}

#[derive(Deserialize)]
pub struct HistoryQuery {
    pub branch_id: Option<i64>,
    pub limit: Option<i64>,
}

pub async fn get_inventory_history(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<Vec<InventoryHistoryRow>>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let history = list_inventory_history(pool, branch_id, query.limit.unwrap_or(50)).await?;
    Ok(Json(history))
}

#[derive(Deserialize)]
pub struct AdjustInventoryRequest {
    pub branch_id: Option<i64>,
    pub variant_id: i64,
    pub mode: InventoryAdjustMode,
    pub amount: i32,
    pub notes: Option<String>,
}

pub async fn post_adjust_inventory(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<AdjustInventoryRequest>,
) -> Result<Json<InventoryItemRow>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;

    let updated = db_adjust_inventory(
        pool,
        AdjustInventoryInput {
            branch_id,
            user_id: auth.0.id,
            variant_id: payload.variant_id,
            mode: payload.mode,
            amount: payload.amount,
            notes: payload.notes,
        },
    )
    .await?;

    let details = format!(
        "الصنف: {} ({}) -> {}",
        updated.product_name, updated.size, updated.quantity
    );
    let _ = log_activity(pool, auth.0.id, "تعديل مخزون", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "inventory_updated",
            updated.variant_id,
            Some(if updated.quantity > 0 {
                "in_stock"
            } else {
                "out_of_stock"
            }),
        )
        .await;

    Ok(Json(updated))
}

pub async fn get_availability(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<BranchAvailabilityCatalog>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let catalog = list_branch_availability(pool, branch_id).await?;
    Ok(Json(catalog))
}

#[derive(Deserialize)]
pub struct ToggleAvailabilityRequest {
    pub branch_id: Option<i64>,
    pub is_available: bool,
}

#[derive(Serialize)]
pub struct AvailabilityToggleResponse {
    pub id: i64,
    pub branch_id: i64,
    pub is_available: bool,
}

async fn finalize_availability_toggle(
    state: &AppState,
    pool: &sqlx::PgPool,
    user_id: i64,
    branch_id: i64,
    entity_kind: &str,
    entity_id: i64,
    is_available: bool,
) -> Json<AvailabilityToggleResponse> {
    let action = format!("تحديث توفر {entity_kind}");
    let details = format!("المعرف #{entity_id} -> {is_available}");
    let _ = log_activity(pool, user_id, &action, Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            entity_id,
            Some(if is_available {
                "available"
            } else {
                "unavailable"
            }),
        )
        .await;

    Json(AvailabilityToggleResponse {
        id: entity_id,
        branch_id,
        is_available,
    })
}

pub async fn post_category_availability(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(category_id): Path<i64>,
    Json(payload): Json<ToggleAvailabilityRequest>,
) -> Result<Json<AvailabilityToggleResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let next = set_category_availability(
        pool,
        branch_id,
        category_id,
        auth.0.id,
        payload.is_available,
    )
    .await?;

    Ok(finalize_availability_toggle(
        &state,
        pool,
        auth.0.id,
        branch_id,
        "الفئة",
        category_id,
        next,
    )
    .await)
}

pub async fn post_product_availability(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(product_id): Path<i64>,
    Json(payload): Json<ToggleAvailabilityRequest>,
) -> Result<Json<AvailabilityToggleResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let next =
        set_product_availability(pool, branch_id, product_id, auth.0.id, payload.is_available)
            .await?;

    Ok(finalize_availability_toggle(
        &state,
        pool,
        auth.0.id,
        branch_id,
        "المنتج",
        product_id,
        next,
    )
    .await)
}

pub async fn post_variant_availability(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(variant_id): Path<i64>,
    Json(payload): Json<ToggleAvailabilityRequest>,
) -> Result<Json<AvailabilityToggleResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let next =
        set_variant_availability(pool, branch_id, variant_id, auth.0.id, payload.is_available)
            .await?;

    Ok(finalize_availability_toggle(
        &state,
        pool,
        auth.0.id,
        branch_id,
        "الحجم",
        variant_id,
        next,
    )
    .await)
}

pub async fn get_staff(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<StaffMemberRow>>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let staff = list_branch_staff(pool, branch_id).await?;
    Ok(Json(staff))
}

#[derive(Deserialize)]
pub struct CreateStaffRequest {
    pub branch_id: Option<i64>,
    pub username: String,
    pub password: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub role: UserRole,
}

pub async fn post_create_staff(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateStaffRequest>,
) -> Result<(StatusCode, Json<StaffMemberRow>), ApiError> {
    ensure_manager_or_owner(&auth)?;
    if payload.password.len() < 8 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور يجب أن تكون 8 أحرف على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let password_hash = hash_password(&payload.password)
        .map_err(|_| ApiError::Internal("تعذر تشفير كلمة المرور".to_string()))?;

    let created = db_create_branch_staff(
        pool,
        CreateBranchStaffInput {
            branch_id,
            username: payload.username,
            password_hash,
            name: payload.name,
            email: payload.email.unwrap_or_default(),
            phone: payload.phone,
            role: payload.role,
        },
    )
    .await?;

    let details = format!("إضافة الموظف {} بالدور {}", created.name, created.role);
    let _ = log_activity(pool, auth.0.id, "إضافة موظف جديد", Some(&details), None).await;
    state
        .realtime
        .publish(branch_id, "staff_updated", created.id, Some("created"))
        .await;

    Ok((StatusCode::CREATED, Json(created)))
}

#[derive(Deserialize)]
pub struct UpdateStaffRequest {
    pub branch_id: Option<i64>,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub role: UserRole,
}

pub async fn post_update_staff(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(staff_id): Path<i64>,
    Json(payload): Json<UpdateStaffRequest>,
) -> Result<Json<StaffMemberRow>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;

    let updated = db_update_branch_staff(
        pool,
        UpdateBranchStaffInput {
            branch_id,
            staff_id,
            name: payload.name,
            email: payload.email.unwrap_or_default(),
            phone: payload.phone,
            role: payload.role,
        },
    )
    .await?;

    let details = format!("تحديث بيانات الموظف {} -> {}", updated.name, updated.role);
    let _ = log_activity(pool, auth.0.id, "تحديث بيانات موظف", Some(&details), None).await;
    state
        .realtime
        .publish(branch_id, "staff_updated", updated.id, Some("updated"))
        .await;

    Ok(Json(updated))
}

#[derive(Deserialize)]
pub struct ResetStaffPasswordRequest {
    pub branch_id: Option<i64>,
    pub new_password: String,
}

#[derive(Serialize)]
pub struct StaffActionResponse {
    pub success: bool,
    pub id: i64,
}

pub async fn post_reset_staff_password(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(staff_id): Path<i64>,
    Json(payload): Json<ResetStaffPasswordRequest>,
) -> Result<Json<StaffActionResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    if payload.new_password.len() < 8 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور الجديدة يجب أن تكون 8 أحرف على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let new_hash = hash_password(&payload.new_password)
        .map_err(|_| ApiError::Internal("تعذر تشفير كلمة المرور".to_string()))?;

    let staff_name = db_reset_staff_password(pool, branch_id, staff_id, &new_hash).await?;
    let details = format!("إعادة تعيين كلمة المرور للموظف {staff_name}");
    let _ = log_activity(
        pool,
        auth.0.id,
        "إعادة تعيين كلمة المرور",
        Some(&details),
        None,
    )
    .await;

    Ok(Json(StaffActionResponse {
        success: true,
        id: staff_id,
    }))
}

#[derive(Deserialize)]
pub struct DeleteStaffRequest {
    pub branch_id: Option<i64>,
}

pub async fn post_delete_staff(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(staff_id): Path<i64>,
    payload: Option<Json<DeleteStaffRequest>>,
) -> Result<Json<StaffActionResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.and_then(|Json(p)| p.branch_id))?;

    let staff_name = db_delete_branch_staff(pool, branch_id, auth.0.id, staff_id).await?;
    let details = format!("حذف الموظف {staff_name}");
    let _ = log_activity(pool, auth.0.id, "حذف موظف", Some(&details), None).await;
    state
        .realtime
        .publish(branch_id, "staff_updated", staff_id, Some("deleted"))
        .await;

    Ok(Json(StaffActionResponse {
        success: true,
        id: staff_id,
    }))
}
