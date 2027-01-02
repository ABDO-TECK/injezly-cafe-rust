use crate::modifier_repo::{
    load_modifier_groups_conn, load_modifiers_for_order_items_conn, ModifierGroupRow,
    OrderItemModifierDetail,
};
use cafe_domain::units::{
    convert_unit_quantity, format_qty_clean, normalize_unit, serialize_opt_qty_number,
    serialize_qty_number, unit_label_ar,
};
use cafe_domain::{
    calculate_invoice_totals, MoneyError, OrderStatus, OrderType, ServiceChargeType,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection, PgPool};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PosRepoError {
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("المخزون غير كافٍ للصنف '{product_name}' (المتاح: {} {unit}، المطلوب: {} {unit})", format_qty_clean(*.available), format_qty_clean(*.requested))]
    InsufficientStock {
        product_name: String,
        available: Decimal,
        requested: Decimal,
        unit: String,
    },
    #[error("{0}")]
    InvalidTransition(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl From<MoneyError> for PosRepoError {
    fn from(err: MoneyError) -> Self {
        match err {
            MoneyError::InvalidDiscount => {
                Self::Validation("قيمة الخصم غير صالحة أو تتجاوز إجمالي الطلب".to_string())
            }
            MoneyError::NegativeSubtotal => {
                Self::Validation("إجمالي الطلب لا يمكن أن يكون سالباً".to_string())
            }
            MoneyError::NegativeTaxRate => {
                Self::Validation("نسبة الضريبة لا يمكن أن تكون سالبة".to_string())
            }
            MoneyError::NegativeServiceCharge => {
                Self::Validation("قيمة رسوم الخدمة لا يمكن أن تكون سالبة".to_string())
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PosConfig {
    pub tax_rate: Decimal,
    pub service_fee_rate: Decimal,
    pub cafe_name: String,
    pub receipt_footer: String,
    pub cafe_logo: String,
    pub logo_size: String,
    pub qr_code_url: String,
    pub time_format: String,
    pub currency_code: String,
    pub currency_symbol: String,
    pub barista_workflow_mode: String,
    pub auto_print_customer_receipt: bool,
    pub auto_print_kitchen_ticket: bool,
    pub barista_enable_keyboard_bump: bool,
    pub barista_enable_double_tap_bump: bool,
    pub barista_auto_clear_minutes: i32,
    pub inventory_enabled: bool,
    pub allow_negative_stock: bool,
    pub require_open_shift_for_sales: bool,
    pub reset_order_counter_on_shift: bool,
    pub show_unavailable_products_in_pos: bool,
    pub allow_waiter_table_requests: bool,
    pub allow_waiter_reservations: bool,
    pub show_kitchen_buttons: bool,
    pub numeral_system: String,
    pub payment_methods: Vec<crate::owner_repo::PaymentMethodOption>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PosCategory {
    pub id: i64,
    pub name: String,
    pub name_ar: Option<String>,
    pub name_en: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PosVariant {
    pub id: i64,
    pub product_id: i64,
    pub size: String,
    pub price: Decimal,
    #[serde(serialize_with = "serialize_opt_qty_number")]
    pub stock_qty: Option<Decimal>,
    pub stock_unit: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub stock_deduction_qty: Decimal,
    pub stock_deduction_unit: String,
    pub has_recipe: bool,
    #[serde(serialize_with = "serialize_opt_qty_number")]
    pub available_servings: Option<Decimal>,
    pub is_available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PosProduct {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub category_id: Option<i64>,
    pub base_price: Decimal,
    pub use_variants: bool,
    pub requires_barista: bool,
    pub stock_unit: String,
    pub sell_by_weight: bool,
    pub track_inventory: bool,
    pub shared_product_stock: bool,
    pub is_available: bool,
    pub modifier_group_ids: Vec<i64>,
    pub variants: Vec<PosVariant>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PosTable {
    pub id: i64,
    pub number: i32,
    pub status: String,
    pub location: Option<String>,
    pub capacity: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PosCatalog {
    pub branch_id: i64,
    pub config: PosConfig,
    pub categories: Vec<PosCategory>,
    pub products: Vec<PosProduct>,
    pub tables: Vec<PosTable>,
    pub modifier_groups: Vec<ModifierGroupRow>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OrderItemInput {
    pub product_id: i64,
    pub variant_id: Option<i64>,
    pub quantity: Decimal,
    pub notes: Option<String>,
    #[serde(default)]
    pub modifier_option_ids: Vec<i64>,
}

#[derive(Debug, Clone)]
pub struct CreateOrderInput {
    pub branch_id: i64,
    pub user_id: i64,
    pub require_cashier_open_shift: bool,
    pub order_type: OrderType,
    pub table_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address: Option<String>,
    pub driver_name: Option<String>,
    pub notes: Option<String>,
    pub items: Vec<OrderItemInput>,
}

#[derive(Debug, Clone)]
pub struct EditOrderInput {
    pub branch_id: i64,
    pub order_id: i64,
    pub user_id: i64,
    pub table_id: Option<i64>,
    pub notes: Option<String>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address: Option<String>,
    pub driver_name: Option<String>,
    pub items: Vec<OrderItemInput>,
    pub allow_completed_edit: bool,
}

#[derive(Debug, Clone)]
pub struct PayOrderInput {
    pub branch_id: i64,
    pub order_id: i64,
    pub cashier_id: i64,
    pub require_cashier_open_shift: bool,
    pub payment_method: String,
    pub discount: Decimal,
    pub discount_reason: Option<String>,
    pub service_charge_type: Option<ServiceChargeType>,
    pub service_charge_value: Option<Decimal>,
    pub amount_paid: Option<Decimal>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DirectCheckoutInput {
    pub branch_id: i64,
    pub cashier_id: i64,
    pub require_cashier_open_shift: bool,
    pub order_type: OrderType,
    pub table_id: Option<i64>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address: Option<String>,
    pub driver_name: Option<String>,
    pub payment_method: String,
    pub discount: Decimal,
    pub discount_reason: Option<String>,
    pub service_charge_type: Option<ServiceChargeType>,
    pub service_charge_value: Option<Decimal>,
    pub amount_paid: Option<Decimal>,
    pub notes: Option<String>,
    pub items: Vec<OrderItemInput>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OrderItemDetail {
    pub id: i64,
    pub order_id: i64,
    pub product_id: i64,
    pub product_name: String,
    pub product_variant_id: Option<i64>,
    pub variant_size: Option<String>,
    #[serde(serialize_with = "serialize_qty_number")]
    pub quantity: Decimal,
    pub price: Decimal,
    pub notes: Option<String>,
    pub status: String,
    #[sqlx(skip)]
    pub modifiers: Vec<OrderItemModifierDetail>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OrderHeaderRow {
    pub id: i64,
    pub daily_order_number: Option<i32>,
    pub branch_id: i64,
    pub table_id: Option<i64>,
    pub table_number: Option<i32>,
    pub waiter_id: i64,
    pub cashier_id: Option<i64>,
    pub status: String,
    pub payment_status: String,
    pub order_type: String,
    pub amount: Decimal,
    pub notes: Option<String>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address: Option<String>,
    pub driver_name: Option<String>,
    pub requires_barista: bool,
    pub barista_dismissed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub invoice_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrderDetail {
    #[serde(flatten)]
    pub order: OrderHeaderRow,
    pub items: Vec<OrderItemDetail>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InvoiceSummary {
    pub id: i64,
    pub branch_id: i64,
    pub order_id: Option<i64>,
    pub daily_order_number: Option<i32>,
    pub cashier_id: i64,
    pub cashier_name: String,
    pub amount: Decimal,
    pub discount: Decimal,
    pub tax_rate: Decimal,
    pub tax_amount: Decimal,
    pub final_amount: Decimal,
    pub payment_method: String,
    pub service_charge: Decimal,
    pub service_charge_type: String,
    pub service_charge_rate: Decimal,
    pub status: String,
    pub discount_reason: Option<String>,
    pub notes: Option<String>,
    pub amount_paid: Option<Decimal>,
    pub change_amount: Option<Decimal>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InvoiceItemRow {
    pub id: i64,
    pub invoice_id: i64,
    pub product_name: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub quantity: Decimal,
    pub price: Decimal,
    pub total: Decimal,
    pub modifiers_text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InvoiceReceipt {
    #[serde(flatten)]
    pub invoice: InvoiceSummary,
    pub items: Vec<InvoiceItemRow>,
    pub cafe_name: String,
    pub receipt_footer: String,
    pub cafe_logo: String,
    pub logo_size: String,
    pub qr_code_url: String,
    pub qr_code_svg: Option<String>,
    pub currency_code: String,
    pub currency_symbol: String,
    pub branch_name: String,
    pub branch_address: String,
    pub branch_phone: Option<String>,
    pub order_type: Option<String>,
    pub table_number: Option<i32>,
    pub waiter_name: Option<String>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address: Option<String>,
    pub driver_name: Option<String>,
    pub time_format: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DeliveryCustomerSuggestion {
    pub customer_name: String,
    pub customer_phone: String,
    pub customer_address: String,
    pub order_count: i64,
    pub last_order_date: DateTime<Utc>,
}

pub struct UpdateOrderItemInput {
    pub branch_id: i64,
    pub order_id: i64,
    pub item_id: i64,
    pub user_id: i64,
    pub quantity: Decimal,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShiftSummary {
    pub branch_id: i64,
    pub completed_invoices: i64,
    pub total_sales: Decimal,
    pub cash_sales: Decimal,
    pub card_sales: Decimal,
    pub other_sales: Decimal,
    pub open_orders: i64,
    pub cancelled_orders: i64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DeliveryDriverRecord {
    pub id: i64,
    pub branch_id: i64,
    pub name: String,
    pub phone: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct CashierShiftRecord {
    pub id: i64,
    pub branch_id: i64,
    pub cashier_id: i64,
    pub cashier_name: String,
    pub status: String,
    pub opening_cash: Decimal,
    pub closing_cash: Option<Decimal>,
    pub expected_cash: Decimal,
    pub cash_variance: Decimal,
    pub opening_notes: Option<String>,
    pub closing_notes: Option<String>,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ShiftReportOrderTypeBreakdown {
    pub order_type: String,
    pub orders_count: i64,
    pub sales_total: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ShiftReportProductLine {
    pub product_name: String,
    #[serde(serialize_with = "serialize_qty_number")]
    pub quantity_sold: Decimal,
    pub revenue: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ShiftReportDriverLine {
    pub driver_name: String,
    pub orders_count: i64,
    pub paid_total: Decimal,
    pub unpaid_total: Decimal,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ShiftReportInvoiceRow {
    pub id: i64,
    pub daily_order_number: Option<i32>,
    pub order_type: String,
    pub final_amount: Decimal,
    pub payment_method: String,
    pub status: String,
    pub driver_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShiftFullReport {
    pub shift: CashierShiftRecord,
    pub cafe_name: String,
    pub branch_name: String,
    pub branch_address: String,
    pub branch_phone: Option<String>,
    pub currency_symbol: String,
    pub completed_invoices: i64,
    pub cancelled_invoices: i64,
    pub gross_subtotal: Decimal,
    pub total_discounts: Decimal,
    pub total_tax: Decimal,
    pub total_service_charge: Decimal,
    pub net_sales: Decimal,
    pub cash_sales: Decimal,
    pub card_sales: Decimal,
    pub bank_transfer_sales: Decimal,
    pub other_sales: Decimal,
    pub open_orders: i64,
    pub cancelled_orders: i64,
    pub total_orders: i64,
    pub by_order_type: Vec<ShiftReportOrderTypeBreakdown>,
    pub top_products: Vec<ShiftReportProductLine>,
    pub drivers_summary: Vec<ShiftReportDriverLine>,
    pub invoices: Vec<ShiftReportInvoiceRow>,
}

async fn find_open_shift_id_conn(
    tx: &mut PgConnection,
    branch_id: i64,
    cashier_id: i64,
) -> Result<Option<i64>, PosRepoError> {
    let shift_id: Option<i64> = sqlx::query_scalar(
        "SELECT id
         FROM cashier_shifts
         WHERE branch_id = $1 AND cashier_id = $2 AND status = 'open'
         ORDER BY opened_at DESC
         LIMIT 1",
    )
    .bind(branch_id)
    .bind(cashier_id)
    .fetch_optional(&mut *tx)
    .await?;
    Ok(shift_id)
}

async fn remember_driver_name_conn(
    tx: &mut PgConnection,
    branch_id: i64,
    driver_name: Option<&str>,
) -> Result<(), PosRepoError> {
    let Some(clean) = driver_name.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO delivery_drivers (branch_id, name, is_active)
         VALUES ($1, $2, TRUE)
         ON CONFLICT (branch_id, name) DO UPDATE
         SET is_active = TRUE, updated_at = NOW()",
    )
    .bind(branch_id)
    .bind(clean)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

#[derive(Debug, FromRow)]
struct ProductRow {
    id: i64,
    name: String,
    description: Option<String>,
    category: Option<String>,
    category_id: Option<i64>,
    price: Option<Decimal>,
    use_variants: bool,
    requires_barista: bool,
    stock_unit: String,
    sell_by_weight: bool,
    track_inventory: bool,
    shared_product_stock: bool,
    is_available: bool,
}

#[derive(Debug, FromRow)]
struct VariantRow {
    id: i64,
    product_id: i64,
    size: String,
    price: Decimal,
    stock_qty: Option<Decimal>,
    stock_unit: String,
    stock_deduction_qty: Decimal,
    stock_deduction_unit: String,
    is_available: bool,
}

#[derive(Debug, FromRow)]
struct CatalogRecipeRow {
    product_variant_id: i64,
    quantity_required: Decimal,
    recipe_unit: String,
    material_unit: String,
    branch_qty: Decimal,
}

#[derive(Debug, Clone)]
struct ResolvedModifierSelection {
    modifier_option_id: i64,
    group_name: String,
    modifier_name: String,
    price: Decimal,
    material_id: Option<i64>,
    deduct_quantity: Decimal,
    deduct_unit: String,
}

#[derive(Debug, Clone)]
struct ResolvedLine {
    product_id: i64,
    variant_id: Option<i64>,
    display_name: String,
    unit_price: Decimal,
    quantity: Decimal,
    notes: Option<String>,
    requires_barista: bool,
    modifiers: Vec<ResolvedModifierSelection>,
}

pub(crate) fn parse_order_status(status: &str) -> Option<OrderStatus> {
    match status {
        "pending" => Some(OrderStatus::Pending),
        "preparing" => Some(OrderStatus::Preparing),
        "ready" => Some(OrderStatus::Ready),
        "out_for_delivery" => Some(OrderStatus::OutForDelivery),
        "delivered" => Some(OrderStatus::Delivered),
        "completed" => Some(OrderStatus::Completed),
        "cancelled" => Some(OrderStatus::Cancelled),
        _ => None,
    }
}

fn parse_decimal_setting(raw: Option<String>, default: Decimal) -> Decimal {
    raw.and_then(|s| Decimal::from_str(s.trim()).ok())
        .filter(|d| *d >= Decimal::ZERO)
        .unwrap_or(default)
}

fn parse_bool_setting(raw: Option<String>, default: bool) -> bool {
    match raw.as_deref().map(str::trim) {
        Some("true" | "1" | "yes" | "on") => true,
        Some("false" | "0" | "no" | "off") => false,
        _ => default,
    }
}

async fn load_pos_config_for_branch_conn(
    conn: &mut PgConnection,
    branch_id: Option<i64>,
) -> Result<PosConfig, PosRepoError> {
    let settings_rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT setting_key, setting_value
         FROM system_settings
         WHERE setting_key IN (
             'tax_rate', 'service_fee_rate', 'cafe_name', 'receipt_footer', 'cafe_logo', 'logo_size', 'qr_code_url',
             'time_format', 'barista_workflow_mode', 'auto_print_customer_receipt', 'auto_print_kitchen_ticket',
             'barista_enable_keyboard_bump', 'barista_enable_double_tap_bump', 'barista_auto_clear_minutes',
             'inventory_enabled', 'allow_negative_stock', 'require_open_shift_for_sales', 'reset_order_counter_on_shift',
             'show_unavailable_products_in_pos', 'allow_waiter_table_requests', 'allow_waiter_reservations',
             'show_kitchen_buttons', 'numeral_system', 'payment_methods_json'
         )",
    )
    .fetch_all(&mut *conn)
    .await?;

    let branch_rows: Vec<(String, Option<String>)> = if let Some(bid) = branch_id {
        sqlx::query_as(
            "SELECT setting_key, setting_value
             FROM branch_settings
             WHERE branch_id = $1",
        )
        .bind(bid)
        .fetch_all(&mut *conn)
        .await?
    } else {
        Vec::new()
    };

    let mut tax_rate = Decimal::ZERO;
    let mut service_fee_rate = Decimal::ZERO;
    let mut cafe_name = "injezly cafe".to_string();
    let mut receipt_footer = "شكراً لزيارتكم".to_string();
    let mut cafe_logo = String::new();
    let mut logo_size = "medium".to_string();
    let mut qr_code_url = "https://injezly.com/".to_string();
    let mut time_format = "12".to_string();
    let mut barista_workflow_mode = "ticket_only".to_string();
    let mut auto_print_customer_receipt = true;
    let mut auto_print_kitchen_ticket = true;
    let mut barista_enable_keyboard_bump = true;
    let mut barista_enable_double_tap_bump = true;
    let mut barista_auto_clear_minutes: i32 = 30;
    let mut inventory_enabled = true;
    let mut allow_negative_stock = false;
    let mut require_open_shift_for_sales = true;
    let mut reset_order_counter_on_shift = true;
    let mut show_unavailable_products_in_pos = false;
    let mut allow_waiter_table_requests = true;
    let mut allow_waiter_reservations = true;
    let mut show_kitchen_buttons = true;
    let mut numeral_system = "western".to_string();
    let mut payment_methods = crate::owner_repo::default_payment_methods();

    for (key, val) in settings_rows.into_iter().chain(branch_rows) {
        match key.as_str() {
            "tax_rate" => tax_rate = parse_decimal_setting(val, Decimal::ZERO),
            "service_fee_rate" => service_fee_rate = parse_decimal_setting(val, Decimal::ZERO),
            "cafe_name" => {
                if let Some(v) = val.filter(|s| !s.trim().is_empty()) {
                    cafe_name = v;
                }
            }
            "receipt_footer" => {
                receipt_footer = val.unwrap_or_default();
            }
            "cafe_logo" => {
                cafe_logo = val.unwrap_or_default();
            }
            "logo_size" => {
                if let Some(v) = val.filter(|s| matches!(s.as_str(), "small" | "medium" | "large"))
                {
                    logo_size = v;
                }
            }
            "qr_code_url" => {
                if let Some(v) = val.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    qr_code_url = v;
                }
            }
            "time_format" => {
                if let Some(v) = val.filter(|s| matches!(s.as_str(), "12" | "24")) {
                    time_format = v;
                }
            }
            "barista_workflow_mode" => {
                if let Some(v) = val.filter(|s| {
                    matches!(
                        s.as_str(),
                        "ticket_only" | "screen_only" | "screen_and_ticket"
                    )
                }) {
                    barista_workflow_mode = v;
                }
            }
            "auto_print_customer_receipt" => {
                auto_print_customer_receipt = parse_bool_setting(val, true);
            }
            "auto_print_kitchen_ticket" => {
                auto_print_kitchen_ticket = parse_bool_setting(val, true);
            }
            "barista_enable_keyboard_bump" => {
                barista_enable_keyboard_bump = parse_bool_setting(val, true);
            }
            "barista_enable_double_tap_bump" => {
                barista_enable_double_tap_bump = parse_bool_setting(val, true);
            }
            "barista_auto_clear_minutes" => {
                if let Some(m) = val.and_then(|s| s.trim().parse::<i32>().ok()) {
                    barista_auto_clear_minutes = m.clamp(0, 720);
                }
            }
            "inventory_enabled" => {
                inventory_enabled = parse_bool_setting(val, true);
            }
            "allow_negative_stock" => {
                allow_negative_stock = parse_bool_setting(val, false);
            }
            "require_open_shift_for_sales" => {
                require_open_shift_for_sales = parse_bool_setting(val, true);
            }
            "reset_order_counter_on_shift" => {
                reset_order_counter_on_shift = parse_bool_setting(val, true);
            }
            "show_unavailable_products_in_pos" => {
                show_unavailable_products_in_pos = parse_bool_setting(val, false);
            }
            "allow_waiter_table_requests" => {
                allow_waiter_table_requests = parse_bool_setting(val, true);
            }
            "allow_waiter_reservations" => {
                allow_waiter_reservations = parse_bool_setting(val, true);
            }
            "show_kitchen_buttons" => {
                show_kitchen_buttons = parse_bool_setting(val, true);
            }
            "numeral_system" => {
                if let Some(v) = val {
                    numeral_system = crate::owner_repo::normalize_numeral_system(&v);
                }
            }
            "payment_methods_json" => {
                if let Some(v) = val {
                    payment_methods = crate::owner_repo::parse_payment_methods_json(&v);
                }
            }
            _ => {}
        }
    }

    let currency: Option<(String, String)> = sqlx::query_as(
        "SELECT code, symbol
         FROM currencies
         ORDER BY is_default DESC, id ASC
         LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await?;

    let (currency_code, currency_symbol) =
        currency.unwrap_or_else(|| ("EGP".to_string(), "ج.م".to_string()));

    Ok(PosConfig {
        tax_rate,
        service_fee_rate,
        cafe_name,
        receipt_footer,
        cafe_logo,
        logo_size,
        qr_code_url,
        time_format,
        currency_code,
        currency_symbol,
        barista_workflow_mode,
        auto_print_customer_receipt,
        auto_print_kitchen_ticket,
        barista_enable_keyboard_bump,
        barista_enable_double_tap_bump,
        barista_auto_clear_minutes,
        inventory_enabled,
        allow_negative_stock,
        require_open_shift_for_sales,
        reset_order_counter_on_shift,
        show_unavailable_products_in_pos,
        allow_waiter_table_requests,
        allow_waiter_reservations,
        show_kitchen_buttons,
        numeral_system,
        payment_methods,
    })
}

async fn load_pos_config_conn(conn: &mut PgConnection) -> Result<PosConfig, PosRepoError> {
    load_pos_config_for_branch_conn(conn, None).await
}

fn render_qr_svg(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    qrcode::QrCode::new(trimmed.as_bytes()).ok().map(|code| {
        code.render::<qrcode::render::svg::Color<'_>>()
            .min_dimensions(128, 128)
            .dark_color(qrcode::render::svg::Color("#111111"))
            .light_color(qrcode::render::svg::Color("#ffffff"))
            .build()
    })
}

pub async fn get_pos_config(pool: &PgPool) -> Result<PosConfig, PosRepoError> {
    let mut conn = pool.acquire().await?;
    load_pos_config_conn(&mut conn).await
}

pub async fn list_pos_catalog(pool: &PgPool, branch_id: i64) -> Result<PosCatalog, PosRepoError> {
    let mut conn = pool.acquire().await?;
    let config = load_pos_config_for_branch_conn(&mut conn, Some(branch_id)).await?;

    let categories = sqlx::query_as::<_, PosCategory>(
        "SELECT c.id, c.name, c.name_ar, c.name_en
         FROM product_categories c
         LEFT JOIN category_branch_availability cba
           ON cba.category_id = c.id AND cba.branch_id = $1
         WHERE c.availability = TRUE
           AND COALESCE(cba.is_available, TRUE) = TRUE
           AND (
             NOT EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id)
             OR EXISTS (SELECT 1 FROM category_branches cb WHERE cb.category_id = c.id AND cb.branch_id = $1)
           )
         ORDER BY c.id ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let product_rows = sqlx::query_as::<_, ProductRow>(
        "SELECT p.id, p.name, p.description, p.category, p.category_id, p.price, p.use_variants,
                COALESCE(p.requires_barista, TRUE) AS requires_barista,
                COALESCE(p.stock_unit, 'piece') AS stock_unit,
                COALESCE(p.sell_by_weight, FALSE) AS sell_by_weight,
                COALESCE(p.track_inventory, TRUE) AS track_inventory,
                COALESCE(p.shared_product_stock, FALSE) AS shared_product_stock,
                (p.availability
                 AND COALESCE(pba.is_available, TRUE)
                 AND COALESCE(cba.is_available, TRUE)) AS is_available
         FROM products p
         LEFT JOIN product_branch_availability pba
           ON pba.product_id = p.id AND pba.branch_id = $1
         LEFT JOIN category_branch_availability cba
           ON cba.category_id = p.category_id AND cba.branch_id = $1
         WHERE ($2::BOOLEAN OR (
                 p.availability = TRUE
                 AND COALESCE(pba.is_available, TRUE) = TRUE
                 AND COALESCE(cba.is_available, TRUE) = TRUE
               ))
           AND (
             NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
             OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $1)
           )
         ORDER BY p.id ASC",
    )
    .bind(branch_id)
    .bind(config.show_unavailable_products_in_pos)
    .fetch_all(&mut *conn)
    .await?;

    let variant_rows = sqlx::query_as::<_, VariantRow>(
        "SELECT pv.id, pv.product_id, pv.size, pv.price,
                inv.quantity AS stock_qty,
                COALESCE(NULLIF(inv.unit, ''), p.stock_unit, 'piece') AS stock_unit,
                COALESCE(pv.stock_deduction_qty, 1::NUMERIC) AS stock_deduction_qty,
                COALESCE(NULLIF(pv.stock_deduction_unit, ''), p.stock_unit, 'piece') AS stock_deduction_unit,
                COALESCE(pvba.is_available, TRUE) AS is_available
         FROM product_variants pv
         JOIN products p ON p.id = pv.product_id
         LEFT JOIN inventory inv
           ON inv.product_variant_id = pv.id AND inv.branch_id = $1
         LEFT JOIN product_variant_branch_availability pvba
           ON pvba.product_variant_id = pv.id AND pvba.branch_id = $1
         ORDER BY pv.id ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let recipe_rows = sqlx::query_as::<_, CatalogRecipeRow>(
        "SELECT r.product_variant_id,
                r.quantity_required,
                r.unit AS recipe_unit,
                m.unit AS material_unit,
                COALESCE(bms.quantity, 0::NUMERIC) AS branch_qty
         FROM variant_stock_recipes r
         JOIN inventory_materials m ON m.id = r.material_id
         LEFT JOIN branch_material_stock bms
           ON bms.material_id = m.id AND bms.branch_id = $1",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut recipes_by_variant: HashMap<i64, Vec<&CatalogRecipeRow>> = HashMap::new();
    for r in &recipe_rows {
        recipes_by_variant
            .entry(r.product_variant_id)
            .or_default()
            .push(r);
    }

    let modifier_groups: Vec<ModifierGroupRow> =
        load_modifier_groups_conn(&mut conn, Some(branch_id), false)
            .await?
            .into_iter()
            .filter(|g| !g.options.is_empty())
            .collect();

    let mut products = Vec::with_capacity(product_rows.len());
    for p in product_rows {
        let p_cat_id = p.category_id;
        let modifier_group_ids: Vec<i64> = modifier_groups
            .iter()
            .filter(|g| {
                g.product_ids.contains(&p.id)
                    || p_cat_id.is_some_and(|cid| g.category_ids.contains(&cid))
            })
            .map(|g| g.id)
            .collect();
        let p_var_rows: Vec<&VariantRow> = variant_rows
            .iter()
            .filter(|v| v.product_id == p.id)
            .collect();
        let primary_stock: Option<(Decimal, String)> = p_var_rows
            .first()
            .and_then(|v| v.stock_qty.map(|q| (q, v.stock_unit.clone())));

        let variants: Vec<PosVariant> = p_var_rows
            .into_iter()
            .map(|v| {
                let var_recipes = recipes_by_variant.get(&v.id);
                let has_recipe = var_recipes.is_some_and(|list| !list.is_empty());

                let (effective_stock, effective_unit) = if p.shared_product_stock {
                    primary_stock
                        .clone()
                        .map(|(q, u)| (Some(q), u))
                        .unwrap_or((v.stock_qty, v.stock_unit.clone()))
                } else {
                    (v.stock_qty, v.stock_unit.clone())
                };

                let available_servings = if !config.inventory_enabled || !p.track_inventory {
                    None
                } else if let Some(recs) = var_recipes {
                    let mut min_srv: Option<Decimal> = None;
                    for r in recs {
                        let req_in_mat = convert_unit_quantity(
                            r.quantity_required,
                            &r.recipe_unit,
                            &r.material_unit,
                        )
                        .unwrap_or(r.quantity_required);
                        let srv = if req_in_mat > Decimal::ZERO {
                            let raw = r.branch_qty / req_in_mat;
                            if p.sell_by_weight {
                                raw.round_dp(3)
                            } else {
                                raw.floor()
                            }
                        } else {
                            Decimal::ZERO
                        };
                        min_srv = Some(match min_srv {
                            Some(prev) => prev.min(srv),
                            None => srv,
                        });
                    }
                    min_srv
                } else if let Some(stock_val) = effective_stock {
                    let ded_in_stock = convert_unit_quantity(
                        v.stock_deduction_qty,
                        &v.stock_deduction_unit,
                        &effective_unit,
                    )
                    .unwrap_or(v.stock_deduction_qty);
                    let srv = if ded_in_stock > Decimal::ZERO {
                        let raw = stock_val / ded_in_stock;
                        if p.sell_by_weight {
                            raw.round_dp(3)
                        } else {
                            raw.floor()
                        }
                    } else {
                        stock_val
                    };
                    Some(srv)
                } else {
                    None
                };

                PosVariant {
                    id: v.id,
                    product_id: v.product_id,
                    size: v.size.clone(),
                    price: v.price,
                    stock_qty: if config.inventory_enabled && p.track_inventory {
                        available_servings.or(effective_stock)
                    } else {
                        None
                    },
                    stock_unit: effective_unit,
                    stock_deduction_qty: v.stock_deduction_qty,
                    stock_deduction_unit: v.stock_deduction_unit.clone(),
                    has_recipe,
                    available_servings,
                    is_available: v.is_available && p.is_available,
                }
            })
            .collect();

        let base_price = variants
            .first()
            .map(|v| v.price)
            .or(p.price)
            .unwrap_or(Decimal::ZERO);

        products.push(PosProduct {
            id: p.id,
            name: p.name,
            description: p.description,
            category: p.category,
            category_id: p.category_id,
            base_price,
            use_variants: p.use_variants,
            requires_barista: p.requires_barista,
            stock_unit: p.stock_unit,
            sell_by_weight: p.sell_by_weight,
            track_inventory: p.track_inventory,
            shared_product_stock: p.shared_product_stock,
            is_available: p.is_available,
            modifier_group_ids,
            variants,
        });
    }

    let tables = sqlx::query_as::<_, PosTable>(
        "SELECT id, number, status, location, capacity
         FROM tables
         WHERE branch_id = $1
         ORDER BY number ASC",
    )
    .bind(branch_id)
    .fetch_all(&mut *conn)
    .await?;

    Ok(PosCatalog {
        branch_id,
        config,
        categories,
        products,
        tables,
        modifier_groups,
    })
}

#[derive(Debug, FromRow)]
struct ProductLookupRow {
    id: i64,
    name: String,
    category_id: Option<i64>,
    price: Option<Decimal>,
    requires_barista: bool,
    is_available: bool,
}

#[derive(Debug, FromRow)]
struct VariantLookupRow {
    id: i64,
    size: String,
    price: Decimal,
    is_available: bool,
}

#[derive(Debug, FromRow)]
struct AttachedModifierOptionRow {
    option_id: i64,
    group_id: i64,
    group_name: String,
    selection_mode: String,
    is_required: bool,
    max_selections: Option<i32>,
    option_name: String,
    price: Decimal,
    material_id: Option<i64>,
    deduct_quantity: Decimal,
    deduct_unit: String,
}

async fn resolve_item_modifiers_conn(
    tx: &mut PgConnection,
    branch_id: i64,
    product_id: i64,
    category_id: Option<i64>,
    requested_option_ids: &[i64],
) -> Result<(Vec<ResolvedModifierSelection>, Decimal), PosRepoError> {
    let available = sqlx::query_as::<_, AttachedModifierOptionRow>(
        "SELECT mo.id AS option_id,
                mg.id AS group_id,
                mg.name AS group_name,
                mg.selection_mode,
                mg.is_required,
                mg.max_selections,
                mo.name AS option_name,
                mo.price,
                mo.material_id,
                mo.deduct_quantity,
                mo.deduct_unit
         FROM modifier_groups mg
         INNER JOIN modifier_options mo ON mo.group_id = mg.id
         WHERE mg.is_active = TRUE
           AND mo.is_active = TRUE
           AND (mg.branch_id IS NULL OR mg.branch_id = $1)
           AND (
             EXISTS (SELECT 1 FROM product_modifier_groups pmg WHERE pmg.product_id = $2 AND pmg.modifier_group_id = mg.id)
             OR ($3::BIGINT IS NOT NULL AND EXISTS (SELECT 1 FROM category_modifier_groups cmg WHERE cmg.category_id = $3 AND cmg.modifier_group_id = mg.id))
           )
         ORDER BY mg.sort_order ASC, mg.id ASC, mo.sort_order ASC, mo.id ASC",
    )
    .bind(branch_id)
    .bind(product_id)
    .bind(category_id)
    .fetch_all(&mut *tx)
    .await?;

    let mut unique_req = Vec::new();
    let mut seen_req = HashSet::new();
    for &oid in requested_option_ids {
        if oid > 0 && seen_req.insert(oid) {
            unique_req.push(oid);
        }
    }

    if available.is_empty() && unique_req.is_empty() {
        return Ok((Vec::new(), Decimal::ZERO));
    }

    let opt_map: HashMap<i64, &AttachedModifierOptionRow> =
        available.iter().map(|r| (r.option_id, r)).collect();

    let mut selected_by_group: HashMap<i64, usize> = HashMap::new();
    let mut selected = Vec::with_capacity(unique_req.len());
    let mut total_mod_price = Decimal::ZERO;

    for oid in unique_req {
        let Some(row) = opt_map.get(&oid) else {
            return Err(PosRepoError::Validation(
                "أحد خيارات الإضافات غير متاح أو غير مرتبط بهذا الصنف".to_string(),
            ));
        };
        *selected_by_group.entry(row.group_id).or_insert(0) += 1;
        total_mod_price += row.price;
        selected.push(ResolvedModifierSelection {
            modifier_option_id: row.option_id,
            group_name: row.group_name.clone(),
            modifier_name: row.option_name.clone(),
            price: row.price,
            material_id: row.material_id,
            deduct_quantity: row.deduct_quantity,
            deduct_unit: row.deduct_unit.clone(),
        });
    }

    let mut checked_groups = HashSet::new();
    for row in &available {
        if !checked_groups.insert(row.group_id) {
            continue;
        }
        let count = selected_by_group.get(&row.group_id).copied().unwrap_or(0);
        if row.is_required && count == 0 {
            return Err(PosRepoError::Validation(format!(
                "يرجى اختيار إضافة مطلوبة من مجموعة '{}'",
                row.group_name
            )));
        }
        if row.selection_mode == "single" && count > 1 {
            return Err(PosRepoError::Validation(format!(
                "يُسمح باختيار عنصر واحد فقط من مجموعة '{}'",
                row.group_name
            )));
        }
        if let Some(max_sel) = row.max_selections {
            if count > max_sel as usize {
                return Err(PosRepoError::Validation(format!(
                    "الحد الأقصى لاختيارات '{}' هو {max_sel}",
                    row.group_name
                )));
            }
        }
    }

    Ok((selected, total_mod_price.round_dp(2)))
}

const MAX_ORDER_ITEMS: usize = 200;
const MAX_ITEM_QUANTITY: i64 = 10_000;
const MAX_AMOUNT_PAID: i64 = 10_000_000;

async fn resolve_order_items_conn(
    tx: &mut PgConnection,
    branch_id: i64,
    items: &[OrderItemInput],
) -> Result<(Vec<ResolvedLine>, Decimal), PosRepoError> {
    if items.is_empty() {
        return Err(PosRepoError::Validation(
            "يجب إضافة صنف واحد على الأقل إلى الطلب".to_string(),
        ));
    }
    if items.len() > MAX_ORDER_ITEMS {
        return Err(PosRepoError::Validation(
            "تجاوز الطلب الحد الأقصى لعدد الأصناف المسموح به في الطلب الواحد (200 صنف)".to_string(),
        ));
    }

    let mut resolved = Vec::with_capacity(items.len());
    let mut subtotal = Decimal::ZERO;

    for item in items {
        if item.quantity <= Decimal::ZERO {
            return Err(PosRepoError::Validation(
                "كمية كل صنف يجب أن تكون أكبر من صفر".to_string(),
            ));
        }
        if item.quantity > Decimal::from(MAX_ITEM_QUANTITY) {
            return Err(PosRepoError::Validation(
                "كمية الصنف تتجاوز الحد الأقصى المسموح به".to_string(),
            ));
        }

        let prod = sqlx::query_as::<_, ProductLookupRow>(
            "SELECT p.id, p.name, p.category_id, p.price,
                    COALESCE(p.requires_barista, TRUE) AS requires_barista,
                    (p.availability
                     AND COALESCE(pba.is_available, TRUE)
                     AND COALESCE(cba.is_available, TRUE)) AS is_available
             FROM products p
             LEFT JOIN product_branch_availability pba
               ON pba.product_id = p.id AND pba.branch_id = $2
             LEFT JOIN category_branch_availability cba
               ON cba.category_id = p.category_id AND cba.branch_id = $2
             WHERE p.id = $1
               AND (
                 NOT EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id)
                 OR EXISTS (SELECT 1 FROM product_branches pb WHERE pb.product_id = p.id AND pb.branch_id = $2)
               )
             LIMIT 1",
        )
        .bind(item.product_id)
        .bind(branch_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| PosRepoError::NotFound("الصنف غير موجود في هذا الفرع".to_string()))?;

        if !prod.is_available {
            return Err(PosRepoError::Validation(format!(
                "الصنف '{}' غير متاح حالياً في هذا الفرع",
                prod.name
            )));
        }

        let variant = if let Some(vid) = item.variant_id {
            let v = sqlx::query_as::<_, VariantLookupRow>(
                "SELECT pv.id, pv.size, pv.price, COALESCE(pvba.is_available, TRUE) AS is_available
                 FROM product_variants pv
                 LEFT JOIN product_variant_branch_availability pvba
                   ON pvba.product_variant_id = pv.id AND pvba.branch_id = $3
                 WHERE pv.id = $1 AND pv.product_id = $2
                 LIMIT 1",
            )
            .bind(vid)
            .bind(prod.id)
            .bind(branch_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| PosRepoError::NotFound("حجم الصنف غير موجود".to_string()))?;
            Some(v)
        } else {
            sqlx::query_as::<_, VariantLookupRow>(
                "SELECT pv.id, pv.size, pv.price, COALESCE(pvba.is_available, TRUE) AS is_available
                 FROM product_variants pv
                 LEFT JOIN product_variant_branch_availability pvba
                   ON pvba.product_variant_id = pv.id AND pvba.branch_id = $2
                 WHERE pv.product_id = $1
                 ORDER BY pv.id ASC
                 LIMIT 1",
            )
            .bind(prod.id)
            .bind(branch_id)
            .fetch_optional(&mut *tx)
            .await?
        };

        let (variant_id, unit_price, display_name) = match variant {
            Some(v) => {
                if !v.is_available {
                    return Err(PosRepoError::Validation(format!(
                        "الحجم '{}' للصنف '{}' غير متاح حالياً",
                        v.size, prod.name
                    )));
                }
                let name = if v.size == "قياسي" {
                    prod.name.clone()
                } else {
                    format!("{} ({})", prod.name, v.size)
                };
                (Some(v.id), v.price, name)
            }
            None => {
                let price = prod.price.ok_or_else(|| {
                    PosRepoError::Validation(format!("لا يوجد سعر محدد للصنف '{}'", prod.name))
                })?;
                (None, price, prod.name.clone())
            }
        };

        let (modifiers, mod_unit_price) = resolve_item_modifiers_conn(
            tx,
            branch_id,
            prod.id,
            prod.category_id,
            &item.modifier_option_ids,
        )
        .await?;

        let final_unit_price = (unit_price + mod_unit_price).round_dp(2);
        let line_total = (final_unit_price * item.quantity).round_dp(2);
        subtotal += line_total;

        resolved.push(ResolvedLine {
            product_id: prod.id,
            variant_id,
            display_name,
            unit_price: final_unit_price,
            quantity: item.quantity.round_dp(3),
            notes: item
                .notes
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            requires_barista: prod.requires_barista,
            modifiers,
        });
    }

    Ok((resolved, subtotal))
}

#[derive(Debug, FromRow)]
struct VariantStockRuleRow {
    product_id: i64,
    track_inventory: bool,
    shared_product_stock: bool,
    product_unit: String,
    stock_deduction_qty: Decimal,
    stock_deduction_unit: String,
}

#[derive(Debug, FromRow)]
struct RecipeDeductRow {
    material_id: i64,
    material_name: String,
    material_unit: String,
    quantity_required: Decimal,
    recipe_unit: String,
}

#[allow(clippy::too_many_arguments)]
async fn apply_variant_stock_delta_conn(
    tx: &mut PgConnection,
    branch_id: i64,
    user_id: i64,
    variant_id: i64,
    sold_qty_delta: Decimal,
    display_name: &str,
    history_note: &str,
    config: &PosConfig,
) -> Result<(), PosRepoError> {
    if !config.inventory_enabled || sold_qty_delta.is_zero() {
        return Ok(());
    }

    let rule = sqlx::query_as::<_, VariantStockRuleRow>(
        "SELECT pv.product_id,
                COALESCE(p.track_inventory, TRUE) AS track_inventory,
                COALESCE(p.shared_product_stock, FALSE) AS shared_product_stock,
                COALESCE(p.stock_unit, 'piece') AS product_unit,
                COALESCE(pv.stock_deduction_qty, 1::NUMERIC) AS stock_deduction_qty,
                COALESCE(NULLIF(pv.stock_deduction_unit, ''), p.stock_unit, 'piece') AS stock_deduction_unit
         FROM product_variants pv
         JOIN products p ON p.id = pv.product_id
         WHERE pv.id = $1
         LIMIT 1",
    )
    .bind(variant_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(rule) = rule else {
        return Ok(());
    };
    if !rule.track_inventory {
        return Ok(());
    }

    let recipes = sqlx::query_as::<_, RecipeDeductRow>(
        "SELECT r.material_id,
                m.name AS material_name,
                m.unit AS material_unit,
                r.quantity_required,
                r.unit AS recipe_unit
         FROM variant_stock_recipes r
         JOIN inventory_materials m ON m.id = r.material_id
         WHERE r.product_variant_id = $1
         ORDER BY r.material_id ASC",
    )
    .bind(variant_id)
    .fetch_all(&mut *tx)
    .await?;

    if !recipes.is_empty() {
        for rec in recipes {
            let total_recipe_qty = (rec.quantity_required * sold_qty_delta).round_dp(3);
            let needed =
                convert_unit_quantity(total_recipe_qty, &rec.recipe_unit, &rec.material_unit)
                    .map_err(PosRepoError::Validation)?;

            if needed.is_zero() {
                continue;
            }

            sqlx::query(
                "INSERT INTO branch_material_stock (material_id, branch_id, quantity)
                 VALUES ($1, $2, 0)
                 ON CONFLICT (branch_id, material_id) DO NOTHING",
            )
            .bind(rec.material_id)
            .bind(branch_id)
            .execute(&mut *tx)
            .await?;

            let (stock_id, old_qty): (i64, Decimal) = sqlx::query_as(
                "SELECT id, quantity
                 FROM branch_material_stock
                 WHERE branch_id = $1 AND material_id = $2
                 FOR UPDATE",
            )
            .bind(branch_id)
            .bind(rec.material_id)
            .fetch_one(&mut *tx)
            .await?;

            if needed > Decimal::ZERO && old_qty < needed && !config.allow_negative_stock {
                return Err(PosRepoError::InsufficientStock {
                    product_name: format!("{display_name} ({})", rec.material_name),
                    available: old_qty,
                    requested: needed,
                    unit: unit_label_ar(&rec.material_unit).to_string(),
                });
            }

            let new_qty = (old_qty - needed).round_dp(3);
            sqlx::query(
                "UPDATE branch_material_stock SET quantity = $1, last_updated = NOW() WHERE id = $2",
            )
            .bind(new_qty)
            .bind(stock_id)
            .execute(&mut *tx)
            .await?;

            let change_type = if needed > Decimal::ZERO {
                "order"
            } else {
                "add"
            };
            sqlx::query(
                "INSERT INTO material_stock_history
                 (material_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(rec.material_id)
            .bind(branch_id)
            .bind(user_id)
            .bind(-needed)
            .bind(old_qty)
            .bind(new_qty)
            .bind(&rec.material_unit)
            .bind(change_type)
            .bind(format!("{history_note} — {display_name}"))
            .execute(&mut *tx)
            .await?;
        }
        return Ok(());
    }

    let target_variant_id = if rule.shared_product_stock {
        sqlx::query_scalar::<_, i64>(
            "SELECT id FROM product_variants WHERE product_id = $1 ORDER BY id ASC LIMIT 1",
        )
        .bind(rule.product_id)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or(variant_id)
    } else {
        variant_id
    };

    let inv_row: Option<(i64, Decimal, String)> = sqlx::query_as(
        "SELECT id, quantity, COALESCE(NULLIF(unit, ''), $3)
         FROM inventory
         WHERE branch_id = $1 AND product_variant_id = $2
         FOR UPDATE",
    )
    .bind(branch_id)
    .bind(target_variant_id)
    .bind(&rule.product_unit)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some((inv_id, old_qty, inv_unit)) = inv_row {
        let norm_inv_unit = normalize_unit(&inv_unit);
        let raw_needed = (rule.stock_deduction_qty * sold_qty_delta).round_dp(3);
        let delta_used =
            convert_unit_quantity(raw_needed, &rule.stock_deduction_unit, norm_inv_unit)
                .map_err(PosRepoError::Validation)?;

        if delta_used > Decimal::ZERO && old_qty < delta_used && !config.allow_negative_stock {
            return Err(PosRepoError::InsufficientStock {
                product_name: display_name.to_string(),
                available: old_qty,
                requested: delta_used,
                unit: unit_label_ar(norm_inv_unit).to_string(),
            });
        }
        let new_qty = (old_qty - delta_used).round_dp(3);
        sqlx::query("UPDATE inventory SET quantity = $1, last_updated = NOW() WHERE id = $2")
            .bind(new_qty)
            .bind(inv_id)
            .execute(&mut *tx)
            .await?;

        let change_type = if delta_used > Decimal::ZERO {
            "order"
        } else {
            "add"
        };
        sqlx::query(
            "INSERT INTO inventory_history
             (inventory_id, product_variant_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(inv_id)
        .bind(target_variant_id)
        .bind(branch_id)
        .bind(user_id)
        .bind(-delta_used)
        .bind(old_qty)
        .bind(new_qty)
        .bind(norm_inv_unit)
        .bind(change_type)
        .bind(history_note)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct ModifierStockDeltaSpec<'a> {
    material_id: i64,
    modifier_name: &'a str,
    deduct_quantity: Decimal,
    deduct_unit: &'a str,
}

#[allow(clippy::too_many_arguments)]
async fn apply_modifier_stock_delta_conn(
    tx: &mut PgConnection,
    branch_id: i64,
    user_id: i64,
    specs: &[ModifierStockDeltaSpec<'_>],
    item_qty_delta: Decimal,
    display_name: &str,
    history_note: &str,
    config: &PosConfig,
) -> Result<(), PosRepoError> {
    if !config.inventory_enabled || item_qty_delta.is_zero() || specs.is_empty() {
        return Ok(());
    }

    let mut sorted_specs: Vec<&ModifierStockDeltaSpec<'_>> = specs.iter().collect();
    sorted_specs.sort_by_key(|s| s.material_id);

    for spec in sorted_specs {
        if spec.deduct_quantity <= Decimal::ZERO {
            continue;
        }
        let mat_meta: Option<(String, String)> =
            sqlx::query_as("SELECT name, unit FROM inventory_materials WHERE id = $1 LIMIT 1")
                .bind(spec.material_id)
                .fetch_optional(&mut *tx)
                .await?;

        let Some((mat_name, mat_unit)) = mat_meta else {
            continue;
        };

        let raw_qty = (spec.deduct_quantity * item_qty_delta).round_dp(3);
        let needed = convert_unit_quantity(raw_qty, spec.deduct_unit, &mat_unit)
            .map_err(PosRepoError::Validation)?;
        if needed.is_zero() {
            continue;
        }

        sqlx::query(
            "INSERT INTO branch_material_stock (material_id, branch_id, quantity)
             VALUES ($1, $2, 0)
             ON CONFLICT (branch_id, material_id) DO NOTHING",
        )
        .bind(spec.material_id)
        .bind(branch_id)
        .execute(&mut *tx)
        .await?;

        let (stock_id, old_qty): (i64, Decimal) = sqlx::query_as(
            "SELECT id, quantity
             FROM branch_material_stock
             WHERE branch_id = $1 AND material_id = $2
             FOR UPDATE",
        )
        .bind(branch_id)
        .bind(spec.material_id)
        .fetch_one(&mut *tx)
        .await?;

        if needed > Decimal::ZERO && old_qty < needed && !config.allow_negative_stock {
            return Err(PosRepoError::InsufficientStock {
                product_name: format!("{display_name} (+ {} / {mat_name})", spec.modifier_name),
                available: old_qty,
                requested: needed,
                unit: unit_label_ar(&mat_unit).to_string(),
            });
        }

        let new_qty = (old_qty - needed).round_dp(3);
        sqlx::query(
            "UPDATE branch_material_stock SET quantity = $1, last_updated = NOW() WHERE id = $2",
        )
        .bind(new_qty)
        .bind(stock_id)
        .execute(&mut *tx)
        .await?;

        let change_type = if needed > Decimal::ZERO {
            "order"
        } else {
            "add"
        };
        sqlx::query(
            "INSERT INTO material_stock_history
             (material_id, branch_id, user_id, change_amount, old_quantity, new_quantity, unit, type, notes)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(spec.material_id)
        .bind(branch_id)
        .bind(user_id)
        .bind(-needed)
        .bind(old_qty)
        .bind(new_qty)
        .bind(&mat_unit)
        .bind(change_type)
        .bind(format!("{history_note} — {display_name} (+ {})", spec.modifier_name))
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

async fn apply_saved_item_modifiers_stock_conn(
    tx: &mut PgConnection,
    branch_id: i64,
    user_id: i64,
    order_item_id: i64,
    qty_delta: Decimal,
    history_note: &str,
    config: &PosConfig,
) -> Result<(), PosRepoError> {
    if !config.inventory_enabled || qty_delta.is_zero() {
        return Ok(());
    }
    let rows: Vec<(Option<i64>, String, Decimal, String)> = sqlx::query_as(
        "SELECT material_id, modifier_name, deduct_quantity, deduct_unit
         FROM order_item_modifiers
         WHERE order_item_id = $1 AND material_id IS NOT NULL AND deduct_quantity > 0",
    )
    .bind(order_item_id)
    .fetch_all(&mut *tx)
    .await?;

    if rows.is_empty() {
        return Ok(());
    }
    let specs: Vec<ModifierStockDeltaSpec<'_>> = rows
        .iter()
        .filter_map(|(mid_opt, name, dq, du)| {
            mid_opt.map(|mid| ModifierStockDeltaSpec {
                material_id: mid,
                modifier_name: name.as_str(),
                deduct_quantity: *dq,
                deduct_unit: du.as_str(),
            })
        })
        .collect();

    apply_modifier_stock_delta_conn(
        tx,
        branch_id,
        user_id,
        &specs,
        qty_delta,
        "إضافة",
        history_note,
        config,
    )
    .await
}

async fn insert_order_item_with_modifiers_conn(
    tx: &mut PgConnection,
    order_id: i64,
    line: &ResolvedLine,
    status: &str,
) -> Result<i64, PosRepoError> {
    let order_item_id: i64 = sqlx::query_scalar(
        "INSERT INTO order_items
         (order_id, product_id, product_variant_id, quantity, price, notes, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id",
    )
    .bind(order_id)
    .bind(line.product_id)
    .bind(line.variant_id)
    .bind(line.quantity)
    .bind(line.unit_price)
    .bind(line.notes.as_deref())
    .bind(status)
    .fetch_one(&mut *tx)
    .await?;

    for m in &line.modifiers {
        sqlx::query(
            "INSERT INTO order_item_modifiers
             (order_item_id, modifier_option_id, group_name, modifier_name, price, material_id, deduct_quantity, deduct_unit)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(order_item_id)
        .bind(m.modifier_option_id)
        .bind(&m.group_name)
        .bind(&m.modifier_name)
        .bind(m.price)
        .bind(m.material_id)
        .bind(m.deduct_quantity)
        .bind(&m.deduct_unit)
        .execute(&mut *tx)
        .await?;
    }

    Ok(order_item_id)
}

fn format_resolved_modifiers_text(mods: &[ResolvedModifierSelection]) -> Option<String> {
    if mods.is_empty() {
        return None;
    }
    let lines: Vec<String> = mods
        .iter()
        .map(|m| {
            if m.price > Decimal::ZERO {
                format!("{} (+{:.2})", m.modifier_name, m.price)
            } else {
                m.modifier_name.clone()
            }
        })
        .collect();
    Some(lines.join("\n"))
}

fn format_detail_modifiers_text(mods: &[OrderItemModifierDetail]) -> Option<String> {
    if mods.is_empty() {
        return None;
    }
    let lines: Vec<String> = mods
        .iter()
        .map(|m| {
            if m.price > Decimal::ZERO {
                format!("{} (+{:.2})", m.modifier_name, m.price)
            } else {
                m.modifier_name.clone()
            }
        })
        .collect();
    Some(lines.join("\n"))
}

async fn resolve_and_deduct_items(
    tx: &mut PgConnection,
    branch_id: i64,
    user_id: i64,
    items: &[OrderItemInput],
    config: &PosConfig,
) -> Result<(Vec<ResolvedLine>, Decimal), PosRepoError> {
    let (resolved, subtotal) = resolve_order_items_conn(tx, branch_id, items).await?;
    // Lock inventory/material rows in canonical order to prevent AB/BA deadlocks.
    let mut lock_order: Vec<usize> = (0..resolved.len()).collect();
    lock_order.sort_by_key(|&idx| {
        (
            resolved[idx].variant_id.unwrap_or(i64::MAX),
            resolved[idx].product_id,
        )
    });
    for idx in lock_order {
        let line = &resolved[idx];
        if let Some(vid) = line.variant_id {
            apply_variant_stock_delta_conn(
                tx,
                branch_id,
                user_id,
                vid,
                line.quantity,
                &line.display_name,
                "خصم تلقائي عند الطلب",
                config,
            )
            .await?;
        }
        let mod_specs: Vec<ModifierStockDeltaSpec<'_>> = line
            .modifiers
            .iter()
            .filter_map(|m| {
                m.material_id.map(|mid| ModifierStockDeltaSpec {
                    material_id: mid,
                    modifier_name: m.modifier_name.as_str(),
                    deduct_quantity: m.deduct_quantity,
                    deduct_unit: m.deduct_unit.as_str(),
                })
            })
            .collect();
        apply_modifier_stock_delta_conn(
            tx,
            branch_id,
            user_id,
            &mod_specs,
            line.quantity,
            &line.display_name,
            "خصم إضافة تلقائي عند الطلب",
            config,
        )
        .await?;
    }
    Ok((resolved, subtotal))
}

async fn validate_branch_table(
    tx: &mut PgConnection,
    branch_id: i64,
    order_type: OrderType,
    table_id: Option<i64>,
) -> Result<Option<i64>, PosRepoError> {
    if order_type != OrderType::DineIn {
        return Ok(None);
    }

    let Some(tid) = table_id else {
        return Ok(None);
    };

    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM tables WHERE id = $1 AND branch_id = $2 FOR UPDATE")
            .bind(tid)
            .bind(branch_id)
            .fetch_optional(&mut *tx)
            .await?;

    let Some(tbl_status) = status else {
        return Err(PosRepoError::NotFound(
            "الطاولة المحددة غير موجودة في هذا الفرع".to_string(),
        ));
    };

    if tbl_status == "reserved" {
        return Err(PosRepoError::Conflict(
            "هذه الطاولة محجوزة حالياً ولا يمكن إضافة طلب عليها إلا بعد تسجيل حضور العميل الحاجز"
                .to_string(),
        ));
    }

    Ok(Some(tid))
}

async fn next_daily_order_number(
    tx: &mut PgConnection,
    branch_id: i64,
    active_shift_id: Option<i64>,
    reset_on_shift: bool,
) -> Result<i32, PosRepoError> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(branch_id)
        .execute(&mut *tx)
        .await?;

    if reset_on_shift {
        let open_since: Option<DateTime<Utc>> = if let Some(sid) = active_shift_id {
            sqlx::query_scalar("SELECT opened_at FROM cashier_shifts WHERE id = $1 LIMIT 1")
                .bind(sid)
                .fetch_optional(&mut *tx)
                .await?
        } else {
            sqlx::query_scalar(
                "SELECT opened_at FROM cashier_shifts
                 WHERE branch_id = $1 AND status = 'open'
                 ORDER BY opened_at DESC LIMIT 1",
            )
            .bind(branch_id)
            .fetch_optional(&mut *tx)
            .await?
        };

        let reset_since = match open_since {
            Some(ts) => Some(ts),
            None => {
                sqlx::query_scalar::<_, DateTime<Utc>>(
                    "SELECT closed_at FROM cashier_shifts
                     WHERE branch_id = $1 AND status = 'closed' AND closed_at IS NOT NULL
                     ORDER BY closed_at DESC LIMIT 1",
                )
                .bind(branch_id)
                .fetch_optional(&mut *tx)
                .await?
            }
        };

        if let Some(since_ts) = reset_since {
            let next_num: i32 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(daily_order_number), 0) + 1
                 FROM orders
                 WHERE branch_id = $1 AND created_at >= $2",
            )
            .bind(branch_id)
            .bind(since_ts)
            .fetch_one(&mut *tx)
            .await?;
            return Ok(next_num);
        }
    }

    let next_num: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(daily_order_number), 0) + 1
         FROM orders
         WHERE branch_id = $1 AND order_date = CURRENT_DATE",
    )
    .bind(branch_id)
    .fetch_one(&mut *tx)
    .await?;

    Ok(next_num)
}

async fn refresh_table_status_if_free(
    tx: &mut PgConnection,
    table_id: i64,
    exclude_order_id: i64,
) -> Result<(), PosRepoError> {
    let active_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM orders
         WHERE table_id = $1
           AND id <> $2
           AND deleted_at IS NULL
           AND status IN ('pending', 'preparing', 'ready', 'delivered')",
    )
    .bind(table_id)
    .bind(exclude_order_id)
    .fetch_one(&mut *tx)
    .await?;

    if active_count == 0 {
        sqlx::query("UPDATE tables SET status = 'available' WHERE id = $1 AND status = 'occupied'")
            .bind(table_id)
            .execute(&mut *tx)
            .await?;
    }

    Ok(())
}

pub(crate) async fn load_order_detail_conn(
    conn: &mut PgConnection,
    order_id: i64,
) -> Result<OrderDetail, PosRepoError> {
    let header = sqlx::query_as::<_, OrderHeaderRow>(
        "SELECT o.id, o.daily_order_number, o.branch_id, o.table_id, t.number AS table_number,
                o.waiter_id, o.cashier_id, o.status, COALESCE(o.payment_status, 'unpaid') AS payment_status,
                o.order_type, o.amount, o.notes,
                o.customer_name, o.customer_phone, o.customer_address,
                o.driver_name, COALESCE(o.requires_barista, TRUE) AS requires_barista,
                o.barista_dismissed_at, o.created_at,
                inv.id AS invoice_id
         FROM orders o
         LEFT JOIN tables t ON t.id = o.table_id
         LEFT JOIN invoices inv ON inv.order_id = o.id AND inv.deleted_at IS NULL
         WHERE o.id = $1 AND o.deleted_at IS NULL
         LIMIT 1",
    )
    .bind(order_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود".to_string()))?;

    let mut items = sqlx::query_as::<_, OrderItemDetail>(
        "SELECT oi.id, oi.order_id, oi.product_id, p.name AS product_name,
                oi.product_variant_id, pv.size AS variant_size,
                oi.quantity, oi.price, oi.notes, oi.status
         FROM order_items oi
         INNER JOIN products p ON p.id = oi.product_id
         LEFT JOIN product_variants pv ON pv.id = oi.product_variant_id
         WHERE oi.order_id = $1
         ORDER BY oi.id ASC",
    )
    .bind(order_id)
    .fetch_all(&mut *conn)
    .await?;

    let item_ids: Vec<i64> = items.iter().map(|it| it.id).collect();
    let mut mod_map = load_modifiers_for_order_items_conn(conn, &item_ids).await?;
    for it in &mut items {
        it.modifiers = mod_map.remove(&it.id).unwrap_or_default();
    }

    Ok(OrderDetail {
        order: header,
        items,
    })
}

async fn load_invoice_receipt_conn(
    conn: &mut PgConnection,
    branch_id: i64,
    invoice_id: i64,
) -> Result<InvoiceReceipt, PosRepoError> {
    let summary = sqlx::query_as::<_, InvoiceSummary>(
        "SELECT i.id, i.branch_id, i.order_id, o.daily_order_number,
                i.cashier_id, u.name AS cashier_name,
                i.amount, i.discount, i.tax_rate, i.tax_amount, i.final_amount,
                i.amount_paid, i.change_amount,
                i.payment_method, i.service_charge, i.service_charge_type, i.service_charge_rate,
                i.status, i.discount_reason, i.notes, i.amount_paid, i.change_amount, i.created_at
         FROM invoices i
         INNER JOIN users u ON u.id = i.cashier_id
         LEFT JOIN orders o ON o.id = i.order_id
         WHERE i.id = $1 AND i.branch_id = $2 AND i.deleted_at IS NULL
         LIMIT 1",
    )
    .bind(invoice_id)
    .bind(branch_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الفاتورة غير موجودة في هذا الفرع".to_string()))?;

    let items = sqlx::query_as::<_, InvoiceItemRow>(
        "SELECT id, invoice_id, product_name, quantity, price, total, modifiers_text
         FROM invoice_items
         WHERE invoice_id = $1
         ORDER BY id ASC",
    )
    .bind(invoice_id)
    .fetch_all(&mut *conn)
    .await?;

    let config = load_pos_config_for_branch_conn(&mut *conn, Some(branch_id)).await?;
    let (branch_name, branch_address, branch_phone): (String, String, Option<String>) =
        sqlx::query_as("SELECT name, address, phone FROM branches WHERE id = $1")
            .bind(branch_id)
            .fetch_one(&mut *conn)
            .await?;

    type OrderReceiptMeta = (
        String,
        Option<i32>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );

    let order_meta: Option<OrderReceiptMeta> = if let Some(oid) = summary.order_id {
        sqlx::query_as(
            "SELECT o.order_type, t.number, w.name, o.customer_name, o.customer_phone,
                    o.customer_address, o.driver_name
             FROM orders o
             LEFT JOIN tables t ON t.id = o.table_id
             LEFT JOIN users w ON w.id = o.waiter_id
             WHERE o.id = $1
             LIMIT 1",
        )
        .bind(oid)
        .fetch_optional(&mut *conn)
        .await?
    } else {
        None
    };

    let (
        order_type,
        table_number,
        waiter_name,
        customer_name,
        customer_phone,
        customer_address,
        driver_name,
    ) = match order_meta {
        Some((ot, tbl, wname, cname, cphone, caddr, dname)) => {
            (Some(ot), tbl, wname, cname, cphone, caddr, dname)
        }
        None => (None, None, None, None, None, None, None),
    };

    let qr_payload = if config.qr_code_url.trim().is_empty() {
        "https://injezly.com/".to_string()
    } else {
        config.qr_code_url.clone()
    };
    let qr_code_svg = render_qr_svg(&qr_payload);

    Ok(InvoiceReceipt {
        invoice: summary,
        items,
        cafe_name: config.cafe_name,
        receipt_footer: config.receipt_footer,
        cafe_logo: config.cafe_logo,
        logo_size: config.logo_size,
        qr_code_url: config.qr_code_url,
        qr_code_svg,
        currency_code: config.currency_code,
        currency_symbol: config.currency_symbol,
        branch_name,
        branch_address,
        branch_phone,
        order_type,
        table_number,
        waiter_name,
        customer_name,
        customer_phone,
        customer_address,
        driver_name,
        time_format: config.time_format,
    })
}

pub async fn create_pos_order(
    pool: &PgPool,
    input: CreateOrderInput,
) -> Result<OrderDetail, PosRepoError> {
    let mut tx = pool.begin().await?;

    let config = load_pos_config_for_branch_conn(&mut tx, Some(input.branch_id)).await?;
    let active_shift_id = find_open_shift_id_conn(&mut tx, input.branch_id, input.user_id).await?;
    if input.require_cashier_open_shift
        && config.require_open_shift_for_sales
        && active_shift_id.is_none()
    {
        return Err(PosRepoError::Conflict(
            "لا يمكن إتمام البيع قبل فتح وردية جديدة. يرجى فتح وردية أولاً من شاشة الوردية."
                .to_string(),
        ));
    }

    let table_id =
        validate_branch_table(&mut tx, input.branch_id, input.order_type, input.table_id).await?;
    let (lines, subtotal) = resolve_and_deduct_items(
        &mut tx,
        input.branch_id,
        input.user_id,
        &input.items,
        &config,
    )
    .await?;
    let daily_num = next_daily_order_number(
        &mut tx,
        input.branch_id,
        active_shift_id,
        config.reset_order_counter_on_shift,
    )
    .await?;
    let order_requires_barista = lines.iter().any(|l| l.requires_barista);
    let screen_active = config.barista_workflow_mode != "ticket_only";
    let dismissed_now = if order_requires_barista && screen_active {
        None
    } else {
        Some(Utc::now())
    };
    let clean_driver = input
        .driver_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let order_id: i64 = sqlx::query_scalar(
        "INSERT INTO orders
         (daily_order_number, order_date, table_id, waiter_id, cashier_id, branch_id, status, payment_status, requires_barista, barista_dismissed_at, amount, notes, order_type, customer_name, customer_phone, customer_address, driver_name, shift_id)
         VALUES ($1, CURRENT_DATE, $2, $3, $3, $4, 'pending', 'unpaid', $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
         RETURNING id",
    )
    .bind(daily_num)
    .bind(table_id)
    .bind(input.user_id)
    .bind(input.branch_id)
    .bind(order_requires_barista)
    .bind(dismissed_now)
    .bind(subtotal)
    .bind(input.notes.as_deref())
    .bind(input.order_type.as_str())
    .bind(input.customer_name.as_deref())
    .bind(input.customer_phone.as_deref())
    .bind(input.customer_address.as_deref())
    .bind(clean_driver.as_deref())
    .bind(active_shift_id)
    .fetch_one(&mut *tx)
    .await?;

    if input.order_type == OrderType::Delivery {
        remember_driver_name_conn(&mut tx, input.branch_id, clean_driver.as_deref()).await?;
    }

    for line in &lines {
        insert_order_item_with_modifiers_conn(&mut tx, order_id, line, "pending").await?;
    }

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, NULL, 'pending', 'تم إنشاء طلب جديد من الكاشير')",
    )
    .bind(order_id)
    .bind(input.user_id)
    .execute(&mut *tx)
    .await?;

    if let Some(tid) = table_id {
        sqlx::query("UPDATE tables SET status = 'occupied' WHERE id = $1")
            .bind(tid)
            .execute(&mut *tx)
            .await?;
    }

    let detail = load_order_detail_conn(&mut tx, order_id).await?;
    tx.commit().await?;
    Ok(detail)
}

pub async fn get_branch_order_detail(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
) -> Result<OrderDetail, PosRepoError> {
    let mut conn = pool.acquire().await?;
    let detail = load_order_detail_conn(&mut conn, order_id).await?;
    if detail.order.branch_id != branch_id {
        return Err(PosRepoError::NotFound(
            "الطلب غير موجود في هذا الفرع".to_string(),
        ));
    }
    Ok(detail)
}

pub async fn add_items_to_order(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    user_id: i64,
    items: &[OrderItemInput],
    notes: Option<&str>,
) -> Result<OrderDetail, PosRepoError> {
    let mut tx = pool.begin().await?;

    let locked = sqlx::query_as::<_, LockedOrderRow>(
        "SELECT id, table_id, status, COALESCE(payment_status, 'unpaid') AS payment_status, amount
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود في هذا الفرع".to_string()))?;

    if locked.status == OrderStatus::Completed.as_str()
        || locked.status == OrderStatus::Cancelled.as_str()
    {
        return Err(PosRepoError::InvalidTransition(
            "لا يمكن تعديل أصناف طلب مكتمل أو ملغي".to_string(),
        ));
    }

    let config = load_pos_config_for_branch_conn(&mut tx, Some(branch_id)).await?;
    let (lines, _added_subtotal) =
        resolve_and_deduct_items(&mut tx, branch_id, user_id, items, &config).await?;

    for line in &lines {
        insert_order_item_with_modifiers_conn(&mut tx, locked.id, line, "pending").await?;
    }

    let added_requires_barista = lines.iter().any(|l| l.requires_barista);
    let extra_note = notes.map(str::trim).filter(|s| !s.is_empty());
    let had_done_or_dismissed: bool = sqlx::query_scalar(
        "SELECT (barista_dismissed_at IS NOT NULL)
                OR EXISTS(
                    SELECT 1 FROM order_items
                    WHERE order_id = $1 AND status IN ('ready', 'delivered', 'completed')
                )
         FROM orders WHERE id = $1",
    )
    .bind(locked.id)
    .fetch_one(&mut *tx)
    .await?;
    let next_status =
        if added_requires_barista && matches!(locked.status.as_str(), "ready" | "delivered") {
            OrderStatus::Pending.as_str()
        } else {
            locked.status.as_str()
        };
    let next_attention = added_requires_barista && had_done_or_dismissed;
    sqlx::query(
        "UPDATE orders
         SET amount = COALESCE((SELECT SUM(price * quantity) FROM order_items WHERE order_id = $1), 0),
             status = $4,
             requires_barista = (COALESCE(requires_barista, FALSE) OR $3),
             needs_kitchen_attention = (COALESCE(needs_kitchen_attention, FALSE) OR $5),
             barista_dismissed_at = CASE WHEN $3 THEN NULL ELSE barista_dismissed_at END,
             notes = CASE
                 WHEN $2::TEXT IS NULL THEN notes
                 WHEN notes IS NULL OR BTRIM(notes) = '' THEN $2
                 ELSE notes || E'\n' || $2
             END,
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(locked.id)
    .bind(extra_note)
    .bind(added_requires_barista)
    .bind(next_status)
    .bind(next_attention)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, $3, $3, $4)",
    )
    .bind(locked.id)
    .bind(user_id)
    .bind(&locked.status)
    .bind(format!("إضافة {} صنف/أصناف للطلب", lines.len()))
    .execute(&mut *tx)
    .await?;

    let detail = load_order_detail_conn(&mut tx, locked.id).await?;
    tx.commit().await?;
    Ok(detail)
}

#[derive(Debug, FromRow)]
struct EditOrderLockedRow {
    id: i64,
    table_id: Option<i64>,
    status: String,
    payment_status: String,
    order_type: String,
    barista_dismissed_at: Option<DateTime<Utc>>,
    needs_kitchen_attention: bool,
    customer_name: Option<String>,
    customer_phone: Option<String>,
    customer_address: Option<String>,
    driver_name: Option<String>,
    completed_at: Option<DateTime<Utc>>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct OldOrderItemRow {
    id: i64,
    product_id: i64,
    product_variant_id: Option<i64>,
    quantity: Decimal,
    notes: Option<String>,
    status: String,
}

#[derive(Debug, FromRow)]
struct LinkedInvoiceRow {
    id: i64,
    discount: Decimal,
    tax_rate: Decimal,
    service_charge_type: String,
    service_charge_rate: Decimal,
    amount_paid: Option<Decimal>,
}

type OrderLineSig = (i64, Option<i64>, String, Vec<i64>);

pub async fn edit_existing_order(
    pool: &PgPool,
    input: EditOrderInput,
) -> Result<(OrderDetail, Option<i64>, bool), PosRepoError> {
    let mut tx = pool.begin().await?;

    let locked = sqlx::query_as::<_, EditOrderLockedRow>(
        "SELECT id, table_id, status, COALESCE(payment_status, 'unpaid') AS payment_status,
                order_type, barista_dismissed_at,
                COALESCE(needs_kitchen_attention, FALSE) AS needs_kitchen_attention,
                customer_name, customer_phone, customer_address, driver_name,
                completed_at, updated_at
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(input.order_id)
    .bind(input.branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود في هذا الفرع".to_string()))?;

    if locked.status == OrderStatus::Cancelled.as_str() {
        return Err(PosRepoError::InvalidTransition(
            "لا يمكن تعديل طلب ملغي".to_string(),
        ));
    }

    if locked.status == OrderStatus::Completed.as_str() {
        if !input.allow_completed_edit {
            return Err(PosRepoError::Forbidden(
                "تعديل الطلب المكتمل يتطلب اعتماد مدير الفرع أو المالك".to_string(),
            ));
        }
        let ref_ts = locked.completed_at.unwrap_or(locked.updated_at);
        if (Utc::now() - ref_ts).num_minutes() > 30 {
            return Err(PosRepoError::Conflict(
                "انتهت مهلة تعديل الطلب المكتمل (الحد الأقصى 30 دقيقة بعد الإغلاق)".to_string(),
            ));
        }
    }

    let config = load_pos_config_for_branch_conn(&mut tx, Some(input.branch_id)).await?;
    let screen_active = config.barista_workflow_mode != "ticket_only";
    let (resolved, subtotal) =
        resolve_order_items_conn(&mut tx, input.branch_id, &input.items).await?;

    let old_rows = sqlx::query_as::<_, OldOrderItemRow>(
        "SELECT id, product_id, product_variant_id, quantity, notes, status
         FROM order_items
         WHERE order_id = $1",
    )
    .bind(locked.id)
    .fetch_all(&mut *tx)
    .await?;

    let old_item_ids: Vec<i64> = old_rows.iter().map(|r| r.id).collect();
    let old_mod_rows: Vec<(i64, Option<i64>)> = if old_item_ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT order_item_id, modifier_option_id
             FROM order_item_modifiers
             WHERE order_item_id = ANY($1)",
        )
        .bind(&old_item_ids)
        .fetch_all(&mut *tx)
        .await?
    };
    let mut old_mods_by_item: HashMap<i64, Vec<i64>> = HashMap::new();
    for (item_id, opt_id) in old_mod_rows {
        if let Some(oid) = opt_id {
            old_mods_by_item.entry(item_id).or_default().push(oid);
        }
    }
    for vec in old_mods_by_item.values_mut() {
        vec.sort_unstable();
    }

    let mut prepared_qty_by_sig: HashMap<OrderLineSig, Decimal> = HashMap::new();
    let mut had_prepared_items = locked.barista_dismissed_at.is_some();
    for old_it in &old_rows {
        if matches!(old_it.status.as_str(), "ready" | "delivered" | "completed") {
            had_prepared_items = true;
            let mod_ids = old_mods_by_item
                .get(&old_it.id)
                .cloned()
                .unwrap_or_default();
            let note_key = old_it.notes.as_deref().unwrap_or("").trim().to_string();
            let sig: OrderLineSig = (
                old_it.product_id,
                old_it.product_variant_id,
                note_key,
                mod_ids,
            );
            *prepared_qty_by_sig.entry(sig).or_insert(Decimal::ZERO) += old_it.quantity;
        }
    }

    let mut old_by_var: BTreeMap<i64, Decimal> = BTreeMap::new();
    let note_hist = format!("تعديل أصناف الطلب #{}", locked.id);
    for old_it in &old_rows {
        apply_saved_item_modifiers_stock_conn(
            &mut tx,
            input.branch_id,
            input.user_id,
            old_it.id,
            -old_it.quantity,
            &note_hist,
            &config,
        )
        .await?;
        if let Some(vid) = old_it.product_variant_id {
            *old_by_var.entry(vid).or_insert(Decimal::ZERO) += old_it.quantity;
        }
    }

    let mut new_by_var: BTreeMap<i64, (Decimal, String)> = BTreeMap::new();
    for line in &resolved {
        if let Some(vid) = line.variant_id {
            let entry = new_by_var
                .entry(vid)
                .or_insert_with(|| (Decimal::ZERO, line.display_name.clone()));
            entry.0 += line.quantity;
        }
        let mod_specs: Vec<ModifierStockDeltaSpec<'_>> = line
            .modifiers
            .iter()
            .filter_map(|m| {
                m.material_id.map(|mid| ModifierStockDeltaSpec {
                    material_id: mid,
                    modifier_name: m.modifier_name.as_str(),
                    deduct_quantity: m.deduct_quantity,
                    deduct_unit: m.deduct_unit.as_str(),
                })
            })
            .collect();
        apply_modifier_stock_delta_conn(
            &mut tx,
            input.branch_id,
            input.user_id,
            &mod_specs,
            line.quantity,
            &line.display_name,
            &note_hist,
            &config,
        )
        .await?;
    }

    let mut all_vars: Vec<i64> = old_by_var.keys().copied().collect();
    for vid in new_by_var.keys() {
        if !old_by_var.contains_key(vid) {
            all_vars.push(*vid);
        }
    }
    for vid in all_vars {
        let old_q = old_by_var.get(&vid).copied().unwrap_or(Decimal::ZERO);
        let (new_q, dname) = new_by_var
            .get(&vid)
            .map(|(q, n)| (*q, n.as_str()))
            .unwrap_or((Decimal::ZERO, "صنف"));
        apply_variant_stock_delta_conn(
            &mut tx,
            input.branch_id,
            input.user_id,
            vid,
            (new_q - old_q).round_dp(3),
            dname,
            &note_hist,
            &config,
        )
        .await?;
    }

    let mut next_table_id = locked.table_id;
    let mut prev_table_to_notify = None;
    if locked.order_type == OrderType::DineIn.as_str() && input.table_id != locked.table_id {
        next_table_id =
            validate_branch_table(&mut tx, input.branch_id, OrderType::DineIn, input.table_id)
                .await?;
        if let Some(old_tid) = locked.table_id {
            refresh_table_status_if_free(&mut tx, old_tid, locked.id).await?;
            prev_table_to_notify = Some(old_tid);
        }
        if let Some(new_tid) = next_table_id {
            sqlx::query("UPDATE tables SET status = 'occupied' WHERE id = $1")
                .bind(new_tid)
                .execute(&mut *tx)
                .await?;
        }
    }

    sqlx::query("DELETE FROM order_items WHERE order_id = $1")
        .bind(locked.id)
        .execute(&mut *tx)
        .await?;

    let mut has_new_barista_work = false;
    for line in &resolved {
        let mut mod_ids: Vec<i64> = line
            .modifiers
            .iter()
            .map(|m| m.modifier_option_id)
            .collect();
        mod_ids.sort_unstable();
        let note_key = line.notes.as_deref().unwrap_or("").trim().to_string();
        let sig: OrderLineSig = (line.product_id, line.variant_id, note_key, mod_ids);

        if had_prepared_items {
            let avail_prepared = prepared_qty_by_sig
                .get(&sig)
                .copied()
                .unwrap_or(Decimal::ZERO);
            if avail_prepared >= line.quantity {
                if let Some(entry) = prepared_qty_by_sig.get_mut(&sig) {
                    *entry -= line.quantity;
                }
                insert_order_item_with_modifiers_conn(&mut tx, locked.id, line, "ready").await?;
            } else if avail_prepared > Decimal::ZERO {
                if let Some(entry) = prepared_qty_by_sig.get_mut(&sig) {
                    *entry = Decimal::ZERO;
                }
                let mut done_part = line.clone();
                done_part.quantity = avail_prepared;
                insert_order_item_with_modifiers_conn(&mut tx, locked.id, &done_part, "ready")
                    .await?;

                let mut new_part = line.clone();
                new_part.quantity = (line.quantity - avail_prepared).round_dp(3);
                let new_status = if line.requires_barista {
                    has_new_barista_work = true;
                    "pending"
                } else {
                    "ready"
                };
                insert_order_item_with_modifiers_conn(&mut tx, locked.id, &new_part, new_status)
                    .await?;
            } else {
                let new_status = if line.requires_barista {
                    has_new_barista_work = true;
                    "pending"
                } else {
                    "ready"
                };
                insert_order_item_with_modifiers_conn(&mut tx, locked.id, line, new_status).await?;
            }
        } else {
            let status_str = if !line.requires_barista {
                "ready"
            } else if locked.status == OrderStatus::Delivered.as_str() {
                has_new_barista_work = true;
                "pending"
            } else {
                has_new_barista_work = true;
                locked.status.as_str()
            };
            insert_order_item_with_modifiers_conn(&mut tx, locked.id, line, status_str).await?;
        }
    }

    let edited_requires_barista = resolved.iter().any(|l| l.requires_barista);
    let was_completed = locked.status == OrderStatus::Completed.as_str();
    let reopen_completed_for_kds =
        was_completed && screen_active && has_new_barista_work && locked.order_type == "takeaway";
    let next_needs_attention = if !edited_requires_barista {
        false
    } else if (had_prepared_items || was_completed || !screen_active) && has_new_barista_work {
        true
    } else {
        locked.needs_kitchen_attention
    };
    let edited_dismissed_now = if !edited_requires_barista || !screen_active {
        Some(Utc::now())
    } else if has_new_barista_work && (!was_completed || reopen_completed_for_kds) {
        None
    } else {
        locked.barista_dismissed_at
    };
    let clean_notes = input
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let resolve_opt_str = |incoming: Option<String>, existing: Option<String>| -> Option<String> {
        match incoming {
            Some(val) => {
                let t = val.trim();
                if t.is_empty() {
                    None
                } else {
                    Some(t.to_string())
                }
            }
            None => existing,
        }
    };
    let next_customer_name = resolve_opt_str(input.customer_name, locked.customer_name);
    let next_customer_phone = resolve_opt_str(input.customer_phone, locked.customer_phone);
    let next_customer_address = resolve_opt_str(input.customer_address, locked.customer_address);
    let next_driver_name = resolve_opt_str(input.driver_name, locked.driver_name);
    let next_order_status = if reopen_completed_for_kds
        || (screen_active
            && has_new_barista_work
            && matches!(locked.status.as_str(), "ready" | "delivered"))
    {
        OrderStatus::Pending.as_str().to_string()
    } else {
        locked.status.clone()
    };
    let next_completed_at = if reopen_completed_for_kds {
        None
    } else {
        locked.completed_at
    };

    sqlx::query(
        "UPDATE orders
         SET amount = $1,
             table_id = $2,
             notes = $3,
             status = $5,
             requires_barista = $6,
             barista_dismissed_at = $7,
             needs_kitchen_attention = $12,
             customer_name = $8,
             customer_phone = $9,
             customer_address = $10,
             driver_name = $11,
             completed_at = $13,
             updated_at = NOW()
         WHERE id = $4",
    )
    .bind(subtotal)
    .bind(next_table_id)
    .bind(clean_notes)
    .bind(locked.id)
    .bind(&next_order_status)
    .bind(edited_requires_barista)
    .bind(edited_dismissed_now)
    .bind(next_customer_name.as_deref())
    .bind(next_customer_phone.as_deref())
    .bind(next_customer_address.as_deref())
    .bind(next_driver_name.as_deref())
    .bind(next_needs_attention)
    .bind(next_completed_at)
    .execute(&mut *tx)
    .await?;

    // If order is already paid (e.g. paid Takeaway edited while still in kitchen), sync invoice.
    if locked.payment_status == "paid" {
        let linked_inv: Option<LinkedInvoiceRow> = sqlx::query_as(
            "SELECT id, discount, tax_rate, service_charge_type, service_charge_rate, amount_paid
             FROM invoices
             WHERE order_id = $1 AND status = 'completed' AND deleted_at IS NULL
             ORDER BY id DESC
             LIMIT 1
             FOR UPDATE",
        )
        .bind(locked.id)
        .fetch_optional(&mut *tx)
        .await?;

        if let Some(inv) = linked_inv {
            let svc_type = if inv.service_charge_type == "fixed" {
                ServiceChargeType::Fixed
            } else {
                ServiceChargeType::Percentage
            };
            let clamped_discount = inv.discount.min(subtotal).max(Decimal::ZERO);
            let calc = calculate_invoice_totals(
                subtotal,
                clamped_discount,
                inv.tax_rate,
                svc_type,
                inv.service_charge_rate,
            )?;
            let paid_val = inv
                .amount_paid
                .unwrap_or(calc.final_amount)
                .max(calc.final_amount)
                .round_dp(2);
            let change_val = (paid_val - calc.final_amount)
                .max(Decimal::ZERO)
                .round_dp(2);
            sqlx::query(
                "UPDATE invoices
                 SET amount = $1,
                     discount = $2,
                     tax_amount = $3,
                     service_charge = $4,
                     final_amount = $5,
                     amount_paid = $6,
                     change_amount = $7,
                     updated_at = NOW()
                 WHERE id = $8",
            )
            .bind(calc.subtotal)
            .bind(calc.discount)
            .bind(calc.tax_amount)
            .bind(calc.service_charge_amount)
            .bind(calc.final_amount)
            .bind(paid_val)
            .bind(change_val)
            .bind(inv.id)
            .execute(&mut *tx)
            .await?;

            sqlx::query("DELETE FROM invoice_items WHERE invoice_id = $1")
                .bind(inv.id)
                .execute(&mut *tx)
                .await?;
            for line in &resolved {
                let line_total = (line.unit_price * line.quantity).round_dp(2);
                let mods_text = format_resolved_modifiers_text(&line.modifiers);
                sqlx::query(
                    "INSERT INTO invoice_items
                     (invoice_id, product_name, quantity, price, total, modifiers_text)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(inv.id)
                .bind(&line.display_name)
                .bind(line.quantity)
                .bind(line.unit_price)
                .bind(line_total)
                .bind(mods_text)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, $3, $4, 'تم تعديل أصناف وملاحظات الطلب')",
    )
    .bind(locked.id)
    .bind(input.user_id)
    .bind(&locked.status)
    .bind(&next_order_status)
    .execute(&mut *tx)
    .await?;

    let should_print_kitchen = edited_requires_barista && (has_new_barista_work || !screen_active);
    let detail = load_order_detail_conn(&mut tx, locked.id).await?;
    tx.commit().await?;
    Ok((detail, prev_table_to_notify, should_print_kitchen))
}

pub async fn remove_item_from_order(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    item_id: i64,
    user_id: i64,
) -> Result<OrderDetail, PosRepoError> {
    let mut tx = pool.begin().await?;

    let locked = sqlx::query_as::<_, LockedOrderRow>(
        "SELECT id, table_id, status, COALESCE(payment_status, 'unpaid') AS payment_status, amount
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود في هذا الفرع".to_string()))?;

    if locked.status == OrderStatus::Completed.as_str()
        || locked.status == OrderStatus::Cancelled.as_str()
    {
        return Err(PosRepoError::InvalidTransition(
            "لا يمكن حذف أصناف من طلب مكتمل أو ملغي".to_string(),
        ));
    }

    let item_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM order_items WHERE order_id = $1")
            .bind(locked.id)
            .fetch_one(&mut *tx)
            .await?;

    if item_count <= 1 {
        return Err(PosRepoError::Validation(
            "لا يمكن حذف آخر صنف في الطلب؛ استخدم إلغاء الطلب بدلاً من ذلك".to_string(),
        ));
    }

    let item_row: Option<(Option<i64>, Decimal)> = sqlx::query_as(
        "SELECT product_variant_id, quantity
         FROM order_items
         WHERE id = $1 AND order_id = $2",
    )
    .bind(item_id)
    .bind(locked.id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((variant_opt, qty)) = item_row else {
        return Err(PosRepoError::NotFound(
            "العنصر غير موجود في هذا الطلب".to_string(),
        ));
    };

    let config = load_pos_config_for_branch_conn(&mut tx, Some(branch_id)).await?;
    if let Some(vid) = variant_opt {
        apply_variant_stock_delta_conn(
            &mut tx,
            branch_id,
            user_id,
            vid,
            -qty,
            "صنف",
            &format!("استرجاع مخزون لحذف صنف من الطلب #{order_id}"),
            &config,
        )
        .await?;
    }
    apply_saved_item_modifiers_stock_conn(
        &mut tx,
        branch_id,
        user_id,
        item_id,
        -qty,
        &format!("استرجاع مخزون إضافات لحذف صنف من الطلب #{order_id}"),
        &config,
    )
    .await?;

    sqlx::query("DELETE FROM order_items WHERE id = $1 AND order_id = $2")
        .bind(item_id)
        .bind(locked.id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "UPDATE orders
         SET amount = COALESCE((SELECT SUM(price * quantity) FROM order_items WHERE order_id = $1), 0),
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(locked.id)
    .execute(&mut *tx)
    .await?;

    let detail = load_order_detail_conn(&mut tx, locked.id).await?;
    tx.commit().await?;
    Ok(detail)
}

pub async fn update_order_item(
    pool: &PgPool,
    input: UpdateOrderItemInput,
) -> Result<OrderDetail, PosRepoError> {
    if input.quantity <= Decimal::ZERO {
        return Err(PosRepoError::Validation(
            "كمية الصنف يجب أن تكون أكبر من صفر".to_string(),
        ));
    }
    let target_qty = input.quantity.round_dp(3);

    let mut tx = pool.begin().await?;

    let locked = sqlx::query_as::<_, LockedOrderRow>(
        "SELECT id, table_id, status, COALESCE(payment_status, 'unpaid') AS payment_status, amount
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(input.order_id)
    .bind(input.branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود في هذا الفرع".to_string()))?;

    if locked.status == OrderStatus::Completed.as_str()
        || locked.status == OrderStatus::Cancelled.as_str()
    {
        return Err(PosRepoError::InvalidTransition(
            "لا يمكن تعديل أصناف طلب مكتمل أو ملغي".to_string(),
        ));
    }

    let existing_row: Option<(i64, Option<i64>, Decimal)> = sqlx::query_as(
        "SELECT oi.product_id, oi.product_variant_id, oi.quantity
         FROM order_items oi
         WHERE oi.id = $1 AND oi.order_id = $2",
    )
    .bind(input.item_id)
    .bind(locked.id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((product_id, variant_opt, old_qty)) = existing_row else {
        return Err(PosRepoError::NotFound(
            "العنصر غير موجود في هذا الطلب".to_string(),
        ));
    };

    let diff = (target_qty - old_qty).round_dp(3);
    let config = load_pos_config_for_branch_conn(&mut tx, Some(input.branch_id)).await?;
    let mut item_requires_barista = false;
    if diff != Decimal::ZERO {
        if let Some(vid) = variant_opt {
            let (prod_name, req_bar): (String, bool) = sqlx::query_as(
                "SELECT name, COALESCE(requires_barista, TRUE) FROM products WHERE id = $1",
            )
            .bind(product_id)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or_else(|| ("الصنف".to_string(), true));
            item_requires_barista = req_bar;
            apply_variant_stock_delta_conn(
                &mut tx,
                input.branch_id,
                input.user_id,
                vid,
                diff,
                &prod_name,
                &format!("تعديل كمية صنف في الطلب #{}", locked.id),
                &config,
            )
            .await?;
        } else {
            item_requires_barista = sqlx::query_scalar::<_, bool>(
                "SELECT COALESCE(requires_barista, TRUE) FROM products WHERE id = $1",
            )
            .bind(product_id)
            .fetch_optional(&mut *tx)
            .await?
            .unwrap_or(true);
        }
        apply_saved_item_modifiers_stock_conn(
            &mut tx,
            input.branch_id,
            input.user_id,
            input.item_id,
            diff,
            &format!("تعديل كمية إضافات في الطلب #{}", locked.id),
            &config,
        )
        .await?;
    }

    let clean_note = input
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    sqlx::query(
        "UPDATE order_items
         SET quantity = $1, notes = $2
         WHERE id = $3 AND order_id = $4",
    )
    .bind(target_qty)
    .bind(clean_note)
    .bind(input.item_id)
    .bind(locked.id)
    .execute(&mut *tx)
    .await?;

    let screen_active = config.barista_workflow_mode != "ticket_only";
    let flag_attention = diff > Decimal::ZERO && item_requires_barista;
    let clear_dismissed = flag_attention && screen_active;

    sqlx::query(
        "UPDATE orders
         SET amount = COALESCE((SELECT SUM(price * quantity) FROM order_items WHERE order_id = $1), 0),
             needs_kitchen_attention = CASE WHEN $2 THEN TRUE ELSE needs_kitchen_attention END,
             barista_dismissed_at = CASE WHEN $3 THEN NULL ELSE barista_dismissed_at END,
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(locked.id)
    .bind(flag_attention)
    .bind(clear_dismissed)
    .execute(&mut *tx)
    .await?;

    let detail = load_order_detail_conn(&mut tx, locked.id).await?;
    tx.commit().await?;
    Ok(detail)
}

#[derive(Debug, FromRow)]
struct RestorableOrderRow {
    id: i64,
    table_id: Option<i64>,
    status: String,
    updated_at: DateTime<Utc>,
}

pub async fn restore_cancelled_order(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    user_id: i64,
) -> Result<OrderDetail, PosRepoError> {
    let mut tx = pool.begin().await?;

    let row = sqlx::query_as::<_, RestorableOrderRow>(
        "SELECT id, table_id, status, updated_at
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(RestorableOrderRow {
        id: oid,
        table_id: table_id_opt,
        status,
        updated_at,
    }) = row
    else {
        return Err(PosRepoError::NotFound(
            "الطلب غير موجود في هذا الفرع".to_string(),
        ));
    };

    if status != OrderStatus::Cancelled.as_str() {
        return Err(PosRepoError::InvalidTransition(
            "يمكن استرجاع الطلبات الملغاة فقط".to_string(),
        ));
    }

    let elapsed_mins = (Utc::now() - updated_at).num_minutes();
    if elapsed_mins > 30 {
        return Err(PosRepoError::Conflict(
            "انتهت مدة استرجاع الطلب (الحد الأقصى 30 دقيقة بعد الإلغاء)".to_string(),
        ));
    }

    if let Some(tid) = table_id_opt {
        let blocking_orders: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM orders
             WHERE table_id = $1 AND id <> $2 AND deleted_at IS NULL
               AND status IN ('pending', 'preparing', 'ready', 'delivered')",
        )
        .bind(tid)
        .bind(oid)
        .fetch_one(&mut *tx)
        .await?;

        let table_status: Option<String> =
            sqlx::query_scalar("SELECT status FROM tables WHERE id = $1")
                .bind(tid)
                .fetch_optional(&mut *tx)
                .await?;

        if blocking_orders > 0 || table_status.as_deref() == Some("reserved") {
            return Err(PosRepoError::Conflict(
                "لا يمكن استرجاع الطلب لأن الطاولة مشغولة أو محجوزة حالياً".to_string(),
            ));
        }
    }

    let items: Vec<(i64, Option<i64>, Decimal, String)> = sqlx::query_as(
        "SELECT oi.id, oi.product_variant_id, oi.quantity, p.name
         FROM order_items oi
         INNER JOIN products p ON p.id = oi.product_id
         WHERE oi.order_id = $1",
    )
    .bind(oid)
    .fetch_all(&mut *tx)
    .await?;

    let config = load_pos_config_for_branch_conn(&mut tx, Some(branch_id)).await?;
    for (oi_id, var_opt, qty, pname) in items {
        if let Some(vid) = var_opt {
            apply_variant_stock_delta_conn(
                &mut tx,
                branch_id,
                user_id,
                vid,
                qty,
                &pname,
                &format!("إعادة خصم مخزون لاسترجاع الطلب #{oid}"),
                &config,
            )
            .await?;
        }
        apply_saved_item_modifiers_stock_conn(
            &mut tx,
            branch_id,
            user_id,
            oi_id,
            qty,
            &format!("إعادة خصم إضافات لاسترجاع الطلب #{oid}"),
            &config,
        )
        .await?;
    }

    sqlx::query(
        "UPDATE orders
         SET status = 'preparing',
             needs_kitchen_attention = TRUE,
             delivered_at = NULL,
             completed_at = NULL,
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(oid)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE order_items SET status = 'preparing' WHERE order_id = $1")
        .bind(oid)
        .execute(&mut *tx)
        .await?;

    if let Some(tid) = table_id_opt {
        sqlx::query("UPDATE tables SET status = 'occupied' WHERE id = $1")
            .bind(tid)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, 'cancelled', 'preparing', 'استرجاع طلب ملغي خلال 30 دقيقة')",
    )
    .bind(oid)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    let detail = load_order_detail_conn(&mut tx, oid).await?;
    tx.commit().await?;
    Ok(detail)
}

pub async fn cancel_invoice(
    pool: &PgPool,
    branch_id: i64,
    invoice_id: i64,
    user_id: i64,
    reason: Option<&str>,
) -> Result<(InvoiceReceipt, Option<i64>, Option<i64>), PosRepoError> {
    let mut tx = pool.begin().await?;

    // Peek order_id and lock orders -> invoices in the same canonical order as cancel_order.
    let peek_order_id: Option<Option<i64>> = sqlx::query_scalar(
        "SELECT order_id FROM invoices
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL",
    )
    .bind(invoice_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(peeked_oid_opt) = peek_order_id else {
        return Err(PosRepoError::NotFound(
            "الفاتورة غير موجودة في هذا الفرع".to_string(),
        ));
    };

    let prelocked_order: Option<(i64, Option<i64>, String)> = if let Some(oid) = peeked_oid_opt {
        sqlx::query_as(
            "SELECT id, table_id, status FROM orders
             WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
             FOR UPDATE",
        )
        .bind(oid)
        .bind(branch_id)
        .fetch_optional(&mut *tx)
        .await?
    } else {
        None
    };

    let inv_row: Option<(String, Option<i64>)> = sqlx::query_as(
        "SELECT status, order_id FROM invoices
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(invoice_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((curr_status, linked_order_id)) = inv_row else {
        return Err(PosRepoError::NotFound(
            "الفاتورة غير موجودة في هذا الفرع".to_string(),
        ));
    };

    if curr_status == "cancelled" {
        return Err(PosRepoError::Conflict(
            "هذه الفاتورة ملغاة بالفعل".to_string(),
        ));
    }

    let cancel_note = reason
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|r| format!("[إلغاء فاتورة: {r}]"))
        .unwrap_or_else(|| "[إلغاء فاتورة]".to_string());

    sqlx::query(
        "UPDATE invoices
         SET status = 'cancelled',
             notes = CASE
                 WHEN notes IS NULL OR BTRIM(notes) = '' THEN $1
                 ELSE notes || E'\n' || $1
             END,
             updated_at = NOW()
         WHERE id = $2",
    )
    .bind(&cancel_note)
    .bind(invoice_id)
    .execute(&mut *tx)
    .await?;

    let mut cancelled_order_id: Option<i64> = None;
    let mut released_table_id: Option<i64> = None;

    if let Some(oid) = linked_order_id {
        let ord_row: Option<(i64, Option<i64>, String)> = match prelocked_order {
            Some(row) if row.0 == oid => Some(row),
            _ => {
                sqlx::query_as(
                    "SELECT id, table_id, status FROM orders
                     WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
                     FOR UPDATE",
                )
                .bind(oid)
                .bind(branch_id)
                .fetch_optional(&mut *tx)
                .await?
            }
        };

        if let Some((locked_oid, table_id_opt, ord_status)) = ord_row {
            if ord_status != OrderStatus::Cancelled.as_str() {
                let order_items: Vec<(i64, Option<i64>, Decimal)> = sqlx::query_as(
                    "SELECT id, product_variant_id, quantity
                     FROM order_items
                     WHERE order_id = $1
                     ORDER BY product_variant_id ASC NULLS LAST, id ASC",
                )
                .bind(locked_oid)
                .fetch_all(&mut *tx)
                .await?;

                let config = load_pos_config_for_branch_conn(&mut tx, Some(branch_id)).await?;
                for (oi_id, variant_opt, qty) in order_items {
                    if let Some(vid) = variant_opt {
                        apply_variant_stock_delta_conn(
                            &mut tx,
                            branch_id,
                            user_id,
                            vid,
                            -qty,
                            "صنف",
                            &format!("استرجاع مخزون لإلغاء الفاتورة #{invoice_id}"),
                            &config,
                        )
                        .await?;
                    }
                    apply_saved_item_modifiers_stock_conn(
                        &mut tx,
                        branch_id,
                        user_id,
                        oi_id,
                        -qty,
                        &format!("استرجاع مخزون إضافات لإلغاء الفاتورة #{invoice_id}"),
                        &config,
                    )
                    .await?;
                }

                sqlx::query(
                    "UPDATE orders
                     SET status = 'cancelled',
                         barista_dismissed_at = COALESCE(barista_dismissed_at, NOW()),
                         needs_kitchen_attention = FALSE,
                         updated_at = NOW()
                     WHERE id = $1",
                )
                .bind(locked_oid)
                .execute(&mut *tx)
                .await?;

                sqlx::query("UPDATE order_items SET status = 'cancelled' WHERE order_id = $1")
                    .bind(locked_oid)
                    .execute(&mut *tx)
                    .await?;

                sqlx::query(
                    "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
                     VALUES ($1, $2, $3, 'cancelled', 'إلغاء الطلب تلقائياً مع إلغاء الفاتورة')",
                )
                .bind(locked_oid)
                .bind(user_id)
                .bind(&ord_status)
                .execute(&mut *tx)
                .await?;

                if let Some(tid) = table_id_opt {
                    refresh_table_status_if_free(&mut tx, tid, locked_oid).await?;
                    released_table_id = Some(tid);
                }
                cancelled_order_id = Some(locked_oid);
            }
        }
    }

    let receipt = load_invoice_receipt_conn(&mut tx, branch_id, invoice_id).await?;
    tx.commit().await?;
    Ok((receipt, cancelled_order_id, released_table_id))
}

pub async fn search_delivery_customers(
    pool: &PgPool,
    branch_id: i64,
    query_str: &str,
) -> Result<Vec<DeliveryCustomerSuggestion>, PosRepoError> {
    let trimmed = query_str.trim();
    if trimmed.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let pattern = format!("%{trimmed}%");
    let rows = sqlx::query_as::<_, DeliveryCustomerSuggestion>(
        "SELECT customer_name,
                COALESCE(customer_phone, '') AS customer_phone,
                COALESCE(customer_address, '') AS customer_address,
                COUNT(*)::BIGINT AS order_count,
                MAX(created_at) AS last_order_date
         FROM orders
         WHERE branch_id = $1
           AND order_type = 'delivery'
           AND deleted_at IS NULL
           AND customer_name IS NOT NULL
           AND BTRIM(customer_name) <> ''
           AND (customer_name ILIKE $2 OR COALESCE(customer_phone, '') ILIKE $2)
         GROUP BY customer_name, COALESCE(customer_phone, ''), COALESCE(customer_address, '')
         ORDER BY MAX(created_at) DESC, COUNT(*) DESC
         LIMIT 10",
    )
    .bind(branch_id)
    .bind(pattern)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn direct_checkout(
    pool: &PgPool,
    input: DirectCheckoutInput,
) -> Result<InvoiceReceipt, PosRepoError> {
    let mut tx = pool.begin().await?;
    let config = load_pos_config_for_branch_conn(&mut tx, Some(input.branch_id)).await?;
    let active_shift_id =
        find_open_shift_id_conn(&mut tx, input.branch_id, input.cashier_id).await?;
    if input.require_cashier_open_shift
        && config.require_open_shift_for_sales
        && active_shift_id.is_none()
    {
        return Err(PosRepoError::Conflict(
            "لا يمكن إتمام البيع قبل فتح وردية جديدة. يرجى فتح وردية أولاً من شاشة الوردية."
                .to_string(),
        ));
    }

    let table_id =
        validate_branch_table(&mut tx, input.branch_id, input.order_type, input.table_id).await?;
    let (lines, subtotal) = resolve_and_deduct_items(
        &mut tx,
        input.branch_id,
        input.cashier_id,
        &input.items,
        &config,
    )
    .await?;

    let svc_type = input
        .service_charge_type
        .unwrap_or(ServiceChargeType::Percentage);
    let svc_rate_or_val = input
        .service_charge_value
        .unwrap_or(config.service_fee_rate);

    let calc = calculate_invoice_totals(
        subtotal,
        input.discount,
        config.tax_rate,
        svc_type,
        svc_rate_or_val,
    )?;

    let daily_num = next_daily_order_number(
        &mut tx,
        input.branch_id,
        active_shift_id,
        config.reset_order_counter_on_shift,
    )
    .await?;
    let order_requires_barista = lines.iter().any(|l| l.requires_barista);
    let screen_active = config.barista_workflow_mode != "ticket_only";
    let (initial_status, dismissed_now, closed_now) = match input.order_type {
        OrderType::Takeaway => {
            if screen_active && order_requires_barista {
                (OrderStatus::Pending.as_str(), None, None)
            } else {
                let now = Utc::now();
                (OrderStatus::Completed.as_str(), Some(now), Some(now))
            }
        }
        OrderType::Delivery => {
            let dismissed = if screen_active && order_requires_barista {
                None
            } else {
                Some(Utc::now())
            };
            (OrderStatus::Pending.as_str(), dismissed, None)
        }
        OrderType::DineIn => {
            let now = Utc::now();
            (OrderStatus::Completed.as_str(), Some(now), Some(now))
        }
    };
    let clean_driver = input
        .driver_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let order_id: i64 = sqlx::query_scalar(
        "INSERT INTO orders
         (daily_order_number, order_date, table_id, waiter_id, cashier_id, branch_id, status, payment_status, requires_barista, barista_dismissed_at, amount, notes, order_type, customer_name, customer_phone, customer_address, driver_name, shift_id, completed_at)
         VALUES ($1, CURRENT_DATE, $2, $3, $3, $4, $5, 'paid', $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
         RETURNING id",
    )
    .bind(daily_num)
    .bind(table_id)
    .bind(input.cashier_id)
    .bind(input.branch_id)
    .bind(initial_status)
    .bind(order_requires_barista)
    .bind(dismissed_now)
    .bind(calc.subtotal)
    .bind(input.notes.as_deref())
    .bind(input.order_type.as_str())
    .bind(input.customer_name.as_deref())
    .bind(input.customer_phone.as_deref())
    .bind(input.customer_address.as_deref())
    .bind(clean_driver.as_deref())
    .bind(active_shift_id)
    .bind(closed_now)
    .fetch_one(&mut *tx)
    .await?;

    if input.order_type == OrderType::Delivery {
        remember_driver_name_conn(&mut tx, input.branch_id, clean_driver.as_deref()).await?;
    }

    for line in &lines {
        insert_order_item_with_modifiers_conn(&mut tx, order_id, line, initial_status).await?;
    }

    if let Some(ap) = input.amount_paid {
        if ap < Decimal::ZERO || ap > Decimal::from(MAX_AMOUNT_PAID) {
            return Err(PosRepoError::Validation(
                "المبلغ المدفوع غير صالح (يجب أن يكون صفراً أو أكبر ضمن الحد المسموح)".to_string(),
            ));
        }
    }

    let resolved_paid = input
        .amount_paid
        .filter(|v| *v >= Decimal::ZERO)
        .unwrap_or(calc.final_amount)
        .round_dp(2);
    let resolved_change = (resolved_paid - calc.final_amount)
        .max(Decimal::ZERO)
        .round_dp(2);

    let invoice_id: i64 = sqlx::query_scalar(
        "INSERT INTO invoices
         (branch_id, order_id, cashier_id, shift_id, amount, discount, tax_rate, tax_amount, final_amount, payment_method, service_charge, service_charge_type, service_charge_rate, status, discount_reason, notes, amount_paid, change_amount)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 'completed', $14, $15, $16, $17)
         RETURNING id",
    )
    .bind(input.branch_id)
    .bind(order_id)
    .bind(input.cashier_id)
    .bind(active_shift_id)
    .bind(calc.subtotal)
    .bind(calc.discount)
    .bind(config.tax_rate)
    .bind(calc.tax_amount)
    .bind(calc.final_amount)
    .bind(input.payment_method.as_str())
    .bind(calc.service_charge_amount)
    .bind(svc_type.as_str())
    .bind(svc_rate_or_val)
    .bind(input.discount_reason.as_deref())
    .bind(input.notes.as_deref())
    .bind(resolved_paid)
    .bind(resolved_change)
    .fetch_one(&mut *tx)
    .await?;

    for line in &lines {
        let line_total = (line.unit_price * line.quantity).round_dp(2);
        let mods_text = format_resolved_modifiers_text(&line.modifiers);
        sqlx::query(
            "INSERT INTO invoice_items (invoice_id, product_name, quantity, price, total, modifiers_text)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(invoice_id)
        .bind(&line.display_name)
        .bind(line.quantity)
        .bind(line.unit_price)
        .bind(line_total)
        .bind(mods_text)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, NULL, $3, 'دفع فوري من نقطة البيع')",
    )
    .bind(order_id)
    .bind(input.cashier_id)
    .bind(initial_status)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO activity_log (user_id, action, details)
         VALUES ($1, 'إصدار فاتورة', $2)",
    )
    .bind(input.cashier_id)
    .bind(format!(
        "فاتورة #{invoice_id} بمبلغ {}",
        calc.final_amount.round_dp(2)
    ))
    .execute(&mut *tx)
    .await?;

    let receipt = load_invoice_receipt_conn(&mut tx, input.branch_id, invoice_id).await?;
    tx.commit().await?;
    Ok(receipt)
}

#[derive(Debug, FromRow)]
struct LockedOrderRow {
    id: i64,
    table_id: Option<i64>,
    status: String,
    payment_status: String,
    amount: Decimal,
}

pub async fn pay_existing_order(
    pool: &PgPool,
    input: PayOrderInput,
) -> Result<InvoiceReceipt, PosRepoError> {
    let mut tx = pool.begin().await?;

    let order = sqlx::query_as::<_, LockedOrderRow>(
        "SELECT id, table_id, status, COALESCE(payment_status, 'unpaid') AS payment_status, amount
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(input.order_id)
    .bind(input.branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود في هذا الفرع".to_string()))?;

    if order.status == OrderStatus::Cancelled.as_str() {
        return Err(PosRepoError::InvalidTransition(
            "لا يمكن تحصيل فاتورة لطلب ملغي".to_string(),
        ));
    }

    let existing_invoice: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM invoices WHERE order_id = $1 AND deleted_at IS NULL LIMIT 1",
    )
    .bind(order.id)
    .fetch_optional(&mut *tx)
    .await?;

    if existing_invoice.is_some()
        || order.payment_status == "paid"
        || order.status == OrderStatus::Completed.as_str()
    {
        return Err(PosRepoError::Conflict(
            "تم سداد هذا الطلب وإصدار فاتورته مسبقاً".to_string(),
        ));
    }

    let mut items = sqlx::query_as::<_, OrderItemDetail>(
        "SELECT oi.id, oi.order_id, oi.product_id, p.name AS product_name,
                oi.product_variant_id, pv.size AS variant_size,
                oi.quantity, oi.price, oi.notes, oi.status
         FROM order_items oi
         INNER JOIN products p ON p.id = oi.product_id
         LEFT JOIN product_variants pv ON pv.id = oi.product_variant_id
         WHERE oi.order_id = $1
         ORDER BY oi.id ASC",
    )
    .bind(order.id)
    .fetch_all(&mut *tx)
    .await?;

    let item_ids: Vec<i64> = items.iter().map(|it| it.id).collect();
    let mut mod_map = load_modifiers_for_order_items_conn(&mut tx, &item_ids).await?;
    for it in &mut items {
        it.modifiers = mod_map.remove(&it.id).unwrap_or_default();
    }

    let subtotal = if items.is_empty() {
        order.amount
    } else {
        items
            .iter()
            .fold(Decimal::ZERO, |acc, it| {
                (acc + it.price * it.quantity).round_dp(2)
            })
            .round_dp(2)
    };

    let config = load_pos_config_for_branch_conn(&mut tx, Some(input.branch_id)).await?;
    let active_shift_id =
        find_open_shift_id_conn(&mut tx, input.branch_id, input.cashier_id).await?;
    if input.require_cashier_open_shift
        && config.require_open_shift_for_sales
        && active_shift_id.is_none()
    {
        return Err(PosRepoError::Conflict(
            "لا يمكن إتمام السداد قبل فتح وردية جديدة. يرجى فتح وردية أولاً من شاشة الوردية."
                .to_string(),
        ));
    }

    let svc_type = input
        .service_charge_type
        .unwrap_or(ServiceChargeType::Percentage);
    let svc_rate_or_val = input
        .service_charge_value
        .unwrap_or(config.service_fee_rate);

    let calc = calculate_invoice_totals(
        subtotal,
        input.discount,
        config.tax_rate,
        svc_type,
        svc_rate_or_val,
    )?;

    if let Some(ap) = input.amount_paid {
        if ap < Decimal::ZERO || ap > Decimal::from(MAX_AMOUNT_PAID) {
            return Err(PosRepoError::Validation(
                "المبلغ المدفوع غير صالح (يجب أن يكون صفراً أو أكبر ضمن الحد المسموح)".to_string(),
            ));
        }
    }

    let resolved_paid = input
        .amount_paid
        .filter(|v| *v >= Decimal::ZERO)
        .unwrap_or(calc.final_amount)
        .round_dp(2);
    let resolved_change = (resolved_paid - calc.final_amount)
        .max(Decimal::ZERO)
        .round_dp(2);

    let invoice_id: i64 = sqlx::query_scalar(
        "INSERT INTO invoices
         (branch_id, order_id, cashier_id, shift_id, amount, discount, tax_rate, tax_amount, final_amount, payment_method, service_charge, service_charge_type, service_charge_rate, status, discount_reason, notes, amount_paid, change_amount)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 'completed', $14, $15, $16, $17)
         RETURNING id",
    )
    .bind(input.branch_id)
    .bind(order.id)
    .bind(input.cashier_id)
    .bind(active_shift_id)
    .bind(calc.subtotal)
    .bind(calc.discount)
    .bind(config.tax_rate)
    .bind(calc.tax_amount)
    .bind(calc.final_amount)
    .bind(input.payment_method.as_str())
    .bind(calc.service_charge_amount)
    .bind(svc_type.as_str())
    .bind(svc_rate_or_val)
    .bind(input.discount_reason.as_deref())
    .bind(input.notes.as_deref())
    .bind(resolved_paid)
    .bind(resolved_change)
    .fetch_one(&mut *tx)
    .await?;

    for it in &items {
        let name = match &it.variant_size {
            Some(sz) if sz != "قياسي" => format!("{} ({})", it.product_name, sz),
            _ => it.product_name.clone(),
        };
        let line_total = (it.price * it.quantity).round_dp(2);
        let mods_text = format_detail_modifiers_text(&it.modifiers);
        sqlx::query(
            "INSERT INTO invoice_items (invoice_id, product_name, quantity, price, total, modifiers_text)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(invoice_id)
        .bind(name)
        .bind(it.quantity)
        .bind(it.price)
        .bind(line_total)
        .bind(mods_text)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "UPDATE orders
         SET status = 'completed',
             payment_status = 'paid',
             cashier_id = $1,
             shift_id = COALESCE(shift_id, $3),
             barista_dismissed_at = COALESCE(barista_dismissed_at, NOW()),
             completed_at = NOW(),
             updated_at = NOW()
         WHERE id = $2",
    )
    .bind(input.cashier_id)
    .bind(order.id)
    .bind(active_shift_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE order_items SET status = 'completed' WHERE order_id = $1")
        .bind(order.id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, $3, 'completed', 'تم تحصيل الفاتورة وإغلاق الطلب')",
    )
    .bind(order.id)
    .bind(input.cashier_id)
    .bind(&order.status)
    .execute(&mut *tx)
    .await?;

    if let Some(tid) = order.table_id {
        refresh_table_status_if_free(&mut tx, tid, order.id).await?;
    }

    let receipt = load_invoice_receipt_conn(&mut tx, input.branch_id, invoice_id).await?;
    tx.commit().await?;
    Ok(receipt)
}

pub async fn dispatch_delivery_order(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    cashier_id: i64,
    driver_name: Option<&str>,
) -> Result<OrderDetail, PosRepoError> {
    let mut tx = pool.begin().await?;

    let locked: Option<(i64, String, String, String)> = sqlx::query_as(
        "SELECT id, status, order_type, COALESCE(payment_status, 'unpaid')
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((oid, current_status, order_type, _pay_status)) = locked else {
        return Err(PosRepoError::NotFound(
            "الطلب غير موجود في هذا الفرع".to_string(),
        ));
    };

    if order_type != OrderType::Delivery.as_str() {
        return Err(PosRepoError::Validation(
            "يمكن تسليم طلبات التوصيل فقط إلى الطيّار".to_string(),
        ));
    }

    let current = parse_order_status(&current_status)
        .ok_or_else(|| PosRepoError::InvalidTransition("حالة الطلب غير معروفة".to_string()))?;
    if !current.can_transition_to(OrderStatus::OutForDelivery) {
        return Err(PosRepoError::InvalidTransition(format!(
            "لا يمكن تسليم الطلب للطيّار وهو في حالة '{}'",
            current.as_str()
        )));
    }

    let clean_driver = driver_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    sqlx::query(
        "UPDATE orders
         SET status = 'out_for_delivery',
             driver_name = COALESCE($1, driver_name),
             cashier_id = $2,
             barista_dismissed_at = COALESCE(barista_dismissed_at, NOW()),
             needs_kitchen_attention = FALSE,
             updated_at = NOW()
         WHERE id = $3",
    )
    .bind(clean_driver.as_deref())
    .bind(cashier_id)
    .bind(oid)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE order_items
         SET status = 'ready'
         WHERE order_id = $1 AND status IN ('pending', 'preparing')",
    )
    .bind(oid)
    .execute(&mut *tx)
    .await?;

    remember_driver_name_conn(&mut tx, branch_id, clean_driver.as_deref()).await?;

    let log_note = clean_driver
        .as_deref()
        .map(|d| format!("تسليم طلب التوصيل إلى الطيّار: {d}"))
        .unwrap_or_else(|| "خرج طلب التوصيل مع الطيّار".to_string());

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, $3, 'out_for_delivery', $4)",
    )
    .bind(oid)
    .bind(cashier_id)
    .bind(&current_status)
    .bind(log_note)
    .execute(&mut *tx)
    .await?;

    let detail = load_order_detail_conn(&mut tx, oid).await?;
    tx.commit().await?;
    Ok(detail)
}

pub async fn complete_prepaid_delivery_order(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    cashier_id: i64,
) -> Result<OrderDetail, PosRepoError> {
    let mut tx = pool.begin().await?;

    let locked: Option<(i64, String, String, String)> = sqlx::query_as(
        "SELECT id, status, order_type, COALESCE(payment_status, 'unpaid')
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((oid, current_status, order_type, pay_status)) = locked else {
        return Err(PosRepoError::NotFound(
            "الطلب غير موجود في هذا الفرع".to_string(),
        ));
    };

    if order_type != OrderType::Delivery.as_str() {
        return Err(PosRepoError::Validation(
            "هذا الإجراء مخصص لطلبات التوصيل فقط".to_string(),
        ));
    }

    if pay_status != "paid" {
        return Err(PosRepoError::InvalidTransition(
            "استخدم مسار تحصيل الفاتورة لاستلام حساب الطيّار أولاً".to_string(),
        ));
    }

    if matches!(current_status.as_str(), "completed" | "cancelled") {
        return Err(PosRepoError::InvalidTransition(
            "الطلب مغلق أو ملغي بالفعل".to_string(),
        ));
    }

    sqlx::query(
        "UPDATE orders
         SET status = 'completed',
             cashier_id = $1,
             barista_dismissed_at = COALESCE(barista_dismissed_at, NOW()),
             completed_at = NOW(),
             updated_at = NOW()
         WHERE id = $2",
    )
    .bind(cashier_id)
    .bind(oid)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE order_items SET status = 'completed' WHERE order_id = $1")
        .bind(oid)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, $3, 'completed', 'تأكيد إغلاق طلب التوصيل المدفوع مقدماً')",
    )
    .bind(oid)
    .bind(cashier_id)
    .bind(&current_status)
    .execute(&mut *tx)
    .await?;

    let detail = load_order_detail_conn(&mut tx, oid).await?;
    tx.commit().await?;
    Ok(detail)
}

pub async fn cancel_order(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    user_id: i64,
    reason: Option<&str>,
    allow_paid_cancel: bool,
) -> Result<(OrderDetail, bool), PosRepoError> {
    let mut tx = pool.begin().await?;

    let order = sqlx::query_as::<_, LockedOrderRow>(
        "SELECT id, table_id, status, COALESCE(payment_status, 'unpaid') AS payment_status, amount
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطلب غير موجود في هذا الفرع".to_string()))?;

    let current = parse_order_status(&order.status)
        .ok_or_else(|| PosRepoError::InvalidTransition("حالة الطلب غير معروفة".to_string()))?;

    if current == OrderStatus::Cancelled {
        return Err(PosRepoError::InvalidTransition(
            "الطلب ملغى بالفعل".to_string(),
        ));
    }
    if current == OrderStatus::Completed && !allow_paid_cancel {
        return Err(PosRepoError::Forbidden(
            "إلغاء طلب مكتمل يتطلب اعتماد مدير الفرع أو المالك".to_string(),
        ));
    }
    if current != OrderStatus::Completed && !current.can_transition_to(OrderStatus::Cancelled) {
        return Err(PosRepoError::InvalidTransition(format!(
            "لا يمكن إلغاء طلب في حالة '{}'",
            order.status
        )));
    }

    let mut cancelled_invoice = false;
    if order.payment_status == "paid" {
        if !allow_paid_cancel {
            return Err(PosRepoError::Forbidden(
                "إلغاء طلب مدفوع يتطلب اعتماد مدير الفرع أو المالك".to_string(),
            ));
        }
        let inv_note = reason
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|r| format!("[إلغاء طلب مدفوع: {r}]"))
            .unwrap_or_else(|| "[إلغاء طلب مدفوع]".to_string());
        let inv_res = sqlx::query(
            "UPDATE invoices
             SET status = 'cancelled',
                 notes = CASE
                     WHEN notes IS NULL OR BTRIM(notes) = '' THEN $1
                     ELSE notes || E'\n' || $1
                 END,
                 updated_at = NOW()
             WHERE order_id = $2 AND branch_id = $3 AND status <> 'cancelled' AND deleted_at IS NULL",
        )
        .bind(&inv_note)
        .bind(order.id)
        .bind(branch_id)
        .execute(&mut *tx)
        .await?;
        cancelled_invoice = inv_res.rows_affected() > 0;
    }

    let order_items: Vec<(i64, Option<i64>, Decimal)> = sqlx::query_as(
        "SELECT id, product_variant_id, quantity
         FROM order_items
         WHERE order_id = $1
         ORDER BY product_variant_id ASC NULLS LAST, id ASC",
    )
    .bind(order.id)
    .fetch_all(&mut *tx)
    .await?;

    let config = load_pos_config_for_branch_conn(&mut tx, Some(branch_id)).await?;
    for (oi_id, variant_opt, qty) in order_items {
        if let Some(vid) = variant_opt {
            apply_variant_stock_delta_conn(
                &mut tx,
                branch_id,
                user_id,
                vid,
                -qty,
                "صنف",
                &format!("استرجاع مخزون لإلغاء الطلب #{order_id}"),
                &config,
            )
            .await?;
        }
        apply_saved_item_modifiers_stock_conn(
            &mut tx,
            branch_id,
            user_id,
            oi_id,
            -qty,
            &format!("استرجاع مخزون إضافات لإلغاء الطلب #{order_id}"),
            &config,
        )
        .await?;
    }

    sqlx::query(
        "UPDATE orders
         SET status = 'cancelled',
             barista_dismissed_at = COALESCE(barista_dismissed_at, NOW()),
             needs_kitchen_attention = FALSE,
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(order.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE order_items SET status = 'cancelled' WHERE order_id = $1")
        .bind(order.id)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "INSERT INTO order_status_logs (order_id, user_id, old_status, new_status, notes)
         VALUES ($1, $2, $3, 'cancelled', $4)",
    )
    .bind(order.id)
    .bind(user_id)
    .bind(&order.status)
    .bind(reason.unwrap_or("إلغاء الطلب من الكاشير"))
    .execute(&mut *tx)
    .await?;

    if let Some(tid) = order.table_id {
        refresh_table_status_if_free(&mut tx, tid, order.id).await?;
    }

    let detail = load_order_detail_conn(&mut tx, order.id).await?;
    tx.commit().await?;
    Ok((detail, cancelled_invoice))
}

pub async fn list_branch_orders(
    pool: &PgPool,
    branch_id: i64,
    status_filter: Option<&str>,
    limit: i64,
) -> Result<Vec<OrderDetail>, PosRepoError> {
    let mut conn = pool.acquire().await?;
    let safe_limit = limit.clamp(1, 500);

    let headers = match status_filter {
        Some("open") => sqlx::query_as::<_, OrderHeaderRow>(
            "SELECT o.id, o.daily_order_number, o.branch_id, o.table_id, t.number AS table_number,
                        o.waiter_id, o.cashier_id, o.status, COALESCE(o.payment_status, 'unpaid') AS payment_status,
                        o.order_type, o.amount, o.notes,
                        o.customer_name, o.customer_phone, o.customer_address,
                        o.driver_name, COALESCE(o.requires_barista, TRUE) AS requires_barista,
                        o.barista_dismissed_at, o.created_at,
                        inv.id AS invoice_id
                 FROM orders o
                 LEFT JOIN tables t ON t.id = o.table_id
                 LEFT JOIN invoices inv ON inv.order_id = o.id AND inv.deleted_at IS NULL
                 WHERE o.branch_id = $1
                   AND o.deleted_at IS NULL
                   AND o.status <> 'cancelled'
                   AND (
                     COALESCE(o.payment_status, 'unpaid') = 'unpaid'
                     OR o.status IN ('pending', 'preparing', 'ready', 'out_for_delivery', 'delivered')
                   )
                 ORDER BY o.created_at DESC
                 LIMIT $2",
        )
        .bind(branch_id)
        .bind(safe_limit)
        .fetch_all(&mut *conn)
        .await?,
        Some(status) if !status.trim().is_empty() && status != "all" => sqlx::query_as::<
            _,
            OrderHeaderRow,
        >(
            "SELECT o.id, o.daily_order_number, o.branch_id, o.table_id, t.number AS table_number,
                        o.waiter_id, o.cashier_id, o.status, COALESCE(o.payment_status, 'unpaid') AS payment_status,
                        o.order_type, o.amount, o.notes,
                        o.customer_name, o.customer_phone, o.customer_address,
                        o.driver_name, COALESCE(o.requires_barista, TRUE) AS requires_barista,
                        o.barista_dismissed_at, o.created_at,
                        inv.id AS invoice_id
                 FROM orders o
                 LEFT JOIN tables t ON t.id = o.table_id
                 LEFT JOIN invoices inv ON inv.order_id = o.id AND inv.deleted_at IS NULL
                 WHERE o.branch_id = $1 AND o.deleted_at IS NULL AND o.status = $2
                 ORDER BY o.created_at DESC
                 LIMIT $3",
        )
        .bind(branch_id)
        .bind(status.trim())
        .bind(safe_limit)
        .fetch_all(&mut *conn)
        .await?,
        _ => sqlx::query_as::<_, OrderHeaderRow>(
            "SELECT o.id, o.daily_order_number, o.branch_id, o.table_id, t.number AS table_number,
                        o.waiter_id, o.cashier_id, o.status, COALESCE(o.payment_status, 'unpaid') AS payment_status,
                        o.order_type, o.amount, o.notes,
                        o.customer_name, o.customer_phone, o.customer_address,
                        o.driver_name, COALESCE(o.requires_barista, TRUE) AS requires_barista,
                        o.barista_dismissed_at, o.created_at,
                        inv.id AS invoice_id
                 FROM orders o
                 LEFT JOIN tables t ON t.id = o.table_id
                 LEFT JOIN invoices inv ON inv.order_id = o.id AND inv.deleted_at IS NULL
                 WHERE o.branch_id = $1 AND o.deleted_at IS NULL
                 ORDER BY o.created_at DESC
                 LIMIT $2",
        )
        .bind(branch_id)
        .bind(safe_limit)
        .fetch_all(&mut *conn)
        .await?,
    };

    let mut out = Vec::with_capacity(headers.len());
    for h in headers {
        let mut items = sqlx::query_as::<_, OrderItemDetail>(
            "SELECT oi.id, oi.order_id, oi.product_id, p.name AS product_name,
                    oi.product_variant_id, pv.size AS variant_size,
                    oi.quantity, oi.price, oi.notes, oi.status
             FROM order_items oi
             INNER JOIN products p ON p.id = oi.product_id
             LEFT JOIN product_variants pv ON pv.id = oi.product_variant_id
             WHERE oi.order_id = $1
             ORDER BY oi.id ASC",
        )
        .bind(h.id)
        .fetch_all(&mut *conn)
        .await?;

        let item_ids: Vec<i64> = items.iter().map(|it| it.id).collect();
        let mut mod_map = load_modifiers_for_order_items_conn(&mut conn, &item_ids).await?;
        for it in &mut items {
            it.modifiers = mod_map.remove(&it.id).unwrap_or_default();
        }

        out.push(OrderDetail { order: h, items });
    }

    Ok(out)
}

pub async fn list_branch_invoices(
    pool: &PgPool,
    branch_id: i64,
    limit: i64,
) -> Result<Vec<InvoiceSummary>, PosRepoError> {
    let safe_limit = limit.clamp(1, 500);
    let rows = sqlx::query_as::<_, InvoiceSummary>(
        "SELECT i.id, i.branch_id, i.order_id, o.daily_order_number,
                i.cashier_id, u.name AS cashier_name,
                i.amount, i.discount, i.tax_rate, i.tax_amount, i.final_amount,
                i.amount_paid, i.change_amount,
                i.payment_method, i.service_charge, i.service_charge_type, i.service_charge_rate,
                i.status, i.discount_reason, i.notes, i.created_at
         FROM invoices i
         INNER JOIN users u ON u.id = i.cashier_id
         LEFT JOIN orders o ON o.id = i.order_id
         WHERE i.branch_id = $1 AND i.deleted_at IS NULL
         ORDER BY i.created_at DESC
         LIMIT $2",
    )
    .bind(branch_id)
    .bind(safe_limit)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn get_invoice_receipt(
    pool: &PgPool,
    branch_id: i64,
    invoice_id: i64,
) -> Result<InvoiceReceipt, PosRepoError> {
    let mut conn = pool.acquire().await?;
    load_invoice_receipt_conn(&mut conn, branch_id, invoice_id).await
}

#[derive(Debug, FromRow)]
struct ShiftAggRow {
    completed_invoices: i64,
    total_sales: Decimal,
    cash_sales: Decimal,
    card_sales: Decimal,
    other_sales: Decimal,
}

pub async fn get_shift_summary(
    pool: &PgPool,
    branch_id: i64,
) -> Result<ShiftSummary, PosRepoError> {
    let agg = sqlx::query_as::<_, ShiftAggRow>(
        "SELECT
            COUNT(*)::BIGINT AS completed_invoices,
            COALESCE(SUM(final_amount), 0.00) AS total_sales,
            COALESCE(SUM(CASE WHEN payment_method = 'cash' THEN final_amount ELSE 0.00 END), 0.00) AS cash_sales,
            COALESCE(SUM(CASE WHEN payment_method = 'credit_card' THEN final_amount ELSE 0.00 END), 0.00) AS card_sales,
            COALESCE(SUM(CASE WHEN payment_method NOT IN ('cash', 'credit_card') THEN final_amount ELSE 0.00 END), 0.00) AS other_sales
         FROM invoices
         WHERE branch_id = $1
           AND status = 'completed'
           AND deleted_at IS NULL
           AND created_at::DATE = CURRENT_DATE",
    )
    .bind(branch_id)
    .fetch_one(pool)
    .await?;

    let (open_orders, cancelled_orders): (i64, i64) = sqlx::query_as(
        "SELECT
            COUNT(*) FILTER (WHERE status IN ('pending', 'preparing', 'ready', 'out_for_delivery', 'delivered'))::BIGINT,
            COUNT(*) FILTER (WHERE status = 'cancelled' AND created_at::DATE = CURRENT_DATE)::BIGINT
         FROM orders
         WHERE branch_id = $1 AND deleted_at IS NULL",
    )
    .bind(branch_id)
    .fetch_one(pool)
    .await?;

    Ok(ShiftSummary {
        branch_id,
        completed_invoices: agg.completed_invoices,
        total_sales: agg.total_sales,
        cash_sales: agg.cash_sales,
        card_sales: agg.card_sales,
        other_sales: agg.other_sales,
        open_orders,
        cancelled_orders,
    })
}

pub async fn list_delivery_drivers_all(
    pool: &PgPool,
    branch_id: i64,
    include_inactive: bool,
) -> Result<Vec<DeliveryDriverRecord>, PosRepoError> {
    let rows = sqlx::query_as::<_, DeliveryDriverRecord>(
        "SELECT id, branch_id, name, phone, is_active, created_at
         FROM delivery_drivers
         WHERE branch_id = $1 AND ($2 OR is_active = TRUE)
         ORDER BY is_active DESC, name ASC, id ASC",
    )
    .bind(branch_id)
    .bind(include_inactive)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn list_delivery_drivers(
    pool: &PgPool,
    branch_id: i64,
) -> Result<Vec<DeliveryDriverRecord>, PosRepoError> {
    list_delivery_drivers_all(pool, branch_id, false).await
}

pub async fn update_delivery_driver(
    pool: &PgPool,
    branch_id: i64,
    driver_id: i64,
    name: &str,
    phone: Option<&str>,
    is_active: bool,
) -> Result<DeliveryDriverRecord, PosRepoError> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err(PosRepoError::Validation("اسم الطيّار مطلوب".to_string()));
    }
    let clean_phone = phone.map(str::trim).filter(|s| !s.is_empty());

    let duplicate: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM delivery_drivers WHERE branch_id = $1 AND name = $2 AND id <> $3 LIMIT 1",
    )
    .bind(branch_id)
    .bind(clean_name)
    .bind(driver_id)
    .fetch_optional(pool)
    .await?;

    if duplicate.is_some() {
        return Err(PosRepoError::Conflict(
            "يوجد طيّار آخر مسجل بنفس الاسم في هذا الفرع".to_string(),
        ));
    }

    let row = sqlx::query_as::<_, DeliveryDriverRecord>(
        "UPDATE delivery_drivers
         SET name = $3,
             phone = $4,
             is_active = $5,
             updated_at = NOW()
         WHERE id = $1 AND branch_id = $2
         RETURNING id, branch_id, name, phone, is_active, created_at",
    )
    .bind(driver_id)
    .bind(branch_id)
    .bind(clean_name)
    .bind(clean_phone)
    .bind(is_active)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الطيّار غير موجود في هذا الفرع".to_string()))?;

    Ok(row)
}

pub async fn create_delivery_driver(
    pool: &PgPool,
    branch_id: i64,
    name: &str,
    phone: Option<&str>,
) -> Result<DeliveryDriverRecord, PosRepoError> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err(PosRepoError::Validation("اسم الطيّار مطلوب".to_string()));
    }
    let clean_phone = phone.map(str::trim).filter(|s| !s.is_empty());

    let row = sqlx::query_as::<_, DeliveryDriverRecord>(
        "INSERT INTO delivery_drivers (branch_id, name, phone, is_active)
         VALUES ($1, $2, $3, TRUE)
         ON CONFLICT (branch_id, name) DO UPDATE
         SET phone = COALESCE(EXCLUDED.phone, delivery_drivers.phone),
             is_active = TRUE,
             updated_at = NOW()
         RETURNING id, branch_id, name, phone, is_active, created_at",
    )
    .bind(branch_id)
    .bind(clean_name)
    .bind(clean_phone)
    .fetch_one(pool)
    .await?;

    Ok(row)
}

pub async fn delete_delivery_driver(
    pool: &PgPool,
    branch_id: i64,
    driver_id: i64,
) -> Result<(), PosRepoError> {
    let res = sqlx::query("DELETE FROM delivery_drivers WHERE id = $1 AND branch_id = $2")
        .bind(driver_id)
        .bind(branch_id)
        .execute(pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(PosRepoError::NotFound(
            "الطيّار غير موجود في هذا الفرع".to_string(),
        ));
    }
    Ok(())
}

pub async fn update_order_driver_name(
    pool: &PgPool,
    branch_id: i64,
    order_id: i64,
    driver_name: Option<&str>,
) -> Result<OrderDetail, PosRepoError> {
    let clean_driver = driver_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let mut tx = pool.begin().await?;
    let locked: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT id, order_type, status
         FROM orders
         WHERE id = $1 AND branch_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(order_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((oid, order_type, status)) = locked else {
        return Err(PosRepoError::NotFound(
            "الطلب غير موجود في هذا الفرع".to_string(),
        ));
    };

    if order_type != OrderType::Delivery.as_str() {
        return Err(PosRepoError::Validation(
            "تعيين اسم الطيّار متاح لطلبات التوصيل فقط".to_string(),
        ));
    }

    if status == OrderStatus::Cancelled.as_str() {
        return Err(PosRepoError::InvalidTransition(
            "لا يمكن تعديل اسم الطيّار لطلب ملغي".to_string(),
        ));
    }

    sqlx::query(
        "UPDATE orders
         SET driver_name = $1,
             updated_at = NOW()
         WHERE id = $2",
    )
    .bind(clean_driver.as_deref())
    .bind(oid)
    .execute(&mut *tx)
    .await?;

    remember_driver_name_conn(&mut tx, branch_id, clean_driver.as_deref()).await?;

    let detail = load_order_detail_conn(&mut tx, oid).await?;
    tx.commit().await?;
    Ok(detail)
}

#[derive(Debug, FromRow)]
struct ShiftFinancialAggRow {
    completed_invoices: i64,
    cancelled_invoices: i64,
    gross_subtotal: Decimal,
    total_discounts: Decimal,
    total_tax: Decimal,
    total_service_charge: Decimal,
    net_sales: Decimal,
    cash_sales: Decimal,
    card_sales: Decimal,
    bank_transfer_sales: Decimal,
    other_sales: Decimal,
}

async fn load_shift_record_conn(
    conn: &mut PgConnection,
    branch_id: i64,
    shift_id: i64,
) -> Result<CashierShiftRecord, PosRepoError> {
    sqlx::query_as::<_, CashierShiftRecord>(
        "SELECT s.id, s.branch_id, s.cashier_id, u.name AS cashier_name,
                s.status, s.opening_cash, s.closing_cash,
                s.expected_cash, s.cash_variance, s.opening_notes,
                s.closing_notes, s.opened_at, s.closed_at
         FROM cashier_shifts s
         INNER JOIN users u ON u.id = s.cashier_id
         WHERE s.id = $1 AND s.branch_id = $2
         LIMIT 1",
    )
    .bind(shift_id)
    .bind(branch_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| PosRepoError::NotFound("الوردية غير موجودة في هذا الفرع".to_string()))
}

async fn aggregate_shift_financials_conn(
    conn: &mut PgConnection,
    shift: &CashierShiftRecord,
) -> Result<ShiftFinancialAggRow, PosRepoError> {
    let end_ts = shift.closed_at.unwrap_or_else(Utc::now);
    let row = sqlx::query_as::<_, ShiftFinancialAggRow>(
        "SELECT
            COUNT(*) FILTER (WHERE status = 'completed')::BIGINT AS completed_invoices,
            COUNT(*) FILTER (WHERE status = 'cancelled')::BIGINT AS cancelled_invoices,
            COALESCE(SUM(CASE WHEN status = 'completed' THEN amount ELSE 0.00 END), 0.00) AS gross_subtotal,
            COALESCE(SUM(CASE WHEN status = 'completed' THEN discount ELSE 0.00 END), 0.00) AS total_discounts,
            COALESCE(SUM(CASE WHEN status = 'completed' THEN tax_amount ELSE 0.00 END), 0.00) AS total_tax,
            COALESCE(SUM(CASE WHEN status = 'completed' THEN service_charge ELSE 0.00 END), 0.00) AS total_service_charge,
            COALESCE(SUM(CASE WHEN status = 'completed' THEN final_amount ELSE 0.00 END), 0.00) AS net_sales,
            COALESCE(SUM(CASE WHEN status = 'completed' AND payment_method = 'cash' THEN final_amount ELSE 0.00 END), 0.00) AS cash_sales,
            COALESCE(SUM(CASE WHEN status = 'completed' AND payment_method = 'credit_card' THEN final_amount ELSE 0.00 END), 0.00) AS card_sales,
            COALESCE(SUM(CASE WHEN status = 'completed' AND payment_method = 'bank_transfer' THEN final_amount ELSE 0.00 END), 0.00) AS bank_transfer_sales,
            COALESCE(SUM(CASE WHEN status = 'completed' AND payment_method NOT IN ('cash', 'credit_card', 'bank_transfer') THEN final_amount ELSE 0.00 END), 0.00) AS other_sales
         FROM invoices
         WHERE deleted_at IS NULL
           AND (
             shift_id = $1
             OR (shift_id IS NULL AND branch_id = $2 AND cashier_id = $3 AND created_at >= $4 AND created_at <= $5)
           )",
    )
    .bind(shift.id)
    .bind(shift.branch_id)
    .bind(shift.cashier_id)
    .bind(shift.opened_at)
    .bind(end_ts)
    .fetch_one(&mut *conn)
    .await?;

    Ok(row)
}

pub async fn open_cashier_shift(
    pool: &PgPool,
    branch_id: i64,
    cashier_id: i64,
    opening_cash: Decimal,
    opening_notes: Option<&str>,
) -> Result<CashierShiftRecord, PosRepoError> {
    if opening_cash < Decimal::ZERO {
        return Err(PosRepoError::Validation(
            "الرصيد الافتتاحي لا يمكن أن يكون سالباً".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtext('injezly_shift_open:' || $1::TEXT || ':' || $2::TEXT))",
    )
    .bind(branch_id)
    .bind(cashier_id)
    .execute(&mut *tx)
    .await?;

    if find_open_shift_id_conn(&mut tx, branch_id, cashier_id)
        .await?
        .is_some()
    {
        return Err(PosRepoError::Conflict(
            "لديك وردية مفتوحة بالفعل في هذا الفرع؛ أغلقها أولاً قبل فتح وردية جديدة".to_string(),
        ));
    }

    let clean_notes = opening_notes
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let shift_id: i64 = sqlx::query_scalar(
        "INSERT INTO cashier_shifts
         (branch_id, cashier_id, status, opening_cash, expected_cash, cash_variance, opening_notes)
         VALUES ($1, $2, 'open', $3, $3, 0.00, $4)
         RETURNING id",
    )
    .bind(branch_id)
    .bind(cashier_id)
    .bind(opening_cash)
    .bind(clean_notes.as_deref())
    .fetch_one(&mut *tx)
    .await
    .map_err(|err| match &err {
        sqlx::Error::Database(db_err) if db_err.code().as_deref() == Some("23505") => {
            PosRepoError::Conflict(
                "لديك وردية مفتوحة بالفعل في هذا الفرع؛ أغلقها أولاً قبل فتح وردية جديدة"
                    .to_string(),
            )
        }
        _ => PosRepoError::Database(err),
    })?;

    sqlx::query(
        "INSERT INTO activity_log (user_id, action, details)
         VALUES ($1, 'فتح وردية', $2)",
    )
    .bind(cashier_id)
    .bind(format!(
        "فتح وردية كاشير #{shift_id} برصيد افتتاحي {}",
        opening_cash.round_dp(2)
    ))
    .execute(&mut *tx)
    .await?;

    let record = load_shift_record_conn(&mut tx, branch_id, shift_id).await?;
    tx.commit().await?;
    Ok(record)
}

pub async fn get_active_cashier_shift(
    pool: &PgPool,
    branch_id: i64,
    cashier_id: i64,
) -> Result<Option<CashierShiftRecord>, PosRepoError> {
    let mut conn = pool.acquire().await?;
    let open_id: Option<i64> = sqlx::query_scalar(
        "SELECT id
         FROM cashier_shifts
         WHERE branch_id = $1 AND cashier_id = $2 AND status = 'open'
         ORDER BY opened_at DESC
         LIMIT 1",
    )
    .bind(branch_id)
    .bind(cashier_id)
    .fetch_optional(&mut *conn)
    .await?;

    let Some(shift_id) = open_id else {
        return Ok(None);
    };

    let mut shift = load_shift_record_conn(&mut conn, branch_id, shift_id).await?;
    let agg = aggregate_shift_financials_conn(&mut conn, &shift).await?;
    shift.expected_cash = (shift.opening_cash + agg.cash_sales).round_dp(2);
    Ok(Some(shift))
}

pub async fn list_cashier_shifts(
    pool: &PgPool,
    branch_id: i64,
    cashier_id_filter: Option<i64>,
    limit: i64,
) -> Result<Vec<CashierShiftRecord>, PosRepoError> {
    let safe_limit = limit.clamp(1, 100);
    let mut rows = sqlx::query_as::<_, CashierShiftRecord>(
        "SELECT s.id, s.branch_id, s.cashier_id, u.name AS cashier_name,
                s.status, s.opening_cash, s.closing_cash,
                s.expected_cash, s.cash_variance, s.opening_notes,
                s.closing_notes, s.opened_at, s.closed_at
         FROM cashier_shifts s
         INNER JOIN users u ON u.id = s.cashier_id
         WHERE s.branch_id = $1
           AND ($2::BIGINT IS NULL OR s.cashier_id = $2)
         ORDER BY (s.status = 'open') DESC, s.opened_at DESC
         LIMIT $3",
    )
    .bind(branch_id)
    .bind(cashier_id_filter)
    .bind(safe_limit)
    .fetch_all(pool)
    .await?;

    let mut conn = pool.acquire().await?;
    for row in &mut rows {
        if row.status == "open" {
            let agg = aggregate_shift_financials_conn(&mut conn, row).await?;
            row.expected_cash = (row.opening_cash + agg.cash_sales).round_dp(2);
        }
    }

    Ok(rows)
}

pub async fn get_shift_full_report(
    pool: &PgPool,
    branch_id: i64,
    shift_id: i64,
) -> Result<ShiftFullReport, PosRepoError> {
    let mut conn = pool.acquire().await?;
    let mut shift = load_shift_record_conn(&mut conn, branch_id, shift_id).await?;
    let config = load_pos_config_for_branch_conn(&mut conn, Some(branch_id)).await?;
    let (branch_name, branch_address, branch_phone): (String, String, Option<String>) =
        sqlx::query_as("SELECT name, address, phone FROM branches WHERE id = $1 LIMIT 1")
            .bind(branch_id)
            .fetch_optional(&mut *conn)
            .await?
            .unwrap_or_else(|| ("الفرع الرئيسي".to_string(), String::new(), None));

    let end_ts = shift.closed_at.unwrap_or_else(Utc::now);
    let agg = aggregate_shift_financials_conn(&mut conn, &shift).await?;
    let live_expected = (shift.opening_cash + agg.cash_sales).round_dp(2);
    if shift.status == "open" {
        shift.expected_cash = live_expected;
        shift.cash_variance = Decimal::ZERO;
    }

    let (open_orders, cancelled_orders, total_orders): (i64, i64, i64) = sqlx::query_as(
        "SELECT
            COUNT(*) FILTER (WHERE status IN ('pending', 'preparing', 'ready', 'out_for_delivery', 'delivered'))::BIGINT,
            COUNT(*) FILTER (WHERE status = 'cancelled')::BIGINT,
            COUNT(*)::BIGINT
         FROM orders
         WHERE deleted_at IS NULL
           AND (
             shift_id = $1
             OR (shift_id IS NULL AND branch_id = $2 AND COALESCE(cashier_id, waiter_id) = $3 AND created_at >= $4 AND created_at <= $5)
           )",
    )
    .bind(shift.id)
    .bind(shift.branch_id)
    .bind(shift.cashier_id)
    .bind(shift.opened_at)
    .bind(end_ts)
    .fetch_one(&mut *conn)
    .await?;

    let by_order_type = sqlx::query_as::<_, ShiftReportOrderTypeBreakdown>(
        "SELECT
            COALESCE(o.order_type, 'takeaway') AS order_type,
            COUNT(*)::BIGINT AS orders_count,
            COALESCE(SUM(CASE WHEN i.status = 'completed' THEN i.final_amount ELSE 0.00 END), 0.00) AS sales_total
         FROM invoices i
         LEFT JOIN orders o ON o.id = i.order_id
         WHERE i.deleted_at IS NULL
           AND i.status = 'completed'
           AND (
             i.shift_id = $1
             OR (i.shift_id IS NULL AND i.branch_id = $2 AND i.cashier_id = $3 AND i.created_at >= $4 AND i.created_at <= $5)
           )
         GROUP BY COALESCE(o.order_type, 'takeaway')
         ORDER BY sales_total DESC",
    )
    .bind(shift.id)
    .bind(shift.branch_id)
    .bind(shift.cashier_id)
    .bind(shift.opened_at)
    .bind(end_ts)
    .fetch_all(&mut *conn)
    .await?;

    let top_products = sqlx::query_as::<_, ShiftReportProductLine>(
        "SELECT
            ii.product_name,
            COALESCE(SUM(ii.quantity), 0::NUMERIC) AS quantity_sold,
            COALESCE(SUM(ii.total), 0.00) AS revenue
         FROM invoice_items ii
         INNER JOIN invoices i ON i.id = ii.invoice_id
         WHERE i.deleted_at IS NULL
           AND i.status = 'completed'
           AND (
             i.shift_id = $1
             OR (i.shift_id IS NULL AND i.branch_id = $2 AND i.cashier_id = $3 AND i.created_at >= $4 AND i.created_at <= $5)
           )
         GROUP BY ii.product_name
         ORDER BY quantity_sold DESC, revenue DESC
         LIMIT 40",
    )
    .bind(shift.id)
    .bind(shift.branch_id)
    .bind(shift.cashier_id)
    .bind(shift.opened_at)
    .bind(end_ts)
    .fetch_all(&mut *conn)
    .await?;

    let drivers_summary = sqlx::query_as::<_, ShiftReportDriverLine>(
        "SELECT
            COALESCE(NULLIF(TRIM(o.driver_name), ''), 'بدون طيّار محدد') AS driver_name,
            COUNT(*)::BIGINT AS orders_count,
            COALESCE(SUM(CASE WHEN COALESCE(o.payment_status, 'unpaid') = 'paid' THEN COALESCE(inv.final_amount, o.amount) ELSE 0.00 END), 0.00) AS paid_total,
            COALESCE(SUM(CASE WHEN COALESCE(o.payment_status, 'unpaid') <> 'paid' THEN o.amount ELSE 0.00 END), 0.00) AS unpaid_total
         FROM orders o
         LEFT JOIN invoices inv ON inv.order_id = o.id AND inv.deleted_at IS NULL AND inv.status = 'completed'
         WHERE o.deleted_at IS NULL
           AND o.status <> 'cancelled'
           AND o.order_type = 'delivery'
           AND (
             o.shift_id = $1
             OR (o.shift_id IS NULL AND o.branch_id = $2 AND COALESCE(o.cashier_id, o.waiter_id) = $3 AND o.created_at >= $4 AND o.created_at <= $5)
           )
         GROUP BY COALESCE(NULLIF(TRIM(o.driver_name), ''), 'بدون طيّار محدد')
         ORDER BY orders_count DESC, driver_name ASC",
    )
    .bind(shift.id)
    .bind(shift.branch_id)
    .bind(shift.cashier_id)
    .bind(shift.opened_at)
    .bind(end_ts)
    .fetch_all(&mut *conn)
    .await?;

    let invoices = sqlx::query_as::<_, ShiftReportInvoiceRow>(
        "SELECT
            i.id,
            o.daily_order_number,
            COALESCE(o.order_type, 'takeaway') AS order_type,
            i.final_amount,
            i.payment_method,
            i.status,
            o.driver_name,
            i.created_at
         FROM invoices i
         LEFT JOIN orders o ON o.id = i.order_id
         WHERE i.deleted_at IS NULL
           AND (
             i.shift_id = $1
             OR (i.shift_id IS NULL AND i.branch_id = $2 AND i.cashier_id = $3 AND i.created_at >= $4 AND i.created_at <= $5)
           )
         ORDER BY i.created_at DESC
         LIMIT 200",
    )
    .bind(shift.id)
    .bind(shift.branch_id)
    .bind(shift.cashier_id)
    .bind(shift.opened_at)
    .bind(end_ts)
    .fetch_all(&mut *conn)
    .await?;

    Ok(ShiftFullReport {
        shift,
        cafe_name: config.cafe_name,
        branch_name,
        branch_address,
        branch_phone,
        currency_symbol: config.currency_symbol,
        completed_invoices: agg.completed_invoices,
        cancelled_invoices: agg.cancelled_invoices,
        gross_subtotal: agg.gross_subtotal,
        total_discounts: agg.total_discounts,
        total_tax: agg.total_tax,
        total_service_charge: agg.total_service_charge,
        net_sales: agg.net_sales,
        cash_sales: agg.cash_sales,
        card_sales: agg.card_sales,
        bank_transfer_sales: agg.bank_transfer_sales,
        other_sales: agg.other_sales,
        open_orders,
        cancelled_orders,
        total_orders,
        by_order_type,
        top_products,
        drivers_summary,
        invoices,
    })
}

pub async fn close_cashier_shift(
    pool: &PgPool,
    branch_id: i64,
    shift_id: i64,
    actor_user_id: i64,
    can_close_any: bool,
    closing_cash: Decimal,
    closing_notes: Option<&str>,
) -> Result<ShiftFullReport, PosRepoError> {
    if closing_cash < Decimal::ZERO {
        return Err(PosRepoError::Validation(
            "النقد الفعلي في الدرج لا يمكن أن يكون سالباً".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let locked: Option<(i64, i64, String)> = sqlx::query_as(
        "SELECT id, cashier_id, status
         FROM cashier_shifts
         WHERE id = $1 AND branch_id = $2
         FOR UPDATE",
    )
    .bind(shift_id)
    .bind(branch_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((sid, owner_cashier_id, status)) = locked else {
        return Err(PosRepoError::NotFound(
            "الوردية غير موجودة في هذا الفرع".to_string(),
        ));
    };

    if !can_close_any && owner_cashier_id != actor_user_id {
        return Err(PosRepoError::Forbidden(
            "يمكنك إغلاق ورديتك الخاصة فقط".to_string(),
        ));
    }

    if status != "open" {
        return Err(PosRepoError::Conflict(
            "هذه الوردية مغلقة بالفعل".to_string(),
        ));
    }

    let mut shift = load_shift_record_conn(&mut tx, branch_id, sid).await?;
    let closed_now = Utc::now();
    shift.closed_at = Some(closed_now);
    let agg = aggregate_shift_financials_conn(&mut tx, &shift).await?;
    let expected_cash = (shift.opening_cash + agg.cash_sales).round_dp(2);
    let cash_variance = (closing_cash - expected_cash).round_dp(2);
    let clean_notes = closing_notes
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    sqlx::query(
        "UPDATE cashier_shifts
         SET status = 'closed',
             closing_cash = $1,
             expected_cash = $2,
             cash_variance = $3,
             closing_notes = $4,
             closed_at = $5
         WHERE id = $6",
    )
    .bind(closing_cash.round_dp(2))
    .bind(expected_cash)
    .bind(cash_variance)
    .bind(clean_notes.as_deref())
    .bind(closed_now)
    .bind(sid)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO activity_log (user_id, action, details)
         VALUES ($1, 'إغلاق وردية', $2)",
    )
    .bind(actor_user_id)
    .bind(format!(
        "إغلاق وردية #{sid} — المتوقع: {} · الفعلي: {} · الفارق: {}",
        expected_cash,
        closing_cash.round_dp(2),
        cash_variance
    ))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    get_shift_full_report(pool, branch_id, sid).await
}
