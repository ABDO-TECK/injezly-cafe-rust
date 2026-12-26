use crate::modifier_repo::{sync_category_modifier_groups_conn, sync_product_modifier_groups_conn};
use crate::pos_repo::PosRepoError;
use cafe_domain::units::{
    convert_unit_quantity, format_qty_clean, is_valid_unit, normalize_unit, serialize_qty_number,
    unit_label_ar, units_compatible,
};
use cafe_domain::UserRole;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgConnection, PgPool};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DailySalesPoint {
    pub date: NaiveDate,
    pub current_sales: Decimal,
    pub previous_sales: Decimal,
    pub orders_count: i64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BranchPerformanceRow {
    pub branch_id: i64,
    pub branch_name: String,
    pub sales_today: Decimal,
    pub sales_30d: Decimal,
    pub orders_count: i64,
    pub share_percent: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OwnerRecentOrderRow {
    pub id: i64,
    pub daily_order_number: Option<i32>,
    pub branch_id: i64,
    pub branch_name: String,
    pub order_type: String,
    pub status: String,
    pub amount: Decimal,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ActiveShiftOverviewRow {
    pub shift_id: i64,
    pub branch_id: i64,
    pub branch_name: String,
    pub cashier_id: i64,
    pub cashier_name: String,
    pub opened_at: DateTime<Utc>,
    pub opening_cash: Decimal,
    pub invoices_count: i64,
    pub sales_total: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverviewStockAlertRow {
    pub kind: String,
    pub branch_id: i64,
    pub branch_name: String,
    pub item_id: i64,
    pub name: String,
    pub subtitle: Option<String>,
    pub status: String,
    pub quantity_display: String,
    pub limiting_material_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OwnerOverview {
    pub branch_id: Option<i64>,
    pub currency_code: String,
    pub currency_symbol: String,
    pub net_sales_today: Decimal,
    pub discounts_today: Decimal,
    pub net_sales_30d: Decimal,
    pub paid_orders_today: i64,
    pub paid_orders_30d: i64,
    pub cancelled_orders_today: i64,
    pub average_ticket: Decimal,
    pub active_branches: i64,
    pub total_users: i64,
    pub total_products: i64,
    pub total_categories: i64,
    pub open_tickets: i64,
    pub awaiting_kitchen: i64,
    pub tables_total: i64,
    pub tables_occupied: i64,
    pub active_shifts_count: i64,
    pub active_shifts: Vec<ActiveShiftOverviewRow>,
    pub unpaid_cod_orders_count: i64,
    pub unpaid_cod_total: Decimal,
    pub active_drivers_count: i64,
    pub modifier_groups_count: i64,
    pub inventory_enabled: bool,
    pub allow_negative_stock: bool,
    pub require_open_shift_for_sales: bool,
    pub remote_access_enabled: bool,
    pub low_stock_count: i64,
    pub out_of_stock_count: i64,
    pub materials_count: i64,
    pub materials_low_stock_count: i64,
    pub materials_out_of_stock_count: i64,
    pub recipe_out_of_stock_count: i64,
    pub critical_stock_watch: Vec<OverviewStockAlertRow>,
    pub payment_breakdown_today: Vec<PaymentBreakdownRow>,
    pub sales_last_7_days: Vec<DailySalesPoint>,
    pub branch_performance: Vec<BranchPerformanceRow>,
    pub recent_orders: Vec<OwnerRecentOrderRow>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OwnerBranchRow {
    pub id: i64,
    pub name: String,
    pub address: String,
    pub phone: Option<String>,
    pub manager_id: Option<i64>,
    pub manager_name: Option<String>,
    pub users_count: i64,
    pub tables_count: i64,
    pub orders_count: i64,
    pub sales_today: Decimal,
    pub created_at: DateTime<Utc>,
}

pub struct BranchUpsertInput {
    pub name: String,
    pub address: String,
    pub phone: Option<String>,
    pub manager_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OwnerCategoryRow {
    pub id: i64,
    pub name: String,
    pub name_ar: Option<String>,
    pub name_en: Option<String>,
    pub description: Option<String>,
    pub availability: bool,
    pub branch_ids: Vec<i64>,
    pub modifier_group_ids: Vec<i64>,
    pub product_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VariantRecipeItem {
    pub material_id: i64,
    pub material_name: Option<String>,
    pub material_unit: Option<String>,
    #[serde(serialize_with = "serialize_qty_number")]
    pub quantity_required: Decimal,
    pub unit: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VariantRecipeInput {
    pub material_id: i64,
    #[serde(alias = "quantity")]
    pub quantity_required: Decimal,
    pub unit: String,
}

pub fn default_stock_unit() -> String {
    "piece".to_string()
}

pub fn default_deduction_qty() -> Decimal {
    Decimal::ONE
}

pub fn default_false_flag() -> bool {
    false
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OwnerVariantRow {
    pub id: i64,
    pub product_id: i64,
    pub size: String,
    pub price: Decimal,
    pub cost_price: Option<Decimal>,
    #[serde(serialize_with = "serialize_qty_number")]
    pub stock_deduction_qty: Decimal,
    pub stock_deduction_unit: String,
    #[sqlx(skip)]
    pub recipes: Vec<VariantRecipeItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OwnerProductRow {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    pub price: Decimal,
    pub cost_price: Option<Decimal>,
    pub use_variants: bool,
    pub availability: bool,
    pub requires_barista: bool,
    pub stock_unit: String,
    pub track_inventory: bool,
    pub sell_by_weight: bool,
    pub shared_product_stock: bool,
    pub branch_ids: Vec<i64>,
    pub modifier_group_ids: Vec<i64>,
    pub variants: Vec<OwnerVariantRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OwnerCatalog {
    pub categories: Vec<OwnerCategoryRow>,
    pub products: Vec<OwnerProductRow>,
}

pub struct CategoryUpsertInput {
    pub name: String,
    pub name_ar: Option<String>,
    pub name_en: Option<String>,
    pub description: Option<String>,
    pub availability: bool,
    pub branch_ids: Vec<i64>,
    pub modifier_group_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProductVariantInput {
    pub id: Option<i64>,
    pub size: String,
    pub price: Decimal,
    pub cost_price: Option<Decimal>,
    #[serde(default = "default_deduction_qty")]
    pub stock_deduction_qty: Decimal,
    #[serde(default = "default_stock_unit")]
    pub stock_deduction_unit: String,
    #[serde(default)]
    pub recipes: Vec<VariantRecipeInput>,
}

pub struct ProductUpsertInput {
    pub name: String,
    pub description: Option<String>,
    pub category_id: Option<i64>,
    pub price: Decimal,
    pub cost_price: Option<Decimal>,
    pub use_variants: bool,
    pub availability: bool,
    pub requires_barista: bool,
    pub stock_unit: String,
    pub track_inventory: bool,
    pub sell_by_weight: bool,
    pub shared_product_stock: bool,
    pub branch_ids: Vec<i64>,
    pub modifier_group_ids: Option<Vec<i64>>,
    pub variants: Vec<ProductVariantInput>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OwnerUserRow {
    pub id: i64,
    pub username: String,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub role: String,
    pub branch_id: Option<i64>,
    pub branch_name: Option<String>,
    pub active_sessions: i64,
    pub created_at: DateTime<Utc>,
}

pub struct OwnerUserCreateInput {
    pub username: String,
    pub password_hash: String,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub role: UserRole,
    pub branch_id: Option<i64>,
}

pub struct OwnerUserUpdateInput {
    pub user_id: i64,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub role: UserRole,
    pub branch_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PaymentBreakdownRow {
    pub payment_method: String,
    pub invoices_count: i64,
    pub total_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct FinancialDailyRow {
    pub date: NaiveDate,
    pub invoices_count: i64,
    pub gross_sales: Decimal,
    pub discounts: Decimal,
    pub tax_amount: Decimal,
    pub service_charge: Decimal,
    pub net_sales: Decimal,
    pub estimated_cost: Decimal,
    pub waste_cost: Decimal,
    pub estimated_profit: Decimal,
    pub profit_margin_pct: Decimal,
    pub cancelled_orders_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TopProductReportRow {
    pub product_name: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub units_sold: Decimal,
    pub revenue: Decimal,
    pub estimated_cost: Decimal,
    pub estimated_profit: Decimal,
    pub profit_margin_pct: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct StaffReportRow {
    pub user_id: i64,
    pub user_name: String,
    pub role: String,
    pub invoices_count: i64,
    pub total_sales: Decimal,
    pub total_discounts: Decimal,
    pub average_invoice: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrderTypeReportRow {
    pub order_type: String,
    pub invoices_count: i64,
    pub gross_sales: Decimal,
    pub net_sales: Decimal,
    pub estimated_cost: Decimal,
    pub estimated_profit: Decimal,
    pub share_percent: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShiftPeriodRow {
    pub shift_id: i64,
    pub branch_id: i64,
    pub branch_name: String,
    pub cashier_name: String,
    pub status: String,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub opening_cash: Decimal,
    pub expected_cash: Decimal,
    pub closing_cash: Option<Decimal>,
    pub cash_variance: Decimal,
    pub invoices_count: i64,
    pub net_sales: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShiftsPeriodSummary {
    pub total_shifts: i64,
    pub open_shifts: i64,
    pub closed_shifts: i64,
    pub total_opening_cash: Decimal,
    pub total_expected_cash: Decimal,
    pub total_closing_cash: Decimal,
    pub total_cash_variance: Decimal,
    pub shifts: Vec<ShiftPeriodRow>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DriverReportRow {
    pub driver_name: String,
    pub orders_count: i64,
    pub paid_orders_count: i64,
    pub unpaid_orders_count: i64,
    pub paid_total: Decimal,
    pub unpaid_total: Decimal,
    pub total_sales: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModifierReportRow {
    pub modifier_name: String,
    pub group_name: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub times_selected: Decimal,
    pub revenue: Decimal,
    pub estimated_cost: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct InventoryFinancialSummary {
    pub direct_stock_value: Decimal,
    pub materials_stock_value: Decimal,
    pub total_stock_value: Decimal,
    pub low_stock_products: i64,
    pub out_of_stock_products: i64,
    pub low_stock_materials: i64,
    pub out_of_stock_materials: i64,
    pub period_waste_cost: Decimal,
    pub period_restock_cost: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct BranchFinancialRow {
    pub branch_id: i64,
    pub branch_name: String,
    pub invoices_count: i64,
    pub gross_sales: Decimal,
    pub discounts: Decimal,
    pub net_sales: Decimal,
    pub estimated_cost: Decimal,
    pub waste_cost: Decimal,
    pub estimated_profit: Decimal,
    pub profit_margin_pct: Decimal,
    pub cancelled_orders_count: i64,
    pub share_percent: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct FinancialReport {
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub branch_id: Option<i64>,
    pub currency_code: String,
    pub currency_symbol: String,
    pub gross_sales: Decimal,
    pub total_discounts: Decimal,
    pub total_tax: Decimal,
    pub total_service_charge: Decimal,
    pub net_sales: Decimal,
    pub items_cogs: Decimal,
    pub modifiers_cogs: Decimal,
    pub manual_costs: Decimal,
    pub estimated_cost: Decimal,
    pub estimated_profit: Decimal,
    pub profit_margin_pct: Decimal,
    pub waste_cost: Decimal,
    pub net_profit_after_waste: Decimal,
    pub net_margin_after_waste_pct: Decimal,
    pub modifiers_revenue: Decimal,
    pub invoices_count: i64,
    pub cancelled_orders_count: i64,
    pub cancelled_orders_amount: Decimal,
    pub cancelled_invoices_count: i64,
    pub cancelled_invoices_amount: Decimal,
    pub unpaid_orders_count: i64,
    pub unpaid_orders_amount: Decimal,
    pub average_invoice: Decimal,
    pub payment_breakdown: Vec<PaymentBreakdownRow>,
    pub order_type_breakdown: Vec<OrderTypeReportRow>,
    pub daily_series: Vec<FinancialDailyRow>,
    pub branch_breakdown: Vec<BranchPerformanceRow>,
    pub branch_financials: Vec<BranchFinancialRow>,
    pub top_products: Vec<TopProductReportRow>,
    pub top_modifiers: Vec<ModifierReportRow>,
    pub staff_performance: Vec<StaffReportRow>,
    pub delivery_drivers: Vec<DriverReportRow>,
    pub shifts_summary: ShiftsPeriodSummary,
    pub inventory_summary: InventoryFinancialSummary,
}

pub fn default_logo_size() -> String {
    "medium".to_string()
}

pub fn default_barista_workflow_mode() -> String {
    "ticket_only".to_string()
}

pub fn default_true_flag() -> bool {
    true
}

pub fn default_auto_clear_minutes() -> i32 {
    30
}

pub fn default_barista_sound_preset() -> String {
    "chime".to_string()
}

pub fn default_qr_code_url() -> String {
    "https://injezly.com/".to_string()
}

pub fn default_barista_grid_columns() -> i32 {
    0
}

pub fn default_barista_card_density() -> String {
    "compact".to_string()
}

pub fn default_barista_max_rows() -> i32 {
    0
}

fn normalize_barista_grid_columns(cols: i32) -> i32 {
    if cols <= 0 {
        0
    } else if cols == 1 {
        2
    } else {
        cols.clamp(2, 6)
    }
}

fn normalize_barista_card_density(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "compact" | "balanced" | "comfortable" => raw.trim().to_ascii_lowercase(),
        _ => default_barista_card_density(),
    }
}

fn normalize_barista_max_rows(rows: i32) -> i32 {
    rows.clamp(0, 3)
}

fn bool_str(val: bool) -> String {
    if val { "true" } else { "false" }.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowSettingsPayload {
    #[serde(default = "default_barista_workflow_mode")]
    pub barista_workflow_mode: String,
    #[serde(default = "default_true_flag")]
    pub auto_print_customer_receipt: bool,
    #[serde(default = "default_true_flag")]
    pub auto_print_kitchen_ticket: bool,
    #[serde(default = "default_true_flag")]
    pub barista_enable_keyboard_bump: bool,
    #[serde(default = "default_true_flag")]
    pub barista_enable_double_tap_bump: bool,
    #[serde(default = "default_auto_clear_minutes")]
    pub barista_auto_clear_minutes: i32,
    #[serde(default = "default_barista_sound_preset")]
    pub barista_sound_preset: String,
    #[serde(default)]
    pub barista_custom_sound: String,
    #[serde(default)]
    pub barista_custom_sound_name: String,
    #[serde(default = "default_barista_grid_columns")]
    pub barista_grid_columns: i32,
    #[serde(default = "default_barista_card_density")]
    pub barista_card_density: String,
    #[serde(default = "default_barista_max_rows")]
    pub barista_max_rows: i32,
    #[serde(default = "default_true_flag")]
    pub waiter_notifications_enabled: bool,
    #[serde(default = "default_true_flag")]
    pub waiter_sound_enabled: bool,
    #[serde(default = "default_barista_sound_preset")]
    pub waiter_sound_preset: String,
    #[serde(default)]
    pub waiter_custom_sound: String,
    #[serde(default)]
    pub waiter_custom_sound_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CashierPrintSettingsPayload {
    pub cafe_name: String,
    pub receipt_footer: String,
    pub cafe_logo: String,
    #[serde(default = "default_logo_size")]
    pub logo_size: String,
    pub qr_code_url: String,
    #[serde(default = "default_barista_workflow_mode")]
    pub barista_workflow_mode: String,
    #[serde(default = "default_true_flag")]
    pub auto_print_customer_receipt: bool,
    #[serde(default = "default_true_flag")]
    pub auto_print_kitchen_ticket: bool,
    #[serde(default = "default_true_flag")]
    pub barista_enable_keyboard_bump: bool,
    #[serde(default = "default_true_flag")]
    pub barista_enable_double_tap_bump: bool,
    #[serde(default = "default_auto_clear_minutes")]
    pub barista_auto_clear_minutes: i32,
    #[serde(default)]
    pub print_template_json: String,
}

impl Default for WorkflowSettingsPayload {
    fn default() -> Self {
        Self {
            barista_workflow_mode: default_barista_workflow_mode(),
            auto_print_customer_receipt: true,
            auto_print_kitchen_ticket: true,
            barista_enable_keyboard_bump: true,
            barista_enable_double_tap_bump: true,
            barista_auto_clear_minutes: default_auto_clear_minutes(),
            barista_sound_preset: default_barista_sound_preset(),
            barista_custom_sound: String::new(),
            barista_custom_sound_name: String::new(),
            barista_grid_columns: default_barista_grid_columns(),
            barista_card_density: default_barista_card_density(),
            barista_max_rows: default_barista_max_rows(),
            waiter_notifications_enabled: true,
            waiter_sound_enabled: true,
            waiter_sound_preset: default_barista_sound_preset(),
            waiter_custom_sound: String::new(),
            waiter_custom_sound_name: String::new(),
        }
    }
}

fn default_numeral_system() -> String {
    "western".to_string()
}

pub fn normalize_numeral_system(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "arabic_indic" | "arabic-indic" | "hindi" | "eastern" => "arabic_indic".to_string(),
        _ => "western".to_string(),
    }
}

fn default_auto_backup_frequency() -> String {
    "daily".to_string()
}

fn default_auto_backup_time() -> String {
    "03:00".to_string()
}

fn default_auto_backup_retention() -> i32 {
    14
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoBackupSchedulePayload {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_auto_backup_frequency")]
    pub frequency: String,
    #[serde(default = "default_auto_backup_time")]
    pub backup_time: String,
    #[serde(default)]
    pub weekday: i32,
    #[serde(default = "default_auto_backup_retention")]
    pub retention_count: i32,
    #[serde(default)]
    pub last_run_at: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
}

impl Default for AutoBackupSchedulePayload {
    fn default() -> Self {
        Self {
            enabled: false,
            frequency: default_auto_backup_frequency(),
            backup_time: default_auto_backup_time(),
            weekday: 0,
            retention_count: default_auto_backup_retention(),
            last_run_at: None,
            last_error: None,
        }
    }
}

fn default_payment_method_icon() -> String {
    "card".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PaymentMethodOption {
    pub code: String,
    pub label_ar: String,
    pub label_en: String,
    #[serde(default = "default_payment_method_icon")]
    pub icon: String,
    #[serde(default = "default_true_flag")]
    pub is_active: bool,
    #[serde(default)]
    pub is_system: bool,
}

pub fn default_payment_methods() -> Vec<PaymentMethodOption> {
    vec![PaymentMethodOption {
        code: "cash".to_string(),
        label_ar: "نقدي".to_string(),
        label_en: "Cash".to_string(),
        icon: "cash".to_string(),
        is_active: true,
        is_system: true,
    }]
}

fn normalize_payment_icon(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "cash" | "card" | "arrow" | "layers" | "phone" | "globe" | "store" | "orders" => {
            raw.trim().to_ascii_lowercase()
        }
        "wallet" | "tag" => "layers".to_string(),
        "bank" => "store".to_string(),
        _ => default_payment_method_icon(),
    }
}

pub fn sanitize_payment_methods(items: Vec<PaymentMethodOption>) -> Vec<PaymentMethodOption> {
    let mut result: Vec<PaymentMethodOption> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut cash_item: Option<PaymentMethodOption> = None;

    for (idx, item) in items.into_iter().enumerate() {
        let cleaned_code: String = item
            .code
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
            .collect::<String>()
            .trim_matches('_')
            .chars()
            .take(64)
            .collect();
        let code = if cleaned_code.is_empty() {
            format!("method_{}", idx + 1)
        } else {
            cleaned_code
        };

        let label_ar_raw: String = item
            .label_ar
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect();
        let label_en_raw: String = item
            .label_en
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect();

        let label_ar = if !label_ar_raw.is_empty() {
            label_ar_raw
        } else if !label_en_raw.is_empty() {
            label_en_raw.clone()
        } else {
            code.clone()
        };
        let label_en = if !label_en_raw.is_empty() {
            label_en_raw
        } else {
            label_ar.clone()
        };

        if code == "cash" {
            if cash_item.is_none() {
                cash_item = Some(PaymentMethodOption {
                    code: "cash".to_string(),
                    label_ar: if label_ar == "cash" {
                        "نقدي".to_string()
                    } else {
                        label_ar
                    },
                    label_en: if label_en == "cash" {
                        "Cash".to_string()
                    } else {
                        label_en
                    },
                    icon: "cash".to_string(),
                    is_active: true,
                    is_system: true,
                });
            }
            continue;
        }

        if !seen.insert(code.clone()) {
            continue;
        }

        result.push(PaymentMethodOption {
            code,
            label_ar,
            label_en,
            icon: normalize_payment_icon(&item.icon),
            is_active: item.is_active,
            is_system: false,
        });
    }

    let mut final_list = Vec::with_capacity(result.len() + 1);
    final_list.push(cash_item.unwrap_or_else(|| default_payment_methods().remove(0)));
    final_list.extend(result);
    final_list
}

pub fn parse_payment_methods_json(raw: &str) -> Vec<PaymentMethodOption> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return default_payment_methods();
    }
    match serde_json::from_str::<Vec<PaymentMethodOption>>(trimmed) {
        Ok(items) => sanitize_payment_methods(items),
        Err(_) => default_payment_methods(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemSettingsPayload {
    pub cafe_name: String,
    pub tax_rate: String,
    pub service_fee_rate: String,
    pub receipt_footer: String,
    pub cafe_logo: String,
    #[serde(default = "default_logo_size")]
    pub logo_size: String,
    pub qr_code_url: String,
    pub timezone: String,
    pub time_format: String,
    pub show_kitchen_buttons: bool,
    pub show_financial_details: bool,
    #[serde(default = "default_barista_workflow_mode")]
    pub barista_workflow_mode: String,
    #[serde(default = "default_true_flag")]
    pub auto_print_customer_receipt: bool,
    #[serde(default = "default_true_flag")]
    pub auto_print_kitchen_ticket: bool,
    #[serde(default = "default_true_flag")]
    pub barista_enable_keyboard_bump: bool,
    #[serde(default = "default_true_flag")]
    pub barista_enable_double_tap_bump: bool,
    #[serde(default = "default_auto_clear_minutes")]
    pub barista_auto_clear_minutes: i32,
    #[serde(default = "default_barista_sound_preset")]
    pub barista_sound_preset: String,
    #[serde(default)]
    pub barista_custom_sound: String,
    #[serde(default)]
    pub barista_custom_sound_name: String,
    #[serde(default = "default_barista_grid_columns")]
    pub barista_grid_columns: i32,
    #[serde(default = "default_barista_card_density")]
    pub barista_card_density: String,
    #[serde(default = "default_barista_max_rows")]
    pub barista_max_rows: i32,
    #[serde(default = "default_true_flag")]
    pub inventory_enabled: bool,
    #[serde(default = "default_false_flag")]
    pub allow_negative_stock: bool,
    #[serde(default = "default_true_flag")]
    pub require_open_shift_for_sales: bool,
    #[serde(default = "default_true_flag")]
    pub reset_order_counter_on_shift: bool,
    #[serde(default = "default_false_flag")]
    pub show_unavailable_products_in_pos: bool,
    #[serde(default = "default_true_flag")]
    pub allow_waiter_table_requests: bool,
    #[serde(default = "default_true_flag")]
    pub allow_waiter_reservations: bool,
    #[serde(default = "default_true_flag")]
    pub waiter_notifications_enabled: bool,
    #[serde(default = "default_true_flag")]
    pub waiter_sound_enabled: bool,
    #[serde(default = "default_barista_sound_preset")]
    pub waiter_sound_preset: String,
    #[serde(default)]
    pub waiter_custom_sound: String,
    #[serde(default)]
    pub waiter_custom_sound_name: String,
    #[serde(default = "default_numeral_system")]
    pub numeral_system: String,
    #[serde(default = "default_payment_methods")]
    pub payment_methods: Vec<PaymentMethodOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchSettingsPayload {
    #[serde(default)]
    pub branch_id: i64,
    #[serde(default)]
    pub branch_address: String,
    #[serde(default)]
    pub branch_phone: Option<String>,
    pub cafe_name: String,
    pub tax_rate: String,
    pub service_fee_rate: String,
    pub time_format: String,
    pub show_kitchen_buttons: bool,
    pub show_financial_details: bool,
    #[serde(default = "default_barista_workflow_mode")]
    pub barista_workflow_mode: String,
    #[serde(default = "default_true_flag")]
    pub auto_print_customer_receipt: bool,
    #[serde(default = "default_true_flag")]
    pub auto_print_kitchen_ticket: bool,
    #[serde(default = "default_true_flag")]
    pub barista_enable_keyboard_bump: bool,
    #[serde(default = "default_true_flag")]
    pub barista_enable_double_tap_bump: bool,
    #[serde(default = "default_auto_clear_minutes")]
    pub barista_auto_clear_minutes: i32,
    #[serde(default = "default_barista_grid_columns")]
    pub barista_grid_columns: i32,
    #[serde(default = "default_barista_card_density")]
    pub barista_card_density: String,
    #[serde(default = "default_barista_max_rows")]
    pub barista_max_rows: i32,
    #[serde(default = "default_true_flag")]
    pub inventory_enabled: bool,
    #[serde(default = "default_false_flag")]
    pub allow_negative_stock: bool,
    #[serde(default = "default_true_flag")]
    pub require_open_shift_for_sales: bool,
    #[serde(default = "default_true_flag")]
    pub reset_order_counter_on_shift: bool,
    #[serde(default = "default_false_flag")]
    pub show_unavailable_products_in_pos: bool,
    #[serde(default = "default_true_flag")]
    pub allow_waiter_table_requests: bool,
    #[serde(default = "default_true_flag")]
    pub allow_waiter_reservations: bool,
    #[serde(default = "default_barista_sound_preset")]
    pub barista_sound_preset: String,
    #[serde(default)]
    pub barista_custom_sound: String,
    #[serde(default)]
    pub barista_custom_sound_name: String,
    #[serde(default = "default_true_flag")]
    pub waiter_notifications_enabled: bool,
    #[serde(default = "default_true_flag")]
    pub waiter_sound_enabled: bool,
    #[serde(default = "default_barista_sound_preset")]
    pub waiter_sound_preset: String,
    #[serde(default)]
    pub waiter_custom_sound: String,
    #[serde(default)]
    pub waiter_custom_sound_name: String,
    #[serde(default = "default_numeral_system")]
    pub numeral_system: String,
    #[serde(default = "default_payment_methods")]
    pub payment_methods: Vec<PaymentMethodOption>,
    #[serde(default)]
    pub has_overrides: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BranchDetailStaffRow {
    pub id: i64,
    pub username: String,
    pub name: String,
    pub role: String,
    pub email: String,
    pub phone: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BranchDetailTableRow {
    pub id: i64,
    pub number: i32,
    pub status: String,
    pub capacity: i32,
    pub location: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OwnerBranchDetails {
    pub branch: OwnerBranchRow,
    pub currency_symbol: String,
    pub sales_30d: Decimal,
    pub paid_orders_30d: i64,
    pub open_shifts_count: i64,
    pub open_tickets: i64,
    pub unpaid_cod_total: Decimal,
    pub low_stock_count: i64,
    pub out_of_stock_count: i64,
    pub inventory_enabled: bool,
    pub has_custom_settings: bool,
    pub staff: Vec<BranchDetailStaffRow>,
    pub tables: Vec<BranchDetailTableRow>,
    pub recent_orders: Vec<OwnerRecentOrderRow>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CurrencyRow {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub symbol: String,
    pub exchange_rate: Decimal,
    pub is_default: bool,
    pub created_at: DateTime<Utc>,
}

pub struct CurrencyUpsertInput {
    pub id: Option<i64>,
    pub name: String,
    pub code: String,
    pub symbol: String,
    pub exchange_rate: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ActivityLogRow {
    pub id: i64,
    pub user_id: i64,
    pub user_name: String,
    pub user_role: String,
    pub action: String,
    pub details: Option<String>,
    pub ip_address: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BackupRecordRow {
    pub id: i64,
    pub filename: String,
    pub size_bytes: i64,
    pub checksum_sha256: String,
    pub created_by: Option<i64>,
    pub created_by_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct OwnerCatDbRow {
    id: i64,
    name: String,
    name_ar: Option<String>,
    name_en: Option<String>,
    description: Option<String>,
    availability: bool,
    product_count: i64,
}

#[derive(Debug, FromRow)]
struct OwnerProdDbRow {
    id: i64,
    name: String,
    description: Option<String>,
    category_id: Option<i64>,
    category_name: Option<String>,
    price: Option<Decimal>,
    cost_price: Option<Decimal>,
    use_variants: bool,
    availability: bool,
    requires_barista: bool,
    stock_unit: String,
    track_inventory: bool,
    sell_by_weight: bool,
    shared_product_stock: bool,
}

#[derive(Debug, FromRow)]
struct VariantRecipeDbRow {
    product_variant_id: i64,
    material_id: i64,
    material_name: String,
    material_unit: String,
    quantity_required: Decimal,
    unit: String,
}

#[derive(Debug, FromRow)]
struct OwnerVariantDbRow {
    id: i64,
    product_id: i64,
    size: String,
    price: Decimal,
    cost_price: Option<Decimal>,
    stock_deduction_qty: Decimal,
    stock_deduction_unit: String,
}

#[derive(Debug, FromRow)]
struct BranchPerfRawRow {
    branch_id: i64,
    branch_name: String,
    sales_today: Decimal,
    sales_30d: Decimal,
    orders_count: i64,
}

const OWNER_BRANCHES_SQL: &str = "
SELECT b.id,
       b.name,
       b.address,
       b.phone,
       b.manager_id,
       mgr.name AS manager_name,
       (SELECT COUNT(*) FROM users u WHERE u.branch_id = b.id AND u.deleted_at IS NULL) AS users_count,
       (SELECT COUNT(*) FROM tables t WHERE t.branch_id = b.id) AS tables_count,
       (SELECT COUNT(*) FROM orders o WHERE o.branch_id = b.id AND o.deleted_at IS NULL) AS orders_count,
       (SELECT COALESCE(SUM(i.final_amount), 0::NUMERIC)
        FROM invoices i
        WHERE i.branch_id = b.id
          AND i.status = 'completed'
          AND i.deleted_at IS NULL
          AND i.created_at >= DATE_TRUNC('day', NOW())) AS sales_today,
       b.created_at
FROM branches b
LEFT JOIN users mgr ON mgr.id = b.manager_id AND mgr.deleted_at IS NULL";

const OWNER_USERS_SQL: &str = "
SELECT u.id,
       u.username,
       u.name,
       u.email,
       u.phone,
       u.role,
       u.branch_id,
       b.name AS branch_name,
       (SELECT COUNT(*)
        FROM user_sessions s
        WHERE s.user_id = u.id AND s.expires_at > NOW()) AS active_sessions,
       u.created_at
FROM users u
LEFT JOIN branches b ON b.id = u.branch_id
WHERE u.deleted_at IS NULL";

async fn load_default_currency_conn(
    conn: &mut PgConnection,
) -> Result<(String, String), PosRepoError> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT code, symbol
         FROM currencies
         ORDER BY is_default DESC, id ASC
         LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.unwrap_or_else(|| ("EGP".to_string(), "ج.م".to_string())))
}

async fn validate_branch_ids_conn(
    conn: &mut PgConnection,
    branch_ids: &[i64],
) -> Result<Vec<i64>, PosRepoError> {
    let mut unique = Vec::new();
    let mut seen = HashSet::new();
    for &bid in branch_ids {
        if seen.insert(bid) {
            unique.push(bid);
        }
    }
    if unique.is_empty() {
        return Ok(unique);
    }

    let found_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM branches WHERE id = ANY($1)")
        .bind(&unique)
        .fetch_one(&mut *conn)
        .await?;

    if found_count != unique.len() as i64 {
        return Err(PosRepoError::NotFound(
            "أحد الفروع المحددة غير موجود".to_string(),
        ));
    }
    Ok(unique)
}

async fn validate_manager_opt_conn(
    conn: &mut PgConnection,
    manager_id: Option<i64>,
) -> Result<(), PosRepoError> {
    if let Some(mid) = manager_id {
        let exists: Option<i64> =
            sqlx::query_scalar("SELECT id FROM users WHERE id = $1 AND deleted_at IS NULL LIMIT 1")
                .bind(mid)
                .fetch_optional(&mut *conn)
                .await?;
        if exists.is_none() {
            return Err(PosRepoError::NotFound(
                "حساب المدير المحدد غير موجود".to_string(),
            ));
        }
    }
    Ok(())
}

async fn load_owner_branch_conn(
    conn: &mut PgConnection,
    branch_id: i64,
) -> Result<OwnerBranchRow, PosRepoError> {
    let sql = format!("{OWNER_BRANCHES_SQL} WHERE b.id = $1 LIMIT 1");
    sqlx::query_as::<_, OwnerBranchRow>(&sql)
        .bind(branch_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("الفرع غير موجود".to_string()))
}

async fn load_owner_user_conn(
    conn: &mut PgConnection,
    user_id: i64,
) -> Result<OwnerUserRow, PosRepoError> {
    let sql = format!("{OWNER_USERS_SQL} AND u.id = $1 LIMIT 1");
    sqlx::query_as::<_, OwnerUserRow>(&sql)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("المستخدم غير موجود".to_string()))
}

fn attach_share_percent(rows: Vec<BranchPerfRawRow>) -> Vec<BranchPerformanceRow> {
    let total: Decimal = rows.iter().map(|r| r.sales_30d).sum();
    let hundred = Decimal::from(100);
    rows.into_iter()
        .map(|r| {
            let share = if total > Decimal::ZERO {
                ((r.sales_30d * hundred) / total).round_dp(1)
            } else {
                Decimal::ZERO
            };
            BranchPerformanceRow {
                branch_id: r.branch_id,
                branch_name: r.branch_name,
                sales_today: r.sales_today,
                sales_30d: r.sales_30d,
                orders_count: r.orders_count,
                share_percent: share,
            }
        })
        .collect()
}

pub async fn get_owner_overview(
    pool: &PgPool,
    branch_id: Option<i64>,
) -> Result<OwnerOverview, PosRepoError> {
    let mut conn = pool.acquire().await?;
    let (currency_code, currency_symbol) = load_default_currency_conn(&mut conn).await?;

    let (net_sales_today, discounts_today, paid_orders_today): (Decimal, Decimal, i64) =
        sqlx::query_as(
            "SELECT COALESCE(SUM(final_amount), 0::NUMERIC),
                    COALESCE(SUM(discount), 0::NUMERIC),
                    COUNT(*)
             FROM invoices
             WHERE status = 'completed'
               AND deleted_at IS NULL
               AND created_at >= DATE_TRUNC('day', NOW())
               AND ($1::BIGINT IS NULL OR branch_id = $1)",
        )
        .bind(branch_id)
        .fetch_one(&mut *conn)
        .await?;

    let (net_sales_30d, paid_orders_30d): (Decimal, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(final_amount), 0::NUMERIC),
                COUNT(*)
         FROM invoices
         WHERE status = 'completed'
           AND deleted_at IS NULL
           AND created_at >= DATE_TRUNC('day', NOW()) - INTERVAL '29 days'
           AND ($1::BIGINT IS NULL OR branch_id = $1)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let average_ticket = if paid_orders_30d > 0 {
        (net_sales_30d / Decimal::from(paid_orders_30d)).round_dp(2)
    } else {
        Decimal::ZERO
    };

    let cancelled_orders_today: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM orders
         WHERE deleted_at IS NULL
           AND status = 'cancelled'
           AND created_at >= DATE_TRUNC('day', NOW())
           AND ($1::BIGINT IS NULL OR branch_id = $1)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let active_branches: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM branches WHERE ($1::BIGINT IS NULL OR id = $1)")
            .bind(branch_id)
            .fetch_one(&mut *conn)
            .await?;
    let total_users: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users WHERE deleted_at IS NULL AND ($1::BIGINT IS NULL OR branch_id = $1)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;
    let total_products: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM products p
         WHERE ($1::BIGINT IS NULL
                OR NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
                OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $1))",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;
    let total_categories: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM product_categories c
         WHERE ($1::BIGINT IS NULL
                OR NOT EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id)
                OR EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id AND cb.branch_id = $1))",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let (open_tickets, awaiting_kitchen): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE status IN ('pending', 'preparing', 'ready', 'delivered')),
                COUNT(*) FILTER (WHERE status IN ('pending', 'preparing'))
         FROM orders
         WHERE deleted_at IS NULL AND ($1::BIGINT IS NULL OR branch_id = $1)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let (tables_total, tables_occupied): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE status = 'occupied')
         FROM tables
         WHERE ($1::BIGINT IS NULL OR branch_id = $1)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let active_shifts = sqlx::query_as::<_, ActiveShiftOverviewRow>(
        "SELECT cs.id AS shift_id,
                cs.branch_id,
                b.name AS branch_name,
                cs.cashier_id,
                u.name AS cashier_name,
                cs.opened_at,
                cs.opening_cash,
                COALESCE((
                  SELECT COUNT(*)
                  FROM invoices i
                  WHERE i.shift_id = cs.id AND i.status = 'completed' AND i.deleted_at IS NULL
                ), 0) AS invoices_count,
                COALESCE((
                  SELECT SUM(i.final_amount)
                  FROM invoices i
                  WHERE i.shift_id = cs.id AND i.status = 'completed' AND i.deleted_at IS NULL
                ), 0::NUMERIC) AS sales_total
         FROM cashier_shifts cs
         JOIN branches b ON b.id = cs.branch_id
         JOIN users u ON u.id = cs.cashier_id
         WHERE cs.status = 'open'
           AND ($1::BIGINT IS NULL OR cs.branch_id = $1)
         ORDER BY cs.opened_at ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;
    let active_shifts_count = active_shifts.len() as i64;

    let (unpaid_cod_orders_count, unpaid_cod_total): (i64, Decimal) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(amount), 0::NUMERIC)
         FROM orders
         WHERE deleted_at IS NULL
           AND order_type = 'delivery'
           AND COALESCE(payment_status, 'unpaid') = 'unpaid'
           AND status <> 'cancelled'
           AND ($1::BIGINT IS NULL OR branch_id = $1)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let active_drivers_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM delivery_drivers WHERE is_active = TRUE AND ($1::BIGINT IS NULL OR branch_id = $1)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let modifier_groups_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM modifier_groups WHERE is_active = TRUE AND ($1::BIGINT IS NULL OR branch_id IS NULL OR branch_id = $1)",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let payment_breakdown_today = sqlx::query_as::<_, PaymentBreakdownRow>(
        "SELECT COALESCE(NULLIF(payment_method, ''), 'cash') AS payment_method,
                COUNT(*) AS invoices_count,
                COALESCE(SUM(final_amount), 0::NUMERIC) AS total_amount
         FROM invoices
         WHERE status = 'completed'
           AND deleted_at IS NULL
           AND created_at >= DATE_TRUNC('day', NOW())
           AND ($1::BIGINT IS NULL OR branch_id = $1)
         GROUP BY 1
         ORDER BY total_amount DESC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let global_cfg = get_owner_settings(pool).await?;
    let branch_override_cfg = if let Some(bid) = branch_id {
        get_branch_settings(pool, bid).await.ok()
    } else {
        None
    };
    let inventory_enabled = branch_override_cfg
        .as_ref()
        .map_or(global_cfg.inventory_enabled, |c| c.inventory_enabled);
    let allow_negative_stock = branch_override_cfg
        .as_ref()
        .map_or(global_cfg.allow_negative_stock, |c| c.allow_negative_stock);
    let remote_access_cfg = get_remote_access_settings(pool).await?;
    let require_open_shift_for_sales = branch_override_cfg
        .as_ref()
        .map_or(global_cfg.require_open_shift_for_sales, |c| {
            c.require_open_shift_for_sales
        });

    let inv_override_rows: Vec<(i64, Option<String>)> = sqlx::query_as(
        "SELECT branch_id, setting_value FROM branch_settings WHERE setting_key = 'inventory_enabled'",
    )
    .fetch_all(&mut *conn)
    .await?;
    let inv_override_map: HashMap<i64, bool> = inv_override_rows
        .into_iter()
        .filter_map(|(bid, val)| val.map(|v| (bid, v == "1" || v == "true")))
        .collect();

    let materials = crate::manager_repo::list_materials_with_stock(pool, branch_id).await?;
    let materials_count = materials
        .iter()
        .map(|m| m.material_id)
        .collect::<HashSet<i64>>()
        .len() as i64;

    let inv_items = crate::manager_repo::list_owner_inventory(pool, branch_id).await?;

    let mut low_stock_count: i64 = 0;
    let mut out_of_stock_count: i64 = 0;
    let mut materials_low_stock_count: i64 = 0;
    let mut materials_out_of_stock_count: i64 = 0;
    let mut recipe_out_of_stock_count: i64 = 0;
    let mut critical_stock_watch: Vec<OverviewStockAlertRow> = Vec::new();

    for m in materials {
        if !m.is_active {
            continue;
        }
        let br_inv_enabled = inv_override_map
            .get(&m.branch_id)
            .copied()
            .unwrap_or(global_cfg.inventory_enabled);
        if !br_inv_enabled {
            continue;
        }
        if m.quantity <= Decimal::ZERO {
            out_of_stock_count += 1;
            materials_out_of_stock_count += 1;
            critical_stock_watch.push(OverviewStockAlertRow {
                kind: "material".to_string(),
                branch_id: m.branch_id,
                branch_name: m.branch_name,
                item_id: m.material_id,
                name: m.name,
                subtitle: m.category,
                status: "out".to_string(),
                quantity_display: format!(
                    "{} {}",
                    format_qty_clean(m.quantity),
                    unit_label_ar(&m.unit)
                ),
                limiting_material_name: None,
            });
        } else if m.quantity <= m.min_stock_level {
            low_stock_count += 1;
            materials_low_stock_count += 1;
            critical_stock_watch.push(OverviewStockAlertRow {
                kind: "material".to_string(),
                branch_id: m.branch_id,
                branch_name: m.branch_name,
                item_id: m.material_id,
                name: m.name,
                subtitle: m.category,
                status: "low".to_string(),
                quantity_display: format!(
                    "{} {}",
                    format_qty_clean(m.quantity),
                    unit_label_ar(&m.unit)
                ),
                limiting_material_name: None,
            });
        }
    }

    for item in inv_items {
        if !item.track_inventory {
            continue;
        }
        let br_inv_enabled = inv_override_map
            .get(&item.branch_id)
            .copied()
            .unwrap_or(global_cfg.inventory_enabled);
        if !br_inv_enabled {
            continue;
        }

        if item.has_recipe {
            let cap = item.available_servings.unwrap_or(Decimal::ZERO);
            if cap <= Decimal::ZERO {
                out_of_stock_count += 1;
                recipe_out_of_stock_count += 1;
                critical_stock_watch.push(OverviewStockAlertRow {
                    kind: "recipe".to_string(),
                    branch_id: item.branch_id,
                    branch_name: item.branch_name,
                    item_id: item.variant_id,
                    name: item.product_name,
                    subtitle: Some(item.size),
                    status: "out".to_string(),
                    quantity_display: "يكفي لـ 0 بيعة".to_string(),
                    limiting_material_name: item.limiting_material_name,
                });
            } else if cap <= Decimal::from(5) {
                low_stock_count += 1;
                critical_stock_watch.push(OverviewStockAlertRow {
                    kind: "recipe".to_string(),
                    branch_id: item.branch_id,
                    branch_name: item.branch_name,
                    item_id: item.variant_id,
                    name: item.product_name,
                    subtitle: Some(item.size),
                    status: "low".to_string(),
                    quantity_display: format!("يكفي لـ {} بيعة", format_qty_clean(cap)),
                    limiting_material_name: item.limiting_material_name,
                });
            }
        } else if item.shared_product_stock {
            let cap = item.available_servings.unwrap_or(item.quantity);
            if cap <= Decimal::ZERO {
                out_of_stock_count += 1;
                critical_stock_watch.push(OverviewStockAlertRow {
                    kind: "direct".to_string(),
                    branch_id: item.branch_id,
                    branch_name: item.branch_name,
                    item_id: item.variant_id,
                    name: item.product_name,
                    subtitle: Some(item.size),
                    status: "out".to_string(),
                    quantity_display: "يكفي لـ 0 بيعة".to_string(),
                    limiting_material_name: None,
                });
            } else if cap <= Decimal::from(5) {
                low_stock_count += 1;
                critical_stock_watch.push(OverviewStockAlertRow {
                    kind: "direct".to_string(),
                    branch_id: item.branch_id,
                    branch_name: item.branch_name,
                    item_id: item.variant_id,
                    name: item.product_name,
                    subtitle: Some(item.size),
                    status: "low".to_string(),
                    quantity_display: format!("يكفي لـ {} بيعة", format_qty_clean(cap)),
                    limiting_material_name: None,
                });
            }
        } else if item.quantity <= Decimal::ZERO {
            out_of_stock_count += 1;
            critical_stock_watch.push(OverviewStockAlertRow {
                kind: "direct".to_string(),
                branch_id: item.branch_id,
                branch_name: item.branch_name,
                item_id: item.variant_id,
                name: item.product_name,
                subtitle: Some(item.size),
                status: "out".to_string(),
                quantity_display: format!(
                    "{} {}",
                    format_qty_clean(item.quantity),
                    unit_label_ar(&item.unit)
                ),
                limiting_material_name: None,
            });
        } else if item.quantity <= item.min_stock_level {
            low_stock_count += 1;
            critical_stock_watch.push(OverviewStockAlertRow {
                kind: "direct".to_string(),
                branch_id: item.branch_id,
                branch_name: item.branch_name,
                item_id: item.variant_id,
                name: item.product_name,
                subtitle: Some(item.size),
                status: "low".to_string(),
                quantity_display: format!(
                    "{} {}",
                    format_qty_clean(item.quantity),
                    unit_label_ar(&item.unit)
                ),
                limiting_material_name: None,
            });
        }
    }

    critical_stock_watch.sort_by(|a, b| {
        let sev_a = if a.status == "out" { 0 } else { 1 };
        let sev_b = if b.status == "out" { 0 } else { 1 };
        let kind_rank = |k: &str| match k {
            "material" => 0,
            "direct" => 1,
            _ => 2,
        };
        sev_a
            .cmp(&sev_b)
            .then_with(|| kind_rank(&a.kind).cmp(&kind_rank(&b.kind)))
            .then_with(|| a.name.cmp(&b.name))
    });
    critical_stock_watch.truncate(8);

    let sales_last_7_days = sqlx::query_as::<_, DailySalesPoint>(
        "SELECT d::DATE AS date,
                COALESCE((
                  SELECT SUM(i.final_amount)
                  FROM invoices i
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= d
                    AND i.created_at < d + INTERVAL '1 day'
                    AND ($1::BIGINT IS NULL OR i.branch_id = $1)
                ), 0::NUMERIC) AS current_sales,
                COALESCE((
                  SELECT SUM(i.final_amount)
                  FROM invoices i
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= d - INTERVAL '7 days'
                    AND i.created_at < d - INTERVAL '6 days'
                    AND ($1::BIGINT IS NULL OR i.branch_id = $1)
                ), 0::NUMERIC) AS previous_sales,
                COALESCE((
                  SELECT COUNT(*)
                  FROM invoices i
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= d
                    AND i.created_at < d + INTERVAL '1 day'
                    AND ($1::BIGINT IS NULL OR i.branch_id = $1)
                ), 0) AS orders_count
         FROM generate_series(
           DATE_TRUNC('day', NOW()) - INTERVAL '6 days',
           DATE_TRUNC('day', NOW()),
           INTERVAL '1 day'
         ) AS d
         ORDER BY d ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let perf_raw = sqlx::query_as::<_, BranchPerfRawRow>(
        "SELECT b.id AS branch_id,
                b.name AS branch_name,
                COALESCE(SUM(i.final_amount) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= DATE_TRUNC('day', NOW())
                ), 0::NUMERIC) AS sales_today,
                COALESCE(SUM(i.final_amount) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= DATE_TRUNC('day', NOW()) - INTERVAL '29 days'
                ), 0::NUMERIC) AS sales_30d,
                COUNT(i.id) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= DATE_TRUNC('day', NOW()) - INTERVAL '29 days'
                ) AS orders_count
         FROM branches b
         LEFT JOIN invoices i ON i.branch_id = b.id
         WHERE ($1::BIGINT IS NULL OR b.id = $1)
         GROUP BY b.id, b.name
         ORDER BY sales_30d DESC, b.id ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let recent_orders = sqlx::query_as::<_, OwnerRecentOrderRow>(
        "SELECT o.id,
                o.daily_order_number,
                o.branch_id,
                b.name AS branch_name,
                o.order_type,
                o.status,
                o.amount,
                o.created_at
         FROM orders o
         JOIN branches b ON b.id = o.branch_id
         WHERE o.deleted_at IS NULL
           AND ($1::BIGINT IS NULL OR o.branch_id = $1)
         ORDER BY o.created_at DESC, o.id DESC
         LIMIT 10",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    Ok(OwnerOverview {
        branch_id,
        currency_code,
        currency_symbol,
        net_sales_today,
        discounts_today,
        net_sales_30d,
        paid_orders_today,
        paid_orders_30d,
        cancelled_orders_today,
        average_ticket,
        active_branches,
        total_users,
        total_products,
        total_categories,
        open_tickets,
        awaiting_kitchen,
        tables_total,
        tables_occupied,
        active_shifts_count,
        active_shifts,
        unpaid_cod_orders_count,
        unpaid_cod_total,
        active_drivers_count,
        modifier_groups_count,
        inventory_enabled,
        allow_negative_stock,
        require_open_shift_for_sales,
        remote_access_enabled: remote_access_cfg.remote_access_enabled,
        low_stock_count,
        out_of_stock_count,
        materials_count,
        materials_low_stock_count,
        materials_out_of_stock_count,
        recipe_out_of_stock_count,
        critical_stock_watch,
        payment_breakdown_today,
        sales_last_7_days,
        branch_performance: attach_share_percent(perf_raw),
        recent_orders,
    })
}

pub async fn list_owner_branches(pool: &PgPool) -> Result<Vec<OwnerBranchRow>, PosRepoError> {
    let sql = format!("{OWNER_BRANCHES_SQL} ORDER BY b.id ASC");
    sqlx::query_as::<_, OwnerBranchRow>(&sql)
        .fetch_all(pool)
        .await
        .map_err(Into::into)
}

pub async fn create_branch(
    pool: &PgPool,
    input: BranchUpsertInput,
) -> Result<OwnerBranchRow, PosRepoError> {
    let name = input.name.trim();
    let address = input.address.trim();
    if name.is_empty() || address.is_empty() {
        return Err(PosRepoError::Validation(
            "اسم الفرع والعنوان مطلوبان".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    validate_manager_opt_conn(&mut tx, input.manager_id).await?;
    let phone = input
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let branch_id: i64 = sqlx::query_scalar(
        "INSERT INTO branches (name, address, phone, manager_id)
         VALUES ($1, $2, $3, $4)
         RETURNING id",
    )
    .bind(name)
    .bind(address)
    .bind(phone)
    .bind(input.manager_id)
    .fetch_one(&mut *tx)
    .await?;

    let row = load_owner_branch_conn(&mut tx, branch_id).await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn update_branch(
    pool: &PgPool,
    branch_id: i64,
    input: BranchUpsertInput,
) -> Result<OwnerBranchRow, PosRepoError> {
    let name = input.name.trim();
    let address = input.address.trim();
    if name.is_empty() || address.is_empty() {
        return Err(PosRepoError::Validation(
            "اسم الفرع والعنوان مطلوبان".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let _ = load_owner_branch_conn(&mut tx, branch_id).await?;
    validate_manager_opt_conn(&mut tx, input.manager_id).await?;
    let phone = input
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    sqlx::query(
        "UPDATE branches SET name = $1, address = $2, phone = $3, manager_id = $4 WHERE id = $5",
    )
    .bind(name)
    .bind(address)
    .bind(phone)
    .bind(input.manager_id)
    .bind(branch_id)
    .execute(&mut *tx)
    .await?;

    let row = load_owner_branch_conn(&mut tx, branch_id).await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn delete_branch(pool: &PgPool, branch_id: i64) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    let branch = load_owner_branch_conn(&mut tx, branch_id).await?;

    let total_branches: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM branches")
        .fetch_one(&mut *tx)
        .await?;
    if total_branches <= 1 {
        return Err(PosRepoError::Conflict(
            "لا يمكن حذف الفرع الوحيد في النظام".to_string(),
        ));
    }

    let has_activity: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM orders WHERE branch_id = $1
           UNION ALL
           SELECT 1 FROM invoices WHERE branch_id = $1
           UNION ALL
           SELECT 1 FROM tables WHERE branch_id = $1
         )",
    )
    .bind(branch_id)
    .fetch_one(&mut *tx)
    .await?;
    if has_activity {
        return Err(PosRepoError::Conflict(
            "لا يمكن حذف فرع يحتوي على طلبات أو فواتير أو طاولات".to_string(),
        ));
    }

    sqlx::query("DELETE FROM branches WHERE id = $1")
        .bind(branch_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(branch.name)
}

pub async fn list_owner_catalog(pool: &PgPool) -> Result<OwnerCatalog, PosRepoError> {
    let mut conn = pool.acquire().await?;

    let cats_raw = sqlx::query_as::<_, OwnerCatDbRow>(
        "SELECT c.id,
                c.name,
                c.name_ar,
                c.name_en,
                c.description,
                c.availability,
                COUNT(p.id) AS product_count
         FROM product_categories c
         LEFT JOIN products p ON p.category_id = c.id
         GROUP BY c.id, c.name, c.name_ar, c.name_en, c.description, c.availability
         ORDER BY c.id ASC",
    )
    .fetch_all(&mut *conn)
    .await?;

    let cat_branches: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT category_id, branch_id FROM category_branches ORDER BY branch_id ASC",
    )
    .fetch_all(&mut *conn)
    .await?;

    let cat_mod_links: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT category_id, modifier_group_id FROM category_modifier_groups ORDER BY modifier_group_id ASC",
    )
    .fetch_all(&mut *conn)
    .await?;

    let categories = cats_raw
        .into_iter()
        .map(|c| OwnerCategoryRow {
            id: c.id,
            name: c.name,
            name_ar: c.name_ar,
            name_en: c.name_en,
            description: c.description,
            availability: c.availability,
            branch_ids: cat_branches
                .iter()
                .filter(|(cid, _)| *cid == c.id)
                .map(|(_, bid)| *bid)
                .collect(),
            modifier_group_ids: cat_mod_links
                .iter()
                .filter(|(cid, _)| *cid == c.id)
                .map(|(_, gid)| *gid)
                .collect(),
            product_count: c.product_count,
        })
        .collect();

    let prods_raw = sqlx::query_as::<_, OwnerProdDbRow>(
        "SELECT p.id,
                p.name,
                p.description,
                p.category_id,
                pc.name AS category_name,
                p.price,
                p.cost_price,
                p.use_variants,
                p.availability,
                p.requires_barista,
                COALESCE(p.stock_unit, 'piece') AS stock_unit,
                COALESCE(p.track_inventory, TRUE) AS track_inventory,
                COALESCE(p.sell_by_weight, FALSE) AS sell_by_weight,
                COALESCE(p.shared_product_stock, FALSE) AS shared_product_stock
         FROM products p
         LEFT JOIN product_categories pc ON pc.id = p.category_id
         ORDER BY p.id ASC",
    )
    .fetch_all(&mut *conn)
    .await?;

    let prod_branches: Vec<(i64, i64)> =
        sqlx::query_as("SELECT product_id, branch_id FROM product_branches ORDER BY branch_id ASC")
            .fetch_all(&mut *conn)
            .await?;

    let prod_mod_links: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT product_id, modifier_group_id FROM product_modifier_groups ORDER BY modifier_group_id ASC",
    )
    .fetch_all(&mut *conn)
    .await?;

    let variants_raw = sqlx::query_as::<_, OwnerVariantDbRow>(
        "SELECT id, product_id, size, price, cost_price,
                COALESCE(stock_deduction_qty, 1) AS stock_deduction_qty,
                COALESCE(stock_deduction_unit, 'piece') AS stock_deduction_unit
         FROM product_variants
         ORDER BY price ASC, id ASC",
    )
    .fetch_all(&mut *conn)
    .await?;

    let recipe_rows = sqlx::query_as::<_, VariantRecipeDbRow>(
        "SELECT r.product_variant_id,
                r.material_id,
                m.name AS material_name,
                m.unit AS material_unit,
                r.quantity_required,
                r.unit
         FROM variant_stock_recipes r
         JOIN inventory_materials m ON m.id = r.material_id
         ORDER BY r.id ASC",
    )
    .fetch_all(&mut *conn)
    .await?;

    let variants: Vec<OwnerVariantRow> = variants_raw
        .into_iter()
        .map(|v| {
            let recipes = recipe_rows
                .iter()
                .filter(|r| r.product_variant_id == v.id)
                .map(|r| VariantRecipeItem {
                    material_id: r.material_id,
                    material_name: Some(r.material_name.clone()),
                    material_unit: Some(r.material_unit.clone()),
                    quantity_required: r.quantity_required,
                    unit: r.unit.clone(),
                })
                .collect();
            OwnerVariantRow {
                id: v.id,
                product_id: v.product_id,
                size: v.size,
                price: v.price,
                cost_price: v.cost_price,
                stock_deduction_qty: v.stock_deduction_qty,
                stock_deduction_unit: v.stock_deduction_unit,
                recipes,
            }
        })
        .collect();

    let products = prods_raw
        .into_iter()
        .map(|p| {
            let p_variants: Vec<OwnerVariantRow> = variants
                .iter()
                .filter(|v| v.product_id == p.id)
                .cloned()
                .collect();
            let base_price = p
                .price
                .or_else(|| p_variants.first().map(|v| v.price))
                .unwrap_or(Decimal::ZERO);
            OwnerProductRow {
                id: p.id,
                name: p.name,
                description: p.description,
                category_id: p.category_id,
                category_name: p.category_name,
                price: base_price,
                cost_price: p.cost_price,
                use_variants: p.use_variants,
                availability: p.availability,
                requires_barista: p.requires_barista,
                stock_unit: p.stock_unit,
                track_inventory: p.track_inventory,
                sell_by_weight: p.sell_by_weight,
                shared_product_stock: p.shared_product_stock,
                branch_ids: prod_branches
                    .iter()
                    .filter(|(pid, _)| *pid == p.id)
                    .map(|(_, bid)| *bid)
                    .collect(),
                modifier_group_ids: prod_mod_links
                    .iter()
                    .filter(|(pid, _)| *pid == p.id)
                    .map(|(_, gid)| *gid)
                    .collect(),
                variants: p_variants,
            }
        })
        .collect();

    Ok(OwnerCatalog {
        categories,
        products,
    })
}

async fn sync_category_branches_conn(
    conn: &mut PgConnection,
    category_id: i64,
    branch_ids: &[i64],
) -> Result<(), PosRepoError> {
    let valid_ids = validate_branch_ids_conn(conn, branch_ids).await?;
    sqlx::query("DELETE FROM category_branches WHERE category_id = $1")
        .bind(category_id)
        .execute(&mut *conn)
        .await?;
    for bid in valid_ids {
        sqlx::query(
            "INSERT INTO category_branches (category_id, branch_id)
             VALUES ($1, $2)
             ON CONFLICT (category_id, branch_id) DO NOTHING",
        )
        .bind(category_id)
        .bind(bid)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

pub async fn create_category(
    pool: &PgPool,
    input: CategoryUpsertInput,
) -> Result<OwnerCategoryRow, PosRepoError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الفئة مطلوب".to_string()));
    }

    let mut tx = pool.begin().await?;
    let name_ar = input
        .name_ar
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let name_en = input
        .name_en
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let desc = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let res = sqlx::query_scalar::<_, i64>(
        "INSERT INTO product_categories (name, name_ar, name_en, description, availability)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id",
    )
    .bind(name)
    .bind(name_ar)
    .bind(name_en)
    .bind(desc)
    .bind(input.availability)
    .fetch_one(&mut *tx)
    .await;

    let cat_id = match res {
        Ok(id) => id,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(PosRepoError::Conflict("اسم الفئة موجود بالفعل".to_string()));
        }
        Err(err) => return Err(PosRepoError::Database(err)),
    };

    sync_category_branches_conn(&mut tx, cat_id, &input.branch_ids).await?;
    if let Some(group_ids) = input.modifier_group_ids.as_deref() {
        sync_category_modifier_groups_conn(&mut tx, cat_id, group_ids).await?;
    }
    tx.commit().await?;

    let catalog = list_owner_catalog(pool).await?;
    catalog
        .categories
        .into_iter()
        .find(|c| c.id == cat_id)
        .ok_or_else(|| PosRepoError::NotFound("الفئة غير موجودة".to_string()))
}

pub async fn update_category(
    pool: &PgPool,
    category_id: i64,
    input: CategoryUpsertInput,
) -> Result<OwnerCategoryRow, PosRepoError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الفئة مطلوب".to_string()));
    }

    let mut tx = pool.begin().await?;
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT id FROM product_categories WHERE id = $1 LIMIT 1")
            .bind(category_id)
            .fetch_optional(&mut *tx)
            .await?;
    if exists.is_none() {
        return Err(PosRepoError::NotFound("الفئة غير موجودة".to_string()));
    }

    let name_ar = input
        .name_ar
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let name_en = input
        .name_en
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let desc = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let res = sqlx::query(
        "UPDATE product_categories
         SET name = $1, name_ar = $2, name_en = $3, description = $4, availability = $5, updated_at = NOW()
         WHERE id = $6",
    )
    .bind(name)
    .bind(name_ar)
    .bind(name_en)
    .bind(desc)
    .bind(input.availability)
    .bind(category_id)
    .execute(&mut *tx)
    .await;

    if let Err(err) = res {
        if let sqlx::Error::Database(db_err) = &err {
            if db_err.code().as_deref() == Some("23505") {
                return Err(PosRepoError::Conflict(
                    "اسم الفئة مستخدم بالفعل".to_string(),
                ));
            }
        }
        return Err(PosRepoError::Database(err));
    }

    sqlx::query("UPDATE products SET category = $1 WHERE category_id = $2")
        .bind(name)
        .bind(category_id)
        .execute(&mut *tx)
        .await?;

    sync_category_branches_conn(&mut tx, category_id, &input.branch_ids).await?;
    if let Some(group_ids) = input.modifier_group_ids.as_deref() {
        sync_category_modifier_groups_conn(&mut tx, category_id, group_ids).await?;
    }
    tx.commit().await?;

    let catalog = list_owner_catalog(pool).await?;
    catalog
        .categories
        .into_iter()
        .find(|c| c.id == category_id)
        .ok_or_else(|| PosRepoError::NotFound("الفئة غير موجودة".to_string()))
}

pub async fn delete_category(pool: &PgPool, category_id: i64) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    let name: Option<String> =
        sqlx::query_scalar("SELECT name FROM product_categories WHERE id = $1 LIMIT 1")
            .bind(category_id)
            .fetch_optional(&mut *tx)
            .await?;
    let cat_name = name.ok_or_else(|| PosRepoError::NotFound("الفئة غير موجودة".to_string()))?;

    let linked_products: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM products WHERE category_id = $1")
            .bind(category_id)
            .fetch_one(&mut *tx)
            .await?;
    if linked_products > 0 {
        return Err(PosRepoError::Conflict(
            "لا يمكن حذف فئة تحتوي على أصناف مرتبطة".to_string(),
        ));
    }

    sqlx::query("DELETE FROM product_categories WHERE id = $1")
        .bind(category_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(cat_name)
}

type NormalizedVariantsResult = (
    Vec<ProductVariantInput>,
    bool,
    Decimal,
    Option<Decimal>,
    String,
);

fn normalize_product_variants(
    input: &ProductUpsertInput,
) -> Result<NormalizedVariantsResult, PosRepoError> {
    let raw_unit = input.stock_unit.trim();
    if !raw_unit.is_empty() && !is_valid_unit(raw_unit) {
        return Err(PosRepoError::Validation(format!(
            "وحدة القياس '{raw_unit}' غير صالحة"
        )));
    }
    let stock_unit = normalize_unit(raw_unit).to_string();

    let mut variants = if input.variants.is_empty() {
        vec![ProductVariantInput {
            id: None,
            size: "قياسي".to_string(),
            price: input.price,
            cost_price: input.cost_price,
            stock_deduction_qty: Decimal::ONE,
            stock_deduction_unit: stock_unit.clone(),
            recipes: Vec::new(),
        }]
    } else {
        input.variants.clone()
    };

    let mut seen_sizes = HashSet::new();
    for v in &mut variants {
        let trimmed = v.size.trim().to_string();
        if trimmed.is_empty() {
            return Err(PosRepoError::Validation(
                "اسم الحجم مطلوب لكل متغير".to_string(),
            ));
        }
        if v.price < Decimal::ZERO {
            return Err(PosRepoError::Validation(
                "سعر البيع لا يمكن أن يكون سالباً".to_string(),
            ));
        }
        if v.cost_price.is_some_and(|c| c < Decimal::ZERO) {
            return Err(PosRepoError::Validation(
                "سعر التكلفة لا يمكن أن يكون سالباً".to_string(),
            ));
        }
        if v.stock_deduction_qty <= Decimal::ZERO {
            v.stock_deduction_qty = Decimal::ONE;
        }
        let ded_unit_raw = v.stock_deduction_unit.trim();
        let ded_unit = if ded_unit_raw.is_empty() {
            stock_unit.clone()
        } else if !is_valid_unit(ded_unit_raw) {
            return Err(PosRepoError::Validation(format!(
                "وحدة الخصم '{ded_unit_raw}' غير صالحة"
            )));
        } else {
            normalize_unit(ded_unit_raw).to_string()
        };
        if v.recipes.is_empty() && !units_compatible(&ded_unit, &stock_unit) {
            return Err(PosRepoError::Validation(format!(
                "وحدة الخصم ({ded_unit}) للحجم '{trimmed}' غير متوافقة مع وحدة مخزون الصنف ({stock_unit})"
            )));
        }
        v.stock_deduction_unit = ded_unit;

        if !seen_sizes.insert(trimmed.to_lowercase()) {
            return Err(PosRepoError::Validation(
                "لا يمكن تكرار اسم الحجم داخل نفس الصنف".to_string(),
            ));
        }
        v.size = trimmed;
    }

    let base_price = if input.price >= Decimal::ZERO {
        variants.first().map(|v| v.price).unwrap_or(input.price)
    } else {
        return Err(PosRepoError::Validation(
            "سعر الصنف لا يمكن أن يكون سالباً".to_string(),
        ));
    };
    let base_cost = variants
        .first()
        .and_then(|v| v.cost_price)
        .or(input.cost_price);
    let use_variants = input.use_variants || variants.len() > 1;
    Ok((variants, use_variants, base_price, base_cost, stock_unit))
}

pub(crate) async fn sync_variant_recipes_conn(
    conn: &mut PgConnection,
    variant_id: i64,
    recipes: &[VariantRecipeInput],
) -> Result<(), PosRepoError> {
    sqlx::query("DELETE FROM variant_stock_recipes WHERE product_variant_id = $1")
        .bind(variant_id)
        .execute(&mut *conn)
        .await?;

    let mut seen_materials = HashSet::new();
    for item in recipes {
        if item.quantity_required <= Decimal::ZERO {
            return Err(PosRepoError::Validation(
                "كمية المكون في الوصفة يجب أن تكون أكبر من صفر".to_string(),
            ));
        }
        if !seen_materials.insert(item.material_id) {
            return Err(PosRepoError::Validation(
                "لا يمكن تكرار نفس المادة الخام مرتين داخل وصفة الحجم الواحد".to_string(),
            ));
        }
        let mat_unit_opt: Option<String> =
            sqlx::query_scalar("SELECT unit FROM inventory_materials WHERE id = $1 LIMIT 1")
                .bind(item.material_id)
                .fetch_optional(&mut *conn)
                .await?;

        let mat_unit = mat_unit_opt.ok_or_else(|| {
            PosRepoError::NotFound("إحدى المواد الخام المحددة في الوصفة غير موجودة".to_string())
        })?;

        let recipe_unit = if item.unit.trim().is_empty() {
            mat_unit.clone()
        } else {
            normalize_unit(&item.unit).to_string()
        };

        if !units_compatible(&recipe_unit, &mat_unit) {
            return Err(PosRepoError::Validation(format!(
                "وحدة الوصفة ({recipe_unit}) غير متوافقة مع وحدة المادة الخام ({mat_unit})"
            )));
        }

        sqlx::query(
            "INSERT INTO variant_stock_recipes (product_variant_id, material_id, quantity_required, unit)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(variant_id)
        .bind(item.material_id)
        .bind(item.quantity_required.round_dp(3))
        .bind(&recipe_unit)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn sync_product_branches_and_inventory_conn(
    conn: &mut PgConnection,
    product_id: i64,
    branch_ids: &[i64],
    variant_ids: &[i64],
    stock_unit: &str,
) -> Result<(), PosRepoError> {
    let valid_ids = validate_branch_ids_conn(conn, branch_ids).await?;
    sqlx::query("DELETE FROM product_branches WHERE product_id = $1")
        .bind(product_id)
        .execute(&mut *conn)
        .await?;

    for bid in &valid_ids {
        sqlx::query(
            "INSERT INTO product_branches (product_id, branch_id)
             VALUES ($1, $2)
             ON CONFLICT (product_id, branch_id) DO NOTHING",
        )
        .bind(product_id)
        .bind(bid)
        .execute(&mut *conn)
        .await?;
    }

    let target_branches = if valid_ids.is_empty() {
        sqlx::query_scalar::<_, i64>("SELECT id FROM branches")
            .fetch_all(&mut *conn)
            .await?
    } else {
        valid_ids
    };

    for bid in target_branches {
        for vid in variant_ids {
            sqlx::query(
                "INSERT INTO inventory (product_variant_id, branch_id, quantity, unit)
                 VALUES ($1, $2, 0, $3)
                 ON CONFLICT (branch_id, product_variant_id)
                 DO UPDATE SET unit = EXCLUDED.unit",
            )
            .bind(vid)
            .bind(bid)
            .bind(stock_unit)
            .execute(&mut *conn)
            .await?;
        }
    }

    Ok(())
}

async fn resolve_category_name_conn(
    conn: &mut PgConnection,
    category_id: Option<i64>,
) -> Result<Option<String>, PosRepoError> {
    if let Some(cid) = category_id {
        let name: Option<String> =
            sqlx::query_scalar("SELECT name FROM product_categories WHERE id = $1 LIMIT 1")
                .bind(cid)
                .fetch_optional(&mut *conn)
                .await?;
        let resolved =
            name.ok_or_else(|| PosRepoError::NotFound("الفئة المحددة غير موجودة".to_string()))?;
        Ok(Some(resolved))
    } else {
        Ok(None)
    }
}

pub async fn create_product(
    pool: &PgPool,
    input: ProductUpsertInput,
) -> Result<OwnerProductRow, PosRepoError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الصنف مطلوب".to_string()));
    }

    let (variants, use_variants, base_price, base_cost, stock_unit) =
        normalize_product_variants(&input)?;
    let desc = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    let category_name = resolve_category_name_conn(&mut tx, input.category_id).await?;

    let prod_id: i64 = sqlx::query_scalar(
        "INSERT INTO products
         (name, description, category, category_id, price, cost_price, use_variants, availability, requires_barista,
          stock_unit, track_inventory, sell_by_weight, shared_product_stock)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         RETURNING id",
    )
    .bind(&name)
    .bind(desc)
    .bind(category_name.as_deref())
    .bind(input.category_id)
    .bind(base_price)
    .bind(base_cost)
    .bind(use_variants)
    .bind(input.availability)
    .bind(input.requires_barista)
    .bind(&stock_unit)
    .bind(input.track_inventory)
    .bind(input.sell_by_weight)
    .bind(input.shared_product_stock)
    .fetch_one(&mut *tx)
    .await?;

    let mut variant_ids = Vec::with_capacity(variants.len());
    for v in variants {
        let vid: i64 = sqlx::query_scalar(
            "INSERT INTO product_variants (product_id, size, price, cost_price, stock_deduction_qty, stock_deduction_unit)
             VALUES ($1, $2, $3, $4, $5, $6)
             RETURNING id",
        )
        .bind(prod_id)
        .bind(&v.size)
        .bind(v.price)
        .bind(v.cost_price)
        .bind(v.stock_deduction_qty.round_dp(3))
        .bind(&v.stock_deduction_unit)
        .fetch_one(&mut *tx)
        .await?;
        sync_variant_recipes_conn(&mut tx, vid, &v.recipes).await?;
        variant_ids.push(vid);
    }

    sync_product_branches_and_inventory_conn(
        &mut tx,
        prod_id,
        &input.branch_ids,
        &variant_ids,
        &stock_unit,
    )
    .await?;
    if let Some(group_ids) = input.modifier_group_ids.as_deref() {
        sync_product_modifier_groups_conn(&mut tx, prod_id, group_ids).await?;
    }
    tx.commit().await?;

    let catalog = list_owner_catalog(pool).await?;
    catalog
        .products
        .into_iter()
        .find(|p| p.id == prod_id)
        .ok_or_else(|| PosRepoError::NotFound("الصنف غير موجود".to_string()))
}

pub async fn update_product(
    pool: &PgPool,
    product_id: i64,
    input: ProductUpsertInput,
) -> Result<OwnerProductRow, PosRepoError> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(PosRepoError::Validation("اسم الصنف مطلوب".to_string()));
    }

    let (variants, use_variants, base_price, base_cost, stock_unit) =
        normalize_product_variants(&input)?;
    let desc = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM products WHERE id = $1 LIMIT 1")
        .bind(product_id)
        .fetch_optional(&mut *tx)
        .await?;
    if exists.is_none() {
        return Err(PosRepoError::NotFound("الصنف غير موجود".to_string()));
    }

    let category_name = resolve_category_name_conn(&mut tx, input.category_id).await?;

    sqlx::query(
        "UPDATE products
         SET name = $1,
             description = $2,
             category = $3,
             category_id = $4,
             price = $5,
             cost_price = $6,
             use_variants = $7,
             availability = $8,
             requires_barista = $9,
             stock_unit = $10,
             track_inventory = $11,
             sell_by_weight = $12,
             shared_product_stock = $13,
             version = version + 1,
             updated_at = NOW()
         WHERE id = $14",
    )
    .bind(&name)
    .bind(desc)
    .bind(category_name.as_deref())
    .bind(input.category_id)
    .bind(base_price)
    .bind(base_cost)
    .bind(use_variants)
    .bind(input.availability)
    .bind(input.requires_barista)
    .bind(&stock_unit)
    .bind(input.track_inventory)
    .bind(input.sell_by_weight)
    .bind(input.shared_product_stock)
    .bind(product_id)
    .execute(&mut *tx)
    .await?;

    let mut kept_variant_ids = Vec::with_capacity(variants.len());
    for v in variants {
        let vid: i64 = if let Some(existing_vid) = v.id {
            let updated: Option<i64> = sqlx::query_scalar(
                "UPDATE product_variants
                 SET size = $1, price = $2, cost_price = $3, stock_deduction_qty = $4, stock_deduction_unit = $5, updated_at = NOW()
                 WHERE id = $6 AND product_id = $7
                 RETURNING id",
            )
            .bind(&v.size)
            .bind(v.price)
            .bind(v.cost_price)
            .bind(v.stock_deduction_qty.round_dp(3))
            .bind(&v.stock_deduction_unit)
            .bind(existing_vid)
            .bind(product_id)
            .fetch_optional(&mut *tx)
            .await?;

            updated.ok_or_else(|| {
                PosRepoError::NotFound("أحد أحجام الصنف المحددة غير موجود".to_string())
            })?
        } else {
            sqlx::query_scalar(
                "INSERT INTO product_variants (product_id, size, price, cost_price, stock_deduction_qty, stock_deduction_unit)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (product_id, size)
                 DO UPDATE SET price = EXCLUDED.price,
                               cost_price = EXCLUDED.cost_price,
                               stock_deduction_qty = EXCLUDED.stock_deduction_qty,
                               stock_deduction_unit = EXCLUDED.stock_deduction_unit,
                               updated_at = NOW()
                 RETURNING id",
            )
            .bind(product_id)
            .bind(&v.size)
            .bind(v.price)
            .bind(v.cost_price)
            .bind(v.stock_deduction_qty.round_dp(3))
            .bind(&v.stock_deduction_unit)
            .fetch_one(&mut *tx)
            .await?
        };
        sync_variant_recipes_conn(&mut tx, vid, &v.recipes).await?;
        kept_variant_ids.push(vid);
    }

    sqlx::query(
        "DELETE FROM product_variants
         WHERE product_id = $1 AND NOT (id = ANY($2))",
    )
    .bind(product_id)
    .bind(&kept_variant_ids)
    .execute(&mut *tx)
    .await?;

    sync_product_branches_and_inventory_conn(
        &mut tx,
        product_id,
        &input.branch_ids,
        &kept_variant_ids,
        &stock_unit,
    )
    .await?;
    if let Some(group_ids) = input.modifier_group_ids.as_deref() {
        sync_product_modifier_groups_conn(&mut tx, product_id, group_ids).await?;
    }
    tx.commit().await?;

    let catalog = list_owner_catalog(pool).await?;
    catalog
        .products
        .into_iter()
        .find(|p| p.id == product_id)
        .ok_or_else(|| PosRepoError::NotFound("الصنف غير موجود".to_string()))
}

pub async fn delete_product(pool: &PgPool, product_id: i64) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    let name: Option<String> =
        sqlx::query_scalar("SELECT name FROM products WHERE id = $1 LIMIT 1")
            .bind(product_id)
            .fetch_optional(&mut *tx)
            .await?;
    let prod_name = name.ok_or_else(|| PosRepoError::NotFound("الصنف غير موجود".to_string()))?;

    let has_orders: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM order_items WHERE product_id = $1)")
            .bind(product_id)
            .fetch_one(&mut *tx)
            .await?;
    if has_orders {
        return Err(PosRepoError::Conflict(
            "لا يمكن حذف صنف مرتبط بطلبات سابقة؛ يمكنك إيقاف توفره بدلاً من ذلك".to_string(),
        ));
    }

    sqlx::query("DELETE FROM products WHERE id = $1")
        .bind(product_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(prod_name)
}

pub async fn list_owner_users(
    pool: &PgPool,
    branch_id: Option<i64>,
) -> Result<Vec<OwnerUserRow>, PosRepoError> {
    let sql = format!(
        "{OWNER_USERS_SQL}
         AND ($1::BIGINT IS NULL OR u.branch_id = $1)
         ORDER BY CASE u.role
                    WHEN 'owner' THEN 1
                    WHEN 'branch_manager' THEN 2
                    WHEN 'cashier' THEN 3
                    WHEN 'waiter' THEN 4
                    WHEN 'employee' THEN 5
                    ELSE 6
                  END,
                  u.name ASC,
                  u.id ASC"
    );

    sqlx::query_as::<_, OwnerUserRow>(&sql)
        .bind(branch_id)
        .fetch_all(pool)
        .await
        .map_err(Into::into)
}

async fn validate_user_branch_assignment_conn(
    conn: &mut PgConnection,
    role: UserRole,
    branch_id: Option<i64>,
) -> Result<(), PosRepoError> {
    if role != UserRole::Owner && branch_id.is_none() {
        return Err(PosRepoError::Validation(
            "يجب تحديد الفرع لجميع الأدوار ما عدا المالك".to_string(),
        ));
    }
    if let Some(bid) = branch_id {
        let exists: Option<i64> =
            sqlx::query_scalar("SELECT id FROM branches WHERE id = $1 LIMIT 1")
                .bind(bid)
                .fetch_optional(&mut *conn)
                .await?;
        if exists.is_none() {
            return Err(PosRepoError::NotFound("الفرع المحدد غير موجود".to_string()));
        }
    }
    Ok(())
}

pub async fn create_owner_user(
    pool: &PgPool,
    input: OwnerUserCreateInput,
) -> Result<OwnerUserRow, PosRepoError> {
    let username = input.username.trim();
    if username.is_empty() {
        return Err(PosRepoError::Validation("اسم المستخدم مطلوب".to_string()));
    }
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation(
            "اسم المستخدم الكامل مطلوب".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    validate_user_branch_assignment_conn(&mut tx, input.role, input.branch_id).await?;

    let dup: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM users WHERE username = $1 AND deleted_at IS NULL LIMIT 1",
    )
    .bind(username)
    .fetch_optional(&mut *tx)
    .await?;
    if dup.is_some() {
        return Err(PosRepoError::Conflict(
            "اسم المستخدم مستخدم بالفعل".to_string(),
        ));
    }

    let email = input.email.trim();
    let phone = input
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let res = sqlx::query_scalar::<_, i64>(
        "INSERT INTO users (username, password, role, branch_id, name, email, phone)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id",
    )
    .bind(username)
    .bind(&input.password_hash)
    .bind(input.role.as_str())
    .bind(input.branch_id)
    .bind(name)
    .bind(email)
    .bind(phone)
    .fetch_one(&mut *tx)
    .await;

    let user_id = match res {
        Ok(id) => id,
        Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
            return Err(PosRepoError::Conflict(
                "اسم المستخدم مستخدم بالفعل".to_string(),
            ));
        }
        Err(err) => return Err(PosRepoError::Database(err)),
    };

    let row = load_owner_user_conn(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn update_owner_user(
    pool: &PgPool,
    input: OwnerUserUpdateInput,
) -> Result<OwnerUserRow, PosRepoError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(PosRepoError::Validation(
            "اسم المستخدم الكامل مطلوب".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let existing = load_owner_user_conn(&mut tx, input.user_id).await?;
    validate_user_branch_assignment_conn(&mut tx, input.role, input.branch_id).await?;

    if existing.role == "owner" && input.role != UserRole::Owner {
        let other_owners: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users WHERE role = 'owner' AND deleted_at IS NULL AND id <> $1",
        )
        .bind(input.user_id)
        .fetch_one(&mut *tx)
        .await?;
        if other_owners == 0 {
            return Err(PosRepoError::Conflict(
                "لا يمكن تغيير دور آخر حساب مالك نشط".to_string(),
            ));
        }
    }

    let email = input.email.trim();
    let phone = input
        .phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    sqlx::query(
        "UPDATE users
         SET name = $1, email = $2, phone = $3, role = $4, branch_id = $5, updated_at = NOW()
         WHERE id = $6",
    )
    .bind(name)
    .bind(email)
    .bind(phone)
    .bind(input.role.as_str())
    .bind(input.branch_id)
    .bind(input.user_id)
    .execute(&mut *tx)
    .await?;

    let row = load_owner_user_conn(&mut tx, input.user_id).await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn reset_owner_user_password(
    pool: &PgPool,
    user_id: i64,
    new_password_hash: &str,
) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    let existing = load_owner_user_conn(&mut tx, user_id).await?;

    sqlx::query("UPDATE users SET password = $1, updated_at = NOW() WHERE id = $2")
        .bind(new_password_hash)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM user_sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(existing.name)
}

pub async fn delete_owner_user(
    pool: &PgPool,
    actor_id: i64,
    user_id: i64,
) -> Result<String, PosRepoError> {
    if actor_id == user_id {
        return Err(PosRepoError::Validation(
            "لا يمكنك حذف حسابك الشخصي".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let existing = load_owner_user_conn(&mut tx, user_id).await?;

    if existing.role == "owner" {
        let other_owners: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users WHERE role = 'owner' AND deleted_at IS NULL AND id <> $1",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        if other_owners == 0 {
            return Err(PosRepoError::Conflict(
                "لا يمكن حذف آخر حساب مالك نشط".to_string(),
            ));
        }
    }

    sqlx::query("UPDATE users SET deleted_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("DELETE FROM user_sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(existing.name)
}

pub async fn get_financial_report(
    pool: &PgPool,
    start_date: NaiveDate,
    end_date: NaiveDate,
    branch_id: Option<i64>,
) -> Result<FinancialReport, PosRepoError> {
    if start_date > end_date {
        return Err(PosRepoError::Validation(
            "تاريخ البداية يجب أن يكون أقدم من أو مساوياً لتاريخ النهاية".to_string(),
        ));
    }

    let start_dt = start_date
        .and_hms_opt(0, 0, 0)
        .expect("valid start midnight")
        .and_utc();
    let end_exclusive = (end_date + Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .expect("valid end midnight")
        .and_utc();

    let mut conn = pool.acquire().await?;
    let (currency_code, currency_symbol) = load_default_currency_conn(&mut conn).await?;

    let (gross_sales, total_discounts, total_tax, total_service_charge, net_sales, invoices_count): (
        Decimal,
        Decimal,
        Decimal,
        Decimal,
        Decimal,
        i64,
    ) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount), 0::NUMERIC),
                COALESCE(SUM(discount), 0::NUMERIC),
                COALESCE(SUM(tax_amount), 0::NUMERIC),
                COALESCE(SUM(service_charge), 0::NUMERIC),
                COALESCE(SUM(final_amount), 0::NUMERIC),
                COUNT(*)
         FROM invoices
         WHERE status = 'completed'
           AND deleted_at IS NULL
           AND created_at >= $1
           AND created_at < $2
           AND ($3::BIGINT IS NULL OR branch_id = $3)",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    // A. Precompute recipe unit costs per product_variant_id using raw material unit conversion.
    let recipe_rows: Vec<(i64, Decimal, String, String, Decimal)> = sqlx::query_as(
        "SELECT r.product_variant_id,
                r.quantity_required,
                r.unit,
                m.unit AS material_unit,
                m.cost_per_unit
         FROM variant_stock_recipes r
         JOIN inventory_materials m ON m.id = r.material_id",
    )
    .fetch_all(&mut *conn)
    .await?;

    let mut recipe_cost_by_variant: HashMap<i64, Decimal> = HashMap::new();
    for (variant_id, qty_req, req_unit, mat_unit, cost_per_unit) in recipe_rows {
        if cost_per_unit <= Decimal::ZERO || qty_req <= Decimal::ZERO {
            continue;
        }
        let converted = convert_unit_quantity(qty_req, &req_unit, &mat_unit).unwrap_or(qty_req);
        *recipe_cost_by_variant
            .entry(variant_id)
            .or_insert(Decimal::ZERO) += converted * cost_per_unit;
    }

    // B. Attribute completed order items COGS by date, branch, order type, and product display name.
    #[derive(FromRow)]
    struct ItemCostRow {
        inv_date: NaiveDate,
        branch_id: i64,
        order_type: String,
        prod_name: String,
        variant_size: Option<String>,
        product_variant_id: Option<i64>,
        quantity: Decimal,
        pv_cost: Option<Decimal>,
        p_cost: Option<Decimal>,
        inv_cost: Option<Decimal>,
        ded_qty: Decimal,
        ded_unit: String,
        inv_unit: String,
    }

    let item_cost_rows: Vec<ItemCostRow> = sqlx::query_as(
        "SELECT (i.created_at AT TIME ZONE 'UTC')::DATE AS inv_date,
                i.branch_id,
                COALESCE(o.order_type, 'dine_in') AS order_type,
                COALESCE(p.name, '') AS prod_name,
                pv.size AS variant_size,
                oi.product_variant_id,
                oi.quantity::NUMERIC AS quantity,
                pv.cost_price AS pv_cost,
                p.cost_price AS p_cost,
                inv.cost_per_unit AS inv_cost,
                COALESCE(pv.stock_deduction_qty, 1::NUMERIC) AS ded_qty,
                COALESCE(pv.stock_deduction_unit, 'piece') AS ded_unit,
                COALESCE(inv.unit, 'piece') AS inv_unit
         FROM invoices i
         JOIN order_items oi ON oi.order_id = i.order_id
         LEFT JOIN orders o ON o.id = i.order_id
         LEFT JOIN product_variants pv ON pv.id = oi.product_variant_id
         LEFT JOIN products p ON p.id = oi.product_id
         LEFT JOIN inventory inv
           ON inv.product_variant_id = oi.product_variant_id
          AND inv.branch_id = i.branch_id
         WHERE i.status = 'completed'
           AND i.deleted_at IS NULL
           AND i.created_at >= $1
           AND i.created_at < $2
           AND ($3::BIGINT IS NULL OR i.branch_id = $3)",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut items_cogs = Decimal::ZERO;
    let mut daily_cost_map: HashMap<NaiveDate, Decimal> = HashMap::new();
    let mut branch_cost_map: HashMap<i64, Decimal> = HashMap::new();
    let mut order_type_cost_map: HashMap<String, Decimal> = HashMap::new();
    let mut product_cost_map: HashMap<String, Decimal> = HashMap::new();

    for row in item_cost_rows {
        let recipe_unit_cost = row
            .product_variant_id
            .and_then(|vid| recipe_cost_by_variant.get(&vid).copied())
            .filter(|c| *c > Decimal::ZERO);
        let unit_cost = if let Some(rc) = recipe_unit_cost {
            rc
        } else if let Some(c) = row.pv_cost.filter(|c| *c > Decimal::ZERO) {
            c
        } else if let Some(c) = row.p_cost.filter(|c| *c > Decimal::ZERO) {
            c
        } else if let Some(c) = row.inv_cost.filter(|c| *c > Decimal::ZERO) {
            let ded = convert_unit_quantity(row.ded_qty, &row.ded_unit, &row.inv_unit)
                .unwrap_or(row.ded_qty);
            c * ded
        } else {
            Decimal::ZERO
        };

        let line_cost = row.quantity * unit_cost;
        items_cogs += line_cost;
        *daily_cost_map.entry(row.inv_date).or_insert(Decimal::ZERO) += line_cost;
        *branch_cost_map
            .entry(row.branch_id)
            .or_insert(Decimal::ZERO) += line_cost;
        *order_type_cost_map
            .entry(row.order_type)
            .or_insert(Decimal::ZERO) += line_cost;

        let display_name = match row.variant_size.as_deref() {
            Some(sz) if !sz.is_empty() && sz != "قياسي" => format!("{} ({sz})", row.prod_name),
            _ => row.prod_name,
        };
        if !display_name.is_empty() {
            *product_cost_map
                .entry(display_name)
                .or_insert(Decimal::ZERO) += line_cost;
        }
    }

    // C. Modifiers / Add-ons revenue & raw material COGS.
    #[derive(FromRow)]
    struct ModCostRow {
        inv_date: NaiveDate,
        branch_id: i64,
        order_type: String,
        group_name: String,
        modifier_name: String,
        item_qty: Decimal,
        mod_price: Decimal,
        deduct_qty: Decimal,
        deduct_unit: String,
        mat_unit: Option<String>,
        mat_cost: Option<Decimal>,
    }

    let mod_rows: Vec<ModCostRow> = sqlx::query_as(
        "SELECT (i.created_at AT TIME ZONE 'UTC')::DATE AS inv_date,
                i.branch_id,
                COALESCE(o.order_type, 'dine_in') AS order_type,
                oim.group_name,
                oim.modifier_name,
                oi.quantity::NUMERIC AS item_qty,
                oim.price AS mod_price,
                oim.deduct_quantity::NUMERIC AS deduct_qty,
                oim.deduct_unit,
                m.unit AS mat_unit,
                m.cost_per_unit AS mat_cost
         FROM order_item_modifiers oim
         JOIN order_items oi ON oi.id = oim.order_item_id
         JOIN invoices i ON i.order_id = oi.order_id
         LEFT JOIN orders o ON o.id = i.order_id
         LEFT JOIN inventory_materials m ON m.id = oim.material_id
         WHERE i.status = 'completed'
           AND i.deleted_at IS NULL
           AND i.created_at >= $1
           AND i.created_at < $2
           AND ($3::BIGINT IS NULL OR i.branch_id = $3)",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut modifiers_revenue = Decimal::ZERO;
    let mut modifiers_cogs = Decimal::ZERO;
    let mut mod_agg: HashMap<(String, String), (Decimal, Decimal, Decimal)> = HashMap::new();

    for mr in mod_rows {
        let rev = mr.item_qty * mr.mod_price;
        let cost = match (mr.mat_cost, mr.mat_unit.as_deref()) {
            (Some(c), Some(mu)) if c > Decimal::ZERO && mr.deduct_qty > Decimal::ZERO => {
                let total_ded = mr.item_qty * mr.deduct_qty;
                let conv =
                    convert_unit_quantity(total_ded, &mr.deduct_unit, mu).unwrap_or(total_ded);
                conv * c
            }
            _ => Decimal::ZERO,
        };
        modifiers_revenue += rev;
        modifiers_cogs += cost;
        *daily_cost_map.entry(mr.inv_date).or_insert(Decimal::ZERO) += cost;
        *branch_cost_map.entry(mr.branch_id).or_insert(Decimal::ZERO) += cost;
        *order_type_cost_map
            .entry(mr.order_type)
            .or_insert(Decimal::ZERO) += cost;
        let entry = mod_agg.entry((mr.modifier_name, mr.group_name)).or_insert((
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
        ));
        entry.0 += mr.item_qty;
        entry.1 += rev;
        entry.2 += cost;
    }

    let mut top_modifiers: Vec<ModifierReportRow> = mod_agg
        .into_iter()
        .map(
            |((modifier_name, group_name), (times_selected, revenue, estimated_cost))| {
                ModifierReportRow {
                    modifier_name,
                    group_name,
                    times_selected: times_selected.round_dp(3),
                    revenue: revenue.round_dp(2),
                    estimated_cost: estimated_cost.round_dp(2),
                }
            },
        )
        .collect();
    top_modifiers.sort_by(|a, b| {
        b.revenue
            .cmp(&a.revenue)
            .then_with(|| b.times_selected.cmp(&a.times_selected))
    });
    top_modifiers.truncate(15);

    // D. Manual invoice costs attributed by date, branch, and order type.
    let manual_rows: Vec<(NaiveDate, i64, String, Decimal)> = sqlx::query_as(
        "SELECT (i.created_at AT TIME ZONE 'UTC')::DATE AS inv_date,
                i.branch_id,
                COALESCE(o.order_type, 'manual') AS order_type,
                COALESCE(SUM(mic.total_cost), 0::NUMERIC) AS total_cost
         FROM manual_invoice_costs mic
         JOIN invoices i ON i.id = mic.invoice_id
         LEFT JOIN orders o ON o.id = i.order_id
         WHERE i.status = 'completed'
           AND i.deleted_at IS NULL
           AND i.created_at >= $1
           AND i.created_at < $2
           AND ($3::BIGINT IS NULL OR i.branch_id = $3)
         GROUP BY (i.created_at AT TIME ZONE 'UTC')::DATE, i.branch_id, COALESCE(o.order_type, 'manual')",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut manual_costs = Decimal::ZERO;
    for (dt, bid, otype, mc) in manual_rows {
        manual_costs += mc;
        *daily_cost_map.entry(dt).or_insert(Decimal::ZERO) += mc;
        *branch_cost_map.entry(bid).or_insert(Decimal::ZERO) += mc;
        *order_type_cost_map.entry(otype).or_insert(Decimal::ZERO) += mc;
    }

    // E. Waste & Restock costs from direct inventory and raw materials.
    let mut waste_cost = Decimal::ZERO;
    let mut period_restock_cost = Decimal::ZERO;
    let mut daily_waste_map: HashMap<NaiveDate, Decimal> = HashMap::new();
    let mut branch_waste_map: HashMap<i64, Decimal> = HashMap::new();

    let inv_hist_rows: Vec<(NaiveDate, i64, String, Decimal, Decimal)> = sqlx::query_as(
        "SELECT (ih.created_at AT TIME ZONE 'UTC')::DATE AS h_date,
                ih.branch_id,
                ih.type,
                ABS(ih.change_amount::NUMERIC) AS qty,
                COALESCE(inv.cost_per_unit, pv.cost_price, p.cost_price, 0::NUMERIC) AS unit_cost
         FROM inventory_history ih
         LEFT JOIN inventory inv ON inv.id = ih.inventory_id
         LEFT JOIN product_variants pv ON pv.id = ih.product_variant_id
         LEFT JOIN products p ON p.id = pv.product_id
         WHERE ih.type IN ('waste', 'add')
           AND ih.created_at >= $1
           AND ih.created_at < $2
           AND ($3::BIGINT IS NULL OR ih.branch_id = $3)",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    for (dt, bid, htype, qty, ucost) in inv_hist_rows {
        let amt = qty * ucost;
        if htype == "waste" {
            waste_cost += amt;
            *daily_waste_map.entry(dt).or_insert(Decimal::ZERO) += amt;
            *branch_waste_map.entry(bid).or_insert(Decimal::ZERO) += amt;
        } else {
            period_restock_cost += amt;
        }
    }

    let mat_hist_rows: Vec<(NaiveDate, i64, String, Decimal, String, String, Decimal)> =
        sqlx::query_as(
            "SELECT (msh.created_at AT TIME ZONE 'UTC')::DATE AS h_date,
                    msh.branch_id,
                    msh.type,
                    ABS(msh.change_amount::NUMERIC) AS qty,
                    msh.unit,
                    m.unit AS mat_unit,
                    m.cost_per_unit
             FROM material_stock_history msh
             JOIN inventory_materials m ON m.id = msh.material_id
             WHERE msh.type IN ('waste', 'add')
               AND msh.created_at >= $1
               AND msh.created_at < $2
               AND ($3::BIGINT IS NULL OR msh.branch_id = $3)",
        )
        .bind(start_dt)
        .bind(end_exclusive)
        .bind(branch_id)
        .fetch_all(&mut *conn)
        .await?;

    for (dt, bid, htype, qty, unit, mat_unit, ucost) in mat_hist_rows {
        let conv = convert_unit_quantity(qty, &unit, &mat_unit).unwrap_or(qty);
        let amt = conv * ucost;
        if htype == "waste" {
            waste_cost += amt;
            *daily_waste_map.entry(dt).or_insert(Decimal::ZERO) += amt;
            *branch_waste_map.entry(bid).or_insert(Decimal::ZERO) += amt;
        } else {
            period_restock_cost += amt;
        }
    }

    // F. Cancelled orders, cancelled invoices, and unpaid active orders.
    let (cancelled_orders_count, cancelled_orders_amount): (i64, Decimal) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(amount), 0::NUMERIC)
         FROM orders
         WHERE status = 'cancelled'
           AND deleted_at IS NULL
           AND created_at >= $1
           AND created_at < $2
           AND ($3::BIGINT IS NULL OR branch_id = $3)",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let cancelled_daily_rows: Vec<(NaiveDate, i64)> = sqlx::query_as(
        "SELECT (created_at AT TIME ZONE 'UTC')::DATE AS c_date, COUNT(*)
         FROM orders
         WHERE status = 'cancelled'
           AND deleted_at IS NULL
           AND created_at >= $1
           AND created_at < $2
           AND ($3::BIGINT IS NULL OR branch_id = $3)
         GROUP BY (created_at AT TIME ZONE 'UTC')::DATE",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;
    let cancelled_daily_map: HashMap<NaiveDate, i64> = cancelled_daily_rows.into_iter().collect();

    let cancelled_branch_rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT branch_id, COUNT(*)
         FROM orders
         WHERE status = 'cancelled'
           AND deleted_at IS NULL
           AND created_at >= $1
           AND created_at < $2
           AND ($3::BIGINT IS NULL OR branch_id = $3)
         GROUP BY branch_id",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;
    let cancelled_branch_map: HashMap<i64, i64> = cancelled_branch_rows.into_iter().collect();

    let (cancelled_invoices_count, cancelled_invoices_amount): (i64, Decimal) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(final_amount), 0::NUMERIC)
         FROM invoices
         WHERE status = 'cancelled'
           AND deleted_at IS NULL
           AND created_at >= $1
           AND created_at < $2
           AND ($3::BIGINT IS NULL OR branch_id = $3)",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let (unpaid_orders_count, unpaid_orders_amount): (i64, Decimal) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(amount), 0::NUMERIC)
         FROM orders
         WHERE payment_status = 'unpaid'
           AND status NOT IN ('cancelled', 'completed')
           AND deleted_at IS NULL
           AND created_at >= $1
           AND created_at < $2
           AND ($3::BIGINT IS NULL OR branch_id = $3)",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let items_cogs = items_cogs.round_dp(2);
    let modifiers_cogs = modifiers_cogs.round_dp(2);
    let manual_costs = manual_costs.round_dp(2);
    let waste_cost = waste_cost.round_dp(2);
    let period_restock_cost = period_restock_cost.round_dp(2);
    let modifiers_revenue = modifiers_revenue.round_dp(2);
    let estimated_cost = (items_cogs + modifiers_cogs + manual_costs).round_dp(2);
    let estimated_profit = (net_sales - estimated_cost).round_dp(2);
    let profit_margin_pct = if net_sales > Decimal::ZERO {
        ((estimated_profit * Decimal::from(100)) / net_sales).round_dp(1)
    } else {
        Decimal::ZERO
    };
    let net_profit_after_waste = (estimated_profit - waste_cost).round_dp(2);
    let net_margin_after_waste_pct = if net_sales > Decimal::ZERO {
        ((net_profit_after_waste * Decimal::from(100)) / net_sales).round_dp(1)
    } else {
        Decimal::ZERO
    };
    let average_invoice = if invoices_count > 0 {
        (net_sales / Decimal::from(invoices_count)).round_dp(2)
    } else {
        Decimal::ZERO
    };

    // G. Payment breakdown & Order type breakdown.
    let payment_breakdown = sqlx::query_as::<_, PaymentBreakdownRow>(
        "SELECT payment_method,
                COUNT(*) AS invoices_count,
                COALESCE(SUM(final_amount), 0::NUMERIC) AS total_amount
         FROM invoices
         WHERE status = 'completed'
           AND deleted_at IS NULL
           AND created_at >= $1
           AND created_at < $2
           AND ($3::BIGINT IS NULL OR branch_id = $3)
         GROUP BY payment_method
         ORDER BY total_amount DESC",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let order_type_raw: Vec<(String, i64, Decimal, Decimal)> = sqlx::query_as(
        "SELECT COALESCE(o.order_type, 'manual') AS order_type,
                COUNT(*) AS invoices_count,
                COALESCE(SUM(i.amount), 0::NUMERIC) AS gross_sales,
                COALESCE(SUM(i.final_amount), 0::NUMERIC) AS net_sales
         FROM invoices i
         LEFT JOIN orders o ON o.id = i.order_id
         WHERE i.status = 'completed'
           AND i.deleted_at IS NULL
           AND i.created_at >= $1
           AND i.created_at < $2
           AND ($3::BIGINT IS NULL OR i.branch_id = $3)
         GROUP BY COALESCE(o.order_type, 'manual')
         ORDER BY net_sales DESC",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let order_type_breakdown: Vec<OrderTypeReportRow> = order_type_raw
        .into_iter()
        .map(|(order_type, count, gross, net)| {
            let cost = order_type_cost_map
                .get(&order_type)
                .copied()
                .unwrap_or(Decimal::ZERO)
                .round_dp(2);
            let profit = (net - cost).round_dp(2);
            let share = if net_sales > Decimal::ZERO {
                ((net * Decimal::from(100)) / net_sales).round_dp(1)
            } else {
                Decimal::ZERO
            };
            OrderTypeReportRow {
                order_type,
                invoices_count: count,
                gross_sales: gross,
                net_sales: net,
                estimated_cost: cost,
                estimated_profit: profit,
                share_percent: share,
            }
        })
        .collect();

    // H. Daily P&L series.
    #[derive(FromRow)]
    struct DailyRawRow {
        date: NaiveDate,
        invoices_count: i64,
        gross_sales: Decimal,
        net_sales: Decimal,
        discounts: Decimal,
        tax_amount: Decimal,
        service_charge: Decimal,
    }

    let daily_raw = sqlx::query_as::<_, DailyRawRow>(
        "SELECT (created_at AT TIME ZONE 'UTC')::DATE AS date,
                COUNT(*) AS invoices_count,
                COALESCE(SUM(amount), 0::NUMERIC) AS gross_sales,
                COALESCE(SUM(final_amount), 0::NUMERIC) AS net_sales,
                COALESCE(SUM(discount), 0::NUMERIC) AS discounts,
                COALESCE(SUM(tax_amount), 0::NUMERIC) AS tax_amount,
                COALESCE(SUM(service_charge), 0::NUMERIC) AS service_charge
         FROM invoices
         WHERE status = 'completed'
           AND deleted_at IS NULL
           AND created_at >= $1
           AND created_at < $2
           AND ($3::BIGINT IS NULL OR branch_id = $3)
         GROUP BY (created_at AT TIME ZONE 'UTC')::DATE
         ORDER BY date ASC",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let daily_series: Vec<FinancialDailyRow> = daily_raw
        .into_iter()
        .map(|d| {
            let cost = daily_cost_map
                .get(&d.date)
                .copied()
                .unwrap_or(Decimal::ZERO)
                .round_dp(2);
            let waste = daily_waste_map
                .get(&d.date)
                .copied()
                .unwrap_or(Decimal::ZERO)
                .round_dp(2);
            let profit = (d.net_sales - cost).round_dp(2);
            let margin = if d.net_sales > Decimal::ZERO {
                ((profit * Decimal::from(100)) / d.net_sales).round_dp(1)
            } else {
                Decimal::ZERO
            };
            let cancelled = cancelled_daily_map.get(&d.date).copied().unwrap_or(0);
            FinancialDailyRow {
                date: d.date,
                invoices_count: d.invoices_count,
                gross_sales: d.gross_sales,
                discounts: d.discounts,
                tax_amount: d.tax_amount,
                service_charge: d.service_charge,
                net_sales: d.net_sales,
                estimated_cost: cost,
                waste_cost: waste,
                estimated_profit: profit,
                profit_margin_pct: margin,
                cancelled_orders_count: cancelled,
            }
        })
        .collect();

    // I. Branch performance & branch financial P&L.
    let branch_perf_raw = sqlx::query_as::<_, BranchPerfRawRow>(
        "SELECT b.id AS branch_id,
                b.name AS branch_name,
                COALESCE(SUM(i.final_amount) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= DATE_TRUNC('day', NOW())
                ), 0::NUMERIC) AS sales_today,
                COALESCE(SUM(i.final_amount) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= $1
                    AND i.created_at < $2
                ), 0::NUMERIC) AS sales_30d,
                COUNT(i.id) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= $1
                    AND i.created_at < $2
                ) AS orders_count
         FROM branches b
         LEFT JOIN invoices i ON i.branch_id = b.id
         WHERE ($3::BIGINT IS NULL OR b.id = $3)
         GROUP BY b.id, b.name
         ORDER BY sales_30d DESC, b.id ASC",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let branch_fin_raw: Vec<(i64, String, i64, Decimal, Decimal, Decimal)> = sqlx::query_as(
        "SELECT b.id AS branch_id,
                b.name AS branch_name,
                COUNT(i.id) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= $1
                    AND i.created_at < $2
                ) AS invoices_count,
                COALESCE(SUM(i.amount) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= $1
                    AND i.created_at < $2
                ), 0::NUMERIC) AS gross_sales,
                COALESCE(SUM(i.discount) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= $1
                    AND i.created_at < $2
                ), 0::NUMERIC) AS discounts,
                COALESCE(SUM(i.final_amount) FILTER (
                  WHERE i.status = 'completed'
                    AND i.deleted_at IS NULL
                    AND i.created_at >= $1
                    AND i.created_at < $2
                ), 0::NUMERIC) AS net_sales
         FROM branches b
         LEFT JOIN invoices i ON i.branch_id = b.id
         WHERE ($3::BIGINT IS NULL OR b.id = $3)
         GROUP BY b.id, b.name
         ORDER BY net_sales DESC, b.id ASC",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let branch_financials: Vec<BranchFinancialRow> = branch_fin_raw
        .into_iter()
        .map(|(bid, bname, inv_cnt, gross, disc, net)| {
            let cost = branch_cost_map
                .get(&bid)
                .copied()
                .unwrap_or(Decimal::ZERO)
                .round_dp(2);
            let waste = branch_waste_map
                .get(&bid)
                .copied()
                .unwrap_or(Decimal::ZERO)
                .round_dp(2);
            let profit = (net - cost).round_dp(2);
            let margin = if net > Decimal::ZERO {
                ((profit * Decimal::from(100)) / net).round_dp(1)
            } else {
                Decimal::ZERO
            };
            let share = if net_sales > Decimal::ZERO {
                ((net * Decimal::from(100)) / net_sales).round_dp(1)
            } else {
                Decimal::ZERO
            };
            let cancelled = cancelled_branch_map.get(&bid).copied().unwrap_or(0);
            BranchFinancialRow {
                branch_id: bid,
                branch_name: bname,
                invoices_count: inv_cnt,
                gross_sales: gross,
                discounts: disc,
                net_sales: net,
                estimated_cost: cost,
                waste_cost: waste,
                estimated_profit: profit,
                profit_margin_pct: margin,
                cancelled_orders_count: cancelled,
                share_percent: share,
            }
        })
        .collect();

    // J. Top products with COGS & Profit margin.
    let top_prod_raw: Vec<(String, Decimal, Decimal)> = sqlx::query_as(
        "SELECT ii.product_name,
                COALESCE(SUM(ii.quantity), 0::NUMERIC) AS units_sold,
                COALESCE(SUM(ii.total), 0::NUMERIC) AS revenue
         FROM invoice_items ii
         JOIN invoices i ON i.id = ii.invoice_id
         WHERE i.status = 'completed'
           AND i.deleted_at IS NULL
           AND i.created_at >= $1
           AND i.created_at < $2
           AND ($3::BIGINT IS NULL OR i.branch_id = $3)
         GROUP BY ii.product_name
         ORDER BY revenue DESC, units_sold DESC
         LIMIT 20",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let top_products: Vec<TopProductReportRow> = top_prod_raw
        .into_iter()
        .map(|(product_name, units_sold, revenue)| {
            let cost = product_cost_map
                .get(&product_name)
                .copied()
                .unwrap_or(Decimal::ZERO)
                .round_dp(2);
            let profit = (revenue - cost).round_dp(2);
            let margin = if revenue > Decimal::ZERO {
                ((profit * Decimal::from(100)) / revenue).round_dp(1)
            } else {
                Decimal::ZERO
            };
            TopProductReportRow {
                product_name,
                units_sold,
                revenue,
                estimated_cost: cost,
                estimated_profit: profit,
                profit_margin_pct: margin,
            }
        })
        .collect();

    // K. Staff performance with discounts & average invoice.
    let staff_performance = sqlx::query_as::<_, StaffReportRow>(
        "SELECT u.id AS user_id,
                u.name AS user_name,
                u.role,
                COUNT(i.id) AS invoices_count,
                COALESCE(SUM(i.final_amount), 0::NUMERIC) AS total_sales,
                COALESCE(SUM(i.discount), 0::NUMERIC) AS total_discounts,
                CASE WHEN COUNT(i.id) > 0
                  THEN ROUND(SUM(i.final_amount) / COUNT(i.id), 2)
                  ELSE 0::NUMERIC
                END AS average_invoice
         FROM invoices i
         JOIN users u ON u.id = i.cashier_id
         WHERE i.status = 'completed'
           AND i.deleted_at IS NULL
           AND i.created_at >= $1
           AND i.created_at < $2
           AND ($3::BIGINT IS NULL OR i.branch_id = $3)
         GROUP BY u.id, u.name, u.role
         ORDER BY total_sales DESC
         LIMIT 20",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    // L. Delivery drivers performance (paid vs unpaid COD).
    let delivery_drivers = sqlx::query_as::<_, DriverReportRow>(
        "SELECT BTRIM(o.driver_name) AS driver_name,
                COUNT(*) AS orders_count,
                COUNT(*) FILTER (WHERE o.payment_status = 'paid') AS paid_orders_count,
                COUNT(*) FILTER (WHERE o.payment_status <> 'paid') AS unpaid_orders_count,
                COALESCE(SUM(o.amount) FILTER (WHERE o.payment_status = 'paid'), 0::NUMERIC)
                  AS paid_total,
                COALESCE(SUM(o.amount) FILTER (WHERE o.payment_status <> 'paid'), 0::NUMERIC)
                  AS unpaid_total,
                COALESCE(SUM(o.amount), 0::NUMERIC) AS total_sales
         FROM orders o
         WHERE o.order_type = 'delivery'
           AND o.deleted_at IS NULL
           AND o.status <> 'cancelled'
           AND o.driver_name IS NOT NULL
           AND BTRIM(o.driver_name) <> ''
           AND o.created_at >= $1
           AND o.created_at < $2
           AND ($3::BIGINT IS NULL OR o.branch_id = $3)
         GROUP BY BTRIM(o.driver_name)
         ORDER BY total_sales DESC
         LIMIT 25",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    // M. Shifts summary in period.
    #[derive(FromRow)]
    struct ShiftRawRow {
        shift_id: i64,
        branch_id: i64,
        branch_name: String,
        cashier_name: String,
        status: String,
        opened_at: DateTime<Utc>,
        closed_at: Option<DateTime<Utc>>,
        opening_cash: Decimal,
        expected_cash: Decimal,
        closing_cash: Option<Decimal>,
        cash_variance: Decimal,
        invoices_count: i64,
        net_sales: Decimal,
    }

    let shifts_raw: Vec<ShiftRawRow> = sqlx::query_as(
        "SELECT cs.id AS shift_id,
                cs.branch_id,
                b.name AS branch_name,
                u.name AS cashier_name,
                cs.status,
                cs.opened_at,
                cs.closed_at,
                cs.opening_cash,
                cs.expected_cash,
                cs.closing_cash,
                cs.cash_variance,
                COALESCE(inv.cnt, 0) AS invoices_count,
                COALESCE(inv.sales, 0::NUMERIC) AS net_sales
         FROM cashier_shifts cs
         JOIN branches b ON b.id = cs.branch_id
         JOIN users u ON u.id = cs.cashier_id
         LEFT JOIN (
           SELECT shift_id,
                  COUNT(*) AS cnt,
                  COALESCE(SUM(final_amount), 0::NUMERIC) AS sales
           FROM invoices
           WHERE status = 'completed'
             AND deleted_at IS NULL
             AND shift_id IS NOT NULL
           GROUP BY shift_id
         ) inv ON inv.shift_id = cs.id
         WHERE cs.opened_at >= $1
           AND cs.opened_at < $2
           AND ($3::BIGINT IS NULL OR cs.branch_id = $3)
         ORDER BY cs.opened_at DESC",
    )
    .bind(start_dt)
    .bind(end_exclusive)
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut total_shifts = 0_i64;
    let mut open_shifts = 0_i64;
    let mut closed_shifts = 0_i64;
    let mut total_opening_cash = Decimal::ZERO;
    let mut total_expected_cash = Decimal::ZERO;
    let mut total_closing_cash = Decimal::ZERO;
    let mut total_cash_variance = Decimal::ZERO;
    let mut shift_rows = Vec::with_capacity(shifts_raw.len().min(50));

    for sr in shifts_raw {
        total_shifts += 1;
        if sr.status == "open" {
            open_shifts += 1;
        } else {
            closed_shifts += 1;
        }
        total_opening_cash += sr.opening_cash;
        total_expected_cash += sr.expected_cash;
        total_closing_cash += sr.closing_cash.unwrap_or(Decimal::ZERO);
        total_cash_variance += sr.cash_variance;
        if shift_rows.len() < 50 {
            shift_rows.push(ShiftPeriodRow {
                shift_id: sr.shift_id,
                branch_id: sr.branch_id,
                branch_name: sr.branch_name,
                cashier_name: sr.cashier_name,
                status: sr.status,
                opened_at: sr.opened_at,
                closed_at: sr.closed_at,
                opening_cash: sr.opening_cash,
                expected_cash: sr.expected_cash,
                closing_cash: sr.closing_cash,
                cash_variance: sr.cash_variance,
                invoices_count: sr.invoices_count,
                net_sales: sr.net_sales,
            });
        }
    }

    let shifts_summary = ShiftsPeriodSummary {
        total_shifts,
        open_shifts,
        closed_shifts,
        total_opening_cash: total_opening_cash.round_dp(2),
        total_expected_cash: total_expected_cash.round_dp(2),
        total_closing_cash: total_closing_cash.round_dp(2),
        total_cash_variance: total_cash_variance.round_dp(2),
        shifts: shift_rows,
    };

    // N. Current inventory valuation & stock alert counts.
    let (direct_stock_value, low_stock_products, out_of_stock_products): (Decimal, i64, i64) =
        sqlx::query_as(
            "SELECT COALESCE(SUM(
                      GREATEST(inv.quantity, 0::NUMERIC)
                        * COALESCE(inv.cost_per_unit, pv.cost_price, p.cost_price, 0::NUMERIC)
                    ), 0::NUMERIC),
                    COUNT(*) FILTER (
                      WHERE inv.quantity > 0 AND inv.quantity <= inv.min_stock_level
                    ),
                    COUNT(*) FILTER (WHERE inv.quantity <= 0)
             FROM inventory inv
             JOIN product_variants pv ON pv.id = inv.product_variant_id
             JOIN products p ON p.id = pv.product_id
             WHERE p.track_inventory = TRUE
               AND ($1::BIGINT IS NULL OR inv.branch_id = $1)",
        )
        .bind(branch_id)
        .fetch_one(&mut *conn)
        .await?;

    let (materials_stock_value, low_stock_materials, out_of_stock_materials): (Decimal, i64, i64) =
        sqlx::query_as(
            "SELECT COALESCE(SUM(GREATEST(bms.quantity, 0::NUMERIC) * m.cost_per_unit), 0::NUMERIC),
                    COUNT(*) FILTER (
                      WHERE bms.quantity > 0
                        AND bms.quantity <= COALESCE(bms.min_stock_level, m.min_stock_level)
                    ),
                    COUNT(*) FILTER (WHERE bms.quantity <= 0)
             FROM branch_material_stock bms
             JOIN inventory_materials m ON m.id = bms.material_id
             WHERE m.is_active = TRUE
               AND ($1::BIGINT IS NULL OR bms.branch_id = $1)",
        )
        .bind(branch_id)
        .fetch_one(&mut *conn)
        .await?;

    let direct_stock_value = direct_stock_value.round_dp(2);
    let materials_stock_value = materials_stock_value.round_dp(2);
    let inventory_summary = InventoryFinancialSummary {
        direct_stock_value,
        materials_stock_value,
        total_stock_value: (direct_stock_value + materials_stock_value).round_dp(2),
        low_stock_products,
        out_of_stock_products,
        low_stock_materials,
        out_of_stock_materials,
        period_waste_cost: waste_cost,
        period_restock_cost,
    };

    Ok(FinancialReport {
        start_date,
        end_date,
        branch_id,
        currency_code,
        currency_symbol,
        gross_sales,
        total_discounts,
        total_tax,
        total_service_charge,
        net_sales,
        items_cogs,
        modifiers_cogs,
        manual_costs,
        estimated_cost,
        estimated_profit,
        profit_margin_pct,
        waste_cost,
        net_profit_after_waste,
        net_margin_after_waste_pct,
        modifiers_revenue,
        invoices_count,
        cancelled_orders_count,
        cancelled_orders_amount,
        cancelled_invoices_count,
        cancelled_invoices_amount,
        unpaid_orders_count,
        unpaid_orders_amount,
        average_invoice,
        payment_breakdown,
        order_type_breakdown,
        daily_series,
        branch_breakdown: attach_share_percent(branch_perf_raw),
        branch_financials,
        top_products,
        top_modifiers,
        staff_performance,
        delivery_drivers,
        shifts_summary,
        inventory_summary,
    })
}

pub async fn get_owner_settings(pool: &PgPool) -> Result<SystemSettingsPayload, PosRepoError> {
    let rows: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT setting_key, setting_value FROM system_settings")
            .fetch_all(pool)
            .await?;

    let mut payload = SystemSettingsPayload {
        cafe_name: "injezly cafe".to_string(),
        tax_rate: "0".to_string(),
        service_fee_rate: "0".to_string(),
        receipt_footer: "شكراً لزيارتكم".to_string(),
        cafe_logo: String::new(),
        logo_size: "medium".to_string(),
        qr_code_url: default_qr_code_url(),
        timezone: "Africa/Cairo".to_string(),
        time_format: "12".to_string(),
        show_kitchen_buttons: true,
        show_financial_details: true,
        barista_workflow_mode: "ticket_only".to_string(),
        auto_print_customer_receipt: true,
        auto_print_kitchen_ticket: true,
        barista_enable_keyboard_bump: true,
        barista_enable_double_tap_bump: true,
        barista_auto_clear_minutes: 30,
        barista_sound_preset: default_barista_sound_preset(),
        barista_custom_sound: String::new(),
        barista_custom_sound_name: String::new(),
        barista_grid_columns: default_barista_grid_columns(),
        barista_card_density: default_barista_card_density(),
        barista_max_rows: default_barista_max_rows(),
        inventory_enabled: true,
        allow_negative_stock: false,
        require_open_shift_for_sales: true,
        reset_order_counter_on_shift: true,
        show_unavailable_products_in_pos: false,
        allow_waiter_table_requests: true,
        allow_waiter_reservations: true,
        waiter_notifications_enabled: true,
        waiter_sound_enabled: true,
        waiter_sound_preset: default_barista_sound_preset(),
        waiter_custom_sound: String::new(),
        waiter_custom_sound_name: String::new(),
        numeral_system: default_numeral_system(),
        payment_methods: default_payment_methods(),
    };

    for (k, v) in rows {
        let val = v.unwrap_or_default();
        match k.as_str() {
            "cafe_name" if !val.is_empty() => payload.cafe_name = val,
            "tax_rate" if !val.is_empty() => payload.tax_rate = val,
            "service_fee_rate" if !val.is_empty() => payload.service_fee_rate = val,
            "receipt_footer" => payload.receipt_footer = val,
            "cafe_logo" => payload.cafe_logo = val,
            "logo_size" if matches!(val.as_str(), "small" | "medium" | "large") => {
                payload.logo_size = val;
            }
            "qr_code_url" if !val.trim().is_empty() => payload.qr_code_url = val,
            "timezone" if !val.is_empty() => payload.timezone = val,
            "time_format" if !val.is_empty() => payload.time_format = val,
            "show_kitchen_buttons" => payload.show_kitchen_buttons = val == "1" || val == "true",
            "show_financial_details" => {
                payload.show_financial_details = val == "1" || val == "true";
            }
            "barista_workflow_mode"
                if matches!(
                    val.as_str(),
                    "ticket_only" | "screen_only" | "screen_and_ticket"
                ) =>
            {
                payload.barista_workflow_mode = val;
            }
            "auto_print_customer_receipt" => {
                payload.auto_print_customer_receipt = val == "1" || val == "true";
            }
            "auto_print_kitchen_ticket" => {
                payload.auto_print_kitchen_ticket = val == "1" || val == "true";
            }
            "barista_enable_keyboard_bump" => {
                payload.barista_enable_keyboard_bump = val == "1" || val == "true";
            }
            "barista_enable_double_tap_bump" => {
                payload.barista_enable_double_tap_bump = val == "1" || val == "true";
            }
            "barista_auto_clear_minutes" => {
                if let Ok(mins) = val.trim().parse::<i32>() {
                    payload.barista_auto_clear_minutes = mins.clamp(0, 720);
                }
            }
            "barista_sound_preset"
                if matches!(
                    val.as_str(),
                    "chime" | "bell" | "soft" | "urgent" | "custom"
                ) =>
            {
                payload.barista_sound_preset = val;
            }
            "barista_custom_sound" => {
                payload.barista_custom_sound = val;
            }
            "barista_custom_sound_name" => {
                payload.barista_custom_sound_name = val;
            }
            "barista_grid_columns" => {
                if let Ok(cols) = val.trim().parse::<i32>() {
                    payload.barista_grid_columns = normalize_barista_grid_columns(cols);
                }
            }
            "barista_card_density" => {
                payload.barista_card_density = normalize_barista_card_density(&val);
            }
            "barista_max_rows" => {
                if let Ok(rows) = val.trim().parse::<i32>() {
                    payload.barista_max_rows = normalize_barista_max_rows(rows);
                }
            }
            "inventory_enabled" => {
                payload.inventory_enabled = val == "1" || val == "true";
            }
            "allow_negative_stock" => {
                payload.allow_negative_stock = val == "1" || val == "true";
            }
            "require_open_shift_for_sales" => {
                payload.require_open_shift_for_sales = val == "1" || val == "true";
            }
            "reset_order_counter_on_shift" => {
                payload.reset_order_counter_on_shift = val == "1" || val == "true";
            }
            "show_unavailable_products_in_pos" => {
                payload.show_unavailable_products_in_pos = val == "1" || val == "true";
            }
            "allow_waiter_table_requests" => {
                payload.allow_waiter_table_requests = val == "1" || val == "true";
            }
            "allow_waiter_reservations" => {
                payload.allow_waiter_reservations = val == "1" || val == "true";
            }
            "waiter_notifications_enabled" => {
                payload.waiter_notifications_enabled = val == "1" || val == "true";
            }
            "waiter_sound_enabled" => {
                payload.waiter_sound_enabled = val == "1" || val == "true";
            }
            "waiter_sound_preset"
                if matches!(
                    val.as_str(),
                    "chime" | "bell" | "soft" | "urgent" | "custom"
                ) =>
            {
                payload.waiter_sound_preset = val;
            }
            "waiter_custom_sound" => {
                payload.waiter_custom_sound = val;
            }
            "waiter_custom_sound_name" => {
                payload.waiter_custom_sound_name = val;
            }
            "numeral_system" => {
                payload.numeral_system = normalize_numeral_system(&val);
            }
            "payment_methods_json" => {
                payload.payment_methods = parse_payment_methods_json(&val);
            }
            _ => {}
        }
    }

    if payload.barista_sound_preset == "custom" && payload.barista_custom_sound.is_empty() {
        payload.barista_sound_preset = default_barista_sound_preset();
    }
    if payload.waiter_sound_preset == "custom" && payload.waiter_custom_sound.is_empty() {
        payload.waiter_sound_preset = default_barista_sound_preset();
    }

    Ok(payload)
}

pub fn validate_notification_sound(
    preset: &str,
    custom_sound: &str,
    custom_name: &str,
    label: &str,
) -> Result<(String, String, String), PosRepoError> {
    let mut normalized_preset = preset.trim().to_ascii_lowercase();
    if normalized_preset.is_empty() {
        normalized_preset = default_barista_sound_preset();
    }
    if !matches!(
        normalized_preset.as_str(),
        "chime" | "bell" | "soft" | "urgent" | "custom"
    ) {
        return Err(PosRepoError::Validation(format!(
            "نغمة تنبيه {label} غير صالحة"
        )));
    }

    let trimmed_sound = custom_sound.trim().to_string();
    if !trimmed_sound.is_empty() {
        if trimmed_sound.len() > 2_800_000 {
            return Err(PosRepoError::Validation(
                "حجم ملف الصوت كبير جداً (الحد الأقصى 1.5 ميجابايت)".to_string(),
            ));
        }
        let lower = trimmed_sound.to_ascii_lowercase();
        let valid_mime =
            lower.starts_with("data:audio/") || lower.starts_with("data:video/webm;base64,");
        if !valid_mime || !lower.contains(";base64,") {
            return Err(PosRepoError::Validation(
                "صيغة الملف الصوتي غير مدعومة. الصيغ المدعومة: MP3, WAV, OGG, M4A, AAC, WEBM, FLAC"
                    .to_string(),
            ));
        }
    }

    if normalized_preset == "custom" && trimmed_sound.is_empty() {
        normalized_preset = default_barista_sound_preset();
    }

    let clean_name: String = custom_name.trim().chars().take(120).collect();
    Ok((normalized_preset, trimmed_sound, clean_name))
}

pub fn validate_barista_sound(
    preset: &str,
    custom_sound: &str,
    custom_name: &str,
) -> Result<(String, String, String), PosRepoError> {
    validate_notification_sound(preset, custom_sound, custom_name, "الباريستا")
}

pub async fn get_workflow_settings(
    pool: &PgPool,
    branch_id: Option<i64>,
) -> Result<WorkflowSettingsPayload, PosRepoError> {
    let full = get_owner_settings(pool).await?;
    let mut wf = WorkflowSettingsPayload {
        barista_workflow_mode: full.barista_workflow_mode,
        auto_print_customer_receipt: full.auto_print_customer_receipt,
        auto_print_kitchen_ticket: full.auto_print_kitchen_ticket,
        barista_enable_keyboard_bump: full.barista_enable_keyboard_bump,
        barista_enable_double_tap_bump: full.barista_enable_double_tap_bump,
        barista_auto_clear_minutes: full.barista_auto_clear_minutes,
        barista_sound_preset: full.barista_sound_preset,
        barista_custom_sound: full.barista_custom_sound,
        barista_custom_sound_name: full.barista_custom_sound_name,
        barista_grid_columns: full.barista_grid_columns,
        barista_card_density: full.barista_card_density,
        barista_max_rows: full.barista_max_rows,
        waiter_notifications_enabled: full.waiter_notifications_enabled,
        waiter_sound_enabled: full.waiter_sound_enabled,
        waiter_sound_preset: full.waiter_sound_preset,
        waiter_custom_sound: full.waiter_custom_sound,
        waiter_custom_sound_name: full.waiter_custom_sound_name,
    };
    if let Some(bid) = branch_id {
        if let Ok(branch_cfg) = get_branch_settings(pool, bid).await {
            wf.barista_workflow_mode = branch_cfg.barista_workflow_mode;
            wf.auto_print_customer_receipt = branch_cfg.auto_print_customer_receipt;
            wf.auto_print_kitchen_ticket = branch_cfg.auto_print_kitchen_ticket;
            wf.barista_enable_keyboard_bump = branch_cfg.barista_enable_keyboard_bump;
            wf.barista_enable_double_tap_bump = branch_cfg.barista_enable_double_tap_bump;
            wf.barista_auto_clear_minutes = branch_cfg.barista_auto_clear_minutes;
            wf.barista_sound_preset = branch_cfg.barista_sound_preset;
            wf.barista_custom_sound = branch_cfg.barista_custom_sound;
            wf.barista_custom_sound_name = branch_cfg.barista_custom_sound_name;
            wf.barista_grid_columns = branch_cfg.barista_grid_columns;
            wf.barista_card_density = branch_cfg.barista_card_density;
            wf.barista_max_rows = branch_cfg.barista_max_rows;
            wf.waiter_notifications_enabled = branch_cfg.waiter_notifications_enabled;
            wf.waiter_sound_enabled = branch_cfg.waiter_sound_enabled;
            wf.waiter_sound_preset = branch_cfg.waiter_sound_preset;
            wf.waiter_custom_sound = branch_cfg.waiter_custom_sound;
            wf.waiter_custom_sound_name = branch_cfg.waiter_custom_sound_name;
        }
    }
    Ok(wf)
}

pub async fn update_owner_settings(
    pool: &PgPool,
    payload: SystemSettingsPayload,
) -> Result<SystemSettingsPayload, PosRepoError> {
    let cafe_name = payload.cafe_name.trim();
    if cafe_name.is_empty() {
        return Err(PosRepoError::Validation("اسم المقهى مطلوب".to_string()));
    }
    let tax = Decimal::from_str(payload.tax_rate.trim())
        .map_err(|_| PosRepoError::Validation("نسبة الضريبة غير صالحة".to_string()))?;
    let service = Decimal::from_str(payload.service_fee_rate.trim())
        .map_err(|_| PosRepoError::Validation("نسبة الخدمة غير صالحة".to_string()))?;
    let hundred = Decimal::from(100);
    if tax < Decimal::ZERO || tax > hundred || service < Decimal::ZERO || service > hundred {
        return Err(PosRepoError::Validation(
            "نسبة الضريبة والخدمة يجب أن تكون بين 0 و 100".to_string(),
        ));
    }
    if payload.time_format != "12" && payload.time_format != "24" {
        return Err(PosRepoError::Validation(
            "تنسيق الوقت يجب أن يكون 12 أو 24".to_string(),
        ));
    }
    let logo_size = match payload.logo_size.trim() {
        "small" | "medium" | "large" => payload.logo_size.trim().to_string(),
        _ => "medium".to_string(),
    };
    let workflow_mode = match payload.barista_workflow_mode.trim() {
        "ticket_only" | "screen_only" | "screen_and_ticket" => {
            payload.barista_workflow_mode.trim().to_string()
        }
        _ => {
            return Err(PosRepoError::Validation(
                "وضع تشغيل الباريستا غير صالح".to_string(),
            ));
        }
    };
    let auto_clear_mins = payload.barista_auto_clear_minutes.clamp(0, 720);
    let cafe_logo = payload.cafe_logo.trim().to_string();
    if cafe_logo.len() > 450_000 {
        return Err(PosRepoError::Validation(
            "حجم صورة الشعار كبير جداً (الحد الأقصى ~300 KB)".to_string(),
        ));
    }
    let (sound_preset, custom_sound, custom_sound_name) = validate_barista_sound(
        &payload.barista_sound_preset,
        &payload.barista_custom_sound,
        &payload.barista_custom_sound_name,
    )?;
    let (waiter_sound_preset, waiter_custom_sound, waiter_custom_sound_name) =
        validate_notification_sound(
            &payload.waiter_sound_preset,
            &payload.waiter_custom_sound,
            &payload.waiter_custom_sound_name,
            "النادل",
        )?;

    let entries = [
        ("cafe_name", cafe_name.to_string()),
        ("tax_rate", tax.normalize().to_string()),
        ("service_fee_rate", service.normalize().to_string()),
        ("receipt_footer", payload.receipt_footer.trim().to_string()),
        ("cafe_logo", cafe_logo),
        ("logo_size", logo_size),
        (
            "qr_code_url",
            if payload.qr_code_url.trim().is_empty() {
                default_qr_code_url()
            } else {
                payload.qr_code_url.trim().to_string()
            },
        ),
        ("timezone", payload.timezone.trim().to_string()),
        ("time_format", payload.time_format.clone()),
        (
            "show_kitchen_buttons",
            if payload.show_kitchen_buttons {
                "1"
            } else {
                "0"
            }
            .to_string(),
        ),
        (
            "show_financial_details",
            if payload.show_financial_details {
                "1"
            } else {
                "0"
            }
            .to_string(),
        ),
        ("barista_workflow_mode", workflow_mode),
        (
            "auto_print_customer_receipt",
            if payload.auto_print_customer_receipt {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "auto_print_kitchen_ticket",
            if payload.auto_print_kitchen_ticket {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "barista_enable_keyboard_bump",
            if payload.barista_enable_keyboard_bump {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "barista_enable_double_tap_bump",
            if payload.barista_enable_double_tap_bump {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        ("barista_auto_clear_minutes", auto_clear_mins.to_string()),
        (
            "inventory_enabled",
            if payload.inventory_enabled {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "allow_negative_stock",
            if payload.allow_negative_stock {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "require_open_shift_for_sales",
            if payload.require_open_shift_for_sales {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "reset_order_counter_on_shift",
            if payload.reset_order_counter_on_shift {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        ("barista_sound_preset", sound_preset),
        ("barista_custom_sound", custom_sound),
        ("barista_custom_sound_name", custom_sound_name),
        (
            "barista_grid_columns",
            normalize_barista_grid_columns(payload.barista_grid_columns).to_string(),
        ),
        (
            "barista_card_density",
            normalize_barista_card_density(&payload.barista_card_density),
        ),
        (
            "barista_max_rows",
            normalize_barista_max_rows(payload.barista_max_rows).to_string(),
        ),
        (
            "show_unavailable_products_in_pos",
            bool_str(payload.show_unavailable_products_in_pos),
        ),
        (
            "allow_waiter_table_requests",
            bool_str(payload.allow_waiter_table_requests),
        ),
        (
            "allow_waiter_reservations",
            bool_str(payload.allow_waiter_reservations),
        ),
        (
            "waiter_notifications_enabled",
            bool_str(payload.waiter_notifications_enabled),
        ),
        (
            "waiter_sound_enabled",
            bool_str(payload.waiter_sound_enabled),
        ),
        ("waiter_sound_preset", waiter_sound_preset),
        ("waiter_custom_sound", waiter_custom_sound),
        ("waiter_custom_sound_name", waiter_custom_sound_name),
        (
            "numeral_system",
            normalize_numeral_system(&payload.numeral_system),
        ),
        (
            "payment_methods_json",
            serde_json::to_string(&sanitize_payment_methods(payload.payment_methods))
                .unwrap_or_else(|_| {
                    serde_json::to_string(&default_payment_methods()).unwrap_or_default()
                }),
        ),
    ];

    let mut tx = pool.begin().await?;
    let override_keys: Vec<&str> = entries.iter().map(|(k, _)| *k).collect();
    for (key, value) in &entries {
        sqlx::query(
            "INSERT INTO system_settings (setting_key, setting_value, updated_at)
             VALUES ($1, $2, NOW())
             ON CONFLICT (setting_key)
             DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
        )
        .bind(key)
        .bind(value)
        .execute(&mut *tx)
        .await?;
    }
    // Owner global save takes precedence across all branches by clearing stale branch overrides.
    sqlx::query("DELETE FROM branch_settings WHERE setting_key = ANY($1)")
        .bind(&override_keys)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    get_owner_settings(pool).await
}

pub async fn get_branch_settings(
    pool: &PgPool,
    branch_id: i64,
) -> Result<BranchSettingsPayload, PosRepoError> {
    let branch_info: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT address, phone FROM branches WHERE id = $1 LIMIT 1")
            .bind(branch_id)
            .fetch_optional(pool)
            .await?;
    let Some((branch_address, branch_phone)) = branch_info else {
        return Err(PosRepoError::NotFound("الفرع غير موجود".to_string()));
    };

    let global = get_owner_settings(pool).await?;
    let overrides: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT setting_key, setting_value FROM branch_settings WHERE branch_id = $1",
    )
    .bind(branch_id)
    .fetch_all(pool)
    .await?;

    let has_overrides = !overrides.is_empty();
    let mut payload = BranchSettingsPayload {
        branch_id,
        branch_address,
        branch_phone,
        cafe_name: global.cafe_name,
        tax_rate: global.tax_rate,
        service_fee_rate: global.service_fee_rate,
        time_format: global.time_format,
        show_kitchen_buttons: global.show_kitchen_buttons,
        show_financial_details: global.show_financial_details,
        barista_workflow_mode: global.barista_workflow_mode,
        auto_print_customer_receipt: global.auto_print_customer_receipt,
        auto_print_kitchen_ticket: global.auto_print_kitchen_ticket,
        barista_enable_keyboard_bump: global.barista_enable_keyboard_bump,
        barista_enable_double_tap_bump: global.barista_enable_double_tap_bump,
        barista_auto_clear_minutes: global.barista_auto_clear_minutes,
        barista_grid_columns: global.barista_grid_columns,
        barista_card_density: global.barista_card_density,
        barista_max_rows: global.barista_max_rows,
        inventory_enabled: global.inventory_enabled,
        allow_negative_stock: global.allow_negative_stock,
        require_open_shift_for_sales: global.require_open_shift_for_sales,
        reset_order_counter_on_shift: global.reset_order_counter_on_shift,
        show_unavailable_products_in_pos: global.show_unavailable_products_in_pos,
        allow_waiter_table_requests: global.allow_waiter_table_requests,
        allow_waiter_reservations: global.allow_waiter_reservations,
        barista_sound_preset: global.barista_sound_preset,
        barista_custom_sound: global.barista_custom_sound,
        barista_custom_sound_name: global.barista_custom_sound_name,
        waiter_notifications_enabled: global.waiter_notifications_enabled,
        waiter_sound_enabled: global.waiter_sound_enabled,
        waiter_sound_preset: global.waiter_sound_preset,
        waiter_custom_sound: global.waiter_custom_sound,
        waiter_custom_sound_name: global.waiter_custom_sound_name,
        numeral_system: global.numeral_system,
        payment_methods: global.payment_methods,
        has_overrides,
    };

    for (k, v) in overrides {
        let val = v.unwrap_or_default();
        match k.as_str() {
            "cafe_name" if !val.is_empty() => payload.cafe_name = val,
            "tax_rate" if !val.is_empty() => payload.tax_rate = val,
            "service_fee_rate" if !val.is_empty() => payload.service_fee_rate = val,
            "time_format" if !val.is_empty() => payload.time_format = val,
            "show_kitchen_buttons" => payload.show_kitchen_buttons = val == "1" || val == "true",
            "show_financial_details" => {
                payload.show_financial_details = val == "1" || val == "true";
            }
            "barista_workflow_mode"
                if matches!(
                    val.as_str(),
                    "ticket_only" | "screen_only" | "screen_and_ticket"
                ) =>
            {
                payload.barista_workflow_mode = val;
            }
            "auto_print_customer_receipt" => {
                payload.auto_print_customer_receipt = val == "1" || val == "true";
            }
            "auto_print_kitchen_ticket" => {
                payload.auto_print_kitchen_ticket = val == "1" || val == "true";
            }
            "barista_enable_keyboard_bump" => {
                payload.barista_enable_keyboard_bump = val == "1" || val == "true";
            }
            "barista_enable_double_tap_bump" => {
                payload.barista_enable_double_tap_bump = val == "1" || val == "true";
            }
            "barista_auto_clear_minutes" => {
                if let Ok(mins) = val.trim().parse::<i32>() {
                    payload.barista_auto_clear_minutes = mins.clamp(0, 720);
                }
            }
            "barista_grid_columns" => {
                if let Ok(cols) = val.trim().parse::<i32>() {
                    payload.barista_grid_columns = normalize_barista_grid_columns(cols);
                }
            }
            "barista_card_density" => {
                payload.barista_card_density = normalize_barista_card_density(&val);
            }
            "barista_max_rows" => {
                if let Ok(rows) = val.trim().parse::<i32>() {
                    payload.barista_max_rows = normalize_barista_max_rows(rows);
                }
            }
            "inventory_enabled" => payload.inventory_enabled = val == "1" || val == "true",
            "allow_negative_stock" => payload.allow_negative_stock = val == "1" || val == "true",
            "require_open_shift_for_sales" => {
                payload.require_open_shift_for_sales = val == "1" || val == "true";
            }
            "reset_order_counter_on_shift" => {
                payload.reset_order_counter_on_shift = val == "1" || val == "true";
            }
            "show_unavailable_products_in_pos" => {
                payload.show_unavailable_products_in_pos = val == "1" || val == "true";
            }
            "allow_waiter_table_requests" => {
                payload.allow_waiter_table_requests = val == "1" || val == "true";
            }
            "allow_waiter_reservations" => {
                payload.allow_waiter_reservations = val == "1" || val == "true";
            }
            "barista_sound_preset"
                if matches!(
                    val.as_str(),
                    "chime" | "bell" | "soft" | "urgent" | "custom"
                ) =>
            {
                payload.barista_sound_preset = val;
            }
            "barista_custom_sound" => payload.barista_custom_sound = val,
            "barista_custom_sound_name" => payload.barista_custom_sound_name = val,
            "waiter_notifications_enabled" => {
                payload.waiter_notifications_enabled = val == "1" || val == "true";
            }
            "waiter_sound_enabled" => {
                payload.waiter_sound_enabled = val == "1" || val == "true";
            }
            "waiter_sound_preset"
                if matches!(
                    val.as_str(),
                    "chime" | "bell" | "soft" | "urgent" | "custom"
                ) =>
            {
                payload.waiter_sound_preset = val;
            }
            "waiter_custom_sound" => payload.waiter_custom_sound = val,
            "waiter_custom_sound_name" => payload.waiter_custom_sound_name = val,
            "numeral_system" => payload.numeral_system = normalize_numeral_system(&val),
            "payment_methods_json" => payload.payment_methods = parse_payment_methods_json(&val),
            _ => {}
        }
    }

    if payload.barista_sound_preset == "custom" && payload.barista_custom_sound.is_empty() {
        payload.barista_sound_preset = default_barista_sound_preset();
    }
    if payload.waiter_sound_preset == "custom" && payload.waiter_custom_sound.is_empty() {
        payload.waiter_sound_preset = default_barista_sound_preset();
    }

    Ok(payload)
}

pub async fn update_branch_settings(
    pool: &PgPool,
    branch_id: i64,
    user_id: i64,
    payload: BranchSettingsPayload,
) -> Result<BranchSettingsPayload, PosRepoError> {
    let cafe_name = payload.cafe_name.trim();
    if cafe_name.is_empty() {
        return Err(PosRepoError::Validation(
            "اسم الفرع/المتجر مطلوب".to_string(),
        ));
    }
    let tax = Decimal::from_str(payload.tax_rate.trim())
        .map_err(|_| PosRepoError::Validation("نسبة الضريبة غير صالحة".to_string()))?;
    let service = Decimal::from_str(payload.service_fee_rate.trim())
        .map_err(|_| PosRepoError::Validation("نسبة الخدمة غير صالحة".to_string()))?;
    let hundred = Decimal::from(100);
    if tax < Decimal::ZERO || tax > hundred || service < Decimal::ZERO || service > hundred {
        return Err(PosRepoError::Validation(
            "نسبة الضريبة والخدمة يجب أن تكون بين 0 و 100".to_string(),
        ));
    }
    if payload.time_format != "12" && payload.time_format != "24" {
        return Err(PosRepoError::Validation(
            "تنسيق الوقت يجب أن يكون 12 أو 24".to_string(),
        ));
    }
    let workflow_mode = match payload.barista_workflow_mode.trim() {
        "ticket_only" | "screen_only" | "screen_and_ticket" => {
            payload.barista_workflow_mode.trim().to_string()
        }
        _ => {
            return Err(PosRepoError::Validation(
                "وضع تشغيل الباريستا غير صالح".to_string(),
            ));
        }
    };
    let auto_clear_mins = payload.barista_auto_clear_minutes.clamp(0, 720);
    let (sound_preset, custom_sound, custom_sound_name) = validate_barista_sound(
        &payload.barista_sound_preset,
        &payload.barista_custom_sound,
        &payload.barista_custom_sound_name,
    )?;
    let (waiter_sound_preset, waiter_custom_sound, waiter_custom_sound_name) =
        validate_notification_sound(
            &payload.waiter_sound_preset,
            &payload.waiter_custom_sound,
            &payload.waiter_custom_sound_name,
            "النادل",
        )?;

    let entries = [
        ("cafe_name", cafe_name.to_string()),
        ("tax_rate", tax.normalize().to_string()),
        ("service_fee_rate", service.normalize().to_string()),
        ("time_format", payload.time_format.clone()),
        (
            "show_kitchen_buttons",
            if payload.show_kitchen_buttons {
                "1"
            } else {
                "0"
            }
            .to_string(),
        ),
        (
            "show_financial_details",
            if payload.show_financial_details {
                "1"
            } else {
                "0"
            }
            .to_string(),
        ),
        ("barista_workflow_mode", workflow_mode),
        (
            "auto_print_customer_receipt",
            bool_str(payload.auto_print_customer_receipt),
        ),
        (
            "auto_print_kitchen_ticket",
            bool_str(payload.auto_print_kitchen_ticket),
        ),
        (
            "barista_enable_keyboard_bump",
            bool_str(payload.barista_enable_keyboard_bump),
        ),
        (
            "barista_enable_double_tap_bump",
            bool_str(payload.barista_enable_double_tap_bump),
        ),
        ("barista_auto_clear_minutes", auto_clear_mins.to_string()),
        (
            "barista_grid_columns",
            normalize_barista_grid_columns(payload.barista_grid_columns).to_string(),
        ),
        (
            "barista_card_density",
            normalize_barista_card_density(&payload.barista_card_density),
        ),
        (
            "barista_max_rows",
            normalize_barista_max_rows(payload.barista_max_rows).to_string(),
        ),
        ("inventory_enabled", bool_str(payload.inventory_enabled)),
        (
            "allow_negative_stock",
            bool_str(payload.allow_negative_stock),
        ),
        (
            "require_open_shift_for_sales",
            bool_str(payload.require_open_shift_for_sales),
        ),
        (
            "reset_order_counter_on_shift",
            bool_str(payload.reset_order_counter_on_shift),
        ),
        (
            "show_unavailable_products_in_pos",
            bool_str(payload.show_unavailable_products_in_pos),
        ),
        (
            "allow_waiter_table_requests",
            bool_str(payload.allow_waiter_table_requests),
        ),
        (
            "allow_waiter_reservations",
            bool_str(payload.allow_waiter_reservations),
        ),
        ("barista_sound_preset", sound_preset),
        ("barista_custom_sound", custom_sound),
        ("barista_custom_sound_name", custom_sound_name),
        (
            "waiter_notifications_enabled",
            bool_str(payload.waiter_notifications_enabled),
        ),
        (
            "waiter_sound_enabled",
            bool_str(payload.waiter_sound_enabled),
        ),
        ("waiter_sound_preset", waiter_sound_preset),
        ("waiter_custom_sound", waiter_custom_sound),
        ("waiter_custom_sound_name", waiter_custom_sound_name),
        (
            "numeral_system",
            normalize_numeral_system(&payload.numeral_system),
        ),
        (
            "payment_methods_json",
            serde_json::to_string(&sanitize_payment_methods(payload.payment_methods))
                .unwrap_or_else(|_| {
                    serde_json::to_string(&default_payment_methods()).unwrap_or_default()
                }),
        ),
    ];

    let mut tx = pool.begin().await?;
    let branch_exists: Option<i64> =
        sqlx::query_scalar("SELECT id FROM branches WHERE id = $1 LIMIT 1")
            .bind(branch_id)
            .fetch_optional(&mut *tx)
            .await?;
    if branch_exists.is_none() {
        return Err(PosRepoError::NotFound("الفرع غير موجود".to_string()));
    }

    let trimmed_addr = payload.branch_address.trim();
    if !trimmed_addr.is_empty() {
        let trimmed_phone = payload
            .branch_phone
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        sqlx::query("UPDATE branches SET address = $1, phone = $2 WHERE id = $3")
            .bind(trimmed_addr)
            .bind(trimmed_phone)
            .bind(branch_id)
            .execute(&mut *tx)
            .await?;
    }

    for (key, value) in entries {
        sqlx::query(
            "INSERT INTO branch_settings (branch_id, setting_key, setting_value, updated_by, updated_at)
             VALUES ($1, $2, $3, $4, NOW())
             ON CONFLICT (branch_id, setting_key)
             DO UPDATE SET setting_value = EXCLUDED.setting_value,
                           updated_by = EXCLUDED.updated_by,
                           updated_at = NOW()",
        )
        .bind(branch_id)
        .bind(key)
        .bind(value)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    get_branch_settings(pool, branch_id).await
}

pub async fn reset_branch_settings(
    pool: &PgPool,
    branch_id: i64,
) -> Result<BranchSettingsPayload, PosRepoError> {
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(branch_id)
        .execute(pool)
        .await?;
    get_branch_settings(pool, branch_id).await
}

pub async fn get_print_settings_for_branch(
    pool: &PgPool,
    branch_id: Option<i64>,
) -> Result<CashierPrintSettingsPayload, PosRepoError> {
    let base = get_owner_settings(pool).await?;
    let wf = get_workflow_settings(pool, branch_id).await?;
    let template_json: Option<Option<String>> = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'print_template_config' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    Ok(CashierPrintSettingsPayload {
        cafe_name: base.cafe_name,
        receipt_footer: base.receipt_footer,
        cafe_logo: base.cafe_logo,
        logo_size: base.logo_size,
        qr_code_url: base.qr_code_url,
        barista_workflow_mode: wf.barista_workflow_mode,
        auto_print_customer_receipt: wf.auto_print_customer_receipt,
        auto_print_kitchen_ticket: wf.auto_print_kitchen_ticket,
        barista_enable_keyboard_bump: wf.barista_enable_keyboard_bump,
        barista_enable_double_tap_bump: wf.barista_enable_double_tap_bump,
        barista_auto_clear_minutes: wf.barista_auto_clear_minutes,
        print_template_json: template_json.flatten().unwrap_or_default(),
    })
}

pub async fn get_print_settings(
    pool: &PgPool,
) -> Result<CashierPrintSettingsPayload, PosRepoError> {
    get_print_settings_for_branch(pool, None).await
}

pub async fn update_print_settings_for_branch(
    pool: &PgPool,
    branch_id: Option<i64>,
    user_id: i64,
    payload: CashierPrintSettingsPayload,
) -> Result<CashierPrintSettingsPayload, PosRepoError> {
    let logo_size = match payload.logo_size.trim() {
        "small" | "medium" | "large" => payload.logo_size.trim().to_string(),
        _ => "medium".to_string(),
    };
    let workflow_mode = match payload.barista_workflow_mode.trim() {
        "ticket_only" | "screen_only" | "screen_and_ticket" => {
            payload.barista_workflow_mode.trim().to_string()
        }
        _ => {
            return Err(PosRepoError::Validation(
                "وضع تشغيل الباريستا غير صالح".to_string(),
            ));
        }
    };
    let auto_clear_mins = payload.barista_auto_clear_minutes.clamp(0, 720);
    let cafe_logo = payload.cafe_logo.trim().to_string();
    if cafe_logo.len() > 450_000 {
        return Err(PosRepoError::Validation(
            "حجم صورة الشعار كبير جداً (الحد الأقصى ~300 KB)".to_string(),
        ));
    }
    let template_json = payload.print_template_json.trim().to_string();
    if template_json.len() > 64_000 {
        return Err(PosRepoError::Validation(
            "حجم إعدادات قالب الفاتورة كبير جداً".to_string(),
        ));
    }

    let flag_str = |v: bool| -> String { if v { "true" } else { "false" }.to_string() };

    let design_entries = [
        ("receipt_footer", payload.receipt_footer.trim().to_string()),
        ("cafe_logo", cafe_logo),
        ("logo_size", logo_size),
        (
            "qr_code_url",
            if payload.qr_code_url.trim().is_empty() {
                default_qr_code_url()
            } else {
                payload.qr_code_url.trim().to_string()
            },
        ),
        ("print_template_config", template_json),
    ];

    let workflow_entries = [
        ("barista_workflow_mode", workflow_mode),
        (
            "auto_print_customer_receipt",
            flag_str(payload.auto_print_customer_receipt),
        ),
        (
            "auto_print_kitchen_ticket",
            flag_str(payload.auto_print_kitchen_ticket),
        ),
        (
            "barista_enable_keyboard_bump",
            flag_str(payload.barista_enable_keyboard_bump),
        ),
        (
            "barista_enable_double_tap_bump",
            flag_str(payload.barista_enable_double_tap_bump),
        ),
        ("barista_auto_clear_minutes", auto_clear_mins.to_string()),
    ];

    let mut tx = pool.begin().await?;
    for (key, value) in design_entries {
        sqlx::query(
            "INSERT INTO system_settings (setting_key, setting_value, updated_at)
             VALUES ($1, $2, NOW())
             ON CONFLICT (setting_key)
             DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
        )
        .bind(key)
        .bind(value)
        .execute(&mut *tx)
        .await?;
    }

    if let Some(bid) = branch_id {
        for (key, value) in workflow_entries {
            sqlx::query(
                "INSERT INTO branch_settings (branch_id, setting_key, setting_value, updated_by, updated_at)
                 VALUES ($1, $2, $3, $4, NOW())
                 ON CONFLICT (branch_id, setting_key)
                 DO UPDATE SET setting_value = EXCLUDED.setting_value,
                               updated_by = EXCLUDED.updated_by,
                               updated_at = NOW()",
            )
            .bind(bid)
            .bind(key)
            .bind(value)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        }
    } else {
        let wf_keys: Vec<&str> = workflow_entries.iter().map(|(k, _)| *k).collect();
        for (key, value) in &workflow_entries {
            sqlx::query(
                "INSERT INTO system_settings (setting_key, setting_value, updated_at)
                 VALUES ($1, $2, NOW())
                 ON CONFLICT (setting_key)
                 DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
            )
            .bind(key)
            .bind(value)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("DELETE FROM branch_settings WHERE setting_key = ANY($1)")
            .bind(&wf_keys)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    get_print_settings_for_branch(pool, branch_id).await
}

pub async fn update_print_settings(
    pool: &PgPool,
    payload: CashierPrintSettingsPayload,
) -> Result<CashierPrintSettingsPayload, PosRepoError> {
    update_print_settings_for_branch(pool, None, 0, payload).await
}

pub async fn get_owner_branch_details(
    pool: &PgPool,
    branch_id: i64,
) -> Result<OwnerBranchDetails, PosRepoError> {
    let branch = list_owner_branches(pool)
        .await?
        .into_iter()
        .find(|b| b.id == branch_id)
        .ok_or_else(|| PosRepoError::NotFound("الفرع غير موجود".to_string()))?;

    let mut conn = pool.acquire().await?;
    let (_, currency_symbol) = load_default_currency_conn(&mut conn).await?;

    let (sales_30d, paid_orders_30d): (Decimal, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(final_amount), 0.00), COUNT(*)::BIGINT
         FROM invoices
         WHERE branch_id = $1
           AND status = 'completed'
           AND deleted_at IS NULL
           AND created_at >= (CURRENT_DATE - INTERVAL '29 days')",
    )
    .bind(branch_id)
    .fetch_one(&mut *conn)
    .await?;

    let staff = sqlx::query_as::<_, BranchDetailStaffRow>(
        "SELECT id, username, name, role, email, phone
         FROM users
         WHERE branch_id = $1 AND deleted_at IS NULL
         ORDER BY CASE role
             WHEN 'branch_manager' THEN 1
             WHEN 'cashier' THEN 2
             WHEN 'waiter' THEN 3
             ELSE 4
         END, name ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let tables = sqlx::query_as::<_, BranchDetailTableRow>(
        "SELECT id, number, status, capacity, location
         FROM tables
         WHERE branch_id = $1
         ORDER BY number ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let recent_orders = sqlx::query_as::<_, OwnerRecentOrderRow>(
        "SELECT o.id, o.daily_order_number, o.branch_id, b.name AS branch_name,
                o.order_type, o.status, o.amount, o.created_at
         FROM orders o
         INNER JOIN branches b ON b.id = o.branch_id
         WHERE o.branch_id = $1 AND o.deleted_at IS NULL
         ORDER BY o.created_at DESC
         LIMIT 25",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let overview = crate::manager_repo::get_branch_overview(pool, branch_id).await?;
    let branch_cfg = get_branch_settings(pool, branch_id).await.ok();

    Ok(OwnerBranchDetails {
        branch,
        currency_symbol,
        sales_30d,
        paid_orders_30d,
        open_shifts_count: overview.active_shifts_count,
        open_tickets: overview.open_tickets,
        unpaid_cod_total: overview.unpaid_cod_total,
        low_stock_count: overview.low_stock_count,
        out_of_stock_count: overview.out_of_stock_count,
        inventory_enabled: overview.inventory_enabled,
        has_custom_settings: branch_cfg.is_some_and(|c| c.has_overrides),
        staff,
        tables,
        recent_orders,
    })
}

pub async fn list_currencies(pool: &PgPool) -> Result<Vec<CurrencyRow>, PosRepoError> {
    sqlx::query_as::<_, CurrencyRow>(
        "SELECT id, name, code, symbol, exchange_rate, is_default, created_at
         FROM currencies
         ORDER BY is_default DESC, id ASC",
    )
    .fetch_all(pool)
    .await
    .map_err(Into::into)
}

pub async fn upsert_currency(
    pool: &PgPool,
    input: CurrencyUpsertInput,
) -> Result<CurrencyRow, PosRepoError> {
    let name = input.name.trim();
    let code = input.code.trim().to_ascii_uppercase();
    let symbol = input.symbol.trim();

    if name.is_empty() || symbol.is_empty() || code.len() < 2 || code.len() > 10 {
        return Err(PosRepoError::Validation(
            "بيانات العملة غير مكتملة أو الرمز غير صالح".to_string(),
        ));
    }
    if input.exchange_rate <= Decimal::ZERO {
        return Err(PosRepoError::Validation(
            "سعر الصرف يجب أن يكون أكبر من صفر".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let currency_id: i64 = if let Some(cid) = input.id {
        let res = sqlx::query_scalar::<_, i64>(
            "UPDATE currencies
             SET name = $1, code = $2, symbol = $3, exchange_rate = $4, updated_at = NOW()
             WHERE id = $5
             RETURNING id",
        )
        .bind(name)
        .bind(&code)
        .bind(symbol)
        .bind(input.exchange_rate)
        .bind(cid)
        .fetch_optional(&mut *tx)
        .await;

        match res {
            Ok(Some(id)) => id,
            Ok(None) => return Err(PosRepoError::NotFound("العملة غير موجودة".to_string())),
            Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
                return Err(PosRepoError::Conflict(
                    "كود العملة مستخدم بالفعل".to_string(),
                ));
            }
            Err(err) => return Err(PosRepoError::Database(err)),
        }
    } else {
        let res = sqlx::query_scalar::<_, i64>(
            "INSERT INTO currencies (name, code, symbol, exchange_rate, is_default)
             VALUES ($1, $2, $3, $4, FALSE)
             RETURNING id",
        )
        .bind(name)
        .bind(&code)
        .bind(symbol)
        .bind(input.exchange_rate)
        .fetch_one(&mut *tx)
        .await;

        match res {
            Ok(id) => id,
            Err(sqlx::Error::Database(db_err)) if db_err.code().as_deref() == Some("23505") => {
                return Err(PosRepoError::Conflict(
                    "كود العملة موجود بالفعل".to_string(),
                ));
            }
            Err(err) => return Err(PosRepoError::Database(err)),
        }
    };

    let row = sqlx::query_as::<_, CurrencyRow>(
        "SELECT id, name, code, symbol, exchange_rate, is_default, created_at
         FROM currencies
         WHERE id = $1",
    )
    .bind(currency_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(row)
}

pub async fn set_default_currency(
    pool: &PgPool,
    currency_id: i64,
) -> Result<CurrencyRow, PosRepoError> {
    let mut tx = pool.begin().await?;
    let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM currencies WHERE id = $1 LIMIT 1")
        .bind(currency_id)
        .fetch_optional(&mut *tx)
        .await?;
    if exists.is_none() {
        return Err(PosRepoError::NotFound("العملة غير موجودة".to_string()));
    }

    sqlx::query("UPDATE currencies SET is_default = FALSE WHERE is_default = TRUE")
        .execute(&mut *tx)
        .await?;
    let row = sqlx::query_as::<_, CurrencyRow>(
        "UPDATE currencies
         SET is_default = TRUE, updated_at = NOW()
         WHERE id = $1
         RETURNING id, name, code, symbol, exchange_rate, is_default, created_at",
    )
    .bind(currency_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(row)
}

pub async fn delete_currency(pool: &PgPool, currency_id: i64) -> Result<String, PosRepoError> {
    let mut tx = pool.begin().await?;
    let row: Option<(String, bool)> =
        sqlx::query_as("SELECT code, is_default FROM currencies WHERE id = $1 LIMIT 1")
            .bind(currency_id)
            .fetch_optional(&mut *tx)
            .await?;
    let (code, is_default) =
        row.ok_or_else(|| PosRepoError::NotFound("العملة غير موجودة".to_string()))?;

    if is_default {
        return Err(PosRepoError::Conflict(
            "لا يمكن حذف العملة الافتراضية".to_string(),
        ));
    }

    sqlx::query("DELETE FROM currencies WHERE id = $1")
        .bind(currency_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(code)
}

pub async fn list_activity_logs(
    pool: &PgPool,
    limit: i64,
) -> Result<Vec<ActivityLogRow>, PosRepoError> {
    let clamped = limit.clamp(1, 200);
    sqlx::query_as::<_, ActivityLogRow>(
        "SELECT al.id,
                al.user_id,
                COALESCE(u.name, 'النظام') AS user_name,
                COALESCE(u.role, 'owner') AS user_role,
                al.action,
                al.details,
                al.ip_address,
                al.created_at
         FROM activity_log al
         LEFT JOIN users u ON u.id = al.user_id
         ORDER BY al.created_at DESC, al.id DESC
         LIMIT $1",
    )
    .bind(clamped)
    .fetch_all(pool)
    .await
    .map_err(Into::into)
}

const BACKUP_TABLES_FORWARD: [&str; 38] = [
    "branches",
    "users",
    "system_settings",
    "branch_settings",
    "currencies",
    "product_categories",
    "products",
    "product_variants",
    "category_branches",
    "product_branches",
    "category_branch_availability",
    "product_branch_availability",
    "product_variant_branch_availability",
    "inventory_materials",
    "branch_material_stock",
    "variant_stock_recipes",
    "inventory",
    "inventory_history",
    "material_stock_history",
    "modifier_groups",
    "modifier_options",
    "category_modifier_groups",
    "product_modifier_groups",
    "tables",
    "table_requests",
    "table_reservations",
    "delivery_drivers",
    "cashier_shifts",
    "orders",
    "order_items",
    "order_item_modifiers",
    "order_status_logs",
    "invoices",
    "invoice_items",
    "manual_invoice_costs",
    "printers",
    "print_jobs",
    "activity_log",
];

#[derive(Debug, Clone, Serialize)]
pub struct RestoreBackupSummary {
    pub format: String,
    pub tables_restored: usize,
    pub rows_restored: i64,
    pub safety_backup_filename: Option<String>,
}

async fn query_table_json(
    conn: &mut PgConnection,
    table: &str,
) -> Result<serde_json::Value, PosRepoError> {
    let sql = if table == "system_settings" {
        "SELECT COALESCE(json_agg(t), '[]'::json)::TEXT
         FROM (SELECT * FROM system_settings WHERE setting_key <> 'last_valid_time') t"
            .to_string()
    } else {
        format!("SELECT COALESCE(json_agg(t), '[]'::json)::TEXT FROM {table} t")
    };
    let raw: String = sqlx::query_scalar(&sql).fetch_one(&mut *conn).await?;
    serde_json::from_str(&raw)
        .map_err(|e| PosRepoError::Validation(format!("خطأ تسلسل جدول {table}: {e}")))
}

pub async fn build_logical_snapshot_json(pool: &PgPool) -> Result<serde_json::Value, PosRepoError> {
    let mut conn = pool.acquire().await?;
    let mut data_map = serde_json::Map::new();
    for t in BACKUP_TABLES_FORWARD {
        let rows_json = query_table_json(&mut conn, t).await?;
        data_map.insert(t.to_string(), rows_json);
    }

    Ok(json!({
        "format": "injezly-cafe-backup-v2",
        "created_at": Utc::now(),
        "tables": data_map,
    }))
}

#[derive(Debug, Clone, FromRow)]
struct SavedSessionRow {
    user_id: i64,
    token_hash: String,
    ip_address: Option<String>,
    user_agent: Option<String>,
    expires_at: DateTime<Utc>,
}

async fn get_table_columns(
    conn: &mut PgConnection,
    table: &str,
) -> Result<Vec<String>, PosRepoError> {
    let cols: Vec<String> = sqlx::query_scalar(
        "SELECT column_name
         FROM information_schema.columns
         WHERE table_schema = current_schema() AND table_name = $1
         ORDER BY ordinal_position ASC",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| PosRepoError::Validation(format!("تعذر قراءة أعمدة جدول {table}: {e}")))?;
    Ok(cols)
}

async fn reset_table_id_sequence(conn: &mut PgConnection, table: &str) -> Result<(), PosRepoError> {
    let has_id: bool = sqlx::query_scalar(
        "SELECT EXISTS(
             SELECT 1
             FROM information_schema.columns
             WHERE table_schema = current_schema()
               AND table_name = $1
               AND column_name = 'id'
         )",
    )
    .bind(table)
    .fetch_one(&mut *conn)
    .await
    .map_err(|e| PosRepoError::Validation(format!("تعذر فحص مفتاح جدول {table}: {e}")))?;
    if !has_id {
        return Ok(());
    }
    let seq: Option<String> = sqlx::query_scalar("SELECT pg_get_serial_sequence($1, 'id')")
        .bind(table)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| PosRepoError::Validation(format!("تعذر قراءة تسلسل جدول {table}: {e}")))?;
    if let Some(seq_name) = seq {
        let sql = format!(
            "SELECT setval($1, GREATEST(COALESCE((SELECT MAX(id) FROM {table}), 1), 1), \
             (SELECT COUNT(*) > 0 FROM {table}))"
        );
        let _ = sqlx::query(&sql)
            .bind(seq_name)
            .execute(&mut *conn)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر تحديث تسلسل جدول {table}: {e}")))?;
    }
    Ok(())
}

fn collect_common_object_keys(rows: &[serde_json::Value], db_cols: &[String]) -> Vec<String> {
    db_cols
        .iter()
        .filter(|col| {
            rows.iter()
                .all(|row| row.as_object().is_some_and(|obj| obj.contains_key(*col)))
        })
        .cloned()
        .collect()
}

fn collect_i64_ids(rows: Option<&[serde_json::Value]>, key: &str) -> HashSet<i64> {
    let mut set = HashSet::new();
    if let Some(arr) = rows {
        for r in arr {
            if let Some(id) = r.get(key).and_then(|v| v.as_i64()) {
                set.insert(id);
            }
        }
    }
    set
}

fn sanitize_nullable_fk(rows: &mut [serde_json::Value], field: &str, valid_ids: &HashSet<i64>) {
    for row in rows {
        if let Some(obj) = row.as_object_mut() {
            if let Some(val) = obj.get(field) {
                if let Some(id) = val.as_i64() {
                    if !valid_ids.contains(&id) {
                        obj.insert(field.to_string(), serde_json::Value::Null);
                    }
                }
            }
        }
    }
}

fn remap_required_fk(
    rows: &mut [serde_json::Value],
    field: &str,
    valid_ids: &HashSet<i64>,
    fallback_id: Option<i64>,
) {
    let Some(fb) = fallback_id else {
        return;
    };
    for row in rows {
        if let Some(obj) = row.as_object_mut() {
            let needs_remap = match obj.get(field) {
                Some(v) => match v.as_i64() {
                    Some(id) => !valid_ids.contains(&id),
                    None => false,
                },
                None => false,
            };
            if needs_remap {
                obj.insert(field.to_string(), json!(fb));
            }
        }
    }
}

async fn safe_insert_jsonb_table(
    conn: &mut PgConnection,
    table: &str,
    rows: &[serde_json::Value],
    null_override_cols: &[&str],
) -> Result<i64, PosRepoError> {
    if rows.is_empty() {
        return Ok(0);
    }
    let db_cols = get_table_columns(conn, table).await?;
    let common_cols = collect_common_object_keys(rows, &db_cols);
    if common_cols.is_empty() {
        return Ok(0);
    }
    let col_list = common_cols.join(", ");
    let select_list = common_cols
        .iter()
        .map(|c| {
            if null_override_cols.contains(&c.as_str()) {
                format!("NULL AS {c}")
            } else {
                c.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let raw = serde_json::to_string(rows)
        .map_err(|e| PosRepoError::Validation(format!("خطأ ترميز بيانات جدول {table}: {e}")))?;
    let sql = format!(
        "INSERT INTO {table} ({col_list}) \
         SELECT {select_list} FROM jsonb_populate_recordset(NULL::{table}, $1::jsonb)"
    );
    let res = sqlx::query(&sql)
        .bind(&raw)
        .execute(&mut *conn)
        .await
        .map_err(|e| PosRepoError::Validation(format!("تعذر استعادة جدول {table}: {e}")))?;
    reset_table_id_sequence(conn, table).await?;
    Ok(res.rows_affected() as i64)
}

pub async fn restore_logical_snapshot_json(
    pool: &PgPool,
    snapshot: &serde_json::Value,
    preserve_token_hash: &str,
) -> Result<RestoreBackupSummary, PosRepoError> {
    let format = snapshot
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    if format != "injezly-cafe-backup-v1" && format != "injezly-cafe-backup-v2" {
        return Err(PosRepoError::Validation(
            "صيغة ملف النسخة الاحتياطية غير مدعومة".to_string(),
        ));
    }
    let tables_obj = snapshot
        .get("tables")
        .and_then(|v| v.as_object())
        .ok_or_else(|| {
            PosRepoError::Validation("بيانات النسخة الاحتياطية غير مكتملة".to_string())
        })?;

    let table_rows = |name: &str| -> Option<Vec<serde_json::Value>> {
        let arr = tables_obj.get(name)?.as_array()?;
        if arr.is_empty() {
            None
        } else {
            Some(arr.clone())
        }
    };

    let restore_branches = table_rows("branches").is_some();
    let restore_users = table_rows("users").is_some();

    let saved_session: Option<SavedSessionRow> = if preserve_token_hash.is_empty() {
        None
    } else {
        sqlx::query_as(
            "SELECT user_id, token_hash, ip_address, user_agent, expires_at
             FROM user_sessions
             WHERE token_hash = $1
             LIMIT 1",
        )
        .bind(preserve_token_hash)
        .fetch_optional(pool)
        .await
        .map_err(|e| PosRepoError::Validation(format!("تعذر قراءة الجلسة الحالية: {e}")))?
    };

    let saved_user_branches: Vec<(i64, i64)> = if !restore_users && restore_branches {
        sqlx::query_as("SELECT id, branch_id FROM users WHERE branch_id IS NOT NULL")
            .fetch_all(pool)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر قراءة روابط المستخدمين: {e}")))?
    } else {
        Vec::new()
    };

    let existing_user_ids: HashSet<i64> = if !restore_users {
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM users")
            .fetch_all(pool)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر قراءة المستخدمين: {e}")))?;
        ids.into_iter().collect()
    } else {
        HashSet::new()
    };
    let existing_owner_id: Option<i64> = if !restore_users {
        sqlx::query_scalar(
            "SELECT id FROM users WHERE role = 'owner' AND deleted_at IS NULL \
             ORDER BY id ASC LIMIT 1",
        )
        .fetch_optional(pool)
        .await
        .map_err(|e| PosRepoError::Validation(format!("تعذر تحديد حساب المالك: {e}")))?
    } else {
        None
    };

    let mut tx = pool
        .begin()
        .await
        .map_err(|e| PosRepoError::Validation(format!("تعذر بدء معاملة الاستعادة: {e}")))?;
    sqlx::query("UPDATE branches SET manager_id = NULL")
        .execute(&mut *tx)
        .await
        .map_err(|e| PosRepoError::Validation(format!("تعذر فك ربط مديري الفروع: {e}")))?;

    // Delete in strict reverse-FK order. Preserves system_activations, backup_records,
    // system_error_reports, and system_settings.last_valid_time.
    let delete_order = [
        "print_jobs",
        "printers",
        "manual_invoice_costs",
        "invoice_items",
        "invoices",
        "order_item_modifiers",
        "order_status_logs",
        "order_items",
        "orders",
        "cashier_shifts",
        "delivery_drivers",
        "table_reservations",
        "table_requests",
        "tables",
        "material_stock_history",
        "inventory_history",
        "inventory",
        "variant_stock_recipes",
        "branch_material_stock",
        "inventory_materials",
        "product_modifier_groups",
        "category_modifier_groups",
        "modifier_options",
        "modifier_groups",
        "product_variant_branch_availability",
        "product_branch_availability",
        "category_branch_availability",
        "product_branches",
        "category_branches",
        "product_variants",
        "products",
        "product_categories",
        "currencies",
        "branch_settings",
    ];
    for table in delete_order {
        let sql = format!("DELETE FROM {table}");
        sqlx::query(&sql)
            .execute(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر تفريغ جدول {table}: {e}")))?;
    }

    if restore_users || tables_obj.contains_key("activity_log") {
        sqlx::query("DELETE FROM activity_log")
            .execute(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر تفريغ سجل النشاط: {e}")))?;
    }
    if restore_users {
        sqlx::query("DELETE FROM users")
            .execute(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر تفريغ جدول المستخدمين: {e}")))?;
    }
    if restore_branches {
        sqlx::query("DELETE FROM branches")
            .execute(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر تفريغ جدول الفروع: {e}")))?;
    }

    let mut tables_restored = 0usize;
    let mut rows_restored = 0i64;

    let branches_opt = table_rows("branches");
    if let Some(ref b_rows) = branches_opt {
        let count = safe_insert_jsonb_table(&mut tx, "branches", b_rows, &["manager_id"]).await?;
        if count > 0 {
            tables_restored += 1;
            rows_restored += count;
        }
    }

    let users_opt = table_rows("users");
    if let Some(ref u_rows) = users_opt {
        let count = safe_insert_jsonb_table(&mut tx, "users", u_rows, &[]).await?;
        if count > 0 {
            tables_restored += 1;
            rows_restored += count;
        }
    } else if !saved_user_branches.is_empty() {
        for (uid, bid) in saved_user_branches {
            sqlx::query(
                "UPDATE users
                 SET branch_id = $2
                 WHERE id = $1 AND EXISTS (SELECT 1 FROM branches WHERE id = $2)",
            )
            .bind(uid)
            .bind(bid)
            .execute(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر إعادة ربط فرع المستخدم: {e}")))?;
        }
    }

    if let Some(ref b_rows) = branches_opt {
        let b_cols = get_table_columns(&mut tx, "branches").await?;
        if b_cols.iter().any(|c| c == "manager_id")
            && b_rows
                .iter()
                .all(|r| r.as_object().is_some_and(|o| o.contains_key("manager_id")))
        {
            let raw = serde_json::to_string(b_rows)
                .map_err(|e| PosRepoError::Validation(format!("خطأ ربط مديري الفروع: {e}")))?;
            sqlx::query(
                "UPDATE branches b
                 SET manager_id = src.manager_id
                 FROM jsonb_populate_recordset(NULL::branches, $1::jsonb) src
                 WHERE b.id = src.id
                   AND src.manager_id IS NOT NULL
                   AND EXISTS (SELECT 1 FROM users u WHERE u.id = src.manager_id)",
            )
            .bind(&raw)
            .execute(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر ربط مديري الفروع: {e}")))?;
        }
    }

    if let Some(settings_rows) = table_rows("system_settings") {
        let raw = serde_json::to_string(&settings_rows)
            .map_err(|e| PosRepoError::Validation(format!("خطأ إعدادات النظام: {e}")))?;
        sqlx::query("DELETE FROM system_settings WHERE setting_key <> 'last_valid_time'")
            .execute(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر تحديث إعدادات النظام: {e}")))?;
        let res = sqlx::query(
            "INSERT INTO system_settings (setting_key, setting_value, updated_at)
             SELECT setting_key, setting_value, COALESCE(updated_at, NOW())
             FROM jsonb_populate_recordset(NULL::system_settings, $1::jsonb)
             WHERE setting_key <> 'last_valid_time'
             ON CONFLICT (setting_key)
             DO UPDATE SET setting_value = EXCLUDED.setting_value,
                           updated_at = EXCLUDED.updated_at",
        )
        .bind(&raw)
        .execute(&mut *tx)
        .await
        .map_err(|e| PosRepoError::Validation(format!("تعذر استعادة إعدادات النظام: {e}")))?;
        tables_restored += 1;
        rows_restored += res.rows_affected() as i64;
        reset_table_id_sequence(&mut tx, "system_settings").await?;
    }

    // Build valid ID sets for FK sanitization across legacy/partial snapshots.
    let valid_user_ids = if restore_users {
        collect_i64_ids(users_opt.as_deref(), "id")
    } else {
        existing_user_ids
    };
    let valid_shift_ids = collect_i64_ids(table_rows("cashier_shifts").as_deref(), "id");
    let valid_table_ids = collect_i64_ids(table_rows("tables").as_deref(), "id");
    let valid_material_ids = collect_i64_ids(table_rows("inventory_materials").as_deref(), "id");
    let valid_mod_opt_ids = collect_i64_ids(table_rows("modifier_options").as_deref(), "id");
    let valid_printer_ids = collect_i64_ids(table_rows("printers").as_deref(), "id");

    for table in BACKUP_TABLES_FORWARD {
        if matches!(table, "branches" | "users" | "system_settings") {
            continue;
        }
        let Some(mut rows) = table_rows(table) else {
            continue;
        };

        // Sanitize cross-table nullable/required FKs for legacy v1 & partial snapshots.
        match table {
            "branch_settings"
            | "category_branch_availability"
            | "product_branch_availability"
            | "product_variant_branch_availability" => {
                sanitize_nullable_fk(&mut rows, "updated_by", &valid_user_ids);
            }
            "inventory_history" | "material_stock_history" => {
                remap_required_fk(&mut rows, "user_id", &valid_user_ids, existing_owner_id);
            }
            "modifier_options" => {
                sanitize_nullable_fk(&mut rows, "material_id", &valid_material_ids);
            }
            "table_requests" => {
                remap_required_fk(&mut rows, "waiter_id", &valid_user_ids, existing_owner_id);
                sanitize_nullable_fk(&mut rows, "manager_id", &valid_user_ids);
            }
            "table_reservations" => {
                remap_required_fk(&mut rows, "created_by", &valid_user_ids, existing_owner_id);
            }
            "cashier_shifts" => {
                remap_required_fk(&mut rows, "cashier_id", &valid_user_ids, existing_owner_id);
            }
            "orders" => {
                remap_required_fk(&mut rows, "waiter_id", &valid_user_ids, existing_owner_id);
                sanitize_nullable_fk(&mut rows, "cashier_id", &valid_user_ids);
                sanitize_nullable_fk(&mut rows, "table_id", &valid_table_ids);
                sanitize_nullable_fk(&mut rows, "shift_id", &valid_shift_ids);
            }
            "order_item_modifiers" => {
                sanitize_nullable_fk(&mut rows, "modifier_option_id", &valid_mod_opt_ids);
                sanitize_nullable_fk(&mut rows, "material_id", &valid_material_ids);
            }
            "order_status_logs" | "activity_log" => {
                remap_required_fk(&mut rows, "user_id", &valid_user_ids, existing_owner_id);
            }
            "invoices" => {
                remap_required_fk(&mut rows, "cashier_id", &valid_user_ids, existing_owner_id);
                sanitize_nullable_fk(&mut rows, "shift_id", &valid_shift_ids);
            }
            "print_jobs" => {
                sanitize_nullable_fk(&mut rows, "printer_id", &valid_printer_ids);
                sanitize_nullable_fk(&mut rows, "created_by", &valid_user_ids);
            }
            _ => {}
        }

        let count = safe_insert_jsonb_table(&mut tx, table, &rows, &[]).await?;
        if count > 0 {
            tables_restored += 1;
            rows_restored += count;
        }
    }

    if let Some(sess) = saved_session {
        let user_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id = $1 AND deleted_at IS NULL)",
        )
        .bind(sess.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| PosRepoError::Validation(format!("تعذر التحقق من جلسة المالك: {e}")))?;
        let target_uid: Option<i64> = if user_exists {
            Some(sess.user_id)
        } else {
            sqlx::query_scalar(
                "SELECT id FROM users WHERE role = 'owner' AND deleted_at IS NULL \
                 ORDER BY id ASC LIMIT 1",
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر تحديد جلسة المالك البديلة: {e}")))?
        };
        if let Some(uid) = target_uid {
            sqlx::query(
                "INSERT INTO user_sessions (user_id, token_hash, ip_address, user_agent, expires_at)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (token_hash) DO NOTHING",
            )
            .bind(uid)
            .bind(sess.token_hash)
            .bind(sess.ip_address)
            .bind(sess.user_agent)
            .bind(sess.expires_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر حفظ جلسة المالك: {e}")))?;
        }
    }

    tx.commit()
        .await
        .map_err(|e| PosRepoError::Validation(format!("تعذر اعتماد الاستعادة: {e}")))?;

    Ok(RestoreBackupSummary {
        format,
        tables_restored,
        rows_restored,
        safety_backup_filename: None,
    })
}

pub async fn list_backup_records(pool: &PgPool) -> Result<Vec<BackupRecordRow>, PosRepoError> {
    sqlx::query_as::<_, BackupRecordRow>(
        "SELECT br.id,
                br.filename,
                br.size_bytes,
                br.checksum_sha256,
                br.created_by,
                u.name AS created_by_name,
                br.created_at
         FROM backup_records br
         LEFT JOIN users u ON u.id = br.created_by
         ORDER BY br.created_at DESC, br.id DESC",
    )
    .fetch_all(pool)
    .await
    .map_err(Into::into)
}

pub async fn insert_backup_record(
    pool: &PgPool,
    filename: &str,
    size_bytes: i64,
    checksum_sha256: &str,
    created_by: i64,
) -> Result<BackupRecordRow, PosRepoError> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO backup_records (filename, size_bytes, checksum_sha256, created_by)
         VALUES ($1, $2, $3, $4)
         RETURNING id",
    )
    .bind(filename)
    .bind(size_bytes)
    .bind(checksum_sha256)
    .bind(created_by)
    .fetch_one(pool)
    .await?;

    get_backup_record(pool, id).await
}

pub async fn get_backup_record(
    pool: &PgPool,
    backup_id: i64,
) -> Result<BackupRecordRow, PosRepoError> {
    sqlx::query_as::<_, BackupRecordRow>(
        "SELECT br.id,
                br.filename,
                br.size_bytes,
                br.checksum_sha256,
                br.created_by,
                u.name AS created_by_name,
                br.created_at
         FROM backup_records br
         LEFT JOIN users u ON u.id = br.created_by
         WHERE br.id = $1
         LIMIT 1",
    )
    .bind(backup_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("سجل النسخة الاحتياطية غير موجود".to_string()))
}

pub async fn delete_backup_record(pool: &PgPool, backup_id: i64) -> Result<String, PosRepoError> {
    let filename: Option<String> =
        sqlx::query_scalar("DELETE FROM backup_records WHERE id = $1 RETURNING filename")
            .bind(backup_id)
            .fetch_optional(pool)
            .await?;
    filename.ok_or_else(|| PosRepoError::NotFound("سجل النسخة الاحتياطية غير موجود".to_string()))
}

pub async fn get_auto_backup_schedule(
    pool: &PgPool,
) -> Result<AutoBackupSchedulePayload, PosRepoError> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT setting_key, setting_value
         FROM system_settings
         WHERE setting_key IN (
             'auto_backup_enabled', 'auto_backup_frequency', 'auto_backup_time',
             'auto_backup_weekday', 'auto_backup_retention', 'auto_backup_last_run_at',
             'auto_backup_last_error'
         )",
    )
    .fetch_all(pool)
    .await?;

    let mut payload = AutoBackupSchedulePayload::default();
    for (k, v) in rows {
        let val = v.unwrap_or_default();
        match k.as_str() {
            "auto_backup_enabled" => payload.enabled = val == "1" || val == "true",
            "auto_backup_frequency"
                if matches!(val.as_str(), "daily" | "every_6h" | "every_12h" | "weekly") =>
            {
                payload.frequency = val;
            }
            "auto_backup_time" if val.trim().len() == 5 && val.contains(':') => {
                payload.backup_time = val.trim().to_string();
            }
            "auto_backup_weekday" => {
                if let Ok(d) = val.trim().parse::<i32>() {
                    payload.weekday = d.clamp(0, 6);
                }
            }
            "auto_backup_retention" => {
                if let Ok(r) = val.trim().parse::<i32>() {
                    payload.retention_count = r.clamp(1, 90);
                }
            }
            "auto_backup_last_run_at" if !val.trim().is_empty() => {
                payload.last_run_at = Some(val.trim().to_string());
            }
            "auto_backup_last_error" if !val.trim().is_empty() => {
                payload.last_error = Some(val.trim().to_string());
            }
            _ => {}
        }
    }
    Ok(payload)
}

pub async fn update_auto_backup_schedule(
    pool: &PgPool,
    payload: AutoBackupSchedulePayload,
) -> Result<AutoBackupSchedulePayload, PosRepoError> {
    let freq = match payload.frequency.trim() {
        "daily" | "every_6h" | "every_12h" | "weekly" => payload.frequency.trim().to_string(),
        _ => {
            return Err(PosRepoError::Validation(
                "تكرار النسخ التلقائي غير صالح".to_string(),
            ));
        }
    };
    let time_trimmed = payload.backup_time.trim();
    let valid_time = time_trimmed.len() == 5
        && time_trimmed.as_bytes()[2] == b':'
        && time_trimmed[0..2]
            .parse::<u32>()
            .map(|h| h < 24)
            .unwrap_or(false)
        && time_trimmed[3..5]
            .parse::<u32>()
            .map(|m| m < 60)
            .unwrap_or(false);
    if !valid_time {
        return Err(PosRepoError::Validation(
            "وقت النسخ الاحتياطي يجب أن يكون بصيغة HH:MM (مثال 03:00)".to_string(),
        ));
    }
    let weekday = payload.weekday.clamp(0, 6);
    let retention = payload.retention_count.clamp(1, 90);

    let entries = [
        ("auto_backup_enabled", bool_str(payload.enabled)),
        ("auto_backup_frequency", freq),
        ("auto_backup_time", time_trimmed.to_string()),
        ("auto_backup_weekday", weekday.to_string()),
        ("auto_backup_retention", retention.to_string()),
    ];

    let mut tx = pool.begin().await?;
    for (k, v) in entries {
        sqlx::query(
            "INSERT INTO system_settings (setting_key, setting_value, updated_at)
             VALUES ($1, $2, NOW())
             ON CONFLICT (setting_key)
             DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
        )
        .bind(k)
        .bind(v)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    get_auto_backup_schedule(pool).await
}

pub async fn record_auto_backup_result(
    pool: &PgPool,
    last_run_at: &str,
    last_error: Option<&str>,
) -> Result<(), PosRepoError> {
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value, updated_at)
         VALUES ('auto_backup_last_run_at', $1, NOW())
         ON CONFLICT (setting_key)
         DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
    )
    .bind(last_run_at)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value, updated_at)
         VALUES ('auto_backup_last_error', $1, NOW())
         ON CONFLICT (setting_key)
         DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
    )
    .bind(last_error.unwrap_or(""))
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_auto_backup_records_for_pruning(
    pool: &PgPool,
) -> Result<Vec<BackupRecordRow>, PosRepoError> {
    sqlx::query_as::<_, BackupRecordRow>(
        "SELECT br.id,
                br.filename,
                br.size_bytes,
                br.checksum_sha256,
                br.created_by,
                u.name AS created_by_name,
                br.created_at
         FROM backup_records br
         LEFT JOIN users u ON u.id = br.created_by
         WHERE br.filename LIKE 'injezly-auto-backup-%'
         ORDER BY br.created_at DESC, br.id DESC",
    )
    .fetch_all(pool)
    .await
    .map_err(Into::into)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RemoteAccessSettingsPayload {
    #[serde(default)]
    pub remote_access_enabled: bool,
    #[serde(default)]
    pub remote_allow_branch_manager: bool,
    #[serde(default)]
    pub remote_read_only: bool,
    #[serde(default)]
    pub remote_custom_cidrs: String,
}

pub async fn get_remote_access_settings(
    pool: &PgPool,
) -> Result<RemoteAccessSettingsPayload, PosRepoError> {
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT setting_key, setting_value
         FROM system_settings
         WHERE setting_key IN (
           'remote_access_enabled',
           'remote_allow_branch_manager',
           'remote_read_only',
           'remote_custom_cidrs'
         )",
    )
    .fetch_all(pool)
    .await?;

    let mut payload = RemoteAccessSettingsPayload::default();
    for (k, v) in rows {
        let val = v.unwrap_or_default();
        match k.as_str() {
            "remote_access_enabled" => payload.remote_access_enabled = val == "1" || val == "true",
            "remote_allow_branch_manager" => {
                payload.remote_allow_branch_manager = val == "1" || val == "true";
            }
            "remote_read_only" => payload.remote_read_only = val == "1" || val == "true",
            "remote_custom_cidrs" => payload.remote_custom_cidrs = val,
            _ => {}
        }
    }
    Ok(payload)
}

pub async fn update_remote_access_settings(
    pool: &PgPool,
    payload: &RemoteAccessSettingsPayload,
) -> Result<RemoteAccessSettingsPayload, PosRepoError> {
    let entries = [
        (
            "remote_access_enabled",
            if payload.remote_access_enabled {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "remote_allow_branch_manager",
            if payload.remote_allow_branch_manager {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "remote_read_only",
            if payload.remote_read_only {
                "true"
            } else {
                "false"
            }
            .to_string(),
        ),
        (
            "remote_custom_cidrs",
            payload.remote_custom_cidrs.trim().to_string(),
        ),
    ];

    let mut tx = pool.begin().await?;
    for (key, value) in entries {
        sqlx::query(
            "INSERT INTO system_settings (setting_key, setting_value, updated_at)
             VALUES ($1, $2, NOW())
             ON CONFLICT (setting_key)
             DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
        )
        .bind(key)
        .bind(value)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    get_remote_access_settings(pool).await
}

#[derive(Debug, Clone, Serialize)]
pub struct ResetDatabaseSummary {
    pub safety_backup_filename: String,
    pub tables_cleared: usize,
    pub seeded_sample_menu: bool,
    pub main_branch_id: i64,
}

#[derive(Debug, Clone, FromRow)]
struct PreservedOwnerRow {
    username: String,
    password: String,
    name: String,
    email: String,
    phone: Option<String>,
}

pub async fn reset_database_full(
    pool: &PgPool,
    actor_user_id: i64,
    preserve_token_hash: &str,
    seed_sample_menu: bool,
) -> Result<ResetDatabaseSummary, PosRepoError> {
    let owner: PreservedOwnerRow = sqlx::query_as(
        "SELECT username, password, name, email, phone
         FROM users
         WHERE id = $1 AND role = 'owner' AND deleted_at IS NULL
         LIMIT 1",
    )
    .bind(actor_user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| {
        PosRepoError::Forbidden("إعادة تهيئة قاعدة البيانات متاحة للمالك فقط".to_string())
    })?;

    let saved_session: Option<SavedSessionRow> = if preserve_token_hash.is_empty() {
        None
    } else {
        sqlx::query_as(
            "SELECT user_id, token_hash, ip_address, user_agent, expires_at
             FROM user_sessions
             WHERE token_hash = $1
             LIMIT 1",
        )
        .bind(preserve_token_hash)
        .fetch_optional(pool)
        .await?
    };

    let last_valid_time: Option<String> = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'last_valid_time' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .flatten();

    let mut tx = pool.begin().await?;

    sqlx::query("DELETE FROM user_sessions")
        .execute(&mut *tx)
        .await?;

    // Delete in strict FK-safe dependency order so system_activations, backup_records,
    // system_error_reports, _sqlx_migrations, and last_valid_time remain untouched.
    let delete_order = [
        "print_jobs",
        "printers",
        "manual_invoice_costs",
        "invoice_items",
        "invoices",
        "order_item_modifiers",
        "order_status_logs",
        "order_items",
        "orders",
        "cashier_shifts",
        "delivery_drivers",
        "table_reservations",
        "table_requests",
        "tables",
        "material_stock_history",
        "inventory_history",
        "inventory",
        "variant_stock_recipes",
        "branch_material_stock",
        "inventory_materials",
        "product_modifier_groups",
        "category_modifier_groups",
        "modifier_options",
        "modifier_groups",
        "product_variant_branch_availability",
        "product_branch_availability",
        "category_branch_availability",
        "product_branches",
        "category_branches",
        "product_variants",
        "products",
        "product_categories",
        "currencies",
        "branch_settings",
        "activity_log",
        "users",
        "branches",
    ];
    for table in delete_order {
        let sql = format!("DELETE FROM {table}");
        sqlx::query(&sql)
            .execute(&mut *tx)
            .await
            .map_err(|e| PosRepoError::Validation(format!("تعذر تفريغ جدول {table}: {e}")))?;
        reset_table_id_sequence(&mut tx, table).await?;
    }

    sqlx::query("DELETE FROM system_settings WHERE setting_key <> 'last_valid_time'")
        .execute(&mut *tx)
        .await?;
    if let Some(lvt) = last_valid_time {
        sqlx::query(
            "INSERT INTO system_settings (setting_key, setting_value, setting_description)
             VALUES ('last_valid_time', $1, 'آخر وقت صالح للنظام')
             ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
        )
        .bind(lvt)
        .execute(&mut *tx)
        .await?;
    }

    let default_settings = [
        ("tax_rate", "0", "نسبة الضريبة المضافة (%)"),
        ("service_fee_rate", "0", "نسبة رسوم الخدمة (%)"),
        ("cafe_name", "injezly cafe", "اسم المقهى"),
        ("receipt_footer", "شكراً لزيارتكم", "تذييل الإيصال"),
        ("cafe_logo", "", "مسار شعار المقهى"),
        (
            "qr_code_url",
            "https://injezly.com/",
            "رابط رمز الاستجابة السريعة",
        ),
        ("timezone", "Africa/Cairo", "المنطقة الزمنية"),
        ("time_format", "12", "تنسيق الوقت (12/24)"),
        ("show_kitchen_buttons", "1", "إظهار أزرار المطبخ"),
        ("show_financial_details", "1", "إظهار التفاصيل المالية"),
        (
            "barista_workflow_mode",
            "ticket_only",
            "طريقة تشغيل البار والمطبخ",
        ),
        (
            "auto_print_customer_receipt",
            "true",
            "طباعة فاتورة العميل تلقائياً",
        ),
        (
            "auto_print_kitchen_ticket",
            "true",
            "طباعة بون المطبخ تلقائياً",
        ),
        (
            "inventory_enabled",
            "true",
            "تفعيل نظام المخزون والخصم التلقائي",
        ),
        (
            "allow_negative_stock",
            "false",
            "السماح بالبيع بالسالب عند نفاد المخزون",
        ),
        (
            "require_open_shift_for_sales",
            "true",
            "منع الكاشير من البيع بدون وردية مفتوحة",
        ),
        (
            "reset_order_counter_on_shift",
            "true",
            "إعادة ترقيم الطلبات من 1 عند فتح كل وردية جديدة",
        ),
    ];
    for (key, val, desc) in default_settings {
        sqlx::query(
            "INSERT INTO system_settings (setting_key, setting_value, setting_description)
             VALUES ($1, $2, $3)
             ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
        )
        .bind(key)
        .bind(val)
        .bind(desc)
        .execute(&mut *tx)
        .await?;
    }

    let currencies = [
        ("جنيه مصري", "EGP", "ج.م", "1.0000", true),
        ("دولار أمريكي", "USD", "$", "0.0323", false),
        ("يورو", "EUR", "€", "0.0296", false),
        ("ريال سعودي", "SAR", "ر.س", "0.1211", false),
    ];
    for (name, code, symbol, rate, is_default) in currencies {
        let rate_dec = Decimal::from_str(rate).unwrap_or(Decimal::ONE);
        sqlx::query(
            "INSERT INTO currencies (name, code, symbol, exchange_rate, is_default)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(name)
        .bind(code)
        .bind(symbol)
        .bind(rate_dec)
        .bind(is_default)
        .execute(&mut *tx)
        .await?;
    }

    let main_branch_id: i64 =
        sqlx::query_scalar("INSERT INTO branches (name, address) VALUES ($1, $2) RETURNING id")
            .bind("الفرع الرئيسي")
            .bind("العنوان الرئيسي")
            .fetch_one(&mut *tx)
            .await?;

    let new_owner_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password, role, branch_id, name, email, phone)
         VALUES ($1, $2, 'owner', $3, $4, $5, $6)
         RETURNING id",
    )
    .bind(&owner.username)
    .bind(&owner.password)
    .bind(main_branch_id)
    .bind(&owner.name)
    .bind(&owner.email)
    .bind(owner.phone.as_deref())
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("UPDATE branches SET manager_id = $1 WHERE id = $2")
        .bind(new_owner_id)
        .bind(main_branch_id)
        .execute(&mut *tx)
        .await?;

    if let Some(sess) = saved_session {
        sqlx::query(
            "INSERT INTO user_sessions (user_id, token_hash, ip_address, user_agent, expires_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(new_owner_id)
        .bind(&sess.token_hash)
        .bind(sess.ip_address.as_deref())
        .bind(sess.user_agent.as_deref())
        .bind(sess.expires_at)
        .execute(&mut *tx)
        .await?;
    }

    for table in ["branches", "users", "currencies"] {
        reset_table_id_sequence(&mut tx, table).await?;
    }

    tx.commit().await?;

    if seed_sample_menu {
        crate::seed::seed_defaults(pool, &owner.password).await?;
    }

    Ok(ResetDatabaseSummary {
        safety_backup_filename: String::new(),
        tables_cleared: delete_order.len() + 1,
        seeded_sample_menu: seed_sample_menu,
        main_branch_id,
    })
}
