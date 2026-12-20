use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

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
async fn stage14_shifts_delivery_drivers_and_barista_delivery_bump() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 14 integration test");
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
    sqlx::query("DELETE FROM branch_settings WHERE setting_key = 'barista_workflow_mode'")
        .execute(&pool)
        .await
        .expect("clear branch workflow override for stage14");
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value)
         VALUES ('barista_workflow_mode', 'screen_and_ticket')
         ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
    )
    .execute(&pool)
    .await
    .expect("enable KDS screen mode for stage14");

    let staff_defs = [
        (
            "stage14_cashier",
            "cashPass#14",
            "cashier",
            "Stage14 Cashier",
            "s14_cash@example.com",
        ),
        (
            "stage14_barista",
            "barPass#14",
            "employee",
            "Stage14 Barista",
            "s14_bar@example.com",
        ),
    ];
    for (uname, pass, role, name, email) in staff_defs {
        let p_hash = hash_password(pass).unwrap();
        sqlx::query(
            "INSERT INTO users (username, password, role, branch_id, name, email)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (username) WHERE deleted_at IS NULL
             DO UPDATE SET password = EXCLUDED.password, role = EXCLUDED.role, branch_id = EXCLUDED.branch_id, name = EXCLUDED.name, email = EXCLUDED.email",
        )
        .bind(uname)
        .bind(&p_hash)
        .bind(role)
        .bind(seed.main_branch_id)
        .bind(name)
        .bind(email)
        .execute(&pool)
        .await
        .unwrap();
    }

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.26",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.0.14.1").await;
    let cashier_token = login_as(&state, "stage14_cashier", "cashPass#14", "10.0.14.2").await;
    let barista_token = login_as(&state, "stage14_barista", "barPass#14", "10.0.14.3").await;

    // 1. Ensure no pre-existing open shift blocks stage14_cashier, then open a shift with 500 opening cash
    let active_init = api_call(
        &state,
        "GET",
        "/api/v1/pos/shifts/active",
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(active_init.status(), StatusCode::OK);
    if let Some(existing_id) = body_json(active_init).await["active_shift"]["id"].as_i64() {
        let _ = api_call(
            &state,
            "POST",
            &format!("/api/v1/pos/shifts/{existing_id}/close"),
            &cashier_token,
            Some(json!({ "closing_cash": "0" })),
        )
        .await;
    }

    let open_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        &cashier_token,
        Some(json!({
            "opening_cash": "500.00",
            "opening_notes": "عهدة اختبار الوردية"
        })),
    )
    .await;
    assert_eq!(open_resp.status(), StatusCode::CREATED);
    let open_json = body_json(open_resp).await;
    let shift_id = open_json["id"].as_i64().unwrap();
    assert_eq!(open_json["status"], "open");

    // Duplicate open shift is rejected with 409 Conflict
    let dup_open = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        &cashier_token,
        Some(json!({ "opening_cash": "100.00" })),
    )
    .await;
    assert_eq!(dup_open.status(), StatusCode::CONFLICT);

    // 2. Register a preview receipt printer (80mm) and product for transactions
    let r_prn = api_call(
        &state,
        "POST",
        "/api/v1/printers",
        &cashier_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "name": "Stage14 Thermal 80",
            "role": "receipt",
            "connection_type": "preview_only",
            "paper_width_mm": 80,
            "is_default": true,
            "is_active": true
        })),
    )
    .await;
    assert!(matches!(
        r_prn.status(),
        StatusCode::CREATED | StatusCode::OK
    ));

    let prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "Stage14 Turkish Coffee",
            "price": "50.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "branch_ids": [seed.main_branch_id],
            "variants": [{ "size": "قياسي", "price": "50.00" }]
        })),
    )
    .await;
    assert_eq!(prod_resp.status(), StatusCode::CREATED);
    let prod_json = body_json(prod_resp).await;
    let prod_id = prod_json["id"].as_i64().unwrap();
    let var_id = prod_json["variants"][0]["id"].as_i64().unwrap();

    sqlx::query(
        "INSERT INTO inventory (branch_id, product_variant_id, quantity)
         VALUES ($1, $2, 40)
         ON CONFLICT (branch_id, product_variant_id) DO UPDATE SET quantity = 40",
    )
    .bind(seed.main_branch_id)
    .bind(var_id)
    .execute(&pool)
    .await
    .unwrap();

    // 3. Delivery Driver CRUD + Creating delivery order with explicit driver_name
    let add_drv = api_call(
        &state,
        "POST",
        "/api/v1/pos/drivers",
        &cashier_token,
        Some(json!({ "name": "خالد السريع", "phone": "01055566677" })),
    )
    .await;
    assert_eq!(add_drv.status(), StatusCode::CREATED);
    let drv_id = body_json(add_drv).await["id"].as_i64().unwrap();

    let drv_list = api_call(&state, "GET", "/api/v1/pos/drivers", &cashier_token, None).await;
    assert_eq!(drv_list.status(), StatusCode::OK);
    assert!(body_json(drv_list)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["name"] == "خالد السريع"));

    // Create delivery order directly specifying driver_name
    let del_ord_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "order_type": "delivery",
            "customer_name": "سعيد عميل توصيل",
            "customer_phone": "01022233344",
            "customer_address": "شارع الجامعة",
            "driver_name": "خالد السريع",
            "items": [{ "product_id": prod_id, "variant_id": var_id, "quantity": 2 }]
        })),
    )
    .await;
    assert_eq!(del_ord_resp.status(), StatusCode::CREATED);
    let del_ord_json = body_json(del_ord_resp).await;
    let del_id = del_ord_json["id"].as_i64().unwrap();
    let del_num = del_ord_json["daily_order_number"].as_i64().unwrap();
    assert_eq!(del_ord_json["driver_name"], "خالد السريع");

    // Reassign driver via POST /pos/orders/{id}/driver
    let reassign = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{del_id}/driver"),
        &cashier_token,
        Some(json!({ "driver_name": "طارق التوصيل" })),
    )
    .await;
    assert_eq!(reassign.status(), StatusCode::OK);
    assert_eq!(body_json(reassign).await["driver_name"], "طارق التوصيل");

    // 4. Barista bumps delivery order -> disappears from KDS, remains open at Cashier
    let bump_del = api_call(
        &state,
        "POST",
        "/api/v1/kds/takeaway/bump-by-number",
        &barista_token,
        Some(json!({ "daily_order_number": del_num })),
    )
    .await;
    assert_eq!(bump_del.status(), StatusCode::OK);
    assert_eq!(body_json(bump_del).await["status"], "ready");

    // Pay delivery order in cash so shift cash sales reflect it
    let pay_del = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{del_id}/pay"),
        &cashier_token,
        Some(json!({ "payment_method": "cash" })),
    )
    .await;
    assert_eq!(pay_del.status(), StatusCode::OK);

    // Direct takeaway cash checkout linked automatically to open shift
    let chk = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "payment_method": "credit_card",
            "items": [{ "product_id": prod_id, "variant_id": var_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(chk.status(), StatusCode::CREATED);

    // 5. Inspect live shift report -> expected_cash > opening_cash, drivers_summary populated
    let active_live = api_call(
        &state,
        "GET",
        "/api/v1/pos/shifts/active",
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(active_live.status(), StatusCode::OK);
    let live_json = body_json(active_live).await;
    assert_eq!(live_json["active_shift"]["id"], shift_id);
    assert!(
        live_json["live_report"]["completed_invoices"]
            .as_i64()
            .unwrap()
            >= 2
    );
    assert!(!live_json["live_report"]["drivers_summary"]
        .as_array()
        .unwrap()
        .is_empty());

    // 6. Close shift with +10 cash variance & verify final report + Thermal & A4 HTML/Print routes
    let expected_cash_num: f64 = live_json["active_shift"]["expected_cash"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let closing_cash = format!("{:.2}", expected_cash_num + 10.0);

    let close_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/shifts/{shift_id}/close"),
        &cashier_token,
        Some(json!({
            "closing_cash": closing_cash,
            "closing_notes": "إغلاق مع زيادة 10"
        })),
    )
    .await;
    assert_eq!(close_resp.status(), StatusCode::OK);
    let close_json = body_json(close_resp).await;
    assert_eq!(close_json["shift"]["status"], "closed");
    assert_eq!(close_json["shift"]["cash_variance"], "10.00");

    // HTML previews for Thermal & A4
    let thermal_html = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/shift-report/{shift_id}/html?format=thermal"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(thermal_html.status(), StatusCode::OK);
    let thermal_json = body_json(thermal_html).await;
    assert!(thermal_json["html"]
        .as_str()
        .unwrap()
        .contains(&format!("تقرير الوردية #{shift_id}")));
    assert_eq!(thermal_json["paper_width_mm"], 80);

    let a4_html = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/shift-report/{shift_id}/html?format=a4"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(a4_html.status(), StatusCode::OK);
    let a4_json = body_json(a4_html).await;
    assert!(a4_json["html"]
        .as_str()
        .unwrap()
        .contains("size: A4 portrait"));
    assert_eq!(a4_json["paper_width_mm"], 210);

    // Dispatch shift report print job (preview_only) and verify shift_report audit record
    let print_thermal = api_call(
        &state,
        "POST",
        &format!("/api/v1/print/shift-report/{shift_id}"),
        &cashier_token,
        Some(json!({ "format": "thermal" })),
    )
    .await;
    assert_eq!(print_thermal.status(), StatusCode::OK);
    assert_eq!(
        body_json(print_thermal).await["job"]["job_type"],
        "shift_report"
    );

    // Update driver & include_inactive listing
    let upd_drv = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/drivers/{drv_id}/update"),
        &cashier_token,
        Some(json!({ "name": "خالد السريع المعدل", "phone": "01099988877", "is_active": false })),
    )
    .await;
    assert_eq!(upd_drv.status(), StatusCode::OK);
    let upd_drv_json = body_json(upd_drv).await;
    assert_eq!(upd_drv_json["name"], "خالد السريع المعدل");
    assert_eq!(upd_drv_json["is_active"], false);

    let active_only_list =
        api_call(&state, "GET", "/api/v1/pos/drivers", &cashier_token, None).await;
    assert!(!body_json(active_only_list)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["id"] == drv_id));

    let all_drv_list = api_call(
        &state,
        "GET",
        "/api/v1/pos/drivers?include_inactive=true",
        &cashier_token,
        None,
    )
    .await;
    assert!(body_json(all_drv_list)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["id"] == drv_id && d["is_active"] == false));

    // Cashier print settings & template update -> reflected in preview HTML
    let get_ps = api_call(
        &state,
        "GET",
        "/api/v1/printers/settings",
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(get_ps.status(), StatusCode::OK);
    let mut ps_json = body_json(get_ps).await;
    ps_json["qr_code_url"] = json!("https://injezly.example/menu");
    ps_json["template"]["qr_size_mm"] = json!(36);
    let post_ps = api_call(
        &state,
        "POST",
        "/api/v1/printers/settings",
        &cashier_token,
        Some(ps_json),
    )
    .await;
    assert_eq!(post_ps.status(), StatusCode::OK);
    let saved_ps = body_json(post_ps).await;
    assert_eq!(saved_ps["template"]["qr_size_mm"], 36);

    // Open a fresh shift before creating a new delivery order (open-shift guard is active by default)
    let reopen_shift = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        &cashier_token,
        Some(json!({ "opening_cash": "0" })),
    )
    .await;
    assert_eq!(reopen_shift.status(), StatusCode::CREATED);

    // Edit a fresh active delivery order with item note & driver update -> re-queued for Barista
    let edit_target_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "order_type": "delivery",
            "customer_name": "سعيد عميل قبل التعديل",
            "customer_phone": "01022233344",
            "customer_address": "شارع النيل",
            "driver_name": "خالد السريع",
            "items": [{ "product_id": prod_id, "variant_id": var_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(edit_target_resp.status(), StatusCode::CREATED);
    let edit_target_id = body_json(edit_target_resp).await["id"].as_i64().unwrap();

    let edit_del = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{edit_target_id}/edit"),
        &cashier_token,
        Some(json!({
            "driver_name": "طارق المعدل",
            "customer_name": "سعيد عميل معدل",
            "customer_phone": "01022233344",
            "customer_address": "شارع التحرير",
            "items": [{ "product_id": prod_id, "variant_id": var_id, "quantity": 1, "notes": "بدون سكر" }]
        })),
    )
    .await;
    assert_eq!(edit_del.status(), StatusCode::OK);
    let edit_del_json = body_json(edit_del).await;
    assert_eq!(edit_del_json["driver_name"], "طارق المعدل");
    assert_eq!(edit_del_json["items"][0]["notes"], "بدون سكر");

    let cleanup_edit_ord = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{edit_target_id}/cancel"),
        &cashier_token,
        Some(json!({ "reason": "cleanup test order" })),
    )
    .await;
    assert_eq!(cleanup_edit_ord.status(), StatusCode::OK);

    // Cleanup driver entry created manually
    let del_drv = api_call(
        &state,
        "DELETE",
        &format!("/api/v1/pos/drivers/{drv_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(del_drv.status(), StatusCode::OK);
}
