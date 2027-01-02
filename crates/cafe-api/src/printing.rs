use crate::auth::AuthenticatedUser;
use crate::error::ApiError;
use crate::pos::{resolve_branch_scope, BranchQuery};
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use cafe_db::auth_repo::log_activity;
use cafe_db::ops_repo::get_kds_ticket_by_order_id;
use cafe_db::owner_repo::{
    get_branch_settings, get_owner_settings, get_print_settings, get_print_settings_for_branch,
    get_workflow_settings, update_print_settings_for_branch, CashierPrintSettingsPayload,
};
use cafe_db::pos_repo::{get_invoice_receipt, get_pos_config, get_shift_full_report};
use cafe_db::printer_repo::{
    create_branch_printer, delete_branch_printer, get_branch_name, get_branch_printer,
    get_qr_code_url, list_branch_print_jobs, list_branch_printers, record_print_job,
    resolve_default_printer, update_branch_printer, PrintJobRow, PrinterRow, RecordPrintJobInput,
    UpsertPrinterInput,
};
use cafe_domain::UserRole;
use cafe_printer::{
    build_cash_drawer_kick, build_kitchen_ticket_escpos, build_kitchen_ticket_html_with_layout,
    build_receipt_escpos, build_receipt_html_with_layout, build_sample_preview_html_with_settings,
    build_shift_report_html_with_layout, build_test_slip_escpos, detect_lan_ipv4_addresses,
    discover_system_printers_detailed, dispatch_escpos, layout_from_driver_metrics,
    localize_html_body_numerals, probe_system_printer_driver_metrics, render_shift_report,
    DetectedSystemPrinter, DriverPaperMetrics, HtmlPrintRequest, KitchenTicketDocument,
    KitchenTicketLineItem, PrintTemplateSettings, PrinterConnectionType, PrinterError,
    PrinterLayoutSettings, PrinterPrintMode, PrinterProfile, ReceiptDocument, ReceiptLineItem,
    RenderedPrintJob, SamplePreviewSettings, ShiftReportDocument, ShiftReportDriverItem,
    ShiftReportInvoiceItem, ShiftReportOrderTypeItem, ShiftReportProductItem,
};
use chrono::{DateTime, Local, Utc};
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

fn require_receipt_read_operator(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner | UserRole::BranchManager | UserRole::Cashier => Ok(()),
        _ => Err(ApiError::Forbidden(
            "عرض الفاتورة متاح للمالك ومدير الفرع والكاشير فقط".to_string(),
        )),
    }
}

fn require_kitchen_read_operator(auth: &AuthenticatedUser) -> Result<(), ApiError> {
    match auth.0.role {
        UserRole::Owner
        | UserRole::BranchManager
        | UserRole::Cashier
        | UserRole::Waiter
        | UserRole::Employee => Ok(()),
    }
}

fn format_time_for_receipt(dt: DateTime<Utc>, time_format: &str) -> (String, String) {
    let local_dt = dt.with_timezone(&Local);
    let date_str = local_dt.format("%Y-%m-%d").to_string();
    let time_str = if time_format == "24" {
        local_dt.format("%H:%M").to_string()
    } else {
        local_dt.format("%I:%M %p").to_string()
    };
    (date_str, time_str)
}

#[derive(Serialize)]
pub struct NodeInfoResponse {
    pub version: &'static str,
    pub node_mode: &'static str,
    pub platform: &'static str,
    pub bind_host: String,
    pub bind_port: u16,
    pub preferred_port: u16,
    pub lan_urls: Vec<String>,
    pub backup_dir: String,
    pub uptime_seconds: i64,
    pub html_print_engine: &'static str,
    pub html_print_available: bool,
}

#[derive(Serialize)]
pub struct SystemPrintersResponse {
    pub platform: &'static str,
    pub printers: Vec<String>,
    pub detailed: Vec<DetectedSystemPrinter>,
}

#[derive(Serialize)]
pub struct PrintDispatchResponse {
    pub job: PrintJobRow,
    pub printer_name: String,
    pub connection_type: String,
    pub print_mode: String,
    pub dispatched_hardware: bool,
    pub bytes_count: usize,
    pub escpos_hex_prefix: String,
    pub preview_text: String,
    pub preview_html: Option<String>,
}

#[derive(Serialize)]
pub struct PrintHtmlPreviewResponse {
    pub html: String,
    pub paper_width_mm: i32,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_base64: Option<String>,
    pub preview_engine: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver_metrics: Option<DriverPaperMetrics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applied_layout: Option<PrinterLayoutSettings>,
}

#[derive(Deserialize)]
pub struct PrintHtmlQuery {
    pub branch_id: Option<i64>,
    pub paper_width_mm: Option<i32>,
    #[serde(default)]
    pub lang: Option<String>,
}

#[derive(Deserialize)]
pub struct ShiftReportHtmlQuery {
    pub branch_id: Option<i64>,
    pub printer_id: Option<i64>,
    pub format: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct ShiftReportPrintRequest {
    pub branch_id: Option<i64>,
    pub printer_id: Option<i64>,
    pub format: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
}

fn normalize_print_lang(raw: Option<&str>) -> String {
    if raw.is_some_and(|s| s.trim().eq_ignore_ascii_case("en")) {
        "en".to_string()
    } else {
        "ar".to_string()
    }
}

#[derive(Deserialize)]
pub struct PrinterUpsertRequest {
    pub branch_id: Option<i64>,
    pub name: String,
    pub role: String,
    pub connection_type: String,
    #[serde(default)]
    pub print_mode: Option<String>,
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
    #[serde(default)]
    pub driver_name: Option<String>,
    #[serde(default)]
    pub printer_kind: Option<String>,
    #[serde(default = "default_true")]
    pub auto_layout: bool,
    #[serde(default)]
    pub printable_width_mm: Option<i32>,
    #[serde(default)]
    pub font_size_px: Option<i32>,
    #[serde(default)]
    pub font_weight: Option<i32>,
    #[serde(default)]
    pub border_width_pt: Option<f64>,
    #[serde(default)]
    pub margin_mm: Option<i32>,
    #[serde(default)]
    pub print_scale: Option<i32>,
    #[serde(default)]
    pub line_height_pct: Option<i32>,
}

impl From<PrinterUpsertRequest> for UpsertPrinterInput {
    fn from(r: PrinterUpsertRequest) -> Self {
        let default_mode = match r.connection_type.trim() {
            "network_tcp" | "raw_device" => "escpos_raw",
            _ => "html_silent",
        };
        let print_mode = r
            .print_mode
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_mode)
            .to_string();

