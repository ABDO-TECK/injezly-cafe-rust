use crate::auth::AuthenticatedUser;
use crate::error::{ApiError, TechnicalErrorDetail};
use crate::AppState;
use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use cafe_db::diagnostics_repo::{
    build_diagnostics_bundle_db_snapshot, clear_resolved_error_reports, insert_error_report,
    list_error_reports, set_error_report_resolved, CreateErrorReportInput, ErrorReportFilter,
    SystemErrorReportRow,
};
use cafe_domain::UserRole;
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;

const MAX_FALLBACK_LOG_BYTES: u64 = 2 * 1024 * 1024;

fn ensure_diag_reader(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner | UserRole::BranchManager => Ok(()),
        _ => Err(ApiError::Forbidden(
            "تقارير الأعطال والتشخيص متاحة للمالك ومدير الفرع فقط".to_string(),
        )),
    }
}

fn resolve_diag_branch_scope(
    auth: &AuthenticatedUser,
    requested: Option<i64>,
) -> Result<Option<i64>, ApiError> {
    match auth.0.role {
        UserRole::Owner => Ok(requested),
        UserRole::BranchManager => {
            let own = auth
                .0
                .branch_id
                .ok_or_else(|| ApiError::Forbidden("حساب المدير غير مربوط بفرع".to_string()))?;
            if let Some(req) = requested {
                if req != own {
                    return Err(ApiError::Forbidden(
                        "لا يمكن الاطلاع على تقارير فرع آخر".to_string(),
                    ));
                }
            }
            Ok(Some(own))
        }
        _ => Err(ApiError::Forbidden(
            "تقارير الأعطال والتشخيص متاحة للمالك ومدير الفرع فقط".to_string(),
        )),
    }
}

fn fallback_log_path(state: &AppState) -> PathBuf {
    state
        .backup_dir
        .parent()
        .map(|p| p.join("error-reports.jsonl"))
        .unwrap_or_else(|| state.backup_dir.join("error-reports.jsonl"))
}

fn append_fallback_jsonl(state: &AppState, input: &CreateErrorReportInput) {
    let path = fallback_log_path(state);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > MAX_FALLBACK_LOG_BYTES {
            let _ = std::fs::write(&path, b"");
        }
    }
    let entry = json!({
        "created_at": Utc::now().to_rfc3339(),
        "error_code": input.error_code,
        "severity": input.severity,
        "source": input.source,
        "module": input.module,
        "title": cafe_db::diagnostics_repo::sanitize_diagnostic_text(&input.title, 255),
        "message": cafe_db::diagnostics_repo::sanitize_diagnostic_text(&input.message, 4000),
        "technical_details": input.technical_details.as_deref().map(|s| cafe_db::diagnostics_repo::sanitize_diagnostic_text(s, 12000)),
        "http_method": input.http_method,
        "endpoint": input.endpoint.as_deref().map(|s| cafe_db::diagnostics_repo::sanitize_diagnostic_text(s, 255)),
        "http_status": input.http_status,
        "branch_id": input.branch_id,
        "user_id": input.user_id,
        "user_name": input.user_name,
        "user_role": input.user_role,
        "app_version": input.app_version.as_deref().unwrap_or(state.version),
    });
    if let Ok(line) = serde_json::to_string(&entry) {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

fn read_fallback_jsonl_tail(state: &AppState, max_lines: usize) -> Vec<serde_json::Value> {
    let path = fallback_log_path(state);
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    content
        .lines()
        .rev()
        .take(max_lines)
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .collect()
}

pub async fn record_error_best_effort(
    state: &AppState,
    mut input: CreateErrorReportInput,
) -> Option<SystemErrorReportRow> {
    if input
        .app_version
        .as_deref()
        .is_none_or(|s| s.trim().is_empty())
    {
        input.app_version = Some(state.version.to_string());
    }
    append_fallback_jsonl(state, &input);
    let pool = state.db.as_ref()?;
    match insert_error_report(pool, &input).await {
        Ok(row) => Some(row),
        Err(err) => {
            tracing::warn!("failed to persist system error report to DB: {err}");
            None
        }
    }
}

fn infer_module_from_path(path: &str) -> &'static str {
    if path.contains("/backups") {
        "backups"
    } else if path.contains("/pos/") {
        "pos"
    } else if path.contains("/kds/") || path.contains("/floor/") || path.contains("/ops/") {
        "operations"
    } else if path.contains("/manager/") {
        "manager"
    } else if path.contains("/owner/") {
        "owner"
    } else if path.contains("/print") {
        "printing"
    } else if path.contains("/auth/") {
        "auth"
    } else if path.contains("/updates") {
        "updates"
    } else {
        "api"
    }
}

