use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn body_bytes(resp: axum::response::Response) -> Vec<u8> {
    resp.into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = body_bytes(resp).await;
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
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .header("x-forwarded-for", "10.0.29.10");
    let body = match payload {
        Some(val) => {
            builder = builder.header(CONTENT_TYPE, "application/json");
            Body::from(val.to_string())
        }
        None => Body::empty(),
    };
    build_router(state.clone(), None)
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap()
}

async fn login_as(state: &AppState, username: &str, password: &str) -> String {
    let resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "10.0.29.1")
                .body(Body::from(
                    json!({ "username": username, "password": password }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "login failed for {username}");
    body_json(resp).await["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn stage29_approvals_english_print_and_defaults() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 29 integration test");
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
    let branch_id = seed.main_branch_id;

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    sqlx::query(
        "DELETE FROM system_settings WHERE setting_key IN ('last_valid_time', 'print_template_config', 'payment_methods_json')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM approval_requests WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.34",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123").await;

    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username IN ('s29_mgr', 's29_cashier', 's29_waiter')
           AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    for (uname, role, label) in [
        ("s29_mgr", "branch_manager", "Stage29 Manager"),
        ("s29_cashier", "cashier", "Stage29 Cashier"),
        ("s29_waiter", "waiter", "Stage29 Waiter"),
    ] {
        let r = api_call(
            &state,
            "POST",
            "/api/v1/owner/users",
            &owner_token,
            Some(json!({
                "username": uname,
                "password": "passWord#29",
                "name": label,
                "role": role,
                "branch_id": branch_id
            })),
        )
        .await;
        assert_eq!(r.status(), StatusCode::CREATED, "failed creating {uname}");
    }

    let mgr_token = login_as(&state, "s29_mgr", "passWord#29").await;
    let cashier_token = login_as(&state, "s29_cashier", "passWord#29").await;
    let waiter_token = login_as(&state, "s29_waiter", "passWord#29").await;

    // 1) Print template defaults: QR 28mm, totals 64%/36%, full border, split table_number & waiter_name
    let prn_cfg = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/printers/settings?branch_id={branch_id}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await;
    let tmpl = &prn_cfg["template"];
    assert_eq!(tmpl["qr_size_mm"], 28);
    assert_eq!(tmpl["tables"]["totals_label_pct"], 64);
    assert_eq!(tmpl["tables"]["totals_table"]["width_pct"], 100);
    assert_eq!(tmpl["tables"]["totals_table"]["cell_pad_y_tenths_mm"], 5);
    assert_eq!(tmpl["tables"]["totals_table"]["cell_pad_x_tenths_mm"], 7);
    assert_eq!(tmpl["tables"]["totals_table"]["margin_y_tenths_mm"], 8);
    assert_eq!(tmpl["tables"]["totals_table"]["border_style"], "full");

    let blocks = tmpl["detail_blocks"].as_array().unwrap();
    let tbl_slot = blocks.iter().find(|s| s["key"] == "table_number").unwrap();
    let waiter_slot = blocks.iter().find(|s| s["key"] == "waiter_name").unwrap();
    assert_eq!(tbl_slot["zone"], "left");
    assert_eq!(tbl_slot["align"], "right");
    assert_eq!(waiter_slot["zone"], "right");
    assert_eq!(waiter_slot["align"], "right");

    // Disable shift requirement for cashier checkout tests
    let mut owner_cfg =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    owner_cfg["require_open_shift_for_sales"] = json!(false);
    let save_owner = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(owner_cfg),
    )
    .await;
    assert_eq!(save_owner.status(), StatusCode::OK);

    // 2) Create product & order
    let prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "Flat White S29",
            "price": 50.0,
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "branch_ids": [branch_id]
        })),
    )
    .await;
    assert_eq!(prod_resp.status(), StatusCode::CREATED);
    let prod_id = body_json(prod_resp).await["id"].as_i64().unwrap();

    let table_id: i64 =
        sqlx::query_scalar("SELECT id FROM tables WHERE branch_id = $1 ORDER BY number LIMIT 1")
            .bind(branch_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    let ord_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &waiter_token,
        Some(json!({
            "branch_id": branch_id,
            "order_type": "dine_in",
            "table_id": table_id,
            "items": [
                { "product_id": prod_id, "quantity": 1, "notes": "Oat milk" }
            ]
        })),
    )
    .await;
    assert_eq!(ord_resp.status(), StatusCode::CREATED);
    let order_id = body_json(ord_resp).await["id"].as_i64().unwrap();

    // 3) Approval lifecycle: Cashier discount request -> Manager approves -> Cashier consumes once -> reuse blocked
    let create_disc = api_call(
        &state,
        "POST",
        "/api/v1/approvals",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "action_type": "discount",
            "target_order_id": order_id,
            "summary": "Discount 10 EGP",
            "reason": "VIP guest"
        })),
    )
    .await;
    assert_eq!(create_disc.status(), StatusCode::CREATED);
    let disc_req_id = body_json(create_disc).await["id"].as_i64().unwrap();

    // Both owner and manager see it in pending list
    let mgr_pending = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/approvals?branch_id={branch_id}&status=pending"),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    assert!(mgr_pending["pending_count"].as_i64().unwrap() >= 1);

    let approve_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/approvals/{disc_req_id}/approve"),
        &mgr_token,
        Some(json!({ "note": "OK" })),
    )
    .await;
    assert_eq!(approve_resp.status(), StatusCode::OK);
    assert_eq!(body_json(approve_resp).await["status"], "approved");

    // Pay order using approval_request_id WITHOUT manager password
    let pay_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/pay"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "payment_method": "cash",
            "discount": 10.0,
            "discount_reason": "VIP guest",
            "approval_request_id": disc_req_id
        })),
    )
    .await;
    assert_eq!(pay_resp.status(), StatusCode::OK);
    let paid = body_json(pay_resp).await;
    let invoice_id = paid["id"].as_i64().unwrap();
    assert_eq!(paid["discount"], "10.00");

    // Reuse of consumed approval_request_id must fail
    let reuse_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/invoices/{invoice_id}/cancel"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "approval_request_id": disc_req_id
        })),
    )
    .await;
    assert_eq!(reuse_resp.status(), StatusCode::FORBIDDEN);

    // 4) English receipt & kitchen ticket HTML
    let en_rcpt = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/print/receipt/{invoice_id}/html?branch_id={branch_id}&lang=en"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(en_rcpt.contains("dir=\"ltr\" lang=\"en\""));
    assert!(en_rcpt.contains("<th>Item</th>"));
    assert!(en_rcpt.contains("Table:"));
    assert!(en_rcpt.contains("Waiter:"));
    assert!(en_rcpt.contains("↳ Oat milk"));
    assert!(!en_rcpt.contains("↲"));
    assert!(en_rcpt.contains("Cash"));

    let en_kds = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/print/kitchen/{order_id}/html?branch_id={branch_id}&lang=en"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(en_kds.contains("dir=\"ltr\" lang=\"en\""));
    assert!(en_kds.contains("Kitchen Prep Ticket"));

    // 5) Owner approves cancel_invoice request -> cashier voids invoice without password
    let void_req_id = body_json(
        api_call(
            &state,
            "POST",
            "/api/v1/approvals",
            &cashier_token,
            Some(json!({
                "branch_id": branch_id,
                "action_type": "cancel_invoice",
                "target_invoice_id": invoice_id,
                "summary": "Void invoice test"
            })),
        )
        .await,
    )
    .await["id"]
        .as_i64()
        .unwrap();

    let owner_approve = api_call(
        &state,
        "POST",
        &format!("/api/v1/approvals/{void_req_id}/approve"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(owner_approve.status(), StatusCode::OK);

    let void_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/invoices/{invoice_id}/cancel"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "reason": "Mistake",
            "approval_request_id": void_req_id
        })),
    )
    .await;
    assert_eq!(void_resp.status(), StatusCode::OK);

    // 6) Waiter cancels pending request -> removed from pending, visible in history as cancelled
    let waiter_req_id = body_json(
        api_call(
            &state,
            "POST",
            "/api/v1/approvals",
            &waiter_token,
            Some(json!({
                "branch_id": branch_id,
                "action_type": "waiter_cancel_order",
                "summary": "Waiter cancel request"
            })),
        )
        .await,
    )
    .await["id"]
        .as_i64()
        .unwrap();

    let cancel_req_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/approvals/{waiter_req_id}/cancel"),
        &waiter_token,
        None,
    )
    .await;
    assert_eq!(cancel_req_resp.status(), StatusCode::OK);
    assert_eq!(body_json(cancel_req_resp).await["status"], "cancelled");

    let mgr_history = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/approvals?branch_id={branch_id}&status=history"),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    assert!(mgr_history["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|it| it["id"] == waiter_req_id && it["status"] == "cancelled"));

    // 7) Owner rejects request with note -> cannot be consumed
    let rej_req_id = body_json(
        api_call(
            &state,
            "POST",
            "/api/v1/approvals",
            &cashier_token,
            Some(json!({
                "branch_id": branch_id,
                "action_type": "discount",
                "summary": "Too large discount"
            })),
        )
        .await,
    )
    .await["id"]
        .as_i64()
        .unwrap();

    let reject_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/approvals/{rej_req_id}/reject"),
        &owner_token,
        Some(json!({ "note": "Not allowed" })),
    )
    .await;
    assert_eq!(reject_resp.status(), StatusCode::OK);
    let rej_json = body_json(reject_resp).await;
    assert_eq!(rej_json["status"], "rejected");
    assert_eq!(rej_json["reviewer_note"], "Not allowed");
}
