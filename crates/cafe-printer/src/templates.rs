//! ESC/POS slip and ticket templates for receipts, kitchen display tickets, and test prints.

use crate::driver_profile::PrinterLayoutSettings;
use crate::escpos::{columns_for_paper_width, Align, EscPosBuilder, TextSize};
use crate::html_templates::{
    build_kitchen_ticket_html_with_layout, build_receipt_html_with_layout,
    build_shift_report_html_with_layout, build_test_slip_html,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn default_true_bool() -> bool {
    true
}

fn default_align_center() -> String {
    "center".to_string()
}

fn default_align_right() -> String {
    "right".to_string()
}

fn default_zone_left() -> String {
    "left".to_string()
}

fn default_qr_size_mm() -> i32 {
    20
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptFieldSlot {
    pub key: String,
    #[serde(default = "default_true_bool")]
    pub visible: bool,
    #[serde(default = "default_align_center")]
    pub align: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptDetailSlot {
    pub key: String,
    #[serde(default = "default_true_bool")]
    pub visible: bool,
    #[serde(default = "default_align_right")]
    pub align: String,
    #[serde(default = "default_zone_left")]
    pub zone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptColumnsConfig {
    #[serde(default = "default_true_bool")]
    pub show_index: bool,
    #[serde(default = "default_true_bool")]
    pub show_product: bool,
    #[serde(default = "default_true_bool")]
    pub show_quantity: bool,
    #[serde(default = "default_true_bool")]
    pub show_unit_price: bool,
    #[serde(default = "default_true_bool")]
    pub show_line_total: bool,
    #[serde(default = "default_true_bool")]
    pub show_item_notes: bool,
    #[serde(default = "default_true_bool")]
    pub show_payment_method: bool,
    #[serde(default = "default_true_bool")]
    pub show_amount_paid: bool,
    #[serde(default = "default_true_bool")]
    pub show_change_amount: bool,
    #[serde(default = "default_true_bool")]
    pub show_discount_row: bool,
    #[serde(default = "default_true_bool")]
    pub show_tax_row: bool,
    #[serde(default = "default_true_bool")]
    pub show_service_charge_row: bool,
}

impl Default for ReceiptColumnsConfig {
    fn default() -> Self {
        Self {
            show_index: true,
            show_product: true,
            show_quantity: true,
            show_unit_price: true,
            show_line_total: true,
            show_item_notes: true,
            show_payment_method: true,
            show_amount_paid: true,
            show_change_amount: true,
            show_discount_row: true,
            show_tax_row: true,
            show_service_charge_row: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KitchenColumnsConfig {
    #[serde(default = "default_true_bool")]
    pub show_index: bool,
    #[serde(default = "default_true_bool")]
    pub show_product: bool,
    #[serde(default = "default_true_bool")]
    pub show_quantity: bool,
    #[serde(default = "default_true_bool")]
    pub show_notes: bool,
}

impl Default for KitchenColumnsConfig {
    fn default() -> Self {
        Self {
            show_index: true,
            show_product: true,
            show_quantity: true,
            show_notes: true,
        }
    }
}

fn default_header_blocks() -> Vec<ReceiptFieldSlot> {
    vec![
        ReceiptFieldSlot {
            key: "logo".to_string(),
            visible: true,
            align: "center".to_string(),
        },
        ReceiptFieldSlot {
            key: "cafe_name".to_string(),
            visible: true,
            align: "center".to_string(),
        },
        ReceiptFieldSlot {
            key: "invoice_title".to_string(),
            visible: true,
            align: "center".to_string(),
        },
        ReceiptFieldSlot {
            key: "branch_name".to_string(),
            visible: false,
            align: "center".to_string(),
        },
        ReceiptFieldSlot {
            key: "branch_phone".to_string(),
            visible: false,
            align: "center".to_string(),
        },
        ReceiptFieldSlot {
            key: "branch_address".to_string(),
            visible: false,
            align: "center".to_string(),
        },
    ]
}

fn default_detail_blocks() -> Vec<ReceiptDetailSlot> {
    vec![
        ReceiptDetailSlot {
            key: "date".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "right".to_string(),
        },
        ReceiptDetailSlot {
            key: "time".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "right".to_string(),
        },
        ReceiptDetailSlot {
            key: "cashier".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "right".to_string(),
        },
        ReceiptDetailSlot {
            key: "branch".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "left".to_string(),
        },
        ReceiptDetailSlot {
            key: "order_type".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "left".to_string(),
        },
        ReceiptDetailSlot {
            key: "table_or_waiter".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "left".to_string(),
        },
        ReceiptDetailSlot {
            key: "customer_name".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "left".to_string(),
        },
        ReceiptDetailSlot {
            key: "customer_phone".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "left".to_string(),
        },
        ReceiptDetailSlot {
            key: "customer_address".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "left".to_string(),
        },
        ReceiptDetailSlot {
            key: "driver_name".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "left".to_string(),
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrintTemplateSettings {
    #[serde(default = "default_true_bool")]
    pub show_logo: bool,
    #[serde(default = "default_true_bool")]
    pub show_qr: bool,
    #[serde(default = "default_qr_size_mm")]
    pub qr_size_mm: i32,
    #[serde(default = "default_header_blocks")]
    pub header_blocks: Vec<ReceiptFieldSlot>,
    #[serde(default = "default_detail_blocks")]
    pub detail_blocks: Vec<ReceiptDetailSlot>,
    #[serde(default)]
    pub receipt_columns: ReceiptColumnsConfig,
    #[serde(default)]
    pub kitchen_columns: KitchenColumnsConfig,
}

impl Default for PrintTemplateSettings {
    fn default() -> Self {
        Self {
            show_logo: true,
            show_qr: true,
            qr_size_mm: default_qr_size_mm(),
            header_blocks: default_header_blocks(),
            detail_blocks: default_detail_blocks(),
            receipt_columns: ReceiptColumnsConfig::default(),
            kitchen_columns: KitchenColumnsConfig::default(),
        }
    }
}

impl PrintTemplateSettings {
    pub fn sanitized(&self) -> Self {
        let norm_align = |raw: &str, fallback: &str| -> String {
            match raw.trim() {
                "right" | "center" | "left" => raw.trim().to_string(),
                _ => fallback.to_string(),
            }
        };
        let norm_zone = |raw: &str, fallback: &str| -> String {
            match raw.trim() {
                "right" | "left" | "full" => raw.trim().to_string(),
                _ => fallback.to_string(),
            }
        };

        let mut header_blocks = Vec::new();
        let mut seen_header = std::collections::BTreeSet::new();
        for slot in &self.header_blocks {
            let key = slot.key.trim();
            if matches!(
                key,
                "logo"
                    | "cafe_name"
                    | "invoice_title"
                    | "branch_name"
                    | "branch_phone"
                    | "branch_address"
            ) && seen_header.insert(key.to_string())
            {
                header_blocks.push(ReceiptFieldSlot {
                    key: key.to_string(),
                    visible: slot.visible,
                    align: norm_align(&slot.align, "center"),
                });
            }
        }
        for def in default_header_blocks() {
            if seen_header.insert(def.key.clone()) {
                header_blocks.push(def);
            }
        }

        let mut detail_blocks = Vec::new();
        let mut seen_detail = std::collections::BTreeSet::new();
        for slot in &self.detail_blocks {
            let key = slot.key.trim();
            if matches!(
                key,
                "date"
                    | "time"
                    | "cashier"
                    | "branch"
                    | "order_type"
                    | "table_or_waiter"
                    | "customer_name"
                    | "customer_phone"
                    | "customer_address"
                    | "driver_name"
            ) && seen_detail.insert(key.to_string())
            {
                detail_blocks.push(ReceiptDetailSlot {
                    key: key.to_string(),
                    visible: slot.visible,
                    align: norm_align(&slot.align, "right"),
                    zone: norm_zone(&slot.zone, "left"),
                });
            }
        }
        for def in default_detail_blocks() {
            if seen_detail.insert(def.key.clone()) {
                detail_blocks.push(def);
            }
        }

        let mut receipt_columns = self.receipt_columns.clone();
        if !receipt_columns.show_index
            && !receipt_columns.show_product
            && !receipt_columns.show_quantity
            && !receipt_columns.show_unit_price
            && !receipt_columns.show_line_total
        {
            receipt_columns.show_product = true;
        }

        let mut kitchen_columns = self.kitchen_columns.clone();
        if !kitchen_columns.show_index
            && !kitchen_columns.show_product
            && !kitchen_columns.show_quantity
            && !kitchen_columns.show_notes
        {
            kitchen_columns.show_product = true;
        }

        Self {
            show_logo: self.show_logo,
            show_qr: self.show_qr,
            qr_size_mm: self.qr_size_mm.clamp(12, 55),
            header_blocks,
            detail_blocks,
            receipt_columns,
            kitchen_columns,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PrinterProfile {
    pub name: String,
    pub paper_width_mm: i32,
    pub auto_cut: bool,
    pub open_cash_drawer: bool,
    pub codepage: u8,
    pub copies: u8,
    pub layout: PrinterLayoutSettings,
}

impl PrinterProfile {
    pub fn default_for_width(name: &str, paper_width_mm: i32) -> Self {
        let layout = PrinterLayoutSettings::for_paper_width(paper_width_mm);
        Self {
            name: name.to_string(),
            paper_width_mm: layout.paper_width_mm,
            auto_cut: true,
            open_cash_drawer: false,
            codepage: 0,
            copies: 1,
            layout,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RenderedPrintJob {
    pub escpos_bytes: Vec<u8>,
    pub preview_text: String,
    pub html_document: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ReceiptLineItem {
    pub product_name: String,
    pub quantity: Decimal,
    pub unit_price: Decimal,
    pub line_total: Decimal,
    pub notes: Option<String>,
    pub modifiers: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ReceiptDocument {
    pub invoice_id: i64,
    pub daily_order_number: Option<i32>,
    pub cafe_name: String,
    pub cafe_logo: String,
    pub logo_size: String,
    pub branch_name: String,
    pub branch_address: String,
    pub branch_phone: Option<String>,
    pub cashier_name: String,
    pub payment_method: String,
    pub order_type: Option<String>,
    pub table_number: Option<i32>,
    pub waiter_name: Option<String>,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub customer_address: Option<String>,
    pub driver_name: Option<String>,
    pub is_manual_invoice: bool,
    pub created_at_display: String,
    pub created_date_display: String,
    pub created_time_display: String,
    pub subtotal: Decimal,
    pub discount: Decimal,
    pub tax_rate: Decimal,
    pub tax_amount: Decimal,
    pub service_charge: Decimal,
    pub service_charge_rate: Decimal,
    pub final_amount: Decimal,
    pub amount_paid: Option<Decimal>,
    pub change_amount: Option<Decimal>,
    pub currency_symbol: String,
    pub receipt_footer: String,
    pub qr_code_url: String,
    pub items: Vec<ReceiptLineItem>,
    pub template: PrintTemplateSettings,
}

#[derive(Debug, Clone)]
pub struct KitchenTicketLineItem {
    pub category_name: String,
    pub product_name: String,
    pub variant_size: Option<String>,
    pub quantity: Decimal,
    pub notes: Option<String>,
    pub modifiers: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct KitchenTicketDocument {
    pub order_id: i64,
    pub daily_order_number: Option<i32>,
    pub cafe_name: String,
    pub branch_name: String,
    pub order_type: String,
    pub order_status: String,
    pub table_number: Option<i32>,
    pub staff_name: Option<String>,
    pub customer_name: Option<String>,
    pub notes: Option<String>,
    pub receipt_footer: String,
    pub created_at_display: String,
    pub created_date_display: String,
    pub created_time_display: String,
    pub items: Vec<KitchenTicketLineItem>,
    pub template: PrintTemplateSettings,
}

#[derive(Debug, Clone)]
pub struct ShiftReportOrderTypeItem {
    pub order_type: String,
    pub orders_count: i64,
    pub sales_total: Decimal,
}

#[derive(Debug, Clone)]
pub struct ShiftReportProductItem {
    pub product_name: String,
    pub quantity_sold: Decimal,
    pub revenue: Decimal,
}

#[derive(Debug, Clone)]
pub struct ShiftReportDriverItem {
    pub driver_name: String,
    pub orders_count: i64,
    pub paid_total: Decimal,
    pub unpaid_total: Decimal,
}

#[derive(Debug, Clone)]
pub struct ShiftReportInvoiceItem {
    pub invoice_id: i64,
    pub daily_order_number: Option<i32>,
    pub order_type: String,
    pub final_amount: Decimal,
    pub payment_method: String,
    pub status: String,
    pub driver_name: Option<String>,
    pub created_time_display: String,
}

#[derive(Debug, Clone)]
pub struct ShiftReportDocument {
    pub shift_id: i64,
    pub cafe_name: String,
    pub branch_name: String,
    pub branch_address: String,
    pub branch_phone: Option<String>,
    pub cashier_name: String,
    pub status: String,
    pub opened_at_display: String,
    pub closed_at_display: Option<String>,
    pub currency_symbol: String,
    pub opening_cash: Decimal,
    pub closing_cash: Option<Decimal>,
    pub expected_cash: Decimal,
    pub cash_variance: Decimal,
    pub opening_notes: Option<String>,
    pub closing_notes: Option<String>,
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
    pub by_order_type: Vec<ShiftReportOrderTypeItem>,
    pub top_products: Vec<ShiftReportProductItem>,
    pub drivers_summary: Vec<ShiftReportDriverItem>,
    pub invoices: Vec<ShiftReportInvoiceItem>,
}

fn fmt_money(val: Decimal) -> String {
    format!("{:.2}", val)
}

pub(crate) fn fmt_qty_clean(val: Decimal) -> String {
    let normalized = val.round_dp(3).normalize();
    let s = normalized.to_string();
    if s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

/// Renders a customer thermal receipt in ESC/POS + human-readable preview text.
pub fn build_receipt_escpos(
    doc: &ReceiptDocument,
    profile: &PrinterProfile,
    force_open_drawer: Option<bool>,
) -> RenderedPrintJob {
    let cols = columns_for_paper_width(profile.paper_width_mm);
    let mut b = EscPosBuilder::new();
    b.init().codepage(profile.codepage);

    b.align(Align::Center)
        .bold(true)
        .size(TextSize::DoubleBoth)
        .line(&doc.cafe_name)
        .size(TextSize::Normal)
        .bold(false)
        .line(&doc.branch_name)
        .separator('=', cols);

    b.align(Align::Left);
    let order_label = doc
        .daily_order_number
        .map(|n| format!(" | Order #{n}"))
        .unwrap_or_default();
    b.left_right(
        &format!("INV #{}{}", doc.invoice_id, order_label),
        &doc.created_at_display,
        cols,
    );
    b.left_right(
        &format!("Cashier: {}", doc.cashier_name),
        &format!("Pay: {}", doc.payment_method),
        cols,
    );
    b.separator('-', cols);

    for item in &doc.items {
        let item_title = format!("{}x {}", fmt_qty_clean(item.quantity), item.product_name);
        let item_total = format!("{} {}", fmt_money(item.line_total), doc.currency_symbol);
        b.left_right(&item_title, &item_total, cols);
        for m in &item.modifiers {
            let trimmed = m.trim();
            if !trimmed.is_empty() {
                b.line(&format!("   + {trimmed}"));
            }
        }
        if let Some(note) = item
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            b.line(&format!("   -> {note}"));
        }
    }

    b.separator('-', cols);
    b.left_right(
        "Subtotal",
        &format!("{} {}", fmt_money(doc.subtotal), doc.currency_symbol),
        cols,
    );

    if doc.discount > Decimal::ZERO {
        b.left_right(
            "Discount",
            &format!("-{} {}", fmt_money(doc.discount), doc.currency_symbol),
            cols,
        );
    }
    if doc.tax_amount > Decimal::ZERO {
        b.left_right(
            &format!("Tax ({}%)", fmt_money(doc.tax_rate)),
            &format!("{} {}", fmt_money(doc.tax_amount), doc.currency_symbol),
            cols,
        );
    }
    if doc.service_charge > Decimal::ZERO {
        b.left_right(
            "Service Charge",
            &format!("{} {}", fmt_money(doc.service_charge), doc.currency_symbol),
            cols,
        );
    }

    b.separator('=', cols)
        .bold(true)
        .size(TextSize::DoubleHeight)
        .left_right(
            "TOTAL",
            &format!("{} {}", fmt_money(doc.final_amount), doc.currency_symbol),
            cols,
        )
        .size(TextSize::Normal)
        .bold(false);

    let rc = &doc.template.receipt_columns;
    if rc.show_amount_paid {
        let paid = doc.amount_paid.unwrap_or(doc.final_amount);
        b.left_right(
            "Paid",
            &format!("{} {}", fmt_money(paid), doc.currency_symbol),
            cols,
        );
    }
    if rc.show_change_amount {
        let change = doc.change_amount.unwrap_or(Decimal::ZERO);
        b.left_right(
            "Change",
            &format!("{} {}", fmt_money(change), doc.currency_symbol),
            cols,
        );
    }

    if !doc.qr_code_url.trim().is_empty() {
        b.empty_line()
            .align(Align::Center)
            .qr_code(&doc.qr_code_url, 5);
    }

    if !doc.receipt_footer.trim().is_empty() {
        b.empty_line()
            .align(Align::Center)
            .line(&doc.receipt_footer);
    }

    b.feed(3);
    let should_open_drawer = force_open_drawer.unwrap_or(profile.open_cash_drawer);
    if should_open_drawer {
        b.open_cash_drawer();
    }
    if profile.auto_cut {
        b.cut_partial();
    }

    let (escpos_bytes, preview_text) = b.into_parts();
    let html_document = Some(build_receipt_html_with_layout(doc, &profile.layout));
    RenderedPrintJob {
        escpos_bytes,
        preview_text,
        html_document,
    }
}

/// Renders a kitchen prep ticket grouped by product category (never triggers cash drawer).
pub fn build_kitchen_ticket_escpos(
    doc: &KitchenTicketDocument,
    profile: &PrinterProfile,
) -> RenderedPrintJob {
    let cols = columns_for_paper_width(profile.paper_width_mm);
    let mut b = EscPosBuilder::new();
    b.init().codepage(profile.codepage);

    let ticket_num = doc
        .daily_order_number
        .map(|n| format!("#{n}"))
        .unwrap_or_else(|| format!("#{}", doc.order_id));

    b.align(Align::Center)
        .bold(true)
        .size(TextSize::DoubleBoth)
        .line(&format!("KITCHEN {ticket_num}"))
        .size(TextSize::Normal)
        .bold(false)
        .line(&doc.branch_name)
        .separator('=', cols);

    b.align(Align::Left);
    let context = match doc.table_number {
        Some(tbl) => format!("Type: {} | Table #{tbl}", doc.order_type),
        None => format!("Type: {}", doc.order_type),
    };
    b.left_right(&context, &doc.created_at_display, cols);

    if let Some(cust) = doc
        .customer_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        b.line(&format!("Customer: {cust}"));
    }
    b.separator('-', cols);

    let mut grouped: BTreeMap<String, Vec<&KitchenTicketLineItem>> = BTreeMap::new();
    for item in &doc.items {
        grouped
            .entry(item.category_name.clone())
            .or_default()
            .push(item);
    }

    for (category, items) in grouped {
        b.bold(true).line(&format!("[{category}]")).bold(false);
        for item in items {
            let variant = item
                .variant_size
                .as_deref()
                .filter(|s| !s.trim().is_empty() && *s != "قياسي")
                .map(|s| format!(" ({s})"))
                .unwrap_or_default();
            b.size(TextSize::DoubleHeight)
                .bold(true)
                .line(&format!(
                    "{}x {}{}",
                    fmt_qty_clean(item.quantity),
                    item.product_name,
                    variant
                ))
                .size(TextSize::Normal)
                .bold(false);
            for m in &item.modifiers {
                let trimmed = m.trim();
                if !trimmed.is_empty() {
                    b.bold(true).line(&format!("   + {trimmed}")).bold(false);
                }
            }
            if let Some(note) = item.notes.as_deref().filter(|s| !s.trim().is_empty()) {
                b.line(&format!("   -> {note}"));
            }
        }
        b.empty_line();
    }

    if let Some(note) = doc.notes.as_deref().filter(|s| !s.trim().is_empty()) {
        b.separator('-', cols)
            .bold(true)
            .line(&format!("ORDER NOTE: {note}"))
            .bold(false);
    }

    b.separator('=', cols).feed(3);
    if profile.auto_cut {
        b.cut_partial();
    }

    let (escpos_bytes, preview_text) = b.into_parts();
    let html_document = Some(build_kitchen_ticket_html_with_layout(doc, &profile.layout));
    RenderedPrintJob {
        escpos_bytes,
        preview_text,
        html_document,
    }
}

/// Renders a calibration and hardware verification slip for testing thermal printers.
pub fn build_test_slip_escpos(
    profile: &PrinterProfile,
    connection_label: &str,
    cafe_name: &str,
    branch_name: &str,
    timestamp_display: &str,
) -> RenderedPrintJob {
    let cols = columns_for_paper_width(profile.paper_width_mm);
    let mut b = EscPosBuilder::new();
    b.init().codepage(profile.codepage);

    b.align(Align::Center)
        .bold(true)
        .size(TextSize::DoubleBoth)
        .line("INJEZLY PRINTER TEST")
        .size(TextSize::Normal)
        .bold(false)
        .line(cafe_name)
        .line(branch_name)
        .separator('=', cols);

    b.align(Align::Left);
    b.left_right("Printer:", &profile.name, cols);
    b.left_right("Transport:", connection_label, cols);
    b.left_right(
        "Roll Width:",
        &format!("{}mm ({cols} cols)", profile.paper_width_mm),
        cols,
    );
    b.left_right("Copies:", &profile.copies.to_string(), cols);
    b.left_right("Time:", timestamp_display, cols);
    b.separator('-', cols);

    let ruler: String = (0..cols)
        .map(|i| char::from(b'0' + ((i + 1) % 10) as u8))
        .collect();
    b.line(&ruler).separator('=', cols).feed(3);

    if profile.auto_cut {
        b.cut_partial();
    }

    let (escpos_bytes, preview_text) = b.into_parts();
    let html_document = Some(build_test_slip_html(
        profile,
        connection_label,
        cafe_name,
        branch_name,
        timestamp_display,
    ));
    RenderedPrintJob {
        escpos_bytes,
        preview_text,
        html_document,
    }
}

/// Builds a standalone ESC/POS command buffer that opens the cash drawer without feeding paper.
pub fn build_cash_drawer_kick() -> RenderedPrintJob {
    let mut b = EscPosBuilder::new();
    b.init().open_cash_drawer();
    let (escpos_bytes, preview_text) = b.into_parts();
    RenderedPrintJob {
        escpos_bytes,
        preview_text,
        html_document: None,
    }
}

/// Renders a Cashier Shift report in ESC/POS fallback text + calibrated Thermal or A4 HTML/CSS.
pub fn render_shift_report(
    doc: &ShiftReportDocument,
    profile: &PrinterProfile,
) -> RenderedPrintJob {
    let cols = columns_for_paper_width(profile.paper_width_mm);
    let mut b = EscPosBuilder::new();
    b.init().codepage(profile.codepage);

    b.align(Align::Center)
        .bold(true)
        .size(TextSize::DoubleBoth)
        .line(&format!("SHIFT #{}", doc.shift_id))
        .size(TextSize::Normal)
        .bold(false)
        .line(&doc.cafe_name)
        .line(&doc.branch_name)
        .separator('=', cols);

    b.align(Align::Left);
    b.left_right("Cashier:", &doc.cashier_name, cols);
    b.left_right("Status:", &doc.status, cols);
    b.left_right("Opened:", &doc.opened_at_display, cols);
    if let Some(closed) = doc.closed_at_display.as_deref() {
        b.left_right("Closed:", closed, cols);
    }
    b.separator('-', cols);
    b.left_right("Opening Cash:", &fmt_money(doc.opening_cash), cols);
    b.left_right("Cash Sales:", &fmt_money(doc.cash_sales), cols);
    b.left_right("Expected Cash:", &fmt_money(doc.expected_cash), cols);
    if let Some(actual) = doc.closing_cash {
        b.left_right("Actual Cash:", &fmt_money(actual), cols);
        b.left_right("Variance:", &fmt_money(doc.cash_variance), cols);
    }
    b.separator('-', cols);
    b.left_right("Card Sales:", &fmt_money(doc.card_sales), cols);
    b.left_right("Transfer:", &fmt_money(doc.bank_transfer_sales), cols);
    b.left_right("Other:", &fmt_money(doc.other_sales), cols);
    b.left_right("Discounts:", &fmt_money(doc.total_discounts), cols);
    b.left_right("Net Sales:", &fmt_money(doc.net_sales), cols);
    b.left_right("Invoices:", &doc.completed_invoices.to_string(), cols);
    b.separator('=', cols).feed(3);

    if profile.auto_cut {
        b.cut_partial();
    }

    let (escpos_bytes, preview_text) = b.into_parts();
    let html_document = Some(build_shift_report_html_with_layout(doc, &profile.layout));
    RenderedPrintJob {
        escpos_bytes,
        preview_text,
        html_document,
    }
}
