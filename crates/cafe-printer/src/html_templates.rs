//! Faithful HTML/CSS receipt and kitchen ticket templates matching the legacy Injezly Cafe layout
//! and exact millimeter print measurements (80mm and 58mm thermal rolls).

use crate::templates::{KitchenTicketDocument, PrinterProfile, ReceiptDocument};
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
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("data:image/")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with('/')
    {
        Some(trimmed)
    } else {
        None
    }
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

fn legacy_thermal_css(paper_width_mm: i32, logo_height: &str) -> String {
    let is_58 = paper_width_mm <= 58;
    let roll_mm = if is_58 { 58 } else { 80 };
    let h2_size = if is_58 { "4.2mm" } else { "5mm" };
    let title_size = if is_58 { "3.8mm" } else { "4.5mm" };
    let info_size = if is_58 { "2.8mm" } else { "3.5mm" };
    let cell_size = if is_58 { "2.7mm" } else { "3.5mm" };
    let cell_pad = if is_58 { "1mm" } else { "1.5mm" };
    let footer_size = if is_58 { "2.9mm" } else { "3.5mm" };
    let brand_size = if is_58 { "3.2mm" } else { "4mm" };
    let qr_size = if is_58 { "16mm" } else { "20mm" };

    format!(
        r#"@page {{
    size: {roll_mm}mm auto;
    margin: 0 !important;
    padding: 0 !important;
}}
* {{
    margin: 0 !important;
    padding: 0 !important;
    box-sizing: border-box !important;
}}
html, body {{
    font-family: Arial, 'Tahoma', 'DejaVu Sans', sans-serif !important;
    font-size: 10px !important;
    font-weight: 900 !important;
    line-height: 1.3 !important;
    color: #000000 !important;
    background: #ffffff !important;
    width: 100% !important;
    direction: rtl !important;
    unicode-bidi: embed !important;
    -webkit-print-color-adjust: exact !important;
    print-color-adjust: exact !important;
}}
.invoice-container {{
    width: 100% !important;
    padding: 1mm !important;
    background: #ffffff !important;
}}
.invoice-header {{
    text-align: center !important;
    margin-bottom: 4mm !important;
    padding-bottom: 3mm !important;
}}
.invoice-header img,
.logo-image {{
    max-height: {logo_height} !important;
    max-width: 100% !important;
    width: auto !important;
    height: auto !important;
    object-fit: contain !important;
    display: block !important;
    margin: 0 auto 2mm auto !important;
}}
.invoice-header h2 {{
    font-size: {h2_size} !important;
    font-weight: 900 !important;
    margin: 2mm 0 !important;
    font-family: Arial, 'Tahoma', 'DejaVu Sans', sans-serif !important;
    direction: rtl !important;
    color: #000000 !important;
}}
.invoice-header p {{
    font-size: {info_size} !important;
    margin: 1mm 0 !important;
    font-family: Arial, 'Tahoma', 'DejaVu Sans', sans-serif !important;
    font-weight: 900 !important;
    direction: rtl !important;
    color: #000000 !important;
}}
.invoice-title {{
    font-size: {title_size} !important;
    font-weight: 900 !important;
    margin: 2mm 0 !important;
    text-align: center !important;
    direction: rtl !important;
    font-family: Arial, 'Tahoma', 'DejaVu Sans', sans-serif !important;
    color: #000000 !important;
}}
.invoice-details {{
    margin: 2mm 0 !important;
    padding-bottom: 2mm !important;
}}
.invoice-details .row {{
    display: grid !important;
    grid-template-columns: 1fr 1fr !important;
    gap: 2mm !important;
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
    gap: 2mm !important;
    margin: 1mm 0 !important;
    font-size: {info_size} !important;
    direction: rtl !important;
    text-align: right !important;
}}
.info-row span:first-child {{
    font-weight: 800 !important;
    color: #000000 !important;
}}
.table {{
    width: 100% !important;
    border-collapse: collapse !important;
    margin: 2mm 0 !important;
}}
.table th, .table td {{
    padding: {cell_pad} !important;
    font-size: {cell_size} !important;
    border: 1.5pt solid #000000 !important;
    text-align: center !important;
    vertical-align: middle !important;
    font-family: Arial, 'Tahoma', 'DejaVu Sans', sans-serif !important;
    font-weight: 700 !important;
    direction: rtl !important;
    color: #000000 !important;
    background-color: #ffffff !important;
}}
.table th {{
    background-color: #ffffff !important;
    font-weight: 900 !important;
    color: #000000 !important;
}}
.text-start {{
    text-align: right !important;
}}
.text-center {{
    text-align: center !important;
}}
.fw-bold {{
    font-weight: 900 !important;
}}
.order-notes-box {{
    margin: 2mm 0 !important;
    padding: 2mm !important;
    border: 1.5pt solid #000000 !important;
    font-size: {info_size} !important;
    font-weight: 700 !important;
    color: #000000 !important;
    direction: rtl !important;
    text-align: right !important;
    background: #ffffff !important;
}}
.order-notes-box h6 {{
    font-size: {info_size} !important;
    font-weight: 900 !important;
    margin-bottom: 1mm !important;
}}
.invoice-footer {{
    text-align: center !important;
    margin: 3mm 0 !important;
    padding: 2mm 0 !important;
    font-size: {footer_size} !important;
    font-weight: 700 !important;
    color: #000000 !important;
}}
.branch-info {{
    margin-bottom: 3mm !important;
    padding-bottom: 2mm !important;
}}
.branch-info p {{
    margin: 0.5mm 0 !important;
    padding: 0 !important;
}}
.invoice-footer > p {{
    margin: 2mm 0 !important;
    padding: 1mm 0 !important;
}}
.qr-code {{
    text-align: center !important;
    margin: 4mm 0 !important;
    padding: 2mm 0 !important;
}}
.qr-code svg,
.qr-code img {{
    width: {qr_size} !important;
    height: {qr_size} !important;
    max-width: {qr_size} !important;
    max-height: {qr_size} !important;
    margin: 1mm auto !important;
    display: block !important;
}}
.qr-code p {{
    font-size: {footer_size} !important;
    font-weight: 700 !important;
    color: #000000 !important;
    margin-top: 1mm !important;
}}
.footer-text {{
    width: 100% !important;
    text-align: center !important;
    font-size: {brand_size} !important;
    font-weight: 700 !important;
    color: #000000 !important;
    margin-top: 3mm !important;
    padding: 3mm 0 !important;
    background: #ffffff !important;
}}"#
    )
}

