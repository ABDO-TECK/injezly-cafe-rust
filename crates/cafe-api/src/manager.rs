use crate::auth::{hash_password_async, AuthenticatedUser};
use crate::error::ApiError;
use crate::owner::{build_financial_report_csv_response, resolve_report_dates, ReportQuery};
use crate::pos::{resolve_branch_scope, BranchQuery};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use cafe_db::auth_repo::{delete_all_user_sessions, log_activity};
use cafe_db::manager_repo::{
    adjust_inventory as db_adjust_inventory, adjust_material_stock as db_adjust_material_stock,
    bulk_link_material_to_variants as db_bulk_link_material_to_variants,
    create_branch_category as db_create_branch_category,
    create_branch_product as db_create_branch_product,
    create_branch_staff as db_create_branch_staff, create_branch_table as db_create_branch_table,
    create_material as db_create_material, delete_branch_category as db_delete_branch_category,
    delete_branch_product as db_delete_branch_product,
    delete_branch_staff as db_delete_branch_staff, delete_branch_table as db_delete_branch_table,
    delete_material as db_delete_material, get_branch_overview, list_branch_availability,
    list_branch_catalog_for_manager, list_branch_inventory, list_branch_staff,
    list_inventory_history, list_material_history, list_materials_with_stock,
    reset_branch_staff_password as db_reset_staff_password, set_category_availability,
    set_product_availability, set_variant_availability,
    update_branch_category as db_update_branch_category,
    update_branch_product as db_update_branch_product,
    update_branch_staff as db_update_branch_staff, update_branch_table as db_update_branch_table,
    update_inventory_item_meta as db_update_inventory_item_meta,
    update_material as db_update_material, AdjustInventoryInput, AdjustMaterialStockInput,
    BranchAvailabilityCatalog, BranchOverview, BranchTableUpsertInput, BulkLinkMaterialInput,
    BulkLinkMaterialResult, CreateBranchStaffInput, InventoryAdjustMode, InventoryHistoryRow,
    InventoryItemRow, MaterialHistoryRow, MaterialStockRow, MaterialUpsertInput, StaffMemberRow,
    UpdateBranchStaffInput,
};
use cafe_db::modifier_repo::{
    create_modifier_group as db_create_modifier_group,
    delete_modifier_group as db_delete_modifier_group, list_modifier_groups,
    update_modifier_group as db_update_modifier_group, ModifierGroupRow, ModifierGroupUpsertInput,
};
use cafe_db::owner_repo::{
    get_branch_settings, get_financial_report, reset_branch_settings, update_branch_settings,
    BranchSettingsPayload, CategoryUpsertInput, FinancialReport, OwnerCatalog, OwnerCategoryRow,
    OwnerProductRow, ProductUpsertInput, ProductVariantInput,
};
use cafe_db::pos_repo::PosTable;
use cafe_domain::{TableStatus, UserRole};
use rust_decimal::Decimal;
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
    pub amount: Decimal,
    #[serde(default)]
    pub unit_cost: Option<Decimal>,
    #[serde(default)]
    pub min_stock_level: Option<Decimal>,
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
            unit_cost: payload.unit_cost,
            min_stock_level: payload.min_stock_level,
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
            Some(if updated.quantity > Decimal::ZERO {
                "in_stock"
            } else {
                "out_of_stock"
            }),
        )
        .await;

    Ok(Json(updated))
}

#[derive(Deserialize)]
pub struct UpdateInventoryMetaRequest {
    pub branch_id: Option<i64>,
    pub variant_id: i64,
    pub unit: Option<String>,
    pub min_stock_level: Option<Decimal>,
    pub cost_per_unit: Option<Decimal>,
}

pub async fn post_update_inventory_meta(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<UpdateInventoryMetaRequest>,
) -> Result<Json<InventoryItemRow>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated = db_update_inventory_item_meta(
        pool,
        branch_id,
        payload.variant_id,
        payload.unit.as_deref(),
        payload.min_stock_level,
        payload.cost_per_unit,
    )
    .await?;
    let details = format!(
        "تحديث إعدادات مخزون {} ({})",
        updated.product_name, updated.size
    );
    let _ = log_activity(pool, auth.0.id, "تحديث بيانات مخزون", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "inventory_updated",
            updated.variant_id,
            Some("meta"),
        )
        .await;
    Ok(Json(updated))
}

