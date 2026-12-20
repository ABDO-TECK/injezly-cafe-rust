use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_printer::{
    DispatchOutcome, HtmlPrintBackend, HtmlPrintFuture, HtmlPrintRequest, PdfPreviewFuture,
    PrinterError,
};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::Mutex;
use tower::ServiceExt;

#[derive(Clone, Default)]
struct MockHtmlPrintEngine {
    captured: Arc<Mutex<Vec<HtmlPrintRequest>>>,
}

impl HtmlPrintBackend for MockHtmlPrintEngine {
    fn print_html(&self, request: HtmlPrintRequest) -> HtmlPrintFuture {
        let captured = self.captured.clone();
        Box::pin(async move {
            let bytes = request.html.len() * usize::from(request.copies.max(1));
            captured.lock().await.push(request);
            Ok(DispatchOutcome {
                dispatched_hardware: true,
                bytes_sent: bytes,
            })
        })
    }

    fn render_pdf_preview(&self, _request: HtmlPrintRequest) -> PdfPreviewFuture {
        Box::pin(async { Ok(b"%PDF-1.4\n%%EOF".to_vec()) })
    }

    fn backend_name(&self) -> &'static str {
        "mock-webview2"
    }
}

struct FailingHtmlPrintEngine;

impl HtmlPrintBackend for FailingHtmlPrintEngine {
    fn print_html(&self, _request: HtmlPrintRequest) -> HtmlPrintFuture {
        Box::pin(async { Err(PrinterError::Io("mock printer offline".to_string())) })
    }

    fn backend_name(&self) -> &'static str {
        "failing-webview2"
    }
}

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

