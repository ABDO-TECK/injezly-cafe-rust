use crate::auth::{
    extract_token_from_headers, hash_password_async, verify_password_async, AuthenticatedUser,
    ClientIp,
};
use crate::error::ApiError;
use crate::pos::BranchQuery;
use crate::remote_access::{
    classify_client_ip, invalidate_remote_policy_cache, load_remote_policy, parse_cidr_list,
    probe_tailscale_status, AccessOrigin, TailscaleStatusPayload,
};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use cafe_db::auth_repo::{
    delete_all_user_sessions, delete_session_by_id, delete_sessions_by_ids,
    find_active_user_by_username, list_active_sessions, log_activity,
};
use cafe_db::manager_repo::{
    adjust_inventory as db_adjust_inventory, adjust_material_stock as db_adjust_material_stock,
    bulk_link_material_to_variants as db_bulk_link_material_to_variants,
    create_material as db_create_material, delete_material as db_delete_material,
    list_material_history, list_materials_with_stock, list_owner_inventory,
    list_owner_inventory_history, transfer_material_stock as db_transfer_material_stock,
    transfer_variant_stock as db_transfer_variant_stock,
    update_inventory_item_meta as db_update_inventory_item_meta,
    update_material as db_update_material, AdjustInventoryInput, AdjustMaterialStockInput,
    BulkLinkMaterialInput, BulkLinkMaterialResult, InventoryAdjustMode, InventoryHistoryRow,
    InventoryItemRow, MaterialHistoryRow, MaterialStockRow, MaterialUpsertInput,
};
use cafe_db::modifier_repo::{
    create_modifier_group as db_create_modifier_group,
    delete_modifier_group as db_delete_modifier_group, list_modifier_groups,
    update_modifier_group as db_update_modifier_group, ModifierGroupRow, ModifierGroupUpsertInput,
};
use cafe_db::owner_repo::{
    build_logical_snapshot_json, create_branch as db_create_branch,
    create_category as db_create_category, create_owner_user as db_create_owner_user,
    create_product as db_create_product, delete_backup_record, delete_branch as db_delete_branch,
    delete_category as db_delete_category, delete_currency as db_delete_currency,
    delete_owner_user as db_delete_owner_user, delete_product as db_delete_product,
    get_auto_backup_schedule, get_backup_record, get_branch_settings, get_financial_report,
    get_owner_branch_details, get_owner_overview, get_owner_settings, insert_backup_record,
    list_activity_logs, list_auto_backup_records_for_pruning, list_backup_records, list_currencies,
    list_owner_branches, list_owner_catalog, list_owner_users, record_auto_backup_result,
    reset_database_full, reset_owner_user_password as db_reset_owner_user_password,
    restore_logical_snapshot_json, set_default_currency as db_set_default_currency,
    update_auto_backup_schedule, update_branch as db_update_branch,
    update_category as db_update_category, update_owner_settings,
    update_owner_user as db_update_owner_user, update_product as db_update_product,
    update_remote_access_settings, upsert_currency as db_upsert_currency, ActivityLogRow,
    AutoBackupSchedulePayload, BackupRecordRow, BranchUpsertInput, CategoryUpsertInput,
    CurrencyRow, CurrencyUpsertInput, FinancialReport, OwnerBranchDetails, OwnerBranchRow,
    OwnerCatalog, OwnerCategoryRow, OwnerOverview, OwnerProductRow, OwnerUserCreateInput,
    OwnerUserRow, OwnerUserUpdateInput, ProductUpsertInput, ProductVariantInput,
    RemoteAccessSettingsPayload, ResetDatabaseSummary, RestoreBackupSummary, SystemSettingsPayload,
};
use cafe_domain::UserRole;
use cafe_printer::detect_lan_ipv4_addresses;
use cafe_security::backup::{
    decrypt_backup_payload, encrypt_backup_payload, sha256_hex, verify_sha256_constant_time,
};
use cafe_security::tokens::hash_session_token;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Timelike, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::path::{Path as StdPath, PathBuf};

fn resolve_backup_secret(state: &AppState) -> String {
    let key = std::env::var("CAFE_SECRET_KEY").unwrap_or_default();
    if key.trim().is_empty() {
        format!("injezly-dev|{}", state.activation_salt)
    } else {
        format!("{key}|{}", state.activation_salt)
    }
}

fn safe_backup_path(dir: &StdPath, filename: &str) -> Result<PathBuf, ApiError> {
    if filename.is_empty()
        || filename.contains("..")
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains('\0')
        || filename.contains(':')
        || filename.chars().any(char::is_control)
    {
        return Err(ApiError::Unprocessable(
            "اسم ملف النسخة غير صالح".to_string(),
        ));
    }
    Ok(dir.join(filename))
}

pub(crate) fn csv_cell(val: &str) -> String {
    let trimmed = val.trim_start_matches([' ', '\t']);
    let needs_formula_guard = val.starts_with(['\t', '\r'])
        || trimmed.starts_with(['=', '+', '@'])
        || (trimmed.starts_with('-') && val.trim().parse::<f64>().is_err());
    let safe = if needs_formula_guard {
        format!("'{val}")
    } else {
        val.to_string()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

pub async fn get_overview(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<OwnerOverview>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let overview = get_owner_overview(pool, query.branch_id).await?;
    Ok(Json(overview))
}

pub async fn get_branches(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<Vec<OwnerBranchRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(list_owner_branches(pool).await?))
}

pub async fn get_branch_details(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(branch_id): Path<i64>,
) -> Result<Json<OwnerBranchDetails>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(get_owner_branch_details(pool, branch_id).await?))
}

#[derive(Deserialize)]
pub struct BranchPayload {
    pub name: String,
    pub address: String,
    pub phone: Option<String>,
    pub manager_id: Option<i64>,
}

pub async fn post_create_branch(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<BranchPayload>,
) -> Result<(StatusCode, Json<OwnerBranchRow>), ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let created = db_create_branch(
        pool,
        BranchUpsertInput {
            name: payload.name,
            address: payload.address,
            phone: payload.phone,
            manager_id: payload.manager_id,
        },
    )
    .await?;

    let details = format!("إنشاء فرع: {}", created.name);
    let _ = log_activity(pool, auth.0.id, "إضافة فرع جديد", Some(&details), None).await;
    state
        .realtime
        .publish_global("branch_updated", created.id, Some("created"))
        .await;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn post_update_branch(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(branch_id): Path<i64>,
    Json(payload): Json<BranchPayload>,
) -> Result<Json<OwnerBranchRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = db_update_branch(
        pool,
        branch_id,
        BranchUpsertInput {
            name: payload.name,
            address: payload.address,
            phone: payload.phone,
            manager_id: payload.manager_id,
        },
    )
    .await?;

    let details = format!("تحديث بيانات الفرع: {}", updated.name);
    let _ = log_activity(pool, auth.0.id, "تحديث فرع", Some(&details), None).await;
    state
        .realtime
        .publish_global("branch_updated", updated.id, Some("updated"))
        .await;
    Ok(Json(updated))
}

#[derive(Serialize)]
pub struct OwnerActionResponse {
    pub success: bool,
    pub id: i64,
}

pub async fn post_delete_branch(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(branch_id): Path<i64>,
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let name = db_delete_branch(pool, branch_id).await?;
    let details = format!("حذف الفرع: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف فرع", Some(&details), None).await;
    state
        .realtime
        .publish_global("branch_updated", branch_id, Some("deleted"))
        .await;
    Ok(Json(OwnerActionResponse {
        success: true,
        id: branch_id,
    }))
}

pub async fn get_catalog(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<OwnerCatalog>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(list_owner_catalog(pool).await?))
}

#[derive(Deserialize)]
pub struct CategoryPayload {
    pub name: String,
    pub name_ar: Option<String>,
    pub name_en: Option<String>,
    pub description: Option<String>,
    #[serde(default = "default_true")]
    pub availability: bool,
    #[serde(default)]
    pub branch_ids: Vec<i64>,
    #[serde(default)]
    pub modifier_group_ids: Option<Vec<i64>>,
}

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

fn default_piece_unit() -> String {
    "piece".to_string()
}

