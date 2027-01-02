pub mod approvals;
pub mod auth;
pub mod diagnostics;
pub mod error;
pub mod excel;
pub mod manager;
pub mod menu_import;
pub mod ops;
pub mod owner;
pub mod pos;
pub mod printing;
pub mod rate_limit;
pub mod realtime;
pub mod remote_access;
pub mod updater;

use crate::rate_limit::LoginRateLimiter;
use crate::realtime::RealtimeHub;
use axum::{
    extract::{DefaultBodyLimit, State},
    http::{HeaderValue, StatusCode},
    routing::{get, post},
    Json, Router,
};
use cafe_domain::{
    InventoryChangeType, InvoiceStatus, OrderStatus, OrderType, PaymentMethod, ReservationStatus,
    ServiceChargeType, TableRequestStatus, TableStatus, UnitDefinition, UserRole,
    MEASUREMENT_UNITS,
};
use serde::Serialize;
use sqlx::PgPool;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower_http::{
    compression::CompressionLayer,
    cors::{AllowHeaders, AllowMethods, AllowOrigin, CorsLayer},
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeaderLayer,
    trace::TraceLayer,
};

#[derive(Debug, Clone)]
pub struct ClockRuntimeState {
    pub boot_wall_unix: i64,
    pub boot_mono: std::time::Instant,
    pub last_ntp_utc: Option<(std::time::Instant, i64)>,
    pub last_verdict: cafe_security::clock::ClockVerdict,
    pub forward_limit_secs: i64,
    pub test_now_unix_override: Option<i64>,
    pub test_live_drift_override: Option<i64>,
}