async fn api_call(
    state: &AppState,
    method: &str,
    uri: &str,
    token: &str,
    payload: Option<Value>,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"));
    let body = match payload {
        Some(v) => {
            builder = builder.header(CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    build_router(state.clone(), None)
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap()
}

async fn login_as(state: &AppState, username: &str, password: &str, ip: &str) -> String {
    let resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", ip)
                .body(Body::from(
                    json!({ "username": username, "password": password }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    body_json(resp).await["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn stage13_embedded_html_silent_printing_and_legacy_templates_integration() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 13 HTML print integration test");
        return;
    };

    let pool = cafe_db::create_pool(&database_url)
        .await
        .expect("connect to PostgreSQL");
    let mut _lock_conn = pool.acquire().await.expect("acquire lock connection");
    sqlx::query("SELECT pg_advisory_lock(9001001)")
        .execute(&mut *_lock_conn)
        .await
        .expect("acquire global integration lock");

    run_migrations(&pool).await.expect("run migrations");

    let admin_hash = hash_password("admin123").expect("hash admin password");
    let seed = seed_defaults(&pool, &admin_hash)
        .await
        .expect("seed defaults");

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .expect("reset clock");

    let cashier_hash = hash_password("cashierPass#13").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage13_cashier', $1, 'cashier', $2, 'Stage13 Cashier', 's13_cash@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&cashier_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let waiter_hash = hash_password("waiterPass#13").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage13_waiter', $1, 'waiter', $2, 'Stage13 Waiter', 's13_wait@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&waiter_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query("DELETE FROM printers WHERE branch_id = $1 AND name LIKE 'Stage13 %'")
        .bind(seed.main_branch_id)
        .execute(&pool)
        .await
        .unwrap();

    let mock_engine = Arc::new(MockHtmlPrintEngine::default());
    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.26",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    )
    .with_node_meta("desktop-master", "0.0.0.0".to_string(), 8080)
    .with_html_printer(mock_engine.clone());

    let cashier_token = login_as(&state, "stage13_cashier", "cashierPass#13", "10.0.13.1").await;
    let _ = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        &cashier_token,
        Some(json!({ "opening_cash": "0" })),
    )
    .await;
    let waiter_token = login_as(&state, "stage13_waiter", "waiterPass#13", "10.0.13.2").await;

    // 1. Node info exposes embedded HTML silent print engine availability
    let node_resp = api_call(
        &state,
        "GET",
        "/api/v1/system/node-info",
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(node_resp.status(), StatusCode::OK);
    let node_json = body_json(node_resp).await;
    assert_eq!(node_json["html_print_available"], true);
    assert_eq!(node_json["html_print_engine"], "mock-webview2");

    // 2. Validation rejects invalid print_mode
    let bad_mode_resp = api_call(
        &state,
        "POST",
        "/api/v1/printers",
        &cashier_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "name": "Stage13 Invalid Mode",
            "role": "both",
            "connection_type": "windows_spooler",
            "print_mode": "qz_legacy",
            "target": "POS-80",
            "paper_width_mm": 80
        })),
    )
    .await;
    assert_eq!(bad_mode_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 3. Cashier creates a Windows Spooler printer using html_silent mode for both receipt & kitchen
    let create_resp = api_call(
        &state,
        "POST",
        "/api/v1/printers",
        &cashier_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "name": "Stage13 Silent Thermal 80",
            "role": "both",
            "connection_type": "windows_spooler",
            "print_mode": "html_silent",
            "target": "EPSON-TM-T20III-MOCK",
            "paper_width_mm": 80,
            "copies": 1,
            "auto_cut": true,
            "open_cash_drawer": false,
            "auto_print": true,
            "is_default": true,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let printer = body_json(create_resp).await;
    let printer_id = printer["id"].as_i64().unwrap();
    assert_eq!(printer["print_mode"], "html_silent");

    // 4. Test slip dispatches through embedded HTML silent engine
    let test_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/printers/{printer_id}/test"),
        &cashier_token,
        Some(json!({})),
    )
    .await;
    assert_eq!(test_resp.status(), StatusCode::OK);
    let test_json = body_json(test_resp).await;
    assert_eq!(test_json["dispatched_hardware"], true);
    assert_eq!(test_json["print_mode"], "html_silent");
    assert!(test_json["preview_html"]
        .as_str()
        .unwrap()
        .contains("اختبار معايرة الطباعة الذكية"));

    // 5. Checkout an order that requires barista so auto-print sends both kitchen ticket & receipt
    let cat_resp = api_call(&state, "GET", "/api/v1/pos/catalog", &cashier_token, None).await;
    assert_eq!(cat_resp.status(), StatusCode::OK);
    let catalog = body_json(cat_resp).await;
    let barista_product = catalog["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["requires_barista"].as_bool().unwrap_or(true)
                && p["variants"]
                    .as_array()
                    .map(|v| !v.is_empty())
                    .unwrap_or(false)
        })
        .unwrap();
    let product_id = barista_product["id"].as_i64().unwrap();
    let variant_id = barista_product["variants"][0]["id"].as_i64().unwrap();

    sqlx::query(
        "UPDATE inventory SET quantity = GREATEST(quantity, 20)
         WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(variant_id)
    .execute(&pool)
    .await
    .unwrap();

    let checkout_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "payment_method": "cash",
            "customer_name": "عميل اختبار",
            "customer_phone": "01012345678",
            "notes": "بدون سكر",
            "items": [{
                "product_id": product_id,
                "variant_id": variant_id,
                "quantity": 2,
                "notes": "رغوة زيادة"
            }]
        })),
    )
    .await;
    assert_eq!(checkout_resp.status(), StatusCode::CREATED);
    let invoice_json = body_json(checkout_resp).await;
    let invoice_id = invoice_json["id"].as_i64().unwrap();
    let order_id = invoice_json["order_id"].as_i64().unwrap();

    // Waiter can also print kitchen ticket over LAN to the Master Node's silent engine
    let waiter_print_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/print/kitchen/{order_id}"),
        &waiter_token,
        Some(json!({ "printer_id": printer_id })),
    )
    .await;
    assert_eq!(waiter_print_resp.status(), StatusCode::OK);

    // Manual receipt print
    let receipt_print_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/print/receipt/{invoice_id}"),
        &cashier_token,
        Some(json!({ "printer_id": printer_id })),
    )
    .await;
    assert_eq!(receipt_print_resp.status(), StatusCode::OK);

    // Verify captured HTML print jobs contain exact legacy measurements & sections
    {
        let captured = mock_engine.captured.lock().await;
        assert!(captured.len() >= 3);
        assert!(captured
            .iter()
            .all(|r| r.printer_name == "EPSON-TM-T20III-MOCK"));

        let receipt_job = captured
            .iter()
            .rev()
            .find(|r| r.html.contains("Powered by injezly.com") && r.html.contains("طريقة الدفع"))
            .expect("receipt HTML job captured");
        assert!(receipt_job.html.contains("dir=\"rtl\""));
        assert!(receipt_job
            .html
            .contains("injezly-paper-mm\" content=\"80\""));
        assert!(receipt_job.html.contains("margin: 0 !important;"));
        assert!(receipt_job.html.contains("width: 72mm !important;"));
        assert!(receipt_job.html.contains("font-size: 14.52px !important;"));
        assert!(receipt_job.html.contains("font-size: 12.65px !important;"));
        assert!(receipt_job.html.contains("font-size: 10.45px !important;"));
        assert!(receipt_job.html.contains("1.00pt solid #000000"));
        assert!(receipt_job.html.contains("Powered by injezly.com"));
        assert!(!receipt_job.html.contains("01096352154"));
        assert!(receipt_job.html.contains("<svg"));
        assert!(receipt_job.html.contains("تيكاواي"));
        assert!(receipt_job.html.contains("السعر</th>"));
        assert!(receipt_job.html.contains("الإجمالي</th>"));

        let kitchen_job = captured
            .iter()
            .rev()
            .find(|r| r.html.contains("طلب للمطبخ"))
            .expect("kitchen HTML job captured");
        assert!(kitchen_job.html.contains("<th>الملاحظات</th>"));
        assert!(kitchen_job.html.contains("رغوة زيادة"));
        assert!(kitchen_job.html.contains("بدون سكر"));
        assert!(!kitchen_job.html.contains("ملاحظة: هذا ليس إيصالاً نهائياً"));
    }

    // 6. HTML preview endpoints (80mm & 58mm) for Cashier and Waiter
    let receipt_html_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/receipt/{invoice_id}/html?paper_width_mm=58"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(receipt_html_resp.status(), StatusCode::OK);
    let receipt_html_json = body_json(receipt_html_resp).await;
    assert_eq!(receipt_html_json["paper_width_mm"], 58);
    assert!(receipt_html_json["html"]
        .as_str()
        .unwrap()
        .contains("injezly-paper-mm\" content=\"58\""));

    let kitchen_html_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/kitchen/{order_id}/html?paper_width_mm=80"),
        &waiter_token,
        None,
    )
    .await;
    assert_eq!(kitchen_html_resp.status(), StatusCode::OK);
    let kitchen_html_json = body_json(kitchen_html_resp).await;
    assert_eq!(kitchen_html_json["paper_width_mm"], 80);
    assert!(kitchen_html_json["html"]
        .as_str()
        .unwrap()
        .contains("طلب للمطبخ"));

    // 6b. Detailed system printer discovery & live layout calibration preview + manual override
    let sys_resp = api_call(
        &state,
        "GET",
        "/api/v1/printers/system",
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(sys_resp.status(), StatusCode::OK);
    let sys_json = body_json(sys_resp).await;
    assert!(sys_json["detailed"].is_array());

    for sample_type in ["receipt", "kitchen"] {
        let preview_resp = api_call(
            &state,
            "POST",
            "/api/v1/printers/preview-layout",
            &cashier_token,
            Some(json!({
                "branch_id": seed.main_branch_id,
                "sample_type": sample_type,
                "layout": {
                    "paper_width_mm": 80,
                    "printable_width_mm": 68,
                    "font_size_px": 10,
                    "font_weight": 700,
                    "border_width_pt": 0.75,
                    "margin_mm": 2,
                    "print_scale": 90,
                    "line_height_pct": 120
                }
            })),
        )
        .await;
        assert_eq!(preview_resp.status(), StatusCode::OK);
        let preview_json = body_json(preview_resp).await;
        assert_eq!(preview_json["preview_engine"], "webview2-driver-pdf");
        assert!(!preview_json["pdf_base64"].as_str().unwrap_or("").is_empty());
        let preview_html = preview_json["html"].as_str().unwrap();
        assert!(preview_html.contains("injezly-paper-mm\" content=\"80\""));
        assert!(preview_html.contains("width: 68mm !important;"));
        assert!(preview_html.contains("0.75pt solid #000000"));
    }

    let update_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/printers/{printer_id}/update"),
        &cashier_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "name": "EPSON Virtual Thermal",
            "role": "both",
            "connection_type": "windows_spooler",
            "print_mode": "html_silent",
            "target": "EPSON-TM-T20III-MOCK",
            "paper_width_mm": 72,
            "copies": 1,
            "auto_cut": true,
            "open_cash_drawer": false,
            "auto_print": true,
            "is_default": true,
            "is_active": true,
            "driver_name": "EPSON TM-T20III Receipt",
            "printer_kind": "thermal_80",
            "auto_layout": false,
            "printable_width_mm": 68,
            "font_size_px": 9,
            "font_weight": 700,
            "border_width_pt": 0.75,
            "margin_mm": 2,
            "print_scale": 88,
            "line_height_pct": 115
        })),
    )
    .await;
    assert_eq!(update_resp.status(), StatusCode::OK);
    let updated_prn = body_json(update_resp).await;
    assert_eq!(updated_prn["auto_layout"], false);
    assert_eq!(updated_prn["printable_width_mm"], 68);
    assert_eq!(updated_prn["print_scale"], 88);

    let custom_print_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/print/receipt/{invoice_id}"),
        &cashier_token,
        Some(json!({ "printer_id": printer_id })),
    )
    .await;
    assert_eq!(custom_print_resp.status(), StatusCode::OK);
    {
        let captured = mock_engine.captured.lock().await;
        let last_req = captured.last().expect("custom print captured");
        assert_eq!(last_req.printable_width_mm, 68);
        assert_eq!(last_req.print_scale, 88);
        assert!(last_req.html.contains("width: 68mm !important;"));
        assert!(last_req.html.contains("0.75pt solid #000000"));
    }

    // 7. Failing backend records a failed print_job and returns 422
    let failing_state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.26",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    )
    .with_html_printer(Arc::new(FailingHtmlPrintEngine));

    let fail_resp = api_call(
        &failing_state,
        "POST",
        &format!("/api/v1/print/receipt/{invoice_id}"),
        &cashier_token,
        Some(json!({ "printer_id": printer_id })),
    )
    .await;
    assert_eq!(fail_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Cleanup test printer so subsequent test stages stay isolated
    let del_resp = api_call(
        &state,
        "POST",
        &format!(
            "/api/v1/printers/{printer_id}/delete?branch_id={}",
            seed.main_branch_id
        ),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(del_resp.status(), StatusCode::OK);
}