fn default_piece_unit_mgr() -> String {
    "piece".to_string()
}

fn default_false_mgr() -> bool {
    false
}

#[derive(Deserialize)]
pub struct ManagerMaterialRequest {
    pub branch_id: Option<i64>,
    pub name: String,
    pub sku: Option<String>,
    pub category: Option<String>,
    #[serde(default = "default_piece_unit_mgr")]
    pub unit: String,
    #[serde(default)]
    pub cost_per_unit: Decimal,
    #[serde(default)]
    pub min_stock_level: Decimal,
    #[serde(default)]
    pub initial_quantity: Decimal,
    #[serde(default = "default_true_mgr")]
    pub is_active: bool,
}

#[derive(Deserialize)]
pub struct ManagerAdjustMaterialRequest {
    pub branch_id: Option<i64>,
    pub material_id: i64,
    pub mode: InventoryAdjustMode,
    pub amount: Decimal,
    pub unit_cost: Option<Decimal>,
    pub notes: Option<String>,
}

pub async fn get_materials(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<MaterialStockRow>>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    Ok(Json(
        list_materials_with_stock(pool, Some(branch_id)).await?,
    ))
}

pub async fn post_create_material(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<ManagerMaterialRequest>,
) -> Result<(StatusCode, Json<MaterialStockRow>), ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let created = db_create_material(
        pool,
        Some(branch_id),
        auth.0.id,
        MaterialUpsertInput {
            name: payload.name,
            sku: payload.sku,
            category: payload.category,
            unit: payload.unit,
            cost_per_unit: payload.cost_per_unit,
            min_stock_level: payload.min_stock_level,
            initial_quantity: payload.initial_quantity,
            is_active: payload.is_active,
        },
    )
    .await?;
    let details = format!("إضافة مادة خام لفرع #{branch_id}: {}", created.name);
    let _ = log_activity(pool, auth.0.id, "إضافة مادة خام", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "inventory_updated",
            created.material_id,
            Some("material_created"),
        )
        .await;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn post_update_material(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(material_id): Path<i64>,
    Json(payload): Json<ManagerMaterialRequest>,
) -> Result<Json<MaterialStockRow>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated = db_update_material(
        pool,
        Some(branch_id),
        material_id,
        MaterialUpsertInput {
            name: payload.name,
            sku: payload.sku,
            category: payload.category,
            unit: payload.unit,
            cost_per_unit: payload.cost_per_unit,
            min_stock_level: payload.min_stock_level,
            initial_quantity: payload.initial_quantity,
            is_active: payload.is_active,
        },
    )
    .await?;
    let details = format!("تحديث مادة خام #{material_id}: {}", updated.name);
    let _ = log_activity(pool, auth.0.id, "تحديث مادة خام", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "inventory_updated",
            material_id,
            Some("material_updated"),
        )
        .await;
    Ok(Json(updated))
}

pub async fn post_delete_material(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(material_id): Path<i64>,
    payload: Option<Json<DeleteStaffRequest>>,
) -> Result<Json<StaffActionResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.and_then(|Json(p)| p.branch_id))?;
    let name = db_delete_material(pool, Some(branch_id), material_id).await?;
    let details = format!("حذف مادة خام: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف مادة خام", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "inventory_updated",
            material_id,
            Some("material_deleted"),
        )
        .await;
    Ok(Json(StaffActionResponse {
        success: true,
        id: material_id,
    }))
}

#[derive(Deserialize)]
pub struct ManagerLinkMaterialRequest {
    #[serde(default)]
    pub branch_id: Option<i64>,
    #[serde(flatten)]
    pub link: BulkLinkMaterialInput,
}

pub async fn post_link_material_variants(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(material_id): Path<i64>,
    Json(payload): Json<ManagerLinkMaterialRequest>,
) -> Result<Json<BulkLinkMaterialResult>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let result =
        db_bulk_link_material_to_variants(pool, Some(branch_id), material_id, payload.link).await?;
    let details = format!(
        "ربط مادة خام بأصناف: {} (الوضع: {}، عدد الأصناف: {})",
        result.material_name, result.mode, result.affected_variants
    );
    let _ = log_activity(pool, auth.0.id, "ربط مادة خام بأصناف", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "inventory_updated",
            material_id,
            Some("material_linked"),
        )
        .await;
    state
        .realtime
        .publish(
            branch_id,
            "catalog_updated",
            material_id,
            Some("material_linked"),
        )
        .await;
    Ok(Json(result))
}

