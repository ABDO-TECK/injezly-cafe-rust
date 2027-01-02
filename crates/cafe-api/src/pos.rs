use crate::auth::{verify_password_async, AuthenticatedUser};
use crate::error::ApiError;
use crate::rate_limit::LoginRateLimiter;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use cafe_db::auth_repo::{find_active_user_by_username, log_activity};
use cafe_db::pos_repo::{
    add_items_to_order, cancel_invoice as db_cancel_invoice, cancel_order as db_cancel_order,
    close_cashier_shift as db_close_cashier_shift, complete_prepaid_delivery_order,
    create_delivery_driver as db_create_delivery_driver, create_pos_order,
    delete_delivery_driver as db_delete_delivery_driver, direct_checkout as db_direct_checkout,
    dispatch_delivery_order, edit_existing_order,
    get_active_cashier_shift as db_get_active_cashier_shift, get_branch_order_detail,
    get_invoice_receipt, get_shift_full_report as db_get_shift_full_report, get_shift_summary,
    list_branch_invoices, list_branch_orders, list_cashier_shifts as db_list_cashier_shifts,
    list_delivery_drivers_all as db_list_delivery_drivers_all, list_pos_catalog,
    open_cashier_shift as db_open_cashier_shift, pay_existing_order, remove_item_from_order,
    restore_cancelled_order as db_restore_cancelled_order,
    search_delivery_customers as db_search_delivery_customers,
    update_delivery_driver as db_update_delivery_driver,
    update_order_driver_name as db_update_order_driver_name,
    update_order_item as db_update_order_item, CashierShiftRecord, CreateOrderInput,
    DeliveryCustomerSuggestion, DeliveryDriverRecord, DirectCheckoutInput, EditOrderInput,
    InvoiceReceipt, InvoiceSummary, OrderDetail, OrderItemInput, PayOrderInput, PosCatalog,
    ShiftFullReport, ShiftSummary, UpdateOrderItemInput,
};
use cafe_domain::{OrderType, ServiceChargeType, UserRole};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

pub(crate) fn resolve_branch_scope_user(
    user: &cafe_db::auth_repo::AuthUser,
    requested_branch_id: Option<i64>,
) -> Result<i64, ApiError> {
    if user.role == UserRole::Owner {
        requested_branch_id
            .or(user.branch_id)
            .ok_or_else(|| ApiError::Unprocessable("يجب تحديد الفرع لهذه العملية".to_string()))
    } else {
        let assigned = user
            .branch_id
            .ok_or_else(|| ApiError::Forbidden("هذا الحساب غير مرتبط بأي فرع نشط".to_string()))?;
        if let Some(req) = requested_branch_id {
            if req != assigned {
                return Err(ApiError::Forbidden(
                    "لا يمكنك الوصول إلى بيانات فرع آخر".to_string(),
                ));
            }
        }
        Ok(assigned)
    }
}

pub(crate) fn resolve_branch_scope(
    auth: &AuthenticatedUser,
    requested_branch_id: Option<i64>,
) -> Result<i64, ApiError> {
    resolve_branch_scope_user(&auth.0, requested_branch_id)
}

fn require_floor_or_pos_operator(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner | UserRole::BranchManager | UserRole::Cashier | UserRole::Waiter => Ok(()),
        _ => Err(ApiError::Forbidden(
            "هذه العملية غير متاحة لهذا الدور".to_string(),
        )),
    }
}

fn require_floor_or_pos_writer(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Cashier | UserRole::Waiter => Ok(()),
        _ => Err(ApiError::Forbidden(
            "إدارة وتعديل الطلبات مخصصة للنادل والكاشير فقط (للمدير والمالك حق المشاهدة)"
                .to_string(),
        )),
    }
}

fn require_pos_operator(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner | UserRole::BranchManager | UserRole::Cashier => Ok(()),
        _ => Err(ApiError::Forbidden(
            "هذه العملية مخصصة للكاشير ومدير الفرع والمالك فقط".to_string(),
        )),
    }
}

pub(crate) async fn ensure_waiter_dine_in_order(
    pool: &sqlx::PgPool,
    branch_id: i64,
    order_id: i64,
    auth: &AuthenticatedUser,
) -> Result<(), ApiError> {
    if auth.0.role != UserRole::Waiter {
        return Ok(());
    }
    let ord_type: Option<String> = sqlx::query_scalar(
        "SELECT order_type FROM orders WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL LIMIT 1",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(pool)
    .await
    .map_err(cafe_db::pos_repo::PosRepoError::Database)?;

    if let Some(t) = ord_type {
        if t != OrderType::DineIn.as_str() {
            return Err(ApiError::Forbidden(
                "صلاحية النادل مقتصرة على طلبات الصالة والطاولات فقط".to_string(),
            ));
        }
    }
    Ok(())
}

fn require_cashier_only(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Cashier => Ok(()),
        _ => Err(ApiError::Forbidden(
            "تحصيل فواتير الطلبات مخصص لحساب الكاشير فقط".to_string(),
        )),
    }
}

