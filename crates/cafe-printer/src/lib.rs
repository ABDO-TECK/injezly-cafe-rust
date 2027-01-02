pub mod driver_profile;
pub mod escpos;
pub mod html_templates;
pub mod templates;
pub mod transport;

pub use driver_profile::{
    classify_driver_profile, layout_from_driver_metrics, DetectedSystemPrinter, DriverPaperMetrics,
    DriverProbeInput, PrinterLayoutSettings,
};
pub use escpos::{columns_for_paper_width, Align, EscPosBuilder, TextSize};
pub use html_templates::{
    build_kitchen_ticket_html, build_kitchen_ticket_html_with_layout, build_receipt_html,
    build_receipt_html_with_layout, build_sample_preview_html,
    build_sample_preview_html_with_settings, build_shift_report_html_with_layout,
    build_test_slip_html, localize_html_body_numerals, SamplePreviewSettings,
};
pub use templates::{
    build_cash_drawer_kick, build_kitchen_ticket_escpos, build_receipt_escpos,
    build_test_slip_escpos, consolidate_receipt_items, filter_receipt_modifiers,
    is_paid_modifier_label, render_shift_report, KitchenColumnsConfig, KitchenTicketDocument,
    KitchenTicketLineItem, PrintTemplateSettings, PrinterProfile, ReceiptColumnWidths,
    ReceiptColumnsConfig, ReceiptCustomFont, ReceiptDetailSlot, ReceiptDocument, ReceiptFieldSlot,
    ReceiptLineItem, ReceiptTablesConfig, ReceiptTextStyle, ReceiptTypographyConfig,
    RenderedPrintJob, ShiftReportDocument, ShiftReportDriverItem, ShiftReportInvoiceItem,
    ShiftReportOrderTypeItem, ShiftReportProductItem, TableSectionStyle, DEFAULT_QR_CODE_URL,
};
pub use transport::{
    detect_lan_ipv4_addresses, discover_system_printers, discover_system_printers_detailed,
    dispatch_escpos, probe_system_printer_driver_metrics, validate_printer_target, DispatchOutcome,
    HtmlPrintBackend, HtmlPrintFuture, HtmlPrintRequest, PdfPreviewFuture, PrinterConnectionType,
    PrinterError, PrinterPrintMode,
};

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    #[test]
    fn escpos_builder_emits_init_align_bold_qr_drawer_and_cut() {
        let mut b = EscPosBuilder::new();
        b.init()
            .codepage(0)
            .align(Align::Center)
            .bold(true)
            .line("INJEZLY CAFE")
            .qr_code("https://injezly.example/inv/1", 5)
            .open_cash_drawer()
            .cut_partial();

        let (bytes, preview) = b.into_parts();
        assert!(bytes.starts_with(&[0x1B, 0x40]));
        assert!(bytes.windows(2).any(|w| w == [0x1B, 0x70]));
        assert!(bytes.windows(4).any(|w| w == [0x1D, 0x56, 0x42, 0x00]));
        assert!(bytes.windows(3).any(|w| w == [0x1D, 0x28, 0x6B]));
        assert!(preview.contains("INJEZLY CAFE"));
        assert!(preview.contains("[QR: https://injezly.example/inv/1]"));
    }

    #[test]
    fn receipt_template_renders_80mm_and_58mm_with_preview() {
        let doc = ReceiptDocument {
            invoice_id: 42,
            daily_order_number: Some(7),
            cafe_name: "Injezly Industrial".to_string(),
            cafe_logo: String::new(),
            logo_size: "small".to_string(),
            branch_name: "Main Branch".to_string(),
            branch_address: "123 Nile St".to_string(),
            branch_phone: Some("01000000000".to_string()),
            cashier_name: "Omar".to_string(),
            payment_method: "cash".to_string(),
            order_type: Some("dine_in".to_string()),
            table_number: Some(4),
            waiter_name: Some("Ali".to_string()),
            customer_name: None,
            customer_phone: None,
            customer_address: None,
            driver_name: None,
            is_manual_invoice: false,
            created_at_display: "2026-12-10 12:30".to_string(),
            created_date_display: "2026-12-10".to_string(),
            created_time_display: "12:30 PM".to_string(),
            subtotal: dec!(100.00),
            discount: dec!(10.00),
            tax_rate: dec!(14.00),
            tax_amount: dec!(12.60),
            service_charge: dec!(0.00),
            service_charge_rate: dec!(0.00),
            final_amount: dec!(102.60),
            amount_paid: Some(dec!(120.00)),
            change_amount: Some(dec!(17.40)),
            currency_symbol: "EGP".to_string(),
            receipt_footer: "Thank you!".to_string(),
            qr_code_url: String::new(),
            items: vec![ReceiptLineItem {
                product_name: "Flat White".to_string(),
                quantity: dec!(2),
                unit_price: dec!(50.00),
                line_total: dec!(100.00),
                notes: Some("Extra shot".to_string()),
                modifiers: vec!["Caramel (+5.00)".to_string()],
            }],
            template: PrintTemplateSettings::default(),
            lang: "ar".to_string(),
        };

        let profile80 = PrinterProfile {
            name: "POS-80".to_string(),
            paper_width_mm: 80,
            auto_cut: true,
            open_cash_drawer: true,
            codepage: 0,
            copies: 1,
            layout: PrinterLayoutSettings::for_paper_width(80),
        };
        let r80 = build_receipt_escpos(&doc, &profile80, None);
        assert!(r80.preview_text.contains("Flat White"));
        assert!(r80.preview_text.contains("102.60 EGP"));
        assert!(r80.escpos_bytes.windows(2).any(|w| w == [0x1B, 0x70]));
        let html80 = r80.html_document.as_deref().unwrap();
        assert!(html80.contains("dir=\"rtl\""));
        assert!(html80.contains("injezly-paper-mm\" content=\"80\""));
        assert!(html80.contains("width: 72mm !important;"));
        assert!(html80.contains("1.00pt solid #000000"));
        assert!(html80.contains("Powered by injezly.com"));
        assert!(!html80.contains("powered by injezly<br"));
        assert!(!html80.contains("01096352154"));
        assert!(html80.contains("items-table"));
        assert!(html80.contains("totals-table"));
        assert!(html80.contains("<colgroup>"));
        assert!(html80.contains("<svg"));

        let mut profile58 = profile80;
        profile58.paper_width_mm = 58;
        profile58.open_cash_drawer = false;
        profile58.layout = PrinterLayoutSettings::for_paper_width(58);
        let r58 = build_receipt_escpos(&doc, &profile58, None);
        assert!(r58
            .preview_text
            .contains("--------------------------------"));
        assert!(!r58.escpos_bytes.windows(2).any(|w| w == [0x1B, 0x70]));
        let html58 = r58.html_document.as_deref().unwrap();
        assert!(html58.contains("injezly-paper-mm\" content=\"58\""));
        assert!(html58.contains("width: 48mm !important;"));
        assert!(html58.contains("0.75pt solid #000000"));

        let custom_layout = PrinterLayoutSettings {
            paper_width_mm: 72,
            printable_width_mm: 66,
            font_size_px: 9,
            font_weight: 500,
            border_width_pt: 0.5,
            margin_mm: 3,
            print_scale: 88,
            line_height_pct: 115,
        };
        let custom_html = build_receipt_html_with_layout(&doc, &custom_layout);
        assert!(custom_html.contains("injezly-paper-mm\" content=\"72\""));
        assert!(custom_html.contains("width: 66mm !important;"));
        assert!(custom_html.contains("font-size: 9.00px !important;"));
        assert!(custom_html.contains("font-weight: 500 !important;"));
        assert!(custom_html.contains("0.50pt solid #000000"));
    }

    #[test]
    fn kitchen_ticket_template_groups_categories_without_drawer_kick() {
        let doc = KitchenTicketDocument {
            order_id: 99,
            daily_order_number: Some(15),
            cafe_name: "Injezly Industrial".to_string(),
            branch_name: "Main Branch".to_string(),
            order_type: "dine_in".to_string(),
            order_status: "pending".to_string(),
            table_number: Some(4),
            staff_name: Some("Waiter Ali".to_string()),
            customer_name: None,
            notes: Some("Serve together".to_string()),
            receipt_footer: "Thank you!".to_string(),
            created_at_display: "12:35".to_string(),
            created_date_display: "2026-12-10".to_string(),
            created_time_display: "12:35 PM".to_string(),
            is_modified: false,
            items: vec![
                KitchenTicketLineItem {
                    category_name: "Coffee".to_string(),
                    product_name: "Espresso".to_string(),
                    variant_size: Some("Double".to_string()),
                    quantity: dec!(2),
                    notes: Some("Extra hot".to_string()),
                    modifiers: vec!["Clove".to_string(), "Mint".to_string()],
                    is_new: false,
                    is_already_done: false,
                },
                KitchenTicketLineItem {
                    category_name: "Food".to_string(),
                    product_name: "Croissant".to_string(),
                    variant_size: None,
                    quantity: dec!(1),
                    notes: None,
                    modifiers: Vec::new(),
                    is_new: false,
                    is_already_done: false,
                },
            ],
            template: PrintTemplateSettings::default(),
            lang: "ar".to_string(),
        };
        let profile = PrinterProfile {
            name: "Kitchen-80".to_string(),
            paper_width_mm: 80,
            auto_cut: true,
            open_cash_drawer: true,
            codepage: 0,
            copies: 1,
            layout: PrinterLayoutSettings::for_paper_width(80),
        };
        let rendered = build_kitchen_ticket_escpos(&doc, &profile);
        assert!(rendered.preview_text.contains("KITCHEN #15"));
        assert!(rendered.preview_text.contains("[Coffee]"));
        assert!(rendered.preview_text.contains("[Food]"));
        assert!(rendered.preview_text.contains("Extra hot"));
        assert!(!rendered.escpos_bytes.windows(2).any(|w| w == [0x1B, 0x70]));
        let html = rendered.html_document.as_deref().unwrap();
        assert!(html.contains("+ Clove"));
        assert!(html.contains("+ Mint"));
        assert!(html.contains("طلب مؤقت للمطبخ"));
        assert!(html.contains("Espresso - Double"));
        assert!(html.contains("Serve together"));
    }

    #[tokio::test]
    async fn tcp_transport_dispatches_exact_bytes_to_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            socket.read_to_end(&mut buf).await.unwrap();
            buf
        });

        let payload = b"\x1B\x40HELLO_PRINTER\n\x1DV\x42\x00";
        let outcome = dispatch_escpos(PrinterConnectionType::NetworkTcp, &addr, payload, 1)
            .await
            .unwrap();
        assert!(outcome.dispatched_hardware);
        assert_eq!(outcome.bytes_sent, payload.len());

        let received = server.await.unwrap();
        assert_eq!(received, payload);
    }

    #[tokio::test]
    async fn raw_device_transport_writes_exact_bytes_and_copies() {
        let temp_path =
            std::env::temp_dir().join(format!("injezly_raw_printer_{}.bin", std::process::id()));
        tokio::fs::write(&temp_path, &[]).await.unwrap();

        let payload = b"\x1B\x40TEST\n";
        let path_str = temp_path.to_string_lossy();
        assert!(
            dispatch_escpos(PrinterConnectionType::RawDevice, &path_str, payload, 2)
                .await
                .is_err()
        );
        let outcome = transport::write_raw_device_bytes(&path_str, payload, 2)
            .await
            .unwrap();
        assert!(outcome.dispatched_hardware);
        assert_eq!(outcome.bytes_sent, payload.len() * 2);

        let disk = tokio::fs::read(&temp_path).await.unwrap();
        let _ = tokio::fs::remove_file(&temp_path).await;
        assert_eq!(disk, b"\x1B\x40TEST\n\x1B\x40TEST\n");
    }

    #[test]
    fn shift_report_renders_thermal_80mm_and_a4_layouts() {
        let doc = ShiftReportDocument {
            shift_id: 42,
            cafe_name: "Injezly Cafe".to_string(),
            branch_name: "الفرع الرئيسي".to_string(),
            branch_address: "القاهرة".to_string(),
            branch_phone: Some("0100000000".to_string()),
            cashier_name: "أحمد كاشير".to_string(),
            status: "closed".to_string(),
            opened_at_display: "2026-12-12 09:00".to_string(),
            closed_at_display: Some("2026-12-12 17:00".to_string()),
            currency_symbol: "ج.م".to_string(),
            opening_cash: dec!(500.00),
            closing_cash: Some(dec!(1450.00)),
            expected_cash: dec!(1450.00),
            cash_variance: dec!(0.00),
            opening_notes: None,
            closing_notes: Some("إغلاق مطابق".to_string()),
            completed_invoices: 12,
            cancelled_invoices: 1,
            gross_subtotal: dec!(1300.00),
            total_discounts: dec!(50.00),
            total_tax: dec!(0.00),
            total_service_charge: dec!(0.00),
            net_sales: dec!(1250.00),
            cash_sales: dec!(950.00),
            card_sales: dec!(300.00),
            bank_transfer_sales: dec!(0.00),
            other_sales: dec!(0.00),
            open_orders: 1,
            cancelled_orders: 1,
            total_orders: 14,
            by_order_type: vec![ShiftReportOrderTypeItem {
                order_type: "delivery".to_string(),
                orders_count: 4,
                sales_total: dec!(450.00),
            }],
            top_products: vec![ShiftReportProductItem {
                product_name: "Latte".to_string(),
                quantity_sold: dec!(10),
                revenue: dec!(600.00),
            }],
            drivers_summary: vec![ShiftReportDriverItem {
                driver_name: "محمود الطيّار".to_string(),
                orders_count: 3,
                paid_total: dec!(320.00),
                unpaid_total: dec!(130.00),
            }],
            invoices: vec![ShiftReportInvoiceItem {
                invoice_id: 901,
                daily_order_number: Some(15),
                order_type: "delivery".to_string(),
                final_amount: dec!(150.00),
                payment_method: "cash".to_string(),
                status: "completed".to_string(),
                driver_name: Some("محمود الطيّار".to_string()),
                created_time_display: "14:20".to_string(),
            }],
            lang: "ar".to_string(),
        };

        let thermal_profile = PrinterProfile::default_for_width("XP-80C", 80);
        let thermal_job = render_shift_report(&doc, &thermal_profile);
        let thermal_html = thermal_job.html_document.as_deref().unwrap();
        assert!(thermal_html.contains("تقرير الوردية #42"));
        assert!(thermal_html.contains("injezly-paper-mm\" content=\"80\""));
        assert!(thermal_html.contains("محمود الطيّار"));
        assert!(thermal_html.contains("Latte"));

        let a4_profile = PrinterProfile::default_for_width("Microsoft Print to PDF", 210);
        let a4_job = render_shift_report(&doc, &a4_profile);
        let a4_html = a4_job.html_document.as_deref().unwrap();
        assert!(a4_html.contains("size: A4 portrait"));
        assert!(a4_html.contains("تقرير إغلاق ومراجعة الوردية رقم #42"));
        assert!(a4_html.contains("توقيع الكاشير المسؤول"));
    }

    #[test]
    fn custom_receipt_template_applies_qr_size_columns_and_slot_alignment() {
        let mut template = PrintTemplateSettings {
            show_logo: false,
            show_qr: true,
            qr_size_mm: 38,
            header_blocks: vec![
                ReceiptFieldSlot {
                    key: "cafe_name".to_string(),
                    visible: true,
                    align: "left".to_string(),
                },
                ReceiptFieldSlot {
                    key: "branch_phone".to_string(),
                    visible: true,
                    align: "left".to_string(),
                },
            ],
            detail_blocks: vec![ReceiptDetailSlot {
                key: "cashier".to_string(),
                visible: true,
                align: "center".to_string(),
                zone: "full".to_string(),
            }],
            receipt_columns: ReceiptColumnsConfig {
                show_index: false,
                show_product: true,
                show_quantity: true,
                show_unit_price: false,
                show_line_total: true,
                show_item_notes: true,
                modifiers_display_mode: "all".to_string(),
                show_payment_method: true,
                show_amount_paid: true,
                show_change_amount: false,
                show_discount_row: true,
                show_tax_row: true,
                show_service_charge_row: true,
            },
            kitchen_columns: KitchenColumnsConfig {
                show_index: false,
                show_product: true,
                show_quantity: true,
                show_notes: false,
            },
            ..PrintTemplateSettings::default()
        };
        template = template.sanitized();

        let layout = PrinterLayoutSettings::for_paper_width(80);
        let html = build_sample_preview_html_with_settings(
            "receipt",
            &layout,
            "Injezly Roastery",
            "فرع المعادي",
            SamplePreviewSettings {
                template: &template,
                cafe_logo: "",
                logo_size: "medium",
                qr_code_url: "https://injezly.example/menu",
                receipt_footer: "أهلاً بكم",
                branch_address: "شارع 9",
                branch_phone: Some("01011223344"),
                lang: "ar",
            },
        );
        assert!(html.contains("width: 38mm !important;"));
        assert!(html.contains("<h2 class=\"align-left\">Injezly Roastery</h2>"));
        assert!(html.contains("<p class=\"align-left\">هاتف: 01011223344</p>"));
        assert!(html.contains("info-row row-align-center full-span"));
        assert!(html.contains("totals-table"));
        assert!(!html.contains("<th>#</th>"));
        assert!(!html.contains("<th>السعر</th>"));
        assert!(html.contains("حليب قليل الدسم"));

        let khtml = build_sample_preview_html_with_settings(
            "kitchen",
            &layout,
            "Injezly Roastery",
            "فرع المعادي",
            SamplePreviewSettings {
                template: &template,
                cafe_logo: "",
                logo_size: "medium",
                qr_code_url: "",
                receipt_footer: "",
                branch_address: "",
                branch_phone: None,
                lang: "ar",
            },
        );
        assert!(!khtml.contains("<th>الملاحظات</th>"));
        assert!(!khtml.contains("<th>#</th>"));
    }

    #[test]
    fn custom_fonts_per_section_typography_and_table_styles_render_safely() {
        let mut template = PrintTemplateSettings::default();
        template.custom_fonts.push(ReceiptCustomFont {
            id: "my_arabic_font".to_string(),
            name: "My Arabic Font".to_string(),
            format: "woff2".to_string(),
            data_url: "data:font/woff2;base64,d09GMgABAAAAAA==".to_string(),
        });
        template.custom_fonts.push(ReceiptCustomFont {
            id: "bad'id".to_string(),
            name: "Injected".to_string(),
            format: "woff2".to_string(),
            data_url: "data:font/woff2;base64,AAA')".to_string(),
        });
        template.typography.global_font = "tahoma".to_string();
        template.typography.header_title = ReceiptTextStyle {
            font_family: "custom:my_arabic_font".to_string(),
            size_pct: 120,
            font_weight: 800,
        };
        template.tables.items_table.width_pct = 94;
        template.tables.items_table.border_style = "horizontal".to_string();
        template.tables.totals_table.border_style = "dashed".to_string();
        template.tables.totals_label_pct = 66;
        template.tables.column_widths.product_pct = 50;

        let layout = PrinterLayoutSettings::for_paper_width(80);
        let html = build_sample_preview_html_with_settings(
            "receipt",
            &layout,
            "Injezly Font Lab",
            "فرع وسط البلد",
            SamplePreviewSettings {
                template: &template,
                cafe_logo: "",
                logo_size: "small",
                qr_code_url: "https://injezly.com",
                receipt_footer: "شكراً لكم",
                branch_address: "شارع التحرير",
                branch_phone: None,
                lang: "ar",
            },
        );
        assert!(html.contains("@font-face"));
        assert!(html.contains("InjezlyCustom_my_arabic_font"));
        assert!(!html.contains("bad'id"));
        assert!(html.contains("width: 94% !important;"));
        assert!(html.contains("dashed #000000"));
        assert!(html.contains("width: 66.00%;"));
        assert!(html.contains("Powered by injezly.com"));
        assert!(!html.contains("01096352154"));
    }

    #[test]
    fn default_font_calibri_default_qr_and_modifiers_display_modes() {
        let def = PrintTemplateSettings::default();
        assert_eq!(def.typography.global_font, "calibri");
        assert_eq!(def.receipt_columns.modifiers_display_mode, "all");
        assert_eq!(DEFAULT_QR_CODE_URL, "https://injezly.com/");

        let layout = PrinterLayoutSettings::for_paper_width(80);
        let mk_html = |mode: &str| {
            let mut tmpl = PrintTemplateSettings::default();
            tmpl.receipt_columns.modifiers_display_mode = mode.to_string();
            build_sample_preview_html_with_settings(
                "receipt",
                &layout,
                "Injezly Cafe",
                "الفرع الرئيسي",
                SamplePreviewSettings {
                    template: &tmpl,
                    cafe_logo: "",
                    logo_size: "small",
                    qr_code_url: "",
                    receipt_footer: "شكراً لزيارتكم",
                    branch_address: "شارع التحرير",
                    branch_phone: None,
                    lang: "ar",
                },
            )
        };

        let html_all = mk_html("all");
        assert!(html_all.contains("'Calibri'"));
        assert!(html_all.contains("شوت إضافي (+10.00)"));
        assert!(html_all.contains("قليل السكر"));

        let html_paid = mk_html("paid_only");
        assert!(html_paid.contains("شوت إضافي (+10.00)"));
        assert!(!html_paid.contains("قليل السكر"));

        let html_none = mk_html("none");
        assert!(!html_none.contains("شوت إضافي (+10.00)"));
        assert!(!html_none.contains("قليل السكر"));

        let doc = ReceiptDocument {
            invoice_id: 77,
            daily_order_number: Some(3),
            cafe_name: "Injezly".to_string(),
            cafe_logo: String::new(),
            logo_size: "small".to_string(),
            branch_name: "Main".to_string(),
            branch_address: "Addr".to_string(),
            branch_phone: None,
            cashier_name: "Ali".to_string(),
            payment_method: "cash".to_string(),
            order_type: Some("takeaway".to_string()),
            table_number: None,
            waiter_name: None,
            customer_name: None,
            customer_phone: None,
            customer_address: None,
            driver_name: None,
            is_manual_invoice: false,
            created_at_display: "2026-12-26 10:00".to_string(),
            created_date_display: "2026-12-26".to_string(),
            created_time_display: "10:00 AM".to_string(),
            subtotal: dec!(50.00),
            discount: dec!(0.00),
            tax_rate: dec!(0.00),
            tax_amount: dec!(0.00),
            service_charge: dec!(0.00),
            service_charge_rate: dec!(0.00),
            final_amount: dec!(50.00),
            amount_paid: Some(dec!(50.00)),
            change_amount: Some(dec!(0.00)),
            currency_symbol: "EGP".to_string(),
            receipt_footer: "Thanks".to_string(),
            qr_code_url: String::new(),
            items: vec![ReceiptLineItem {
                product_name: "Latte".to_string(),
                quantity: dec!(1),
                unit_price: dec!(50.00),
                line_total: dec!(50.00),
                notes: None,
                modifiers: vec!["Extra shot (+10.00)".to_string(), "Less ice".to_string()],
            }],
            template: PrintTemplateSettings {
                receipt_columns: ReceiptColumnsConfig {
                    modifiers_display_mode: "paid_only".to_string(),
                    ..ReceiptColumnsConfig::default()
                },
                ..PrintTemplateSettings::default()
            },
            lang: "ar".to_string(),
        };
        let escpos =
            build_receipt_escpos(&doc, &PrinterProfile::default_for_width("POS", 80), None);
        assert!(escpos.preview_text.contains("[QR: https://injezly.com/]"));
        assert!(escpos.preview_text.contains("Extra shot (+10.00)"));
        assert!(!escpos.preview_text.contains("Less ice"));
    }

    fn sample_receipt() -> ReceiptDocument {
        ReceiptDocument {
            invoice_id: 42,
            daily_order_number: Some(7),
            cafe_name: "Injezly Industrial".to_string(),
            cafe_logo: String::new(),
            logo_size: "small".to_string(),
            branch_name: "Main Branch".to_string(),
            branch_address: "123 Nile St".to_string(),
            branch_phone: Some("01000000000".to_string()),
            cashier_name: "Omar".to_string(),
            payment_method: "cash".to_string(),
            order_type: Some("dine_in".to_string()),
            table_number: Some(4),
            waiter_name: Some("Ali".to_string()),
            customer_name: None,
            customer_phone: None,
            customer_address: None,
            driver_name: None,
            is_manual_invoice: false,
            created_at_display: "2026-12-10 12:30".to_string(),
            created_date_display: "2026-12-10".to_string(),
            created_time_display: "12:30 PM".to_string(),
            subtotal: dec!(30.00),
            discount: dec!(0.00),
            tax_rate: dec!(0.00),
            tax_amount: dec!(0.00),
            service_charge: dec!(0.00),
            service_charge_rate: dec!(0.00),
            final_amount: dec!(30.00),
            amount_paid: Some(dec!(30.00)),
            change_amount: Some(dec!(0.00)),
            currency_symbol: "EGP".to_string(),
            receipt_footer: "Thank you!".to_string(),
            qr_code_url: String::new(),
            items: Vec::new(),
            template: PrintTemplateSettings::default(),
            lang: "ar".to_string(),
        }
    }

    fn sample_kitchen_ticket() -> KitchenTicketDocument {
        KitchenTicketDocument {
            order_id: 99,
            daily_order_number: Some(15),
            cafe_name: "Injezly Industrial".to_string(),
            branch_name: "Main Branch".to_string(),
            order_type: "dine_in".to_string(),
            order_status: "pending".to_string(),
            table_number: Some(4),
            staff_name: Some("Waiter Ali".to_string()),
            customer_name: None,
            notes: None,
            receipt_footer: "Thank you!".to_string(),
            created_at_display: "12:35".to_string(),
            created_date_display: "2026-12-10".to_string(),
            created_time_display: "12:35 PM".to_string(),
            is_modified: false,
            items: Vec::new(),
            template: PrintTemplateSettings::default(),
            lang: "ar".to_string(),
        }
    }

    #[test]
    fn receipt_html_uses_rtl_return_arrow_for_item_notes() {
        let mut doc = sample_receipt();
        doc.items = vec![ReceiptLineItem {
            product_name: "شاي".to_string(),
            quantity: dec!(1),
            unit_price: dec!(15.00),
            line_total: dec!(15.00),
            notes: Some("نعناع زيادة".to_string()),
            modifiers: Vec::new(),
        }];
        let html = build_receipt_html(&doc, 80);
        assert!(html.contains("↲ نعناع زيادة"));
        assert!(!html.contains("↳"));
    }

    #[test]
    fn receipt_consolidates_identical_visible_items_when_free_modifiers_hidden() {
        let mut doc = sample_receipt();
        doc.items = vec![
            ReceiptLineItem {
                product_name: "شاي".to_string(),
                quantity: dec!(1),
                unit_price: dec!(15.00),
                line_total: dec!(15.00),
                notes: None,
                modifiers: vec!["بدون سكر".to_string()],
            },
            ReceiptLineItem {
                product_name: "شاي".to_string(),
                quantity: dec!(1),
                unit_price: dec!(15.00),
                line_total: dec!(15.00),
                notes: None,
                modifiers: vec!["سكر زيادة".to_string()],
            },
        ];

        doc.template.receipt_columns.modifiers_display_mode = "paid_only".to_string();
        let paid_only_html = build_receipt_html(&doc, 80);
        assert_eq!(paid_only_html.matches("<td>شاي</td>").count(), 1);
        assert!(paid_only_html.contains("<td class=\"text-center\">2</td>"));
        assert!(paid_only_html.contains("30.00"));

        doc.template.receipt_columns.modifiers_display_mode = "none".to_string();
        let none_html = build_receipt_html(&doc, 80);
        assert_eq!(none_html.matches("<td>شاي</td>").count(), 1);

        doc.template.receipt_columns.modifiers_display_mode = "all".to_string();
        let all_html = build_receipt_html(&doc, 80);
        assert_eq!(all_html.matches("<td>شاي").count(), 2);
    }

    #[test]
    fn receipt_consolidates_same_paid_mods_and_respects_notes_visibility() {
        let mut doc = sample_receipt();
        doc.items = vec![
            ReceiptLineItem {
                product_name: "شاي".to_string(),
                quantity: dec!(1),
                unit_price: dec!(20.00),
                line_total: dec!(20.00),
                notes: Some("ملاحظة أ".to_string()),
                modifiers: vec!["حليب (+5.00)".to_string()],
            },
            ReceiptLineItem {
                product_name: "شاي".to_string(),
                quantity: dec!(1),
                unit_price: dec!(20.00),
                line_total: dec!(20.00),
                notes: Some("ملاحظة ب".to_string()),
                modifiers: vec!["حليب (+5.00)".to_string()],
            },
        ];
        doc.template.receipt_columns.show_item_notes = true;
        let with_notes = consolidate_receipt_items(&doc.items, &doc.template.receipt_columns);
        assert_eq!(with_notes.len(), 2);

        doc.template.receipt_columns.show_item_notes = false;
        let without_notes = consolidate_receipt_items(&doc.items, &doc.template.receipt_columns);
        assert_eq!(without_notes.len(), 1);
        assert_eq!(without_notes[0].quantity, dec!(2));
        assert_eq!(without_notes[0].line_total, dec!(40.00));
    }

    #[test]
    fn kitchen_ticket_does_not_merge_separate_items_with_free_modifiers() {
        let mut ticket = sample_kitchen_ticket();
        ticket.items = vec![
            KitchenTicketLineItem {
                category_name: "Drinks".to_string(),
                product_name: "شاي".to_string(),
                variant_size: None,
                quantity: dec!(1),
                notes: None,
                modifiers: vec!["بدون سكر".to_string()],
                is_new: false,
                is_already_done: false,
            },
            KitchenTicketLineItem {
                category_name: "Drinks".to_string(),
                product_name: "شاي".to_string(),
                variant_size: None,
                quantity: dec!(1),
                notes: None,
                modifiers: vec!["سكر زيادة".to_string()],
                is_new: false,
                is_already_done: false,
            },
        ];
        let html = build_kitchen_ticket_html(&ticket, 80);
        assert!(html.contains("بدون سكر"));
        assert!(html.contains("سكر زيادة"));
    }

    #[test]
    fn escpos_receipt_consolidates_identical_visible_items() {
        let mut doc = sample_receipt();
        doc.items = vec![
            ReceiptLineItem {
                product_name: "Tea".to_string(),
                quantity: dec!(1),
                unit_price: dec!(15.00),
                line_total: dec!(15.00),
                notes: None,
                modifiers: vec!["No sugar".to_string()],
            },
            ReceiptLineItem {
                product_name: "Tea".to_string(),
                quantity: dec!(1),
                unit_price: dec!(15.00),
                line_total: dec!(15.00),
                notes: None,
                modifiers: vec!["Extra sugar".to_string()],
            },
        ];
        doc.template.receipt_columns.modifiers_display_mode = "paid_only".to_string();
        let escpos =
            build_receipt_escpos(&doc, &PrinterProfile::default_for_width("POS", 80), None);
        assert!(escpos.preview_text.contains("2x Tea"));
        assert!(escpos.preview_text.contains("30.00"));
    }

    #[test]
    fn stage36_print_defaults_split_slots_and_english_receipt_html() {
        let def = PrintTemplateSettings::default();
        assert_eq!(def.qr_size_mm, 28);
        assert_eq!(def.tables.totals_label_pct, 64);
        assert_eq!(def.tables.totals_table.width_pct, 100);
        assert_eq!(def.tables.totals_table.cell_pad_y_tenths_mm, 5);
        assert_eq!(def.tables.totals_table.cell_pad_x_tenths_mm, 7);
        assert_eq!(def.tables.totals_table.margin_y_tenths_mm, 8);
        assert_eq!(def.tables.totals_table.border_style, "full");

        let tbl_slot = def
            .detail_blocks
            .iter()
            .find(|s| s.key == "table_number")
            .unwrap();
        let waiter_slot = def
            .detail_blocks
            .iter()
            .find(|s| s.key == "waiter_name")
            .unwrap();
        assert_eq!(tbl_slot.zone, "left");
        assert_eq!(tbl_slot.align, "right");
        assert_eq!(waiter_slot.zone, "right");
        assert_eq!(waiter_slot.align, "right");

        let legacy = PrintTemplateSettings {
            detail_blocks: vec![ReceiptDetailSlot {
                key: "table_or_waiter".to_string(),
                visible: true,
                align: "right".to_string(),
                zone: "left".to_string(),
            }],
            ..PrintTemplateSettings::default()
        };
        let migrated = legacy.sanitized();
        assert!(migrated
            .detail_blocks
            .iter()
            .any(|s| s.key == "table_number"));
        assert!(migrated
            .detail_blocks
            .iter()
            .any(|s| s.key == "waiter_name"));

        let mut en_doc = sample_receipt();
        en_doc.lang = "en".to_string();
        en_doc.items = vec![ReceiptLineItem {
            product_name: "Latte".to_string(),
            quantity: dec!(1),
            unit_price: dec!(30.00),
            line_total: dec!(30.00),
            notes: Some("Oat milk".to_string()),
            modifiers: Vec::new(),
        }];
        let en_html = build_receipt_html(&en_doc, 80);
        assert!(en_html.contains("dir=\"ltr\" lang=\"en\""));
        assert!(en_html.contains("<th>Item</th>"));
        assert!(en_html.contains("Table:"));
        assert!(en_html.contains("Waiter:"));
        assert!(en_html.contains("↳ Oat milk"));
        assert!(!en_html.contains("↲"));
        assert!(!en_html.contains("المنتج"));

        let mut en_kitchen = sample_kitchen_ticket();
        en_kitchen.lang = "en".to_string();
        let en_k_html = build_kitchen_ticket_html(&en_kitchen, 80);
        assert!(en_k_html.contains("dir=\"ltr\" lang=\"en\""));
        assert!(en_k_html.contains("Kitchen Prep Ticket"));
        assert!(!en_k_html.contains("طلب مؤقت للمطبخ"));
    }
}