/// Renders the exact legacy customer receipt HTML/CSS document for 80mm or 58mm thermal rolls.
pub fn build_receipt_html(doc: &ReceiptDocument, paper_width_mm: i32) -> String {
    let is_58 = paper_width_mm <= 58;
    let logo_h = logo_height_mm(&doc.logo_size, is_58);
    let css = legacy_thermal_css(paper_width_mm, logo_h);

    let mut body = String::with_capacity(4096);
    body.push_str("<div class=\"invoice-container\">\n");
    body.push_str("  <div class=\"invoice-header\">\n");

    if let Some(logo_src) = sanitize_logo_src(&doc.cafe_logo) {
        let _ = writeln!(
            body,
            "    <img src=\"{}\" alt=\"شعار المقهى\" class=\"logo-image\" />",
            escape_html(logo_src)
        );
    }

    let _ = writeln!(body, "    <h2>{}</h2>", escape_html(&doc.cafe_name));

    body.push_str("    <div class=\"invoice-title\">");
    if doc.is_manual_invoice {
        let _ = write!(body, "رقم الفاتورة: {}", doc.invoice_id);
    } else if let Some(daily_num) = doc.daily_order_number {
        let _ = write!(body, "رقم الطلب: #{daily_num}");
    } else {
        let _ = write!(body, "رقم الفاتورة: #{}", doc.invoice_id);
    }
    body.push_str("</div>\n");
    body.push_str("  </div>\n");

    // Invoice 2-column details grid
    body.push_str("  <div class=\"invoice-details\">\n");
    body.push_str("    <div class=\"row\">\n");
    body.push_str("      <div class=\"col-6\">\n");
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>التاريخ :</span><span>{}</span></div>",
        escape_html(&doc.created_date_display)
    );
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>الوقت :</span><span style=\"direction: ltr; text-align: right;\">{}</span></div>",
        escape_html(&doc.created_time_display)
    );
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>الكاشير:</span><span>{}</span></div>",
        escape_html(&doc.cashier_name)
    );
    body.push_str("      </div>\n");

    body.push_str("      <div class=\"col-6\">\n");
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>الفرع:</span><span>{}</span></div>",
        escape_html(&doc.branch_name)
    );

    match doc.order_type.as_deref() {
        Some("delivery") => {
            body.push_str(
                "        <div class=\"info-row\"><span>نوع الطلب:</span><span>دليفري</span></div>\n",
            );
            if let Some(cname) = doc
                .customer_name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                let _ = writeln!(
                    body,
                    "        <div class=\"info-row\"><span>اسم العميل:</span><span>{}</span></div>",
                    escape_html(cname)
                );
            }
            if let Some(cphone) = doc
                .customer_phone
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                let _ = writeln!(
                    body,
                    "        <div class=\"info-row\"><span>رقم الهاتف:</span><span>{}</span></div>",
                    escape_html(cphone)
                );
            }
            if let Some(caddr) = doc
                .customer_address
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                let _ = writeln!(
                    body,
                    "        <div class=\"info-row\"><span>العنوان:</span><span>{}</span></div>",
                    escape_html(caddr)
                );
            }
            if let Some(dname) = doc.driver_name.as_deref().filter(|s| !s.trim().is_empty()) {
                let _ = writeln!(
                    body,
                    "        <div class=\"info-row\"><span>الطيار:</span><span>{}</span></div>",
                    escape_html(dname)
                );
            }
        }
        Some("takeaway") => {
            body.push_str(
                "        <div class=\"info-row\"><span>نوع الطلب:</span><span>تيكاواي</span></div>\n",
            );
            if let Some(cname) = doc
                .customer_name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                let _ = writeln!(
                    body,
                    "        <div class=\"info-row\"><span>اسم العميل:</span><span>{}</span></div>",
                    escape_html(cname)
                );
            }
            if let Some(cphone) = doc
                .customer_phone
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                let _ = writeln!(
                    body,
                    "        <div class=\"info-row\"><span>رقم الهاتف:</span><span>{}</span></div>",
                    escape_html(cphone)
                );
            }
        }
        _ => {
            let tbl_label = if doc.is_manual_invoice {
                "فاتورة يدوية".to_string()
            } else {
                doc.table_number
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "-".to_string())
            };
            let _ = writeln!(
                body,
                "        <div class=\"info-row\"><span>رقم الطاولة:</span><span>{}</span></div>",
                escape_html(&tbl_label)
            );
            if let Some(wname) = doc.waiter_name.as_deref().filter(|s| !s.trim().is_empty()) {
                let _ = writeln!(
                    body,
                    "        <div class=\"info-row\"><span>النادل:</span><span>{}</span></div>",
                    escape_html(wname)
                );
            }
        }
    }

    body.push_str("      </div>\n");
    body.push_str("    </div>\n");
    body.push_str("  </div>\n");

    // 5-column bordered table matching print_invoice.php
    body.push_str("  <table class=\"table\">\n");
    body.push_str("    <thead>\n");
    body.push_str("      <tr>\n");
    body.push_str("        <th>#</th>\n");
    body.push_str("        <th>المنتج</th>\n");
    body.push_str("        <th class=\"text-center\">الكمية</th>\n");
    body.push_str("        <th class=\"text-start\">السعر</th>\n");
    body.push_str("        <th class=\"text-start\">الإجمالي</th>\n");
    body.push_str("      </tr>\n");
    body.push_str("    </thead>\n");
    body.push_str("    <tbody>\n");

    if doc.items.is_empty() {
        body.push_str(
            "      <tr><td colspan=\"5\" class=\"text-center\">لا توجد منتجات في هذه الفاتورة</td></tr>\n",
        );
    } else {
        for (idx, item) in doc.items.iter().enumerate() {
            let _ = writeln!(
                body,
                "      <tr><td>{}</td><td>{}</td><td class=\"text-center\">{}</td><td class=\"text-start\">{}</td><td class=\"text-start\">{}</td></tr>",
                idx + 1,
                escape_html(&item.product_name),
                item.quantity,
                fmt_money(item.unit_price),
                fmt_money(item.line_total),
            );
        }
    }
    body.push_str("    </tbody>\n");

    // Totals footer
    let has_discount = doc.discount > Decimal::ZERO;
    let has_service = doc.service_charge > Decimal::ZERO;
    let has_tax = doc.tax_rate > Decimal::ZERO || doc.tax_amount > Decimal::ZERO;
    let show_subtotal = has_discount || has_service || has_tax;

    body.push_str("    <tfoot>\n");
    if show_subtotal {
        let _ = writeln!(
            body,
            "      <tr><th colspan=\"4\" class=\"text-start\">المجموع الفرعي</th><th class=\"text-start\">{}</th></tr>",
            fmt_money(doc.subtotal)
        );
    }
    if has_tax {
        let _ = writeln!(
            body,
            "      <tr><th colspan=\"4\" class=\"text-start\">ضريبة القيمة المضافة ({}%)</th><th class=\"text-start\">{}</th></tr>",
            doc.tax_rate,
            fmt_money(doc.tax_amount)
        );
    }
    if has_service {
        let rate_suffix = if doc.service_charge_rate > Decimal::ZERO {
            format!(" ({}%)", doc.service_charge_rate)
        } else {
            String::new()
        };
        let _ = writeln!(
            body,
            "      <tr><th colspan=\"4\" class=\"text-start\">رسوم الخدمة{}</th><th class=\"text-start\">{}</th></tr>",
            rate_suffix,
            fmt_money(doc.service_charge)
        );
    }
    if has_discount {
        let pct = if doc.subtotal > Decimal::ZERO {
            (doc.discount / doc.subtotal) * Decimal::from(100)
        } else {
            Decimal::ZERO
        };
        let _ = writeln!(
            body,
            "      <tr><th colspan=\"4\" class=\"text-start\">الخصم ({:.2}%)</th><th class=\"text-start\">{}</th></tr>",
            pct,
            fmt_money(doc.discount)
        );
    }

    let final_label = if has_tax {
        "المجموع مع الضريبة"
    } else {
        "المجموع النهائي"
    };
    let _ = writeln!(
        body,
        "      <tr><th colspan=\"4\" class=\"text-start fw-bold\">{}</th><th class=\"text-start fw-bold\">{}</th></tr>",
        final_label,
        fmt_money(doc.final_amount)
    );
    let _ = writeln!(
        body,
        "      <tr><th colspan=\"4\" class=\"text-start\">طريقة الدفع</th><th class=\"text-start\">{}</th></tr>",
        escape_html(payment_method_ar(&doc.payment_method))
    );
    body.push_str("    </tfoot>\n");
    body.push_str("  </table>\n");

    // Receipt footer (QR Code + Branch Address/Phone + Message)
    let qr_payload = if doc.qr_code_url.trim().is_empty() {
        format!(
            "Invoice:{}|Date:{}|Amount:{:.2}",
            doc.invoice_id, doc.created_date_display, doc.final_amount
        )
    } else {
        doc.qr_code_url.trim().to_string()
    };

    body.push_str("  <div class=\"invoice-footer\">\n");
    if let Some(qr_svg) = render_qr_svg(&qr_payload) {
        body.push_str("    <div class=\"qr-code\">\n");
        let _ = writeln!(body, "      {qr_svg}");
        body.push_str("      <p>امسح الـ QR Code</p>\n");
        body.push_str("    </div>\n");
    }

    if !doc.branch_address.trim().is_empty()
        || doc
            .branch_phone
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty())
    {
        body.push_str("    <div class=\"branch-info\">\n");
        if !doc.branch_address.trim().is_empty() {
            let _ = writeln!(
                body,
                "      <p><strong>العنوان:</strong> {}</p>",
                escape_html(&doc.branch_address)
            );
        }
        if let Some(phone) = doc.branch_phone.as_deref().filter(|p| !p.trim().is_empty()) {
            let _ = writeln!(
                body,
                "      <p><strong>الهاتف:</strong> {}</p>",
                escape_html(phone)
            );
        }
        body.push_str("    </div>\n");
    }

    let footer_msg = if doc.receipt_footer.trim().is_empty() {
        "شكراً لزيارتكم. نتمنى لكم تجربة ممتعة ونرحب بزيارتكم مرة أخرى."
    } else {
        doc.receipt_footer.trim()
    };
    let _ = writeln!(body, "    <p>{}</p>", escape_html_nl2br(footer_msg));
    body.push_str("  </div>\n");

    body.push_str(
        "  <div class=\"footer-text\">powered by injezly<br />phone: 01096352154</div>\n",
    );
    body.push_str("</div>\n");

    format!(
        "<!DOCTYPE html>\n<html dir=\"rtl\" lang=\"ar\">\n<head>\n<meta charset=\"UTF-8\" />\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n<title>طباعة الفاتورة #{}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}</body>\n</html>",
        doc.invoice_id
    )
}