pub async fn post_create_category(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CategoryPayload>,
) -> Result<(StatusCode, Json<OwnerCategoryRow>), ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let created = db_create_category(
        pool,
        CategoryUpsertInput {
            name: payload.name,
            name_ar: payload.name_ar,
            name_en: payload.name_en,
            description: payload.description,
            availability: payload.availability,
            branch_ids: payload.branch_ids,
            modifier_group_ids: payload.modifier_group_ids,
        },
    )
    .await?;

    let details = format!("إضافة فئة: {}", created.name);
    let _ = log_activity(pool, auth.0.id, "إضافة فئة قائمة", Some(&details), None).await;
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
    Json(payload): Json<CategoryPayload>,
) -> Result<Json<OwnerCategoryRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = db_update_category(
        pool,
        category_id,
        CategoryUpsertInput {
            name: payload.name,
            name_ar: payload.name_ar,
            name_en: payload.name_en,
            description: payload.description,
            availability: payload.availability,
            branch_ids: payload.branch_ids,
            modifier_group_ids: payload.modifier_group_ids,
        },
    )
    .await?;

    let details = format!("تحديث الفئة: {}", updated.name);
    let _ = log_activity(pool, auth.0.id, "تحديث فئة قائمة", Some(&details), None).await;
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
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let name = db_delete_category(pool, category_id).await?;
    let details = format!("حذف الفئة: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف فئة قائمة", Some(&details), None).await;
    state
        .realtime
        .publish_global("catalog_updated", category_id, Some("category_deleted"))
        .await;
    Ok(Json(OwnerActionResponse {
        success: true,
        id: category_id,
    }))
}

#[derive(Deserialize)]
pub struct ProductPayload {
    pub name: String,
    pub description: Option<String>,
    pub category_id: Option<i64>,
    #[serde(default)]
    pub price: Decimal,
    pub cost_price: Option<Decimal>,
    #[serde(default)]
    pub use_variants: bool,
    #[serde(default = "default_true")]
    pub availability: bool,
    #[serde(default = "default_true")]
    pub requires_barista: bool,
    #[serde(default = "default_piece_unit")]
    pub stock_unit: String,
    #[serde(default = "default_false")]
    pub track_inventory: bool,
    #[serde(default = "default_false")]
    pub sell_by_weight: bool,
    #[serde(default = "default_false")]
    pub shared_product_stock: bool,
    #[serde(default)]
    pub branch_ids: Vec<i64>,
    #[serde(default)]
    pub modifier_group_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub variants: Vec<ProductVariantInput>,
}

pub async fn post_create_product(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<ProductPayload>,
) -> Result<(StatusCode, Json<OwnerProductRow>), ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let created = db_create_product(
        pool,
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
            branch_ids: payload.branch_ids,
            modifier_group_ids: payload.modifier_group_ids,
            variants: payload.variants,
        },
    )
    .await?;

    let details = format!("إضافة صنف: {}", created.name);
    let _ = log_activity(pool, auth.0.id, "إضافة صنف مركزي", Some(&details), None).await;
    state
        .realtime
        .publish_global("catalog_updated", created.id, Some("product_created"))
        .await;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn post_update_product(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(product_id): Path<i64>,
    Json(payload): Json<ProductPayload>,
) -> Result<Json<OwnerProductRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = db_update_product(
        pool,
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
            branch_ids: payload.branch_ids,
            modifier_group_ids: payload.modifier_group_ids,
            variants: payload.variants,
        },
    )
    .await?;

    let details = format!("تحديث صنف: {}", updated.name);
    let _ = log_activity(pool, auth.0.id, "تحديث صنف مركزي", Some(&details), None).await;
    state
        .realtime
        .publish_global("catalog_updated", updated.id, Some("product_updated"))
        .await;
    Ok(Json(updated))
}

pub async fn post_delete_product(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(product_id): Path<i64>,
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let name = db_delete_product(pool, product_id).await?;
    let details = format!("حذف صنف: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف صنف مركزي", Some(&details), None).await;
    state
        .realtime
        .publish_global("catalog_updated", product_id, Some("product_deleted"))
        .await;
    Ok(Json(OwnerActionResponse {
        success: true,
        id: product_id,
    }))
}

pub async fn get_users(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<OwnerUserRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(list_owner_users(pool, query.branch_id).await?))
}

#[derive(Deserialize)]
pub struct CreateOwnerUserPayload {
    pub username: String,
    pub password: String,
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub role: UserRole,
    pub branch_id: Option<i64>,
}

pub async fn post_create_user(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateOwnerUserPayload>,
) -> Result<(StatusCode, Json<OwnerUserRow>), ApiError> {
    auth.require_role(UserRole::Owner)?;
    if payload.password.len() < 4 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور يجب أن تكون 4 أحرف أو أرقام على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let password_hash = hash_password_async(payload.password)
        .await
        .map_err(|_| ApiError::Internal("تعذر تشفير كلمة المرور".to_string()))?;

    let created = db_create_owner_user(
        pool,
        OwnerUserCreateInput {
            username: payload.username,
            password_hash,
            name: payload.name,
            email: payload.email.unwrap_or_default(),
            phone: payload.phone,
            role: payload.role,
            branch_id: payload.branch_id,
        },
    )
    .await?;

    let details = format!("إنشاء حساب {} ({})", created.name, created.role);
    let _ = log_activity(pool, auth.0.id, "إضافة مستخدم", Some(&details), None).await;
    state
        .realtime
        .publish_global("user_updated", created.id, Some("created"))
        .await;
    if let Some(bid) = created.branch_id {
        state
            .realtime
            .publish(bid, "staff_updated", created.id, Some("created"))
            .await;
    }
    Ok((StatusCode::CREATED, Json(created)))
}

#[derive(Deserialize)]
pub struct UpdateOwnerUserPayload {
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub role: UserRole,
    pub branch_id: Option<i64>,
}

pub async fn post_update_user(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(user_id): Path<i64>,
    Json(payload): Json<UpdateOwnerUserPayload>,
) -> Result<Json<OwnerUserRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let prev_scope: Option<(String, Option<i64>)> =
        sqlx::query_as("SELECT role, branch_id FROM users WHERE id = $1 AND deleted_at IS NULL")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;

    let updated = db_update_owner_user(
        pool,
        OwnerUserUpdateInput {
            user_id,
            name: payload.name,
            email: payload.email.unwrap_or_default(),
            phone: payload.phone,
            role: payload.role,
            branch_id: payload.branch_id,
        },
    )
    .await?;

    let scope_changed = prev_scope.is_some_and(|(old_role, old_branch)| {
        old_role != updated.role || old_branch != updated.branch_id
    });
    if scope_changed && user_id != auth.0.id {
        delete_all_user_sessions(pool, user_id).await?;
        state
            .realtime
            .publish_global("session_revoked", user_id, Some("role_or_branch_changed"))
            .await;
    }

    let details = format!("تحديث حساب {} ({})", updated.name, updated.role);
    let _ = log_activity(pool, auth.0.id, "تحديث مستخدم", Some(&details), None).await;
    state
        .realtime
        .publish_global("user_updated", updated.id, Some("updated"))
        .await;
    if let Some(bid) = updated.branch_id {
        state
            .realtime
            .publish(bid, "staff_updated", updated.id, Some("updated"))
            .await;
    }
    Ok(Json(updated))
}

#[derive(Deserialize)]
pub struct ResetOwnerUserPasswordPayload {
    pub new_password: String,
}

pub async fn post_reset_user_password(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(user_id): Path<i64>,
    Json(payload): Json<ResetOwnerUserPasswordPayload>,
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    if payload.new_password.len() < 4 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور الجديدة يجب أن تكون 4 أحرف أو أرقام على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let new_hash = hash_password_async(payload.new_password)
        .await
        .map_err(|_| ApiError::Internal("تعذر تشفير كلمة المرور".to_string()))?;

    let name = db_reset_owner_user_password(pool, user_id, &new_hash).await?;
    delete_all_user_sessions(pool, user_id).await?;
    let details = format!("إعادة تعيين كلمة المرور للمستخدم {name}");
    let _ = log_activity(
        pool,
        auth.0.id,
        "إعادة تعيين كلمة مرور مستخدم",
        Some(&details),
        None,
    )
    .await;

    state
        .realtime
        .publish_global("session_revoked", user_id, Some("password_reset"))
        .await;
    state
        .realtime
        .publish_global("user_updated", user_id, Some("password_reset"))
        .await;

    Ok(Json(OwnerActionResponse {
        success: true,
        id: user_id,
    }))
}

