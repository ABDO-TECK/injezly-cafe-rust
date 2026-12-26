use crate::pos_repo::PosRepoError;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ApprovalRequestRecord {
    pub id: i64,
    pub branch_id: i64,
    pub branch_name: String,
    pub requester_id: i64,
    pub requester_name: String,
    pub requester_role: String,
    pub action_type: String,
    pub target_order_id: Option<i64>,
    pub target_invoice_id: Option<i64>,
    pub summary: String,
    pub reason: Option<String>,
    pub payload_json: String,
    pub status: String,
    pub reviewer_id: Option<i64>,
    pub reviewer_name: Option<String>,
    pub reviewer_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub decided_at: Option<DateTime<Utc>>,
    pub consumed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct CreateApprovalRequestInput {
    pub branch_id: i64,
    pub requester_id: i64,
    pub requester_name: String,
    pub requester_role: String,
    pub action_type: String,
    pub target_order_id: Option<i64>,
    pub target_invoice_id: Option<i64>,
    pub summary: String,
    pub reason: Option<String>,
    pub payload_json: String,
}

const SELECT_SQL: &str = "SELECT ar.id, ar.branch_id, COALESCE(b.name, '') AS branch_name,
        ar.requester_id, ar.requester_name, ar.requester_role, ar.action_type,
        ar.target_order_id, ar.target_invoice_id, ar.summary, ar.reason,
        ar.payload_json, ar.status, ar.reviewer_id, ar.reviewer_name,
        ar.reviewer_note, ar.created_at, ar.decided_at, ar.consumed_at
    FROM approval_requests ar
    LEFT JOIN branches b ON b.id = ar.branch_id";

pub async fn create_approval_request(
    pool: &PgPool,
    input: CreateApprovalRequestInput,
) -> Result<ApprovalRequestRecord, PosRepoError> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO approval_requests
         (branch_id, requester_id, requester_name, requester_role, action_type,
          target_order_id, target_invoice_id, summary, reason, payload_json, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'pending')
         RETURNING id",
    )
    .bind(input.branch_id)
    .bind(input.requester_id)
    .bind(input.requester_name.trim())
    .bind(input.requester_role.trim())
    .bind(input.action_type.trim())
    .bind(input.target_order_id)
    .bind(input.target_invoice_id)
    .bind(input.summary.trim())
    .bind(
        input
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    )
    .bind(if input.payload_json.trim().is_empty() {
        "{}"
    } else {
        input.payload_json.trim()
    })
    .fetch_one(pool)
    .await?;

    get_approval_request(pool, id)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("طلب الموافقة غير موجود".to_string()))
}

pub async fn get_approval_request(
    pool: &PgPool,
    id: i64,
) -> Result<Option<ApprovalRequestRecord>, PosRepoError> {
    let query = format!("{SELECT_SQL} WHERE ar.id = $1 LIMIT 1");
    let row = sqlx::query_as::<_, ApprovalRequestRecord>(&query)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

pub async fn list_approval_requests(
    pool: &PgPool,
    branch_id_opt: Option<i64>,
    requester_id_opt: Option<i64>,
    status_filter: &str,
    limit: i64,
) -> Result<Vec<ApprovalRequestRecord>, PosRepoError> {
    let safe_limit = limit.clamp(1, 200);
    let status_clause = match status_filter.trim().to_ascii_lowercase().as_str() {
        "pending" => "AND ar.status = 'pending'",
        "history" => "AND ar.status IN ('approved', 'rejected', 'cancelled', 'consumed')",
        _ => "",
    };
    let query = format!(
        "{SELECT_SQL}
         WHERE ($1::BIGINT IS NULL OR ar.branch_id = $1)
           AND ($2::BIGINT IS NULL OR ar.requester_id = $2)
           {status_clause}
         ORDER BY ar.created_at DESC, ar.id DESC
         LIMIT $3"
    );
    let rows = sqlx::query_as::<_, ApprovalRequestRecord>(&query)
        .bind(branch_id_opt)
        .bind(requester_id_opt)
        .bind(safe_limit)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

pub async fn count_pending_approvals(
    pool: &PgPool,
    branch_id_opt: Option<i64>,
) -> Result<i64, PosRepoError> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::BIGINT
         FROM approval_requests
         WHERE status = 'pending'
           AND ($1::BIGINT IS NULL OR branch_id = $1)",
    )
    .bind(branch_id_opt)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

pub async fn approve_request(
    pool: &PgPool,
    id: i64,
    branch_scope_opt: Option<i64>,
    reviewer_id: i64,
    reviewer_name: &str,
    note: Option<&str>,
) -> Result<ApprovalRequestRecord, PosRepoError> {
    let updated: Option<i64> = sqlx::query_scalar(
        "UPDATE approval_requests
         SET status = 'approved',
             reviewer_id = $2,
             reviewer_name = $3,
             reviewer_note = $4,
             decided_at = NOW()
         WHERE id = $1
           AND status = 'pending'
           AND ($5::BIGINT IS NULL OR branch_id = $5)
         RETURNING id",
    )
    .bind(id)
    .bind(reviewer_id)
    .bind(reviewer_name.trim())
    .bind(note.map(str::trim).filter(|s| !s.is_empty()))
    .bind(branch_scope_opt)
    .fetch_optional(pool)
    .await?;

    if updated.is_none() {
        return Err(PosRepoError::Conflict(
            "الطلب غير موجود أو تمت معالجته أو إلغاؤه مسبقاً".to_string(),
        ));
    }
    get_approval_request(pool, id)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("طلب الموافقة غير موجود".to_string()))
}

