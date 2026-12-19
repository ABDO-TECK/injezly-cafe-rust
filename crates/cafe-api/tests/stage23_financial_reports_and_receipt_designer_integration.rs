use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use chrono::Utc;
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
        .header("x-forwarded-for", "192.168.1.35");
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

async fn login(state: &AppState, username: &str, password: &str) -> String {
    let resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "192.168.1.35")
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

fn dec_f64(val: &Value) -> f64 {
    if let Some(n) = val.as_f64() {
        n
    } else if let Some(s) = val.as_str() {
        s.parse::<f64>().unwrap_or(0.0)
    } else {
        0.0
    }
}

#[tokio::test]
async fn stage23_financial_reports_and_receipt_designer() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 23 integration test");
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

    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .expect("reset clock");

    let admin_hash = hash_password("admin123").expect("hash admin password");
    let seed = seed_defaults(&pool, &admin_hash)
        .await
        .expect("seed defaults");
    let branch_id = seed.main_branch_id;

    let pw_hash = hash_password("passWord#23").unwrap();
    for (uname, email, name, role) in [
        (
            "stage23_cashier",
            "s23_cash@example.com",
            "Stage23 Cashier",
            "cashier",
        ),
        (
            "stage23_manager",
            "s23_mgr@example.com",
            "Stage23 Manager",
            "branch_manager",
        ),
    ] {
        sqlx::query(
            "INSERT INTO users (username, email, password, name, role, branch_id)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (username) WHERE deleted_at IS NULL
             DO UPDATE SET password = EXCLUDED.password,
                           role = EXCLUDED.role,
                           branch_id = EXCLUDED.branch_id",
        )
        .bind(uname)
        .bind(email)
        .bind(&pw_hash)
        .bind(name)
        .bind(role)
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();
    }

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.27",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login(&state, "admin", "admin123").await;
    let mgr_token = login(&state, "stage23_manager", "passWord#23").await;
    let cashier_token = login(&state, "stage23_cashier", "passWord#23").await;

    let orig_owner_settings =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    let mut cfg = orig_owner_settings.clone();
    cfg["inventory_enabled"] = json!(true);
    cfg["allow_negative_stock"] = json!(true);
    cfg["require_open_shift_for_sales"] = json!(false);
    let r = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(cfg),
    )
    .await;
    assert_eq!(r.status(), StatusCode::OK);

    let reset_mgr = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &owner_token,
        Some(json!({ "branch_id": branch_id })),
    )
    .await;
    assert_eq!(reset_mgr.status(), StatusCode::OK);

    // Pick a seeded product and variant
    let catalog = body_json(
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
    let prod = &catalog["products"].as_array().unwrap()[0];
    let prod_id = prod["id"].as_i64().unwrap();
    let var_id = prod["variants"].as_array().unwrap()[0]["id"]
        .as_i64()
        .unwrap();

    // Create a raw material (cost = 0.25/g)
    let mat_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/materials",
        &mgr_token,
        Some(json!({
            "branch_id": branch_id,
            "name": "Stage23 Arabica Beans",
            "unit": "g",
            "cost_per_unit": "0.25",
            "min_stock_level": 50
        })),
    )
    .await;
    assert_eq!(mat_resp.status(), StatusCode::CREATED);
    let mat_id = body_json(mat_resp).await["material_id"].as_i64().unwrap();

    // Add 500 g stock
    let add_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/materials/adjust",
        &mgr_token,
        Some(json!({
            "branch_id": branch_id,
            "material_id": mat_id,
            "mode": "add",
            "amount": 500,
            "notes": "Stage23 initial restock"
        })),
    )
    .await;
    assert_eq!(add_resp.status(), StatusCode::OK);

    // Record 10 g waste (= 2.50 waste cost)
    let waste_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/materials/adjust",
        &mgr_token,
        Some(json!({
            "branch_id": branch_id,
            "material_id": mat_id,
            "mode": "waste",
            "amount": 10,
            "notes": "Stage23 spoilage"
        })),
    )
    .await;
    assert_eq!(waste_resp.status(), StatusCode::OK);

    // Attach recipe: 20 g per cup (= 5.00 items COGS)
    sqlx::query(
        "INSERT INTO variant_stock_recipes (product_variant_id, material_id, quantity_required, unit)
         VALUES ($1, $2, 20, 'g')
         ON CONFLICT (product_variant_id, material_id)
         DO UPDATE SET quantity_required = EXCLUDED.quantity_required, unit = 'g'",
    )
    .bind(var_id)
    .bind(mat_id)
    .execute(&pool)
    .await
    .unwrap();

    // Create modifier group with option (price 4.00, 4 g material = 1.00 modifier COGS)
    let mod_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/modifiers",
        &mgr_token,
        Some(json!({
            "branch_id": branch_id,
            "name": "Stage23 Extras",
            "selection_mode": "multiple",
            "is_required": false,
            "product_ids": [prod_id],
            "options": [{
                "name": "Stage23 Extra Shot",
                "price": "4.00",
                "material_id": mat_id,
                "deduct_quantity": 4,
                "deduct_unit": "g",
                "is_active": true
            }]
        })),
    )
    .await;
    assert_eq!(mod_resp.status(), StatusCode::CREATED);
    let mod_body = body_json(mod_resp).await;
    let mod_group_id = mod_body["id"].as_i64().unwrap();
    let mod_opt_id = mod_body["options"].as_array().unwrap()[0]["id"]
        .as_i64()
        .unwrap();

    // Open a cashier shift
    let shift_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "opening_cash": "100.00",
            "opening_notes": "Stage23 shift"
        })),
    )
    .await;
    assert_eq!(shift_resp.status(), StatusCode::CREATED);
    let shift_id = body_json(shift_resp).await["id"].as_i64().unwrap();

    // Create paid takeaway order with variant + modifier
    let ord1_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "order_type": "takeaway",
            "items": [{
                "product_id": prod_id,
                "variant_id": var_id,
                "quantity": 1,
                "modifier_option_ids": [mod_opt_id]
            }]
        })),
    )
    .await;
    assert_eq!(ord1_resp.status(), StatusCode::CREATED);
    let ord1_id = body_json(ord1_resp).await["id"].as_i64().unwrap();

    let pay_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{ord1_id}/pay"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "payment_method": "cash"
        })),
    )
    .await;
    assert_eq!(pay_resp.status(), StatusCode::OK);

    // Create second takeaway order and cancel it
    let ord2_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "order_type": "takeaway",
            "items": [{
                "product_id": prod_id,
                "variant_id": var_id,
                "quantity": 1,
                "modifier_option_ids": []
            }]
        })),
    )
    .await;
    assert_eq!(ord2_resp.status(), StatusCode::CREATED);
    let ord2_id = body_json(ord2_resp).await["id"].as_i64().unwrap();

    let cancel_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{ord2_id}/cancel"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "reason": "Stage23 cancel test"
        })),
    )
    .await;
    assert_eq!(cancel_resp.status(), StatusCode::OK);

    // Fetch Owner, Manager financial reports, and CSV
    let today = Utc::now().date_naive();
    let owner_rep_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/owner/reports/financial?start_date={today}&end_date={today}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(owner_rep_resp.status(), StatusCode::OK);
    let rep = body_json(owner_rep_resp).await;

    let items_cogs = dec_f64(&rep["items_cogs"]);
    let mod_rev = dec_f64(&rep["modifiers_revenue"]);
    let mod_cogs = dec_f64(&rep["modifiers_cogs"]);
    let waste_cost = dec_f64(&rep["waste_cost"]);
    let est_profit = dec_f64(&rep["estimated_profit"]);
    let net_after_waste = dec_f64(&rep["net_profit_after_waste"]);

    assert!(
        items_cogs >= 5.0,
        "expected items_cogs >= 5.0, got {items_cogs}"
    );
    assert!(
        mod_rev >= 4.0,
        "expected modifiers_revenue >= 4.0, got {mod_rev}"
    );
    assert!(
        mod_cogs >= 1.0,
        "expected modifiers_cogs >= 1.0, got {mod_cogs}"
    );
    assert!(
        waste_cost >= 2.5,
        "expected waste_cost >= 2.5, got {waste_cost}"
    );
    assert!(
        (net_after_waste - (est_profit - waste_cost)).abs() < 0.02,
        "net_profit_after_waste mismatch: {net_after_waste} vs {est_profit} - {waste_cost}"
    );
    assert!(rep["cancelled_orders_count"].as_i64().unwrap() >= 1);
    assert!(dec_f64(&rep["cancelled_orders_amount"]) > 0.0);
    assert!(!rep["daily_series"].as_array().unwrap().is_empty());
    assert!(!rep["order_type_breakdown"].as_array().unwrap().is_empty());
    assert!(rep["shifts_summary"]["total_shifts"].as_i64().unwrap() >= 1);
    assert!(!rep["top_modifiers"].as_array().unwrap().is_empty());
    assert!(!rep["branch_financials"].as_array().unwrap().is_empty());
    assert!(dec_f64(&rep["inventory_summary"]["total_stock_value"]) >= 0.0);

    let mgr_rep_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/manager/reports/financial?start_date={today}&end_date={today}"),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(mgr_rep_resp.status(), StatusCode::OK);
    let mgr_rep = body_json(mgr_rep_resp).await;
    assert!(dec_f64(&mgr_rep["items_cogs"]) >= 5.0);

    let csv_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/owner/reports/export.csv?start_date={today}&end_date={today}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(csv_resp.status(), StatusCode::OK);
    let csv_text = String::from_utf8(body_bytes(csv_resp).await).unwrap();
    assert!(csv_text.contains("net_profit_after_waste"));
    assert!(csv_text.contains("order_type,"));
    assert!(csv_text.contains("modifier,"));

    // 2. Receipt Designer: custom font, per-section fonts, table styles & permanent watermark
    let orig_prn_cfg = body_json(
        api_call(
            &state,
            "GET",
            "/api/v1/printers/settings",
            &cashier_token,
            None,
        )
        .await,
    )
    .await;

    let mut custom_prn_cfg = orig_prn_cfg.clone();
    custom_prn_cfg["template"]["custom_fonts"] = json!([{
        "id": "s23font",
        "name": "Stage23 Arabic Font",
        "format": "woff2",
        "data_url": "data:font/woff2;base64,d09GMgABAAAAAA=="
    }]);
    custom_prn_cfg["template"]["typography"]["global_font"] = json!("tahoma");
    custom_prn_cfg["template"]["typography"]["header_title"]["font_family"] =
        json!("custom:s23font");
    custom_prn_cfg["template"]["typography"]["totals"]["font_family"] = json!("tahoma");
    custom_prn_cfg["template"]["tables"]["items_table"]["width_pct"] = json!(94);
    custom_prn_cfg["template"]["tables"]["items_table"]["border_style"] = json!("horizontal");
    custom_prn_cfg["template"]["tables"]["totals_label_pct"] = json!(65);

    let save_prn_resp = api_call(
        &state,
        "POST",
        "/api/v1/printers/settings",
        &cashier_token,
        Some(custom_prn_cfg.clone()),
    )
    .await;
    assert_eq!(save_prn_resp.status(), StatusCode::OK);

    let reloaded_prn_cfg = body_json(
        api_call(
            &state,
            "GET",
            "/api/v1/printers/settings",
            &cashier_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(
        reloaded_prn_cfg["template"]["custom_fonts"][0]["id"],
        json!("s23font")
    );
    assert_eq!(
        reloaded_prn_cfg["template"]["typography"]["header_title"]["font_family"],
        json!("custom:s23font")
    );
    assert_eq!(
        reloaded_prn_cfg["template"]["tables"]["items_table"]["width_pct"],
        json!(94)
    );

    let preview_resp = api_call(
        &state,
        "POST",
        "/api/v1/printers/preview-layout",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "sample_type": "receipt",
            "auto_layout": false,
            "layout": {
                "paper_width_mm": 80,
                "printable_width_mm": 72,
                "font_size_px": 11,
                "font_weight": 600,
                "border_width_pt": 1.0,
                "margin_mm": 1,
                "print_scale": 100,
                "line_height_pct": 122
            },
            "template": reloaded_prn_cfg["template"]
        })),
    )
    .await;
    assert_eq!(preview_resp.status(), StatusCode::OK);
    let preview_html = body_json(preview_resp).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(preview_html.contains("@font-face"));
    assert!(preview_html.contains("InjezlyCustom_s23font"));
    assert!(preview_html.contains("items-table"));
    assert!(preview_html.contains("totals-table"));
    assert!(preview_html.contains("<colgroup>"));
    assert!(preview_html.contains("powered by injezly"));
    assert!(preview_html.contains("injezly.com"));
    assert!(!preview_html.contains("01096352154"));

    // 3. Strict cleanup in FK order
    let restore_prn_resp = api_call(
        &state,
        "POST",
        "/api/v1/printers/settings",
        &cashier_token,
        Some(orig_prn_cfg),
    )
    .await;
    assert_eq!(restore_prn_resp.status(), StatusCode::OK);

    sqlx::query("DELETE FROM invoices WHERE order_id IN ($1, $2)")
        .bind(ord1_id)
        .bind(ord2_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM orders WHERE id IN ($1, $2)")
        .bind(ord1_id)
        .bind(ord2_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM cashier_shifts WHERE id = $1")
        .bind(shift_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM variant_stock_recipes WHERE material_id = $1")
        .bind(mat_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM modifier_groups WHERE id = $1")
        .bind(mod_group_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM material_stock_history WHERE material_id = $1")
        .bind(mat_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM branch_material_stock WHERE material_id = $1")
        .bind(mat_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM inventory_materials WHERE id = $1")
        .bind(mat_id)
        .execute(&pool)
        .await
        .unwrap();

    let restore_owner = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(orig_owner_settings),
    )
    .await;
    assert_eq!(restore_owner.status(), StatusCode::OK);

    let reset_done = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &owner_token,
        Some(json!({ "branch_id": branch_id })),
    )
    .await;
    assert_eq!(reset_done.status(), StatusCode::OK);
}