pub async fn post_adjust_material(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<ManagerAdjustMaterialRequest>,
) -> Result<Json<MaterialStockRow>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated = db_adjust_material_stock(
        pool,
        AdjustMaterialStockInput {
            branch_id,
            user_id: auth.0.id,
            material_id: payload.material_id,
            mode: payload.mode,
            amount: payload.amount,
            unit_cost: payload.unit_cost,
            notes: payload.notes,
        },
    )
    .await?;
    let details = format!(
        "تعديل رصيد مادة خام {}: {} ({})",
        updated.name, updated.quantity, updated.unit
    );
    let _ = log_activity(
        pool,
        auth.0.id,
        "تعديل مخزون مادة خام",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            branch_id,
            "inventory_updated",
            updated.material_id,
            Some("material_adjusted"),
        )
        .await;
    Ok(Json(updated))
}

pub async fn get_material_history(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<Vec<MaterialHistoryRow>>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    Ok(Json(
        list_material_history(pool, Some(branch_id), query.limit.unwrap_or(50)).await?,
    ))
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
    if payload.password.len() < 4 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور يجب أن تكون 4 أحرف أو أرقام على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let password_hash = hash_password_async(payload.password)
        .await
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
    let prev_role: Option<String> = sqlx::query_scalar(
        "SELECT role FROM users WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL",
    )
    .bind(staff_id)
    .bind(branch_id)
    .fetch_optional(pool)
    .await?;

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

    if prev_role.is_some_and(|old| old != updated.role) && staff_id != auth.0.id {
        delete_all_user_sessions(pool, staff_id).await?;
        state
            .realtime
            .publish_global("session_revoked", staff_id, Some("role_changed"))
            .await;
    }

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
    if payload.new_password.len() < 4 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور الجديدة يجب أن تكون 4 أحرف أو أرقام على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let new_hash = hash_password_async(payload.new_password)
        .await
        .map_err(|_| ApiError::Internal("تعذر تشفير كلمة المرور".to_string()))?;

    let staff_name = db_reset_staff_password(pool, branch_id, staff_id, &new_hash).await?;
    delete_all_user_sessions(pool, staff_id).await?;
    let details = format!("إعادة تعيين كلمة المرور للموظف {staff_name}");
    let _ = log_activity(
        pool,
        auth.0.id,
        "إعادة تعيين كلمة المرور",
        Some(&details),
        None,
    )
    .await;

    state
        .realtime
        .publish_global("session_revoked", staff_id, Some("password_reset"))
        .await;
    state
        .realtime
        .publish(branch_id, "staff_updated", staff_id, Some("password_reset"))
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
    delete_all_user_sessions(pool, staff_id).await?;
    let details = format!("حذف الموظف {staff_name}");
    let _ = log_activity(pool, auth.0.id, "حذف موظف", Some(&details), None).await;
    state
        .realtime
        .publish_global("session_revoked", staff_id, Some("user_deleted"))
        .await;
    state
        .realtime
        .publish(branch_id, "staff_updated", staff_id, Some("deleted"))
        .await;

    Ok(Json(StaffActionResponse {
        success: true,
        id: staff_id,
    }))
}

fn default_true_mgr() -> bool {
    true
}

#[derive(Deserialize)]
pub struct ManagerTableRequest {
    pub branch_id: Option<i64>,
    pub number: i32,
    pub capacity: i32,
    pub location: Option<String>,
    pub status: Option<TableStatus>,
}

#[derive(Deserialize)]
pub struct ManagerProductRequest {
    pub branch_id: Option<i64>,
    pub name: String,
    pub description: Option<String>,
    pub category_id: Option<i64>,
    #[serde(default)]
    pub price: Decimal,
    pub cost_price: Option<Decimal>,
    #[serde(default)]
    pub use_variants: bool,
    #[serde(default = "default_true_mgr")]
    pub availability: bool,
    #[serde(default = "default_true_mgr")]
    pub requires_barista: bool,
    #[serde(default = "default_piece_unit_mgr")]
    pub stock_unit: String,
    #[serde(default = "default_false_mgr")]
    pub track_inventory: bool,
    #[serde(default = "default_false_mgr")]
    pub sell_by_weight: bool,
    #[serde(default = "default_false_mgr")]
    pub shared_product_stock: bool,
    #[serde(default)]
    pub modifier_group_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub variants: Vec<ProductVariantInput>,
}