pub async fn post_delete_user(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(user_id): Path<i64>,
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let name = db_delete_owner_user(pool, auth.0.id, user_id).await?;
    delete_all_user_sessions(pool, user_id).await?;
    let details = format!("حذف المستخدم: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف مستخدم", Some(&details), None).await;
    state
        .realtime
        .publish_global("session_revoked", user_id, Some("user_deleted"))
        .await;
    state
        .realtime
        .publish_global("user_updated", user_id, Some("deleted"))
        .await;
    Ok(Json(OwnerActionResponse {
        success: true,
        id: user_id,
    }))
}

#[derive(Deserialize)]
pub struct ReportQuery {
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub branch_id: Option<i64>,
}

pub(crate) fn resolve_report_dates(query: &ReportQuery) -> (NaiveDate, NaiveDate) {
    let today = Utc::now().date_naive();
    let end = query.end_date.unwrap_or(today);
    let start = query.start_date.unwrap_or_else(|| end - Duration::days(29));
    (start, end)
}

pub(crate) fn build_financial_report_csv_response(
    report: &FinancialReport,
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> impl IntoResponse {
    let mut csv = String::from("\u{FEFF}");
    csv.push_str("section,label,count,amount,extra\n");
    csv.push_str(&format!(
        "summary,gross_sales,{},{},{}\n",
        report.invoices_count, report.gross_sales, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,discounts,{},{},{}\n",
        report.invoices_count, report.total_discounts, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,tax,{},{},{}\n",
        report.invoices_count, report.total_tax, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,service_charge,{},{},{}\n",
        report.invoices_count, report.total_service_charge, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,net_sales,{},{},{}\n",
        report.invoices_count, report.net_sales, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,items_cogs,{},{},{}\n",
        report.invoices_count, report.items_cogs, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,modifiers_cogs,{},{},{}\n",
        report.invoices_count, report.modifiers_cogs, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,manual_costs,{},{},{}\n",
        report.invoices_count, report.manual_costs, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,estimated_cost,{},{},{}\n",
        report.invoices_count, report.estimated_cost, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,estimated_profit,{},{},margin={}%\n",
        report.invoices_count, report.estimated_profit, report.profit_margin_pct
    ));
    csv.push_str(&format!(
        "summary,waste_cost,0,{},{}\n",
        report.waste_cost, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,net_profit_after_waste,{},{},margin={}%\n",
        report.invoices_count, report.net_profit_after_waste, report.net_margin_after_waste_pct
    ));
    csv.push_str(&format!(
        "summary,modifiers_revenue,0,{},{}\n",
        report.modifiers_revenue, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,cancelled_orders,{},{},{}\n",
        report.cancelled_orders_count, report.cancelled_orders_amount, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,cancelled_invoices,{},{},{}\n",
        report.cancelled_invoices_count, report.cancelled_invoices_amount, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,unpaid_orders,{},{},{}\n",
        report.unpaid_orders_count, report.unpaid_orders_amount, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,inventory_total_value,0,{},direct={};materials={};restock={}\n",
        report.inventory_summary.total_stock_value,
        report.inventory_summary.direct_stock_value,
        report.inventory_summary.materials_stock_value,
        report.inventory_summary.period_restock_cost
    ));
    for p in &report.payment_breakdown {
        csv.push_str(&format!(
            "payment,{},{},{},\n",
            csv_cell(&p.payment_method),
            p.invoices_count,
            p.total_amount
        ));
    }
    for ot in &report.order_type_breakdown {
        csv.push_str(&format!(
            "order_type,{},{},{},gross={};cost={};profit={};share={}%\n",
            csv_cell(&ot.order_type),
            ot.invoices_count,
            ot.net_sales,
            ot.gross_sales,
            ot.estimated_cost,
            ot.estimated_profit,
            ot.share_percent
        ));
    }
    for d in &report.daily_series {
        csv.push_str(&format!(
            "daily,{},{},{},gross={};discount={};tax={};service={};cost={};waste={};profit={};margin={}%;cancelled={}\n",
            d.date,
            d.invoices_count,
            d.net_sales,
            d.gross_sales,
            d.discounts,
            d.tax_amount,
            d.service_charge,
            d.estimated_cost,
            d.waste_cost,
            d.estimated_profit,
            d.profit_margin_pct,
            d.cancelled_orders_count
        ));
    }
    for prod in &report.top_products {
        csv.push_str(&format!(
            "product,{},{},{},cost={};profit={};margin={}%\n",
            csv_cell(&prod.product_name),
            prod.units_sold,
            prod.revenue,
            prod.estimated_cost,
            prod.estimated_profit,
            prod.profit_margin_pct
        ));
    }
    for m in &report.top_modifiers {
        let extra = format!("group={};cost={}", m.group_name, m.estimated_cost);
        csv.push_str(&format!(
            "modifier,{},{},{},{}\n",
            csv_cell(&m.modifier_name),
            m.times_selected,
            m.revenue,
            csv_cell(&extra)
        ));
    }
    for drv in &report.delivery_drivers {
        csv.push_str(&format!(
            "driver,{},{},{},paid={};unpaid={}\n",
            csv_cell(&drv.driver_name),
            drv.orders_count,
            drv.total_sales,
            drv.paid_total,
            drv.unpaid_total
        ));
    }
    for sh in &report.shifts_summary.shifts {
        let label = format!("#{} {}", sh.shift_id, sh.cashier_name);
        let extra = format!(
            "branch={};status={};opening={};expected={};variance={}",
            sh.branch_name, sh.status, sh.opening_cash, sh.expected_cash, sh.cash_variance
        );
        csv.push_str(&format!(
            "shift,{},{},{},{}\n",
            csv_cell(&label),
            sh.invoices_count,
            sh.net_sales,
            csv_cell(&extra)
        ));
    }
    for st in &report.staff_performance {
        csv.push_str(&format!(
            "staff,{},{},{},avg={};discounts={}\n",
            csv_cell(&st.user_name),
            st.invoices_count,
            st.total_sales,
            st.average_invoice,
            st.total_discounts
        ));
    }
    for bf in &report.branch_financials {
        csv.push_str(&format!(
            "branch,{},{},{},gross={};cost={};waste={};profit={};margin={}%;cancelled={}\n",
            csv_cell(&bf.branch_name),
            bf.invoices_count,
            bf.net_sales,
            bf.gross_sales,
            bf.estimated_cost,
            bf.waste_cost,
            bf.estimated_profit,
            bf.profit_margin_pct,
            bf.cancelled_orders_count
        ));
    }

    let filename = format!("injezly-report-{start_date}-{end_date}.csv");
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        csv,
    )
}

pub async fn get_report_financial(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ReportQuery>,
) -> Result<Json<FinancialReport>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (start_date, end_date) = resolve_report_dates(&query);
    let report = get_financial_report(pool, start_date, end_date, query.branch_id).await?;
    Ok(Json(report))
}

pub(crate) fn build_financial_report_xlsx_response(
    report: &FinancialReport,
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> Result<axum::response::Response, ApiError> {
    let bytes = crate::excel::build_financial_report_xlsx(report, start_date, end_date)
        .map_err(|e| ApiError::Internal(format!("تعذر إنشاء ملف Excel: {e}")))?;
    let filename = format!("injezly-report-{start_date}-{end_date}.xlsx");
    Ok((
        StatusCode::OK,
        [
            (
                CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string(),
            ),
            (
                CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

pub async fn get_report_xlsx(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ReportQuery>,
) -> Result<axum::response::Response, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (start_date, end_date) = resolve_report_dates(&query);
    let report = get_financial_report(pool, start_date, end_date, query.branch_id).await?;
    build_financial_report_xlsx_response(&report, start_date, end_date)
}

pub async fn get_report_csv(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ReportQuery>,
) -> Result<impl IntoResponse, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (start_date, end_date) = resolve_report_dates(&query);
    let report = get_financial_report(pool, start_date, end_date, query.branch_id).await?;
    Ok(build_financial_report_csv_response(
        &report, start_date, end_date,
    ))
}

pub async fn get_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<SystemSettingsPayload>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(get_owner_settings(pool).await?))
}

pub async fn post_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<SystemSettingsPayload>,
) -> Result<Json<SystemSettingsPayload>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = update_owner_settings(pool, payload).await?;
    let details = format!(
        "المقهى: {} | ضريبة: {}% | خدمة: {}%",
        updated.cafe_name, updated.tax_rate, updated.service_fee_rate
    );
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحديث الإعدادات العامة",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish_global("settings_updated", 0, Some("updated"))
        .await;
    Ok(Json(updated))
}