impl Default for ClockRuntimeState {
    fn default() -> Self {
        Self {
            boot_wall_unix: chrono::Utc::now().timestamp(),
            boot_mono: std::time::Instant::now(),
            last_ntp_utc: None,
            last_verdict: cafe_security::clock::ClockVerdict::Valid,
            forward_limit_secs: cafe_security::clock::OFFLINE_FORWARD_JUMP_MAX_SECS,
            test_now_unix_override: None,
            test_live_drift_override: None,
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: Option<PgPool>,
    pub db_error: Option<String>,
    pub db_error_code: Option<String>,
    pub db_source: Option<String>,
    pub db_fix_ar: Option<String>,
    pub db_fix_en: Option<String>,
    pub version: &'static str,
    pub activation_salt: String,
    pub is_production: bool,
    pub login_limiter: Arc<LoginRateLimiter>,
    pub realtime: Arc<RealtimeHub>,
    pub backup_dir: PathBuf,
    pub install_dir: PathBuf,
    pub data_dir: PathBuf,
    pub updates_dir: PathBuf,
    pub license_public_key: [u8; 32],
    pub use_external_anchors: bool,
    pub clock_runtime: Arc<RwLock<ClockRuntimeState>>,
    pub hw_cache: Arc<
        RwLock<
            Option<(
                std::time::Instant,
                cafe_security::hardware::HardwareFingerprint,
            )>,
        >,
    >,
    pub restart_tx: Option<Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>>>,
    pub html_printer: Option<Arc<dyn cafe_printer::HtmlPrintBackend>>,
    pub node_mode: &'static str,
    pub bind_host: String,
    pub bind_port: u16,
    pub preferred_port: u16,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub instance_id: String,
    pub remote_policy_cache:
        Arc<RwLock<Option<(std::time::Instant, remote_access::CachedRemotePolicy)>>>,
}

impl AppState {
    pub fn new(
        db: Option<PgPool>,
        version: &'static str,
        activation_salt: String,
        is_production: bool,
    ) -> Self {
        let backup_dir = std::env::var("CAFE_BACKUP_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("injezly_cafe_backups"));
        let install_dir = cafe_security::hardware::default_install_dir();
        let data_dir = cafe_security::hardware::default_data_dir();
        let updates_dir = std::env::temp_dir().join("injezly_cafe_updates");
        Self {
            db,
            db_error: None,
            db_error_code: None,
            db_source: None,
            db_fix_ar: None,
            db_fix_en: None,
            version,
            activation_salt,
            is_production,
            login_limiter: Arc::new(LoginRateLimiter::default()),
            realtime: Arc::new(RealtimeHub::default()),
            backup_dir,
            install_dir,
            data_dir,
            updates_dir,
            license_public_key: cafe_security::license::default_public_key_bytes(),
            use_external_anchors: is_production,
            clock_runtime: Arc::new(RwLock::new(ClockRuntimeState::default())),
            hw_cache: Arc::new(RwLock::new(None)),
            restart_tx: None,
            html_printer: None,
            node_mode: "lan-server",
            bind_host: "0.0.0.0".to_string(),
            bind_port: 8080,
            preferred_port: 8080,
            started_at: chrono::Utc::now(),
            instance_id: {
                static INSTANCE_SEQ: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                let seq = INSTANCE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                format!(
                    "injezly-{}-{}-{}",
                    std::process::id(),
                    chrono::Utc::now().timestamp_millis(),
                    seq
                )
            },
            remote_policy_cache: Arc::new(RwLock::new(None)),
        }
    }

    pub fn with_db_error(mut self, err: Option<String>) -> Self {
        self.db_error = err;
        self
    }

    pub fn with_db_diagnostic(
        mut self,
        code: Option<String>,
        source: Option<String>,
        fix_ar: Option<String>,
        fix_en: Option<String>,
    ) -> Self {
        self.db_error_code = code;
        self.db_source = source;
        self.db_fix_ar = fix_ar;
        self.db_fix_en = fix_en;
        self
    }

    pub fn with_backup_dir(mut self, dir: PathBuf) -> Self {
        self.backup_dir = dir;
        self
    }

    pub fn with_update_paths(mut self, install_dir: PathBuf, updates_dir: PathBuf) -> Self {
        self.install_dir = install_dir;
        self.updates_dir = updates_dir;
        self
    }

    pub fn with_restart_trigger(
        mut self,
        tx: Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
    ) -> Self {
        self.restart_tx = Some(tx);
        self
    }

    pub fn with_html_printer(mut self, backend: Arc<dyn cafe_printer::HtmlPrintBackend>) -> Self {
        self.html_printer = Some(backend);
        self
    }

    pub fn with_node_meta(mut self, mode: &'static str, host: String, port: u16) -> Self {
        self.node_mode = mode;
        self.bind_host = host;
        self.bind_port = port;
        self
    }

    pub fn with_preferred_port(mut self, preferred_port: u16) -> Self {
        self.preferred_port = preferred_port;
        self
    }

    pub fn with_data_dir(mut self, dir: PathBuf) -> Self {
        self.data_dir = dir;
        self
    }

    pub fn with_license_public_key(mut self, pk: [u8; 32]) -> Self {
        self.license_public_key = pk;
        self
    }

    pub fn with_external_anchors(mut self, enabled: bool) -> Self {
        self.use_external_anchors = enabled;
        self
    }
}

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub version: &'static str,
    pub engine: &'static str,
    pub database: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database_error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_fix_ar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_fix_en: Option<String>,
}

#[derive(Serialize)]
pub struct EnumsResponse {
    pub user_roles: Vec<&'static str>,
    pub order_statuses: Vec<&'static str>,
    pub order_types: Vec<&'static str>,
    pub invoice_statuses: Vec<&'static str>,
    pub payment_methods: Vec<&'static str>,
    pub service_charge_types: Vec<&'static str>,
    pub table_statuses: Vec<&'static str>,
    pub table_request_statuses: Vec<&'static str>,
    pub reservation_statuses: Vec<&'static str>,
    pub inventory_change_types: Vec<&'static str>,
}

async fn health(State(state): State<AppState>) -> (StatusCode, Json<HealthResponse>) {
    let db_status = match &state.db {
        None => "unconfigured",
        Some(pool) => match cafe_db::check_health(pool).await {
            Ok(true) => "connected",
            _ => "disconnected",
        },
    };

    let code = if db_status == "disconnected" {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };

    let (database_error, database_error_code, database_source, suggested_fix_ar, suggested_fix_en) =
        if db_status == "connected" {
            (None, None, None, None, None)
        } else {
            (
                state.db_error.clone(),
                state.db_error_code.clone(),
                state.db_source.clone(),
                state.db_fix_ar.clone(),
                state.db_fix_en.clone(),
            )
        };

    (
        code,
        Json(HealthResponse {
            status: if code == StatusCode::OK {
                "ok"
            } else {
                "degraded"
            },
            service: "injezly-cafe-rust",
            version: state.version,
            engine: "postgresql",
            database: db_status,
            database_error,
            database_error_code,
            database_source,
            suggested_fix_ar,
            suggested_fix_en,
        }),
    )
}

async fn meta_enums() -> Json<EnumsResponse> {
    Json(EnumsResponse {
        user_roles: UserRole::ALL.iter().map(|v| v.as_str()).collect(),
        order_statuses: OrderStatus::ALL.iter().map(|v| v.as_str()).collect(),
        order_types: OrderType::ALL.iter().map(|v| v.as_str()).collect(),
        invoice_statuses: InvoiceStatus::ALL.iter().map(|v| v.as_str()).collect(),
        payment_methods: PaymentMethod::ALL.iter().map(|v| v.as_str()).collect(),
        service_charge_types: ServiceChargeType::ALL.iter().map(|v| v.as_str()).collect(),
        table_statuses: TableStatus::ALL.iter().map(|v| v.as_str()).collect(),
        table_request_statuses: TableRequestStatus::ALL.iter().map(|v| v.as_str()).collect(),
        reservation_statuses: ReservationStatus::ALL.iter().map(|v| v.as_str()).collect(),
        inventory_change_types: InventoryChangeType::ALL
            .iter()
            .map(|v| v.as_str())
            .collect(),
    })
}

async fn meta_units() -> Json<&'static [UnitDefinition]> {
    Json(&MEASUREMENT_UNITS)
}

pub fn api_routes() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/meta/enums", get(meta_enums))
        .route("/meta/units", get(meta_units))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        .route(
            "/auth/profile",
            get(auth::get_profile).post(auth::post_update_profile),
        )
        .route("/auth/change-password", post(auth::post_change_password))
        .route(
            "/system/activation",
            get(auth::get_activation_status).post(auth::post_activate),
        )
        .route("/system/clock/recheck", post(auth::post_clock_recheck))
        .route(
            "/system/display-preferences",
            get(owner::get_display_preferences),
        )
        .route(
            "/backups/schedule",
            get(owner::get_shared_backup_schedule).post(owner::post_shared_backup_schedule),
        )
        .route("/backups/list", get(owner::get_shared_backups_list))
        .route("/backups/run-now", post(owner::post_shared_run_backup_now))
        .route("/owner/license", get(auth::get_owner_license))
        .route("/owner/license/renew", post(auth::post_owner_license_renew))
        .route("/owner/ping", get(auth::owner_ping))
        .route("/branch/scope-check", get(auth::branch_scope_check))
        .route("/branches", get(auth::list_branches))
        .route("/pos/catalog", get(pos::get_catalog))
        .route("/pos/orders", get(pos::list_orders).post(pos::create_order))
        .route("/pos/orders/{id}", get(pos::get_order))
        .route("/pos/orders/{id}/edit", post(pos::edit_order))
        .route("/pos/orders/{id}/items", post(pos::add_order_items))
        .route(
            "/pos/orders/{id}/items/{item_id}/update",
            post(pos::update_order_item),
        )
        .route(
            "/pos/orders/{id}/items/{item_id}/remove",
            post(pos::remove_order_item),
        )
        .route("/pos/orders/{id}/pay", post(pos::pay_order))
        .route("/pos/orders/{id}/dispatch", post(pos::dispatch_delivery))
        .route(
            "/pos/orders/{id}/complete-delivery",
            post(pos::complete_prepaid_delivery),
        )
        .route("/pos/orders/{id}/driver", post(pos::update_order_driver))
        .route(
            "/pos/drivers",
            get(pos::list_drivers).post(pos::create_driver),
        )
        .route("/pos/drivers/{id}/update", post(pos::update_driver))
        .route(
            "/pos/drivers/{id}",
            axum::routing::delete(pos::delete_driver),
        )
        .route("/pos/orders/{id}/cancel", post(pos::cancel_order))
        .route("/pos/orders/{id}/restore", post(pos::restore_order))
        .route(
            "/pos/verify-manager",
            post(pos::verify_manager_authorization),
        )
        .route(
            "/approvals",
            get(approvals::list_approvals).post(approvals::create_approval),
        )
        .route("/approvals/{id}", get(approvals::get_approval))
        .route("/approvals/{id}/approve", post(approvals::approve_approval))
        .route("/approvals/{id}/reject", post(approvals::reject_approval))
        .route("/approvals/{id}/cancel", post(approvals::cancel_approval))
        .route("/pos/customers/search", get(pos::search_customers))
        .route("/pos/checkout", post(pos::direct_checkout))
        .route("/pos/invoices", get(pos::list_invoices))
        .route("/pos/invoices/{id}", get(pos::get_invoice))
        .route("/pos/invoices/{id}/cancel", post(pos::cancel_invoice))
        .route("/pos/shift-summary", get(pos::shift_summary))
        .route("/pos/shifts", get(pos::list_shifts))
        .route("/pos/shifts/active", get(pos::get_active_shift))
        .route("/pos/shifts/open", post(pos::open_shift))
        .route("/pos/shifts/{id}/close", post(pos::close_shift))
        .route("/pos/shifts/{id}/report", get(pos::get_shift_report))
        .route(
            "/ops/workflow-settings",
            get(ops::get_workflow_settings_handler),
        )
        .route("/kds/queue", get(ops::get_kds_queue))
        .route("/kds/recent", get(ops::get_kds_recent))
        .route(
            "/kds/takeaway/{id}/dismiss",
            post(ops::post_dismiss_barista_takeaway),
        )
        .route(
            "/kds/takeaway/bump-by-number",
            post(ops::post_bump_barista_takeaway_by_number),
        )
        .route(
            "/kds/takeaway/{id}/undo",
            post(ops::post_undo_barista_takeaway),
        )
        .route("/orders/{id}/status", post(ops::post_order_status))
        .route(
            "/orders/{order_id}/items/{item_id}/status",
            post(ops::post_order_item_status),
        )
        .route("/floor/cashiers", get(ops::get_branch_cashiers))
        .route("/floor/tables", get(ops::get_floor_tables))
        .route("/floor/tables/{id}/status", post(ops::post_table_status))
        .route(
            "/floor/reservations",
            get(ops::get_reservations).post(ops::post_reservation),
        )
        .route(
            "/floor/reservations/merge",
            post(ops::post_merged_reservation),
        )
        .route(
            "/floor/reservations/{id}/status",
            post(ops::post_reservation_status),
        )
        .route(
            "/floor/table-requests",
            get(ops::get_table_requests).post(ops::post_table_request),
        )
        .route(
            "/floor/table-requests/{id}/respond",
            post(ops::post_respond_table_request),
        )
        .route("/manager/overview", get(manager::get_overview))
        .route("/manager/inventory", get(manager::get_inventory))
        .route(
            "/manager/inventory/history",
            get(manager::get_inventory_history),
        )
        .route(
            "/manager/inventory/adjust",
            post(manager::post_adjust_inventory),
        )
        .route(
            "/manager/inventory/meta",
            post(manager::post_update_inventory_meta),
        )
        .route(
            "/manager/materials",
            get(manager::get_materials).post(manager::post_create_material),
        )
        .route(
            "/manager/materials/{id}/update",
            post(manager::post_update_material),
        )
        .route(
            "/manager/materials/{id}/delete",
            post(manager::post_delete_material),
        )
        .route(
            "/manager/materials/{id}/link-variants",
            post(manager::post_link_material_variants),
        )
        .route(
            "/manager/materials/adjust",
            post(manager::post_adjust_material),
        )
        .route(
            "/manager/materials/history",
            get(manager::get_material_history),
        )
        .route("/manager/availability", get(manager::get_availability))
        .route(
            "/manager/availability/categories/{id}",
            post(manager::post_category_availability),
        )
        .route(
            "/manager/availability/products/{id}",
            post(manager::post_product_availability),
        )
        .route(
            "/manager/availability/variants/{id}",
            post(manager::post_variant_availability),
        )
        .route(
            "/manager/staff",
            get(manager::get_staff).post(manager::post_create_staff),
        )
        .route(
            "/manager/staff/{id}/update",
            post(manager::post_update_staff),
        )
        .route(
            "/manager/staff/{id}/reset-password",
            post(manager::post_reset_staff_password),
        )
        .route(
            "/manager/staff/{id}/delete",
            post(manager::post_delete_staff),
        )
        .route("/manager/catalog", get(manager::get_catalog))
        .route(
            "/catalog/menu-import/status",
            get(menu_import::get_menu_import_status),
        )
        .route(
            "/catalog/menu-import/analyze",
            post(menu_import::post_analyze_menu).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route(
            "/catalog/menu-import/commit",
            post(menu_import::post_commit_menu),
        )
        .route(
            "/owner/ai-settings",
            get(menu_import::get_owner_ai_settings).post(menu_import::post_owner_ai_settings),
        )
        .route(
            "/owner/ai-settings/test",
            post(menu_import::post_test_owner_ai_settings),
        )
        .route("/manager/categories", post(manager::post_create_category))
        .route(
            "/manager/categories/{id}/update",
            post(manager::post_update_category),
        )
        .route(
            "/manager/categories/{id}/delete",
            post(manager::post_delete_category),
        )
        .route("/manager/products", post(manager::post_create_product))
        .route(
            "/manager/products/{id}/update",
            post(manager::post_update_product),
        )
        .route(
            "/manager/products/{id}/delete",
            post(manager::post_delete_product),
        )
        .route(
            "/manager/modifiers",
            get(manager::get_modifiers).post(manager::post_create_modifier),
        )
        .route(
            "/manager/modifiers/{id}/update",
            post(manager::post_update_modifier),
        )
        .route(
            "/manager/modifiers/{id}/delete",
            post(manager::post_delete_modifier),
        )
        .route(
            "/manager/settings",
            get(manager::get_branch_settings_handler)
                .post(manager::post_branch_settings_handler)
                .layer(DefaultBodyLimit::max(4 * 1024 * 1024)),
        )
        .route(
            "/manager/settings/reset",
            post(manager::post_reset_branch_settings_handler),
        )
        .route("/manager/tables", post(manager::post_create_table))
        .route(
            "/manager/tables/{id}/update",
            post(manager::post_update_table),
        )
        .route(
            "/manager/tables/{id}/delete",
            post(manager::post_delete_table),
        )
        .route(
            "/manager/reports/financial",
            get(manager::get_report_financial),
        )
        .route("/manager/reports/export.csv", get(manager::get_report_csv))
        .route(
            "/manager/reports/export.xlsx",
            get(manager::get_report_xlsx),
        )
        .route("/owner/overview", get(owner::get_overview))
        .route("/owner/inventory", get(owner::get_inventory))
        .route(
            "/owner/inventory/history",
            get(owner::get_inventory_history),
        )
        .route(
            "/owner/inventory/adjust",
            post(owner::post_adjust_inventory),
        )
        .route(
            "/owner/inventory/meta",
            post(owner::post_update_inventory_meta),
        )
        .route(
            "/owner/inventory/transfer",
            post(owner::post_transfer_inventory),
        )
        .route(
            "/owner/materials",
            get(owner::get_materials).post(owner::post_create_material),
        )
        .route(
            "/owner/materials/{id}/update",
            post(owner::post_update_material),
        )
        .route(
            "/owner/materials/{id}/delete",
            post(owner::post_delete_material),
        )
        .route(
            "/owner/materials/{id}/link-variants",
            post(owner::post_link_material_variants),
        )
        .route("/owner/materials/adjust", post(owner::post_adjust_material))
        .route("/owner/materials/history", get(owner::get_material_history))
        .route(
            "/owner/materials/transfer",
            post(owner::post_transfer_material),
        )
        .route(
            "/owner/branches",
            get(owner::get_branches).post(owner::post_create_branch),
        )
        .route(
            "/owner/branches/{id}/details",
            get(owner::get_branch_details),
        )
        .route(
            "/owner/branches/{id}/update",
            post(owner::post_update_branch),
        )
        .route(
            "/owner/branches/{id}/delete",
            post(owner::post_delete_branch),
        )
        .route("/owner/catalog", get(owner::get_catalog))
        .route("/owner/categories", post(owner::post_create_category))
        .route(
            "/owner/categories/{id}/update",
            post(owner::post_update_category),
        )
        .route(
            "/owner/categories/{id}/delete",
            post(owner::post_delete_category),
        )
        .route("/owner/products", post(owner::post_create_product))
        .route(
            "/owner/products/{id}/update",
            post(owner::post_update_product),
        )
        .route(
            "/owner/products/{id}/delete",
            post(owner::post_delete_product),
        )
        .route(
            "/owner/modifiers",
            get(owner::get_modifiers).post(owner::post_create_modifier),
        )
        .route(
            "/owner/modifiers/{id}/update",
            post(owner::post_update_modifier),
        )
        .route(
            "/owner/modifiers/{id}/delete",
            post(owner::post_delete_modifier),
        )
        .route(
            "/owner/users",
            get(owner::get_users).post(owner::post_create_user),
        )
        .route("/owner/users/{id}/update", post(owner::post_update_user))
        .route(
            "/owner/users/{id}/reset-password",
            post(owner::post_reset_user_password),
        )
        .route("/owner/users/{id}/delete", post(owner::post_delete_user))
        .route("/owner/reports/financial", get(owner::get_report_financial))
        .route("/owner/reports/export.csv", get(owner::get_report_csv))
        .route("/owner/reports/export.xlsx", get(owner::get_report_xlsx))
        .route(
            "/owner/settings",
            get(owner::get_settings)
                .post(owner::post_settings)
                .layer(DefaultBodyLimit::max(4 * 1024 * 1024)),
        )
        .route(
            "/owner/currencies",
            get(owner::get_currencies).post(owner::post_upsert_currency),
        )
        .route(
            "/owner/currencies/{id}/default",
            post(owner::post_set_default_currency),
        )
        .route(
            "/owner/currencies/{id}/delete",
            post(owner::post_delete_currency),
        )
        .route("/owner/activity-log", get(owner::get_activity_log))
        .route(
            "/owner/remote-access",
            get(owner::get_remote_access).post(owner::post_remote_access),
        )
        .route(
            "/owner/sessions/{id}/revoke",
            post(owner::post_revoke_session),
        )
        .route(
            "/owner/sessions/revoke-remote",
            post(owner::post_revoke_remote_sessions),
        )
        .route(
            "/owner/backups",
            get(owner::get_backups).post(owner::post_create_backup),
        )
        .route(
            "/owner/backups/restore-upload",
            post(owner::post_restore_backup_upload).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route("/owner/database/reset", post(owner::post_reset_database))
        .route(
            "/owner/backups/{id}/verify",
            post(owner::post_verify_backup),
        )
        .route(
            "/owner/backups/{id}/restore",
            post(owner::post_restore_backup),
        )
        .route(
            "/owner/backups/{id}/download",
            get(owner::get_download_backup),
        )
        .route(
            "/owner/backups/{id}/delete",
            post(owner::post_delete_backup),
        )
        .route("/system/node-info", get(printing::get_node_info))
        .route(
            "/printers",
            get(printing::get_printers).post(printing::post_create_printer),
        )
        .route("/printers/system", get(printing::get_system_printers))
        .route(
            "/printers/settings",
            get(printing::get_cashier_print_settings)
                .post(printing::post_cashier_print_settings)
                .layer(DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .route(
            "/printers/preview-layout",
            post(printing::post_preview_printer_layout)
                .layer(DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .route("/printers/jobs", get(printing::get_print_jobs))
        .route("/printers/{id}/update", post(printing::post_update_printer))
        .route("/printers/{id}/delete", post(printing::post_delete_printer))
        .route("/printers/{id}/test", post(printing::post_test_printer))
        .route(
            "/print/receipt/{invoice_id}",
            post(printing::post_print_receipt),
        )
        .route(
            "/print/receipt/{invoice_id}/html",
            get(printing::get_receipt_print_html),
        )
        .route(
            "/print/kitchen/{order_id}",
            post(printing::post_print_kitchen),
        )
        .route(
            "/print/kitchen/{order_id}/html",
            get(printing::get_kitchen_print_html),
        )
        .route(
            "/print/shift-report/{shift_id}",
            post(printing::post_print_shift_report),
        )
        .route(
            "/print/shift-report/{shift_id}/html",
            get(printing::get_shift_report_print_html),
        )
        .route("/print/cash-drawer", post(printing::post_open_cash_drawer))
        .route(
            "/owner/updates/config",
            get(updater::get_config).post(updater::post_config),
        )
        .route("/owner/updates/check", post(updater::post_check))
        .route("/owner/updates/download", post(updater::post_download))
        .route(
            "/owner/updates/stage-local",
            post(updater::post_stage_local).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route("/owner/updates/apply", post(updater::post_apply))
        .route(
            "/diagnostics/reports",
            get(diagnostics::get_error_reports).post(diagnostics::post_create_error_report),
        )
        .route(
            "/diagnostics/reports/clear-resolved",
            post(diagnostics::post_clear_resolved_reports),
        )
        .route(
            "/diagnostics/reports/{id}/resolve",
            post(diagnostics::post_resolve_error_report),
        )
        .route(
            "/diagnostics/bundle",
            get(diagnostics::get_diagnostics_bundle),
        )
}

pub fn build_api_router(state: AppState) -> Router {
    let diag_state = state.clone();
    Router::new()
        .nest(
            "/api/v1",
            api_routes().layer(axum::middleware::from_fn_with_state(
                diag_state,
                diagnostics::capture_server_errors_middleware,
            )),
        )
        .with_state(state)
}

pub fn build_router(state: AppState, static_dir: Option<PathBuf>) -> Router {
    let instance_id = state.instance_id.clone();
    let diag_state = state.clone();
    let mut router = Router::new()
        .nest(
            "/api/v1",
            api_routes().layer(axum::middleware::from_fn_with_state(
                diag_state,
                diagnostics::capture_server_errors_middleware,
            )),
        )
        .route("/ws/branch", get(realtime::ws_branch_handler))
        .route("/ws/app", get(realtime::ws_app_handler))
        .with_state(state);

    if let Some(dir) = static_dir.filter(|p| p.exists()) {
        let assets_dir = dir.join("assets");
        if assets_dir.is_dir() {
            let assets_router = Router::new()
                .fallback_service(ServeDir::new(&assets_dir))
                .layer(SetResponseHeaderLayer::overriding(
                    axum::http::header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=31536000, immutable"),
                ));
            router = router.nest("/assets", assets_router);
        }
        let index_file = dir.join("index.html");
        let service = ServeDir::new(&dir).not_found_service(ServeFile::new(index_file));
        router = router.fallback_service(service);
    }

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin, _| {
            remote_access::is_allowed_cors_origin(origin)
        }))
        .allow_methods(AllowMethods::mirror_request())
        .allow_headers(AllowHeaders::mirror_request())
        .expose_headers([axum::http::header::HeaderName::from_static(
            "x-injezly-instance-id",
        )])
        .allow_credentials(true);

    let instance_header_value = HeaderValue::from_str(&instance_id)
        .unwrap_or_else(|_| HeaderValue::from_static("injezly-cafe"));

    router
        .layer(CompressionLayer::new())
        .layer(SetResponseHeaderLayer::if_not_present(
            axum::http::header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            axum::http::header::X_FRAME_OPTIONS,
            HeaderValue::from_static("SAMEORIGIN"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            axum::http::header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer-when-downgrade"),
        ))
        .layer(cors)
        .layer(SetResponseHeaderLayer::if_not_present(
            axum::http::header::HeaderName::from_static("access-control-allow-private-network"),
            HeaderValue::from_static("true"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            axum::http::header::HeaderName::from_static("x-injezly-instance-id"),
            instance_header_value,
        ))
        .layer(TraceLayer::new_for_http())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_endpoint_reports_unconfigured_when_no_pool() {
        let app = build_router(
            AppState::new(
                None,
                "0.2.0-beta.40",
                "INJEZLY_CAFE_2024".to_string(),
                false,
            ),
            None,
        );

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/health")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get("x-content-type-options").unwrap(),
            "nosniff"
        );

        let body = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["status"], "ok");
        assert_eq!(json["engine"], "postgresql");
        assert_eq!(json["database"], "unconfigured");
        assert!(json.get("database_error").is_none());
    }

    #[tokio::test]
    async fn cors_and_pna_headers_present_on_get_and_options_preflight() {
        let state = AppState::new(
            None,
            "0.2.0-beta.40",
            "INJEZLY_CAFE_2024".to_string(),
            false,
        );
        let expected_instance_id = state.instance_id.clone();
        let app = build_router(state, None);

        let get_response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/api/v1/health")
                    .header("origin", "https://tauri.localhost")
                    .body(Body::empty())
                    .expect("get request"),
            )
            .await
            .expect("get response");

        assert_eq!(get_response.status(), StatusCode::OK);
        assert_eq!(
            get_response
                .headers()
                .get("access-control-allow-private-network")
                .and_then(|v| v.to_str().ok()),
            Some("true")
        );
        assert_eq!(
            get_response
                .headers()
                .get("x-injezly-instance-id")
                .and_then(|v| v.to_str().ok()),
            Some(expected_instance_id.as_str())
        );
        let expose = get_response
            .headers()
            .get("access-control-expose-headers")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            expose
                .to_ascii_lowercase()
                .contains("x-injezly-instance-id"),
            "unexpected expose headers: {expose}"
        );

        let options_response = app
            .oneshot(
                Request::builder()
                    .method("OPTIONS")
                    .uri("/api/v1/health")
                    .header("origin", "https://tauri.localhost")
                    .header("access-control-request-method", "POST")
                    .header("access-control-request-private-network", "true")
                    .body(Body::empty())
                    .expect("options request"),
            )
            .await
            .expect("options response");

        assert!(
            options_response.status().is_success(),
            "unexpected preflight status: {}",
            options_response.status()
        );
        assert_eq!(
            options_response
                .headers()
                .get("access-control-allow-private-network")
                .and_then(|v| v.to_str().ok()),
            Some("true")
        );
        assert_eq!(
            options_response
                .headers()
                .get("x-injezly-instance-id")
                .and_then(|v| v.to_str().ok()),
            Some(expected_instance_id.as_str())
        );
    }

    #[tokio::test]
    async fn health_includes_database_error_when_unconfigured() {
        let app = build_router(
            AppState::new(
                None,
                "0.2.0-beta.40",
                "INJEZLY_CAFE_2024".to_string(),
                false,
            )
            .with_db_error(Some("initdb exited with code 1".to_string())),
            None,
        );

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/health")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["database"], "unconfigured");
        assert_eq!(json["database_error"], "initdb exited with code 1");
    }

    #[tokio::test]
    async fn health_includes_diagnostic_metadata_when_present() {
        let app = build_router(
            AppState::new(
                None,
                "0.2.0-beta.40",
                "INJEZLY_CAFE_2024".to_string(),
                false,
            )
            .with_db_error(Some("pool timed out".to_string()))
            .with_db_diagnostic(
                Some("EXTERNAL_DB_UNREACHABLE".to_string()),
                Some("file:.env".to_string()),
                Some("احذف DATABASE_URL من .env".to_string()),
                Some("Remove DATABASE_URL from .env".to_string()),
            ),
            None,
        );

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/health")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["database_error_code"], "EXTERNAL_DB_UNREACHABLE");
        assert_eq!(json["database_source"], "file:.env");
        assert_eq!(json["suggested_fix_ar"], "احذف DATABASE_URL من .env");
        assert_eq!(json["suggested_fix_en"], "Remove DATABASE_URL from .env");
    }

    #[tokio::test]
    async fn meta_enums_endpoint_exposes_all_roles_and_statuses() {
        let app = build_router(
            AppState::new(
                None,
                "0.2.0-beta.40",
                "INJEZLY_CAFE_2024".to_string(),
                false,
            ),
            None,
        );

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/meta/enums")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["user_roles"].as_array().unwrap().len(), 5);
        assert_eq!(json["order_statuses"].as_array().unwrap().len(), 7);
    }

    #[tokio::test]
    async fn cors_mirrors_tauri_origin_with_credentials() {
        let app = build_router(
            AppState::new(
                None,
                "0.2.0-beta.40",
                "INJEZLY_CAFE_2024".to_string(),
                false,
            ),
            None,
        );

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/health")
                    .header("origin", "http://tauri.localhost")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get("access-control-allow-origin")
                .unwrap(),
            "http://tauri.localhost"
        );
        assert_eq!(
            response
                .headers()
                .get("access-control-allow-credentials")
                .unwrap(),
            "true"
        );
    }

    #[tokio::test]
    async fn cors_rejects_public_origin_and_allows_tailscale_origin() {
        let app = build_router(
            AppState::new(
                None,
                "0.2.0-beta.40",
                "INJEZLY_CAFE_2024".to_string(),
                false,
            ),
            None,
        );

        let evil_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/health")
                    .header("origin", "https://evil.example.com")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert!(evil_resp
            .headers()
            .get("access-control-allow-origin")
            .is_none());

        let ts_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/health")
                    .header("origin", "http://100.88.12.34:8080")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(
            ts_resp
                .headers()
                .get("access-control-allow-origin")
                .unwrap(),
            "http://100.88.12.34:8080"
        );
    }
}