/// Renders the exact legacy kitchen/barista ticket HTML/CSS document for 80mm or 58mm thermal rolls.
pub fn build_kitchen_ticket_html(doc: &KitchenTicketDocument, paper_width_mm: i32) -> String {
    let is_58 = paper_width_mm <= 58;
    let css = legacy_thermal_css(paper_width_mm, logo_height_mm("small", is_58));

    let ticket_num = doc
        .daily_order_number
        .map(|n| format!("#{n}"))
        .unwrap_or_else(|| format!("#{}", doc.order_id));

    let heading_label = if doc.order_type == "dine_in" {
        "طلب مؤقت للمطبخ"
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
        "    <div class=\"invoice-title\">{heading_label}<br />رقم الطلب: {ticket_num}</div>"
    );
    body.push_str("  </div>\n");

    // 2-column order metadata matching print_order_delivery.php / waiter/print_order.php
    body.push_str("  <div class=\"invoice-details\">\n");
    body.push_str("    <div class=\"row\">\n");
    body.push_str("      <div class=\"col-6\">\n");
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>التاريخ :</span><span>{}</span></div>",
        escape_html(&doc.created_date_display)
    );
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>الوقت :</span><span style=\"direction: ltr; text-align: right;\">{}</span></div>",
        escape_html(&doc.created_time_display)
    );
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>حالة الطلب:</span><span>{}</span></div>",
        escape_html(order_status_ar(&doc.order_status))
    );
    body.push_str("      </div>\n");

    body.push_str("      <div class=\"col-6\">\n");
    let _ = writeln!(
        body,
        "        <div class=\"info-row\"><span>الفرع:</span><span>{}</span></div>",
        escape_html(&doc.branch_name)
    );

    if doc.order_type == "dine_in" {
        let tbl_str = doc
            .table_number
            .map(|n| n.to_string())
            .unwrap_or_else(|| "-".to_string());
        let _ = writeln!(
            body,
            "        <div class=\"info-row\"><span>رقم الطاولة:</span><span>{}</span></div>",
            escape_html(&tbl_str)
        );
        if let Some(staff) = doc.staff_name.as_deref().filter(|s| !s.trim().is_empty()) {
            let _ = writeln!(
                body,
                "        <div class=\"info-row\"><span>النادل:</span><span>{}</span></div>",
                escape_html(staff)
            );
        }
    } else {
        let kind_label = if doc.order_type == "delivery" {
            "دليفري"
        } else {
            "تيكاواي"
        };
        let _ = writeln!(
            body,
            "        <div class=\"info-row\"><span>نوع الطلب:</span><span>{kind_label}</span></div>"
        );
        if let Some(staff) = doc.staff_name.as_deref().filter(|s| !s.trim().is_empty()) {
            let _ = writeln!(
                body,
                "        <div class=\"info-row\"><span>الكاشير:</span><span>{}</span></div>",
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
                "        <div class=\"info-row\"><span>العميل:</span><span>{}</span></div>",
                escape_html(cust)
            );
        }
    }

    body.push_str("      </div>\n");
    body.push_str("    </div>\n");
    body.push_str("  </div>\n");

    // 4-column bordered table (#, المنتج, الكمية, الملاحظات)
    body.push_str("  <table class=\"table\">\n");
    body.push_str("    <thead>\n");
    body.push_str("      <tr>\n");
    body.push_str("        <th>#</th>\n");
    body.push_str("        <th>المنتج</th>\n");
    body.push_str("        <th class=\"text-center\">الكمية</th>\n");
    body.push_str("        <th>الملاحظات</th>\n");
    body.push_str("      </tr>\n");
    body.push_str("    </thead>\n");
    body.push_str("    <tbody>\n");

    for (idx, item) in doc.items.iter().enumerate() {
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

        let _ = writeln!(
            body,
            "      <tr><td>{}</td><td>{}</td><td class=\"text-center\">{}</td><td>{}</td></tr>",
            idx + 1,
            escape_html(&product_title),
            item.quantity,
            escape_html(note_cell)
        );
    }

    body.push_str("    </tbody>\n");
    body.push_str("  </table>\n");

    if let Some(note) = doc.notes.as_deref().filter(|s| !s.trim().is_empty()) {
        body.push_str("  <div class=\"order-notes-box\">\n");
        body.push_str("    <h6>ملاحظات الطلب:</h6>\n");
        let _ = writeln!(body, "    <p>{}</p>", escape_html_nl2br(note));
        body.push_str("  </div>\n");
    }

    body.push_str("  <div class=\"invoice-footer\">\n");
    body.push_str(
        "    <p>ملاحظة: هذا ليس إيصالاً نهائياً. يرجى التوجه إلى الكاشير للحصول على الفاتورة.</p>\n",
    );
    if !doc.receipt_footer.trim().is_empty() {
        let _ = writeln!(
            body,
            "    <p>{}</p>",
            escape_html_nl2br(doc.receipt_footer.trim())
        );
    }
    body.push_str("  </div>\n");
    body.push_str("</div>\n");

    format!(
        "<!DOCTYPE html>\n<html dir=\"rtl\" lang=\"ar\">\n<head>\n<meta charset=\"UTF-8\" />\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n<title>طباعة الطلب #{}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}</body>\n</html>",
        doc.order_id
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
    let is_58 = profile.paper_width_mm <= 58;
    let css = legacy_thermal_css(profile.paper_width_mm, logo_height_mm("small", is_58));
    let width_label = if is_58 { "58mm" } else { "80mm" };

    let body = format!(
        r#"<div class="invoice-container">
  <div class="invoice-header">
    <h2>{cafe}</h2>
    <div class="invoice-title">اختبار محرك الطباعة المدمج<br />{printer}</div>
  </div>
  <div class="invoice-details">
    <div class="row">
      <div class="col-6">
        <div class="info-row"><span>الفرع:</span><span>{branch}</span></div>
        <div class="info-row"><span>عرض الرول:</span><span style="direction: ltr;">{width_label}</span></div>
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
        <th>#</th>
        <th>البند</th>
        <th>النتيجة</th>
      </tr>
    </thead>
    <tbody>
      <tr><td>1</td><td>دعم اللغة العربية (RTL)</td><td>ممتاز ✓</td></tr>
      <tr><td>2</td><td>الخطوط والحدود الحرارية</td><td>1.5pt ✓</td></tr>
      <tr><td>3</td><td>النسخ المرسلة</td><td>{copies}</td></tr>
    </tbody>
  </table>
  <div class="invoice-footer">
    <p>تمت المعايرة بنجاح عبر المحرك الصامت المدمج (بديل QZ Tray)</p>
  </div>
  <div class="footer-text">powered by injezly<br />phone: 01096352154</div>
</div>"#,
        cafe = escape_html(cafe_name),
        printer = escape_html(&profile.name),
        branch = escape_html(branch_name),
        width_label = width_label,
        conn = escape_html(connection_label),
        ts = escape_html(timestamp_display),
        copies = profile.copies.max(1)
    );

    format!(
        "<!DOCTYPE html>\n<html dir=\"rtl\" lang=\"ar\">\n<head>\n<meta charset=\"UTF-8\" />\n<title>اختبار الطابعة</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}\n</body>\n</html>"
    )
}