pub async fn get_currencies(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<Vec<CurrencyRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(list_currencies(pool).await?))
}

#[derive(Deserialize)]
pub struct UpsertCurrencyPayload {
    pub id: Option<i64>,
    pub name: String,
    pub code: String,
    pub symbol: String,
    pub exchange_rate: Decimal,
}

pub async fn post_upsert_currency(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<UpsertCurrencyPayload>,
) -> Result<(StatusCode, Json<CurrencyRow>), ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let is_create = payload.id.is_none();
    let row = db_upsert_currency(
        pool,
        CurrencyUpsertInput {
            id: payload.id,
            name: payload.name,
            code: payload.code,
            symbol: payload.symbol,
            exchange_rate: payload.exchange_rate,
        },
    )
    .await?;

    let details = format!("{} ({}) = {}", row.name, row.code, row.exchange_rate);
    let _ = log_activity(pool, auth.0.id, "حفظ عملة", Some(&details), None).await;
    state
        .realtime
        .publish_global(
            "currency_updated",
            row.id,
            Some(if is_create { "created" } else { "updated" }),
        )
        .await;
    Ok((
        if is_create {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(row),
    ))
}

pub async fn post_set_default_currency(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(currency_id): Path<i64>,
) -> Result<Json<CurrencyRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let row = db_set_default_currency(pool, currency_id).await?;
    let details = format!("تعيين العملة الافتراضية: {}", row.code);
    let _ = log_activity(
        pool,
        auth.0.id,
        "تغيير العملة الافتراضية",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish_global("currency_updated", row.id, Some("default_changed"))
        .await;
    Ok(Json(row))
}

pub async fn post_delete_currency(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(currency_id): Path<i64>,
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let code = db_delete_currency(pool, currency_id).await?;
    let details = format!("حذف العملة: {code}");
    let _ = log_activity(pool, auth.0.id, "حذف عملة", Some(&details), None).await;
    state
        .realtime
        .publish_global("currency_updated", currency_id, Some("deleted"))
        .await;
    Ok(Json(OwnerActionResponse {
        success: true,
        id: currency_id,
    }))
}

#[derive(Deserialize)]
pub struct ActivityQuery {
    pub limit: Option<i64>,
}

pub async fn get_activity_log(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ActivityQuery>,
) -> Result<Json<Vec<ActivityLogRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(
        list_activity_logs(pool, query.limit.unwrap_or(50)).await?,
    ))
}

pub async fn get_backups(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<Vec<BackupRecordRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(list_backup_records(pool).await?))
}

async fn create_backup_internal(
    state: &AppState,
    user_id: i64,
    prefix: &str,
) -> Result<BackupRecordRow, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

    tokio::fs::create_dir_all(&state.backup_dir)
        .await
        .map_err(|e| ApiError::Internal(format!("تعذر إنشاء مجلد النسخ الاحتياطي: {e}")))?;

    let snapshot = build_logical_snapshot_json(pool).await?;
    let plaintext = serde_json::to_vec(&snapshot)
        .map_err(|e| ApiError::Internal(format!("تعذر ترميز النسخة الاحتياطية: {e}")))?;
    let encrypted = encrypt_backup_payload(&plaintext, &resolve_backup_secret(state))
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let checksum = sha256_hex(&encrypted);
    let size_bytes = encrypted.len() as i64;

    let filename = format!(
        "{prefix}-{}-{user_id}.injzbk",
        Utc::now().format("%Y%m%dT%H%M%S%3fZ")
    );
    let path = safe_backup_path(&state.backup_dir, &filename)?;
    tokio::fs::write(&path, &encrypted)
        .await
        .map_err(|e| ApiError::Internal(format!("تعذر حفظ ملف النسخة الاحتياطية: {e}")))?;

    match insert_backup_record(pool, &filename, size_bytes, &checksum, user_id).await {
        Ok(r) => Ok(r),
        Err(err) => {
            let _ = tokio::fs::remove_file(&path).await;
            Err(err.into())
        }
    }
}

pub async fn post_create_backup(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<(StatusCode, Json<BackupRecordRow>), ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let rec = create_backup_internal(&state, auth.0.id, "injezly-backup").await?;

    let details = format!("ملف: {} ({} bytes)", rec.filename, rec.size_bytes);
    let _ = log_activity(
        pool,
        auth.0.id,
        "إنشاء نسخة احتياطية مشفرة",
        Some(&details),
        None,
    )
    .await;

    state
        .realtime
        .publish_global("backup_updated", rec.id, Some("created"))
        .await;

    Ok((StatusCode::CREATED, Json(rec)))
}

async fn apply_backup_restore(
    state: &AppState,
    auth: &AuthenticatedUser,
    headers: &HeaderMap,
    encrypted_bytes: &[u8],
    source_label: &str,
) -> Result<RestoreBackupSummary, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let plaintext = decrypt_backup_payload(encrypted_bytes, &resolve_backup_secret(state))
        .map_err(|_| {
            ApiError::Unprocessable(
                "تعذر فك تشفير النسخة الاحتياطية. تأكد من سلامة الملف ومفتاح التشفير.".to_string(),
            )
        })?;
    let snapshot: serde_json::Value = serde_json::from_slice(&plaintext)
        .map_err(|_| ApiError::Unprocessable("محتوى ملف النسخة الاحتياطية غير صالح".to_string()))?;

    // Capture an automatic safety snapshot before replacing data.
    let safety_rec = create_backup_internal(state, auth.0.id, "injezly-safety-pre-restore").await?;

    let preserve_hash = current_token_hash(headers);
    let mut summary = match restore_logical_snapshot_json(pool, &snapshot, &preserve_hash).await {
        Ok(s) => s,
        Err(err) => {
            let _ = crate::diagnostics::record_error_best_effort(
                state,
                cafe_db::diagnostics_repo::CreateErrorReportInput {
                    error_code: Some("backup_restore_failed".to_string()),
                    severity: Some("critical".to_string()),
                    source: Some("backup".to_string()),
                    module: Some("backups".to_string()),
                    title: "فشل استعادة النسخة الاحتياطية".to_string(),
                    message: format!("تعذرت الاستعادة من {source_label}: {err}"),
                    technical_details: Some(format!("{err:?}")),
                    http_method: Some("POST".to_string()),
                    endpoint: Some("/api/v1/owner/backups/restore".to_string()),
                    http_status: Some(422),
                    branch_id: auth.0.branch_id,
                    user_id: Some(auth.0.id),
                    user_name: Some(auth.0.name.clone()),
                    user_role: Some(auth.0.role.as_str().to_string()),
                    app_version: Some(state.version.to_string()),
                    client_info: None,
                },
            )
            .await;
            return Err(err.into());
        }
    };
    summary.safety_backup_filename = Some(safety_rec.filename.clone());

    invalidate_remote_policy_cache(state).await;

    let details = format!(
        "استعادة من {source_label} ({} جدول / {} سجل) · نسخة أمان: {}",
        summary.tables_restored, summary.rows_restored, safety_rec.filename
    );
    let _ = log_activity(
        pool,
        auth.0.id,
        "استعادة نسخة احتياطية",
        Some(&details),
        None,
    )
    .await;

    state
        .realtime
        .publish_global("backup_updated", safety_rec.id, Some("restored"))
        .await;
    state
        .realtime
        .publish_global("settings_updated", auth.0.id, Some("restored"))
        .await;
    state
        .realtime
        .publish_global("catalog_updated", 0, Some("restored"))
        .await;
    state
        .realtime
        .publish_global("branch_updated", 0, Some("restored"))
        .await;

    Ok(summary)
}

pub async fn post_restore_backup(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    Path(backup_id): Path<i64>,
) -> Result<Json<RestoreBackupSummary>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let rec = get_backup_record(pool, backup_id).await?;
    let path = safe_backup_path(&state.backup_dir, &rec.filename)?;

    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| ApiError::NotFound("ملف النسخة الاحتياطية غير موجود على القرص".to_string()))?;

    if !verify_sha256_constant_time(&bytes, &rec.checksum_sha256) {
        return Err(ApiError::Unprocessable(
            "تحذير: بصمة الملف لا تطابق السجل المحفوظ (الملف تالف أو معدل)".to_string(),
        ));
    }

    let summary = apply_backup_restore(&state, &auth, &headers, &bytes, &rec.filename).await?;
    Ok(Json(summary))
}