async fn verify_manager_credentials(
    pool: &sqlx::PgPool,
    limiter: &LoginRateLimiter,
    caller_user_id: i64,
    branch_id: i64,
    username: &str,
    password: &str,
) -> Result<(i64, String, String), ApiError> {
    let trimmed_user = username.trim();
    if trimmed_user.is_empty() || password.is_empty() {
        return Err(ApiError::Unprocessable(
            "يرجى إدخال اسم المستخدم وكلمة مرور المدير".to_string(),
        ));
    }

    let mgr_rate_key = format!("mgr:{caller_user_id}:{}", trimmed_user.to_ascii_lowercase());
    let caller_rate_key = format!("mgr_caller:{caller_user_id}");
    if limiter.is_blocked(&mgr_rate_key).await || limiter.is_blocked(&caller_rate_key).await {
        return Err(ApiError::TooManyRequests(
            "تجاوزت عدد محاولات اعتماد المدير المسموح بها. يرجى الانتظار دقيقة واحدة.".to_string(),
        ));
    }

    let Some(mgr) = find_active_user_by_username(pool, trimmed_user).await? else {
        limiter.record_failure(&mgr_rate_key).await;
        limiter.record_failure(&caller_rate_key).await;
        return Err(ApiError::Unauthorized(
            "بيانات اعتماد المدير غير صحيحة أو الحساب معطل".to_string(),
        ));
    };

    let valid_pw = verify_password_async(password.to_string(), mgr.password.clone())
        .await
        .map(|o| o.valid)
        .unwrap_or(false);
    let auth_user = mgr
        .into_auth_user()
        .ok_or_else(|| ApiError::Unauthorized("تعذر التحقق من صلاحية الحساب".to_string()))?;

    let allowed_scope = match auth_user.role {
        UserRole::Owner => true,
        UserRole::BranchManager => auth_user.branch_id == Some(branch_id),
        _ => false,
    };
    if !allowed_scope {
        limiter.record_failure(&mgr_rate_key).await;
        limiter.record_failure(&caller_rate_key).await;
        return Err(ApiError::Forbidden(
            "هذا الحساب لا يملك صلاحية اعتماد مدير لهذا الفرع".to_string(),
        ));
    }

    if !valid_pw {
        limiter.record_failure(&mgr_rate_key).await;
        limiter.record_failure(&caller_rate_key).await;
        return Err(ApiError::Unauthorized(
            "كلمة مرور المدير غير صحيحة".to_string(),
        ));
    }

    limiter.clear(&mgr_rate_key).await;
    limiter.clear(&caller_rate_key).await;

    Ok((
        auth_user.id,
        auth_user.name,
        auth_user.role.as_str().to_string(),
    ))
}

#[derive(Deserialize)]
pub struct BranchQuery {
    pub branch_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct OrdersQuery {
    pub branch_id: Option<i64>,
    pub status: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Deserialize)]
pub struct InvoicesQuery {
    pub branch_id: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Deserialize)]
pub struct CreateOrderRequest {
    pub branch_id: Option<i64>,
    pub order_type: OrderType,
    pub table_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address: Option<String>,
    pub driver_name: Option<String>,
    pub notes: Option<String>,
    pub items: Vec<OrderItemInput>,
}

fn normalize_payment_method_code(raw: &str) -> Result<String, ApiError> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else if c.is_whitespace() {
                '_'
            } else {
                c
            }
        })
        .collect();
    if cleaned.is_empty() {
        return Err(ApiError::Unprocessable("طريقة الدفع مطلوبة".to_string()));
    }
    if cleaned.chars().count() > 64 {
        return Err(ApiError::Unprocessable(
            "رمز طريقة الدفع طويل جداً (الحد الأقصى 64 حرفاً)".to_string(),
        ));
    }
    Ok(cleaned)
}

#[allow(clippy::too_many_arguments)]
async fn authorize_manager_or_approval(
    pool: &sqlx::PgPool,
    limiter: &LoginRateLimiter,
    branch_id: i64,
    requester_id: i64,
    allowed_actions: &[&str],
    mgr_user: Option<&str>,
    mgr_pass: Option<&str>,
    approval_request_id: Option<i64>,
) -> Result<(i64, String, String), ApiError> {
    if let Some(req_id) = approval_request_id {
        let consumed = cafe_db::approval_repo::consume_approved_request(
            pool,
            req_id,
            branch_id,
            requester_id,
            allowed_actions,
        )
        .await?;
        let reviewer_id = consumed.reviewer_id.unwrap_or(0);
        let reviewer_name = consumed
            .reviewer_name
            .unwrap_or_else(|| "الإدارة".to_string());
        return Ok((reviewer_id, reviewer_name, "approval".to_string()));
    }
    let u = mgr_user.unwrap_or("").trim();
    let p = mgr_pass.unwrap_or("");
    if u.is_empty() || p.is_empty() {
        return Err(ApiError::Forbidden(
            "يتطلب اعتماد مدير الفرع أو المالك (كلمة المرور أو طلب موافقة معتمد)".to_string(),
        ));
    }
    let (mid, mname, role) =
        verify_manager_credentials(pool, limiter, requester_id, branch_id, u, p).await?;
    Ok((mid, mname, role))
}

