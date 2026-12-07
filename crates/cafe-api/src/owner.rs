use crate::auth::AuthenticatedUser;
use crate::error::ApiError;
use crate::pos::BranchQuery;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use cafe_db::auth_repo::log_activity;
use cafe_db::owner_repo::{
    build_logical_snapshot_json, create_branch as db_create_branch,
    create_category as db_create_category, create_owner_user as db_create_owner_user,
    create_product as db_create_product, delete_backup_record, delete_branch as db_delete_branch,
    delete_category as db_delete_category, delete_currency as db_delete_currency,
    delete_owner_user as db_delete_owner_user, delete_product as db_delete_product,
    get_backup_record, get_financial_report, get_owner_branch_details, get_owner_overview,
    get_owner_settings, insert_backup_record, list_activity_logs, list_backup_records,
    list_currencies, list_owner_branches, list_owner_catalog, list_owner_users,
    reset_owner_user_password as db_reset_owner_user_password,
    set_default_currency as db_set_default_currency, update_branch as db_update_branch,
    update_category as db_update_category, update_owner_settings,
    update_owner_user as db_update_owner_user, update_product as db_update_product,
    upsert_currency as db_upsert_currency, ActivityLogRow, BackupRecordRow, BranchUpsertInput,
    CategoryUpsertInput, CurrencyRow, CurrencyUpsertInput, FinancialReport, OwnerBranchDetails,
    OwnerBranchRow, OwnerCatalog, OwnerCategoryRow, OwnerOverview, OwnerProductRow,
    OwnerUserCreateInput, OwnerUserRow, OwnerUserUpdateInput, ProductUpsertInput,
    ProductVariantInput, SystemSettingsPayload,
};
use cafe_domain::UserRole;
use cafe_security::backup::{
    decrypt_backup_payload, encrypt_backup_payload, sha256_hex, verify_sha256_constant_time,
};
use cafe_security::password::hash_password;
use chrono::{Duration, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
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
    {
        return Err(ApiError::Unprocessable(
            "اسم ملف النسخة غير صالح".to_string(),
        ));
    }
    Ok(dir.join(filename))
}

pub(crate) fn csv_cell(val: &str) -> String {
    if val.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", val.replace('"', "\"\""))
    } else {
        val.to_string()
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
}

fn default_true() -> bool {
    true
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
    #[serde(default)]
    pub branch_ids: Vec<i64>,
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
            branch_ids: payload.branch_ids,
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
            branch_ids: payload.branch_ids,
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
    if payload.password.len() < 8 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور يجب أن تكون 8 أحرف على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let password_hash = hash_password(&payload.password)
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
    if payload.new_password.len() < 8 {
        return Err(ApiError::Unprocessable(
            "كلمة المرور الجديدة يجب أن تكون 8 أحرف على الأقل".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let new_hash = hash_password(&payload.new_password)
        .map_err(|_| ApiError::Internal("تعذر تشفير كلمة المرور".to_string()))?;

    let name = db_reset_owner_user_password(pool, user_id, &new_hash).await?;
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
    let details = format!("حذف المستخدم: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف مستخدم", Some(&details), None).await;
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
        "summary,net_sales,{},{},{}\n",
        report.invoices_count, report.net_sales, report.currency_code
    ));
    csv.push_str(&format!(
        "summary,estimated_profit,{},{},margin={}%\n",
        report.invoices_count, report.estimated_profit, report.profit_margin_pct
    ));
    for p in &report.payment_breakdown {
        csv.push_str(&format!(
            "payment,{},{},{},\n",
            csv_cell(&p.payment_method),
            p.invoices_count,
            p.total_amount
        ));
    }
    for d in &report.daily_series {
        csv.push_str(&format!(
            "daily,{},{},{},discount={};tax={}\n",
            d.date, d.invoices_count, d.net_sales, d.discounts, d.tax_amount
        ));
    }
    for prod in &report.top_products {
        csv.push_str(&format!(
            "product,{},{},{},\n",
            csv_cell(&prod.product_name),
            prod.units_sold,
            prod.revenue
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

pub async fn post_create_backup(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<(StatusCode, Json<BackupRecordRow>), ApiError> {
    auth.require_role(UserRole::Owner)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;

    tokio::fs::create_dir_all(&state.backup_dir)
        .await
        .map_err(|e| ApiError::Internal(format!("تعذر إنشاء مجلد النسخ الاحتياطي: {e}")))?;

    let snapshot = build_logical_snapshot_json(pool).await?;
    let plaintext = serde_json::to_vec(&snapshot)
        .map_err(|e| ApiError::Internal(format!("تعذر ترميز النسخة الاحتياطية: {e}")))?;
    let encrypted = encrypt_backup_payload(&plaintext, &resolve_backup_secret(&state))
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let checksum = sha256_hex(&encrypted);
    let size_bytes = encrypted.len() as i64;

    let filename = format!(
        "injezly-backup-{}-{}.injzbk",
        Utc::now().format("%Y%m%dT%H%M%S%3fZ"),
        auth.0.id
    );
    let path = safe_backup_path(&state.backup_dir, &filename)?;
    tokio::fs::write(&path, &encrypted)
        .await
        .map_err(|e| ApiError::Internal(format!("تعذر حفظ ملف النسخة الاحتياطية: {e}")))?;

    let rec = match insert_backup_record(pool, &filename, size_bytes, &checksum, auth.0.id).await {
        Ok(r) => r,
        Err(err) => {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(err.into());
        }
    };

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
