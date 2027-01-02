//! Faithful HTML/CSS receipt and kitchen ticket templates matching the legacy Injezly Cafe layout
//! and exact millimeter print measurements (80mm and 58mm thermal rolls).

use crate::driver_profile::PrinterLayoutSettings;
use crate::templates::{
    consolidate_receipt_items, KitchenTicketDocument, KitchenTicketLineItem, PrintTemplateSettings,
    PrinterProfile, ReceiptCustomFont, ReceiptDocument, ReceiptLineItem, ReceiptTextStyle,
    ShiftReportDocument, TableSectionStyle, DEFAULT_QR_CODE_URL,
};
use rust_decimal::Decimal;
use std::fmt::Write as _;

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_html_nl2br(raw: &str) -> String {
    escape_html(raw).replace("\r\n", "\n").replace('\n', "<br>")
}

fn sanitize_logo_src(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 6_000_000 {
        return None;
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '('))
    {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    const SAFE_DATA_IMAGE_PREFIXES: &[&str] = &[
        "data:image/png;",
        "data:image/jpeg;",
        "data:image/jpg;",
        "data:image/webp;",
        "data:image/gif;",
        "data:image/bmp;",
        "data:image/x-icon;",
    ];
    if lower.starts_with("data:") {
        if SAFE_DATA_IMAGE_PREFIXES
            .iter()
            .any(|prefix| lower.starts_with(prefix))
        {
            return Some(trimmed);
        }
        return None;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") || trimmed.starts_with('/') {
        let path_part = lower.split(['?', '#']).next().unwrap_or(&lower);
        if path_part.ends_with(".svg") || path_part.ends_with(".svgz") {
            return None;
        }
        return Some(trimmed);
    }
    None
}

fn logo_height_mm(logo_size: &str, is_58: bool) -> &'static str {
    if is_58 {
        match logo_size.trim() {
            "large" => "19mm",
            "medium" => "15mm",
            _ => "12mm",
        }
    } else {
        match logo_size.trim() {
            "large" => "25mm",
            "medium" => "19mm",
            _ => "15mm",
        }
    }
}

fn fmt_money(val: Decimal) -> String {
    format!("{:.2}", val)
}

fn payment_method_ar(method: &str) -> &str {
    match method.trim() {
        "cash" => "نقد",
        "credit_card" => "بطاقة ائتمان",
        "bank_transfer" => "تحويل بنكي",
        "wallet" => "محفظة إلكترونية",
        "instapay" => "إنستاباي",
        "vodafone_cash" => "فودافون كاش",
        "other" => "أخرى",
        other => other,
    }
}

fn payment_method_en(method: &str) -> &str {
    match method.trim() {
        "cash" => "Cash",
        "credit_card" => "Credit Card",
        "bank_transfer" => "Bank Transfer",
        "wallet" => "Digital Wallet",
        "instapay" => "InstaPay",
        "vodafone_cash" => "Vodafone Cash",
        "other" => "Other",
        other => other,
    }
}

fn order_status_ar(status: &str) -> &str {
    match status.trim() {
        "pending" => "قيد الانتظار",
        "preparing" => "قيد التحضير",
        "ready" => "جاهز للتسليم",
        "out_for_delivery" => "في الطريق",
        "delivered" => "تم التسليم",
        "completed" => "مكتمل",
        "cancelled" => "ملغي",
        other => other,
    }
}

fn order_status_en(status: &str) -> &str {
    match status.trim() {
        "pending" => "Pending",
        "preparing" => "Preparing",
        "ready" => "Ready",
        "out_for_delivery" => "Out for Delivery",
        "delivered" => "Delivered",
        "completed" => "Completed",
        "cancelled" => "Cancelled",
        other => other,
    }
}

fn order_type_en(order_type: &str) -> &str {
    match order_type.trim() {
        "dine_in" => "Dine-in",
        "delivery" => "Delivery",
        "takeaway" => "Takeaway",
        other => other,
    }
}

fn render_qr_svg(payload: &str) -> Option<String> {
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return None;
    }
    qrcode::QrCode::new(trimmed.as_bytes()).ok().map(|code| {
        code.render::<qrcode::render::svg::Color<'_>>()
            .min_dimensions(140, 140)
            .dark_color(qrcode::render::svg::Color("#000000"))
            .light_color(qrcode::render::svg::Color("#ffffff"))
            .build()
    })
}

fn align_css_class(align: &str) -> &'static str {
    match align.trim() {
        "left" => "align-left",
        "right" => "align-right",
        _ => "align-center",
    }
}

fn align_justify_class(align: &str) -> &'static str {
    match align.trim() {
        "left" => "row-align-left",
        "center" => "row-align-center",
        _ => "row-align-right",
    }
}

fn builtin_font_stack(key: &str) -> &'static str {
    match key.trim() {
        "tahoma" => "'Tahoma', 'Arial', sans-serif",
        "segoe_ui" => "'Segoe UI', 'Tahoma', 'Arial', sans-serif",
        "arial" => "'Arial', 'Tahoma', 'DejaVu Sans', sans-serif",
        "simplified_arabic" => "'Simplified Arabic', 'Traditional Arabic', 'Tahoma', sans-serif",
        "sakkal_majalla" => "'Sakkal Majalla', 'Segoe UI', 'Tahoma', sans-serif",
        "traditional_arabic" => "'Traditional Arabic', 'Simplified Arabic', 'Tahoma', serif",
        "andalus" => "'Andalus', 'Traditional Arabic', 'Tahoma', serif",
        "courier_new" => "'Courier New', 'DejaVu Sans Mono', monospace",
        "calibri" => "'Calibri', 'Segoe UI', 'Tahoma', 'Arial', sans-serif",
        _ => "'Calibri', 'Segoe UI', 'Tahoma', 'Arial', sans-serif",
    }
}

fn resolve_font_stack(key: &str, global_stack: &str, custom_fonts: &[ReceiptCustomFont]) -> String {
    let trimmed = key.trim();
    if trimmed.is_empty() || trimmed == "inherit" {
        return global_stack.to_string();
    }
    if let Some(cid) = trimmed.strip_prefix("custom:") {
        if custom_fonts.iter().any(|f| f.id == cid) {
            return format!("'InjezlyCustom_{cid}', Tahoma, Arial, sans-serif");
        }
        return global_stack.to_string();
    }
    builtin_font_stack(trimmed).to_string()
}

fn is_safe_font_data_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.len() < 20 || trimmed.len() > 5_500_000 {
        return false;
    }
    if trimmed.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c, '\'' | '"' | '(' | ')' | '<' | '>' | '\\')
    }) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    const ALLOWED_PREFIXES: &[&str] = &[
        "data:font/",
        "data:application/font-",
        "data:application/x-font-",
        "data:application/vnd.ms-fontobject",
        "data:application/octet-stream;base64,",
    ];
    lower.contains(";base64,") && ALLOWED_PREFIXES.iter().any(|p| lower.starts_with(p))
}

fn format_font_faces(custom_fonts: &[ReceiptCustomFont]) -> String {
    let mut out = String::new();
    for f in custom_fonts {
        let id = f.id.trim();
        let valid_id = !id.is_empty()
            && id.len() <= 48
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !valid_id {
            continue;
        }
        let format = match f.format.trim().to_ascii_lowercase().as_str() {
            "truetype" => "truetype",
            "opentype" => "opentype",
            "woff" => "woff",
            "woff2" => "woff2",
            _ => continue,
        };
        if !is_safe_font_data_url(&f.data_url) {
            continue;
        }
        let _ = writeln!(
            out,
            "@font-face {{ font-family: 'InjezlyCustom_{id}'; src: url('{}') format('{format}'); font-display: block; }}",
            f.data_url.trim()
        );
    }
    out
}

fn format_text_css_props(
    style: &ReceiptTextStyle,
    base_px: f64,
    default_weight: i32,
    global_stack: &str,
    custom_fonts: &[ReceiptCustomFont],
) -> String {
    let family = resolve_font_stack(&style.font_family, global_stack, custom_fonts);
    let px = base_px * (f64::from(style.size_pct.clamp(65, 180)) / 100.0);
    let weight = if style.font_weight > 0 {
        style.font_weight
    } else {
        default_weight
    };
    format!(
        "font-family: {family} !important;\n    font-size: {px:.2}px !important;\n    font-weight: {weight} !important;"
    )
}

fn format_table_css(selector: &str, style: &TableSectionStyle, border_width_pt: f64) -> String {
    let pad_y = f64::from(style.cell_pad_y_tenths_mm) / 10.0;
    let pad_x = f64::from(style.cell_pad_x_tenths_mm) / 10.0;
    let margin_y = f64::from(style.margin_y_tenths_mm) / 10.0;
    let width_pct = style.width_pct.clamp(60, 100);
    let rule = format!("{border_width_pt:.2}pt solid #000000");
    let dashed_rule = format!("{border_width_pt:.2}pt dashed #000000");

    let border_css = match style.border_style.as_str() {
        "horizontal" => format!(
            "border-top: {rule} !important;\n    border-bottom: {rule} !important;\n    border-left: none !important;\n    border-right: none !important;"
        ),
        "dashed" => format!(
            "border-top: {dashed_rule} !important;\n    border-bottom: {dashed_rule} !important;\n    border-left: none !important;\n    border-right: none !important;"
        ),
        "none" => "border: none !important;".to_string(),
        _ => format!("border: {rule} !important;"),
    };

    format!(
        "{selector} {{\n    width: {width_pct}% !important;\n    margin: {margin_y:.2}mm auto !important;\n}}\n{selector} th, {selector} td {{\n    padding: {pad_y:.2}mm {pad_x:.2}mm !important;\n    {border_css}\n}}"
    )
}

