use crate::auth::AuthenticatedUser;
use crate::error::ApiError;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use cafe_db::pos_repo::{
    add_items_to_order, cancel_order as db_cancel_order, create_pos_order,
    direct_checkout as db_direct_checkout, get_branch_order_detail, get_invoice_receipt,
    get_shift_summary, list_branch_invoices, list_branch_orders, list_pos_catalog,
    pay_existing_order, remove_item_from_order, CreateOrderInput, DirectCheckoutInput,
    InvoiceReceipt, InvoiceSummary, OrderDetail, OrderItemInput, PayOrderInput, PosCatalog,
    ShiftSummary,
};
use cafe_domain::{OrderType, PaymentMethod, ServiceChargeType, UserRole};
use rust_decimal::Decimal;
use serde::Deserialize;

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

fn require_pos_operator(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner | UserRole::BranchManager | UserRole::Cashier => Ok(()),
        _ => Err(ApiError::Forbidden(
            "هذه العملية مخصصة للكاشير ومدير الفرع والمالك فقط".to_string(),
        )),
    }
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
    pub notes: Option<String>,
    pub items: Vec<OrderItemInput>,
}

#[derive(Deserialize)]
pub struct PayOrderRequest {
    pub branch_id: Option<i64>,
    pub payment_method: PaymentMethod,
    pub discount: Option<Decimal>,
    pub discount_reason: Option<String>,
    pub service_charge_type: Option<ServiceChargeType>,
    pub service_charge_value: Option<Decimal>,
    pub notes: Option<String>,
}

#[derive(Deserialize)]
pub struct DirectCheckoutRequest {
    pub branch_id: Option<i64>,
    pub order_type: OrderType,
    pub table_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address: Option<String>,
    pub payment_method: PaymentMethod,
    pub discount: Option<Decimal>,
    pub discount_reason: Option<String>,
    pub service_charge_type: Option<ServiceChargeType>,
    pub service_charge_value: Option<Decimal>,
    pub notes: Option<String>,
    pub items: Vec<OrderItemInput>,
}

#[derive(Deserialize)]
pub struct CancelOrderRequest {
    pub branch_id: Option<i64>,
    pub reason: Option<String>,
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
    if !matches!(
        auth.0.role,
        UserRole::Owner | UserRole::BranchManager | UserRole::Cashier | UserRole::Waiter
    ) {
        return Err(ApiError::Forbidden(
            "ليس لديك صلاحية إنشاء طلب جديد".to_string(),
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
            notes: payload.notes,
            items: payload.items,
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

    Ok((StatusCode::CREATED, Json(order)))
}

pub async fn pay_order(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    Json(payload): Json<PayOrderRequest>,
) -> Result<Json<InvoiceReceipt>, ApiError> {
    require_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;

    let receipt = pay_existing_order(
        pool,
        PayOrderInput {
            branch_id,
            order_id,
            cashier_id: auth.0.id,
            payment_method: payload.payment_method,
            discount: payload.discount.unwrap_or(Decimal::ZERO),
            discount_reason: payload.discount_reason,
            service_charge_type: payload.service_charge_type,
            service_charge_value: payload.service_charge_value,
            notes: payload.notes,
        },
    )
    .await?;

    state
        .realtime
        .publish(branch_id, "order_paid", order_id, Some("completed"))
        .await;
    state
        .realtime
        .publish(branch_id, "table_updated", order_id, None)
        .await;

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
    require_floor_or_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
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

    Ok(Json(detail))
}

pub async fn remove_order_item(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path((order_id, item_id)): Path<(i64, i64)>,
    payload: Option<Json<RemoveOrderItemRequest>>,
) -> Result<Json<OrderDetail>, ApiError> {
    require_floor_or_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let requested_branch = payload.and_then(|p| p.0.branch_id);
    let branch_id = resolve_branch_scope(&auth, requested_branch)?;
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
    require_floor_or_pos_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;

    let detail = db_cancel_order(
        pool,
        branch_id,
        order_id,
        auth.0.id,
        payload.reason.as_deref(),
    )
    .await?;

    state
        .realtime
        .publish(branch_id, "order_cancelled", order_id, Some("cancelled"))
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
            payment_method: payload.payment_method,
            discount: payload.discount.unwrap_or(Decimal::ZERO),
            discount_reason: payload.discount_reason,
            service_charge_type: payload.service_charge_type,
            service_charge_value: payload.service_charge_value,
            notes: payload.notes,
            items: payload.items,
        },
    )
    .await?;

    if let Some(oid) = receipt.invoice.order_id {
        state
            .realtime
            .publish(branch_id, "order_paid", oid, Some("completed"))
            .await;
    }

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
