use crate::pos_repo::PosRepoError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SystemErrorReportRow {
    pub id: i64,
    pub error_code: String,
    pub severity: String,
    pub source: String,
    pub module: String,
    pub title: String,
    pub message: String,
    pub technical_details: Option<String>,
    pub http_method: Option<String>,
    pub endpoint: Option<String>,
    pub http_status: Option<i32>,
    pub branch_id: Option<i64>,
    pub user_id: Option<i64>,
    pub user_name: Option<String>,
    pub user_role: Option<String>,
    pub app_version: String,
    pub client_info: Option<String>,
    pub is_resolved: bool,
    pub resolved_by: Option<i64>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreateErrorReportInput {
    #[serde(default)]
    pub error_code: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub module: Option<String>,
    pub title: String,
    pub message: String,
    #[serde(default)]
    pub technical_details: Option<String>,
    #[serde(default)]
    pub http_method: Option<String>,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub http_status: Option<i32>,
    #[serde(default)]
    pub branch_id: Option<i64>,
    #[serde(default)]
    pub user_id: Option<i64>,
    #[serde(default)]
    pub user_name: Option<String>,
    #[serde(default)]
    pub user_role: Option<String>,
    #[serde(default)]
    pub app_version: Option<String>,
    #[serde(default)]
    pub client_info: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ErrorReportFilter {
    pub branch_id: Option<i64>,
    pub only_unresolved: bool,
    pub source: Option<String>,
    pub limit: i64,
}

fn clamp_str(input: &str, max_chars: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        trimmed.chars().take(max_chars).collect()
    }
}

fn sanitize_text(input: &str, max_chars: usize) -> String {
    let mut out = clamp_str(input, max_chars);
    for needle in ["Bearer ", "bearer "] {
        if let Some(idx) = out.find(needle) {
            let start = idx + needle.len();
            let rest = &out[start..];
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',')
                .unwrap_or(rest.len());
            if end > 0 {
                out.replace_range(start..start + end, "[REDACTED]");
            }
        }
    }
    out
}

fn normalize_severity(raw: Option<&str>) -> &'static str {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("warning") | Some("warn") => "warning",
        Some("critical") | Some("fatal") => "critical",
        _ => "error",
    }
}

fn normalize_source(raw: Option<&str>) -> &'static str {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("frontend") | Some("ui") => "frontend",
        Some("database") | Some("db") => "database",
        Some("backup") | Some("restore") => "backup",
        Some("printer") | Some("print") => "printer",
        Some("network") | Some("ws") => "network",
        Some("user_report") | Some("manual") => "user_report",
        _ => "backend",
    }
}

pub async fn insert_error_report(
    pool: &PgPool,
    input: &CreateErrorReportInput,
) -> Result<SystemErrorReportRow, PosRepoError> {
    let error_code = input
        .error_code
        .as_deref()
        .map(|s| clamp_str(s, 80))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "runtime_error".to_string());
    let severity = normalize_severity(input.severity.as_deref());
    let source = normalize_source(input.source.as_deref());
    let module = input
        .module
        .as_deref()
        .map(|s| clamp_str(s, 80))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "general".to_string());
    let title = sanitize_text(&input.title, 255);
    let title = if title.is_empty() {
        "خطأ غير محدد".to_string()
    } else {
        title
    };
    let message = sanitize_text(&input.message, 4000);
    let message = if message.is_empty() {
        title.clone()
    } else {
        message
    };
    let technical_details = input
        .technical_details
        .as_deref()
        .map(|s| sanitize_text(s, 12000))
        .filter(|s| !s.is_empty());
    let http_method = input
        .http_method
        .as_deref()
        .map(|s| clamp_str(s, 12))
        .filter(|s| !s.is_empty());
    let endpoint = input
        .endpoint
        .as_deref()
        .map(|s| sanitize_text(s, 255))
        .filter(|s| !s.is_empty());
    let user_name = input
        .user_name
        .as_deref()
        .map(|s| clamp_str(s, 120))
        .filter(|s| !s.is_empty());
    let user_role = input
        .user_role
        .as_deref()
        .map(|s| clamp_str(s, 32))
        .filter(|s| !s.is_empty());
    let app_version = input
        .app_version
        .as_deref()
        .map(|s| clamp_str(s, 40))
        .unwrap_or_default();
    let client_info = input
        .client_info
        .as_deref()
        .map(|s| clamp_str(s, 255))
        .filter(|s| !s.is_empty());

    let row = sqlx::query_as::<_, SystemErrorReportRow>(
        "INSERT INTO system_error_reports (
             error_code, severity, source, module, title, message, technical_details,
             http_method, endpoint, http_status, branch_id, user_id, user_name,
             user_role, app_version, client_info
         )
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
         RETURNING *",
    )
    .bind(error_code)
    .bind(severity)
    .bind(source)
    .bind(module)
    .bind(title)
    .bind(message)
    .bind(technical_details)
    .bind(http_method)
    .bind(endpoint)
    .bind(input.http_status)
    .bind(input.branch_id)
    .bind(input.user_id)
    .bind(user_name)
    .bind(user_role)
    .bind(app_version)
    .bind(client_info)
    .fetch_one(pool)
    .await?;

    Ok(row)
}