fn render_thermal_css(
    layout: &PrinterLayoutSettings,
    logo_height: &str,
    tmpl: &PrintTemplateSettings,
) -> String {
    let l = layout.sanitized();
    let t = tmpl.sanitized();
    let is_compact = l.printable_width_mm <= 54 || l.paper_width_mm <= 58;
    let is_a4 = l.paper_width_mm >= 200;

    let base = f64::from(l.font_size_px);
    let body_weight = l.font_weight;
    let strong_weight = (l.font_weight + 100).min(900);
    let border_rule = format!("{:.2}pt solid #000000", l.border_width_pt);
    let dashed_rule = format!("{:.2}pt dashed #000000", l.border_width_pt);
    let line_height = format!("{:.2}", f64::from(l.line_height_pct) / 100.0);
    let cell_pad = if is_compact {
        "0.45mm 0.55mm"
    } else {
        "0.5mm 0.65mm"
    };
    let clamped_qr = t.qr_size_mm.clamp(12, l.printable_width_mm.max(12));
    let qr_size = format!("{clamped_qr}mm");
    let printable_mm = l.printable_width_mm;
    let margin_mm = l.margin_mm;

    let container_padding = if is_a4 {
        "1.5mm".to_string()
    } else {
        format!("1mm {margin_mm}mm")
    };

    let font_faces = format_font_faces(&t.custom_fonts);
    let global_stack = resolve_font_stack(
        &t.typography.global_font,
        builtin_font_stack("calibri"),
        &t.custom_fonts,
    );

    let h2_props = format_text_css_props(
        &t.typography.header_title,
        base * 1.32,
        strong_weight,
        &global_stack,
        &t.custom_fonts,
    );
    let title_props = format_text_css_props(
        &t.typography.invoice_title,
        base * 1.15,
        strong_weight,
        &global_stack,
        &t.custom_fonts,
    );
    let header_sub_props = format_text_css_props(
        &t.typography.header_sub,
        base * 0.95,
        body_weight,
        &global_stack,
        &t.custom_fonts,
    );
    let details_props = format_text_css_props(
        &t.typography.details,
        base * 0.94,
        body_weight,
        &global_stack,
        &t.custom_fonts,
    );
    let th_props = format_text_css_props(
        &t.typography.table_header,
        base * 0.92,
        strong_weight,
        &global_stack,
        &t.custom_fonts,
    );
    let td_props = format_text_css_props(
        &t.typography.table_body,
        base * 0.92,
        body_weight,
        &global_stack,
        &t.custom_fonts,
    );
    let totals_props = format_text_css_props(
        &t.typography.totals,
        base * 0.93,
        body_weight,
        &global_stack,
        &t.custom_fonts,
    );
    let footer_props = format_text_css_props(
        &t.typography.footer,
        base * 0.90,
        body_weight,
        &global_stack,
        &t.custom_fonts,
    );
    let brand_px = format!("{:.2}px", base * 0.88);
    let info_px = format!("{:.2}px", base * 0.94);

    let section_gap = f64::from(t.tables.global_section_gap_tenths_mm) / 10.0;
    let details_row_gap = f64::from(t.tables.details_row_gap_tenths_mm) / 10.0;
    let details_col_gap = f64::from(t.tables.details_col_gap_tenths_mm) / 10.0;
    let details_border_css = match t.tables.details_border_style.as_str() {
        "bottom" => {
            format!("border-bottom: {border_rule} !important;\n    padding-bottom: 1mm !important;")
        }
        "box" => format!("border: {border_rule} !important;\n    padding: 1mm !important;"),
        "dashed_box" => format!("border: {dashed_rule} !important;\n    padding: 1mm !important;"),
        _ => "padding-bottom: 0.4mm !important;".to_string(),
    };

    let items_table_css =
        format_table_css(".items-table", &t.tables.items_table, l.border_width_pt);
    let totals_table_css =
        format_table_css(".totals-table", &t.tables.totals_table, l.border_width_pt);
    let kitchen_table_css =
        format_table_css(".kitchen-table", &t.tables.kitchen_table, l.border_width_pt);

    format!(
        r#"{font_faces}@page {{
    margin: 0 !important;
    padding: 0 !important;
}}
* {{
    margin: 0 !important;
    padding: 0 !important;
    box-sizing: border-box !important;
}}
html, body {{
    font-family: {global_stack} !important;
    font-size: {base:.2}px !important;
    font-weight: {body_weight} !important;
    line-height: {line_height} !important;
    color: #000000 !important;
    background: #ffffff !important;
    width: 100% !important;
    direction: rtl !important;
    unicode-bidi: embed !important;
    -webkit-print-color-adjust: exact !important;
    print-color-adjust: exact !important;
}}
.invoice-container {{
    width: {printable_mm}mm !important;
    max-width: 100% !important;
    margin: 0 auto !important;
    padding: {container_padding} !important;
    background: #ffffff !important;
}}
.invoice-header {{
    text-align: center !important;
    margin-bottom: {section_gap:.2}mm !important;
    padding-bottom: 0.8mm !important;
}}
.invoice-header img,
.logo-image {{
    max-height: {logo_height} !important;
    max-width: 100% !important;
    width: auto !important;
    height: auto !important;
    object-fit: contain !important;
    display: block !important;
    margin: 0 auto 1.2mm auto !important;
}}
.invoice-header h2 {{
    {h2_props}
    margin: 0.6mm 0 !important;
    direction: rtl !important;
    color: #000000 !important;
}}
.invoice-header p {{
    {header_sub_props}
    margin: 0.4mm 0 !important;
    direction: rtl !important;
    color: #000000 !important;
}}
.invoice-title {{
    {title_props}
    margin: 0.7mm 0 !important;
    text-align: center !important;
    direction: rtl !important;
    color: #000000 !important;
}}
.invoice-details {{
    margin: {section_gap:.2}mm 0 !important;
    {details_border_css}
}}
.invoice-details .row {{
    display: grid !important;
    grid-template-columns: 1fr 1fr !important;
    gap: {details_col_gap:.2}mm !important;
    margin: 0 !important;
    padding: 0 !important;
}}
.invoice-details .col-6 {{
    margin: 0 !important;
    padding: 0 !important;
}}
.info-row {{
    display: flex !important;
    justify-content: flex-start !important;
    align-items: center !important;
    gap: 0.8mm !important;
    margin: {details_row_gap:.2}mm 0 !important;
    {details_props}
    direction: rtl !important;
    text-align: right !important;
}}
.info-row span:first-child {{
    font-weight: {strong_weight} !important;
    color: #000000 !important;
}}
.table {{
    width: 100% !important;
    table-layout: fixed !important;
    border-collapse: collapse !important;
    margin: {section_gap:.2}mm auto !important;
    word-wrap: break-word !important;
    overflow-wrap: break-word !important;
}}
.table th, .table td {{
    padding: {cell_pad} !important;
    font-size: {info_px} !important;
    border: {border_rule} !important;
    text-align: center !important;
    vertical-align: middle !important;
    font-family: {global_stack} !important;
    font-weight: {body_weight} !important;
    direction: rtl !important;
    color: #000000 !important;
    background-color: #ffffff !important;
    word-wrap: break-word !important;
    overflow-wrap: break-word !important;
}}
.table th {{
    background-color: #ffffff !important;
    font-weight: {strong_weight} !important;
    color: #000000 !important;
}}
{items_table_css}
.items-table thead th {{
    {th_props}
}}
.items-table tbody td {{
    {td_props}
}}
{totals_table_css}
.totals-table th, .totals-table td {{
    {totals_props}
}}
.totals-table tr.total-final th,
.totals-table tr.total-final td {{
    font-weight: {strong_weight} !important;
}}
{kitchen_table_css}
.kitchen-table thead th {{
    {th_props}
}}
.kitchen-table tbody td {{
    {td_props}
}}
.text-start {{
    text-align: right !important;
}}
.text-center {{
    text-align: center !important;
}}
.align-right {{
    text-align: right !important;
}}
.align-center {{
    text-align: center !important;
}}
.align-left {{
    text-align: left !important;
}}
.invoice-header .align-right img,
.invoice-header img.align-right {{
    margin: 0 0 1.2mm auto !important;
}}
.invoice-header .align-left img,
.invoice-header img.align-left {{
    margin: 0 auto 1.2mm 0 !important;
}}
.info-row.row-align-right {{
    justify-content: flex-start !important;
    text-align: right !important;
}}
.info-row.row-align-center {{
    justify-content: center !important;
    text-align: center !important;
}}
.info-row.row-align-left {{
    justify-content: flex-end !important;
    text-align: left !important;
}}
.invoice-details .full-span {{
    grid-column: 1 / -1 !important;
}}
.item-note-sub {{
    font-size: 0.85em !important;
    margin-top: 0.4mm !important;
    opacity: 0.9 !important;
}}
.item-mod-sub {{
    font-size: 0.88em !important;
    margin-top: 0.35mm !important;
    padding-inline-start: 1.5mm !important;
}}
.fw-bold {{
    font-weight: {strong_weight} !important;
}}
.order-notes-box {{
    margin: {section_gap:.2}mm 0 !important;
    padding: 1.2mm !important;
    border: {border_rule} !important;
    font-size: {info_px} !important;
    font-weight: {body_weight} !important;
    color: #000000 !important;
    direction: rtl !important;
    text-align: right !important;
    background: #ffffff !important;
}}
.order-notes-box h6 {{
    font-size: {info_px} !important;
    font-weight: {strong_weight} !important;
    margin-bottom: 0.6mm !important;
}}
.invoice-footer {{
    text-align: center !important;
    margin: {section_gap:.2}mm 0 !important;
    padding: 1mm 0 !important;
    {footer_props}
    color: #000000 !important;
}}
.branch-info {{
    margin-bottom: 1.2mm !important;
    padding-bottom: 1mm !important;
}}
.branch-info p {{
    margin: 0.3mm 0 !important;
    padding: 0 !important;
}}
.invoice-footer > p {{
    margin: 0.8mm 0 !important;
    padding: 0.3mm 0 !important;
    {footer_props}
}}
.qr-code {{
    text-align: center !important;
    margin: 1.8mm 0 !important;
    padding: 0.6mm 0 !important;
}}
.qr-code svg,
.qr-code img {{
    width: {qr_size} !important;
    height: {qr_size} !important;
    max-width: {qr_size} !important;
    max-height: {qr_size} !important;
    margin: 0.8mm auto !important;
    display: block !important;
}}
.qr-code p {{
    {footer_props}
    color: #000000 !important;
    margin-top: 0.6mm !important;
}}
.footer-text {{
    width: 100% !important;
    text-align: center !important;
    font-size: {brand_px} !important;
    font-weight: {body_weight} !important;
    color: #000000 !important;
    margin-top: 1.5mm !important;
    padding: 1.2mm 0 !important;
    background: #ffffff !important;
    letter-spacing: 0.2px !important;
}}
.modified-banner {{
    margin: 1mm 0 !important;
    padding: 1mm 1.5mm !important;
    border: {border_rule} !important;
    text-align: center !important;
    font-weight: 800 !important;
    font-size: {info_px} !important;
    color: #000000 !important;
}}
.kds-new-badge {{
    font-weight: 800 !important;
    font-size: {brand_px} !important;
    margin-inline-start: 1mm !important;
}}
.kds-done-badge {{
    font-weight: 400 !important;
    font-size: {brand_px} !important;
    margin-inline-start: 1mm !important;
}}
tr.kds-row-done td {{
    text-decoration: line-through !important;
    opacity: 0.72 !important;
}}
tr.kds-row-new td {{
    font-weight: 800 !important;
}}"#
    )
}

fn render_colgroup_html(weights: &[i32]) -> String {
    let total: f64 = weights.iter().map(|w| f64::from((*w).max(1))).sum();
    let mut out = String::from("    <colgroup>\n");
    for w in weights {
        let pct = (f64::from((*w).max(1)) * 100.0) / total;
        let _ = writeln!(out, "      <col style=\"width: {pct:.2}%;\" />");
    }
    out.push_str("    </colgroup>\n");
    out
}

