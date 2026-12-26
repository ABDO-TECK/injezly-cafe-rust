use crate::auth::AuthenticatedUser;
use crate::error::ApiError;
use crate::pos::{ensure_waiter_dine_in_order, resolve_branch_scope, BranchQuery};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use cafe_db::ops_repo::{
    bump_barista_takeaway_by_number as db_bump_barista_takeaway_by_number,
    create_merged_reservations as db_create_merged_reservations,
    create_reservation as db_create_reservation, create_table_request as db_create_table_request,
    dismiss_barista_takeaway as db_dismiss_barista_takeaway, list_branch_cashiers,
    list_floor_tables, list_kds_queue, list_recent_dismissed_kds,
    list_reservations as db_list_reservations, list_table_requests as db_list_table_requests,
    respond_table_request as db_respond_table_req, transition_order_status,
    undo_barista_takeaway as db_undo_barista_takeaway,
    update_order_item_status as db_update_order_item_status,
    update_reservation_status as db_update_reservation_status,
    update_table_status as db_update_table_status, BranchCashierSummary,
    CreateMergedReservationInput, CreateReservationInput, CreateTableRequestInput,
    FloorTableSummary, KdsTicket, TableRequestDecision, TableRequestRow, TableReservationRow,
    TransitionOrderStatusInput,
};
use cafe_db::owner_repo::{get_branch_settings, get_workflow_settings, WorkflowSettingsPayload};
use cafe_db::pos_repo::{OrderDetail, PosTable};
use cafe_domain::{OrderStatus, ReservationStatus, TableStatus, UserRole};
use chrono::{DateTime, Utc};
use serde::Deserialize;

fn ensure_floor_reader(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner | UserRole::BranchManager | UserRole::Cashier | UserRole::Waiter => Ok(()),
        UserRole::Employee => Err(ApiError::Forbidden(
            "إدارة الطاولات غير متاحة لحساب الباريستا".to_string(),
        )),
    }
}

fn ensure_floor_writer(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Waiter => Ok(()),
        _ => Err(ApiError::Forbidden(
            "إدارة الطاولات مخصصة لحساب النادل فقط (يمكن للمدير المشاهدة فقط)".to_string(),
        )),
    }
}

fn ensure_table_status_writer(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Waiter | UserRole::Cashier => Ok(()),
        _ => Err(ApiError::Forbidden(
            "تغيير حالة الطاولة متاح للنادل والكاشير فقط".to_string(),
        )),
    }
}

fn ensure_reservation_writer(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Waiter | UserRole::Cashier => Ok(()),
        _ => Err(ApiError::Forbidden(
            "إدارة الحجوزات متاحة للنادل والكاشير فقط".to_string(),
        )),
    }
}

fn ensure_barista_takeaway_operator(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Employee | UserRole::Cashier | UserRole::Waiter => Ok(()),
        _ => Err(ApiError::Forbidden(
            "تأكيد تسليم التيك أواي متاح للباريستا والكاشير والنادل فقط".to_string(),
        )),
    }
}

pub async fn get_workflow_settings_handler(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<WorkflowSettingsPayload>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let effective_branch_id = match auth.0.role {
        UserRole::Owner => query.branch_id,
        _ => query.branch_id.or(auth.0.branch_id),
    };
    let settings = get_workflow_settings(pool, effective_branch_id).await?;
    Ok(Json(settings))
}

pub async fn get_kds_queue(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<KdsTicket>>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let queue = list_kds_queue(pool, branch_id).await?;
    Ok(Json(queue))
}

pub async fn get_kds_recent(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<KdsTicket>>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let recent = list_recent_dismissed_kds(pool, branch_id).await?;
    Ok(Json(recent))
}

#[derive(Deserialize, Default)]
pub struct BaristaTakeawayActionRequest {
    pub branch_id: Option<i64>,
}

#[derive(Deserialize)]
pub struct BumpByNumberRequest {
    pub branch_id: Option<i64>,
    pub daily_order_number: i32,
}