#[derive(Deserialize)]
pub struct ManagerCategoryRequest {
    pub branch_id: Option<i64>,
    pub name: String,
    pub name_ar: Option<String>,
    pub name_en: Option<String>,
    pub description: Option<String>,
    #[serde(default = "default_true_mgr")]
    pub availability: bool,
    #[serde(default)]
    pub modifier_group_ids: Option<Vec<i64>>,
}

pub async fn get_catalog(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<OwnerCatalog>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let cat = list_branch_catalog_for_manager(pool, branch_id).await?;
    Ok(Json(cat))
}

pub async fn post_create_category(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<ManagerCategoryRequest>,
) -> Result<(StatusCode, Json<OwnerCategoryRow>), ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let created = db_create_branch_category(
        pool,
        branch_id,
        CategoryUpsertInput {
            name: payload.name,
            name_ar: payload.name_ar,
            name_en: payload.name_en,
            description: payload.description,
            availability: payload.availability,
            branch_ids: vec![branch_id],
            modifier_group_ids: payload.modifier_group_ids,
        },
    )
    .await?;
    let details = format!("إضافة فئة فرع #{branch_id}: {}", created.name);
    let _ = log_activity(
        pool,
        auth.0.id,
        "إضافة فئة قائمة للفرع",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            created.id,
            Some("category"),
        )
        .await;
    state
        .realtime
        .publish_global("catalog_updated", created.id, Some("category_created"))
        .await;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn post_update_category(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(category_id): Path<i64>,
    Json(payload): Json<ManagerCategoryRequest>,
) -> Result<Json<OwnerCategoryRow>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated = db_update_branch_category(
        pool,
        branch_id,
        category_id,
        CategoryUpsertInput {
            name: payload.name,
            name_ar: payload.name_ar,
            name_en: payload.name_en,
            description: payload.description,
            availability: payload.availability,
            branch_ids: vec![branch_id],
            modifier_group_ids: payload.modifier_group_ids,
        },
    )
    .await?;
    let details = format!("تحديث فئة فرع #{branch_id}: {}", updated.name);
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحديث فئة قائمة للفرع",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            updated.id,
            Some("category"),
        )
        .await;
    state
        .realtime
        .publish_global("catalog_updated", updated.id, Some("category_updated"))
        .await;
    Ok(Json(updated))
}

pub async fn post_delete_category(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(category_id): Path<i64>,
    payload: Option<Json<DeleteStaffRequest>>,
) -> Result<Json<StaffActionResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.and_then(|Json(p)| p.branch_id))?;
    let name = db_delete_branch_category(pool, branch_id, category_id).await?;
    let details = format!("حذف/إزالة فئة فرع #{branch_id}: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف فئة قائمة للفرع", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            category_id,
            Some("category_deleted"),
        )
        .await;
    state
        .realtime
        .publish_global("catalog_updated", category_id, Some("category_deleted"))
        .await;
    Ok(Json(StaffActionResponse {
        success: true,
        id: category_id,
    }))
}

pub async fn post_create_product(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<ManagerProductRequest>,
) -> Result<(StatusCode, Json<OwnerProductRow>), ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let created = db_create_branch_product(
        pool,
        branch_id,
        ProductUpsertInput {
            name: payload.name,
            description: payload.description,
            category_id: payload.category_id,
            price: payload.price,
            cost_price: payload.cost_price,
            use_variants: payload.use_variants,
            availability: payload.availability,
            requires_barista: payload.requires_barista,
            stock_unit: payload.stock_unit,
            track_inventory: payload.track_inventory,
            sell_by_weight: payload.sell_by_weight,
            shared_product_stock: payload.shared_product_stock,
            branch_ids: vec![branch_id],
            modifier_group_ids: payload.modifier_group_ids,
            variants: payload.variants,
        },
    )
    .await?;
    let details = format!("إنشاء صنف فرع #{branch_id}: {}", created.name);
    let _ = log_activity(pool, auth.0.id, "إنشاء صنف فرع", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            created.id,
            Some("product"),
        )
        .await;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn post_update_product(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(product_id): Path<i64>,
    Json(payload): Json<ManagerProductRequest>,
) -> Result<Json<OwnerProductRow>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated = db_update_branch_product(
        pool,
        branch_id,
        product_id,
        ProductUpsertInput {
            name: payload.name,
            description: payload.description,
            category_id: payload.category_id,
            price: payload.price,
            cost_price: payload.cost_price,
            use_variants: payload.use_variants,
            availability: payload.availability,
            requires_barista: payload.requires_barista,
            stock_unit: payload.stock_unit,
            track_inventory: payload.track_inventory,
            sell_by_weight: payload.sell_by_weight,
            shared_product_stock: payload.shared_product_stock,
            branch_ids: vec![branch_id],
            modifier_group_ids: payload.modifier_group_ids,
            variants: payload.variants,
        },
    )
    .await?;
    let details = format!("تحديث سعر/بيانات الصنف #{product_id} ({})", updated.name);
    let _ = log_activity(pool, auth.0.id, "تعديل صنف فرع", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            updated.id,
            Some("product"),
        )
        .await;
    Ok(Json(updated))
}