/// Renders the exact customer receipt HTML/CSS document using full layout & template calibration settings.
pub fn build_receipt_html_with_layout(
    doc: &ReceiptDocument,
    layout: &PrinterLayoutSettings,
) -> String {
    let is_en = doc.lang.trim().eq_ignore_ascii_case("en");
    let is_58 = layout.printable_width_mm <= 54 || layout.paper_width_mm <= 58;
    let tmpl = doc.template.sanitized();
    let logo_h = logo_height_mm(&doc.logo_size, is_58);
    let css = render_thermal_css(layout, logo_h, &tmpl);
    let css = if is_en {
        css.replace("direction: rtl", "direction: ltr")
            .replace("text-align: right", "text-align: left")
    } else {
        css
    };

    let mut body = String::with_capacity(4096);
    body.push_str("<div class=\"invoice-container\">\n");
    body.push_str("  <div class=\"invoice-header\">\n");

    let effective_address = if !tmpl.custom_branch_address.trim().is_empty() {
        tmpl.custom_branch_address.trim()
    } else {
        doc.branch_address.trim()
    };
    let effective_phone = if !tmpl.custom_branch_phone.trim().is_empty() {
        Some(tmpl.custom_branch_phone.trim())
    } else {
        doc.branch_phone
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
    };

    let mut phone_in_header = false;
    let mut address_in_header = false;

    for block in &tmpl.header_blocks {
        if !block.visible {
            continue;
        }
        let align_cls = align_css_class(&block.align);
        match block.key.as_str() {
            "logo" if tmpl.show_logo => {
                if let Some(logo_src) = sanitize_logo_src(&doc.cafe_logo) {
                    let alt = if is_en {
                        "Cafe Logo"
                    } else {
                        "شعار المقهى"
                    };
                    let _ = writeln!(
                        body,
                        "    <div class=\"{align_cls}\"><img src=\"{}\" alt=\"{alt}\" class=\"logo-image {align_cls}\" /></div>",
                        escape_html(logo_src)
                    );
                }
            }
            "cafe_name" => {
                let _ = writeln!(
                    body,
                    "    <h2 class=\"{align_cls}\">{}</h2>",
                    escape_html(&doc.cafe_name)
                );
            }
            "invoice_title" => {
                body.push_str(&format!("    <div class=\"invoice-title {align_cls}\">"));
                if doc.is_manual_invoice {
                    if is_en {
                        let _ = write!(body, "Invoice #: {}", doc.invoice_id);
                    } else {
                        let _ = write!(body, "رقم الفاتورة: {}", doc.invoice_id);
                    }
                } else if let Some(daily_num) = doc.daily_order_number {
                    if is_en {
                        let _ = write!(body, "Order #: #{daily_num}");
                    } else {
                        let _ = write!(body, "رقم الطلب: #{daily_num}");
                    }
                } else if is_en {
                    let _ = write!(body, "Invoice #: #{}", doc.invoice_id);
                } else {
                    let _ = write!(body, "رقم الفاتورة: #{}", doc.invoice_id);
                }
                body.push_str("</div>\n");
            }
            "branch_name" if !doc.branch_name.trim().is_empty() => {
                let _ = writeln!(
                    body,
                    "    <p class=\"{align_cls}\"><strong>{}</strong></p>",
                    escape_html(&doc.branch_name)
                );
            }
            "branch_phone" => {
                if let Some(phone) = effective_phone {
                    phone_in_header = true;
                    let lbl = if is_en { "Phone:" } else { "هاتف:" };
                    let _ = writeln!(
                        body,
                        "    <p class=\"{align_cls}\">{lbl} {}</p>",
                        escape_html(phone)
                    );
                }
            }
            "branch_address" if !effective_address.is_empty() => {
                address_in_header = true;
                let _ = writeln!(
                    body,
                    "    <p class=\"{align_cls}\">{}</p>",
                    escape_html(effective_address)
                );
            }
            _ => {}
        }
    }
    body.push_str("  </div>\n");

    let mut right_rows: Vec<String> = Vec::new();
    let mut left_rows: Vec<String> = Vec::new();
    let mut full_rows: Vec<String> = Vec::new();

    for slot in &tmpl.detail_blocks {
        if !slot.visible {
            continue;
        }
        let align_cls = align_justify_class(&slot.align);
        let full_cls = if slot.zone == "full" {
            " full-span"
        } else {
            ""
        };
        let row_html: Option<String> = match slot.key.as_str() {
            "date" => Some(format!(
                "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                if is_en { "Date:" } else { "التاريخ :" },
                escape_html(&doc.created_date_display)
            )),
            "time" => Some(format!(
                "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span style=\"direction: ltr;\">{}</span></div>",
                if is_en { "Time:" } else { "الوقت :" },
                escape_html(&doc.created_time_display)
            )),
            "cashier" => Some(format!(
                "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                if is_en { "Cashier:" } else { "الكاشير:" },
                escape_html(&doc.cashier_name)
            )),
            "branch" => Some(format!(
                "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                if is_en { "Branch:" } else { "الفرع:" },
                escape_html(&doc.branch_name)
            )),
            "order_type" => {
                let kind_label = match doc.order_type.as_deref() {
                    Some("delivery") => Some(if is_en { "Delivery" } else { "دليفري" }),
                    Some("takeaway") => Some(if is_en { "Takeaway" } else { "تيكاواي" }),
                    Some("dine_in") => Some(if is_en { "Dine-in" } else { "صالة" }),
                    _ => None,
                };
                kind_label.map(|lbl| {
                    format!(
                        "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{lbl}</span></div>",
                        if is_en { "Order Type:" } else { "نوع الطلب:" }
                    )
                })
            }
            "table_number" => match doc.order_type.as_deref() {
                Some("delivery") | Some("takeaway") => None,
                _ => {
                    let tbl_label = if doc.is_manual_invoice {
                        if is_en {
                            "Manual Invoice".to_string()
                        } else {
                            "فاتورة يدوية".to_string()
                        }
                    } else {
                        doc.table_number
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "-".to_string())
                    };
                    Some(format!(
                        "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                        if is_en { "Table:" } else { "رقم الطاولة:" },
                        escape_html(&tbl_label)
                    ))
                }
            },
            "waiter_name" => match doc.order_type.as_deref() {
                Some("delivery") | Some("takeaway") => None,
                _ => doc
                    .waiter_name
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map(|wname| {
                        format!(
                            "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                            if is_en { "Waiter:" } else { "النادل:" },
                            escape_html(wname)
                        )
                    }),
            },
            "table_or_waiter" => match doc.order_type.as_deref() {
                Some("delivery") | Some("takeaway") => None,
                _ => {
                    let tbl_label = if doc.is_manual_invoice {
                        if is_en {
                            "Manual Invoice".to_string()
                        } else {
                            "فاتورة يدوية".to_string()
                        }
                    } else {
                        doc.table_number
                            .map(|n| n.to_string())
                            .unwrap_or_else(|| "-".to_string())
                    };
                    let mut buf = format!(
                        "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                        if is_en { "Table:" } else { "رقم الطاولة:" },
                        escape_html(&tbl_label)
                    );
                    if let Some(wname) = doc.waiter_name.as_deref().filter(|s| !s.trim().is_empty())
                    {
                        let _ = write!(
                            buf,
                            "\n        <div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                            if is_en { "Waiter:" } else { "النادل:" },
                            escape_html(wname)
                        );
                    }
                    Some(buf)
                }
            },
            "customer_name" => doc
                .customer_name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|cname| {
                    format!(
                        "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                        if is_en { "Customer:" } else { "اسم العميل:" },
                        escape_html(cname)
                    )
                }),
            "customer_phone" => doc
                .customer_phone
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|cphone| {
                    format!(
                        "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span style=\"direction: ltr;\">{}</span></div>",
                        if is_en { "Phone:" } else { "رقم الهاتف:" },
                        escape_html(cphone)
                    )
                }),
            "customer_address" => doc
                .customer_address
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|caddr| {
                    format!(
                        "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                        if is_en { "Address:" } else { "العنوان:" },
                        escape_html(caddr)
                    )
                }),
            "driver_name" => doc
                .driver_name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|dname| {
                    format!(
                        "<div class=\"info-row {align_cls}{full_cls}\"><span>{}</span><span>{}</span></div>",
                        if is_en { "Driver:" } else { "الطيار:" },
                        escape_html(dname)
                    )
                }),
            _ => None,
        };

        if let Some(html_row) = row_html {
            match slot.zone.as_str() {
                "right" => right_rows.push(html_row),
                "full" => full_rows.push(html_row),
                _ => left_rows.push(html_row),
            }
        }
    }

    body.push_str("  <div class=\"invoice-details\">\n");
    body.push_str("    <div class=\"row\">\n");
    body.push_str("      <div class=\"col-6\">\n");
    for row in right_rows {
        let _ = writeln!(body, "        {row}");
    }
    body.push_str("      </div>\n");
    body.push_str("      <div class=\"col-6\">\n");
    for row in left_rows {
        let _ = writeln!(body, "        {row}");
    }
    body.push_str("      </div>\n");
    for row in full_rows {
        let _ = writeln!(body, "      {row}");
    }
    body.push_str("    </div>\n");
    body.push_str("  </div>\n");

    let rc = &tmpl.receipt_columns;
    let cw = &tmpl.tables.column_widths;
    let mut item_col_weights = Vec::new();
    if rc.show_index {
        item_col_weights.push(cw.index_pct);
    }
    if rc.show_product {
        item_col_weights.push(cw.product_pct);
    }
    if rc.show_quantity {
        item_col_weights.push(cw.quantity_pct);
    }
    if rc.show_unit_price {
        item_col_weights.push(cw.unit_price_pct);
    }
    if rc.show_line_total {
        item_col_weights.push(cw.line_total_pct);
    }
    let visible_cols = item_col_weights.len().max(1);

    body.push_str("  <table class=\"table items-table\">\n");
    body.push_str(&render_colgroup_html(&item_col_weights));
    body.push_str("    <thead>\n");
    body.push_str("      <tr>\n");
    if rc.show_index {
        body.push_str("        <th>#</th>\n");
    }
    if rc.show_product {
        let _ = writeln!(
            body,
            "        <th>{}</th>",
            if is_en { "Item" } else { "المنتج" }
        );
    }
    if rc.show_quantity {
        let _ = writeln!(
            body,
            "        <th class=\"text-center\">{}</th>",
            if is_en { "Qty" } else { "الكمية" }
        );
    }
    if rc.show_unit_price {
        let _ = writeln!(
            body,
            "        <th class=\"text-start\">{}</th>",
            if is_en { "Price" } else { "السعر" }
        );
    }
    if rc.show_line_total {
        let _ = writeln!(
            body,
            "        <th class=\"text-start\">{}</th>",
            if is_en { "Total" } else { "الإجمالي" }
        );
    }
    body.push_str("      </tr>\n");
    body.push_str("    </thead>\n");
    body.push_str("    <tbody>\n");

    let note_arrow = if is_en { "↳" } else { "↲" };
    let consolidated_items = consolidate_receipt_items(&doc.items, rc);
    if consolidated_items.is_empty() {
        let _ = writeln!(
            body,
            "      <tr><td colspan=\"{visible_cols}\" class=\"text-center\">{}</td></tr>",
            if is_en {
                "No items in this invoice"
            } else {
                "لا توجد منتجات في هذه الفاتورة"
            }
        );
    } else {
        for (idx, item) in consolidated_items.iter().enumerate() {
            body.push_str("      <tr>");
            if rc.show_index {
                let _ = write!(body, "<td>{}</td>", idx + 1);
            }
            if rc.show_product {
                let mods_sub: String = item
                    .modifiers
                    .iter()
                    .map(|m| format!("<div class=\"item-mod-sub\">+ {}</div>", escape_html(m)))
                    .collect::<Vec<_>>()
                    .join("");
                let note_sub = if rc.show_item_notes {
                    item.notes
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|n| {
                            format!(
                                "<div class=\"item-note-sub\">{note_arrow} {}</div>",
                                escape_html(n)
                            )
                        })
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let _ = write!(
                    body,
                    "<td>{}{mods_sub}{note_sub}</td>",
                    escape_html(&item.product_name)
                );
            }
            if rc.show_quantity {
                let _ = write!(
                    body,
                    "<td class=\"text-center\">{}</td>",
                    crate::templates::fmt_qty_clean(item.quantity)
                );
            }
            if rc.show_unit_price {
                let _ = write!(
                    body,
                    "<td class=\"text-start\">{}</td>",
                    fmt_money(item.unit_price)
                );
            }
            if rc.show_line_total {
                let _ = write!(
                    body,
                    "<td class=\"text-start\">{}</td>",
                    fmt_money(item.line_total)
                );
            }
            body.push_str("</tr>\n");
        }
    }
    body.push_str("    </tbody>\n");

    let has_discount = doc.discount > Decimal::ZERO;
    let has_service = doc.service_charge > Decimal::ZERO;
    let has_tax = doc.tax_rate > Decimal::ZERO || doc.tax_amount > Decimal::ZERO;
    let show_subtotal = (has_discount && rc.show_discount_row)
        || (has_service && rc.show_service_charge_row)
        || (has_tax && rc.show_tax_row);

    let totals_label_pct = tmpl.tables.totals_label_pct.clamp(40, 80);
    let totals_val_pct = 100 - totals_label_pct;

    let write_total_row = |buf: &mut String, label: &str, val: &str, bold: bool| {
        let tr_cls = if bold { " class=\"total-final\"" } else { "" };
        let cls = if bold {
            "text-start fw-bold"
        } else {
            "text-start"
        };
        let _ = writeln!(
            buf,
            "      <tr{tr_cls}><th class=\"{cls}\">{label}</th><td class=\"text-center fw-bold\">{val}</td></tr>"
        );
    };

    body.push_str("  </table>\n");
    body.push_str("  <table class=\"table totals-table\">\n");
    body.push_str(&render_colgroup_html(&[totals_label_pct, totals_val_pct]));
    body.push_str("    <tbody>\n");
    if show_subtotal {
        write_total_row(
            &mut body,
            if is_en {
                "Subtotal"
            } else {
                "المجموع الفرعي"
            },
            &fmt_money(doc.subtotal),
            false,
        );
    }
    if has_tax && rc.show_tax_row {
        write_total_row(
            &mut body,
            &if is_en {
                format!("VAT ({}%)", doc.tax_rate)
            } else {
                format!("ضريبة القيمة المضافة ({}%)", doc.tax_rate)
            },
            &fmt_money(doc.tax_amount),
            false,
        );
    }
    if has_service && rc.show_service_charge_row {
        let rate_suffix = if doc.service_charge_rate > Decimal::ZERO {
            format!(" ({}%)", doc.service_charge_rate)
        } else {
            String::new()
        };
        write_total_row(
            &mut body,
            &if is_en {
                format!("Service Charge{rate_suffix}")
            } else {
                format!("رسوم الخدمة{rate_suffix}")
            },
            &fmt_money(doc.service_charge),
            false,
        );
    }
    if has_discount && rc.show_discount_row {
        let pct = if doc.subtotal > Decimal::ZERO {
            (doc.discount / doc.subtotal) * Decimal::from(100)
        } else {
            Decimal::ZERO
        };
        write_total_row(
            &mut body,
            &if is_en {
                format!("Discount ({pct:.2}%)")
            } else {
                format!("الخصم ({pct:.2}%)")
            },
            &fmt_money(doc.discount),
            false,
        );
    }

    let final_label = if has_tax && rc.show_tax_row {
        if is_en {
            "Total incl. Tax"
        } else {
            "المجموع مع الضريبة"
        }
    } else if is_en {
        "Grand Total"
    } else {
        "المجموع النهائي"
    };
    write_total_row(&mut body, final_label, &fmt_money(doc.final_amount), true);
    if rc.show_amount_paid {
        let paid_val = doc.amount_paid.unwrap_or(doc.final_amount);
        write_total_row(
            &mut body,
            if is_en {
                "Amount Paid"
            } else {
                "المدفوع من العميل"
            },
            &fmt_money(paid_val),
            false,
        );
    }
    if rc.show_change_amount {
        let change_val = doc.change_amount.unwrap_or(Decimal::ZERO);
        write_total_row(
            &mut body,
            if is_en {
                "Change"
            } else {
                "الباقي للعميل"
            },
            &fmt_money(change_val),
            false,
        );
    }
    if rc.show_payment_method {
        let pm_text = if is_en {
            payment_method_en(&doc.payment_method)
        } else {
            payment_method_ar(&doc.payment_method)
        };
        write_total_row(
            &mut body,
            if is_en {
                "Payment Method"
            } else {
                "طريقة الدفع"
            },
            &escape_html(pm_text),
            false,
        );
    }
    body.push_str("    </tbody>\n");
    body.push_str("  </table>\n");

    let qr_payload = if doc.qr_code_url.trim().is_empty() {
        DEFAULT_QR_CODE_URL.to_string()
    } else {
        doc.qr_code_url.trim().to_string()
    };

    body.push_str("  <div class=\"invoice-footer\">\n");
    if tmpl.show_qr {
        if let Some(qr_svg) = render_qr_svg(&qr_payload) {
            body.push_str("    <div class=\"qr-code\">\n");
            let _ = writeln!(body, "      {qr_svg}");
            let qr_lbl = tmpl.qr_label.trim();
            if !qr_lbl.is_empty() {
                let localized_qr_lbl = if is_en && qr_lbl == "امسح الـ QR Code" {
                    "Scan QR Code"
                } else {
                    qr_lbl
                };
                let _ = writeln!(body, "      <p>{}</p>", escape_html(localized_qr_lbl));
            }
            body.push_str("    </div>\n");
        }
    }

    let show_footer_addr =
        tmpl.show_footer_branch_address && !address_in_header && !effective_address.is_empty();
    let show_footer_phone =
        tmpl.show_footer_branch_phone && !phone_in_header && effective_phone.is_some();

    if show_footer_addr || show_footer_phone {
        body.push_str("    <div class=\"branch-info\">\n");
        if show_footer_addr {
            let _ = writeln!(
                body,
                "      <p><strong>{}</strong> {}</p>",
                if is_en { "Address:" } else { "العنوان:" },
                escape_html(effective_address)
            );
        }
        if show_footer_phone {
            if let Some(phone) = effective_phone {
                let _ = writeln!(
                    body,
                    "      <p><strong>{}</strong> {}</p>",
                    if is_en { "Phone:" } else { "الهاتف:" },
                    escape_html(phone)
                );
            }
        }
        body.push_str("    </div>\n");
    }

    if tmpl.show_footer_message && !doc.receipt_footer.trim().is_empty() {
        let footer_msg = doc.receipt_footer.trim();
        let localized_footer = if is_en && footer_msg == "شكراً لزيارتكم" {
            "Thank you for visiting"
        } else {
            footer_msg
        };
        let _ = writeln!(body, "    <p>{}</p>", escape_html_nl2br(localized_footer));
    }
    body.push_str("  </div>\n");

    body.push_str("  <div class=\"footer-text\">Powered by injezly.com</div>\n");
    body.push_str("</div>\n");

    let clean = layout.sanitized();
    let (dir_attr, lang_attr, title_text) = if is_en {
        ("ltr", "en", format!("Receipt #{}", doc.invoice_id))
    } else {
        ("rtl", "ar", format!("طباعة الفاتورة #{}", doc.invoice_id))
    };
    format!(
        "<!DOCTYPE html>\n<html dir=\"{dir_attr}\" lang=\"{lang_attr}\">\n<head>\n<meta charset=\"UTF-8\" />\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n<meta name=\"injezly-paper-mm\" content=\"{}\" />\n<meta name=\"injezly-printable-mm\" content=\"{}\" />\n<title>{title_text}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}</body>\n</html>",
        clean.paper_width_mm, clean.printable_width_mm
    )
}