pub async fn post_dismiss_barista_takeaway(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    body: Option<Json<BaristaTakeawayActionRequest>>,
) -> Result<Json<OrderDetail>, ApiError> {
    ensure_barista_takeaway_operator(&auth)?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, req.branch_id)?;
    let updated = db_dismiss_barista_takeaway(pool, branch_id, order_id, auth.0.id).await?;

    let new_status = updated.order.status.as_str();
    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            updated.order.id,
            Some(new_status),
        )
        .await;
    if updated.order.order_type == "dine_in" || new_status == "ready" {
        state
            .realtime
            .publish(
                branch_id,
                "barista_order_ready",
                updated.order.id,
                Some("ready"),
            )
            .await;
    }

    Ok(Json(updated))
}

pub async fn post_bump_barista_takeaway_by_number(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<BumpByNumberRequest>,
) -> Result<Json<OrderDetail>, ApiError> {
    ensure_barista_takeaway_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated =
        db_bump_barista_takeaway_by_number(pool, branch_id, payload.daily_order_number, auth.0.id)
            .await?;

    let new_status = updated.order.status.as_str();
    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            updated.order.id,
            Some(new_status),
        )
        .await;
    if updated.order.order_type == "dine_in" || new_status == "ready" {
        state
            .realtime
            .publish(
                branch_id,
                "barista_order_ready",
                updated.order.id,
                Some("ready"),
            )
            .await;
    }

    Ok(Json(updated))
}

pub async fn post_undo_barista_takeaway(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    body: Option<Json<BaristaTakeawayActionRequest>>,
) -> Result<Json<OrderDetail>, ApiError> {
    ensure_barista_takeaway_operator(&auth)?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, req.branch_id)?;
    let updated = db_undo_barista_takeaway(pool, branch_id, order_id, auth.0.id).await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            updated.order.id,
            Some("pending"),
        )
        .await;

    Ok(Json(updated))
}

#[derive(Deserialize)]
pub struct TransitionOrderStatusRequest {
    pub branch_id: Option<i64>,
    pub status: OrderStatus,
    pub notes: Option<String>,
    pub cashier_id: Option<i64>,
    pub release_table: Option<bool>,
}