pub async fn list_error_reports(
    pool: &PgPool,
    filter: ErrorReportFilter,
) -> Result<Vec<SystemErrorReportRow>, PosRepoError> {
    let clamped_limit = filter.limit.clamp(1, 300);
    let source_opt = filter
        .source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(str::to_string);

    let rows = sqlx::query_as::<_, SystemErrorReportRow>(
        "SELECT *
         FROM system_error_reports
         WHERE ($1::BIGINT IS NULL OR branch_id = $1 OR branch_id IS NULL)
           AND (NOT $2::BOOLEAN OR is_resolved = FALSE)
           AND ($3::TEXT IS NULL OR source = $3)
         ORDER BY created_at DESC, id DESC
         LIMIT $4",
    )
    .bind(filter.branch_id)
    .bind(filter.only_unresolved)
    .bind(source_opt)
    .bind(clamped_limit)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn set_error_report_resolved(
    pool: &PgPool,
    report_id: i64,
    resolved: bool,
    resolved_by: i64,
    branch_scope: Option<i64>,
) -> Result<SystemErrorReportRow, PosRepoError> {
    let row = sqlx::query_as::<_, SystemErrorReportRow>(
        "UPDATE system_error_reports
         SET is_resolved = $2,
             resolved_by = CASE WHEN $2 THEN $3 ELSE NULL END,
             resolved_at = CASE WHEN $2 THEN NOW() ELSE NULL END
         WHERE id = $1
           AND ($4::BIGINT IS NULL OR branch_id = $4 OR branch_id IS NULL)
         RETURNING *",
    )
    .bind(report_id)
    .bind(resolved)
    .bind(resolved_by)
    .bind(branch_scope)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("تقرير العطل غير موجود".to_string()))?;

    Ok(row)
}

pub async fn clear_resolved_error_reports(
    pool: &PgPool,
    branch_scope: Option<i64>,
) -> Result<u64, PosRepoError> {
    let res = sqlx::query(
        "DELETE FROM system_error_reports
         WHERE is_resolved = TRUE
           AND ($1::BIGINT IS NULL OR branch_id = $1 OR branch_id IS NULL)",
    )
    .bind(branch_scope)
    .execute(pool)
    .await?;

    Ok(res.rows_affected())
}

pub async fn build_diagnostics_bundle_db_snapshot(
    pool: &PgPool,
    branch_scope: Option<i64>,
) -> Result<serde_json::Value, PosRepoError> {
    let branches_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM branches")
        .fetch_one(pool)
        .await
        .unwrap_or(0);
    let users_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE deleted_at IS NULL")
            .fetch_one(pool)
            .await
            .unwrap_or(0);
    let products_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM products")
        .fetch_one(pool)
        .await
        .unwrap_or(0);
    let orders_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM orders WHERE deleted_at IS NULL")
            .fetch_one(pool)
            .await
            .unwrap_or(0);
    let invoices_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM invoices WHERE deleted_at IS NULL")
            .fetch_one(pool)
            .await
            .unwrap_or(0);
    let backups_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM backup_records")
        .fetch_one(pool)
        .await
        .unwrap_or(0);

    let migrations: Vec<(i64, String, bool)> = sqlx::query_as(
        "SELECT version, description, success FROM _sqlx_migrations ORDER BY version ASC",
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let safe_settings: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT setting_key, setting_value
         FROM system_settings
         WHERE setting_key NOT IN (
             'barista_custom_sound_data',
             'cafe_logo',
             'remote_custom_cidrs',
             'last_valid_time'
         )
         ORDER BY setting_key ASC",
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let printers: Vec<(i64, String, String, bool, bool)> = sqlx::query_as(
        "SELECT id, name, connection_type, is_active, is_default FROM printers ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let mut settings_map = serde_json::Map::new();
    for (k, v) in safe_settings {
        let low = k.to_ascii_lowercase();
        if low.contains("secret") || low.contains("password") || low.contains("token") {
            continue;
        }
        settings_map.insert(k, json!(v));
    }

    let reports = list_error_reports(
        pool,
        ErrorReportFilter {
            branch_id: branch_scope,
            only_unresolved: false,
            source: None,
            limit: 100,
        },
    )
    .await
    .unwrap_or_default();

    Ok(json!({
        "counts": {
            "branches": branches_count,
            "users": users_count,
            "products": products_count,
            "orders": orders_count,
            "invoices": invoices_count,
            "backups": backups_count,
        },
        "migrations": migrations
            .into_iter()
            .map(|(version, description, success)| {
                json!({ "version": version, "description": description, "success": success })
            })
            .collect::<Vec<_>>(),
        "settings": settings_map,
        "printers": printers
            .into_iter()
            .map(|(id, name, connection_type, is_active, is_default)| {
                json!({
                    "id": id,
                    "name": name,
                    "connection_type": connection_type,
                    "is_active": is_active,
                    "is_default": is_default,
                })
            })
            .collect::<Vec<_>>(),
        "reports": reports,
    }))
}