/// Renders customer receipt HTML/CSS with default calibration for the given roll width.
pub fn build_receipt_html(doc: &ReceiptDocument, paper_width_mm: i32) -> String {
    build_receipt_html_with_layout(doc, &PrinterLayoutSettings::for_paper_width(paper_width_mm))
}

/// Renders kitchen/barista ticket HTML/CSS using full layout calibration settings.
pub fn build_kitchen_ticket_html_with_layout(
    doc: &KitchenTicketDocument,
    layout: &PrinterLayoutSettings,
) -> String {
    let is_en = doc.lang.trim().eq_ignore_ascii_case("en");
    let is_58 = layout.printable_width_mm <= 54 || layout.paper_width_mm <= 58;
    let tmpl = doc.template.sanitized();
    let css = render_thermal_css(layout, logo_height_mm("small", is_58), &tmpl);
    let css = if is_en {
        css.replace("direction: rtl", "direction: ltr")
            .replace("text-align: right", "text-align: left")
    } else {
        css
    };

    let ticket_num = doc
        .daily_order_number
        .map(|n| format!("#{n}"))
        .unwrap_or_else(|| format!("#{}", doc.order_id));

    let heading_label = if doc.order_type == "dine_in" {
        if is_en {
            "Kitchen Prep Ticket"
        } else {
            "طلب مؤقت للمطبخ"
        }
    } else if is_en {
        "Kitchen Order"
    } else {
        "طلب للمطبخ"
    };

    let mut body = String::with_capacity(3072);
    body.push_str("<div class=\"invoice-container\">\n");
    body.push_str("  <div class=\"invoice-header\">\n");
    let _ = writeln!(
        body,
        "    <h2>{}</h2>",
        escape_html(if doc.cafe_name.trim().is_empty() {
            "injezly cafe"
        } else {
            &doc.cafe_name
        })
    );
    let _ = writeln!(
        body,
        "    <div class=\"invoice-title\">{heading_label}<br />{} {ticket_num}</div>",
        if is_en {
            "Order:"
        } else {
            "رقم الطلب:"
        }
    );
    if doc.is_modified {
        body.push_str(&format!(
            "    <div class=\"modified-banner\">{}</div>\n",
            if is_en {
                "★ MODIFIED ORDER — NEW ITEMS ADDED ★"
            } else {
                "★ طلب معدّل — يوجد أصناف جديدة ★"
            }
        ));
    }
    body.push_str("  </div>\n");

    body.push_str("  <div class=\"invoice-details\">\n");
    body.push_str("    <div class=\"row\">\n");
    body.push_str("      <div class=\"col-6\">\n");
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>{}</span><span>{}</span></div>",
        if is_en { "Date:" } else { "التاريخ :" },
        escape_html(&doc.created_date_display)
    );
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>{}</span><span style=\"direction: ltr;\">{}</span></div>",
        if is_en { "Time:" } else { "الوقت :" },
        escape_html(&doc.created_time_display)
    );
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>{}</span><span>{}</span></div>",
        if is_en {
            "Status:"
        } else {
            "حالة الطلب:"
        },
        escape_html(if is_en {
            order_status_en(&doc.order_status)
        } else {
            order_status_ar(&doc.order_status)
        })
    );
    body.push_str("      </div>\n");

    body.push_str("      <div class=\"col-6\">\n");
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>{}</span><span>{}</span></div>",
        if is_en { "Branch:" } else { "الفرع:" },
        escape_html(&doc.branch_name)
    );

    if doc.order_type == "dine_in" {
        let tbl_str = doc
            .table_number
            .map(|n| n.to_string())
            .unwrap_or_else(|| "-".to_string());
        let _ = writeln!(
            body,
            "        <div class=\"info-row\"><span>{}</span><span>{}</span></div>",
            if is_en {
                "Table:"
            } else {
                "رقم الطاولة:"
            },
            escape_html(&tbl_str)
        );
        if let Some(staff) = doc.staff_name.as_deref().filter(|s| !s.trim().is_empty()) {
            let _ = writeln!(
                body,
                "        <div class=\"info-row\"><span>{}</span><span>{}</span></div>",
                if is_en { "Waiter:" } else { "النادل:" },
                escape_html(staff)
            );
        }
    } else {
        let kind_label = if is_en {
            order_type_en(&doc.order_type)
        } else if doc.order_type == "delivery" {
            "دليفري"
        } else {
            "تيكاواي"
        };
        let _ = writeln!(
            body,
            "        <div class=\"info-row\"><span>{}</span><span>{kind_label}</span></div>",
            if is_en { "Type:" } else { "نوع الطلب:" }
        );
        if let Some(staff) = doc.staff_name.as_deref().filter(|s| !s.trim().is_empty()) {
            let _ = writeln!(
                body,
                "        <div class=\"info-row\"><span>{}</span><span>{}</span></div>",
                if is_en { "Cashier:" } else { "الكاشير:" },
                escape_html(staff)
            );
        }
        if let Some(cust) = doc
            .customer_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            let _ = writeln!(
                body,
                "        <div class=\"info-row\"><span>{}</span><span>{}</span></div>",
                if is_en { "Customer:" } else { "العميل:" },
                escape_html(cust)
            );
        }
    }

    body.push_str("      </div>\n");
    body.push_str("    </div>\n");
    body.push_str("  </div>\n");

    let kc = &tmpl.kitchen_columns;
    let mut k_weights = Vec::new();
    if kc.show_index {
        k_weights.push(10);
    }
    if kc.show_product {
        k_weights.push(50);
    }
    if kc.show_quantity {
        k_weights.push(15);
    }
    if kc.show_notes {
        k_weights.push(25);
    }
    body.push_str("  <table class=\"table kitchen-table\">\n");
    body.push_str(&render_colgroup_html(&k_weights));
    body.push_str("    <thead>\n");
    body.push_str("      <tr>\n");
    if kc.show_index {
        body.push_str("        <th>#</th>\n");
    }
    if kc.show_product {
        let _ = writeln!(
            body,
            "        <th>{}</th>",
            if is_en { "Item" } else { "المنتج" }
        );
    }
    if kc.show_quantity {
        let _ = writeln!(
            body,
            "        <th class=\"text-center\">{}</th>",
            if is_en { "Qty" } else { "الكمية" }
        );
    }
    if kc.show_notes {
        let _ = writeln!(
            body,
            "        <th>{}</th>",
            if is_en { "Notes" } else { "الملاحظات" }
        );
    }
    body.push_str("      </tr>\n");
    body.push_str("    </thead>\n");
    body.push_str("    <tbody>\n");

    let mut ordered_items: Vec<&KitchenTicketLineItem> = doc.items.iter().collect();
    if doc.is_modified {
        ordered_items.sort_by_key(|it| if it.is_new { 0 } else { 1 });
    }

    for (idx, item) in ordered_items.into_iter().enumerate() {
        let variant_suffix = item
            .variant_size
            .as_deref()
            .filter(|s| !s.trim().is_empty() && *s != "قياسي")
            .map(|s| format!(" - {s}"))
            .unwrap_or_default();
        let product_title = format!("{}{}", item.product_name, variant_suffix);
        let note_cell = item
            .notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("-");
        let tr_cls = if item.is_new {
            " class=\"kds-row-new\""
        } else if item.is_already_done {
            " class=\"kds-row-done\""
        } else {
            ""
        };
        let badge_html = if item.is_new {
            if is_en {
                " <span class=\"kds-new-badge\">[+ NEW]</span>"
            } else {
                " <span class=\"kds-new-badge\">[+ جديد]</span>"
            }
        } else if item.is_already_done {
            if is_en {
                " <span class=\"kds-done-badge\">(Prepared)</span>"
            } else {
                " <span class=\"kds-done-badge\">(تم تحضيره)</span>"
            }
        } else {
            ""
        };

        body.push_str(&format!("      <tr{tr_cls}>"));
        if kc.show_index {
            let _ = write!(body, "<td>{}</td>", idx + 1);
        }
        if kc.show_product {
            let mods_sub: String = item
                .modifiers
                .iter()
                .map(|m| m.trim())
                .filter(|m| !m.is_empty())
                .map(|m| {
                    format!(
                        "<div class=\"item-mod-sub fw-bold\">+ {}</div>",
                        escape_html(m)
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            let _ = write!(
                body,
                "<td>{}{badge_html}{mods_sub}</td>",
                escape_html(&product_title)
            );
        }
        if kc.show_quantity {
            let _ = write!(
                body,
                "<td class=\"text-center\">{}</td>",
                crate::templates::fmt_qty_clean(item.quantity)
            );
        }
        if kc.show_notes {
            let _ = write!(body, "<td>{}</td>", escape_html(note_cell));
        }
        body.push_str("</tr>\n");
    }

    body.push_str("    </tbody>\n");
    body.push_str("  </table>\n");

    if let Some(note) = doc.notes.as_deref().filter(|s| !s.trim().is_empty()) {
        body.push_str("  <div class=\"order-notes-box\">\n");
        let _ = writeln!(
            body,
            "    <h6>{}</h6>",
            if is_en {
                "Order Notes:"
            } else {
                "ملاحظات الطلب:"
            }
        );
        let _ = writeln!(body, "    <p>{}</p>", escape_html_nl2br(note));
        body.push_str("  </div>\n");
    }

    let has_kitchen_note =
        tmpl.show_kitchen_footer_note && !tmpl.kitchen_footer_note.trim().is_empty();
    let has_footer_msg = tmpl.show_footer_message && !doc.receipt_footer.trim().is_empty();
    if has_kitchen_note || has_footer_msg {
        body.push_str("  <div class=\"invoice-footer\">\n");
        if has_kitchen_note {
            let _ = writeln!(
                body,
                "    <p>{}</p>",
                escape_html_nl2br(tmpl.kitchen_footer_note.trim())
            );
        }
        if has_footer_msg {
            let fmsg = doc.receipt_footer.trim();
            let localized_f = if is_en && fmsg == "شكراً لزيارتكم" {
                "Thank you for visiting"
            } else {
                fmsg
            };
            let _ = writeln!(body, "    <p>{}</p>", escape_html_nl2br(localized_f));
        }
        body.push_str("  </div>\n");
    }
    body.push_str("</div>\n");

    let clean = layout.sanitized();
    let (dir_attr, lang_attr, title_text) = if is_en {
        ("ltr", "en", format!("Kitchen Order #{}", doc.order_id))
    } else {
        ("rtl", "ar", format!("طباعة الطلب #{}", doc.order_id))
    };
    format!(
        "<!DOCTYPE html>\n<html dir=\"{dir_attr}\" lang=\"{lang_attr}\">\n<head>\n<meta charset=\"UTF-8\" />\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n<meta name=\"injezly-paper-mm\" content=\"{}\" />\n<meta name=\"injezly-printable-mm\" content=\"{}\" />\n<title>{title_text}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}</body>\n</html>",
        clean.paper_width_mm, clean.printable_width_mm
    )
}

/// Renders kitchen/barista ticket HTML/CSS with default calibration for the given roll width.
pub fn build_kitchen_ticket_html(doc: &KitchenTicketDocument, paper_width_mm: i32) -> String {
    build_kitchen_ticket_html_with_layout(
        doc,
        &PrinterLayoutSettings::for_paper_width(paper_width_mm),
    )
}

pub struct SamplePreviewSettings<'a> {
    pub template: &'a PrintTemplateSettings,
    pub cafe_logo: &'a str,
    pub logo_size: &'a str,
    pub qr_code_url: &'a str,
    pub receipt_footer: &'a str,
    pub branch_address: &'a str,
    pub branch_phone: Option<&'a str>,
    pub lang: &'a str,
}

/// Renders a realistic Arabic or English receipt or kitchen ticket with full template & brand overrides.
pub fn build_sample_preview_html_with_settings(
    sample_type: &str,
    layout: &PrinterLayoutSettings,
    cafe_name: &str,
    branch_name: &str,
    settings: SamplePreviewSettings<'_>,
) -> String {
    let tmpl = settings.template.sanitized();
    let is_en = settings.lang.trim().eq_ignore_ascii_case("en");
    let lang_str = if is_en { "en" } else { "ar" }.to_string();
    if sample_type.trim() == "kitchen" {
        let doc = KitchenTicketDocument {
            order_id: 108,
            daily_order_number: Some(24),
            cafe_name: cafe_name.to_string(),
            branch_name: branch_name.to_string(),
            order_type: "dine_in".to_string(),
            order_status: "pending".to_string(),
            table_number: Some(5),
            staff_name: Some(if is_en { "Ahmed" } else { "أحمد" }.to_string()),
            customer_name: None,
            notes: Some(
                if is_en {
                    "Quick prep, less sugar"
                } else {
                    "تحضير سريع مع تقليل السكر"
                }
                .to_string(),
            ),
            receipt_footer: settings.receipt_footer.to_string(),
            created_at_display: "09:42 PM".to_string(),
            created_date_display: "2026-12-12".to_string(),
            created_time_display: "09:42 PM".to_string(),
            is_modified: false,
            items: vec![
                KitchenTicketLineItem {
                    category_name: if is_en {
                        "Specialty Coffee"
                    } else {
                        "قهوة مختصة"
                    }
                    .to_string(),
                    product_name: if is_en {
                        "Flat White"
                    } else {
                        "فلات وايت"
                    }
                    .to_string(),
                    variant_size: Some(if is_en { "Large" } else { "كبير" }.to_string()),
                    quantity: Decimal::from(2),
                    notes: Some(
                        if is_en {
                            "Low-fat milk"
                        } else {
                            "حليب قليل الدسم"
                        }
                        .to_string(),
                    ),
                    modifiers: vec![if is_en {
                        "Extra Shot"
                    } else {
                        "شوت إضافي"
                    }
                    .to_string()],
                    is_new: false,
                    is_already_done: false,
                },
                KitchenTicketLineItem {
                    category_name: if is_en { "Bakery" } else { "مخبوزات" }.to_string(),
                    product_name: if is_en {
                        "Chocolate Croissant"
                    } else {
                        "كرواسون شوكولاتة"
                    }
                    .to_string(),
                    variant_size: None,
                    quantity: Decimal::from(1),
                    notes: None,
                    modifiers: Vec::new(),
                    is_new: false,
                    is_already_done: false,
                },
            ],
            template: tmpl,
            lang: lang_str,
        };
        build_kitchen_ticket_html_with_layout(&doc, layout)
    } else {
        let doc = ReceiptDocument {
            invoice_id: 1042,
            daily_order_number: Some(24),
            cafe_name: cafe_name.to_string(),
            cafe_logo: settings.cafe_logo.to_string(),
            logo_size: if settings.logo_size.trim().is_empty() {
                "medium".to_string()
            } else {
                settings.logo_size.trim().to_string()
            },
            branch_name: branch_name.to_string(),
            branch_address: if settings.branch_address.trim().is_empty() {
                if is_en {
                    "Main Tahrir Street"
                } else {
                    "شارع التحرير الرئيسي"
                }
                .to_string()
            } else {
                settings.branch_address.trim().to_string()
            },
            branch_phone: settings
                .branch_phone
                .map(ToString::to_string)
                .or_else(|| Some("01000000000".to_string())),
            cashier_name: if is_en {
                "System Cashier"
            } else {
                "كاشير النظام"
            }
            .to_string(),
            payment_method: "cash".to_string(),
            order_type: Some("dine_in".to_string()),
            table_number: Some(5),
            waiter_name: Some(if is_en { "Ahmed" } else { "أحمد" }.to_string()),
            customer_name: Some(
                if is_en {
                    "Mohamed Ali"
                } else {
                    "محمد علي"
                }
                .to_string(),
            ),
            customer_phone: Some("01099887766".to_string()),
            customer_address: Some(
                if is_en {
                    "Nasr City - Abbas El Akkad St"
                } else {
                    "مدينة نصر - شارع عباس العقاد"
                }
                .to_string(),
            ),
            driver_name: Some(
                if is_en {
                    "Kareem"
                } else {
                    "كريم الطيّار"
                }
                .to_string(),
            ),
            is_manual_invoice: false,
            created_at_display: "2026-12-12 09:42 PM".to_string(),
            created_date_display: "2026-12-12".to_string(),
            created_time_display: "09:42 PM".to_string(),
            subtotal: Decimal::new(15000, 2),
            discount: Decimal::new(0, 2),
            tax_rate: Decimal::new(1400, 2),
            tax_amount: Decimal::new(2100, 2),
            service_charge: Decimal::new(0, 2),
            service_charge_rate: Decimal::new(0, 2),
            final_amount: Decimal::new(17100, 2),
            amount_paid: Some(Decimal::new(20000, 2)),
            change_amount: Some(Decimal::new(2900, 2)),
            currency_symbol: if is_en { "EGP" } else { "ج.م" }.to_string(),
            receipt_footer: if settings.receipt_footer.trim().is_empty() {
                if is_en {
                    "Thank you for visiting"
                } else {
                    "شكراً لزيارتكم ونتمنى لكم وقتاً سعيداً"
                }
                .to_string()
            } else {
                settings.receipt_footer.trim().to_string()
            },
            qr_code_url: if settings.qr_code_url.trim().is_empty() {
                DEFAULT_QR_CODE_URL.to_string()
            } else {
                settings.qr_code_url.trim().to_string()
            },
            items: vec![
                ReceiptLineItem {
                    product_name: if is_en {
                        "Flat White - Large"
                    } else {
                        "فلات وايت - كبير"
                    }
                    .to_string(),
                    quantity: Decimal::from(2),
                    unit_price: Decimal::new(5000, 2),
                    line_total: Decimal::new(10000, 2),
                    notes: Some(
                        if is_en {
                            "Low-fat milk"
                        } else {
                            "حليب قليل الدسم"
                        }
                        .to_string(),
                    ),
                    modifiers: vec![
                        if is_en {
                            "Extra Shot (+10.00)"
                        } else {
                            "شوت إضافي (+10.00)"
                        }
                        .to_string(),
                        if is_en {
                            "Less Sugar"
                        } else {
                            "قليل السكر"
                        }
                        .to_string(),
                    ],
                },
                ReceiptLineItem {
                    product_name: if is_en {
                        "Chocolate Croissant"
                    } else {
                        "كرواسون شوكولاتة"
                    }
                    .to_string(),
                    quantity: Decimal::from(1),
                    unit_price: Decimal::new(5000, 2),
                    line_total: Decimal::new(5000, 2),
                    notes: None,
                    modifiers: Vec::new(),
                },
            ],
            template: tmpl,
            lang: lang_str,
        };
        build_receipt_html_with_layout(&doc, layout)
    }
}

/// Renders a realistic Arabic receipt or kitchen ticket for instant live calibration preview.
pub fn build_sample_preview_html(
    sample_type: &str,
    layout: &PrinterLayoutSettings,
    cafe_name: &str,
    branch_name: &str,
) -> String {
    let default_template = PrintTemplateSettings::default();
    build_sample_preview_html_with_settings(
        sample_type,
        layout,
        cafe_name,
        branch_name,
        SamplePreviewSettings {
            template: &default_template,
            cafe_logo: "",
            logo_size: "small",
            qr_code_url: DEFAULT_QR_CODE_URL,
            receipt_footer: "شكراً لزيارتكم ونتمنى لكم وقتاً سعيداً",
            branch_address: "شارع التحرير الرئيسي",
            branch_phone: Some("01000000000"),
            lang: "ar",
        },
    )
}

/// Renders an Arabic/English thermal calibration slip using the embedded HTML engine.
pub fn build_test_slip_html(
    profile: &PrinterProfile,
    connection_label: &str,
    cafe_name: &str,
    branch_name: &str,
    timestamp_display: &str,
) -> String {
    let layout = profile.layout.sanitized();
    let is_compact = layout.printable_width_mm <= 54 || layout.paper_width_mm <= 58;
    let default_tmpl = PrintTemplateSettings::default();
    let css = render_thermal_css(&layout, logo_height_mm("small", is_compact), &default_tmpl);
    let width_label = format!(
        "{}mm (فعلي {}mm)",
        layout.paper_width_mm, layout.printable_width_mm
    );
    let typography_label = format!(
        "{}px · سمك {} · حدود {:.2}pt",
        layout.font_size_px, layout.font_weight, layout.border_width_pt
    );
    let scale_label = format!("{}% · هوامش {}mm", layout.print_scale, layout.margin_mm);

    let body = format!(
        r#"<div class="invoice-container">
  <div class="invoice-header">
    <h2>{cafe}</h2>
    <div class="invoice-title">اختبار معايرة الطباعة الذكية<br />{printer}</div>
  </div>
  <div class="invoice-details">
    <div class="row">
      <div class="col-6">
        <div class="info-row"><span>الفرع:</span><span>{branch}</span></div>
        <div class="info-row"><span>المقاس:</span><span style="direction: ltr;">{width_label}</span></div>
      </div>
      <div class="col-6">
        <div class="info-row"><span>الاتصال:</span><span style="direction: ltr;">{conn}</span></div>
        <div class="info-row"><span>الوقت:</span><span style="direction: ltr;">{ts}</span></div>
      </div>
    </div>
  </div>
  <table class="table">
    <thead>
      <tr>
        <th>البند</th>
        <th>الإعداد الفعلي</th>
      </tr>
    </thead>
    <tbody>
      <tr><td>العربية والاتجاه</td><td>RTL مطابق ✓</td></tr>
      <tr><td>الخط والحدود</td><td style="direction: ltr;">{typography_label}</td></tr>
      <tr><td>التكبير والنسخ</td><td style="direction: ltr;">{scale_label} · ×{copies}</td></tr>
    </tbody>
  </table>
  <div class="invoice-footer">
    <p>تمت المعايرة عبر محرك الطباعة المدمج في Injezly Cafe</p>
  </div>
  <div class="footer-text">Powered by injezly.com</div>
</div>"#,
        cafe = escape_html(cafe_name),
        printer = escape_html(&profile.name),
        branch = escape_html(branch_name),
        width_label = escape_html(&width_label),
        typography_label = escape_html(&typography_label),
        scale_label = escape_html(&scale_label),
        conn = escape_html(connection_label),
        ts = escape_html(timestamp_display),
        copies = profile.copies.max(1)
    );

    format!(
        "<!DOCTYPE html>\n<html dir=\"rtl\" lang=\"ar\">\n<head>\n<meta charset=\"UTF-8\" />\n<meta name=\"injezly-paper-mm\" content=\"{}\" />\n<meta name=\"injezly-printable-mm\" content=\"{}\" />\n<title>اختبار الطابعة</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}\n</body>\n</html>",
        layout.paper_width_mm, layout.printable_width_mm
    )
}

fn order_type_ar(order_type: &str) -> &str {
    match order_type.trim() {
        "dine_in" => "صالة",
        "delivery" => "توصيل",
        "takeaway" => "تيك أواي",
        other => other,
    }
}

fn render_shift_report_thermal_html(
    doc: &ShiftReportDocument,
    layout: &PrinterLayoutSettings,
) -> String {
    let is_en = doc.lang.trim().eq_ignore_ascii_case("en");
    let is_compact = layout.printable_width_mm <= 54 || layout.paper_width_mm <= 58;
    let default_tmpl = PrintTemplateSettings::default();
    let css = render_thermal_css(layout, logo_height_mm("small", is_compact), &default_tmpl);
    let css = if is_en {
        css.replace("direction: rtl", "direction: ltr")
            .replace("text-align: right", "text-align: left")
    } else {
        css
    };
    let cur = escape_html(&doc.currency_symbol);
    let status_lbl = if doc.status == "closed" {
        if is_en {
            "Closed"
        } else {
            "مغلقة"
        }
    } else if is_en {
        "Open (Active)"
    } else {
        "مفتوحة (جارية)"
    };

    let mut body = String::with_capacity(6144);
    body.push_str("<div class=\"invoice-container\">\n");
    body.push_str("  <div class=\"invoice-header\">\n");
    let _ = writeln!(
        body,
        "    <h2>{}</h2>",
        escape_html(if doc.cafe_name.trim().is_empty() {
            "Injezly Cafe"
        } else {
            &doc.cafe_name
        })
    );
    let _ = writeln!(
        body,
        "    <div class=\"invoice-title\">{} #{}</div>",
        if is_en {
            "Shift Report"
        } else {
            "تقرير الوردية"
        },
        doc.shift_id
    );
    let _ = writeln!(body, "    <p>{}</p>", escape_html(&doc.branch_name));
    body.push_str("  </div>\n");

    body.push_str("  <div class=\"invoice-details\">\n");
    let _ = writeln!(
        body,
        "    <div class=\"info-row\"><span>{}</span><span>{}</span></div>",
        if is_en { "Cashier:" } else { "الكاشير:" },
        escape_html(&doc.cashier_name)
    );
    let _ = writeln!(
        body,
        "    <div class=\"info-row\"><span>{}</span><span>{status_lbl}</span></div>",
        if is_en { "Status:" } else { "الحالة:" }
    );
    let _ = writeln!(
        body,
        "    <div class=\"info-row\"><span>{}</span><span style=\"direction:ltr;\">{}</span></div>",
        if is_en { "Opened:" } else { "الفتح:" },
        escape_html(&doc.opened_at_display)
    );
    if let Some(closed) = doc.closed_at_display.as_deref() {
        let _ = writeln!(
            body,
            "    <div class=\"info-row\"><span>{}</span><span style=\"direction:ltr;\">{}</span></div>",
            if is_en { "Closed:" } else { "الإغلاق:" },
            escape_html(closed)
        );
    }
    body.push_str("  </div>\n");

    body.push_str("  <table class=\"table\">\n");
    let _ = writeln!(
        body,
        "    <thead><tr><th>{}</th><th>{}</th></tr></thead>",
        if is_en {
            "Drawer Reconciliation"
        } else {
            "تسوية الدرج"
        },
        if is_en { "Amount" } else { "المبلغ" }
    );
    body.push_str("    <tbody>\n");
    let _ = writeln!(
        body,
        "      <tr><td>{}</td><td>{} {cur}</td></tr>",
        if is_en {
            "Opening Balance"
        } else {
            "الرصيد الافتتاحي"
        },
        fmt_money(doc.opening_cash)
    );
    let _ = writeln!(
        body,
        "      <tr><td>{}</td><td>{} {cur}</td></tr>",
        if is_en {
            "Cash Sales (+)"
        } else {
            "مبيعات الكاش (+)"
        },
        fmt_money(doc.cash_sales)
    );
    let _ = writeln!(
        body,
        "      <tr><td><strong>{}</strong></td><td><strong>{} {cur}</strong></td></tr>",
        if is_en {
            "Expected in Drawer"
        } else {
            "المتوقع بالدرج"
        },
        fmt_money(doc.expected_cash)
    );
    if let Some(actual) = doc.closing_cash {
        let _ = writeln!(
            body,
            "      <tr><td>{}</td><td>{} {cur}</td></tr>",
            if is_en {
                "Actual at Close"
            } else {
                "الفعلي عند الإغلاق"
            },
            fmt_money(actual)
        );
        let _ = writeln!(
            body,
            "      <tr><td><strong>{}</strong></td><td><strong style=\"direction:ltr;\">{} {cur}</strong></td></tr>",
            if is_en { "Shortage / Overage" } else { "العجز / الزيادة" },
            fmt_money(doc.cash_variance)
        );
    }
    body.push_str("    </tbody>\n  </table>\n");

    body.push_str("  <table class=\"table\">\n");
    let _ = writeln!(
        body,
        "    <thead><tr><th>{}</th><th>{}</th></tr></thead>",
        if is_en {
            "Sales Summary"
        } else {
            "ملخص المبيعات"
        },
        if is_en { "Value" } else { "القيمة" }
    );
    body.push_str("    <tbody>\n");
    let _ = writeln!(
        body,
        "      <tr><td>{} ({})</td><td>{} {cur}</td></tr>",
        if is_en { "Cash" } else { "نقدي" },
        doc.completed_invoices,
        fmt_money(doc.cash_sales)
    );
    let _ = writeln!(
        body,
        "      <tr><td>{}</td><td>{} {cur}</td></tr>",
        if is_en {
            "Credit Card"
        } else {
            "بطاقة ائتمان"
        },
        fmt_money(doc.card_sales)
    );
    if doc.bank_transfer_sales > Decimal::ZERO {
        let _ = writeln!(
            body,
            "      <tr><td>{}</td><td>{} {cur}</td></tr>",
            if is_en {
                "Bank Transfer"
            } else {
                "تحويل بنكي"
            },
            fmt_money(doc.bank_transfer_sales)
        );
    }
    if doc.other_sales > Decimal::ZERO {
        let _ = writeln!(
            body,
            "      <tr><td>{}</td><td>{} {cur}</td></tr>",
            if is_en { "Other" } else { "أخرى" },
            fmt_money(doc.other_sales)
        );
    }
    if doc.total_discounts > Decimal::ZERO {
        let _ = writeln!(
            body,
            "      <tr><td>{}</td><td>-{} {cur}</td></tr>",
            if is_en {
                "Discounts"
            } else {
                "الخصومات"
            },
            fmt_money(doc.total_discounts)
        );
    }
    if doc.total_tax > Decimal::ZERO {
        let _ = writeln!(
            body,
            "      <tr><td>{}</td><td>{} {cur}</td></tr>",
            if is_en { "Tax" } else { "الضريبة" },
            fmt_money(doc.total_tax)
        );
    }
    let _ = writeln!(
        body,
        "      <tr><td><strong>{}</strong></td><td><strong>{} {cur}</strong></td></tr>",
        if is_en {
            "Net Sales"
        } else {
            "صافي المبيعات"
        },
        fmt_money(doc.net_sales)
    );
    let _ = writeln!(
        body,
        "      <tr><td>{}</td><td style=\"direction:ltr;\">{}/{}/{}</td></tr>",
        if is_en {
            "Orders (Total/Open/Cancelled)"
        } else {
            "الطلبات (إجمالي/مفتوحة/ملغاة)"
        },
        doc.total_orders,
        doc.open_orders,
        doc.cancelled_orders
    );
    body.push_str("    </tbody>\n  </table>\n");

    if !doc.by_order_type.is_empty() {
        body.push_str("  <table class=\"table\">\n");
        let _ = writeln!(
            body,
            "    <thead><tr><th>{}</th><th>{}</th><th>{}</th></tr></thead>\n    <tbody>",
            if is_en { "Type" } else { "النوع" },
            if is_en { "Count" } else { "العدد" },
            if is_en { "Total" } else { "الإجمالي" }
        );
        for row in &doc.by_order_type {
            let _ = writeln!(
                body,
                "      <tr><td>{}</td><td>{}</td><td>{} {cur}</td></tr>",
                escape_html(if is_en {
                    order_type_en(&row.order_type)
                } else {
                    order_type_ar(&row.order_type)
                }),
                row.orders_count,
                fmt_money(row.sales_total)
            );
        }
        body.push_str("    </tbody>\n  </table>\n");
    }

    if !doc.drivers_summary.is_empty() {
        body.push_str("  <table class=\"table\">\n");
        let _ = writeln!(
            body,
            "    <thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead>\n    <tbody>",
            if is_en { "Driver" } else { "الطيّار" },
            if is_en { "Orders" } else { "طلب" },
            if is_en { "Paid" } else { "مدفوع" },
            if is_en { "Unpaid" } else { "آجل" }
        );
        for drv in &doc.drivers_summary {
            let _ = writeln!(
                body,
                "      <tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape_html(&drv.driver_name),
                drv.orders_count,
                fmt_money(drv.paid_total),
                fmt_money(drv.unpaid_total)
            );
        }
        body.push_str("    </tbody>\n  </table>\n");
    }

    if !doc.top_products.is_empty() {
        body.push_str("  <table class=\"table\">\n");
        let _ = writeln!(
            body,
            "    <thead><tr><th>{}</th><th>{}</th><th>{}</th></tr></thead>\n    <tbody>",
            if is_en { "Item" } else { "الصنف" },
            if is_en { "Qty" } else { "كمية" },
            if is_en { "Total" } else { "إجمالي" }
        );
        for item in doc.top_products.iter().take(20) {
            let _ = writeln!(
                body,
                "      <tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape_html(&item.product_name),
                crate::templates::fmt_qty_clean(item.quantity_sold),
                fmt_money(item.revenue)
            );
        }
        body.push_str("    </tbody>\n  </table>\n");
    }

    body.push_str("  <div class=\"footer-text\">Powered by injezly.com</div>\n</div>\n");

    let (dir_attr, lang_attr, title_text) = if is_en {
        ("ltr", "en", format!("Shift Report #{}", doc.shift_id))
    } else {
        ("rtl", "ar", format!("تقرير الوردية #{}", doc.shift_id))
    };
    format!(
        "<!DOCTYPE html>\n<html dir=\"{dir_attr}\" lang=\"{lang_attr}\">\n<head>\n<meta charset=\"UTF-8\" />\n<meta name=\"injezly-paper-mm\" content=\"{}\" />\n<meta name=\"injezly-printable-mm\" content=\"{}\" />\n<title>{title_text}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}</body>\n</html>",
        layout.paper_width_mm, layout.printable_width_mm
    )
}

fn render_shift_report_a4_html(
    doc: &ShiftReportDocument,
    layout: &PrinterLayoutSettings,
) -> String {
    let is_en = doc.lang.trim().eq_ignore_ascii_case("en");
    let cur = escape_html(&doc.currency_symbol);
    let status_lbl = if doc.status == "closed" {
        if is_en {
            "Closed"
        } else {
            "مغلقة"
        }
    } else if is_en {
        "Open (Active)"
    } else {
        "مفتوحة (جارية)"
    };
    let actual_str = doc
        .closing_cash
        .map(|v| format!("{} {cur}", fmt_money(v)))
        .unwrap_or_else(|| {
            if is_en {
                "Not closed yet".to_string()
            } else {
                "لم تُغلق بعد".to_string()
            }
        });
    let variance_cls = if doc.cash_variance < Decimal::ZERO {
        "bad"
    } else if doc.cash_variance > Decimal::ZERO {
        "warn"
    } else {
        "good"
    };

    let css = r#"@page {
    size: A4 portrait;
    margin: 0 !important;
}
* {
    margin: 0;
    padding: 0;
    box-sizing: border-box;
}
html, body {
    font-family: Arial, 'Tahoma', 'DejaVu Sans', sans-serif;
    font-size: 12px;
    line-height: 1.45;
    color: #111827;
    background: #ffffff;
    direction: rtl;
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
}
.invoice-container {
    width: 190mm;
    max-width: 100%;
    margin: 0 auto;
    padding: 10mm 8mm;
    background: #ffffff;
}
.a4-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    border-bottom: 2px solid #111827;
    padding-bottom: 10px;
    margin-bottom: 12px;
}
.a4-head h1 {
    font-size: 20px;
    font-weight: 800;
    margin-bottom: 3px;
}
.a4-meta {
    text-align: left;
    font-size: 11.5px;
    color: #374151;
}
.a4-badge {
    display: inline-block;
    padding: 2px 8px;
    border: 1px solid #111827;
    border-radius: 4px;
    font-weight: 700;
    font-size: 11px;
    margin-bottom: 4px;
}
.kpi-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
    margin-bottom: 14px;
}
.kpi-card {
    border: 1px solid #d1d5db;
    border-radius: 6px;
    padding: 8px 10px;
    background: #f9fafb;
}
.kpi-label {
    font-size: 10.5px;
    color: #4b5563;
    margin-bottom: 3px;
}
.kpi-val {
    font-size: 15px;
    font-weight: 800;
    color: #111827;
}
.kpi-val.bad { color: #b91c1c; }
.kpi-val.warn { color: #b45309; }
.kpi-val.good { color: #047857; }
.sec-title {
    font-size: 13px;
    font-weight: 800;
    margin: 12px 0 6px 0;
    padding-bottom: 3px;
    border-bottom: 1px solid #d1d5db;
}
.two-col {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    margin-bottom: 10px;
}
table {
    width: 100%;
    border-collapse: collapse;
    margin-bottom: 10px;
    font-size: 11.5px;
}
th, td {
    border: 1px solid #d1d5db;
    padding: 5px 7px;
    text-align: right;
}
th {
    background: #f3f4f6;
    font-weight: 700;
}
.num {
    direction: ltr;
    text-align: left;
    font-variant-numeric: tabular-nums;
}
.notes-box {
    border: 1px dashed #9ca3af;
    border-radius: 6px;
    padding: 8px 10px;
    margin-top: 8px;
    font-size: 11.5px;
    background: #f9fafb;
}
.sigs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 28px;
    margin-top: 22px;
    padding-top: 12px;
}
.sig-line {
    border-top: 1px dashed #6b7280;
    padding-top: 6px;
    text-align: center;
    font-size: 11.5px;
    color: #374151;
}"#;

    let mut body = String::with_capacity(12288);
    body.push_str("<div class=\"invoice-container\">\n");
    body.push_str("  <div class=\"a4-head\">\n    <div>\n");
    let _ = writeln!(
        body,
        "      <h1>{}</h1>",
        escape_html(if doc.cafe_name.trim().is_empty() {
            "Injezly Cafe"
        } else {
            &doc.cafe_name
        })
    );
    let _ = writeln!(
        body,
        "      <div><strong>تقرير إغلاق ومراجعة الوردية رقم #{}</strong></div>",
        doc.shift_id
    );
    let _ = writeln!(
        body,
        "      <div>الفرع: {} · الكاشير: {}</div>",
        escape_html(&doc.branch_name),
        escape_html(&doc.cashier_name)
    );
    body.push_str("    </div>\n    <div class=\"a4-meta\">\n");
    let _ = writeln!(body, "      <div class=\"a4-badge\">{status_lbl}</div>");
    let _ = writeln!(
        body,
        "      <div>فتح الوردية: <span class=\"num\">{}</span></div>",
        escape_html(&doc.opened_at_display)
    );
    let _ = writeln!(
        body,
        "      <div>إغلاق الوردية: <span class=\"num\">{}</span></div>",
        escape_html(doc.closed_at_display.as_deref().unwrap_or("— (جارية)"))
    );
    body.push_str("    </div>\n  </div>\n");

    body.push_str("  <div class=\"kpi-grid\">\n");
    let _ = writeln!(
        body,
        "    <div class=\"kpi-card\"><div class=\"kpi-label\">صافي المبيعات ({} فاتورة)</div><div class=\"kpi-val\">{} {cur}</div></div>",
        doc.completed_invoices,
        fmt_money(doc.net_sales)
    );
    let _ = writeln!(
        body,
        "    <div class=\"kpi-card\"><div class=\"kpi-label\">النقدي المتوقع بالدرج</div><div class=\"kpi-val\">{} {cur}</div></div>",
        fmt_money(doc.expected_cash)
    );
    let _ = writeln!(
        body,
        "    <div class=\"kpi-card\"><div class=\"kpi-label\">النقدي الفعلي عند الإغلاق</div><div class=\"kpi-val\">{actual_str}</div></div>"
    );
    let _ = writeln!(
        body,
        "    <div class=\"kpi-card\"><div class=\"kpi-label\">الفارق (العجز / الزيادة)</div><div class=\"kpi-val {variance_cls}\"><span class=\"num\">{} {cur}</span></div></div>",
        fmt_money(doc.cash_variance)
    );
    body.push_str("  </div>\n");

    body.push_str("  <div class=\"two-col\">\n    <div>\n");
    body.push_str("      <div class=\"sec-title\">تفاصيل الخزينة وطرق الدفع</div>\n");
    body.push_str("      <table>\n        <tbody>\n");
    let _ = writeln!(
        body,
        "          <tr><th>الرصيد الافتتاحي للدرج</th><td class=\"num\">{} {cur}</td></tr>",
        fmt_money(doc.opening_cash)
    );
    let _ = writeln!(
        body,
        "          <tr><th>مبيعات النقدي</th><td class=\"num\">{} {cur}</td></tr>",
        fmt_money(doc.cash_sales)
    );
    let _ = writeln!(
        body,
        "          <tr><th>مبيعات البطاقة</th><td class=\"num\">{} {cur}</td></tr>",
        fmt_money(doc.card_sales)
    );
    let _ = writeln!(
        body,
        "          <tr><th>التحويلات البنكية</th><td class=\"num\">{} {cur}</td></tr>",
        fmt_money(doc.bank_transfer_sales)
    );
    let _ = writeln!(
        body,
        "          <tr><th>طرق أخرى</th><td class=\"num\">{} {cur}</td></tr>",
        fmt_money(doc.other_sales)
    );
    let _ = writeln!(
        body,
        "          <tr><th>إجمالي قبل الخصم</th><td class=\"num\">{} {cur}</td></tr>",
        fmt_money(doc.gross_subtotal)
    );
    let _ = writeln!(
        body,
        "          <tr><th>الخصومات</th><td class=\"num\">-{} {cur}</td></tr>",
        fmt_money(doc.total_discounts)
    );
    let _ = writeln!(
        body,
        "          <tr><th>الضرائب ورسوم الخدمة</th><td class=\"num\">{} {cur}</td></tr>",
        fmt_money(doc.total_tax + doc.total_service_charge)
    );
    body.push_str("        </tbody>\n      </table>\n    </div>\n    <div>\n");
    body.push_str("      <div class=\"sec-title\">الطلبات حسب النوع</div>\n");
    body.push_str("      <table>\n        <thead><tr><th>النوع</th><th>العدد</th><th>الإجمالي</th></tr></thead>\n        <tbody>\n");
    for row in &doc.by_order_type {
        let _ = writeln!(
            body,
            "          <tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{} {cur}</td></tr>",
            escape_html(order_type_ar(&row.order_type)),
            row.orders_count,
            fmt_money(row.sales_total)
        );
    }
    if doc.by_order_type.is_empty() {
        body.push_str("          <tr><td colspan=\"3\">لا توجد فواتير مكتملة حتى الآن</td></tr>\n");
    }
    body.push_str("        </tbody>\n      </table>\n");
    let _ = writeln!(
        body,
        "      <table><tbody><tr><th>إجمالي طلبات الوردية</th><td class=\"num\">{}</td><th>طلبات مفتوحة / ملغاة</th><td class=\"num\">{} / {}</td></tr></tbody></table>",
        doc.total_orders, doc.open_orders, doc.cancelled_orders
    );
    body.push_str("    </div>\n  </div>\n");

    if !doc.drivers_summary.is_empty() {
        body.push_str("  <div class=\"sec-title\">ملخص الطيارين والتوصيل</div>\n");
        body.push_str("  <table>\n    <thead><tr><th>الطيّار</th><th>عدد الطلبات</th><th>المحصّل</th><th>آجل غير محصّل</th></tr></thead>\n    <tbody>\n");
        for drv in &doc.drivers_summary {
            let _ = writeln!(
                body,
                "      <tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{} {cur}</td><td class=\"num\">{} {cur}</td></tr>",
                escape_html(&drv.driver_name),
                drv.orders_count,
                fmt_money(drv.paid_total),
                fmt_money(drv.unpaid_total)
            );
        }
        body.push_str("    </tbody>\n  </table>\n");
    }

    if !doc.top_products.is_empty() {
        body.push_str("  <div class=\"sec-title\">الأصناف المباعة خلال الوردية</div>\n");
        body.push_str("  <table>\n    <thead><tr><th>الصنف</th><th>الكمية المباعة</th><th>الإيراد</th></tr></thead>\n    <tbody>\n");
        for item in &doc.top_products {
            let _ = writeln!(
                body,
                "      <tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{} {cur}</td></tr>",
                escape_html(&item.product_name),
                crate::templates::fmt_qty_clean(item.quantity_sold),
                fmt_money(item.revenue)
            );
        }
        body.push_str("    </tbody>\n  </table>\n");
    }

    if !doc.invoices.is_empty() {
        body.push_str("  <div class=\"sec-title\">سجل الفواتير الصادرة في الوردية</div>\n");
        body.push_str("  <table>\n    <thead><tr><th># الفاتورة</th><th>رقم الطلب</th><th>النوع</th><th>الطيّار</th><th>طريقة الدفع</th><th>الحالة</th><th>الوقت</th><th>الإجمالي</th></tr></thead>\n    <tbody>\n");
        for inv in doc.invoices.iter().take(60) {
            let st_ar = if inv.status == "cancelled" {
                "ملغاة"
            } else {
                "مكتملة"
            };
            let _ = writeln!(
                body,
                "      <tr><td class=\"num\">#{}</td><td class=\"num\">{}</td><td>{}</td><td>{}</td><td>{}</td><td>{st_ar}</td><td class=\"num\">{}</td><td class=\"num\">{} {cur}</td></tr>",
                inv.invoice_id,
                inv.daily_order_number.map(|n| format!("#{n}")).unwrap_or_else(|| "—".to_string()),
                escape_html(order_type_ar(&inv.order_type)),
                escape_html(inv.driver_name.as_deref().unwrap_or("—")),
                escape_html(payment_method_ar(&inv.payment_method)),
                escape_html(&inv.created_time_display),
                fmt_money(inv.final_amount)
            );
        }
        body.push_str("    </tbody>\n  </table>\n");
    }

    if doc.opening_notes.is_some() || doc.closing_notes.is_some() {
        body.push_str("  <div class=\"notes-box\">\n");
        if let Some(n) = doc.opening_notes.as_deref() {
            let _ = writeln!(
                body,
                "    <div><strong>ملاحظات الفتح:</strong> {}</div>",
                escape_html(n)
            );
        }
        if let Some(n) = doc.closing_notes.as_deref() {
            let _ = writeln!(
                body,
                "    <div><strong>ملاحظات الإغلاق:</strong> {}</div>",
                escape_html(n)
            );
        }
        body.push_str("  </div>\n");
    }

    body.push_str("  <div class=\"sigs\">\n    <div class=\"sig-line\">توقيع الكاشير المسؤول</div>\n    <div class=\"sig-line\">اعتماد مدير الفرع / المراجع</div>\n  </div>\n");
    body.push_str("  <div style=\"text-align:center;margin-top:14px;font-size:10.5px;color:#4b5563;\">Powered by injezly.com</div>\n");
    body.push_str("</div>\n");

    let clean = layout.sanitized();
    let (dir_attr, lang_attr, title_text) = if is_en {
        ("ltr", "en", format!("Shift Report #{} (A4)", doc.shift_id))
    } else {
        ("rtl", "ar", format!("تقرير الوردية #{} (A4)", doc.shift_id))
    };
    format!(
        "<!DOCTYPE html>\n<html dir=\"{dir_attr}\" lang=\"{lang_attr}\">\n<head>\n<meta charset=\"UTF-8\" />\n<meta name=\"injezly-paper-mm\" content=\"{}\" />\n<meta name=\"injezly-printable-mm\" content=\"{}\" />\n<title>{title_text}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}</body>\n</html>",
        clean.paper_width_mm.max(210),
        clean.printable_width_mm.max(190),
    )
}

/// Renders a Cashier Shift report in either A4 (`paper_width_mm >= 140`) or calibrated Thermal roll layout.
pub fn build_shift_report_html_with_layout(
    doc: &ShiftReportDocument,
    layout: &PrinterLayoutSettings,
) -> String {
    let clean = layout.sanitized();
    if clean.paper_width_mm >= 140 {
        render_shift_report_a4_html(doc, &clean)
    } else {
        render_shift_report_thermal_html(doc, &clean)
    }
}

/// Converts ASCII digits `0..=9` to Arabic-Indic digits `٠..=٩` strictly inside
/// visible HTML `<body>` text nodes, skipping tags, `<style>`, `<script>`, `<svg>`,
/// HTML entities (`&...;`), and URLs/domains such as `injezly.com`.
pub fn localize_html_body_numerals(html: &str, numeral_system: &str) -> String {
    if !matches!(
        numeral_system.trim().to_ascii_lowercase().as_str(),
        "arabic_indic" | "arabic-indic" | "hindi" | "eastern"
    ) {
        return html.to_string();
    }

    let body_start = match html.find("<body") {
        Some(idx) => html[idx..].find('>').map(|off| idx + off + 1).unwrap_or(0),
        None => 0,
    };
    let (prefix, rest) = html.split_at(body_start);
    let mut out = String::with_capacity(html.len() + 64);
    out.push_str(prefix);

    let bytes = rest.as_bytes();
    let mut i = 0;
    let mut skip_tag_depth: Option<&'static str> = None;

    while i < bytes.len() {
        if bytes[i] == b'<' {
            let tag_end = rest[i..]
                .find('>')
                .map(|o| i + o + 1)
                .unwrap_or(bytes.len());
            let tag = &rest[i..tag_end];
            let lower = tag.to_ascii_lowercase();
            if skip_tag_depth.is_none() {
                if lower.starts_with("<style") {
                    skip_tag_depth = Some("</style");
                } else if lower.starts_with("<script") {
                    skip_tag_depth = Some("</script");
                } else if lower.starts_with("<svg") {
                    skip_tag_depth = Some("</svg");
                }
            } else if let Some(closer) = skip_tag_depth {
                if lower.starts_with(closer) {
                    skip_tag_depth = None;
                }
            }
            out.push_str(tag);
            i = tag_end;
            continue;
        }

        let next_tag = rest[i..].find('<').map(|o| i + o).unwrap_or(bytes.len());
        let text = &rest[i..next_tag];
        if skip_tag_depth.is_some() {
            out.push_str(text);
        } else {
            let chars: Vec<char> = text.chars().collect();
            let mut c = 0;
            while c < chars.len() {
                if chars[c] == '&' {
                    out.push('&');
                    c += 1;
                    while c < chars.len() && chars[c] != ';' && chars[c] != ' ' && chars[c] != '\n'
                    {
                        out.push(chars[c]);
                        c += 1;
                    }
                    if c < chars.len() && chars[c] == ';' {
                        out.push(';');
                        c += 1;
                    }
                    continue;
                }
                let rem: String = chars[c..].iter().collect();
                if rem.starts_with("http://") || rem.starts_with("https://") {
                    while c < chars.len() && !chars[c].is_whitespace() {
                        out.push(chars[c]);
                        c += 1;
                    }
                    continue;
                }
                let ch = chars[c];
                if ch.is_ascii_digit() {
                    let mapped = match ch {
                        '0' => '٠',
                        '1' => '١',
                        '2' => '٢',
                        '3' => '٣',
                        '4' => '٤',
                        '5' => '٥',
                        '6' => '٦',
                        '7' => '٧',
                        '8' => '٨',
                        '9' => '٩',
                        _ => ch,
                    };
                    out.push(mapped);
                } else {
                    out.push(ch);
                }
                c += 1;
            }
        }
        i = next_tag;
    }

    out
}

#[cfg(test)]
mod numeral_tests {
    use super::localize_html_body_numerals;

    #[test]
    fn converts_visible_body_digits_only() {
        let html = "<html><head><style>.a{font-size:12px}</style></head><body><div class=\"n1\">Total: 125.50 EGP &#39;ok&#39; <svg><path d=\"M0 10 L20 30\"/></svg><span>https://example.com/123</span> <span>2026-12-26</span></div></body></html>";
        let out = localize_html_body_numerals(html, "arabic_indic");
        assert!(out.contains("font-size:12px"));
        assert!(out.contains("class=\"n1\""));
        assert!(out.contains("١٢٥.٥٠"));
        assert!(out.contains("&#39;ok&#39;"));
        assert!(out.contains("M0 10 L20 30"));
        assert!(out.contains("https://example.com/123"));
        assert!(out.contains("٢٠٢٦-١٢-٢٦"));
        assert_eq!(localize_html_body_numerals(html, "western"), html);
    }
}

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn rejects_svg_data_url_and_css_injection_in_font_face() {
        assert!(sanitize_logo_src("data:image/svg+xml;base64,PHN2Zy8+").is_none());
        assert!(sanitize_logo_src("https://example.com/logo.svg").is_none());
        assert!(sanitize_logo_src("javascript:alert(1)").is_none());
        assert!(
            sanitize_logo_src("data:image/png;base64,iVBORw0KGgo=\"onerror=\"alert(1)").is_none()
        );
        assert!(sanitize_logo_src("data:image/png;base64,iVBORw0KGgoAAAANSUhEUg==").is_some());
        assert!(sanitize_logo_src("https://example.com/logo.png").is_some());

        let evil_fonts = vec![
            ReceiptCustomFont {
                id: "evil</style><script>".to_string(),
                name: "Evil".to_string(),
                format: "woff2".to_string(),
                data_url: "data:font/woff2;base64,AAAAABBBBBCCCCCDDDDD".to_string(),
            },
            ReceiptCustomFont {
                id: "good_font".to_string(),
                name: "EvilData".to_string(),
                format: "woff2".to_string(),
                data_url: "data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==".to_string(),
            },
            ReceiptCustomFont {
                id: "good_font2".to_string(),
                name: "EvilBreak".to_string(),
                format: "woff2".to_string(),
                data_url: "data:font/woff2;base64,AAAA')}</style><script>alert(1)".to_string(),
            },
        ];
        let css = format_font_faces(&evil_fonts);
        assert!(css.is_empty(), "expected evil fonts rejected, got: {css}");
    }
}
