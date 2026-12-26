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
        .header("x-forwarded-for", "10.0.28.10");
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
                .header("x-forwarded-for", "10.0.28.1")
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
async fn stage28_payment_methods_receipt_merge_and_defaults() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 28 integration test");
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
        "DELETE FROM system_settings WHERE setting_key IN ('last_valid_time', 'payment_methods_json', 'print_template_config')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.33",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123").await;

    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username IN ('s28_mgr', 's28_cashier', 's28_waiter')
           AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    for (uname, role, label) in [
        ("s28_mgr", "branch_manager", "Stage28 Manager"),
        ("s28_cashier", "cashier", "Stage28 Cashier"),
        ("s28_waiter", "waiter", "Stage28 Waiter"),
    ] {
        let r = api_call(
            &state,
            "POST",
            "/api/v1/owner/users",
            &owner_token,
            Some(json!({
                "username": uname,
                "password": "passWord#28",
                "name": label,
                "role": role,
                "branch_id": branch_id
            })),
        )
        .await;
        assert_eq!(r.status(), StatusCode::CREATED, "failed creating {uname}");
    }

    let mgr_token = login_as(&state, "s28_mgr", "passWord#28").await;
    let cashier_token = login_as(&state, "s28_cashier", "passWord#28").await;
    let waiter_token = login_as(&state, "s28_waiter", "passWord#28").await;

    // 1) Default payment_methods MUST contain ONLY cash
    let owner_cfg_initial =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    let default_methods = owner_cfg_initial["payment_methods"].as_array().unwrap();
    assert_eq!(default_methods.len(), 1);
    assert_eq!(default_methods[0]["code"], "cash");
    assert_eq!(default_methods[0]["label_ar"], "نقدي");
    assert_eq!(default_methods[0]["is_active"], true);
    assert_eq!(default_methods[0]["is_system"], true);

    let pos_catalog_initial = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/pos/catalog?branch_id={branch_id}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(
        pos_catalog_initial["config"]["payment_methods"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // 2) Branch manager customizes methods (attempting to disable cash keeps cash active)
    let mut mgr_cfg = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/manager/settings?branch_id={branch_id}"),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    mgr_cfg["branch_id"] = json!(branch_id);
    mgr_cfg["payment_methods"] = json!([
        {
            "code": "cash",
            "label_ar": "نقدي",
            "label_en": "Cash",
            "icon": "cash",
            "is_active": false,
            "is_system": true
        },
        {
            "code": "vodafone_cash",
            "label_ar": "فودافون كاش",
            "label_en": "Vodafone Cash",
            "icon": "phone",
            "is_active": true
        }
    ]);
    let mgr_save = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(mgr_cfg),
    )
    .await;
    assert_eq!(mgr_save.status(), StatusCode::OK);
    let mgr_saved_json = body_json(mgr_save).await;
    let mgr_methods = mgr_saved_json["payment_methods"].as_array().unwrap();
    assert_eq!(mgr_methods.len(), 2);
    assert_eq!(mgr_methods[0]["code"], "cash");
    assert_eq!(mgr_methods[0]["is_active"], true);
    assert_eq!(mgr_methods[1]["code"], "vodafone_cash");

    // 3) Owner global save overrides stale branch payment_methods immediately + enables tax & service
    let mut owner_cfg = owner_cfg_initial.clone();
    owner_cfg["tax_rate"] = json!("14");
    owner_cfg["service_fee_rate"] = json!("10");
    owner_cfg["require_open_shift_for_sales"] = json!(false);
    owner_cfg["payment_methods"] = json!([
        {
            "code": "cash",
            "label_ar": "نقدي",
            "label_en": "Cash",
            "icon": "cash",
            "is_active": true,
            "is_system": true
        },
        {
            "code": "instapay",
            "label_ar": "إنستاباي",
            "label_en": "InstaPay",
            "icon": "phone",
            "is_active": true
        }
    ]);
    let owner_save = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(owner_cfg),
    )
    .await;
    assert_eq!(owner_save.status(), StatusCode::OK);

    let pos_catalog_after = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/pos/catalog?branch_id={branch_id}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await;
    let active_methods = pos_catalog_after["config"]["payment_methods"]
        .as_array()
        .unwrap();
    assert_eq!(active_methods.len(), 2);
    assert_eq!(active_methods[1]["code"], "instapay");
    assert_eq!(active_methods[1]["label_ar"], "إنستاباي");

    // 4) Create product + free modifiers, order two teas with different free modifiers, pay with instapay
    let prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "شاي ستيج28",
            "price": 15.0,
            "use_variants": false,
            "availability": true,
            "requires_barista": false,
            "branch_ids": [branch_id]
        })),
    )
    .await;
    assert_eq!(prod_resp.status(), StatusCode::CREATED);
    let prod_id = body_json(prod_resp).await["id"].as_i64().unwrap();

    let mod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/modifiers",
        &owner_token,
        Some(json!({
            "name": "Stage28 Sugar",
            "selection_mode": "single",
            "is_required": false,
            "is_active": true,
            "product_ids": [prod_id],
            "options": [
                { "name": "بدون سكر س28", "price": 0.0, "is_active": true },
                { "name": "سكر زيادة س28", "price": 0.0, "is_active": true }
            ]
        })),
    )
    .await;
    assert_eq!(mod_resp.status(), StatusCode::CREATED);
    let mod_group = body_json(mod_resp).await;
    let free_opt_a = mod_group["options"][0]["id"].as_i64().unwrap();
    let free_opt_b = mod_group["options"][1]["id"].as_i64().unwrap();

    let table_id: i64 =
        sqlx::query_scalar("SELECT id FROM tables WHERE branch_id = $1 ORDER BY number LIMIT 1")
            .bind(branch_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    // Order via waiter with 2 Tea items having different free modifiers
    let order_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &waiter_token,
        Some(json!({
            "branch_id": branch_id,
            "order_type": "dine_in",
            "table_id": table_id,
            "items": [
                { "product_id": prod_id, "quantity": 1, "modifier_option_ids": [free_opt_a] },
                { "product_id": prod_id, "quantity": 1, "modifier_option_ids": [free_opt_b] }
            ]
        })),
    )
    .await;
    assert_eq!(order_resp.status(), StatusCode::CREATED);
    let order_id = body_json(order_resp).await["id"].as_i64().unwrap();

    // Pay with custom payment method `instapay` — verify tax (14%) + service (10%) totals
    let pay_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/pay"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "payment_method": "instapay",
            "discount": 0
        })),
    )
    .await;
    assert_eq!(pay_resp.status(), StatusCode::OK);
    let paid = body_json(pay_resp).await;
    assert_eq!(paid["payment_method"], "instapay");
    // Subtotal 30.00 + Tax 14% (4.20) + Service 10% (3.00) = 37.20
    assert_eq!(paid["amount"], "30.00");
    assert_eq!(paid["tax_amount"], "4.20");
    assert_eq!(paid["service_charge"], "3.00");
    assert_eq!(paid["final_amount"], "37.20");
    let invoice_id = paid["id"].as_i64().unwrap();

    // Switch receipt modifiers mode to `paid_only` so free modifiers are hidden and identical Tea rows merge
    let mut prn_cfg = body_json(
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
    prn_cfg["template"]["receipt_columns"]["modifiers_display_mode"] = json!("paid_only");
    let save_prn_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/printers/settings?branch_id={branch_id}"),
        &cashier_token,
        Some(prn_cfg),
    )
    .await;
    assert_eq!(save_prn_resp.status(), StatusCode::OK);

    // Fetch receipt HTML — with `paid_only` modifiers, both Tea lines merge into 1 row with qty=2
    let html_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/receipt/{invoice_id}/html?branch_id={branch_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(html_resp.status(), StatusCode::OK);
    let html_json = body_json(html_resp).await;
    let html = html_json["html"].as_str().unwrap();
    assert!(html.contains("إنستاباي"));
    assert_eq!(html.matches("<td>شاي ستيج28</td>").count(), 1);
    assert!(html.contains("<td class=\"text-center\">2</td>"));
    assert!(!html.contains("بدون سكر س28"));
    assert!(!html.contains("سكر زيادة س28"));

    // 5) Check item note renders RTL return arrow `↲` (and never `↳`)
    let order_note_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "order_type": "takeaway",
            "payment_method": "cash",
            "amount_paid": 20.0,
            "items": [
                { "product_id": prod_id, "quantity": 1, "notes": "نعناع طازج" }
            ]
        })),
    )
    .await;
    assert_eq!(order_note_resp.status(), StatusCode::CREATED);
    let note_inv_id = body_json(order_note_resp).await["id"].as_i64().unwrap();

    let note_html_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/receipt/{note_inv_id}/html?branch_id={branch_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(note_html_resp.status(), StatusCode::OK);
    let note_html_json = body_json(note_html_resp).await;
    let note_html = note_html_json["html"].as_str().unwrap();
    assert!(note_html.contains("↲ نعناع طازج"));
    assert!(!note_html.contains("↳"));

    // Cleanup test overrides so later tests see clean defaults
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "DELETE FROM system_settings WHERE setting_key IN ('payment_methods_json', 'tax_rate', 'service_fee_rate', 'print_template_config')",
    )
    .execute(&pool)
    .await
    .unwrap();
}