#[derive(Deserialize)]
pub struct PayOrderRequest {
    pub branch_id: Option<i64>,
    pub payment_method: String,
    pub discount: Option<Decimal>,
    pub discount_reason: Option<String>,
    pub service_charge_type: Option<ServiceChargeType>,
    pub service_charge_value: Option<Decimal>,
    pub amount_paid: Option<Decimal>,
    pub notes: Option<String>,
    #[serde(default)]
    pub approval_request_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct DirectCheckoutRequest {
    pub branch_id: Option<i64>,
    pub order_type: OrderType,
    pub table_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address: Option<String>,
    pub driver_name: Option<String>,
    pub payment_method: String,
    pub discount: Option<Decimal>,
    pub discount_reason: Option<String>,
    pub service_charge_type: Option<ServiceChargeType>,
    pub service_charge_value: Option<Decimal>,
    pub amount_paid: Option<Decimal>,
    pub notes: Option<String>,
    pub items: Vec<OrderItemInput>,
    #[serde(default)]
    pub approval_request_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct CancelOrderRequest {
    pub branch_id: Option<i64>,
    pub reason: Option<String>,
    #[serde(default)]
    pub manager_username: Option<String>,
    #[serde(default)]
    pub manager_password: Option<String>,
    #[serde(default)]
    pub approval_request_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct AddOrderItemsRequest {
    pub branch_id: Option<i64>,
    pub items: Vec<OrderItemInput>,
    pub notes: Option<String>,
}

#[derive(Deserialize)]
pub struct RemoveOrderItemRequest {
    pub branch_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct EditOrderRequest {
    pub branch_id: Option<i64>,
    pub table_id: Option<i64>,
    pub notes: Option<String>,
    #[serde(default)]
    pub customer_name: Option<String>,
    #[serde(default)]
    pub customer_phone: Option<String>,
    #[serde(default)]
    pub customer_address: Option<String>,
    #[serde(default)]
    pub driver_name: Option<String>,
    pub items: Vec<OrderItemInput>,
    #[serde(default)]
    pub manager_username: Option<String>,
    #[serde(default)]
    pub manager_password: Option<String>,
    #[serde(default)]
    pub approval_request_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct UpdateOrderItemRequest {
    pub branch_id: Option<i64>,
    pub quantity: Decimal,
    pub notes: Option<String>,
}

#[derive(Deserialize)]
pub struct RestoreOrderRequest {
    pub branch_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct VerifyManagerRequest {
    pub branch_id: Option<i64>,
    pub username: String,
    pub password: String,
    pub action: Option<String>,
}

#[derive(Serialize)]
pub struct VerifyManagerResponse {
    pub authorized: bool,
    pub manager_id: i64,
    pub manager_name: String,
    pub role: String,
}

#[derive(Deserialize)]
pub struct CancelInvoiceRequest {
    pub branch_id: Option<i64>,
    pub reason: Option<String>,
    pub manager_username: Option<String>,
    pub manager_password: Option<String>,
    #[serde(default)]
    pub approval_request_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct CustomerSearchQuery {
    pub branch_id: Option<i64>,
    pub q: Option<String>,
}

#[derive(Deserialize)]
pub struct DispatchDeliveryRequest {
    pub branch_id: Option<i64>,
    pub driver_name: Option<String>,
}

#[derive(Deserialize)]
pub struct CompletePrepaidDeliveryRequest {
    pub branch_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct DriversQuery {
    pub branch_id: Option<i64>,
    pub include_inactive: Option<bool>,
}

#[derive(Deserialize)]
pub struct CreateDriverRequest {
    pub branch_id: Option<i64>,
    pub name: String,
    pub phone: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdateDriverRequest {
    pub branch_id: Option<i64>,
    pub name: String,
    pub phone: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Deserialize)]
pub struct UpdateOrderDriverRequest {
    pub branch_id: Option<i64>,
    pub driver_name: Option<String>,
}

#[derive(Deserialize)]
pub struct OpenShiftRequest {
    pub branch_id: Option<i64>,
    pub opening_cash: Option<Decimal>,
    pub opening_notes: Option<String>,
}

#[derive(Deserialize)]
pub struct CloseShiftRequest {
    pub branch_id: Option<i64>,
    pub closing_cash: Decimal,
    pub closing_notes: Option<String>,
}

#[derive(Deserialize)]
pub struct ShiftsListQuery {
    pub branch_id: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Serialize)]
pub struct ActiveShiftResponse {
    pub active_shift: Option<CashierShiftRecord>,
    pub live_report: Option<ShiftFullReport>,
    pub daily_summary: ShiftSummary,
}

pub async fn get_catalog(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<PosCatalog>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let catalog = list_pos_catalog(pool, branch_id).await?;
    Ok(Json(catalog))
}

pub async fn list_orders(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<OrdersQuery>,
) -> Result<Json<Vec<OrderDetail>>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let orders = list_branch_orders(
        pool,
        branch_id,
        query.status.as_deref(),
        query.limit.unwrap_or(40),
    )
    .await?;
    Ok(Json(orders))
}

pub async fn create_order(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateOrderRequest>,
) -> Result<(StatusCode, Json<OrderDetail>), ApiError> {
    require_floor_or_pos_writer(&auth)?;
    if auth.0.role == UserRole::Waiter && payload.order_type != OrderType::DineIn {
        return Err(ApiError::Forbidden(
            "صلاحية النادل مقتصرة على إنشاء طلبات الصالة والطاولات فقط".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let order = create_pos_order(
        pool,
        CreateOrderInput {
            branch_id,
            user_id: auth.0.id,
            order_type: payload.order_type,
            table_id: payload.table_id,
            customer_name: payload.customer_name,
            customer_phone: payload.customer_phone,
            customer_address: payload.customer_address,
            driver_name: payload.driver_name,
            notes: payload.notes,
            items: payload.items,
            require_cashier_open_shift: auth.0.role == UserRole::Cashier,
        },
    )
    .await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_created",
            order.order.id,
            Some(order.order.status.as_str()),
        )
        .await;
    if let Some(tid) = order.order.table_id {
        state
            .realtime
            .publish(branch_id, "table_updated", tid, Some("occupied"))
            .await;
    }
    if order.order.requires_barista {
        crate::printing::try_auto_print_kitchen_ticket(
            &state,
            branch_id,
            auth.0.id,
            order.order.id,
        )
        .await;
    }

    Ok((StatusCode::CREATED, Json(order)))
}

pub async fn pay_order(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    Json(payload): Json<PayOrderRequest>,
) -> Result<Json<InvoiceReceipt>, ApiError> {
    require_cashier_only(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;

    let payment_method = normalize_payment_method_code(&payload.payment_method)?;
    let mut approver_note = String::new();
    if let Some(req_id) = payload.approval_request_id {
        let (_, mgr_name, _) = authorize_manager_or_approval(
            pool,
            &state.login_limiter,
            branch_id,
            auth.0.id,
            &["discount"],
            None,
            None,
            Some(req_id),
        )
        .await?;
        approver_note = format!(" | باعتماد: {mgr_name}");
    }
    let receipt = pay_existing_order(
        pool,
        PayOrderInput {
            branch_id,
            order_id,
            cashier_id: auth.0.id,
            payment_method,
            discount: payload.discount.unwrap_or(Decimal::ZERO),
            discount_reason: payload.discount_reason,
            service_charge_type: payload.service_charge_type,
            service_charge_value: payload.service_charge_value,
            amount_paid: payload.amount_paid,
            notes: payload.notes,
            require_cashier_open_shift: auth.0.role == UserRole::Cashier,
        },
    )
    .await?;

    if !approver_note.is_empty() {
        let d = format!("سداد الطلب #{order_id} بخصم{approver_note}");
        let _ = log_activity(pool, auth.0.id, "تطبيق خصم معتمد", Some(&d), None).await;
    }

    state
        .realtime
        .publish(branch_id, "order_paid", order_id, Some("completed"))
        .await;
    state
        .realtime
        .publish(branch_id, "table_updated", order_id, None)
        .await;
    crate::printing::try_auto_print_receipt(&state, branch_id, auth.0.id, receipt.invoice.id).await;

    Ok(Json(receipt))
}

pub async fn get_order(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    Query(query): Query<BranchQuery>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_floor_or_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let detail = get_branch_order_detail(pool, branch_id, order_id).await?;
    Ok(Json(detail))
}

pub async fn add_order_items(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    Json(payload): Json<AddOrderItemsRequest>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_floor_or_pos_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    ensure_waiter_dine_in_order(pool, branch_id, order_id, &auth).await?;
    let detail = add_items_to_order(
        pool,
        branch_id,
        order_id,
        auth.0.id,
        &payload.items,
        payload.notes.as_deref(),
    )
    .await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            order_id,
            Some(detail.order.status.as_str()),
        )
        .await;
    if let Some(tid) = detail.order.table_id {
        state
            .realtime
            .publish(branch_id, "table_updated", tid, None)
            .await;
    }
    if detail.order.requires_barista {
        crate::printing::try_auto_print_kitchen_ticket(&state, branch_id, auth.0.id, order_id)
            .await;
    }

    Ok(Json(detail))
}

pub async fn remove_order_item(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path((order_id, item_id)): Path<(i64, i64)>,
    payload: Option<Json<RemoveOrderItemRequest>>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_floor_or_pos_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let requested_branch = payload.and_then(|p| p.0.branch_id);
    let branch_id = resolve_branch_scope(&auth, requested_branch)?;
    ensure_waiter_dine_in_order(pool, branch_id, order_id, &auth).await?;
    let detail = remove_item_from_order(pool, branch_id, order_id, item_id, auth.0.id).await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            order_id,
            Some(detail.order.status.as_str()),
        )
        .await;
    state
        .realtime
        .publish(branch_id, "inventory_updated", order_id, None)
        .await;

    Ok(Json(detail))
}

pub async fn cancel_order(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    Json(payload): Json<CancelOrderRequest>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_floor_or_pos_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    ensure_waiter_dine_in_order(pool, branch_id, order_id, &auth).await?;

    let pay_status: Option<String> = sqlx::query_scalar(
        "SELECT COALESCE(payment_status, 'unpaid') FROM orders WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL LIMIT 1",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(pool)
    .await
    .map_err(cafe_db::pos_repo::PosRepoError::Database)?;

    let mut allow_paid_cancel = false;
    let mut approver_note = String::new();
    if pay_status.as_deref() == Some("paid") {
        if auth.0.role == UserRole::Waiter && payload.approval_request_id.is_none() {
            return Err(ApiError::Forbidden(
                "إلغاء طلب مدفوع مخصص للكاشير باعتماد المدير فقط".to_string(),
            ));
        }
        let (_, mgr_name, _) = authorize_manager_or_approval(
            pool,
            &state.login_limiter,
            branch_id,
            auth.0.id,
            &["cancel_order", "waiter_cancel_order"],
            payload.manager_username.as_deref(),
            payload.manager_password.as_deref(),
            payload.approval_request_id,
        )
        .await?;
        allow_paid_cancel = true;
        approver_note = format!(" | باعتماد: {mgr_name}");
    } else if let Some(req_id) = payload.approval_request_id {
        let (_, mgr_name, _) = authorize_manager_or_approval(
            pool,
            &state.login_limiter,
            branch_id,
            auth.0.id,
            &["cancel_order", "waiter_cancel_order"],
            None,
            None,
            Some(req_id),
        )
        .await?;
        approver_note = format!(" | باعتماد: {mgr_name}");
    }

    let (detail, cancelled_invoice) = db_cancel_order(
        pool,
        branch_id,
        order_id,
        auth.0.id,
        payload.reason.as_deref(),
        allow_paid_cancel,
    )
    .await?;

    if cancelled_invoice {
        let log_details =
            format!("إلغاء الطلب المدفوع #{order_id} مع إلغاء فاتورته{approver_note}");
        let _ = log_activity(pool, auth.0.id, "إلغاء طلب مدفوع", Some(&log_details), None).await;
        state
            .realtime
            .publish(branch_id, "invoice_cancelled", order_id, Some("cancelled"))
            .await;
    }

    state
        .realtime
        .publish(branch_id, "order_cancelled", order_id, Some("cancelled"))
        .await;
    state
        .realtime
        .publish(branch_id, "inventory_updated", order_id, None)
        .await;
    if let Some(tid) = detail.order.table_id {
        state
            .realtime
            .publish(branch_id, "table_updated", tid, None)
            .await;
    }

    Ok(Json(detail))
}

pub async fn direct_checkout(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<DirectCheckoutRequest>,
) -> Result<(StatusCode, Json<InvoiceReceipt>), ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;

    let payment_method = normalize_payment_method_code(&payload.payment_method)?;
    let mut approver_note = String::new();
    if let Some(req_id) = payload.approval_request_id {
        let (_, mgr_name, _) = authorize_manager_or_approval(
            pool,
            &state.login_limiter,
            branch_id,
            auth.0.id,
            &["discount"],
            None,
            None,
            Some(req_id),
        )
        .await?;
        approver_note = format!(" | باعتماد: {mgr_name}");
    }
    let receipt = db_direct_checkout(
        pool,
        DirectCheckoutInput {
            branch_id,
            cashier_id: auth.0.id,
            order_type: payload.order_type,
            table_id: payload.table_id,
            customer_name: payload.customer_name,
            customer_phone: payload.customer_phone,
            customer_address: payload.customer_address,
            driver_name: payload.driver_name,
            payment_method,
            discount: payload.discount.unwrap_or(Decimal::ZERO),
            discount_reason: payload.discount_reason,
            service_charge_type: payload.service_charge_type,
            service_charge_value: payload.service_charge_value,
            amount_paid: payload.amount_paid,
            notes: payload.notes,
            items: payload.items,
            require_cashier_open_shift: auth.0.role == UserRole::Cashier,
        },
    )
    .await?;

    if !approver_note.is_empty() {
        let d = format!(
            "بيع مباشر فاتورة #{} بخصم{approver_note}",
            receipt.invoice.id
        );
        let _ = log_activity(pool, auth.0.id, "تطبيق خصم معتمد", Some(&d), None).await;
    }

    if let Some(oid) = receipt.invoice.order_id {
        let ord_meta: Option<(String, bool, Option<chrono::DateTime<chrono::Utc>>)> =
            sqlx::query_as(
                "SELECT status, COALESCE(requires_barista, TRUE), barista_dismissed_at
                 FROM orders WHERE id = $1",
            )
            .bind(oid)
            .fetch_optional(pool)
            .await?;
        let (status_str, req_barista, dismissed_at) = match ord_meta {
            Some((s, rb, da)) => (s, rb, da),
            None => ("completed".to_string(), false, None),
        };
        state
            .realtime
            .publish(branch_id, "order_paid", oid, Some(&status_str))
            .await;
        if status_str == "pending" && dismissed_at.is_none() {
            state
                .realtime
                .publish(branch_id, "order_created", oid, Some("pending"))
                .await;
        }
        if req_barista {
            crate::printing::try_auto_print_kitchen_ticket(&state, branch_id, auth.0.id, oid).await;
        }
    }
    state
        .realtime
        .publish(branch_id, "inventory_updated", receipt.invoice.id, None)
        .await;
    crate::printing::try_auto_print_receipt(&state, branch_id, auth.0.id, receipt.invoice.id).await;

    Ok((StatusCode::CREATED, Json(receipt)))
}

pub async fn list_invoices(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<InvoicesQuery>,
) -> Result<Json<Vec<InvoiceSummary>>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let invoices = list_branch_invoices(pool, branch_id, query.limit.unwrap_or(40)).await?;
    Ok(Json(invoices))
}

pub async fn get_invoice(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(invoice_id): Path<i64>,
    Query(query): Query<BranchQuery>,
) -> Result<Json<InvoiceReceipt>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let receipt = get_invoice_receipt(pool, branch_id, invoice_id).await?;
    Ok(Json(receipt))
}

pub async fn shift_summary(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<ShiftSummary>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let summary = get_shift_summary(pool, branch_id).await?;
    Ok(Json(summary))
}

pub async fn edit_order(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    Json(payload): Json<EditOrderRequest>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_floor_or_pos_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    ensure_waiter_dine_in_order(pool, branch_id, order_id, &auth).await?;

    let ord_status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM orders WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL LIMIT 1",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(pool)
    .await
    .map_err(cafe_db::pos_repo::PosRepoError::Database)?;

    let mut allow_completed_edit = false;
    let mut approver_note = String::new();
    if ord_status.as_deref() == Some("completed") {
        if auth.0.role == UserRole::Waiter && payload.approval_request_id.is_none() {
            return Err(ApiError::Forbidden(
                "تعديل الطلب المكتمل متاح للكاشير باعتماد المدير فقط".to_string(),
            ));
        }
        let (_, mgr_name, _) = authorize_manager_or_approval(
            pool,
            &state.login_limiter,
            branch_id,
            auth.0.id,
            &["edit_completed_order"],
            payload.manager_username.as_deref(),
            payload.manager_password.as_deref(),
            payload.approval_request_id,
        )
        .await?;
        allow_completed_edit = true;
        approver_note = format!(" | باعتماد: {mgr_name}");
    }

    let (detail, prev_table_opt, should_print_kitchen) = edit_existing_order(
        pool,
        EditOrderInput {
            branch_id,
            order_id,
            user_id: auth.0.id,
            table_id: payload.table_id,
            notes: payload.notes,
            customer_name: payload.customer_name,
            customer_phone: payload.customer_phone,
            customer_address: payload.customer_address,
            driver_name: payload.driver_name,
            items: payload.items,
            allow_completed_edit,
        },
    )
    .await?;

    if allow_completed_edit {
        let log_details = format!("تعديل الطلب المكتمل #{order_id}{approver_note}");
        let _ = log_activity(pool, auth.0.id, "تعديل طلب مكتمل", Some(&log_details), None).await;
    }

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            order_id,
            Some(detail.order.status.as_str()),
        )
        .await;
    state
        .realtime
        .publish(branch_id, "inventory_updated", order_id, None)
        .await;
    if let Some(tid) = detail.order.table_id {
        state
            .realtime
            .publish(branch_id, "table_updated", tid, Some("occupied"))
            .await;
    }
    if let Some(old_tid) = prev_table_opt {
        state
            .realtime
            .publish(branch_id, "table_updated", old_tid, None)
            .await;
    }
    if should_print_kitchen {
        crate::printing::try_auto_print_kitchen_ticket(&state, branch_id, auth.0.id, order_id)
            .await;
    }

    Ok(Json(detail))
}

pub async fn update_order_item(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path((order_id, item_id)): Path<(i64, i64)>,
    Json(payload): Json<UpdateOrderItemRequest>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_floor_or_pos_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    ensure_waiter_dine_in_order(pool, branch_id, order_id, &auth).await?;
    let detail = db_update_order_item(
        pool,
        UpdateOrderItemInput {
            branch_id,
            order_id,
            item_id,
            user_id: auth.0.id,
            quantity: payload.quantity,
            notes: payload.notes,
        },
    )
    .await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            order_id,
            Some(detail.order.status.as_str()),
        )
        .await;
    state
        .realtime
        .publish(branch_id, "inventory_updated", order_id, None)
        .await;

    Ok(Json(detail))
}

pub async fn restore_order(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    payload: Option<Json<RestoreOrderRequest>>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_floor_or_pos_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let requested_branch = payload.and_then(|p| p.0.branch_id);
    let branch_id = resolve_branch_scope(&auth, requested_branch)?;
    ensure_waiter_dine_in_order(pool, branch_id, order_id, &auth).await?;
    let detail = db_restore_cancelled_order(pool, branch_id, order_id, auth.0.id).await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            order_id,
            Some(detail.order.status.as_str()),
        )
        .await;
    state
        .realtime
        .publish(branch_id, "inventory_updated", order_id, None)
        .await;
    if let Some(tid) = detail.order.table_id {
        state
            .realtime
            .publish(branch_id, "table_updated", tid, Some("occupied"))
            .await;
    }

    Ok(Json(detail))
}

pub async fn verify_manager_authorization(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<VerifyManagerRequest>,
) -> Result<Json<VerifyManagerResponse>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let (manager_id, manager_name, role) = verify_manager_credentials(
        pool,
        &state.login_limiter,
        auth.0.id,
        branch_id,
        &payload.username,
        &payload.password,
    )
    .await?;

    let details = format!(
        "تفويض بواسطة {} ({}) للإجراء: {}",
        manager_name,
        role,
        payload.action.as_deref().unwrap_or("خصم / تعديل")
    );
    let _ = log_activity(pool, auth.0.id, "تفويض خصم أو إجراء", Some(&details), None).await;

    Ok(Json(VerifyManagerResponse {
        authorized: true,
        manager_id,
        manager_name,
        role,
    }))
}

pub async fn cancel_invoice(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(invoice_id): Path<i64>,
    Json(payload): Json<CancelInvoiceRequest>,
) -> Result<Json<InvoiceReceipt>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;