pub async fn post_restore_backup_upload(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Result<Json<RestoreBackupSummary>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    if body.is_empty() {
        return Err(ApiError::Unprocessable(
            "ملف النسخة الاحتياطية المرفوع فارغ".to_string(),
        ));
    }
    let summary = apply_backup_restore(&state, &auth, &headers, &body, "ملف مرفوع").await?;
    Ok(Json(summary))
}

#[derive(Deserialize)]
pub struct ResetDatabaseRequest {
    pub password: String,
    pub confirmation_text: String,
    #[serde(default)]
    pub seed_sample_menu: bool,
}

pub async fn post_reset_database(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    Json(payload): Json<ResetDatabaseRequest>,
) -> Result<Json<ResetDatabaseSummary>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

    let phrase = payload.confirmation_text.trim();
    if !phrase.eq_ignore_ascii_case("RESET") && phrase != "إعادة تهيئة" {
        return Err(ApiError::Unprocessable(
            "يرجى كتابة كلمة التأكيد (RESET أو إعادة تهيئة) للمتابعة".to_string(),
        ));
    }
    if payload.password.is_empty() {
        return Err(ApiError::Unprocessable(
            "يرجى إدخال كلمة مرور حساب المالك لتأكيد إعادة التهيئة".to_string(),
        ));
    }

    let rate_key = format!("dbreset:{}", auth.0.id);
    if state.login_limiter.is_blocked(&rate_key).await {
        return Err(ApiError::TooManyRequests(
            "لقد تجاوزت عدد محاولات تأكيد إعادة التهيئة المسموح بها. يرجى الانتظار دقيقة واحدة."
                .to_string(),
        ));
    }

    let owner_rec = find_active_user_by_username(pool, &auth.0.username)
        .await?
        .ok_or_else(|| ApiError::Unauthorized("تعذر التحقق من حساب المالك".to_string()))?;
    let valid_pw = verify_password_async(payload.password.clone(), owner_rec.password)
        .await
        .map(|o| o.valid)
        .unwrap_or(false);
    if !valid_pw {
        state.login_limiter.record_failure(&rate_key).await;
        return Err(ApiError::Unauthorized(
            "كلمة مرور المالك غير صحيحة".to_string(),
        ));
    }
    state.login_limiter.clear(&rate_key).await;

    let safety_rec = create_backup_internal(&state, auth.0.id, "injezly-safety-pre-reset").await?;

    let preserve_hash = current_token_hash(&headers);
    let mut summary =
        reset_database_full(pool, auth.0.id, &preserve_hash, payload.seed_sample_menu).await?;
    summary.safety_backup_filename = safety_rec.filename.clone();

    invalidate_remote_policy_cache(&state).await;

    let details = format!(
        "إعادة تهيئة كاملة ({} جدول، عينات القائمة: {}) · نسخة أمان: {}",
        summary.tables_cleared, summary.seeded_sample_menu, safety_rec.filename
    );
    let _ = log_activity(
        pool,
        auth.0.id,
        "إعادة تهيئة قاعدة البيانات بالكامل",
        Some(&details),
        None,
    )
    .await;

    state
        .realtime
        .publish_global("backup_updated", safety_rec.id, Some("reset"))
        .await;
    state
        .realtime
        .publish_global("settings_updated", 0, Some("reset"))
        .await;
    state
        .realtime
        .publish_global("catalog_updated", 0, Some("reset"))
        .await;
    state
        .realtime
        .publish_global("branch_updated", 0, Some("reset"))
        .await;

    Ok(Json(summary))
}

#[derive(Serialize)]
pub struct BackupVerifyResponse {
    pub id: i64,
    pub filename: String,
    pub exists_on_disk: bool,
    pub checksum_match: bool,
    pub decrypt_ok: bool,
    pub valid: bool,
    pub message: String,
}

pub async fn post_verify_backup(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(backup_id): Path<i64>,
) -> Result<Json<BackupVerifyResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let rec = get_backup_record(pool, backup_id).await?;
    let path = safe_backup_path(&state.backup_dir, &rec.filename)?;

    let bytes = match tokio::fs::read(&path).await {
        Ok(b) => b,
        Err(_) => {
            return Ok(Json(BackupVerifyResponse {
                id: rec.id,
                filename: rec.filename,
                exists_on_disk: false,
                checksum_match: false,
                decrypt_ok: false,
                valid: false,
                message: "ملف النسخة الاحتياطية غير موجود على القرص".to_string(),
            }));
        }
    };

    let checksum_match = verify_sha256_constant_time(&bytes, &rec.checksum_sha256);
    let decrypt_ok = decrypt_backup_payload(&bytes, &resolve_backup_secret(&state)).is_ok();
    let valid = checksum_match && decrypt_ok;

    state
        .realtime
        .publish_global(
            "backup_updated",
            rec.id,
            Some(if valid { "verified" } else { "invalid" }),
        )
        .await;

    Ok(Json(BackupVerifyResponse {
        id: rec.id,
        filename: rec.filename,
        exists_on_disk: true,
        checksum_match,
        decrypt_ok,
        valid,
        message: if valid {
            "النسخة الاحتياطية سليمة وموثوقة (SHA-256 + AES-256-GCM)".to_string()
        } else {
            "تحذير: فشل التحقق من سلامة النسخة أو بصمة SHA-256".to_string()
        },
    }))
}

pub async fn get_download_backup(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(backup_id): Path<i64>,
) -> Result<impl IntoResponse, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let rec = get_backup_record(pool, backup_id).await?;
    let path = safe_backup_path(&state.backup_dir, &rec.filename)?;

    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| ApiError::NotFound("ملف النسخة الاحتياطية غير موجود على القرص".to_string()))?;

    Ok((
        StatusCode::OK,
        [
            (CONTENT_TYPE, "application/octet-stream".to_string()),
            (
                CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", rec.filename),
            ),
        ],
        bytes,
    ))
}

pub async fn post_delete_backup(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(backup_id): Path<i64>,
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let filename = delete_backup_record(pool, backup_id).await?;
    if let Ok(path) = safe_backup_path(&state.backup_dir, &filename) {
        let _ = tokio::fs::remove_file(&path).await;
    }

    let details = format!("حذف النسخة الاحتياطية: {filename}");
    let _ = log_activity(pool, auth.0.id, "حذف نسخة احتياطية", Some(&details), None).await;
    state
        .realtime
        .publish_global("backup_updated", backup_id, Some("deleted"))
        .await;
    Ok(Json(OwnerActionResponse {
        success: true,
        id: backup_id,
    }))
}

#[derive(Deserialize)]
pub struct OwnerHistoryQuery {
    pub branch_id: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Deserialize)]
pub struct OwnerAdjustInventoryRequest {
    pub branch_id: i64,
    pub variant_id: i64,
    pub mode: InventoryAdjustMode,
    pub amount: Decimal,
    #[serde(default)]
    pub unit_cost: Option<Decimal>,
    #[serde(default)]
    pub min_stock_level: Option<Decimal>,
    pub notes: Option<String>,
}

#[derive(Deserialize)]
pub struct OwnerInventoryMetaRequest {
    pub branch_id: i64,
    pub variant_id: i64,
    pub unit: Option<String>,
    pub min_stock_level: Option<Decimal>,
    pub cost_per_unit: Option<Decimal>,
}

#[derive(Deserialize)]
pub struct OwnerTransferInventoryRequest {
    pub from_branch_id: i64,
    pub to_branch_id: i64,
    pub variant_id: i64,
    pub amount: Decimal,
    pub notes: Option<String>,
}

#[derive(Serialize)]
pub struct OwnerInventoryTransferResponse {
    pub from: InventoryItemRow,
    pub to: InventoryItemRow,
}

#[derive(Deserialize)]
pub struct OwnerMaterialRequest {
    pub branch_id: Option<i64>,
    pub name: String,
    pub sku: Option<String>,
    pub category: Option<String>,
    #[serde(default = "default_piece_unit")]
    pub unit: String,
    #[serde(default)]
    pub cost_per_unit: Decimal,
    #[serde(default)]
    pub min_stock_level: Decimal,
    #[serde(default)]
    pub initial_quantity: Decimal,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Deserialize)]
