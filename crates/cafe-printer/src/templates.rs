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

pub const DEFAULT_QR_CODE_URL: &str = "https://injezly.com/";

fn default_true_bool() -> bool {
    true
}

fn default_false_bool() -> bool {
    false
}

fn default_qr_label() -> String {
    "امسح الـ QR Code".to_string()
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
    28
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

fn default_modifiers_display_mode() -> String {
    "all".to_string()
}

pub fn is_paid_modifier_label(label: &str) -> bool {
    let mut rest = label;
    while let Some(idx) = rest.find("(+") {
        let after = &rest[idx + 2..];
        if let Some(end) = after.find(')') {
            let num_part = after[..end].trim().replace(',', ".");
            if let Ok(val) = num_part.parse::<f64>() {
                if val > 0.0 {
                    return true;
                }
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    false
}

pub fn filter_receipt_modifiers<'a>(modifiers: &'a [String], mode: &str) -> Vec<&'a str> {
    let norm = mode.trim();
    if norm == "none" {
        return Vec::new();
    }
    modifiers
        .iter()
        .map(|m| m.trim())
        .filter(|m| !m.is_empty())
        .filter(|m| norm != "paid_only" || is_paid_modifier_label(m))
        .collect()
}

/// Consolidates identical visible line items on customer receipts (after applying
/// modifier visibility and item note visibility). Kitchen tickets stay unmerged.
pub fn consolidate_receipt_items(
    items: &[ReceiptLineItem],
    rc: &ReceiptColumnsConfig,
) -> Vec<ReceiptLineItem> {
    let mut merged: Vec<ReceiptLineItem> = Vec::with_capacity(items.len());
    let mut index_by_key: std::collections::HashMap<
        (String, Decimal, Vec<String>, Option<String>),
        usize,
    > = std::collections::HashMap::new();

    for item in items {
        let visible_mods: Vec<String> =
            filter_receipt_modifiers(&item.modifiers, &rc.modifiers_display_mode)
                .into_iter()
                .map(str::to_string)
                .collect();
        let visible_note: Option<String> = if rc.show_item_notes {
            item.notes
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        } else {
            None
        };
        let key = (
            item.product_name.trim().to_string(),
            item.unit_price.normalize(),
            visible_mods.clone(),
            visible_note.clone(),
        );

        if let Some(&idx) = index_by_key.get(&key) {
            merged[idx].quantity += item.quantity;
            merged[idx].line_total += item.line_total;
        } else {
            index_by_key.insert(key, merged.len());
            merged.push(ReceiptLineItem {
                product_name: item.product_name.clone(),
                quantity: item.quantity,
                unit_price: item.unit_price,
                line_total: item.line_total,
                notes: visible_note,
                modifiers: visible_mods,
            });
        }
    }

    merged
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
    #[serde(default = "default_modifiers_display_mode")]
    pub modifiers_display_mode: String,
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
            modifiers_display_mode: default_modifiers_display_mode(),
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
            key: "table_number".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "left".to_string(),
        },
        ReceiptDetailSlot {
            key: "waiter_name".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "right".to_string(),
        },
        ReceiptDetailSlot {
            key: "customer_name".to_string(),
            visible: true,
            align: "right".to_string(),
            zone: "right".to_string(),
        },
        ReceiptDetailSlot {
            key: "driver_name".to_string(),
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
            align: "center".to_string(),
            zone: "full".to_string(),
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptCustomFont {
    pub id: String,
    pub name: String,
    pub format: String,
    pub data_url: String,
}

fn default_font_inherit() -> String {
    "inherit".to_string()
}

fn default_font_default() -> String {
    "calibri".to_string()
}

fn default_size_pct_100() -> i32 {
    100
}

fn default_border_style_full() -> String {
    "full".to_string()
}

fn default_border_style_none() -> String {
    "none".to_string()
}

fn default_density_compact() -> String {
    "compact".to_string()
}

fn default_table_width_100() -> i32 {
    100
}

fn default_pad_y_5() -> i32 {
    5
}

fn default_pad_x_6() -> i32 {
    6
}

fn default_margin_y_10() -> i32 {
    10
}

fn default_section_gap_12() -> i32 {
    12
}

fn default_details_row_gap_4() -> i32 {
    4
}

fn default_details_col_gap_10() -> i32 {
    10
}

fn default_totals_label_pct_64() -> i32 {
    64
}

fn default_col_index_8() -> i32 {
    8
}

fn default_col_product_44() -> i32 {
    44
}

fn default_col_qty_12() -> i32 {
    12
}

fn default_col_price_17() -> i32 {
    17
}

fn default_col_total_19() -> i32 {
    19
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptTextStyle {
    #[serde(default = "default_font_inherit")]
    pub font_family: String,
    #[serde(default = "default_size_pct_100")]
    pub size_pct: i32,
    #[serde(default)]
    pub font_weight: i32,
}

impl Default for ReceiptTextStyle {
    fn default() -> Self {
        Self {
            font_family: default_font_inherit(),
            size_pct: 100,
            font_weight: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptTypographyConfig {
    #[serde(default = "default_font_default")]
    pub global_font: String,
    #[serde(default)]
    pub header_title: ReceiptTextStyle,
    #[serde(default)]
    pub invoice_title: ReceiptTextStyle,
    #[serde(default)]
    pub header_sub: ReceiptTextStyle,
    #[serde(default)]
    pub details: ReceiptTextStyle,
    #[serde(default)]
    pub table_header: ReceiptTextStyle,
    #[serde(default)]
    pub table_body: ReceiptTextStyle,
    #[serde(default)]
    pub totals: ReceiptTextStyle,
    #[serde(default)]
    pub footer: ReceiptTextStyle,
}

impl Default for ReceiptTypographyConfig {
    fn default() -> Self {
        Self {
            global_font: default_font_default(),
            header_title: ReceiptTextStyle::default(),
            invoice_title: ReceiptTextStyle::default(),
            header_sub: ReceiptTextStyle::default(),
            details: ReceiptTextStyle::default(),
            table_header: ReceiptTextStyle::default(),
            table_body: ReceiptTextStyle::default(),
            totals: ReceiptTextStyle::default(),
            footer: ReceiptTextStyle::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TableSectionStyle {
    #[serde(default = "default_table_width_100")]
    pub width_pct: i32,
    #[serde(default = "default_pad_y_5")]
    pub cell_pad_y_tenths_mm: i32,
    #[serde(default = "default_pad_x_6")]
    pub cell_pad_x_tenths_mm: i32,
    #[serde(default = "default_margin_y_10")]
    pub margin_y_tenths_mm: i32,
    #[serde(default = "default_border_style_full")]
    pub border_style: String,
}

impl Default for TableSectionStyle {
    fn default() -> Self {
        Self {
            width_pct: 100,
            cell_pad_y_tenths_mm: 5,
            cell_pad_x_tenths_mm: 6,
            margin_y_tenths_mm: 10,
            border_style: default_border_style_full(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptColumnWidths {
    #[serde(default = "default_col_index_8")]
    pub index_pct: i32,
    #[serde(default = "default_col_product_44")]
    pub product_pct: i32,
    #[serde(default = "default_col_qty_12")]
    pub quantity_pct: i32,
    #[serde(default = "default_col_price_17")]
    pub unit_price_pct: i32,
    #[serde(default = "default_col_total_19")]
    pub line_total_pct: i32,
}

impl Default for ReceiptColumnWidths {
    fn default() -> Self {
        Self {
            index_pct: 8,
            product_pct: 44,
            quantity_pct: 12,
            unit_price_pct: 17,
            line_total_pct: 19,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReceiptTablesConfig {
    #[serde(default = "default_density_compact")]
    pub density_preset: String,
    #[serde(default = "default_section_gap_12")]
    pub global_section_gap_tenths_mm: i32,
    #[serde(default = "default_details_row_gap_4")]
    pub details_row_gap_tenths_mm: i32,
    #[serde(default = "default_details_col_gap_10")]
    pub details_col_gap_tenths_mm: i32,
    #[serde(default = "default_border_style_none")]
    pub details_border_style: String,
    #[serde(default)]
    pub items_table: TableSectionStyle,
    #[serde(default)]
    pub totals_table: TableSectionStyle,
    #[serde(default = "default_totals_label_pct_64")]
    pub totals_label_pct: i32,
    #[serde(default)]
    pub column_widths: ReceiptColumnWidths,
    #[serde(default)]
    pub kitchen_table: TableSectionStyle,
}

impl Default for ReceiptTablesConfig {
    fn default() -> Self {
        Self {
            density_preset: default_density_compact(),
            global_section_gap_tenths_mm: 12,
            details_row_gap_tenths_mm: 4,
            details_col_gap_tenths_mm: 10,
            details_border_style: default_border_style_none(),
            items_table: TableSectionStyle::default(),
            totals_table: TableSectionStyle {
                width_pct: 100,
                cell_pad_y_tenths_mm: 5,
                cell_pad_x_tenths_mm: 7,
                margin_y_tenths_mm: 8,
                border_style: default_border_style_full(),
            },
            totals_label_pct: 64,
            column_widths: ReceiptColumnWidths::default(),
            kitchen_table: TableSectionStyle::default(),
        }
    }
}

fn is_valid_builtin_font(key: &str) -> bool {
    matches!(
        key,
        "default"
            | "tahoma"
            | "segoe_ui"
            | "arial"
            | "simplified_arabic"
            | "sakkal_majalla"
            | "traditional_arabic"
            | "andalus"
            | "courier_new"
            | "calibri"
    )
}

fn sanitize_font_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 48 {
        return None;
    }
    if trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn sanitize_font_data_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() < 20 || trimmed.len() > 5_500_000 {
        return None;
    }
    if trimmed.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c, '\'' | '"' | '(' | ')' | '<' | '>' | '\\')
    }) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    const ALLOWED_PREFIXES: &[&str] = &[
        "data:font/",
        "data:application/font-",
        "data:application/x-font-",
        "data:application/vnd.ms-fontobject",
        "data:application/octet-stream;base64,",
    ];
    if !lower.contains(";base64,") || !ALLOWED_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return None;
    }
    Some(trimmed.to_string())
}

fn sanitize_font_key(raw: &str, allow_inherit: bool, valid_custom: &[String]) -> String {
    let key = raw.trim();
    if allow_inherit && (key.is_empty() || key == "inherit") {
        return "inherit".to_string();
    }
    if is_valid_builtin_font(key) {
        return key.to_string();
    }
    if let Some(cid) = key.strip_prefix("custom:") {
        if valid_custom.iter().any(|x| x == cid) {
            return format!("custom:{cid}");
        }
    }
    if allow_inherit {
        "inherit".to_string()
    } else {
        "calibri".to_string()
    }
}

fn sanitize_text_style(s: &ReceiptTextStyle, valid_custom: &[String]) -> ReceiptTextStyle {
    let weight = if s.font_weight <= 0 {
        0
    } else {
        (((s.font_weight.clamp(400, 900) + 50) / 100) * 100).clamp(400, 900)
    };
    ReceiptTextStyle {
        font_family: sanitize_font_key(&s.font_family, true, valid_custom),
        size_pct: s.size_pct.clamp(65, 180),
        font_weight: weight,
    }
}

fn sanitize_table_style(s: &TableSectionStyle) -> TableSectionStyle {
    let border_style = match s.border_style.trim() {
        "full" | "horizontal" | "dashed" | "none" => s.border_style.trim().to_string(),
        _ => "full".to_string(),
    };
    TableSectionStyle {
        width_pct: s.width_pct.clamp(60, 100),
        cell_pad_y_tenths_mm: s.cell_pad_y_tenths_mm.clamp(1, 30),
        cell_pad_x_tenths_mm: s.cell_pad_x_tenths_mm.clamp(1, 30),
        margin_y_tenths_mm: s.margin_y_tenths_mm.clamp(0, 40),
        border_style,
    }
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
    #[serde(default)]
    pub custom_fonts: Vec<ReceiptCustomFont>,
    #[serde(default)]
    pub typography: ReceiptTypographyConfig,
    #[serde(default)]
    pub tables: ReceiptTablesConfig,
    #[serde(default = "default_true_bool")]
    pub show_footer_branch_address: bool,
    #[serde(default = "default_true_bool")]
    pub show_footer_branch_phone: bool,
    #[serde(default = "default_true_bool")]
    pub show_footer_message: bool,
    #[serde(default)]
    pub custom_branch_address: String,
    #[serde(default)]
    pub custom_branch_phone: String,
    #[serde(default = "default_qr_label")]
    pub qr_label: String,
    #[serde(default = "default_false_bool")]
    pub show_kitchen_footer_note: bool,
    #[serde(default)]
    pub kitchen_footer_note: String,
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
            custom_fonts: Vec::new(),
            typography: ReceiptTypographyConfig::default(),
            tables: ReceiptTablesConfig::default(),
            show_footer_branch_address: true,
            show_footer_branch_phone: true,
            show_footer_message: true,
            custom_branch_address: String::new(),
            custom_branch_phone: String::new(),
            qr_label: default_qr_label(),
            show_kitchen_footer_note: false,
            kitchen_footer_note: String::new(),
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
            if key == "table_or_waiter" {
                if seen_detail.insert("table_number".to_string()) {
                    detail_blocks.push(ReceiptDetailSlot {
                        key: "table_number".to_string(),
                        visible: slot.visible,
                        align: norm_align(&slot.align, "right"),
                        zone: norm_zone(&slot.zone, "left"),
                    });
                }
                if seen_detail.insert("waiter_name".to_string()) {
                    detail_blocks.push(ReceiptDetailSlot {
                        key: "waiter_name".to_string(),
                        visible: slot.visible,
                        align: "right".to_string(),
                        zone: "right".to_string(),
                    });
                }
                continue;
            }
            if matches!(
                key,
                "date"
                    | "time"
                    | "cashier"
                    | "branch"
                    | "order_type"
                    | "table_number"
                    | "waiter_name"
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
        receipt_columns.modifiers_display_mode = match receipt_columns.modifiers_display_mode.trim()
        {
            "all" | "paid_only" | "none" => {
                receipt_columns.modifiers_display_mode.trim().to_string()
            }
            _ => "all".to_string(),
        };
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

        let mut custom_fonts = Vec::new();
        let mut seen_fonts = std::collections::BTreeSet::new();
        for f in &self.custom_fonts {
            if custom_fonts.len() >= 6 {
                break;
            }
            let Some(id) = sanitize_font_id(&f.id) else {
                continue;
            };
            let name = f.name.trim().chars().take(60).collect::<String>();
            if name.is_empty() {
                continue;
            }
            let format = match f.format.trim().to_ascii_lowercase().as_str() {
                "truetype" | "ttf" => "truetype".to_string(),
                "opentype" | "otf" => "opentype".to_string(),
                "woff" => "woff".to_string(),
                "woff2" => "woff2".to_string(),
                _ => continue,
            };
            let Some(data_url) = sanitize_font_data_url(&f.data_url) else {
                continue;
            };
            if seen_fonts.insert(id.clone()) {
                custom_fonts.push(ReceiptCustomFont {
                    id,
                    name,
                    format,
                    data_url,
                });
            }
        }
        let valid_custom_ids: Vec<String> = custom_fonts.iter().map(|f| f.id.clone()).collect();

        let typography = ReceiptTypographyConfig {
            global_font: sanitize_font_key(&self.typography.global_font, false, &valid_custom_ids),
            header_title: sanitize_text_style(&self.typography.header_title, &valid_custom_ids),
            invoice_title: sanitize_text_style(&self.typography.invoice_title, &valid_custom_ids),
            header_sub: sanitize_text_style(&self.typography.header_sub, &valid_custom_ids),
            details: sanitize_text_style(&self.typography.details, &valid_custom_ids),
            table_header: sanitize_text_style(&self.typography.table_header, &valid_custom_ids),
            table_body: sanitize_text_style(&self.typography.table_body, &valid_custom_ids),
            totals: sanitize_text_style(&self.typography.totals, &valid_custom_ids),
            footer: sanitize_text_style(&self.typography.footer, &valid_custom_ids),
        };

        let density_preset = match self.tables.density_preset.trim() {
            "ultra_compact" | "compact" | "balanced" | "spacious" | "custom" => {
                self.tables.density_preset.trim().to_string()
            }
            _ => "compact".to_string(),
        };
        let details_border_style = match self.tables.details_border_style.trim() {
            "none" | "bottom" | "box" | "dashed_box" => {
                self.tables.details_border_style.trim().to_string()
            }
            _ => "none".to_string(),
        };
        let cw = &self.tables.column_widths;
        let tables = ReceiptTablesConfig {
            density_preset,
            global_section_gap_tenths_mm: self.tables.global_section_gap_tenths_mm.clamp(2, 40),
            details_row_gap_tenths_mm: self.tables.details_row_gap_tenths_mm.clamp(1, 25),
            details_col_gap_tenths_mm: self.tables.details_col_gap_tenths_mm.clamp(2, 30),
            details_border_style,
            items_table: sanitize_table_style(&self.tables.items_table),
            totals_table: sanitize_table_style(&self.tables.totals_table),
            totals_label_pct: self.tables.totals_label_pct.clamp(40, 80),
            column_widths: ReceiptColumnWidths {
                index_pct: cw.index_pct.clamp(4, 25),
                product_pct: cw.product_pct.clamp(20, 75),
                quantity_pct: cw.quantity_pct.clamp(6, 30),
                unit_price_pct: cw.unit_price_pct.clamp(8, 35),
                line_total_pct: cw.line_total_pct.clamp(10, 35),
            },
            kitchen_table: sanitize_table_style(&self.tables.kitchen_table),
        };

        let cap_text =
            |s: &str, max_chars: usize| -> String { s.trim().chars().take(max_chars).collect() };

        Self {
            show_logo: self.show_logo,
            show_qr: self.show_qr,
            qr_size_mm: self.qr_size_mm.clamp(12, 55),
            header_blocks,
            detail_blocks,
            receipt_columns,
            kitchen_columns,
            custom_fonts,
            typography,
            tables,
            show_footer_branch_address: self.show_footer_branch_address,
            show_footer_branch_phone: self.show_footer_branch_phone,
            show_footer_message: self.show_footer_message,
            custom_branch_address: cap_text(&self.custom_branch_address, 240),
            custom_branch_phone: cap_text(&self.custom_branch_phone, 80),
            qr_label: cap_text(&self.qr_label, 120),
            show_kitchen_footer_note: self.show_kitchen_footer_note,
            kitchen_footer_note: cap_text(&self.kitchen_footer_note, 240),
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
    pub lang: String,
}

#[derive(Debug, Clone)]
pub struct KitchenTicketLineItem {
    pub category_name: String,
    pub product_name: String,
    pub variant_size: Option<String>,
    pub quantity: Decimal,
    pub notes: Option<String>,
    pub modifiers: Vec<String>,
    pub is_new: bool,
    pub is_already_done: bool,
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
    pub is_modified: bool,
    pub items: Vec<KitchenTicketLineItem>,
    pub template: PrintTemplateSettings,
    pub lang: String,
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
    pub lang: String,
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

    let rc_sanitized = doc.template.sanitized().receipt_columns;
    let visible_items = consolidate_receipt_items(&doc.items, &rc_sanitized);
    for item in &visible_items {
        let item_title = format!("{}x {}", fmt_qty_clean(item.quantity), item.product_name);
        let item_total = format!("{} {}", fmt_money(item.line_total), doc.currency_symbol);
        b.left_right(&item_title, &item_total, cols);
        for m in &item.modifiers {
            b.line(&format!("   + {m}"));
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

    if doc.template.show_qr {
        let qr_payload = if doc.qr_code_url.trim().is_empty() {
            DEFAULT_QR_CODE_URL
        } else {
            doc.qr_code_url.trim()
        };
        b.empty_line().align(Align::Center).qr_code(qr_payload, 5);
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

    if doc.is_modified {
        b.bold(true)
            .line("*** MODIFIED ORDER — NEW ITEMS ***")
            .bold(false);
    }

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
            let marker = if item.is_new {
                "[NEW] "
            } else if item.is_already_done {
                "(DONE) "
            } else {
                ""
            };
            b.size(TextSize::DoubleHeight)
                .bold(true)
                .line(&format!(
                    "{marker}{}x {}{}",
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