    let mut approver_note = String::new();
    if auth.0.role == UserRole::Cashier {
        let (_, mgr_name, _) = if payload.approval_request_id.is_some() {
            authorize_manager_or_approval(
                pool,
                &state.login_limiter,
                branch_id,
                auth.0.id,
                &["cancel_invoice"],
                payload.manager_username.as_deref(),
                payload.manager_password.as_deref(),
                payload.approval_request_id,
            )
            .await?
        } else {
            let mgr_user = payload.manager_username.as_deref().unwrap_or("");
            let mgr_pass = payload.manager_password.as_deref().unwrap_or("");
            verify_manager_credentials(
                pool,
                &state.login_limiter,
                auth.0.id,
                branch_id,
                mgr_user,
                mgr_pass,
            )
            .await?
        };
        approver_note = format!(" | باعتماد: {mgr_name}");
    }

    let (receipt, cancelled_order_id, released_table_id) = db_cancel_invoice(
        pool,
        branch_id,
        invoice_id,
        auth.0.id,
        payload.reason.as_deref(),
    )
    .await?;

    let details = format!(
        "إلغاء الفاتورة #{invoice_id}{}{}",
        payload
            .reason
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|r| format!(" ({r})"))
            .unwrap_or_default(),
        approver_note
    );
    let _ = log_activity(pool, auth.0.id, "إلغاء فاتورة", Some(&details), None).await;

    state
        .realtime
        .publish(
            branch_id,
            "invoice_cancelled",
            invoice_id,
            Some("cancelled"),
        )
        .await;
    if let Some(oid) = cancelled_order_id {
        state
            .realtime
            .publish(branch_id, "order_cancelled", oid, Some("cancelled"))
            .await;
        state
            .realtime
            .publish(branch_id, "inventory_updated", oid, None)
            .await;
    }
    if let Some(tid) = released_table_id {
        state
            .realtime
            .publish(branch_id, "table_updated", tid, None)
            .await;
    }

    Ok(Json(receipt))
}

