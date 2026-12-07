use crate::auth::AuthenticatedUser;
use crate::error::ApiError;
use crate::pos::{resolve_branch_scope, BranchQuery};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use cafe_db::auth_repo::log_activity;
use cafe_db::ops_repo::get_kds_ticket_by_order_id;
use cafe_db::owner_repo::{get_owner_settings, get_workflow_settings};
use cafe_db::pos_repo::get_invoice_receipt;
use cafe_db::printer_repo::{
    create_branch_printer, delete_branch_printer, get_branch_name, get_branch_printer,
    get_qr_code_url, list_branch_print_jobs, list_branch_printers, record_print_job,
    resolve_default_printer, update_branch_printer, PrintJobRow, PrinterRow, RecordPrintJobInput,
    UpsertPrinterInput,
};
use cafe_domain::UserRole;
use cafe_printer::{
    build_cash_drawer_kick, build_kitchen_ticket_escpos, build_receipt_escpos,
    build_test_slip_escpos, detect_lan_ipv4_addresses, discover_system_printers, dispatch_escpos,
    KitchenTicketDocument, KitchenTicketLineItem, PrinterConnectionType, PrinterProfile,
    ReceiptDocument, ReceiptLineItem, RenderedPrintJob,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

fn default_paper_width() -> i32 {
    80
}

fn default_copies() -> i32 {
    1
}

fn default_true() -> bool {
    true
}

fn require_printer_admin(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Cashier => Ok(()),
        _ => Err(ApiError::Forbidden(
            "إدارة الطابعات متاحة لحساب الكاشير فقط".to_string(),
        )),
    }
}

fn require_pos_print_operator(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Cashier => Ok(()),
        _ => Err(ApiError::Forbidden(
            "طباعة الفواتير وفتح الدرج مخصصة لحساب الكاشير فقط".to_string(),
        )),
    }
}

fn require_kitchen_print_operator(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Cashier | UserRole::Waiter => Ok(()),
        _ => Err(ApiError::Forbidden(
            "طباعة بون المطبخ متاحة للكاشير والنادل فقط".to_string(),
        )),
    }
}

#[derive(Serialize)]
pub struct NodeInfoResponse {
    pub version: &'static str,
    pub node_mode: &'static str,
    pub platform: &'static str,
    pub bind_host: String,
    pub bind_port: u16,
    pub lan_urls: Vec<String>,
    pub backup_dir: String,
    pub uptime_seconds: i64,
}

#[derive(Serialize)]
pub struct SystemPrintersResponse {
    pub platform: &'static str,
    pub printers: Vec<String>,
}

#[derive(Serialize)]
pub struct PrintDispatchResponse {
    pub job: PrintJobRow,
    pub printer_name: String,
    pub connection_type: String,
    pub dispatched_hardware: bool,
    pub bytes_count: usize,
    pub escpos_hex_prefix: String,
    pub preview_text: String,
}

#[derive(Deserialize)]
pub struct PrinterUpsertRequest {
    pub branch_id: Option<i64>,
    pub name: String,
    pub role: String,
    pub connection_type: String,
    #[serde(default)]
    pub target: String,
    #[serde(default = "default_paper_width")]
    pub paper_width_mm: i32,
    #[serde(default = "default_copies")]
    pub copies: i32,
    #[serde(default = "default_true")]
    pub auto_cut: bool,
    #[serde(default)]
    pub open_cash_drawer: bool,
    #[serde(default)]
    pub auto_print: bool,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default = "default_true")]
    pub is_active: bool,
    #[serde(default)]
    pub codepage: i32,
}

impl From<PrinterUpsertRequest> for UpsertPrinterInput {
    fn from(r: PrinterUpsertRequest) -> Self {
        Self {
            name: r.name,
            role: r.role,
            connection_type: r.connection_type,
            target: r.target,
            paper_width_mm: r.paper_width_mm,
            copies: r.copies,
            auto_cut: r.auto_cut,
            open_cash_drawer: r.open_cash_drawer,
            auto_print: r.auto_print,
            is_default: r.is_default,
            is_active: r.is_active,
            codepage: r.codepage,
        }
    }
}

#[derive(Deserialize)]
pub struct PrintJobsQuery {
    pub branch_id: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Deserialize, Default)]