pub struct OwnerAdjustMaterialRequest {
    pub branch_id: i64,
    pub material_id: i64,
    pub mode: InventoryAdjustMode,
    pub amount: Decimal,
    pub unit_cost: Option<Decimal>,
    pub notes: Option<String>,
}

#[derive(Deserialize)]
pub struct OwnerTransferMaterialRequest {
    pub from_branch_id: i64,
    pub to_branch_id: i64,
    pub material_id: i64,
    pub amount: Decimal,
    pub notes: Option<String>,
}

#[derive(Serialize)]
pub struct OwnerMaterialTransferResponse {
    pub from: MaterialStockRow,
    pub to: MaterialStockRow,
}

pub async fn get_inventory(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<InventoryItemRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(list_owner_inventory(pool, query.branch_id).await?))
}

pub async fn get_inventory_history(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<OwnerHistoryQuery>,
) -> Result<Json<Vec<InventoryHistoryRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(
        list_owner_inventory_history(pool, query.branch_id, query.limit.unwrap_or(60)).await?,
    ))
}

pub async fn post_adjust_inventory(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<OwnerAdjustInventoryRequest>,
) -> Result<Json<InventoryItemRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = db_adjust_inventory(
        pool,
        AdjustInventoryInput {
            branch_id: payload.branch_id,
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
        "تعديل مخزون (المالك) فرع #{}: {} ({}) -> {}",
        payload.branch_id, updated.product_name, updated.size, updated.quantity
    );
    let _ = log_activity(
        pool,
        auth.0.id,
        "تعديل مخزون من المالك",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            payload.branch_id,
            "inventory_updated",
            updated.variant_id,
            Some("adjusted"),
        )
        .await;
    Ok(Json(updated))
}

pub async fn post_update_inventory_meta(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<OwnerInventoryMetaRequest>,
) -> Result<Json<InventoryItemRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = db_update_inventory_item_meta(
        pool,
        payload.branch_id,
        payload.variant_id,
        payload.unit.as_deref(),
        payload.min_stock_level,
        payload.cost_per_unit,
    )
    .await?;
    let details = format!(
        "تحديث إعدادات مخزون (المالك) فرع #{}: {} ({})",
        payload.branch_id, updated.product_name, updated.size
    );
    let _ = log_activity(pool, auth.0.id, "تحديث بيانات مخزون", Some(&details), None).await;
    state
        .realtime
        .publish(
            payload.branch_id,
            "inventory_updated",
            updated.variant_id,
            Some("meta"),
        )
        .await;
    Ok(Json(updated))
}

pub async fn post_transfer_inventory(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<OwnerTransferInventoryRequest>,
) -> Result<Json<OwnerInventoryTransferResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (from, to) = db_transfer_variant_stock(
        pool,
        auth.0.id,
        payload.from_branch_id,
        payload.to_branch_id,
        payload.variant_id,
        payload.amount,
        payload.notes.as_deref(),
    )
    .await?;
    let details = format!(
        "تحويل {} ({}) من فرع #{} إلى فرع #{} بكمية {}",
        from.product_name, from.size, payload.from_branch_id, payload.to_branch_id, payload.amount
    );
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحويل مخزون بين الفروع",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            payload.from_branch_id,
            "inventory_updated",
            payload.variant_id,
            Some("transfer_out"),
        )
        .await;
    state
        .realtime
        .publish(
            payload.to_branch_id,
            "inventory_updated",
            payload.variant_id,
            Some("transfer_in"),
        )
        .await;
    Ok(Json(OwnerInventoryTransferResponse { from, to }))
}

pub async fn get_materials(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<MaterialStockRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(
        list_materials_with_stock(pool, query.branch_id).await?,
    ))
}

pub async fn post_create_material(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<OwnerMaterialRequest>,
) -> Result<(StatusCode, Json<MaterialStockRow>), ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let created = db_create_material(
        pool,
        payload.branch_id,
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
    let details = format!("إضافة مادة خام: {}", created.name);
    let _ = log_activity(pool, auth.0.id, "إضافة مادة خام", Some(&details), None).await;
    if let Some(bid) = payload.branch_id {
        state
            .realtime
            .publish(
                bid,
                "inventory_updated",
                created.material_id,
                Some("material_created"),
            )
            .await;
    } else {
        state
            .realtime
            .publish_global(
                "inventory_updated",
                created.material_id,
                Some("material_created"),
            )
            .await;
    }
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn post_update_material(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(material_id): Path<i64>,
    Json(payload): Json<OwnerMaterialRequest>,
) -> Result<Json<MaterialStockRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = db_update_material(
        pool,
        None,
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
        .publish_global("inventory_updated", material_id, Some("material_updated"))
        .await;
    Ok(Json(updated))
}

pub async fn post_delete_material(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(material_id): Path<i64>,
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let name = db_delete_material(pool, None, material_id).await?;
    let details = format!("حذف مادة خام: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف مادة خام", Some(&details), None).await;
    state
        .realtime
        .publish_global("inventory_updated", material_id, Some("material_deleted"))
        .await;
    Ok(Json(OwnerActionResponse {
        success: true,
        id: material_id,
    }))
}

pub async fn post_link_material_variants(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(material_id): Path<i64>,
    Json(payload): Json<BulkLinkMaterialInput>,
) -> Result<Json<BulkLinkMaterialResult>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let result = db_bulk_link_material_to_variants(pool, None, material_id, payload).await?;
    let details = format!(
        "ربط مادة خام بأصناف: {} (الوضع: {}، عدد الأصناف: {})",
        result.material_name, result.mode, result.affected_variants
    );
    let _ = log_activity(pool, auth.0.id, "ربط مادة خام بأصناف", Some(&details), None).await;
    state
        .realtime
        .publish_global("inventory_updated", material_id, Some("material_linked"))
        .await;
    state
        .realtime
        .publish_global("catalog_updated", material_id, Some("material_linked"))
        .await;
    Ok(Json(result))
}

pub async fn post_adjust_material(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<OwnerAdjustMaterialRequest>,
) -> Result<Json<MaterialStockRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = db_adjust_material_stock(
        pool,
        AdjustMaterialStockInput {
            branch_id: payload.branch_id,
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
        "تعديل رصيد مادة خام {} فرع #{}: {} ({})",
        updated.name, payload.branch_id, updated.quantity, updated.unit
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
            payload.branch_id,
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
    Query(query): Query<OwnerHistoryQuery>,
) -> Result<Json<Vec<MaterialHistoryRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(
        list_material_history(pool, query.branch_id, query.limit.unwrap_or(60)).await?,
    ))
}

pub async fn post_transfer_material(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<OwnerTransferMaterialRequest>,
) -> Result<Json<OwnerMaterialTransferResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (from, to) = db_transfer_material_stock(
        pool,
        auth.0.id,
        payload.from_branch_id,
        payload.to_branch_id,
        payload.material_id,
        payload.amount,
        payload.notes.as_deref(),
    )
    .await?;
    let details = format!(
        "تحويل مادة خام {} من فرع #{} إلى فرع #{} بكمية {} {}",
        from.name, payload.from_branch_id, payload.to_branch_id, payload.amount, from.unit
    );
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحويل مواد خام بين الفروع",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish(
            payload.from_branch_id,
            "inventory_updated",
            payload.material_id,
            Some("transfer_out"),
        )
        .await;
    state
        .realtime
        .publish(
            payload.to_branch_id,
            "inventory_updated",
            payload.material_id,
            Some("transfer_in"),
        )
        .await;
    Ok(Json(OwnerMaterialTransferResponse { from, to }))
}

#[derive(Deserialize)]
pub struct OwnerModifiersQuery {
    pub branch_id: Option<i64>,
    pub include_inactive: Option<bool>,
}

#[derive(Deserialize)]
pub struct OwnerModifierGroupPayload {
    pub branch_id: Option<i64>,
    #[serde(flatten)]
    pub input: ModifierGroupUpsertInput,
}

pub async fn get_modifiers(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<OwnerModifiersQuery>,
) -> Result<Json<Vec<ModifierGroupRow>>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let groups = list_modifier_groups(
        pool,
        query.branch_id,
        query.include_inactive.unwrap_or(true),
    )
    .await?;
    Ok(Json(groups))
}