pub async fn dispatch_delivery(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    body: Option<Json<DispatchDeliveryRequest>>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_cashier_only(&auth)?;
    let req = body.map(|Json(v)| v).unwrap_or(DispatchDeliveryRequest {
        branch_id: None,
        driver_name: None,
    });
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, req.branch_id)?;
    let detail = dispatch_delivery_order(
        pool,
        branch_id,
        order_id,
        auth.0.id,
        req.driver_name.as_deref(),
    )
    .await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            order_id,
            Some("out_for_delivery"),
        )
        .await;

    Ok(Json(detail))
}

pub async fn complete_prepaid_delivery(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    body: Option<Json<CompletePrepaidDeliveryRequest>>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_cashier_only(&auth)?;
    let req = body
        .map(|Json(v)| v)
        .unwrap_or(CompletePrepaidDeliveryRequest { branch_id: None });
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, req.branch_id)?;
    let detail = complete_prepaid_delivery_order(pool, branch_id, order_id, auth.0.id).await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            order_id,
            Some("completed"),
        )
        .await;

    Ok(Json(detail))
}

pub async fn search_customers(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<CustomerSearchQuery>,
) -> Result<Json<Vec<DeliveryCustomerSuggestion>>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let rows =
        db_search_delivery_customers(pool, branch_id, query.q.as_deref().unwrap_or("")).await?;
    Ok(Json(rows))
}