pub async fn post_delete_product(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(product_id): Path<i64>,
    payload: Option<Json<DeleteStaffRequest>>,
) -> Result<Json<StaffActionResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.and_then(|Json(p)| p.branch_id))?;
    let name = db_delete_branch_product(pool, branch_id, product_id).await?;
    let details = format!("حذف/إزالة صنف فرع #{branch_id}: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف صنف فرع", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            product_id,
            Some("deleted"),
        )
        .await;
    state
        .realtime
        .publish_global("catalog_updated", product_id, Some("product_deleted"))
        .await;
    Ok(Json(StaffActionResponse {
        success: true,
        id: product_id,
    }))
}

pub async fn post_create_table(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<ManagerTableRequest>,
) -> Result<(StatusCode, Json<PosTable>), ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let table = db_create_branch_table(
        pool,
        BranchTableUpsertInput {
            branch_id,
            number: payload.number,
            capacity: payload.capacity,
            location: payload.location,
            status: payload.status,
        },
    )
    .await?;
    let details = format!("إضافة طاولة رقم {}", table.number);
    let _ = log_activity(pool, auth.0.id, "إضافة طاولة", Some(&details), None).await;
    state
        .realtime
        .publish(branch_id, "table_updated", table.id, Some(&table.status))
        .await;
    Ok((StatusCode::CREATED, Json(table)))
}

pub async fn post_update_table(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(table_id): Path<i64>,
    Json(payload): Json<ManagerTableRequest>,
) -> Result<Json<PosTable>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let table = db_update_branch_table(
        pool,
        table_id,
        BranchTableUpsertInput {
            branch_id,
            number: payload.number,
            capacity: payload.capacity,
            location: payload.location,
            status: payload.status,
        },
    )
    .await?;
    let details = format!("تعديل طاولة رقم {}", table.number);
    let _ = log_activity(pool, auth.0.id, "تعديل طاولة", Some(&details), None).await;
    state
        .realtime
        .publish(branch_id, "table_updated", table.id, Some(&table.status))
        .await;
    Ok(Json(table))
}

pub async fn post_delete_table(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(table_id): Path<i64>,
    payload: Option<Json<DeleteStaffRequest>>,
) -> Result<Json<StaffActionResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.and_then(|Json(p)| p.branch_id))?;
    let num = db_delete_branch_table(pool, branch_id, table_id).await?;
    let details = format!("حذف طاولة رقم {num}");
    let _ = log_activity(pool, auth.0.id, "حذف طاولة", Some(&details), None).await;
    state
        .realtime
        .publish(branch_id, "table_updated", table_id, Some("deleted"))
        .await;
    Ok(Json(StaffActionResponse {
        success: true,
        id: table_id,
    }))
}

pub async fn get_report_financial(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ReportQuery>,
) -> Result<Json<FinancialReport>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let (start_date, end_date) = resolve_report_dates(&query);
    let report = get_financial_report(pool, start_date, end_date, Some(branch_id)).await?;
    Ok(Json(report))
}

pub async fn get_report_xlsx(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ReportQuery>,
) -> Result<axum::response::Response, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let (start_date, end_date) = resolve_report_dates(&query);
    let report = get_financial_report(pool, start_date, end_date, Some(branch_id)).await?;
    crate::owner::build_financial_report_xlsx_response(&report, start_date, end_date)
}