pub async fn capture_server_errors_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let method = req.method().as_str().to_string();
    let path = req.uri().path().to_string();
    let should_skip = path.starts_with("/api/v1/diagnostics/");

    let resp = next.run(req).await;
    let status = resp.status();
    if should_skip || !status.is_server_error() {
        return resp;
    }

    let detail_ext = resp.extensions().get::<TechnicalErrorDetail>().cloned();
    let module = infer_module_from_path(&path);
    let source = detail_ext.as_ref().map(|d| d.source).unwrap_or(
        if status == StatusCode::SERVICE_UNAVAILABLE {
            "database"
        } else {
            "backend"
        },
    );
    let error_code = detail_ext.as_ref().map(|d| d.code).unwrap_or("http_5xx");
    let technical_details = detail_ext.map(|d| d.detail);
    let severity = if status == StatusCode::SERVICE_UNAVAILABLE {
        "critical"
    } else {
        "error"
    };

    let input = CreateErrorReportInput {
        error_code: Some(error_code.to_string()),
        severity: Some(severity.to_string()),
        source: Some(source.to_string()),
        module: Some(module.to_string()),
        title: format!("خطأ خادم ({}) في {module}", status.as_u16()),
        message: format!("فشل الطلب {method} {path} بالحالة {}", status.as_u16()),
        technical_details,
        http_method: Some(method),
        endpoint: Some(path),
        http_status: Some(i32::from(status.as_u16())),
        branch_id: None,
        user_id: None,
        user_name: None,
        user_role: None,
        app_version: Some(state.version.to_string()),
        client_info: None,
    };

    let _ = record_error_best_effort(&state, input).await;
    resp
}

#[derive(Deserialize)]
pub struct ErrorReportsQuery {
    pub branch_id: Option<i64>,
    pub only_unresolved: Option<bool>,
    pub source: Option<String>,
    pub limit: Option<i64>,
}

