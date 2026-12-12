//! ESC/POS slip and ticket templates for receipts, kitchen display tickets, and test prints.

use crate::driver_profile::PrinterLayoutSettings;
use crate::escpos::{columns_for_paper_width, Align, EscPosBuilder, TextSize};
use crate::html_templates::{
    build_kitchen_ticket_html_with_layout, build_receipt_html_with_layout,
    build_shift_report_html_with_layout, build_test_slip_html,
};
use rust_decimal::Decimal;
use std::collections::BTreeMap;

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
    pub quantity: i32,
    pub unit_price: Decimal,
    pub line_total: Decimal,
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
    pub currency_symbol: String,
    pub receipt_footer: String,
    pub qr_code_url: String,
    pub items: Vec<ReceiptLineItem>,
}

#[derive(Debug, Clone)]
pub struct KitchenTicketLineItem {
    pub category_name: String,
    pub product_name: String,
    pub variant_size: Option<String>,
    pub quantity: i32,
    pub notes: Option<String>,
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
    pub quantity_sold: i64,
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
        let item_title = format!("{}x {}", item.quantity, item.product_name);
        let item_total = format!("{} {}", fmt_money(item.line_total), doc.currency_symbol);
        b.left_right(&item_title, &item_total, cols);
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
                    item.quantity, item.product_name, variant
                ))
                .size(TextSize::Normal)
                .bold(false);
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
