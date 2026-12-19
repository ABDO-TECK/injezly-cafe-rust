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
async fn stage12_pos_delivery_barista_keypad_and_strict_rbac_workflows() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 12 workflow integration test");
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

    let staff_defs = [
        (
            "stage12_mgr",
            "mgrPass#12",
            "branch_manager",
            "Stage12 Manager",
            "s12_mgr@example.com",
        ),
        (
            "stage12_cashier",
            "cashPass#12",
            "cashier",
            "Stage12 Cashier",
            "s12_cash@example.com",
        ),
        (
            "stage12_waiter",
            "waitPass#12",
            "waiter",
            "Stage12 Waiter",
            "s12_wait@example.com",
        ),
        (
            "stage12_barista",
            "barPass#12",
            "employee",
            "Stage12 Barista",
            "s12_bar@example.com",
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

    let owner_token = login_as(&state, "admin", "admin123", "10.0.12.1").await;
    let mgr_token = login_as(&state, "stage12_mgr", "mgrPass#12", "10.0.12.2").await;
    let cashier_token = login_as(&state, "stage12_cashier", "cashPass#12", "10.0.12.3").await;
    let _ = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        &cashier_token,
        Some(json!({ "opening_cash": "0" })),
    )
    .await;
    let waiter_token = login_as(&state, "stage12_waiter", "waitPass#12", "10.0.12.4").await;
    let barista_token = login_as(&state, "stage12_barista", "barPass#12", "10.0.12.5").await;

    // 1. Owner configures 6 Barista workflow & auto-print settings
    let get_settings = api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await;
    assert_eq!(get_settings.status(), StatusCode::OK);
    let mut cur_settings = body_json(get_settings).await;
    cur_settings["barista_workflow_mode"] = json!("screen_and_ticket");
    cur_settings["auto_print_customer_receipt"] = json!(true);
    cur_settings["auto_print_kitchen_ticket"] = json!(true);
    cur_settings["barista_enable_keyboard_bump"] = json!(true);
    cur_settings["barista_enable_double_tap_bump"] = json!(true);
    cur_settings["barista_auto_clear_minutes"] = json!(30);

    let save_settings = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(cur_settings),
    )
    .await;
    assert_eq!(save_settings.status(), StatusCode::OK);
    assert_eq!(
        body_json(save_settings).await["barista_workflow_mode"],
        "screen_and_ticket"
    );

    let wf_resp = api_call(
        &state,
        "GET",
        "/api/v1/ops/workflow-settings",
        &barista_token,
        None,
    )
    .await;
    assert_eq!(wf_resp.status(), StatusCode::OK);
    let wf_json = body_json(wf_resp).await;
    assert_eq!(wf_json["barista_workflow_mode"], "screen_and_ticket");
    assert_eq!(wf_json["auto_print_kitchen_ticket"], true);

    // Register preview printers via Cashier so auto-printing runs cleanly without hardware errors
    let r_prn = api_call(
        &state,
        "POST",
        "/api/v1/printers",
        &cashier_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "name": "Stage12 Receipt Preview",
            "role": "receipt",
            "connection_type": "preview_only",
            "is_default": true,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(r_prn.status(), StatusCode::CREATED);
    let r_prn_id = body_json(r_prn).await["id"].as_i64().unwrap();

    let k_prn = api_call(
        &state,
        "POST",
        "/api/v1/printers",
        &cashier_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "name": "Stage12 Kitchen Preview",
            "role": "kitchen",
            "connection_type": "preview_only",
            "is_default": true,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(k_prn.status(), StatusCode::CREATED);
    let k_prn_id = body_json(k_prn).await["id"].as_i64().unwrap();

    // 2. Owner creates one Barista-prepared product & one Ready-made bottle product
    let p_bar = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "Stage12 Espresso",
            "price": "45.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "branch_ids": [seed.main_branch_id],
            "variants": [{ "size": "قياسي", "price": "45.00" }]
        })),
    )
    .await;
    assert_eq!(p_bar.status(), StatusCode::CREATED);
    let p_bar_json = body_json(p_bar).await;
    let bar_prod_id = p_bar_json["id"].as_i64().unwrap();
    let bar_var_id = p_bar_json["variants"][0]["id"].as_i64().unwrap();

    let p_ready = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "Stage12 Canned Soda",
            "price": "20.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": false,
            "branch_ids": [seed.main_branch_id],
            "variants": [{ "size": "قياسي", "price": "20.00" }]
        })),
    )
    .await;
    assert_eq!(p_ready.status(), StatusCode::CREATED);
    let p_ready_json = body_json(p_ready).await;
    let ready_prod_id = p_ready_json["id"].as_i64().unwrap();
    let ready_var_id = p_ready_json["variants"][0]["id"].as_i64().unwrap();

    for (vid, pid) in [(bar_var_id, bar_prod_id), (ready_var_id, ready_prod_id)] {
        let updated_inv = sqlx::query(
            "UPDATE inventory SET quantity = 50
             WHERE branch_id = $1 AND product_variant_id = $2",
        )
        .bind(seed.main_branch_id)
        .bind(vid)
        .execute(&pool)
        .await
        .unwrap();
        if updated_inv.rows_affected() == 0 {
            sqlx::query(
                "INSERT INTO inventory (branch_id, product_id, product_variant_id, quantity)
                 VALUES ($1, $2, $3, 50)",
            )
            .bind(seed.main_branch_id)
            .bind(pid)
            .bind(vid)
            .execute(&pool)
            .await
            .unwrap();
        }
    }

    // 3. Paid Takeaway (requires_barista = true) -> payment_status='paid', status='pending', enters Barista KDS & auto-prints both slips
    let chk_bar = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "payment_method": "cash",
            "items": [{ "product_id": bar_prod_id, "variant_id": bar_var_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(chk_bar.status(), StatusCode::CREATED);
    let chk_bar_json = body_json(chk_bar).await;
    let bar_order_id = chk_bar_json["order_id"].as_i64().unwrap();
    let bar_daily_num = chk_bar_json["daily_order_number"].as_i64().unwrap();

    let kds_after_bar = api_call(&state, "GET", "/api/v1/kds/queue", &barista_token, None).await;
    assert_eq!(kds_after_bar.status(), StatusCode::OK);
    let kds_list = body_json(kds_after_bar).await;
    assert!(kds_list
        .as_array()
        .unwrap()
        .iter()
        .any(|tk| tk["id"].as_i64() == Some(bar_order_id) && tk["payment_status"] == "paid"));

    // 4. Paid Takeaway (requires_barista = false) -> completed immediately, never enters KDS
    let chk_ready = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "payment_method": "cash",
            "items": [{ "product_id": ready_prod_id, "variant_id": ready_var_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(chk_ready.status(), StatusCode::CREATED);
    let ready_order_id = body_json(chk_ready).await["order_id"].as_i64().unwrap();

    let ready_ord_detail = api_call(
        &state,
        "GET",
        &format!("/api/v1/pos/orders/{ready_order_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(body_json(ready_ord_detail).await["status"], "completed");

    let kds_check2 = api_call(&state, "GET", "/api/v1/kds/queue", &barista_token, None).await;
    assert!(!body_json(kds_check2)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|tk| tk["id"].as_i64() == Some(ready_order_id)));

    // 5. Barista bumps Paid Takeaway by multi-digit daily_order_number -> moves to recent 1h -> Undo restores it
    let bump_resp = api_call(
        &state,
        "POST",
        "/api/v1/kds/takeaway/bump-by-number",
        &barista_token,
        Some(json!({ "daily_order_number": bar_daily_num })),
    )
    .await;
    assert_eq!(bump_resp.status(), StatusCode::OK);
    assert_eq!(body_json(bump_resp).await["status"], "completed");

    let recent_resp = api_call(&state, "GET", "/api/v1/kds/recent", &barista_token, None).await;
    assert_eq!(recent_resp.status(), StatusCode::OK);
    assert!(body_json(recent_resp)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|tk| tk["id"].as_i64() == Some(bar_order_id)));

    let undo_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/kds/takeaway/{bar_order_id}/undo"),
        &barista_token,
        Some(json!({})),
    )
    .await;
    assert_eq!(undo_resp.status(), StatusCode::OK);
    assert_eq!(body_json(undo_resp).await["status"], "pending");

    // 6. Delivery COD workflow: Create unpaid -> Barista bumps via keypad (#) -> disappears from KDS yet stays open at Cashier -> Dispatch driver -> Settle driver cash
    let del_create = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "order_type": "delivery",
            "customer_name": "Kareem Driver Test",
            "customer_phone": "01012345678",
            "customer_address": "Nasr City",
            "driver_name": "Kareem Courier",
            "items": [{ "product_id": bar_prod_id, "variant_id": bar_var_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(del_create.status(), StatusCode::CREATED);
    let del_created_json = body_json(del_create).await;
    let del_ord_id = del_created_json["id"].as_i64().unwrap();
    let del_daily_num = del_created_json["daily_order_number"].as_i64().unwrap();
    assert_eq!(del_created_json["driver_name"], "Kareem Courier");

    // Barista bumps the Delivery order by daily_order_number (simulates typing # + Enter/Space)
    let bar_del_bump = api_call(
        &state,
        "POST",
        "/api/v1/kds/takeaway/bump-by-number",
        &barista_token,
        Some(json!({ "daily_order_number": del_daily_num })),
    )
    .await;
    assert_eq!(bar_del_bump.status(), StatusCode::OK);
    let bumped_del_json = body_json(bar_del_bump).await;
    assert_eq!(bumped_del_json["status"], "ready");
    assert!(bumped_del_json["barista_dismissed_at"].is_string());

    // Delivery order disappears from KDS queue
    let kds_after_del_bump =
        api_call(&state, "GET", "/api/v1/kds/queue", &barista_token, None).await;
    assert_eq!(kds_after_del_bump.status(), StatusCode::OK);
    assert!(!body_json(kds_after_del_bump)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == del_ord_id));

    // Delivery order STILL remains open at Cashier (orders endpoint) for dispatch & COD collection
    let cashier_ord_check = api_call(
        &state,
        "GET",
        &format!("/api/v1/pos/orders/{del_ord_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(cashier_ord_check.status(), StatusCode::OK);
    assert_eq!(body_json(cashier_ord_check).await["status"], "ready");
    assert_eq!(
        body_json(
            api_call(
                &state,
                "GET",
                &format!("/api/v1/pos/orders/{del_ord_id}"),
                &cashier_token,
                None
            )
            .await
        )
        .await["payment_status"],
        "unpaid"
    );

    // Barista CAN now dismiss Dine-in orders from KDS when restaurant doesn't use Waiter screen,
    // while keeping order open/unpaid and table occupied for Cashier checkout
    let tables_for_check =
        api_call(&state, "GET", "/api/v1/floor/tables", &waiter_token, None).await;
    let tables_arr = body_json(tables_for_check).await;
    let dine_tbl_id = tables_arr
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["status"] == "available")
        .unwrap_or(&tables_arr.as_array().unwrap()[0])["id"]
        .as_i64()
        .unwrap();
    let dine_create = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &waiter_token,
        Some(json!({
            "order_type": "dine_in",
            "table_id": dine_tbl_id,
            "items": [{ "product_id": bar_prod_id, "variant_id": bar_var_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(dine_create.status(), StatusCode::CREATED);
    let dine_ord_id = body_json(dine_create).await["id"].as_i64().unwrap();
    let bar_dine_bump = api_call(
        &state,
        "POST",
        &format!("/api/v1/kds/takeaway/{dine_ord_id}/dismiss"),
        &barista_token,
        Some(json!({})),
    )
    .await;
    assert_eq!(bar_dine_bump.status(), StatusCode::OK);
    let bar_dine_json = body_json(bar_dine_bump).await;
    assert_eq!(bar_dine_json["status"], "ready");
    assert_eq!(bar_dine_json["payment_status"], "unpaid");
    assert!(bar_dine_json["barista_dismissed_at"].is_string());

    let kds_after_dine_bump =
        api_call(&state, "GET", "/api/v1/kds/queue", &barista_token, None).await;
    assert_eq!(kds_after_dine_bump.status(), StatusCode::OK);
    assert!(!body_json(kds_after_dine_bump)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == dine_ord_id));

    let cancel_dine = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{dine_ord_id}/cancel"),
        &cashier_token,
        Some(json!({ "reason": "cleanup after barista dine_in bump check" })),
    )
    .await;
    assert_eq!(cancel_dine.status(), StatusCode::OK);

    let dispatch_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{del_ord_id}/dispatch"),
        &cashier_token,
        Some(json!({ "driver_name": "Ahmed Pilot" })),
    )
    .await;
    assert_eq!(dispatch_resp.status(), StatusCode::OK);
    let disp_json = body_json(dispatch_resp).await;
    assert_eq!(disp_json["status"], "out_for_delivery");
    assert_eq!(disp_json["driver_name"], "Ahmed Pilot");

    let pay_cod = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{del_ord_id}/pay"),
        &cashier_token,
        Some(json!({ "payment_method": "cash" })),
    )
    .await;
    assert_eq!(pay_cod.status(), StatusCode::OK);

    // 6b. Prepaid Delivery: direct_checkout -> payment_status='paid' & pending on KDS -> dispatch -> complete-delivery
    let prepaid_del = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "order_type": "delivery",
            "payment_method": "credit_card",
            "customer_name": "Prepaid Guest",
            "customer_phone": "01099988877",
            "customer_address": "Maadi",
            "items": [{ "product_id": bar_prod_id, "variant_id": bar_var_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(prepaid_del.status(), StatusCode::CREATED);
    let prepaid_order_id = body_json(prepaid_del).await["order_id"].as_i64().unwrap();

    let prepaid_disp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{prepaid_order_id}/dispatch"),
        &cashier_token,
        Some(json!({ "driver_name": "Omar Express" })),
    )
    .await;
    assert_eq!(prepaid_disp.status(), StatusCode::OK);
    assert_eq!(body_json(prepaid_disp).await["status"], "out_for_delivery");

    let prepaid_close = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{prepaid_order_id}/complete-delivery"),
        &cashier_token,
        Some(json!({})),
    )
    .await;
    assert_eq!(prepaid_close.status(), StatusCode::OK);
    assert_eq!(body_json(prepaid_close).await["status"], "completed");

    // 7. Strict RBAC Checks: Manager/Owner get 403 on Waiter floor/order writes and Printers; Manager retains table-request respond
    let tables_resp = api_call(&state, "GET", "/api/v1/floor/tables", &mgr_token, None).await;
    assert_eq!(tables_resp.status(), StatusCode::OK);
    let tbl_id = body_json(tables_resp).await[0]["id"].as_i64().unwrap();

    for tok in [&mgr_token, &owner_token] {
        let mgr_tbl_forb = api_call(
            &state,
            "POST",
            &format!("/api/v1/floor/tables/{tbl_id}/status"),
            tok,
            Some(json!({ "branch_id": seed.main_branch_id, "status": "occupied" })),
        )
        .await;
        assert_eq!(mgr_tbl_forb.status(), StatusCode::FORBIDDEN);

        let mgr_ord_forb = api_call(
            &state,
            "POST",
            "/api/v1/pos/orders",
            tok,
            Some(json!({
                "branch_id": seed.main_branch_id,
                "order_type": "dine_in",
                "table_id": tbl_id,
                "items": [{ "product_id": bar_prod_id, "variant_id": bar_var_id, "quantity": 1 }]
            })),
        )
        .await;
        assert_eq!(mgr_ord_forb.status(), StatusCode::FORBIDDEN);

        let prn_forb = api_call(
            &state,
            "GET",
            &format!("/api/v1/printers?branch_id={}", seed.main_branch_id),
            tok,
            None,
        )
        .await;
        assert_eq!(prn_forb.status(), StatusCode::FORBIDDEN);
    }

    // Waiter CAN create table order and Managers CAN still respond to table requests
    let waiter_req = api_call(
        &state,
        "POST",
        "/api/v1/floor/table-requests",
        &waiter_token,
        Some(json!({ "capacity": 4, "location": "Terrace" })),
    )
    .await;
    assert_eq!(waiter_req.status(), StatusCode::CREATED);
    let req_id = body_json(waiter_req).await["id"].as_i64().unwrap();

    let mgr_respond = api_call(
        &state,
        "POST",
        &format!("/api/v1/floor/table-requests/{req_id}/respond"),
        &mgr_token,
        Some(json!({ "approve": false, "response_notes": "Stage12 Reject Check" })),
    )
    .await;
    assert_eq!(mgr_respond.status(), StatusCode::OK);

    // Cleanup test orders, printers, and products
    let _ = api_call(
        &state,
        "POST",
        &format!("/api/v1/kds/takeaway/{bar_order_id}/dismiss"),
        &barista_token,
        Some(json!({})),
    )
    .await;
    for pid in [r_prn_id, k_prn_id] {
        let _ = api_call(
            &state,
            "POST",
            &format!("/api/v1/printers/{pid}/delete"),
            &cashier_token,
            None,
        )
        .await;
    }
    for prd in [bar_prod_id, ready_prod_id] {
        let _ = api_call(
            &state,
            "POST",
            &format!("/api/v1/owner/products/{prd}/delete"),
            &owner_token,
            None,
        )
        .await;
    }
}