pub async fn reject_request(
    pool: &PgPool,
    id: i64,
    branch_scope_opt: Option<i64>,
    reviewer_id: i64,
    reviewer_name: &str,
    note: Option<&str>,
) -> Result<ApprovalRequestRecord, PosRepoError> {
    let updated: Option<i64> = sqlx::query_scalar(
        "UPDATE approval_requests
         SET status = 'rejected',
             reviewer_id = $2,
             reviewer_name = $3,
             reviewer_note = $4,
             decided_at = NOW()
         WHERE id = $1
           AND status = 'pending'
           AND ($5::BIGINT IS NULL OR branch_id = $5)
         RETURNING id",
    )
    .bind(id)
    .bind(reviewer_id)
    .bind(reviewer_name.trim())
    .bind(note.map(str::trim).filter(|s| !s.is_empty()))
    .bind(branch_scope_opt)
    .fetch_optional(pool)
    .await?;

    if updated.is_none() {
        return Err(PosRepoError::Conflict(
            "الطلب غير موجود أو تمت معالجته أو إلغاؤه مسبقاً".to_string(),
        ));
    }
    get_approval_request(pool, id)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("طلب الموافقة غير موجود".to_string()))
}

pub async fn cancel_request(
    pool: &PgPool,
    id: i64,
    requester_id: i64,
) -> Result<ApprovalRequestRecord, PosRepoError> {
    let updated: Option<i64> = sqlx::query_scalar(
        "UPDATE approval_requests
         SET status = 'cancelled',
             decided_at = NOW()
         WHERE id = $1
           AND requester_id = $2
           AND status = 'pending'
         RETURNING id",
    )
    .bind(id)
    .bind(requester_id)
    .fetch_optional(pool)
    .await?;

    if updated.is_none() {
        return Err(PosRepoError::Conflict(
            "لا يمكن إلغاء هذا الطلب لأنه تمت معالجته بالفعل أو لا يخصك".to_string(),
        ));
    }
    get_approval_request(pool, id)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("طلب الموافقة غير موجود".to_string()))
}

pub async fn consume_approved_request(
    pool: &PgPool,
    id: i64,
    branch_id: i64,
    requester_id: i64,
    allowed_actions: &[&str],
) -> Result<ApprovalRequestRecord, PosRepoError> {
    let allowed: Vec<String> = allowed_actions.iter().map(|s| s.to_string()).collect();
    let updated: Option<i64> = sqlx::query_scalar(
        "UPDATE approval_requests
         SET status = 'consumed',
             consumed_at = NOW()
         WHERE id = $1
           AND branch_id = $2
           AND requester_id = $3
           AND status = 'approved'
           AND action_type = ANY($4)
           AND created_at >= NOW() - INTERVAL '2 hours'
         RETURNING id",
    )
    .bind(id)
    .bind(branch_id)
    .bind(requester_id)
    .bind(&allowed)
    .fetch_optional(pool)
    .await?;

    if updated.is_none() {
        return Err(PosRepoError::Forbidden(
            "طلب الموافقة غير معتمد أو تم استخدامه مسبقاً أو منتهي الصلاحية".to_string(),
        ));
    }
    get_approval_request(pool, id)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("طلب الموافقة غير موجود".to_string()))
}