pub struct PrintActionRequest {
    pub branch_id: Option<i64>,
    pub printer_id: Option<i64>,
    pub open_drawer: Option<bool>,
}

fn to_profile(printer: &PrinterRow) -> PrinterProfile {
    PrinterProfile {
        name: printer.name.clone(),
        paper_width_mm: printer.paper_width_mm,
        auto_cut: printer.auto_cut,
        open_cash_drawer: printer.open_cash_drawer,
        codepage: u8::try_from(printer.codepage.clamp(0, 255)).unwrap_or(0),
        copies: u8::try_from(printer.copies.clamp(1, 5)).unwrap_or(1),
    }
}

async fn resolve_target_printer(
    pool: &sqlx::PgPool,
    branch_id: i64,
    printer_id: Option<i64>,
    desired_role: &str,
    fallback_msg: &str,
) -> Result<PrinterRow, ApiError> {
    let printer = if let Some(pid) = printer_id {
        get_branch_printer(pool, branch_id, pid).await?
    } else {
        resolve_default_printer(pool, branch_id, desired_role)
            .await?
            .ok_or_else(|| ApiError::NotFound(fallback_msg.to_string()))?
    };

    if !printer.is_active {
        return Err(ApiError::Unprocessable(
            "الطابعة المحددة معطلة حالياً".to_string(),
        ));
    }
    Ok(printer)
}

struct DispatchJobSpec<'a> {
    branch_id: i64,
    user_id: i64,
    printer: &'a PrinterRow,
    job_type: &'a str,
    reference_id: Option<i64>,
    rendered: RenderedPrintJob,
}

async fn dispatch_and_log(
    state: &AppState,
    pool: &sqlx::PgPool,
    spec: DispatchJobSpec<'_>,
) -> Result<PrintDispatchResponse, ApiError> {
    let conn_type = PrinterConnectionType::from_str(&spec.printer.connection_type)
        .map_err(|e| ApiError::Unprocessable(e.to_string()))?;
    let copies = u8::try_from(spec.printer.copies.clamp(1, 5)).unwrap_or(1);
    let prefix_len = spec.rendered.escpos_bytes.len().min(32);
    let hex_prefix = hex::encode(&spec.rendered.escpos_bytes[..prefix_len]);

    match dispatch_escpos(
        conn_type,
        &spec.printer.target,
        &spec.rendered.escpos_bytes,
        copies,
    )
    .await
    {
        Ok(outcome) => {
            let status = if outcome.dispatched_hardware {
                "sent"
            } else {
                "previewed"
            };
            let job = record_print_job(
                pool,
                RecordPrintJobInput {
                    branch_id: spec.branch_id,
                    printer_id: Some(spec.printer.id),
                    printer_name: spec.printer.name.clone(),
                    job_type: spec.job_type.to_string(),
                    reference_id: spec.reference_id,
                    status: status.to_string(),
                    bytes_count: i32::try_from(outcome.bytes_sent).unwrap_or(i32::MAX),
                    error_message: None,
                    created_by: Some(spec.user_id),
                },
            )
            .await?;

            state
                .realtime
                .publish(spec.branch_id, "print_job_created", job.id, Some(status))
                .await;

            Ok(PrintDispatchResponse {
                job,
                printer_name: spec.printer.name.clone(),
                connection_type: spec.printer.connection_type.clone(),
                dispatched_hardware: outcome.dispatched_hardware,
                bytes_count: outcome.bytes_sent,
                escpos_hex_prefix: hex_prefix,
                preview_text: spec.rendered.preview_text,
            })
        }
        Err(err) => {
            let err_msg = err.to_string();
            let job = record_print_job(
                pool,
                RecordPrintJobInput {
                    branch_id: spec.branch_id,
                    printer_id: Some(spec.printer.id),
                    printer_name: spec.printer.name.clone(),
                    job_type: spec.job_type.to_string(),
                    reference_id: spec.reference_id,
                    status: "failed".to_string(),
                    bytes_count: i32::try_from(spec.rendered.escpos_bytes.len()).unwrap_or(0),
                    error_message: Some(err_msg.clone()),
                    created_by: Some(spec.user_id),
                },
            )
            .await?;

            state
                .realtime
                .publish(spec.branch_id, "print_job_created", job.id, Some("failed"))
                .await;

            Err(ApiError::Unprocessable(err_msg))
        }
    }
}

