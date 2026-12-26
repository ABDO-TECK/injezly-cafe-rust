use crate::auth::AuthenticatedUser;
use crate::error::ApiError;
use crate::pos::resolve_branch_scope;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use cafe_db::approval_repo::{
    approve_request as db_approve_request, cancel_request as db_cancel_request,
    count_pending_approvals, create_approval_request as db_create_approval_request,
    get_approval_request as db_get_approval_request,
    list_approval_requests as db_list_approval_requests, reject_request as db_reject_request,
    ApprovalRequestRecord, CreateApprovalRequestInput,
};
use cafe_db::auth_repo::log_activity;
use cafe_domain::UserRole;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize)]
pub struct CreateApprovalPayload {
    pub branch_id: Option<i64>,
    pub action_type: String,
    pub target_order_id: Option<i64>,
    pub target_invoice_id: Option<i64>,
    pub summary: String,
    pub reason: Option<String>,
    pub payload: Option<Value>,
}

#[derive(Deserialize)]
pub struct ListApprovalsQuery {
    pub branch_id: Option<i64>,
    #[serde(default = "default_status_pending")]
    pub status: String,
    pub limit: Option<i64>,
}

fn default_status_pending() -> String {
    "pending".to_string()
}

#[derive(Deserialize, Default)]
pub struct DecideApprovalPayload {
    pub note: Option<String>,
}

#[derive(Serialize)]
pub struct ListApprovalsResponse {
    pub pending_count: i64,
    pub items: Vec<ApprovalRequestRecord>,
}

fn is_valid_action_type(action: &str) -> bool {
    matches!(
        action,
        "discount"
            | "cancel_order"
            | "cancel_invoice"
            | "edit_completed_order"
            | "waiter_remove_item"
            | "waiter_cancel_order"
    )
}

fn require_approver(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner | UserRole::BranchManager => Ok(()),
        _ => Err(ApiError::Forbidden(
            "اعتماد أو رفض الطلبات مخصص لمدير الفرع والمالك فقط".to_string(),
        )),
    }
}

pub async fn create_approval(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<CreateApprovalPayload>,
) -> Result<(StatusCode, Json<ApprovalRequestRecord>), ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let action_type = payload.action_type.trim().to_ascii_lowercase();
    if !is_valid_action_type(&action_type) {
        return Err(ApiError::Unprocessable(
            "نوع طلب الموافقة غير صالح".to_string(),
        ));
    }
    let summary = payload.summary.trim();
    if summary.is_empty() {
        return Err(ApiError::Unprocessable(
            "ملخص طلب الموافقة مطلوب".to_string(),
        ));
    }
    let payload_json = payload
        .payload
        .map(|v| v.to_string())
        .unwrap_or_else(|| "{}".to_string());

    let record = db_create_approval_request(
        pool,
        CreateApprovalRequestInput {
            branch_id,
            requester_id: auth.0.id,
            requester_name: auth.0.name.clone(),
            requester_role: auth.0.role.as_str().to_string(),
            action_type: action_type.clone(),
            target_order_id: payload.target_order_id,
            target_invoice_id: payload.target_invoice_id,
            summary: summary.to_string(),
            reason: payload.reason,
            payload_json,
        },
    )
    .await?;

    let details = format!("طلب موافقة ({action_type}): {}", record.summary);
    let _ = log_activity(pool, auth.0.id, "طلب موافقة", Some(&details), None).await;

    state
        .realtime
        .publish(
            branch_id,
            "approval_request_created",
            record.id,
            Some("pending"),
        )
        .await;

    Ok((StatusCode::CREATED, Json(record)))
}

pub async fn list_approvals(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ListApprovalsQuery>,
) -> Result<Json<ListApprovalsResponse>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let (branch_filter, requester_filter) = match auth.0.role {
        UserRole::Owner => (query.branch_id, None),
        UserRole::BranchManager => {
            let bid = auth
                .0
                .branch_id
                .ok_or_else(|| ApiError::Forbidden("لا يوجد فرع معين لهذا الحساب".to_string()))?;
            (Some(bid), None)
        }
        _ => {
            let bid = auth.0.branch_id;
            (bid, Some(auth.0.id))
        }
    };

    let items = db_list_approval_requests(
        pool,
        branch_filter,
        requester_filter,
        &query.status,
        query.limit.unwrap_or(50),
    )
    .await?;
    let pending_count = count_pending_approvals(pool, branch_filter).await?;

    Ok(Json(ListApprovalsResponse {
        pending_count,
        items,
    }))
}

pub async fn get_approval(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(id): Path<i64>,
) -> Result<Json<ApprovalRequestRecord>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let record = db_get_approval_request(pool, id)
        .await?
        .ok_or_else(|| ApiError::NotFound("طلب الموافقة غير موجود".to_string()))?;

    let allowed = match auth.0.role {
        UserRole::Owner => true,
        UserRole::BranchManager => auth.0.branch_id == Some(record.branch_id),
        _ => record.requester_id == auth.0.id,
    };
    if !allowed {
        return Err(ApiError::Forbidden("غير مصرح بعرض هذا الطلب".to_string()));
    }
    Ok(Json(record))
}

pub async fn approve_approval(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(id): Path<i64>,
    body: Option<Json<DecideApprovalPayload>>,
) -> Result<Json<ApprovalRequestRecord>, ApiError> {
    require_approver(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_scope = match auth.0.role {
        UserRole::Owner => None,
        _ => auth.0.branch_id,
    };
    let note = body.and_then(|Json(b)| b.note);

    let record = db_approve_request(
        pool,
        id,
        branch_scope,
        auth.0.id,
        &auth.0.name,
        note.as_deref(),
    )
    .await?;

    let details = format!("موافقة على الطلب #{id}: {}", record.summary);
    let _ = log_activity(pool, auth.0.id, "اعتماد طلب", Some(&details), None).await;

    state
        .realtime
        .publish(
            record.branch_id,
            "approval_request_updated",
            record.id,
            Some("approved"),
        )
        .await;

    Ok(Json(record))
}

pub async fn reject_approval(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(id): Path<i64>,
    body: Option<Json<DecideApprovalPayload>>,
) -> Result<Json<ApprovalRequestRecord>, ApiError> {
    require_approver(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_scope = match auth.0.role {
        UserRole::Owner => None,
        _ => auth.0.branch_id,
    };
    let note = body.and_then(|Json(b)| b.note);

    let record = db_reject_request(
        pool,
        id,
        branch_scope,
        auth.0.id,
        &auth.0.name,
        note.as_deref(),
    )
    .await?;

    let details = format!("رفض الطلب #{id}: {}", record.summary);
    let _ = log_activity(pool, auth.0.id, "رفض طلب", Some(&details), None).await;

    state
        .realtime
        .publish(
            record.branch_id,
            "approval_request_updated",
            record.id,
            Some("rejected"),
        )
        .await;

    Ok(Json(record))
}

pub async fn cancel_approval(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(id): Path<i64>,
) -> Result<Json<ApprovalRequestRecord>, ApiError> {
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let record = db_cancel_request(pool, id, auth.0.id).await?;

    let details = format!("إلغاء طلب الموافقة #{id} بواسطة صاحبه");
    let _ = log_activity(pool, auth.0.id, "إلغاء طلب موافقة", Some(&details), None).await;

    state
        .realtime
        .publish(
            record.branch_id,
            "approval_request_updated",
            record.id,
            Some("cancelled"),
        )
        .await;

    Ok(Json(record))
}