        let printer_kind = r
            .printer_kind
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                if r.paper_width_mm <= 58 {
                    "thermal_58".to_string()
                } else if r.paper_width_mm >= 200 {
                    "a4_office".to_string()
                } else {
                    "thermal_80".to_string()
                }
            });

        let kind_defaults = PrinterLayoutSettings::for_kind(&printer_kind);
        let paper_defaults = PrinterLayoutSettings::for_paper_width(r.paper_width_mm);
        let defaults = if r.printer_kind.is_some() {
            kind_defaults
        } else {
            paper_defaults
        };

        Self {
            name: r.name,
            role: r.role,
            connection_type: r.connection_type,
            print_mode,
            target: r.target,
            paper_width_mm: r.paper_width_mm,
            copies: r.copies,
            auto_cut: r.auto_cut,
            open_cash_drawer: r.open_cash_drawer,
            auto_print: r.auto_print,
            is_default: r.is_default,
            is_active: r.is_active,
            codepage: r.codepage,
            driver_name: r.driver_name.unwrap_or_default().trim().to_string(),
            printer_kind,
            auto_layout: r.auto_layout,
            printable_width_mm: r.printable_width_mm.unwrap_or(defaults.printable_width_mm),
            font_size_px: r.font_size_px.unwrap_or(defaults.font_size_px),
            font_weight: r.font_weight.unwrap_or(defaults.font_weight),
            border_width_pt: r.border_width_pt.unwrap_or(defaults.border_width_pt),
            margin_mm: r.margin_mm.unwrap_or(defaults.margin_mm),
            print_scale: r.print_scale.unwrap_or(defaults.print_scale),
            line_height_pct: r.line_height_pct.unwrap_or(defaults.line_height_pct),
        }
    }
}

#[derive(Deserialize)]
pub struct PreviewLayoutRequest {
    pub branch_id: Option<i64>,
    #[serde(default = "default_sample_type")]
    pub sample_type: String,
    #[serde(default)]
    pub printer_name: Option<String>,
    #[serde(default)]
    pub auto_layout: bool,
    #[serde(default)]
    pub printer_kind: Option<String>,
    pub layout: PrinterLayoutSettings,
    #[serde(default)]
    pub template: Option<PrintTemplateSettings>,
    #[serde(default)]
    pub qr_code_url: Option<String>,
    #[serde(default)]
    pub logo_size: Option<String>,
    #[serde(default)]
    pub cafe_logo: Option<String>,
    #[serde(default)]
    pub receipt_footer: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintSettingsApiPayload {
    #[serde(default)]
    pub cafe_name: String,
    #[serde(default)]
    pub receipt_footer: String,
    #[serde(default)]
    pub cafe_logo: String,
    #[serde(default = "default_logo_size_api")]
    pub logo_size: String,
    #[serde(default)]
    pub qr_code_url: String,
    #[serde(default = "default_workflow_mode_api")]
    pub barista_workflow_mode: String,
    #[serde(default = "default_true")]
    pub auto_print_customer_receipt: bool,
    #[serde(default = "default_true")]
    pub auto_print_kitchen_ticket: bool,
    #[serde(default = "default_true")]
    pub barista_enable_keyboard_bump: bool,
    #[serde(default = "default_true")]
    pub barista_enable_double_tap_bump: bool,
    #[serde(default = "default_auto_clear_api")]
    pub barista_auto_clear_minutes: i32,
    #[serde(default)]
    pub template: PrintTemplateSettings,
}

fn default_logo_size_api() -> String {
    "medium".to_string()
}

fn default_workflow_mode_api() -> String {
    "ticket_only".to_string()
}

fn default_auto_clear_api() -> i32 {
    30
}

fn parse_template_or_default(raw: &str) -> PrintTemplateSettings {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return PrintTemplateSettings::default();
    }
    serde_json::from_str::<PrintTemplateSettings>(trimmed)
        .map(|t| t.sanitized())
        .unwrap_or_default()
}

impl From<CashierPrintSettingsPayload> for PrintSettingsApiPayload {
    fn from(s: CashierPrintSettingsPayload) -> Self {
        let template = parse_template_or_default(&s.print_template_json);
        Self {
            cafe_name: s.cafe_name,
            receipt_footer: s.receipt_footer,
            cafe_logo: s.cafe_logo,
            logo_size: s.logo_size,
            qr_code_url: s.qr_code_url,
            barista_workflow_mode: s.barista_workflow_mode,
            auto_print_customer_receipt: s.auto_print_customer_receipt,
            auto_print_kitchen_ticket: s.auto_print_kitchen_ticket,
            barista_enable_keyboard_bump: s.barista_enable_keyboard_bump,
            barista_enable_double_tap_bump: s.barista_enable_double_tap_bump,
            barista_auto_clear_minutes: s.barista_auto_clear_minutes,
            template,
        }
    }
}

fn default_sample_type() -> String {
    "receipt".to_string()
}