pub async fn post_create_modifier(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<OwnerModifierGroupPayload>,
) -> Result<(StatusCode, Json<ModifierGroupRow>), ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let created = db_create_modifier_group(pool, payload.branch_id, payload.input).await?;
    let details = format!("إضافة مجموعة إضافات: {}", created.name);
    let _ = log_activity(pool, auth.0.id, "إضافة مجموعة إضافات", Some(&details), None).await;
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
    Json(payload): Json<ModifierGroupUpsertInput>,
) -> Result<Json<ModifierGroupRow>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = db_update_modifier_group(pool, None, group_id, payload).await?;
    let details = format!("تحديث مجموعة إضافات: {}", updated.name);
    let _ = log_activity(pool, auth.0.id, "تحديث مجموعة إضافات", Some(&details), None).await;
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
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let name = db_delete_modifier_group(pool, None, group_id).await?;
    let details = format!("حذف مجموعة إضافات: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف مجموعة إضافات", Some(&details), None).await;
    state
        .realtime
        .publish_global("catalog_updated", group_id, Some("modifier_deleted"))
        .await;
    Ok(Json(OwnerActionResponse {
        success: true,
        id: group_id,
    }))
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveSessionItemResponse {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub user_name: String,
    pub role: String,
    pub branch_id: Option<i64>,
    pub branch_name: Option<String>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub last_activity: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub is_current: bool,
    pub is_remote: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteAccessOverviewResponse {
    pub policy: RemoteAccessSettingsPayload,
    pub tailscale: TailscaleStatusPayload,
    pub active_port: u16,
    pub lan_urls: Vec<String>,
    pub current_access_mode: &'static str,
    pub sessions: Vec<ActiveSessionItemResponse>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RevokeRemoteSessionsResponse {
    pub success: bool,
    pub revoked_count: u64,
}

fn current_token_hash(headers: &HeaderMap) -> String {
    extract_token_from_headers(headers)
        .map(|raw| hash_session_token(&raw))
        .unwrap_or_default()
}

async fn build_remote_access_overview(
    state: &AppState,
    client_ip: IpAddr,
    headers: &HeaderMap,
) -> Result<RemoteAccessOverviewResponse, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let policy = load_remote_policy(state).await?;
    let origin = classify_client_ip(client_ip, &policy.custom_cidrs);

    let active_port = state.bind_port;
    let tailscale = probe_tailscale_status(active_port).await;

    let mut lan_urls: Vec<String> = detect_lan_ipv4_addresses()
        .into_iter()
        .filter(|ip| {
            ip.parse::<IpAddr>()
                .map(|addr| !matches!(classify_client_ip(addr, &[]), AccessOrigin::RemoteVpn))
                .unwrap_or(true)
        })
        .map(|ip| format!("http://{ip}:{active_port}"))
        .collect();
    let local_url = format!("http://127.0.0.1:{active_port}");
    if !lan_urls.contains(&local_url) {
        lan_urls.push(local_url);
    }

    let token_hash = current_token_hash(headers);
    let raw_sessions = list_active_sessions(pool, &token_hash).await?;
    let sessions = raw_sessions
        .into_iter()
        .map(|s| {
            let is_remote = s
                .ip_address
                .as_deref()
                .and_then(|ip| ip.trim().parse::<IpAddr>().ok())
                .map(|addr| classify_client_ip(addr, &policy.custom_cidrs).is_remote())
                .unwrap_or(false);
            ActiveSessionItemResponse {
                id: s.id,
                user_id: s.user_id,
                username: s.username,
                user_name: s.user_name,
                role: s.role,
                branch_id: s.branch_id,
                branch_name: s.branch_name,
                ip_address: s.ip_address,
                user_agent: s.user_agent,
                last_activity: s.last_activity,
                expires_at: s.expires_at,
                created_at: s.created_at,
                is_current: s.is_current,
                is_remote,
            }
        })
        .collect();

    Ok(RemoteAccessOverviewResponse {
        policy: policy.settings,
        tailscale,
        active_port,
        lan_urls,
        current_access_mode: origin.as_str(),
        sessions,
    })
}

pub async fn get_remote_access(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    auth: AuthenticatedUser,
    headers: HeaderMap,
) -> Result<Json<RemoteAccessOverviewResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    Ok(Json(
        build_remote_access_overview(&state, client_ip, &headers).await?,
    ))
}

pub async fn post_remote_access(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    Json(payload): Json<RemoteAccessSettingsPayload>,
) -> Result<Json<RemoteAccessOverviewResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

    if let Err(err_msg) = parse_cidr_list(&payload.remote_custom_cidrs) {
        return Err(ApiError::Unprocessable(err_msg));
    }

    let updated = update_remote_access_settings(pool, &payload).await?;
    invalidate_remote_policy_cache(&state).await;

    let details = format!(
        "تفعيل={}, مدير_الفرع={}, قراءة_فقط={}, نطاقات={}",
        updated.remote_access_enabled,
        updated.remote_allow_branch_manager,
        updated.remote_read_only,
        updated.remote_custom_cidrs
    );
    let client_ip_str = client_ip.to_string();
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحديث إعدادات الوصول عن بُعد",
        Some(&details),
        Some(&client_ip_str),
    )
    .await;

    state
        .realtime
        .publish_global("remote_access_updated", auth.0.id, Some("updated"))
        .await;

    Ok(Json(
        build_remote_access_overview(&state, client_ip, &headers).await?,
    ))
}

pub async fn post_revoke_session(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    auth: AuthenticatedUser,
    headers: HeaderMap,
    Path(session_id): Path<i64>,
) -> Result<Json<OwnerActionResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

    let token_hash = current_token_hash(&headers);
    let sessions = list_active_sessions(pool, &token_hash).await?;
    let Some(target) = sessions.into_iter().find(|s| s.id == session_id) else {
        return Err(ApiError::NotFound(
            "الجلسة غير موجودة أو منتهية".to_string(),
        ));
    };
    if target.is_current {
        return Err(ApiError::Unprocessable(
            "لا يمكن إنهاء الجلسة الحالية من هذه الشاشة؛ استخدم زر تسجيل الخروج بدلاً من ذلك"
                .to_string(),
        ));
    }

    let deleted = delete_session_by_id(pool, session_id).await?;
    if !deleted {
        return Err(ApiError::NotFound(
            "الجلسة غير موجودة أو منتهية".to_string(),
        ));
    }

    let details = format!(
        "إنهاء جلسة للمستخدم {} ({})",
        target.username,
        target.ip_address.as_deref().unwrap_or("-")
    );
    let client_ip_str = client_ip.to_string();
    let _ = log_activity(
        pool,
        auth.0.id,
        "إنهاء جلسة نشطة",
        Some(&details),
        Some(&client_ip_str),
    )
    .await;

    state
        .realtime
        .publish_global("session_revoked", target.user_id, Some("revoked"))
        .await;

    Ok(Json(OwnerActionResponse {
        success: true,
        id: session_id,
    }))
}

pub async fn post_revoke_remote_sessions(
    State(state): State<AppState>,
    ClientIp(client_ip): ClientIp,
    auth: AuthenticatedUser,
    headers: HeaderMap,
) -> Result<Json<RevokeRemoteSessionsResponse>, ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

    let policy = load_remote_policy(&state).await?;
    let token_hash = current_token_hash(&headers);
    let sessions = list_active_sessions(pool, &token_hash).await?;
    let target_ids: Vec<i64> = sessions
        .into_iter()
        .filter(|s| {
            !s.is_current
                && s.ip_address
                    .as_deref()
                    .and_then(|ip| ip.trim().parse::<IpAddr>().ok())
                    .map(|addr| classify_client_ip(addr, &policy.custom_cidrs).is_remote())
                    .unwrap_or(false)
        })
        .map(|s| s.id)
        .collect();

    let revoked_count = delete_sessions_by_ids(pool, &target_ids).await?;
    if revoked_count > 0 {
        state
            .realtime
            .publish_global("session_revoked", 0, Some("remote_revoked"))
            .await;
    }
    let details = format!("إنهاء {revoked_count} جلسة بعيدة");
    let client_ip_str = client_ip.to_string();
    let _ = log_activity(
        pool,
        auth.0.id,
        "إنهاء كل الجلسات البعيدة",
        Some(&details),
        Some(&client_ip_str),
    )
    .await;

    Ok(Json(RevokeRemoteSessionsResponse {
        success: true,
        revoked_count,
    }))
}