pub async fn get_error_reports(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<ErrorReportsQuery>,
) -> Result<Json<Vec<SystemErrorReportRow>>, ApiError> {
    ensure_diag_reader(&auth)?;
    let branch_scope = resolve_diag_branch_scope(&auth, query.branch_id)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let rows = list_error_reports(
        pool,
        ErrorReportFilter {
            branch_id: branch_scope,
            only_unresolved: query.only_unresolved.unwrap_or(false),
            source: query.source,
            limit: query.limit.unwrap_or(100),
        },
    )
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct SubmitErrorReportPayload {
    pub error_code: Option<String>,
    pub severity: Option<String>,
    pub source: Option<String>,
    pub module: Option<String>,
    pub title: String,
    pub message: String,
    pub technical_details: Option<String>,
    pub endpoint: Option<String>,
    pub http_status: Option<i32>,
    pub client_info: Option<String>,
}

pub async fn post_create_error_report(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<SubmitErrorReportPayload>,
) -> Result<(StatusCode, Json<SystemErrorReportRow>), ApiError> {
    let input = CreateErrorReportInput {
        error_code: payload.error_code,
        severity: payload.severity,
        source: payload.source.or_else(|| Some("user_report".to_string())),
        module: payload.module,
        title: payload.title,
        message: payload.message,
        technical_details: payload.technical_details,
        http_method: None,
        endpoint: payload.endpoint,
        http_status: payload.http_status,
        branch_id: auth.0.branch_id,
        user_id: Some(auth.0.id),
        user_name: Some(auth.0.name.clone()),
        user_role: Some(auth.0.role.as_str().to_string()),
        app_version: Some(state.version.to_string()),
        client_info: payload.client_info,
    };

    append_fallback_jsonl(&state, &input);
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let created = insert_error_report(pool, &input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

#[derive(Deserialize)]
pub struct ResolveReportPayload {
    pub is_resolved: bool,
    pub branch_id: Option<i64>,
}

pub async fn post_resolve_error_report(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(report_id): Path<i64>,
    Json(payload): Json<ResolveReportPayload>,
) -> Result<Json<SystemErrorReportRow>, ApiError> {
    ensure_diag_reader(&auth)?;
    let branch_scope = resolve_diag_branch_scope(&auth, payload.branch_id)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let row = set_error_report_resolved(
        pool,
        report_id,
        payload.is_resolved,
        auth.0.id,
        branch_scope,
    )
    .await?;
    Ok(Json(row))
}

#[derive(Deserialize)]
pub struct ClearResolvedPayload {
    pub branch_id: Option<i64>,
}

pub async fn post_clear_resolved_reports(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    payload: Option<Json<ClearResolvedPayload>>,
) -> Result<Json<serde_json::Value>, ApiError> {
    ensure_diag_reader(&auth)?;
    let req_branch = payload.and_then(|Json(p)| p.branch_id);
    let branch_scope = resolve_diag_branch_scope(&auth, req_branch)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let deleted = clear_resolved_error_reports(pool, branch_scope).await?;
    Ok(Json(json!({ "deleted": deleted })))
}

#[derive(Deserialize)]
pub struct BundleQuery {
    pub branch_id: Option<i64>,
}

pub async fn get_diagnostics_bundle(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BundleQuery>,
) -> Result<Response, ApiError> {
    ensure_diag_reader(&auth)?;
    let branch_scope = resolve_diag_branch_scope(&auth, query.branch_id)?;

    let db_snapshot = if let Some(pool) = state.db.as_ref() {
        build_diagnostics_bundle_db_snapshot(pool, branch_scope)
            .await
            .unwrap_or_else(|e| json!({ "error": e.to_string() }))
    } else {
        json!({ "error": "database_unavailable" })
    };

    let fallback_tail = read_fallback_jsonl_tail(&state, 80);
    let bundle = json!({
        "generated_at": Utc::now().to_rfc3339(),
        "app_version": state.version,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "node_mode": state.node_mode,
        "bind_host": state.bind_host,
        "bind_port": state.bind_port,
        "database_source": state.db_source,
        "database_error": state
            .db_error
            .as_deref()
            .map(|s| cafe_db::diagnostics_repo::sanitize_diagnostic_text(s, 2000)),
        "database_error_code": state.db_error_code,
        "requested_by": {
            "user_id": auth.0.id,
            "name": auth.0.name,
            "role": auth.0.role.as_str(),
            "branch_id": auth.0.branch_id,
        },
        "database": db_snapshot,
        "fallback_error_log_tail": fallback_tail,
    });

    let body = serde_json::to_vec_pretty(&bundle)
        .map_err(|e| ApiError::Internal(format!("تعذر تجهيز تقرير التشخيص: {e}")))?;
    let filename = format!(
        "injezly-diagnostics-{}.json",
        Utc::now().format("%Y%m%d-%H%M%S")
    );

    Ok((
        StatusCode::OK,
        [
            (CONTENT_TYPE, "application/json; charset=utf-8".to_string()),
            (
                CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        body,
    )
        .into_response())
}