pub async fn get_report_csv(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ReportQuery>,
) -> Result<impl IntoResponse, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let (start_date, end_date) = resolve_report_dates(&query);
    let report = get_financial_report(pool, start_date, end_date, Some(branch_id)).await?;
    Ok(build_financial_report_csv_response(
        &report, start_date, end_date,
    ))
}

pub async fn get_branch_settings_handler(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<BranchSettingsPayload>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    Ok(Json(get_branch_settings(pool, branch_id).await?))
}

pub async fn post_branch_settings_handler(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
    Json(payload): Json<BranchSettingsPayload>,
) -> Result<Json<BranchSettingsPayload>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let requested = query
        .branch_id
        .or((payload.branch_id > 0).then_some(payload.branch_id));
    let branch_id = resolve_branch_scope(&auth, requested)?;
    let updated = update_branch_settings(pool, branch_id, auth.0.id, payload).await?;
    let details = format!(
        "فرع #{branch_id} | ضريبة: {}% | مخزون: {} | وردية إجبارية: {}",
        updated.tax_rate, updated.inventory_enabled, updated.require_open_shift_for_sales
    );
    let _ = log_activity(pool, auth.0.id, "تحديث إعدادات الفرع", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "settings_updated",
            branch_id,
            Some("branch_updated"),
        )
        .await;
    Ok(Json(updated))
}

pub async fn post_reset_branch_settings_handler(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    payload: Option<Json<DeleteStaffRequest>>,
) -> Result<Json<BranchSettingsPayload>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.and_then(|Json(p)| p.branch_id))?;
    let reset = reset_branch_settings(pool, branch_id).await?;
    let details = format!("استعادة إعدادات النظام الافتراضية للفرع #{branch_id}");
    let _ = log_activity(
        pool,
        auth.0.id,
        "استعادة إعدادات الفرع",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            branch_id,
            "settings_updated",
            branch_id,
            Some("branch_reset"),
        )
        .await;
    Ok(Json(reset))
}

#[derive(Deserialize)]
pub struct ManagerModifierGroupPayload {
    pub branch_id: Option<i64>,
    #[serde(flatten)]
    pub input: ModifierGroupUpsertInput,
}

pub async fn get_modifiers(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<ModifierGroupRow>>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    Ok(Json(
        list_modifier_groups(pool, Some(branch_id), true).await?,
    ))
}

pub async fn post_create_modifier(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<ManagerModifierGroupPayload>,
) -> Result<(StatusCode, Json<ModifierGroupRow>), ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let created = db_create_modifier_group(pool, Some(branch_id), payload.input).await?;
    let details = format!("إضافة مجموعة إضافات فرع #{branch_id}: {}", created.name);
    let _ = log_activity(
        pool,
        auth.0.id,
        "إضافة مجموعة إضافات للفرع",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            created.id,
            Some("modifier_created"),
        )
        .await;
    state
        .realtime
        .publish_global("catalog_updated", created.id, Some("modifier_created"))
        .await;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn post_update_modifier(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(group_id): Path<i64>,
    Json(payload): Json<ManagerModifierGroupPayload>,
) -> Result<Json<ModifierGroupRow>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated = db_update_modifier_group(pool, Some(branch_id), group_id, payload.input).await?;
    let details = format!("تحديث مجموعة إضافات فرع #{branch_id}: {}", updated.name);
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحديث مجموعة إضافات للفرع",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            updated.id,
            Some("modifier_updated"),
        )
        .await;
    state
        .realtime
        .publish_global("catalog_updated", updated.id, Some("modifier_updated"))
        .await;
    Ok(Json(updated))
}

pub async fn post_delete_modifier(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(group_id): Path<i64>,
    payload: Option<Json<DeleteStaffRequest>>,
) -> Result<Json<StaffActionResponse>, ApiError> {
    ensure_manager_or_owner(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.and_then(|Json(p)| p.branch_id))?;
    let name = db_delete_modifier_group(pool, Some(branch_id), group_id).await?;
    let details = format!("حذف مجموعة إضافات فرع #{branch_id}: {name}");
    let _ = log_activity(
        pool,
        auth.0.id,
        "حذف مجموعة إضافات للفرع",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            branch_id,
            "availability_updated",
            group_id,
            Some("modifier_deleted"),
        )
        .await;
    state
        .realtime
        .publish_global("catalog_updated", group_id, Some("modifier_deleted"))
        .await;
    Ok(Json(StaffActionResponse {
        success: true,
        id: group_id,
    }))
}