#[derive(Serialize)]
pub struct DisplayPreferencesResponse {
    pub numeral_system: String,
}

pub async fn get_display_preferences(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<DisplayPreferencesResponse>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let target_branch = match auth.0.role {
        UserRole::Owner => query.branch_id,
        _ => auth.0.branch_id.or(query.branch_id),
    };
    let numeral_system = if let Some(bid) = target_branch {
        get_branch_settings(pool, bid)
            .await
            .map(|s| s.numeral_system)
            .unwrap_or_else(|_| "western".to_string())
    } else {
        get_owner_settings(pool)
            .await
            .map(|s| s.numeral_system)
            .unwrap_or_else(|_| "western".to_string())
    };
    Ok(Json(DisplayPreferencesResponse { numeral_system }))
}

fn ensure_owner_or_manager(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    if matches!(auth.0.role, UserRole::Owner | UserRole::BranchManager) {
        Ok(())
    } else {
        Err(ApiError::Forbidden(
            "هذه الصلاحية متاحة للمالك ومدير الفرع فقط".to_string(),
        ))
    }
}

pub async fn get_shared_backup_schedule(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<AutoBackupSchedulePayload>, ApiError> {
    ensure_owner_or_manager(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(get_auto_backup_schedule(pool).await?))
}

pub async fn post_shared_backup_schedule(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<AutoBackupSchedulePayload>,
) -> Result<Json<AutoBackupSchedulePayload>, ApiError> {
    ensure_owner_or_manager(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let updated = update_auto_backup_schedule(pool, payload).await?;
    let details = format!(
        "تفعيل: {} | التكرار: {} | الوقت: {} | الاحتفاظ: {}",
        updated.enabled, updated.frequency, updated.backup_time, updated.retention_count
    );
    let _ = log_activity(
        pool,
        auth.0.id,
        "تحديث جدول النسخ الاحتياطي التلقائي",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish_global("backup_updated", 0, Some("schedule_updated"))
        .await;
    Ok(Json(updated))
}

pub async fn get_shared_backups_list(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Json<Vec<BackupRecordRow>>, ApiError> {
    ensure_owner_or_manager(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    Ok(Json(list_backup_records(pool).await?))
}

pub async fn post_shared_run_backup_now(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<(StatusCode, Json<BackupRecordRow>), ApiError> {
    ensure_owner_or_manager(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let rec = create_backup_internal(&state, auth.0.id, "injezly-backup").await?;
    let details = format!("ملف: {} ({} bytes)", rec.filename, rec.size_bytes);
    let _ = log_activity(
        pool,
        auth.0.id,
        "إنشاء نسخة احتياطية مشفرة",
        Some(&details),
        None,
    )
    .await;
    state
        .realtime
        .publish_global("backup_updated", rec.id, Some("created"))
        .await;
    Ok((StatusCode::CREATED, Json(rec)))
}

fn parse_hh_mm(raw: &str) -> (u32, u32) {
    let mut parts = raw.trim().split(':');
    let h = parts
        .next()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&v| v < 24)
        .unwrap_or(3);
    let m = parts
        .next()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&v| v < 60)
        .unwrap_or(0);
    (h, m)
}

pub fn evaluate_auto_backup_due(
    schedule: &AutoBackupSchedulePayload,
    now_local: DateTime<Local>,
) -> bool {
    if !schedule.enabled {
        return false;
    }
    let last_run_utc = schedule
        .last_run_at
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc));
    let now_utc = now_local.with_timezone(&Utc);
    let (target_h, target_m) = parse_hh_mm(&schedule.backup_time);

    match schedule.frequency.as_str() {
        "every_6h" => last_run_utc
            .map(|lr| now_utc - lr >= Duration::hours(6))
            .unwrap_or(true),
        "every_12h" => last_run_utc
            .map(|lr| now_utc - lr >= Duration::hours(12))
            .unwrap_or(true),
        "weekly" => {
            let today_wd = now_local.weekday().num_days_from_sunday() as i32;
            let reached_time = now_local.hour() > target_h
                || (now_local.hour() == target_h && now_local.minute() >= target_m);
            if today_wd != schedule.weekday.clamp(0, 6) || !reached_time {
                return false;
            }
            last_run_utc
                .map(|lr| lr.with_timezone(&Local).date_naive() < now_local.date_naive())
                .unwrap_or(true)
        }
        _ => {
            let reached_time = now_local.hour() > target_h
                || (now_local.hour() == target_h && now_local.minute() >= target_m);
            if !reached_time {
                return false;
            }
            last_run_utc
                .map(|lr| lr.with_timezone(&Local).date_naive() < now_local.date_naive())
                .unwrap_or(true)
        }
    }
}

pub async fn run_scheduled_backup_if_due(
    state: &AppState,
    now_local: DateTime<Local>,
) -> Result<Option<BackupRecordRow>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let schedule = get_auto_backup_schedule(pool).await?;
    if !evaluate_auto_backup_due(&schedule, now_local) {
        return Ok(None);
    }

    let owner_id: i64 = sqlx::query_scalar(
        "SELECT id FROM users WHERE role = 'owner' AND deleted_at IS NULL ORDER BY id ASC LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(cafe_db::pos_repo::PosRepoError::Database)?
    .unwrap_or(1);

    let now_rfc3339 = now_local.with_timezone(&Utc).to_rfc3339();
    match create_backup_internal(state, owner_id, "injezly-auto-backup").await {
        Ok(rec) => {
            let keep = schedule.retention_count.clamp(1, 90) as usize;
            if let Ok(auto_rows) = list_auto_backup_records_for_pruning(pool).await {
                for stale in auto_rows.into_iter().skip(keep) {
                    if let Ok(fname) = delete_backup_record(pool, stale.id).await {
                        if let Ok(path) = safe_backup_path(&state.backup_dir, &fname) {
                            let _ = tokio::fs::remove_file(path).await;
                        }
                    }
                }
            }
            let _ = record_auto_backup_result(pool, &now_rfc3339, None).await;
            let details = format!("نسخة تلقائية: {} ({} bytes)", rec.filename, rec.size_bytes);
            let _ = log_activity(
                pool,
                owner_id,
                "إنشاء نسخة احتياطية تلقائية",
                Some(&details),
                None,
            )
            .await;
            state
                .realtime
                .publish_global("backup_updated", rec.id, Some("auto_created"))
                .await;
            Ok(Some(rec))
        }
        Err(err) => {
            let _ = record_auto_backup_result(pool, &now_rfc3339, Some(&err.to_string())).await;
            Err(err)
        }
    }
}

pub fn spawn_auto_backup_scheduler(state: AppState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(60));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            if state.db.is_none() {
                continue;
            }
            if let Err(err) = run_scheduled_backup_if_due(&state, Local::now()).await {
                tracing::warn!("auto backup scheduler error: {err}");
            }
        }
    });
}

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn csv_cell_neutralizes_formulas_and_preserves_numbers() {
        assert_eq!(csv_cell("=CMD|' /C calc'!A0"), "'=CMD|' /C calc'!A0");
        assert_eq!(csv_cell("+1+1"), "'+1+1");
        assert_eq!(csv_cell("@SUM(1,2)"), "\"'@SUM(1,2)\"");
        assert_eq!(csv_cell("-2+3+cmd"), "'-2+3+cmd");
        assert_eq!(csv_cell("-42.50"), "-42.50");
        assert_eq!(csv_cell("قهوة, وسط"), "\"قهوة, وسط\"");
        assert_eq!(csv_cell("قهوة، وسط"), "قهوة، وسط");
    }

    #[test]
    fn safe_backup_path_rejects_traversal_colons_and_control_chars() {
        let dir = StdPath::new("backups");
        assert!(safe_backup_path(dir, "../secret.injzbk").is_err());
        assert!(safe_backup_path(dir, "sub/file.injzbk").is_err());
        assert!(safe_backup_path(dir, r"sub\file.injzbk").is_err());
        assert!(safe_backup_path(dir, "C:evil.injzbk").is_err());
        assert!(safe_backup_path(dir, "bad\0name.injzbk").is_err());
        assert!(safe_backup_path(dir, "injezly-backup-2026.injzbk").is_ok());
    }
}