fn encode_base64(input: &[u8]) -> String {
    const CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let b2 = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(CHARS[((triple >> 18) & 0x3F) as usize] as char);
        out.push(CHARS[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(CHARS[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(CHARS[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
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
    #[serde(default)]
    pub lang: Option<String>,
}

fn to_layout_settings(printer: &PrinterRow) -> PrinterLayoutSettings {
    PrinterLayoutSettings {
        paper_width_mm: printer.paper_width_mm,
        printable_width_mm: printer.printable_width_mm,
        font_size_px: printer.font_size_px,
        font_weight: printer.font_weight,
        border_width_pt: printer.border_width_pt,
        margin_mm: printer.margin_mm,
        print_scale: printer.print_scale,
        line_height_pct: printer.line_height_pct,
    }
    .sanitized()
}

async fn probe_driver_for_name(name: &str) -> Option<DriverPaperMetrics> {
    let trimmed = name.trim().to_string();
    if trimmed.is_empty() {
        return None;
    }
    tokio::task::spawn_blocking(move || probe_system_printer_driver_metrics(&trimmed))
        .await
        .ok()
        .flatten()
}

async fn resolve_effective_profile(
    printer: &PrinterRow,
) -> (PrinterProfile, Option<DriverPaperMetrics>) {
    let driver_metrics = if printer.connection_type == "windows_spooler" {
        probe_driver_for_name(&printer.target).await
    } else {
        None
    };

    let layout = if printer.auto_layout {
        if let Some(ref metrics) = driver_metrics {
            layout_from_driver_metrics(metrics, &printer.printer_kind)
        } else {
            to_layout_settings(printer)
        }
    } else {
        to_layout_settings(printer)
    };

    let profile = PrinterProfile {
        name: printer.name.clone(),
        paper_width_mm: layout.paper_width_mm,
        auto_cut: printer.auto_cut,
        open_cash_drawer: printer.open_cash_drawer,
        codepage: u8::try_from(printer.codepage.clamp(0, 255)).unwrap_or(0),
        copies: u8::try_from(printer.copies.clamp(1, 5)).unwrap_or(1),
        layout,
    };

    (profile, driver_metrics)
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
    layout: PrinterLayoutSettings,
    driver_metrics: Option<DriverPaperMetrics>,
    job_type: &'a str,
    reference_id: Option<i64>,
    rendered: RenderedPrintJob,
    open_drawer_after_html: bool,
    document_title: String,
}

async fn dispatch_and_log(
    state: &AppState,
    pool: &sqlx::PgPool,
    spec: DispatchJobSpec<'_>,
) -> Result<PrintDispatchResponse, ApiError> {
    let conn_type = PrinterConnectionType::from_str(&spec.printer.connection_type)
        .map_err(|e| ApiError::Unprocessable(e.to_string()))?;
    let print_mode = PrinterPrintMode::from_str(&spec.printer.print_mode)
        .map_err(|e| ApiError::Unprocessable(e.to_string()))?;
    let copies = u8::try_from(spec.printer.copies.clamp(1, 5)).unwrap_or(1);
    let prefix_len = spec.rendered.escpos_bytes.len().min(32);
    let hex_prefix = hex::encode(&spec.rendered.escpos_bytes[..prefix_len]);

    let dispatch_result = match (
        conn_type,
        print_mode,
        spec.rendered.html_document.as_deref(),
    ) {
        (PrinterConnectionType::WindowsSpooler, PrinterPrintMode::HtmlSilent, Some(html))
            if spec.job_type != "drawer_kick" =>
        {
            if let Some(backend) = state.html_printer.as_ref() {
                let res = backend
                    .print_html(HtmlPrintRequest {
                        printer_name: spec.printer.target.clone(),
                        html: html.to_string(),
                        paper_width_mm: spec.layout.paper_width_mm,
                        printable_width_mm: spec.layout.printable_width_mm,
                        print_scale: spec.layout.print_scale,
                        copies,
                        document_title: spec.document_title.clone(),
                        driver_metrics: spec.driver_metrics,
                    })
                    .await;
                if res.is_ok() && spec.open_drawer_after_html {
                    let kick = build_cash_drawer_kick();
                    let _ = dispatch_escpos(
                        PrinterConnectionType::WindowsSpooler,
                        &spec.printer.target,
                        &kick.escpos_bytes,
                        1,
                    )
                    .await;
                }
                res
            } else {
                Err(PrinterError::UnsupportedPlatform(
                    "محرك الطباعة الصامت المدمج متاح عند تشغيل تطبيق سطح المكتب InjezlyCafe.exe فقط (أو بدّل وضع الطابعة إلى ESC/POS خام)".to_string(),
                ))
            }
        }
        _ => {
            dispatch_escpos(
                conn_type,
                &spec.printer.target,
                &spec.rendered.escpos_bytes,
                copies,
            )
            .await
        }
    };

    match dispatch_result {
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
                print_mode: print_mode.as_str().to_string(),
                dispatched_hardware: outcome.dispatched_hardware,
                bytes_count: outcome.bytes_sent,
                escpos_hex_prefix: hex_prefix,
                preview_text: spec.rendered.preview_text,
                preview_html: spec.rendered.html_document,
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
    auth: AuthenticatedUser,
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
    let html_print_engine = state
        .html_printer
        .as_ref()
        .map(|b| b.backend_name())
        .unwrap_or("none");
    let html_print_available = state.html_printer.is_some();
    let backup_dir = match auth.0.role {
        UserRole::Owner | UserRole::BranchManager => state.backup_dir.to_string_lossy().to_string(),
        _ => String::new(),
    };
    Ok(Json(NodeInfoResponse {
        version: state.version,
        node_mode: state.node_mode,
        platform: std::env::consts::OS,
        bind_host: state.bind_host,
        bind_port: state.bind_port,
        preferred_port: state.preferred_port,
        lan_urls,
        backup_dir,
        uptime_seconds,
        html_print_engine,
        html_print_available,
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
    let detailed = tokio::task::spawn_blocking(discover_system_printers_detailed)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let printers: Vec<String> = detailed.iter().map(|d| d.name.clone()).collect();
    Ok(Json(SystemPrintersResponse {
        platform: std::env::consts::OS,
        printers,
        detailed,
    }))
}

pub async fn post_create_printer(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<PrinterUpsertRequest>,
) -> Result<(StatusCode, Json<PrinterRow>), ApiError> {
    require_printer_admin(&auth)?;
    let conn = PrinterConnectionType::from_str(&payload.connection_type)
        .map_err(|e| ApiError::Unprocessable(e.to_string()))?;
    cafe_printer::validate_printer_target(conn, &payload.target)
        .map_err(|e| ApiError::Unprocessable(e.to_string()))?;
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
    let conn = PrinterConnectionType::from_str(&payload.connection_type)
        .map_err(|e| ApiError::Unprocessable(e.to_string()))?;
    cafe_printer::validate_printer_target(conn, &payload.target)
        .map_err(|e| ApiError::Unprocessable(e.to_string()))?;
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
    let (profile, driver_metrics) = resolve_effective_profile(&printer).await;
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
            layout: profile.layout,
            driver_metrics,
            job_type: "test_slip",
            reference_id: Some(printer.id),
            rendered,
            open_drawer_after_html: false,
            document_title: format!("Printer Test - {}", printer.name),
        },
    )
    .await?;
    Ok(Json(res))
}

async fn load_print_template_from_db(pool: &sqlx::PgPool) -> PrintTemplateSettings {
    get_print_settings(pool)
        .await
        .map(|s| parse_template_or_default(&s.print_template_json))
        .unwrap_or_default()
}

pub async fn get_cashier_print_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
) -> Result<Json<PrintSettingsApiPayload>, ApiError> {
    require_receipt_read_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let effective_branch_id = match auth.0.role {
        UserRole::Owner => query.branch_id,
        _ => auth.0.branch_id.or(query.branch_id),
    };
    let data = get_print_settings_for_branch(pool, effective_branch_id).await?;
    Ok(Json(data.into()))
}

pub async fn post_cashier_print_settings(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Query(query): Query<BranchQuery>,
    Json(payload): Json<PrintSettingsApiPayload>,
) -> Result<Json<PrintSettingsApiPayload>, ApiError> {
    require_printer_admin(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let effective_branch_id = match auth.0.role {
        UserRole::Owner => query.branch_id,
        _ => auth.0.branch_id.or(query.branch_id),
    };
    let template_sanitized = payload.template.sanitized();
    let template_json = serde_json::to_string(&template_sanitized)
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    let updated = update_print_settings_for_branch(
        pool,
        effective_branch_id,
        auth.0.id,
        CashierPrintSettingsPayload {
            cafe_name: payload.cafe_name,
            receipt_footer: payload.receipt_footer,
            cafe_logo: payload.cafe_logo,
            logo_size: payload.logo_size,
            qr_code_url: payload.qr_code_url,
            barista_workflow_mode: payload.barista_workflow_mode,
            auto_print_customer_receipt: payload.auto_print_customer_receipt,
            auto_print_kitchen_ticket: payload.auto_print_kitchen_ticket,
            barista_enable_keyboard_bump: payload.barista_enable_keyboard_bump,
            barista_enable_double_tap_bump: payload.barista_enable_double_tap_bump,
            barista_auto_clear_minutes: payload.barista_auto_clear_minutes,
            print_template_json: template_json,
        },
    )
    .await?;

    let _ = log_activity(
        pool,
        auth.0.id,
        "تحديث إعدادات وتصميم الفاتورة والطباعة",
        Some("تحديث إعدادات الطباعة وقالب الفاتورة من شاشة الكاشير"),
        None,
    )
    .await;
    state
        .realtime
        .publish_global("settings_updated", 0, Some("updated"))
        .await;

    Ok(Json(updated.into()))
}

async fn build_receipt_document_from_db(
    pool: &sqlx::PgPool,
    branch_id: i64,
    invoice_id: i64,
    lang: &str,
) -> Result<ReceiptDocument, ApiError> {
    let is_en = lang.trim().eq_ignore_ascii_case("en");
    let receipt = get_invoice_receipt(pool, branch_id, invoice_id).await?;
    let qr_url = get_qr_code_url(pool).await.unwrap_or_default();
    let template = load_print_template_from_db(pool).await;
    let order_item_notes: Vec<Option<String>> = if let Some(oid) = receipt.invoice.order_id {
        sqlx::query_scalar("SELECT notes FROM order_items WHERE order_id = $1 ORDER BY id ASC")
            .bind(oid)
            .fetch_all(pool)
            .await
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let (created_date_display, created_time_display) =
        format_time_for_receipt(receipt.invoice.created_at, &receipt.time_format);
    let payment_method_display = cafe_db::owner_repo::get_branch_settings(pool, branch_id)
        .await
        .ok()
        .and_then(|cfg| {
            cfg.payment_methods
                .into_iter()
                .find(|m| m.code == receipt.invoice.payment_method)
                .map(|m| if is_en { m.label_en } else { m.label_ar })
        })
        .unwrap_or_else(|| receipt.invoice.payment_method.clone());

    Ok(ReceiptDocument {
        invoice_id: receipt.invoice.id,
        daily_order_number: receipt.invoice.daily_order_number,
        cafe_name: receipt.cafe_name,
        cafe_logo: receipt.cafe_logo,
        logo_size: receipt.logo_size,
        branch_name: receipt.branch_name,
        branch_address: receipt.branch_address,
        branch_phone: receipt.branch_phone,
        cashier_name: receipt.invoice.cashier_name,
        payment_method: payment_method_display,
        order_type: receipt.order_type,
        table_number: receipt.table_number,
        waiter_name: receipt.waiter_name,
        customer_name: receipt.customer_name,
        customer_phone: receipt.customer_phone,
        customer_address: receipt.customer_address,
        driver_name: receipt.driver_name,
        is_manual_invoice: receipt.invoice.order_id.is_none(),
        created_at_display: receipt
            .invoice
            .created_at
            .with_timezone(&Local)
            .format("%Y-%m-%d %H:%M")
            .to_string(),
        created_date_display,
        created_time_display,
        subtotal: receipt.invoice.amount,
        discount: receipt.invoice.discount,
        tax_rate: receipt.invoice.tax_rate,
        tax_amount: receipt.invoice.tax_amount,
        service_charge: receipt.invoice.service_charge,
        service_charge_rate: receipt.invoice.service_charge_rate,
        final_amount: receipt.invoice.final_amount,
        amount_paid: receipt.invoice.amount_paid,
        change_amount: receipt.invoice.change_amount,
        currency_symbol: receipt.currency_symbol,
        receipt_footer: receipt.receipt_footer,
        qr_code_url: qr_url,
        items: receipt
            .items
            .into_iter()
            .enumerate()
            .map(|(idx, item)| ReceiptLineItem {
                product_name: item.product_name,
                quantity: item.quantity,
                unit_price: item.price,
                line_total: item.total,
                notes: order_item_notes.get(idx).cloned().flatten(),
                modifiers: item
                    .modifiers_text
                    .unwrap_or_default()
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect(),
            })
            .collect(),
        template,
        lang: if is_en {
            "en".to_string()
        } else {
            "ar".to_string()
        },
    })
}

async fn build_kitchen_document_from_db(
    pool: &sqlx::PgPool,
    branch_id: i64,
    order_id: i64,
    lang: &str,
) -> Result<KitchenTicketDocument, ApiError> {
    let ticket = get_kds_ticket_by_order_id(pool, branch_id, order_id).await?;
    let branch_name = get_branch_name(pool, branch_id).await?;
    let template = load_print_template_from_db(pool).await;
    let settings = get_owner_settings(pool).await.ok();
    let cafe_name = settings
        .as_ref()
        .map(|s| s.cafe_name.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "injezly cafe".to_string());
    let receipt_footer = settings
        .as_ref()
        .map(|s| s.receipt_footer.clone())
        .unwrap_or_default();
    let time_format = settings
        .as_ref()
        .map(|s| s.time_format.as_str())
        .unwrap_or("12");

    let staff_names: Option<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT w.name, c.name
         FROM orders o
         LEFT JOIN users w ON w.id = o.waiter_id
         LEFT JOIN users c ON c.id = o.cashier_id
         WHERE o.id = $1
         LIMIT 1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await
    .map_err(cafe_db::pos_repo::PosRepoError::Database)?;

    let staff_name = match staff_names {
        Some((waiter_name, cashier_name)) => {
            if ticket.order.order_type == "dine_in" {
                waiter_name.or(cashier_name)
            } else {
                cashier_name.or(waiter_name)
            }
        }
        None => None,
    };

    let (created_date_display, created_time_display) =
        format_time_for_receipt(ticket.order.created_at, time_format);
    let has_done = ticket
        .items
        .iter()
        .any(|it| matches!(it.status.as_str(), "ready" | "delivered" | "completed"));
    let has_pending = ticket
        .items
        .iter()
        .any(|it| matches!(it.status.as_str(), "pending" | "preparing"));
    let is_modified = ticket.order.needs_kitchen_attention || (has_done && has_pending);

    Ok(KitchenTicketDocument {
        order_id: ticket.order.id,
        daily_order_number: ticket.order.daily_order_number,
        cafe_name,
        branch_name,
        order_type: ticket.order.order_type,
        order_status: ticket.order.status,
        table_number: ticket.order.table_number,
        staff_name,
        customer_name: ticket.order.customer_name,
        notes: ticket.order.notes,
        receipt_footer,
        created_at_display: ticket
            .order
            .created_at
            .with_timezone(&Local)
            .format("%H:%M:%S")
            .to_string(),
        created_date_display,
        created_time_display,
        is_modified,
        items: ticket
            .items
            .into_iter()
            .map(|item| {
                let is_already_done = is_modified
                    && matches!(item.status.as_str(), "ready" | "delivered" | "completed");
                let is_new = is_modified && matches!(item.status.as_str(), "pending" | "preparing");
                KitchenTicketLineItem {
                    category_name: item.category_name,
                    product_name: item.product_name,
                    variant_size: item.variant_size,
                    quantity: item.quantity,
                    notes: item.notes,
                    modifiers: item
                        .modifiers
                        .into_iter()
                        .map(|m| m.modifier_name)
                        .collect(),
                    is_new,
                    is_already_done,
                }
            })
            .collect(),
        template,
        lang: normalize_print_lang(Some(lang)),
    })
}

#[allow(clippy::too_many_arguments)]
async fn dispatch_receipt_with_printer(
    state: &AppState,
    pool: &sqlx::PgPool,
    branch_id: i64,
    user_id: i64,
    invoice_id: i64,
    printer: &PrinterRow,
    open_drawer: Option<bool>,
    lang: &str,
) -> Result<PrintDispatchResponse, ApiError> {
    let doc = build_receipt_document_from_db(pool, branch_id, invoice_id, lang).await?;
    let (profile, driver_metrics) = resolve_effective_profile(printer).await;
    let rendered = build_receipt_escpos(&doc, &profile, open_drawer);
    let should_open_drawer = open_drawer.unwrap_or(printer.open_cash_drawer);
    let doc_title = if lang.eq_ignore_ascii_case("en") {
        format!("Receipt #{invoice_id}")
    } else {
        format!("فاتورة #{invoice_id}")
    };
    dispatch_and_log(
        state,
        pool,
        DispatchJobSpec {
            branch_id,
            user_id,
            printer,
            layout: profile.layout,
            driver_metrics,
            job_type: "receipt",
            reference_id: Some(invoice_id),
            rendered,
            open_drawer_after_html: should_open_drawer,
            document_title: doc_title,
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
    lang: &str,
) -> Result<PrintDispatchResponse, ApiError> {
    let doc = build_kitchen_document_from_db(pool, branch_id, order_id, lang).await?;
    let (profile, driver_metrics) = resolve_effective_profile(printer).await;
    let rendered = build_kitchen_ticket_escpos(&doc, &profile);
    let doc_title = if lang.eq_ignore_ascii_case("en") {
        format!("Kitchen Order #{order_id}")
    } else {
        format!("طلب للمطبخ #{order_id}")
    };
    dispatch_and_log(
        state,
        pool,
        DispatchJobSpec {
            branch_id,
            user_id,
            printer,
            layout: profile.layout,
            driver_metrics,
            job_type: "kitchen_ticket",
            reference_id: Some(order_id),
            rendered,
            open_drawer_after_html: false,
            document_title: doc_title,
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
    let settings = get_workflow_settings(pool, Some(branch_id))
        .await
        .unwrap_or_default();
    if !settings.auto_print_customer_receipt {
        return;
    }
    if let Ok(Some(printer)) = resolve_default_printer(pool, branch_id, "receipt").await {
        if printer.is_active {
            let _ = dispatch_receipt_with_printer(
                state, pool, branch_id, user_id, invoice_id, &printer, None, "ar",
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
    let settings = get_workflow_settings(pool, Some(branch_id))
        .await
        .unwrap_or_default();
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
                state, pool, branch_id, user_id, order_id, &printer, "ar",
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

    let lang = normalize_print_lang(req.lang.as_deref());
    let res = dispatch_receipt_with_printer(
        &state,
        pool,
        branch_id,
        auth.0.id,
        invoice_id,
        &printer,
        req.open_drawer,
        &lang,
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

    let lang = normalize_print_lang(req.lang.as_deref());
    let res = dispatch_kitchen_ticket_with_printer(
        &state, pool, branch_id, auth.0.id, order_id, &printer, &lang,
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
            layout: to_layout_settings(&printer),
            driver_metrics: None,
            job_type: "drawer_kick",
            reference_id: None,
            rendered,
            open_drawer_after_html: false,
            document_title: "Cash Drawer Kick".to_string(),
        },
    )
    .await?;

    let details = format!("فرع #{branch_id} | فتح درج النقدية عبر: {}", printer.name);
    let _ = log_activity(pool, auth.0.id, "فتح درج النقدية", Some(&details), None).await;

    Ok(Json(res))
}

pub async fn post_preview_printer_layout(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Json(payload): Json<PreviewLayoutRequest>,
) -> Result<Json<PrintHtmlPreviewResponse>, ApiError> {
    require_printer_admin(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, payload.branch_id)?;
    let saved_print_settings = get_print_settings(pool).await.ok();
    let cafe_name = saved_print_settings
        .as_ref()
        .map(|s| s.cafe_name.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "injezly cafe".to_string());
    let branch_meta: Option<(String, String, Option<String>)> =
        sqlx::query_as("SELECT name, address, phone FROM branches WHERE id = $1 LIMIT 1")
            .bind(branch_id)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();
    let (branch_name, branch_address, branch_phone) = match branch_meta {
        Some((n, addr, ph)) => (n, addr, ph),
        None => (
            get_branch_name(pool, branch_id)
                .await
                .unwrap_or_else(|_| "الفرع الرئيسي".to_string()),
            "شارع التحرير الرئيسي".to_string(),
            Some("01000000000".to_string()),
        ),
    };

    let printer_name = payload
        .printer_name
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    let driver_metrics = probe_driver_for_name(&printer_name).await;
    let effective_layout = if payload.auto_layout {
        if let Some(ref metrics) = driver_metrics {
            layout_from_driver_metrics(
                metrics,
                payload.printer_kind.as_deref().unwrap_or("thermal_80"),
            )
        } else {
            payload.layout.sanitized()
        }
    } else {
        payload.layout.sanitized()
    };

    let template = payload.template.map(|t| t.sanitized()).unwrap_or_else(|| {
        saved_print_settings
            .as_ref()
            .map(|s| parse_template_or_default(&s.print_template_json))
            .unwrap_or_default()
    });
    let cafe_logo = payload
        .cafe_logo
        .or_else(|| saved_print_settings.as_ref().map(|s| s.cafe_logo.clone()))
        .unwrap_or_default();
    let logo_size = payload
        .logo_size
        .or_else(|| saved_print_settings.as_ref().map(|s| s.logo_size.clone()))
        .unwrap_or_else(|| "medium".to_string());
    let qr_code_url = payload
        .qr_code_url
        .or_else(|| saved_print_settings.as_ref().map(|s| s.qr_code_url.clone()))
        .unwrap_or_default();
    let receipt_footer = payload
        .receipt_footer
        .or_else(|| {
            saved_print_settings
                .as_ref()
                .map(|s| s.receipt_footer.clone())
        })
        .unwrap_or_default();

    let lang = normalize_print_lang(payload.lang.as_deref());
    let html = build_sample_preview_html_with_settings(
        &payload.sample_type,
        &effective_layout,
        &cafe_name,
        &branch_name,
        SamplePreviewSettings {
            template: &template,
            cafe_logo: &cafe_logo,
            logo_size: &logo_size,
            qr_code_url: &qr_code_url,
            receipt_footer: &receipt_footer,
            branch_address: &branch_address,
            branch_phone: branch_phone.as_deref(),
            lang: &lang,
        },
    );
    let title = if payload.sample_type.trim() == "kitchen" {
        if lang == "en" {
            "Kitchen Ticket Preview".to_string()
        } else {
            "معاينة بون المطبخ / الباريستا".to_string()
        }
    } else if lang == "en" {
        "Customer Receipt Preview".to_string()
    } else {
        "معاينة فاتورة العميل".to_string()
    };

    let mut pdf_base64: Option<String> = None;
    let mut preview_engine: &'static str = "html-fallback";
    if let Some(backend) = state.html_printer.as_ref() {
        let req = HtmlPrintRequest {
            printer_name,
            html: html.clone(),
            paper_width_mm: effective_layout.paper_width_mm,
            printable_width_mm: effective_layout.printable_width_mm,
            print_scale: effective_layout.print_scale,
            copies: 1,
            document_title: title.clone(),
            driver_metrics: driver_metrics.clone(),
        };
        if let Ok(pdf_bytes) = backend.render_pdf_preview(req).await {
            if !pdf_bytes.is_empty() {
                pdf_base64 = Some(encode_base64(&pdf_bytes));
                preview_engine = "webview2-driver-pdf";
            }
        }
    }

    Ok(Json(PrintHtmlPreviewResponse {
        html,
        paper_width_mm: effective_layout.paper_width_mm,
        title,
        pdf_base64,
        preview_engine,
        driver_metrics,
        applied_layout: Some(effective_layout),
    }))
}

pub async fn get_receipt_print_html(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(invoice_id): Path<i64>,
    Query(query): Query<PrintHtmlQuery>,
) -> Result<Json<PrintHtmlPreviewResponse>, ApiError> {
    require_receipt_read_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let lang = normalize_print_lang(query.lang.as_deref());
    let doc = build_receipt_document_from_db(pool, branch_id, invoice_id, &lang).await?;
    let default_printer = resolve_default_printer(pool, branch_id, "receipt").await?;
    let layout = match query.paper_width_mm {
        Some(w) if (40..=250).contains(&w) => PrinterLayoutSettings::for_paper_width(w),
        _ => default_printer
            .as_ref()
            .map(to_layout_settings)
            .unwrap_or_else(|| PrinterLayoutSettings::for_paper_width(80)),
    };
    let paper_width_mm = layout.paper_width_mm;
    let raw_html = build_receipt_html_with_layout(&doc, &layout);
    let html = if lang == "en" {
        raw_html
    } else {
        let numeral_system = get_branch_settings(pool, branch_id)
            .await
            .map(|s| s.numeral_system)
            .unwrap_or_else(|_| "western".to_string());
        localize_html_body_numerals(&raw_html, &numeral_system)
    };
    Ok(Json(PrintHtmlPreviewResponse {
        html,
        paper_width_mm,
        title: if lang == "en" {
            format!("Receipt #{invoice_id}")
        } else {
            format!("فاتورة #{invoice_id}")
        },
        pdf_base64: None,
        preview_engine: "html-fallback",
        driver_metrics: None,
        applied_layout: Some(layout),
    }))
}

pub async fn get_kitchen_print_html(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(order_id): Path<i64>,
    Query(query): Query<PrintHtmlQuery>,
) -> Result<Json<PrintHtmlPreviewResponse>, ApiError> {
    require_kitchen_read_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let lang = normalize_print_lang(query.lang.as_deref());
    let doc = build_kitchen_document_from_db(pool, branch_id, order_id, &lang).await?;
    let default_printer = resolve_default_printer(pool, branch_id, "kitchen").await?;
    let layout = match query.paper_width_mm {
        Some(w) if (40..=250).contains(&w) => PrinterLayoutSettings::for_paper_width(w),
        _ => default_printer
            .as_ref()
            .map(to_layout_settings)
            .unwrap_or_else(|| PrinterLayoutSettings::for_paper_width(80)),
    };
    let paper_width_mm = layout.paper_width_mm;
    let raw_html = build_kitchen_ticket_html_with_layout(&doc, &layout);
    let html = if lang == "en" {
        raw_html
    } else {
        let numeral_system = get_branch_settings(pool, branch_id)
            .await
            .map(|s| s.numeral_system)
            .unwrap_or_else(|_| "western".to_string());
        localize_html_body_numerals(&raw_html, &numeral_system)
    };
    let title_num = doc.daily_order_number.map(i64::from).unwrap_or(order_id);
    Ok(Json(PrintHtmlPreviewResponse {
        html,
        paper_width_mm,
        title: if lang == "en" {
            format!("Kitchen Order #{title_num}")
        } else {
            format!("طلب للمطبخ #{title_num}")
        },
        pdf_base64: None,
        preview_engine: "html-fallback",
        driver_metrics: None,
        applied_layout: Some(layout),
    }))
}

async fn build_shift_report_document_from_db(
    pool: &sqlx::PgPool,
    branch_id: i64,
    shift_id: i64,
    lang: &str,
) -> Result<ShiftReportDocument, ApiError> {
    let report = get_shift_full_report(pool, branch_id, shift_id).await?;
    let time_format = get_pos_config(pool)
        .await
        .map(|c| c.time_format)
        .unwrap_or_else(|_| "12".to_string());

    let (open_d, open_t) = format_time_for_receipt(report.shift.opened_at, &time_format);
    let opened_at_display = format!("{open_d} {open_t}");
    let closed_at_display = report.shift.closed_at.map(|ts| {
        let (d, t) = format_time_for_receipt(ts, &time_format);
        format!("{d} {t}")
    });

    Ok(ShiftReportDocument {
        shift_id: report.shift.id,
        cafe_name: report.cafe_name,
        branch_name: report.branch_name,
        branch_address: report.branch_address,
        branch_phone: report.branch_phone,
        cashier_name: report.shift.cashier_name,
        status: report.shift.status,
        opened_at_display,
        closed_at_display,
        currency_symbol: report.currency_symbol,
        opening_cash: report.shift.opening_cash,
        closing_cash: report.shift.closing_cash,
        expected_cash: report.shift.expected_cash,
        cash_variance: report.shift.cash_variance,
        opening_notes: report.shift.opening_notes,
        closing_notes: report.shift.closing_notes,
        completed_invoices: report.completed_invoices,
        cancelled_invoices: report.cancelled_invoices,
        gross_subtotal: report.gross_subtotal,
        total_discounts: report.total_discounts,
        total_tax: report.total_tax,
        total_service_charge: report.total_service_charge,
        net_sales: report.net_sales,
        cash_sales: report.cash_sales,
        card_sales: report.card_sales,
        bank_transfer_sales: report.bank_transfer_sales,
        other_sales: report.other_sales,
        open_orders: report.open_orders,
        cancelled_orders: report.cancelled_orders,
        total_orders: report.total_orders,
        by_order_type: report
            .by_order_type
            .into_iter()
            .map(|r| ShiftReportOrderTypeItem {
                order_type: r.order_type,
                orders_count: r.orders_count,
                sales_total: r.sales_total,
            })
            .collect(),
        top_products: report
            .top_products
            .into_iter()
            .map(|p| ShiftReportProductItem {
                product_name: p.product_name,
                quantity_sold: p.quantity_sold,
                revenue: p.revenue,
            })
            .collect(),
        drivers_summary: report
            .drivers_summary
            .into_iter()
            .map(|d| ShiftReportDriverItem {
                driver_name: d.driver_name,
                orders_count: d.orders_count,
                paid_total: d.paid_total,
                unpaid_total: d.unpaid_total,
            })
            .collect(),
        invoices: report
            .invoices
            .into_iter()
            .map(|inv| {
                let (_, t) = format_time_for_receipt(inv.created_at, &time_format);
                ShiftReportInvoiceItem {
                    invoice_id: inv.id,
                    daily_order_number: inv.daily_order_number,
                    order_type: inv.order_type,
                    final_amount: inv.final_amount,
                    payment_method: inv.payment_method,
                    status: inv.status,
                    driver_name: inv.driver_name,
                    created_time_display: t,
                }
            })
            .collect(),
        lang: normalize_print_lang(Some(lang)),
    })
}

async fn resolve_shift_printer_optional(
    pool: &sqlx::PgPool,
    branch_id: i64,
    printer_id: Option<i64>,
    want_a4: bool,
) -> Result<Option<PrinterRow>, ApiError> {
    if let Some(pid) = printer_id {
        let p = get_branch_printer(pool, branch_id, pid).await?;
        if !p.is_active {
            return Err(ApiError::Unprocessable(
                "الطابعة المحددة معطلة حالياً".to_string(),
            ));
        }
        return Ok(Some(p));
    }

    if want_a4 {
        let printers = list_branch_printers(pool, branch_id).await?;
        if let Some(a4) = printers
            .into_iter()
            .find(|p| p.is_active && (p.printer_kind == "a4_office" || p.paper_width_mm >= 140))
        {
            return Ok(Some(a4));
        }
    }

    Ok(resolve_default_printer(pool, branch_id, "receipt").await?)
}

pub async fn get_shift_report_print_html(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(shift_id): Path<i64>,
    Query(query): Query<ShiftReportHtmlQuery>,
) -> Result<Json<PrintHtmlPreviewResponse>, ApiError> {
    require_receipt_read_operator(&auth)?;
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, query.branch_id)?;
    let lang = normalize_print_lang(query.lang.as_deref());
    let doc = build_shift_report_document_from_db(pool, branch_id, shift_id, &lang).await?;
    let want_a4 = query
        .format
        .as_deref()
        .is_some_and(|f| f.trim().eq_ignore_ascii_case("a4"));

    let printer =
        resolve_shift_printer_optional(pool, branch_id, query.printer_id, want_a4).await?;

    let (layout, driver_metrics, printer_name) = if want_a4 {
        if let Some(ref p) = printer {
            if p.printer_kind == "a4_office" || p.paper_width_mm >= 140 {
                let (profile, dm) = resolve_effective_profile(p).await;
                (profile.layout, dm, p.target.clone())
            } else {
                (
                    PrinterLayoutSettings::for_paper_width(210),
                    None,
                    String::new(),
                )
            }
        } else {
            (
                PrinterLayoutSettings::for_paper_width(210),
                None,
                String::new(),
            )
        }
    } else if let Some(ref p) = printer {
        let (profile, dm) = resolve_effective_profile(p).await;
        (profile.layout, dm, p.target.clone())
    } else {
        (
            PrinterLayoutSettings::for_paper_width(80),
            None,
            String::new(),
        )
    };

    let raw_html = build_shift_report_html_with_layout(&doc, &layout);
    let html = if lang == "en" {
        raw_html
    } else {
        let numeral_system = get_branch_settings(pool, branch_id)
            .await
            .map(|s| s.numeral_system)
            .unwrap_or_else(|_| "western".to_string());
        localize_html_body_numerals(&raw_html, &numeral_system)
    };
    let title = if lang == "en" {
        if want_a4 {
            format!("Shift Report #{shift_id} (A4)")
        } else {
            format!("Shift Report #{shift_id}")
        }
    } else if want_a4 {
        format!("تقرير الوردية #{shift_id} (A4)")
    } else {
        format!("تقرير الوردية #{shift_id}")
    };

    let mut pdf_base64: Option<String> = None;
    let mut preview_engine: &'static str = "html-fallback";
    if let Some(backend) = state.html_printer.as_ref() {
        let req = HtmlPrintRequest {
            printer_name,
            html: html.clone(),
            paper_width_mm: layout.paper_width_mm,
            printable_width_mm: layout.printable_width_mm,
            print_scale: layout.print_scale,
            copies: 1,
            document_title: title.clone(),
            driver_metrics: driver_metrics.clone(),
        };
        if let Ok(pdf_bytes) = backend.render_pdf_preview(req).await {
            if !pdf_bytes.is_empty() {
                pdf_base64 = Some(encode_base64(&pdf_bytes));
                preview_engine = "webview2-driver-pdf";
            }
        }
    }

    Ok(Json(PrintHtmlPreviewResponse {
        html,
        paper_width_mm: layout.paper_width_mm,
        title,
        pdf_base64,
        preview_engine,
        driver_metrics,
        applied_layout: Some(layout),
    }))
}

pub async fn post_print_shift_report(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(shift_id): Path<i64>,
    body: Option<Json<ShiftReportPrintRequest>>,
) -> Result<Json<PrintDispatchResponse>, ApiError> {
    require_pos_print_operator(&auth)?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let pool = state.db.as_ref().ok_or(ApiError::DatabaseUnavailable)?;
    let branch_id = resolve_branch_scope(&auth, req.branch_id)?;
    let want_a4 = req
        .format
        .as_deref()
        .is_some_and(|f| f.trim().eq_ignore_ascii_case("a4"));

    let printer = resolve_shift_printer_optional(pool, branch_id, req.printer_id, want_a4)
        .await?
        .ok_or_else(|| {
            ApiError::NotFound(
                "لا توجد طابعة مفعلة لهذا الفرع. أضف طابعة أولاً من شاشة الطابعات.".to_string(),
            )
        })?;

    let lang = normalize_print_lang(req.lang.as_deref());
    let doc = build_shift_report_document_from_db(pool, branch_id, shift_id, &lang).await?;
    let (mut profile, driver_metrics) = resolve_effective_profile(&printer).await;
    if want_a4 && profile.paper_width_mm < 140 {
        profile.layout = PrinterLayoutSettings::for_paper_width(210);
        profile.paper_width_mm = 210;
    }

    let rendered = render_shift_report(&doc, &profile);
    let res = dispatch_and_log(
        &state,
        pool,
        DispatchJobSpec {
            branch_id,
            user_id: auth.0.id,
            printer: &printer,
            layout: profile.layout,
            driver_metrics,
            job_type: "shift_report",
            reference_id: Some(shift_id),
            rendered,
            open_drawer_after_html: false,
            document_title: format!("تقرير الوردية #{shift_id}"),
        },
    )
    .await?;

    Ok(Json(res))
}