pub async fn list_drivers(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<DriversQuery>,
) -> Result<Json<Vec<DeliveryDriverRecord>>, ApiError> {
    require_floor_or_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let rows =
        db_list_delivery_drivers_all(pool, branch_id, query.include_inactive.unwrap_or(false))
            .await?;
    Ok(Json(rows))
}

pub async fn create_driver(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateDriverRequest>,
) -> Result<(StatusCode, Json<DeliveryDriverRecord>), ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let created =
        db_create_delivery_driver(pool, branch_id, &payload.name, payload.phone.as_deref()).await?;

    state
        .realtime
        .publish(branch_id, "drivers_updated", created.id, Some("active"))
        .await;

    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn update_driver(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(driver_id): Path<i64>,
    Json(payload): Json<UpdateDriverRequest>,
) -> Result<Json<DeliveryDriverRecord>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated = db_update_delivery_driver(
        pool,
        branch_id,
        driver_id,
        &payload.name,
        payload.phone.as_deref(),
        payload.is_active.unwrap_or(true),
    )
    .await?;

    state
        .realtime
        .publish(branch_id, "drivers_updated", updated.id, Some("updated"))
        .await;

    Ok(Json(updated))
}

pub async fn delete_driver(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(driver_id): Path<i64>,
    Query(query): Query<BranchQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    db_delete_delivery_driver(pool, branch_id, driver_id).await?;

    state
        .realtime
        .publish(branch_id, "drivers_updated", driver_id, Some("deleted"))
        .await;

    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn update_order_driver(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    Json(payload): Json<UpdateOrderDriverRequest>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_cashier_only(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated =
        db_update_order_driver_name(pool, branch_id, order_id, payload.driver_name.as_deref())
            .await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            order_id,
            Some(updated.order.status.as_str()),
        )
        .await;
    state
        .realtime
        .publish(branch_id, "drivers_updated", order_id, None)
        .await;

    Ok(Json(updated))
}

pub async fn get_active_shift(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<ActiveShiftResponse>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let active_shift = db_get_active_cashier_shift(pool, branch_id, auth.0.id).await?;
    let live_report = if let Some(ref s) = active_shift {
        Some(db_get_shift_full_report(pool, branch_id, s.id).await?)
    } else {
        None
    };
    let daily_summary = get_shift_summary(pool, branch_id).await?;

    Ok(Json(ActiveShiftResponse {
        active_shift,
        live_report,
        daily_summary,
    }))
}

pub async fn open_shift(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<OpenShiftRequest>,
) -> Result<(StatusCode, Json<CashierShiftRecord>), ApiError> {
    require_cashier_only(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let opening_cash = payload.opening_cash.unwrap_or(Decimal::ZERO);
    let created = db_open_cashier_shift(
        pool,
        branch_id,
        auth.0.id,
        opening_cash,
        payload.opening_notes.as_deref(),
    )
    .await?;

    state
        .realtime
        .publish(branch_id, "shift_updated", created.id, Some("open"))
        .await;

    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn close_shift(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(shift_id): Path<i64>,
    Json(payload): Json<CloseShiftRequest>,
) -> Result<Json<ShiftFullReport>, ApiError> {
    require_pos_operator(&auth)?;
    let can_close_any = matches!(auth.0.role, UserRole::Owner | UserRole::BranchManager);
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let report = db_close_cashier_shift(
        pool,
        branch_id,
        shift_id,
        auth.0.id,
        can_close_any,
        payload.closing_cash,
        payload.closing_notes.as_deref(),
    )
    .await?;

    state
        .realtime
        .publish(branch_id, "shift_updated", shift_id, Some("closed"))
        .await;

    Ok(Json(report))
}

pub async fn list_shifts(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ShiftsListQuery>,
) -> Result<Json<Vec<CashierShiftRecord>>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let cashier_filter = if auth.0.role == UserRole::Cashier {
        Some(auth.0.id)
    } else {
        None
    };
    let rows =
        db_list_cashier_shifts(pool, branch_id, cashier_filter, query.limit.unwrap_or(40)).await?;
    Ok(Json(rows))
}

pub async fn get_shift_report(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(shift_id): Path<i64>,
    Query(query): Query<BranchQuery>,
) -> Result<Json<ShiftFullReport>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let report = db_get_shift_full_report(pool, branch_id, shift_id).await?;
    Ok(Json(report))
}
