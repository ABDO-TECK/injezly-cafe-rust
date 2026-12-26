use cafe_db::owner_repo::FinancialReport;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

enum CellVal {
    Text(String),
    Number(String),
}

struct SheetSpec {
    name: &'static str,
    rows: Vec<Vec<CellVal>>,
}

fn txt(s: impl Into<String>) -> CellVal {
    CellVal::Text(s.into())
}

fn num_dec(d: Decimal) -> CellVal {
    CellVal::Number(d.round_dp(2).to_string())
}

fn num_i64(n: i64) -> CellVal {
    CellVal::Number(n.to_string())
}

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\r' && c != '\t' => {}
            _ => out.push(ch),
        }
    }
    out
}

fn col_letters(mut idx_1based: usize) -> String {
    let mut buf = Vec::new();
    while idx_1based > 0 {
        let rem = (idx_1based - 1) % 26;
        buf.push((b'A' + rem as u8) as char);
        idx_1based = (idx_1based - 1) / 26;
    }
    buf.into_iter().rev().collect()
}

fn build_sheet_xml(rows: &[Vec<CellVal>]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<sheetViews><sheetView rightToLeft=\"1\" workbookViewId=\"0\"/></sheetViews>\
<sheetFormatPr defaultRowHeight=\"19\"/><sheetData>",
    );
    for (r_idx, row) in rows.iter().enumerate() {
        let row_num = r_idx + 1;
        xml.push_str(&format!("<row r=\"{row_num}\">"));
        let style_id = if r_idx == 0 { 1 } else { 0 };
        for (c_idx, cell) in row.iter().enumerate() {
            let cell_ref = format!("{}{row_num}", col_letters(c_idx + 1));
            match cell {
                CellVal::Text(s) => {
                    xml.push_str(&format!(
                        "<c r=\"{cell_ref}\" t=\"inlineStr\" s=\"{style_id}\">\
<is><t xml:space=\"preserve\">{}</t></is></c>",
                        escape_xml(s)
                    ));
                }
                CellVal::Number(n) => {
                    xml.push_str(&format!(
                        "<c r=\"{cell_ref}\" t=\"n\" s=\"{style_id}\"><v>{n}</v></c>"
                    ));
                }
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    xml
}

pub fn build_financial_report_xlsx(
    report: &FinancialReport,
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> Result<Vec<u8>, String> {
    let cur = &report.currency_code;

    // Sheet 1: Summary
    let summary_rows = vec![
        vec![txt("البند"), txt("القيمة"), txt("ملاحظات")],
        vec![
            txt("الفترة"),
            txt(format!("{start_date} → {end_date}")),
            txt(cur.clone()),
        ],
        vec![
            txt("عدد الفواتير المدفوعة"),
            num_i64(report.invoices_count),
            txt(""),
        ],
        vec![
            txt("إجمالي المبيعات (قبل الخصم)"),
            num_dec(report.gross_sales),
            txt(cur.clone()),
        ],
        vec![
            txt("الخصومات"),
            num_dec(report.total_discounts),
            txt(cur.clone()),
        ],
        vec![txt("الضرائب"), num_dec(report.total_tax), txt(cur.clone())],
        vec![
            txt("رسوم الخدمة"),
            num_dec(report.total_service_charge),
            txt(cur.clone()),
        ],
        vec![
            txt("صافي المبيعات"),
            num_dec(report.net_sales),
            txt(cur.clone()),
        ],
        vec![
            txt("متوسط الفاتورة"),
            num_dec(report.average_invoice),
            txt(cur.clone()),
        ],
        vec![
            txt("إيرادات الإضافات"),
            num_dec(report.modifiers_revenue),
            txt(cur.clone()),
        ],
        vec![
            txt("تكلفة الأصناف (COGS)"),
            num_dec(report.items_cogs),
            txt(cur.clone()),
        ],
        vec![
            txt("تكلفة الإضافات"),
            num_dec(report.modifiers_cogs),
            txt(cur.clone()),
        ],
        vec![
            txt("التكاليف اليدوية"),
            num_dec(report.manual_costs),
            txt(cur.clone()),
        ],
        vec![
            txt("إجمالي التكلفة المقدرة"),
            num_dec(report.estimated_cost),
            txt(cur.clone()),
        ],
        vec![
            txt("الربح الإجمالي"),
            num_dec(report.estimated_profit),
            txt(format!("{}%", report.profit_margin_pct.round_dp(2))),
        ],
        vec![
            txt("تكلفة الهالك"),
            num_dec(report.waste_cost),
            txt(cur.clone()),
        ],
        vec![
            txt("صافي الربح بعد الهالك"),
            num_dec(report.net_profit_after_waste),
            txt(format!(
                "{}%",
                report.net_margin_after_waste_pct.round_dp(2)
            )),
        ],
        vec![
            txt("الطلبات الملغاة"),
            num_dec(report.cancelled_orders_amount),
            txt(format!("عدد: {}", report.cancelled_orders_count)),
        ],
        vec![
            txt("الفواتير الملغاة"),
            num_dec(report.cancelled_invoices_amount),
            txt(format!("عدد: {}", report.cancelled_invoices_count)),
        ],
        vec![
            txt("الطلبات غير المحصلة"),
            num_dec(report.unpaid_orders_amount),
            txt(format!("عدد: {}", report.unpaid_orders_count)),
        ],
        vec![
            txt("قيمة المخزون الحالي"),
            num_dec(report.inventory_summary.total_stock_value),
            txt(cur.clone()),
        ],
    ];

    // Sheet 2: Daily
    let mut daily_rows = vec![vec![
        txt("التاريخ"),
        txt("الفواتير"),
        txt("الإجمالي"),
        txt("الخصم"),
        txt("الضريبة"),
        txt("الخدمة"),
        txt("الصافي"),
        txt("التكلفة"),
        txt("الهالك"),
        txt("الربح"),
        txt("الهامش %"),
        txt("الملغى"),
    ]];
    for d in &report.daily_series {
        daily_rows.push(vec![
            txt(d.date.to_string()),
            num_i64(d.invoices_count),
            num_dec(d.gross_sales),
            num_dec(d.discounts),
            num_dec(d.tax_amount),
            num_dec(d.service_charge),
            num_dec(d.net_sales),
            num_dec(d.estimated_cost),
            num_dec(d.waste_cost),
            num_dec(d.estimated_profit),
            num_dec(d.profit_margin_pct),
            num_i64(d.cancelled_orders_count),
        ]);
    }

    // Sheet 3: Products
    let mut prod_rows = vec![vec![
        txt("الصنف"),
        txt("الكمية المباعة"),
        txt("الإيرادات"),
        txt("التكلفة المقدرة"),
        txt("الربح المقدر"),
        txt("الهامش %"),
    ]];
    for p in &report.top_products {
        prod_rows.push(vec![
            txt(p.product_name.clone()),
            num_dec(p.units_sold),
            num_dec(p.revenue),
            num_dec(p.estimated_cost),
            num_dec(p.estimated_profit),
            num_dec(p.profit_margin_pct),
        ]);
    }

    // Sheet 4: Modifiers
    let mut mod_rows = vec![vec![
        txt("المجموعة"),
        txt("الإضافة"),
        txt("مرات الاختيار"),
        txt("الإيرادات"),
        txt("التكلفة المقدرة"),
    ]];
    for m in &report.top_modifiers {
        mod_rows.push(vec![
            txt(m.group_name.clone()),
            txt(m.modifier_name.clone()),
            num_dec(m.times_selected),
            num_dec(m.revenue),
            num_dec(m.estimated_cost),
        ]);
    }

    // Sheet 5: OrderTypes & Payments
    let mut otp_rows = vec![vec![
        txt("النوع"),
        txt("البند"),
        txt("العدد"),
        txt("الصافي / الإجمالي"),
        txt("التكلفة"),
        txt("الربح"),
        txt("الحصة %"),
    ]];
    for ot in &report.order_type_breakdown {
        otp_rows.push(vec![
            txt("نوع طلب"),
            txt(ot.order_type.clone()),
            num_i64(ot.invoices_count),
            num_dec(ot.net_sales),
            num_dec(ot.estimated_cost),
            num_dec(ot.estimated_profit),
            num_dec(ot.share_percent),
        ]);
    }
    for pm in &report.payment_breakdown {
        otp_rows.push(vec![
            txt("وسيلة دفع"),
            txt(pm.payment_method.clone()),
            num_i64(pm.invoices_count),
            num_dec(pm.total_amount),
            num_dec(Decimal::ZERO),
            num_dec(Decimal::ZERO),
            num_dec(Decimal::ZERO),
        ]);
    }

    // Sheet 6: Shifts, Staff & Drivers
    let mut ops_rows = vec![vec![
        txt("القسم"),
        txt("الاسم / الكاشير"),
        txt("العدد"),
        txt("الإجمالي / المتوقع"),
        txt("الفعلي / الصافي"),
        txt("الفرق / الحالة"),
    ]];
    for s in &report.shifts_summary.shifts {
        ops_rows.push(vec![
            txt("وردية"),
            txt(s.cashier_name.clone()),
            num_i64(s.invoices_count),
            num_dec(s.expected_cash),
            num_dec(s.closing_cash.unwrap_or(Decimal::ZERO)),
            txt(format!("{} ({})", s.cash_variance.round_dp(2), s.status)),
        ]);
    }
    for st in &report.staff_performance {
        ops_rows.push(vec![
            txt("موظف"),
            txt(format!("{} ({})", st.user_name, st.role)),
            num_i64(st.invoices_count),
            num_dec(st.total_sales),
            num_dec(st.average_invoice),
            txt(""),
        ]);
    }
    for dr in &report.delivery_drivers {
        ops_rows.push(vec![
            txt("طيار"),
            txt(dr.driver_name.clone()),
            num_i64(dr.orders_count),
            num_dec(dr.total_sales),
            num_dec(dr.paid_total),
            txt(""),
        ]);
    }

    let mut sheets = vec![
        SheetSpec {
            name: "Summary",
            rows: summary_rows,
        },
        SheetSpec {
            name: "Daily",
            rows: daily_rows,
        },
        SheetSpec {
            name: "Products",
            rows: prod_rows,
        },
        SheetSpec {
            name: "Modifiers",
            rows: mod_rows,
        },
        SheetSpec {
            name: "OrderTypes_Payments",
            rows: otp_rows,
        },
        SheetSpec {
            name: "Shifts_Staff_Drivers",
            rows: ops_rows,
        },
    ];

    if !report.branch_financials.is_empty() {
        let mut br_rows = vec![vec![
            txt("الفرع"),
            txt("الفواتير"),
            txt("الإجمالي"),
            txt("الخصم"),
            txt("الصافي"),
            txt("التكلفة"),
            txt("الهالك"),
            txt("الربح"),
            txt("الهامش %"),
            txt("الحصة %"),
        ]];
        for b in &report.branch_financials {
            br_rows.push(vec![
                txt(b.branch_name.clone()),
                num_i64(b.invoices_count),
                num_dec(b.gross_sales),
                num_dec(b.discounts),
                num_dec(b.net_sales),
                num_dec(b.estimated_cost),
                num_dec(b.waste_cost),
                num_dec(b.estimated_profit),
                num_dec(b.profit_margin_pct),
                num_dec(b.share_percent),
            ]);
        }
        sheets.push(SheetSpec {
            name: "Branches",
            rows: br_rows,
        });
    }

    let mut buf = Cursor::new(Vec::<u8>::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let mut ct_overrides = String::new();
        let mut wb_sheets = String::new();
        let mut wb_rels = String::new();
        for (i, sheet) in sheets.iter().enumerate() {
            let n = i + 1;
            ct_overrides.push_str(&format!(
                "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" \
ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
            ));
            wb_sheets.push_str(&format!(
                "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
                sheet.name
            ));
            wb_rels.push_str(&format!(
                "<Relationship Id=\"rId{n}\" \
Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" \
Target=\"worksheets/sheet{n}.xml\"/>"
            ));
        }
        let styles_rid = sheets.len() + 1;
        wb_rels.push_str(&format!(
            "<Relationship Id=\"rId{styles_rid}\" \
Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" \
Target=\"styles.xml\"/>"
        ));

        let content_types = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/xl/workbook.xml\" \
ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
<Override PartName=\"/xl/styles.xml\" \
ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
{ct_overrides}</Types>"
        );
        let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" \
Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" \
Target=\"xl/workbook.xml\"/></Relationships>";
        let workbook_xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<sheets>{wb_sheets}</sheets></workbook>"
        );
        let workbook_rels = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
{wb_rels}</Relationships>"
        );
        let styles_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
<fonts count=\"2\">\
<font><sz val=\"11\"/><name val=\"Calibri\"/></font>\
<font><b/><sz val=\"11\"/><color rgb=\"FFFFFFFF\"/><name val=\"Calibri\"/></font>\
</fonts>\
<fills count=\"3\">\
<fill><patternFill patternType=\"none\"/></fill>\
<fill><patternFill patternType=\"gray125\"/></fill>\
<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF1F2937\"/><bgColor indexed=\"64\"/></patternFill></fill>\
</fills>\
<borders count=\"2\">\
<border><left/><right/><top/><bottom/><diagonal/></border>\
<border><left style=\"thin\"><color rgb=\"FFD1D5DB\"/></left>\
<right style=\"thin\"><color rgb=\"FFD1D5DB\"/></right>\
<top style=\"thin\"><color rgb=\"FFD1D5DB\"/></top>\
<bottom style=\"thin\"><color rgb=\"FFD1D5DB\"/></bottom><diagonal/></border>\
</borders>\
<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
<cellXfs count=\"2\">\
<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyBorder=\"1\"/>\
<xf numFmtId=\"0\" fontId=\"1\" fillId=\"2\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"/>\
</cellXfs></styleSheet>";

        for (name, body) in [
            ("[Content_Types].xml", content_types.as_str()),
            ("_rels/.rels", root_rels),
            ("xl/workbook.xml", workbook_xml.as_str()),
            ("xl/_rels/workbook.xml.rels", workbook_rels.as_str()),
            ("xl/styles.xml", styles_xml),
        ] {
            zip.start_file(name, opts).map_err(|e| e.to_string())?;
            zip.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        }
        for (i, sheet) in sheets.iter().enumerate() {
            let path = format!("xl/worksheets/sheet{}.xml", i + 1);
            let xml = build_sheet_xml(&sheet.rows);
            zip.start_file(path, opts).map_err(|e| e.to_string())?;
            zip.write_all(xml.as_bytes()).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?;
    }

    Ok(buf.into_inner())
}