pub async fn post_order_status(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    Json(payload): Json<TransitionOrderStatusRequest>,
) -> Result<Json<OrderDetail>, ApiError> {
    if !matches!(auth.0.role, UserRole::Cashier | UserRole::Waiter) {
        return Err(ApiError::Forbidden(
            "تغيير حالة الطلبات مخصص للنادل والكاشير فقط".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    ensure_waiter_dine_in_order(pool, branch_id, order_id, &auth).await?;
    let release_table = payload.release_table.unwrap_or(false);
    let updated = transition_order_status(
        pool,
        TransitionOrderStatusInput {
            branch_id,
            order_id,
            user_id: auth.0.id,
            next_status: payload.status,
            notes: payload.notes.as_deref(),
            cashier_id: payload.cashier_id,
            release_table,
        },
    )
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
    if release_table {
        if let Some(tid) = updated.order.table_id {
            state
                .realtime
                .publish(branch_id, "table_updated", tid, Some("available"))
                .await;
        }
    }

    Ok(Json(updated))
}

pub async fn get_branch_cashiers(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<BranchCashierSummary>>, ApiError> {
    ensure_floor_reader(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let cashiers = list_branch_cashiers(pool, branch_id).await?;
    Ok(Json(cashiers))
}

#[derive(Deserialize)]
pub struct UpdateOrderItemStatusRequest {
    pub branch_id: Option<i64>,
    pub status: OrderStatus,
}

pub async fn post_order_item_status(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path((order_id, item_id)): Path<(i64, i64)>,
    Json(payload): Json<UpdateOrderItemStatusRequest>,
) -> Result<Json<KdsTicket>, ApiError> {
    if !matches!(auth.0.role, UserRole::Cashier | UserRole::Waiter) {
        return Err(ApiError::Forbidden(
            "تعديل حالة أصناف الطلبات مخصص للنادل والكاشير فقط".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    ensure_waiter_dine_in_order(pool, branch_id, order_id, &auth).await?;
    let ticket =
        db_update_order_item_status(pool, branch_id, order_id, item_id, payload.status).await?;

    state
        .realtime
        .publish(
            branch_id,
            "order_status_changed",
            order_id,
            Some(ticket.order.status.as_str()),
        )
        .await;

    Ok(Json(ticket))
}

#[derive(Deserialize)]
pub struct CreateMergedReservationRequest {
    pub branch_id: Option<i64>,
    pub table_ids: Vec<i64>,
    pub customer_name: String,
    pub customer_phone: Option<String>,
    pub reservation_datetime: DateTime<Utc>,
    pub end_datetime: Option<DateTime<Utc>>,
    pub persons: i32,
    pub notes: Option<String>,
}

pub async fn post_merged_reservation(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateMergedReservationRequest>,
) -> Result<(StatusCode, Json<Vec<TableReservationRow>>), ApiError> {
    ensure_reservation_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    if auth.0.role == UserRole::Waiter {
        let cfg = get_branch_settings(pool, branch_id).await?;
        if !cfg.allow_waiter_reservations {
            return Err(ApiError::Forbidden(
                "إضافة الحجوزات للنادل معطّلة من إعدادات الفرع".to_string(),
            ));
        }
    }
    let created = db_create_merged_reservations(
        pool,
        CreateMergedReservationInput {
            branch_id,
            table_ids: payload.table_ids,
            customer_name: payload.customer_name,
            customer_phone: payload.customer_phone,
            reservation_datetime: payload.reservation_datetime,
            end_datetime: payload.end_datetime,
            persons: payload.persons,
            notes: payload.notes,
            created_by: auth.0.id,
        },
    )
    .await?;

    for row in &created {
        state
            .realtime
            .publish(branch_id, "table_updated", row.table_id, Some("reserved"))
            .await;
    }
    state
        .realtime
        .publish(branch_id, "reservation_updated", 0, Some("confirmed"))
        .await;

    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn get_floor_tables(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<FloorTableSummary>>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let tables = list_floor_tables(pool, branch_id).await?;
    Ok(Json(tables))
}

#[derive(Deserialize)]
pub struct UpdateTableStatusRequest {
    pub branch_id: Option<i64>,
    pub status: TableStatus,
}

pub async fn post_table_status(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(table_id): Path<i64>,
    Json(payload): Json<UpdateTableStatusRequest>,
) -> Result<Json<PosTable>, ApiError> {
    ensure_table_status_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated = db_update_table_status(pool, branch_id, table_id, payload.status).await?;

    state
        .realtime
        .publish(branch_id, "table_updated", table_id, Some(&updated.status))
        .await;

    Ok(Json(updated))
}

#[derive(Deserialize)]
pub struct ReservationsQuery {
    pub branch_id: Option<i64>,
    pub active_only: Option<bool>,
}

pub async fn get_reservations(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ReservationsQuery>,
) -> Result<Json<Vec<TableReservationRow>>, ApiError> {
    ensure_floor_reader(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let rows = db_list_reservations(pool, branch_id, query.active_only.unwrap_or(false)).await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct CreateReservationRequest {
    pub branch_id: Option<i64>,
    pub table_id: i64,
    pub customer_name: String,
    pub customer_phone: Option<String>,
    pub reservation_datetime: DateTime<Utc>,
    pub end_datetime: Option<DateTime<Utc>>,
    pub persons: i32,
    pub notes: Option<String>,
}

pub async fn post_reservation(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateReservationRequest>,
) -> Result<(StatusCode, Json<TableReservationRow>), ApiError> {
    ensure_reservation_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    if auth.0.role == UserRole::Waiter {
        let cfg = get_branch_settings(pool, branch_id).await?;
        if !cfg.allow_waiter_reservations {
            return Err(ApiError::Forbidden(
                "إضافة الحجوزات للنادل معطّلة من إعدادات الفرع".to_string(),
            ));
        }
    }
    let created = db_create_reservation(
        pool,
        CreateReservationInput {
            branch_id,
            table_id: payload.table_id,
            customer_name: payload.customer_name,
            customer_phone: payload.customer_phone,
            reservation_datetime: payload.reservation_datetime,
            end_datetime: payload.end_datetime,
            persons: payload.persons,
            notes: payload.notes,
            created_by: auth.0.id,
        },
    )
    .await?;

    state
        .realtime
        .publish(
            branch_id,
            "reservation_updated",
            created.id,
            Some(&created.status),
        )
        .await;
    state
        .realtime
        .publish(branch_id, "table_updated", created.table_id, None)
        .await;

    Ok((StatusCode::CREATED, Json(created)))
}

#[derive(Deserialize)]
pub struct UpdateReservationStatusRequest {
    pub branch_id: Option<i64>,
    pub status: ReservationStatus,
}

pub async fn post_reservation_status(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(reservation_id): Path<i64>,
    Json(payload): Json<UpdateReservationStatusRequest>,
) -> Result<Json<TableReservationRow>, ApiError> {
    ensure_reservation_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated =
        db_update_reservation_status(pool, branch_id, reservation_id, payload.status).await?;

    state
        .realtime
        .publish(
            branch_id,
            "reservation_updated",
            updated.id,
            Some(&updated.status),
        )
        .await;
    state
        .realtime
        .publish(branch_id, "table_updated", updated.table_id, None)
        .await;

    Ok(Json(updated))
}

pub async fn get_table_requests(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<TableRequestRow>>, ApiError> {
    ensure_floor_reader(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let rows = db_list_table_requests(pool, branch_id).await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct CreateTableRequestPayload {
    pub branch_id: Option<i64>,
    pub capacity: i32,
    pub location: Option<String>,
    pub notes: Option<String>,
}

pub async fn post_table_request(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateTableRequestPayload>,
) -> Result<(StatusCode, Json<TableRequestRow>), ApiError> {
    ensure_floor_writer(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    if auth.0.role == UserRole::Waiter {
        let cfg = get_branch_settings(pool, branch_id).await?;
        if !cfg.allow_waiter_table_requests {
            return Err(ApiError::Forbidden(
                "إرسال طلبات الطاولات للنادل معطّل من إعدادات الفرع".to_string(),
            ));
        }
    }
    let created = db_create_table_request(
        pool,
        CreateTableRequestInput {
            branch_id,
            waiter_id: auth.0.id,
            capacity: payload.capacity,
            location: payload.location,
            notes: payload.notes,
        },
    )
    .await?;

    state
        .realtime
        .publish(
            branch_id,
            "table_request_updated",
            created.id,
            Some(&created.status),
        )
        .await;

    Ok((StatusCode::CREATED, Json(created)))
}

#[derive(Deserialize)]
pub struct RespondTableRequestPayload {
    pub branch_id: Option<i64>,
    pub approve: bool,
    pub response_notes: Option<String>,
}

pub async fn post_respond_table_request(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(request_id): Path<i64>,
    Json(payload): Json<RespondTableRequestPayload>,
) -> Result<Json<TableRequestDecision>, ApiError> {
    if !matches!(auth.0.role, UserRole::Owner | UserRole::BranchManager) {
        return Err(ApiError::Forbidden(
            "اعتماد أو رفض طلبات الطاولات مخصص لمدير الفرع والمالك فقط".to_string(),
        ));
    }

    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let decision = db_respond_table_req(
        pool,
        branch_id,
        request_id,
        auth.0.id,
        payload.approve,
        payload.response_notes.as_deref(),
    )
    .await?;

    state
        .realtime
        .publish(
            branch_id,
            "table_request_updated",
            decision.request.id,
            Some(&decision.request.status),
        )
        .await;
    if let Some(ref tb) = decision.created_table {
        state
            .realtime
            .publish(branch_id, "table_updated", tb.id, Some(&tb.status))
            .await;
    }

    Ok(Json(decision))
}