pub async fn get_node_info(
    State(state): State<AppState>,
    _auth: AuthenticatedUser,
) -> Result<Json<NodeInfoResponse>, ApiError> {
    let mut lan_urls: Vec<String> = detect_lan_ipv4_addresses()
        .into_iter()
        .map(|ip| format!("http://{ip}:{}", state.bind_port))
        .collect();
    let local_url = format!("http://127.0.0.1:{}", state.bind_port);
    if !lan_urls.contains(&local_url) {
        lan_urls.push(local_url);
    }

    let uptime_seconds = (Utc::now() - state.started_at).num_seconds().max(0);
    Ok(Json(NodeInfoResponse {
        version: state.version,
        node_mode: state.node_mode,
        platform: std::env::consts::OS,
        bind_host: state.bind_host,
        bind_port: state.bind_port,
        lan_urls,
        backup_dir: state.backup_dir.to_string_lossy().to_string(),
        uptime_seconds,
    }))
}

pub async fn get_printers(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<Vec<PrinterRow>>, ApiError> {
    require_printer_admin(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    Ok(Json(list_branch_printers(pool, branch_id).await?))
}

pub async fn get_system_printers(
    auth: AuthenticatedUser,
) -> Result<Json<SystemPrintersResponse>, ApiError> {
    require_printer_admin(&auth)?;
    let printers = tokio::task::spawn_blocking(discover_system_printers)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(Json(SystemPrintersResponse {
        platform: std::env::consts::OS,
        printers,
    }))
}

pub async fn post_create_printer(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<PrinterUpsertRequest>,
) -> Result<(StatusCode, Json<PrinterRow>), ApiError> {
    require_printer_admin(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let created = create_branch_printer(pool, branch_id, payload.into()).await?;

    let details = format!(
        "فرع #{branch_id} | طابعة: {} ({}/{})",
        created.name, created.role, created.connection_type
    );
    let _ = log_activity(pool, auth.0.id, "إضافة طابعة حرارية", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "printers_updated",
            created.id,
            Some(&created.role),
        )
        .await;

    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn post_update_printer(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(printer_id): Path<i64>,
    Json(payload): Json<PrinterUpsertRequest>,
) -> Result<Json<PrinterRow>, ApiError> {
    require_printer_admin(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let updated = update_branch_printer(pool, branch_id, printer_id, payload.into()).await?;

    let details = format!(
        "فرع #{branch_id} | تحديث طابعة: {} ({})",
        updated.name, updated.connection_type
    );
    let _ = log_activity(pool, auth.0.id, "تحديث طابعة حرارية", Some(&details), None).await;
    state
        .realtime
        .publish(
            branch_id,
            "printers_updated",
            updated.id,
            Some(&updated.role),
        )
        .await;

    Ok(Json(updated))
}

pub async fn post_delete_printer(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(printer_id): Path<i64>,
    Query(query): Query<BranchQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_printer_admin(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let name = delete_branch_printer(pool, branch_id, printer_id).await?;

    let details = format!("فرع #{branch_id} | حذف طابعة: {name}");
    let _ = log_activity(pool, auth.0.id, "حذف طابعة حرارية", Some(&details), None).await;
    state
        .realtime
        .publish(branch_id, "printers_updated", printer_id, Some("deleted"))
        .await;

    Ok(Json(serde_json::json!({ "ok": true, "deleted": name })))
}

pub async fn get_print_jobs(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<PrintJobsQuery>,
) -> Result<Json<Vec<PrintJobRow>>, ApiError> {
    require_pos_print_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    Ok(Json(
        list_branch_print_jobs(pool, branch_id, query.limit.unwrap_or(50)).await?,
    ))
}

pub async fn post_test_printer(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(printer_id): Path<i64>,
    body: Option<Json<PrintActionRequest>>,
) -> Result<Json<PrintDispatchResponse>, ApiError> {
    require_pos_print_operator(&auth)?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, req.branch_id)?;
    let printer = get_branch_printer(pool, branch_id, printer_id).await?;
    let cafe_name = get_owner_settings(pool)
        .await
        .map(|s| s.cafe_name)
        .unwrap_or_else(|_| "injezly cafe".to_string());
    let branch_name = get_branch_name(pool, branch_id).await?;
    let profile = to_profile(&printer);
    let conn_label = if printer.target.trim().is_empty() {
        printer.connection_type.clone()
    } else {
        format!("{} ({})", printer.connection_type, printer.target)
    };
    let rendered = build_test_slip_escpos(
        &profile,
        &conn_label,
        &cafe_name,
        &branch_name,
        &Utc::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    );

    let res = dispatch_and_log(
        &state,
        pool,
        DispatchJobSpec {
            branch_id,
            user_id: auth.0.id,
            printer: &printer,
            job_type: "test_slip",
            reference_id: Some(printer.id),
            rendered,
        },
    )
    .await?;
    Ok(Json(res))
}

async fn dispatch_receipt_with_printer(
    state: &AppState,
    pool: &sqlx::PgPool,
    branch_id: i64,
    user_id: i64,
    invoice_id: i64,
    printer: &PrinterRow,
    open_drawer: Option<bool>,
) -> Result<PrintDispatchResponse, ApiError> {
    let receipt = get_invoice_receipt(pool, branch_id, invoice_id).await?;
    let qr_url = get_qr_code_url(pool).await.unwrap_or_default();

    let doc = ReceiptDocument {
        invoice_id: receipt.invoice.id,
        daily_order_number: receipt.invoice.daily_order_number,
        cafe_name: receipt.cafe_name,
        branch_name: receipt.branch_name,
        cashier_name: receipt.invoice.cashier_name,
        payment_method: receipt.invoice.payment_method,
        created_at_display: receipt
            .invoice
            .created_at
            .format("%Y-%m-%d %H:%M")
            .to_string(),
        subtotal: receipt.invoice.amount,
        discount: receipt.invoice.discount,
        tax_rate: receipt.invoice.tax_rate,
        tax_amount: receipt.invoice.tax_amount,
        service_charge: receipt.invoice.service_charge,
        final_amount: receipt.invoice.final_amount,
        currency_symbol: receipt.currency_symbol,
        receipt_footer: receipt.receipt_footer,
        qr_code_url: qr_url,
        items: receipt
            .items
            .into_iter()
            .map(|item| ReceiptLineItem {
                product_name: item.product_name,
                quantity: item.quantity,
                unit_price: item.price,
                line_total: item.total,
            })
            .collect(),
    };

    let profile = to_profile(printer);
    let rendered = build_receipt_escpos(&doc, &profile, open_drawer);
    dispatch_and_log(
        state,
        pool,
        DispatchJobSpec {
            branch_id,
            user_id,
            printer,
            job_type: "receipt",
            reference_id: Some(invoice_id),
            rendered,
        },
    )
    .await
}

async fn dispatch_kitchen_ticket_with_printer(
    state: &AppState,
    pool: &sqlx::PgPool,
    branch_id: i64,
    user_id: i64,
    order_id: i64,
    printer: &PrinterRow,
) -> Result<PrintDispatchResponse, ApiError> {
    let ticket = get_kds_ticket_by_order_id(pool, branch_id, order_id).await?;
    let branch_name = get_branch_name(pool, branch_id).await?;

    let doc = KitchenTicketDocument {
        order_id: ticket.order.id,
        daily_order_number: ticket.order.daily_order_number,
        branch_name,
        order_type: ticket.order.order_type,
        table_number: ticket.order.table_number,
        customer_name: ticket.order.customer_name,
        notes: ticket.order.notes,
        created_at_display: ticket.order.created_at.format("%H:%M:%S").to_string(),
        items: ticket
            .items
            .into_iter()
            .map(|item| KitchenTicketLineItem {
                category_name: item.category_name,
                product_name: item.product_name,
                variant_size: item.variant_size,
                quantity: item.quantity,
                notes: item.notes,
            })
            .collect(),
    };

    let profile = to_profile(printer);
    let rendered = build_kitchen_ticket_escpos(&doc, &profile);
    dispatch_and_log(
        state,
        pool,
        DispatchJobSpec {
            branch_id,
            user_id,
            printer,
            job_type: "kitchen_ticket",
            reference_id: Some(order_id),
            rendered,
        },
    )
    .await
}

pub(crate) async fn try_auto_print_receipt(
    state: &AppState,
    branch_id: i64,
    user_id: i64,
    invoice_id: i64,
) {
    let Some(pool) = state.db.as_ref() else {
        return;
    };
    let settings = get_workflow_settings(pool).await.unwrap_or_default();
    if !settings.auto_print_customer_receipt {
        return;
    }
    if let Ok(Some(printer)) = resolve_default_printer(pool, branch_id, "receipt").await {
        if printer.is_active {
            let _ = dispatch_receipt_with_printer(
                state,
                pool,
                branch_id,
                user_id,
                invoice_id,
                &printer,
                None,
            )
            .await;
        }
    }
}

pub(crate) async fn try_auto_print_kitchen_ticket(
    state: &AppState,
    branch_id: i64,
    user_id: i64,
    order_id: i64,
) {
    let Some(pool) = state.db.as_ref() else {
        return;
    };
    let settings = get_workflow_settings(pool).await.unwrap_or_default();
    if !settings.auto_print_kitchen_ticket || settings.barista_workflow_mode == "screen_only" {
        return;
    }
    let needs_barista: bool = sqlx::query_scalar(
        "SELECT COALESCE(requires_barista, TRUE) FROM orders WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .unwrap_or(false);
    if !needs_barista {
        return;
    }
    if let Ok(Some(printer)) = resolve_default_printer(pool, branch_id, "kitchen").await {
        if printer.is_active {
            let _ = dispatch_kitchen_ticket_with_printer(
                state, pool, branch_id, user_id, order_id, &printer,
            )
            .await;
        }
    }
}

pub async fn post_print_receipt(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(invoice_id): Path<i64>,
    body: Option<Json<PrintActionRequest>>,
) -> Result<Json<PrintDispatchResponse>, ApiError> {
    require_pos_print_operator(&auth)?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, req.branch_id)?;
    let printer = resolve_target_printer(
        pool,
        branch_id,
        req.printer_id,
        "receipt",
        "لا توجد طابعة فواتير مفعلة لهذا الفرع. أضف طابعة أولاً من شاشة الطابعات.",
    )
    .await?;

    let res = dispatch_receipt_with_printer(
        &state,
        pool,
        branch_id,
        auth.0.id,
        invoice_id,
        &printer,
        req.open_drawer,
    )
    .await?;

    Ok(Json(res))
}

pub async fn post_print_kitchen(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    body: Option<Json<PrintActionRequest>>,
) -> Result<Json<PrintDispatchResponse>, ApiError> {
    require_kitchen_print_operator(&auth)?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, req.branch_id)?;
    let printer = resolve_target_printer(
        pool,
        branch_id,
        req.printer_id,
        "kitchen",
        "لا توجد طابعة مطبخ مفعلة لهذا الفرع. أضف طابعة أولاً من شاشة الطابعات.",
    )
    .await?;

    let res = dispatch_kitchen_ticket_with_printer(
        &state, pool, branch_id, auth.0.id, order_id, &printer,
    )
    .await?;

    Ok(Json(res))
}

pub async fn post_open_cash_drawer(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    body: Option<Json<PrintActionRequest>>,
) -> Result<Json<PrintDispatchResponse>, ApiError> {
    require_pos_print_operator(&auth)?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, req.branch_id)?;
    let printer = resolve_target_printer(
        pool,
        branch_id,
        req.printer_id,
        "receipt",
        "لا توجد طابعة فواتير مفعلة لفتح درج النقدية.",
    )
    .await?;

    let rendered = build_cash_drawer_kick();
    let res = dispatch_and_log(
        &state,
        pool,
        DispatchJobSpec {
            branch_id,
            user_id: auth.0.id,
            printer: &printer,
            job_type: "drawer_kick",
            reference_id: None,
            rendered,
        },
    )
    .await?;

    let details = format!("فرع #{branch_id} | فتح درج النقدية عبر: {}", printer.name);
    let _ = log_activity(pool, auth.0.id, "فتح درج النقدية", Some(&details), None).await;

    Ok(Json(res))
}
