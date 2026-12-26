use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_printer::PrintTemplateSettings;
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use std::str::FromStr;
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
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .header("x-forwarded-for", "10.0.24.10");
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
    assert_eq!(resp.status(), StatusCode::OK, "login failed for {username}");
    body_json(resp).await["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn stage24_workflow_modes_receipt_and_db_reset() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 24 integration test");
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

    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .expect("reset clock");
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value)
         VALUES ('require_open_shift_for_sales', '0')
         ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM branch_settings WHERE setting_key = 'barista_workflow_mode'")
        .execute(&pool)
        .await
        .expect("clear branch workflow override for stage24");
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value)
         VALUES ('barista_workflow_mode', 'ticket_only')
         ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
    )
    .execute(&pool)
    .await
    .unwrap();

    let staff_hash = hash_password("passWord#24").unwrap();
    for (uname, role, name, email) in [
        (
            "stage24_mgr",
            "branch_manager",
            "Stage24 Manager",
            "s24_mgr@example.com",
        ),
        (
            "stage24_cashier",
            "cashier",
            "Stage24 Cashier",
            "s24_cashier@example.com",
        ),
        (
            "stage24_waiter",
            "waiter",
            "Stage24 Waiter",
            "s24_waiter@example.com",
        ),
        (
            "stage24_barista",
            "employee",
            "Stage24 Barista",
            "s24_barista@example.com",
        ),
    ] {
        sqlx::query(
            "INSERT INTO users (username, password, role, branch_id, name, email)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (username) WHERE deleted_at IS NULL
             DO UPDATE SET password = EXCLUDED.password, role = EXCLUDED.role, branch_id = EXCLUDED.branch_id",
        )
        .bind(uname)
        .bind(&staff_hash)
        .bind(role)
        .bind(branch_id)
        .bind(name)
        .bind(email)
        .execute(&pool)
        .await
        .unwrap();
    }

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.34",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.0.24.1").await;
    let mgr_token = login_as(&state, "stage24_mgr", "passWord#24", "10.0.24.2").await;
    let cashier_token = login_as(&state, "stage24_cashier", "passWord#24", "10.0.24.3").await;
    let waiter_token = login_as(&state, "stage24_waiter", "passWord#24", "10.0.24.4").await;
    let barista_token = login_as(&state, "stage24_barista", "passWord#24", "10.0.24.5").await;

    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value)
         VALUES ('inventory_enabled', 'true'), ('allow_negative_stock', 'false')
         ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Seed category & two barista products with tracked stock
    let cat_id: i64 = sqlx::query_scalar(
        "INSERT INTO product_categories (name, name_ar, name_en)
         VALUES ('S24 Coffee', 'قهوة S24', 'S24 Coffee')
         RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO category_branches (category_id, branch_id) VALUES ($1, $2)
         ON CONFLICT (category_id, branch_id) DO NOTHING",
    )
    .bind(cat_id)
    .bind(branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let prod_a_id: i64 = sqlx::query_scalar(
        "INSERT INTO products (name, price, category, category_id, use_variants, availability, track_inventory, requires_barista)
         VALUES ('S24 Espresso', 50.00, 'S24 Coffee', $1, TRUE, TRUE, TRUE, TRUE)
         RETURNING id",
    )
    .bind(cat_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO product_branches (product_id, branch_id) VALUES ($1, $2)
         ON CONFLICT (product_id, branch_id) DO NOTHING",
    )
    .bind(prod_a_id)
    .bind(branch_id)
    .execute(&pool)
    .await
    .unwrap();
    let var_a_id: i64 = sqlx::query_scalar(
        "INSERT INTO product_variants (product_id, size, price)
         VALUES ($1, 'Standard', 50.00)
         RETURNING id",
    )
    .bind(prod_a_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO inventory (branch_id, product_variant_id, quantity)
         VALUES ($1, $2, 20)
         ON CONFLICT (branch_id, product_variant_id) DO UPDATE SET quantity = EXCLUDED.quantity",
    )
    .bind(branch_id)
    .bind(var_a_id)
    .execute(&pool)
    .await
    .unwrap();

    let prod_b_id: i64 = sqlx::query_scalar(
        "INSERT INTO products (name, price, category, category_id, use_variants, availability, track_inventory, requires_barista)
         VALUES ('S24 Latte', 70.00, 'S24 Coffee', $1, TRUE, TRUE, TRUE, TRUE)
         RETURNING id",
    )
    .bind(cat_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO product_branches (product_id, branch_id) VALUES ($1, $2)
         ON CONFLICT (product_id, branch_id) DO NOTHING",
    )
    .bind(prod_b_id)
    .bind(branch_id)
    .execute(&pool)
    .await
    .unwrap();
    let var_b_id: i64 = sqlx::query_scalar(
        "INSERT INTO product_variants (product_id, size, price)
         VALUES ($1, 'Standard', 70.00)
         RETURNING id",
    )
    .bind(prod_b_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO inventory (branch_id, product_variant_id, quantity)
         VALUES ($1, $2, 20)
         ON CONFLICT (branch_id, product_variant_id) DO UPDATE SET quantity = EXCLUDED.quantity",
    )
    .bind(branch_id)
    .bind(var_b_id)
    .execute(&pool)
    .await
    .unwrap();

    let table_id: i64 = sqlx::query_scalar(
        "INSERT INTO tables (branch_id, number, capacity, status, location)
         VALUES ($1, 240, 4, 'occupied', 'S24 Hall')
         RETURNING id",
    )
    .bind(branch_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Register preview kitchen printer
    let k_prn = api_call(
        &state,
        "POST",
        "/api/v1/printers",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "name": "S24 Kitchen Preview",
            "role": "kitchen",
            "connection_type": "preview_only",
            "target": "",
            "paper_width_mm": 80,
            "copies": 1,
            "auto_cut": true,
            "open_cash_drawer": false,
            "auto_print": true,
            "is_default": true,
            "is_active": true,
            "codepage": 0
        })),
    )
    .await;
    assert_eq!(k_prn.status(), StatusCode::CREATED);

    // 1. ticket_only mode: takeaway direct checkout completes immediately, KDS queue stays empty
    let chk_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "order_type": "takeaway",
            "payment_method": "cash",
            "amount_paid": "50.00",
            "items": [{
                "product_id": prod_a_id,
                "variant_id": var_a_id,
                "quantity": 1
            }]
        })),
    )
    .await;
    assert_eq!(chk_resp.status(), StatusCode::CREATED);
    let inv_json = body_json(chk_resp).await;
    let inv_id = inv_json["id"].as_i64().unwrap();
    let order_id = inv_json["order_id"].as_i64().unwrap();

    let ord_row: (String, bool) =
        sqlx::query_as("SELECT status, barista_dismissed_at IS NOT NULL FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ord_row.0, "completed");
    assert!(ord_row.1, "barista_dismissed_at must be set in ticket_only");

    let kds_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/kds/queue?branch_id={branch_id}"),
        &barista_token,
        None,
    )
    .await;
    assert_eq!(kds_resp.status(), StatusCode::OK);
    assert_eq!(body_json(kds_resp).await.as_array().unwrap().len(), 0);

    // 2. Completed order 30-min edit: 403 without manager approval, 200 with approval + invoice sync + kitchen diff
    let edit_no_auth = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/edit"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "items": [
                { "product_id": prod_a_id, "variant_id": var_a_id, "quantity": 1 },
                { "product_id": prod_b_id, "variant_id": var_b_id, "quantity": 1 }
            ]
        })),
    )
    .await;
    assert_eq!(edit_no_auth.status(), StatusCode::FORBIDDEN);

    let edit_ok = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/edit"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "manager_username": "stage24_mgr",
            "manager_password": "passWord#24",
            "items": [
                { "product_id": prod_a_id, "variant_id": var_a_id, "quantity": 1 },
                { "product_id": prod_b_id, "variant_id": var_b_id, "quantity": 1 }
            ]
        })),
    )
    .await;
    assert_eq!(edit_ok.status(), StatusCode::OK);

    let updated_inv_amount: Decimal =
        sqlx::query_scalar("SELECT amount FROM invoices WHERE id = $1")
            .bind(inv_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(updated_inv_amount, Decimal::from_str("120.00").unwrap());

    let kitchen_html_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/kitchen/{order_id}/html?branch_id={branch_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(kitchen_html_resp.status(), StatusCode::OK);
    let kitchen_html = body_json(kitchen_html_resp).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(kitchen_html.contains("[+ جديد]"));

    // 3. Unified paid cancel / invoice cancel
    let cancel_no_auth = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/cancel"),
        &cashier_token,
        Some(json!({ "branch_id": branch_id, "reason": "No approval" })),
    )
    .await;
    assert_eq!(cancel_no_auth.status(), StatusCode::FORBIDDEN);

    let cancel_with_auth = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/cancel"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "reason": "Approved cancel",
            "manager_username": "stage24_mgr",
            "manager_password": "passWord#24"
        })),
    )
    .await;
    assert_eq!(cancel_with_auth.status(), StatusCode::OK);

    let inv_status: String = sqlx::query_scalar("SELECT status FROM invoices WHERE id = $1")
        .bind(inv_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(inv_status, "cancelled");

    let stock_a: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(branch_id)
    .bind(var_a_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let stock_b: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(branch_id)
    .bind(var_b_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock_a, Decimal::from(20));
    assert_eq!(stock_b, Decimal::from(20));

    // Also verify cancelling invoice cancels linked order & restores stock
    let chk2 = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "order_type": "takeaway",
            "payment_method": "cash",
            "items": [{ "product_id": prod_a_id, "variant_id": var_a_id, "quantity": 2 }]
        })),
    )
    .await;
    assert_eq!(chk2.status(), StatusCode::CREATED);
    let inv2_json = body_json(chk2).await;
    let inv2_id = inv2_json["id"].as_i64().unwrap();
    let ord2_id = inv2_json["order_id"].as_i64().unwrap();

    let void_inv = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/invoices/{inv2_id}/cancel"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "reason": "Void sync test",
            "manager_username": "stage24_mgr",
            "manager_password": "passWord#24"
        })),
    )
    .await;
    assert_eq!(void_inv.status(), StatusCode::OK);

    let ord2_status: String = sqlx::query_scalar("SELECT status FROM orders WHERE id = $1")
        .bind(ord2_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(ord2_status, "cancelled");
    let stock_a_after_void: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(branch_id)
    .bind(var_a_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock_a_after_void, Decimal::from(20));

    // 4. Role matrix: Waiter forbidden on takeaway/delivery; Cashier can release table
    for ord_type in ["takeaway", "delivery"] {
        let waiter_forb = api_call(
            &state,
            "POST",
            "/api/v1/pos/orders",
            &waiter_token,
            Some(json!({
                "branch_id": branch_id,
                "order_type": ord_type,
                "items": [{ "product_id": prod_a_id, "variant_id": var_a_id, "quantity": 1 }]
            })),
        )
        .await;
        assert_eq!(waiter_forb.status(), StatusCode::FORBIDDEN);
    }

    let free_tbl = api_call(
        &state,
        "POST",
        &format!("/api/v1/floor/tables/{table_id}/status"),
        &cashier_token,
        Some(json!({ "branch_id": branch_id, "status": "available" })),
    )
    .await;
    assert_eq!(free_tbl.status(), StatusCode::OK);
    assert_eq!(body_json(free_tbl).await["status"], "available");

    // 5. Branch-scoped workflow settings + 6. Receipt designer defaults, empty footer & watermark
    let prn_get = api_call(
        &state,
        "GET",
        &format!("/api/v1/printers/settings?branch_id={branch_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(prn_get.status(), StatusCode::OK);
    let mut prn_cfg = body_json(prn_get).await;
    prn_cfg["barista_workflow_mode"] = json!("screen_and_ticket");
    prn_cfg["auto_print_kitchen_ticket"] = json!(true);
    prn_cfg["receipt_footer"] = json!("");
    prn_cfg["template"]["show_footer_branch_address"] = json!(true);
    prn_cfg["template"]["show_footer_branch_phone"] = json!(true);
    prn_cfg["template"]["custom_branch_address"] = json!("Custom Footer Street 99");
    prn_cfg["template"]["custom_branch_phone"] = json!("01999999999");

    let prn_save = api_call(
        &state,
        "POST",
        &format!("/api/v1/printers/settings?branch_id={branch_id}"),
        &cashier_token,
        Some(prn_cfg),
    )
    .await;
    assert_eq!(prn_save.status(), StatusCode::OK);

    // Check default detail_blocks match screenshot order/zone/align
    let defaults = PrintTemplateSettings::default();
    let expected_keys: Vec<(&str, &str, &str)> = vec![
        ("date", "right", "right"),
        ("time", "right", "right"),
        ("cashier", "right", "right"),
        ("branch", "left", "right"),
        ("order_type", "left", "right"),
        ("table_number", "left", "right"),
        ("waiter_name", "right", "right"),
        ("customer_name", "right", "right"),
        ("driver_name", "left", "right"),
        ("customer_phone", "left", "right"),
        ("customer_address", "full", "center"),
    ];
    let actual_keys: Vec<(&str, &str, &str)> = defaults
        .detail_blocks
        .iter()
        .map(|s| (s.key.as_str(), s.zone.as_str(), s.align.as_str()))
        .collect();
    assert_eq!(actual_keys, expected_keys);

    let rcpt_html_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/receipt/{inv2_id}/html?branch_id={branch_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(rcpt_html_resp.status(), StatusCode::OK);
    let rcpt_html = body_json(rcpt_html_resp).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(rcpt_html.contains("Powered by injezly.com"));
    assert!(rcpt_html.contains("Custom Footer Street 99"));
    assert!(rcpt_html.contains("01999999999"));
    assert!(!rcpt_html.contains("شكراً لزيارتكم"));

    // Verify branch_settings override stored for branch
    let branch_mode: String = sqlx::query_scalar(
        "SELECT setting_value FROM branch_settings
         WHERE branch_id = $1 AND setting_key = 'barista_workflow_mode'",
    )
    .bind(branch_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(branch_mode, "screen_and_ticket");

    // 7. Full Database Reset (Owner only, safety backup, preserves session/activation/backups/error_reports/last_valid_time)
    let err_report_id: i64 = sqlx::query_scalar(
        "INSERT INTO system_error_reports (severity, source, title, message, branch_id, user_id)
         VALUES ('error', 'backend', 'S24 pre-reset report', 'Should survive reset', $1, NULL)
         RETURNING id",
    )
    .bind(branch_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value)
         VALUES ('last_valid_time', '2020-01-01T00:00:00Z')
         ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
    )
    .execute(&pool)
    .await
    .unwrap();

    let non_owner_reset = api_call(
        &state,
        "POST",
        "/api/v1/owner/database/reset",
        &mgr_token,
        Some(json!({
            "password": "passWord#24",
            "confirmation_text": "RESET",
            "seed_sample_menu": false
        })),
    )
    .await;
    assert_eq!(non_owner_reset.status(), StatusCode::FORBIDDEN);

    let bad_phrase = api_call(
        &state,
        "POST",
        "/api/v1/owner/database/reset",
        &owner_token,
        Some(json!({
            "password": "admin123",
            "confirmation_text": "NOPE",
            "seed_sample_menu": false
        })),
    )
    .await;
    assert_eq!(bad_phrase.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let bad_pw = api_call(
        &state,
        "POST",
        "/api/v1/owner/database/reset",
        &owner_token,
        Some(json!({
            "password": "wrong-password",
            "confirmation_text": "RESET",
            "seed_sample_menu": false
        })),
    )
    .await;
    assert_eq!(bad_pw.status(), StatusCode::UNAUTHORIZED);

    let reset_ok = api_call(
        &state,
        "POST",
        "/api/v1/owner/database/reset",
        &owner_token,
        Some(json!({
            "password": "admin123",
            "confirmation_text": "RESET",
            "seed_sample_menu": false
        })),
    )
    .await;
    assert_eq!(reset_ok.status(), StatusCode::OK);
    let reset_json = body_json(reset_ok).await;
    assert!(reset_json["tables_cleared"].as_i64().unwrap() > 0);
    assert!(!reset_json["safety_backup_filename"]
        .as_str()
        .unwrap()
        .is_empty());

    // Active Owner session survives
    let me_resp = api_call(&state, "GET", "/api/v1/auth/me", &owner_token, None).await;
    assert_eq!(me_resp.status(), StatusCode::OK);

    // Transactional data wiped
    let orders_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders")
        .fetch_one(&pool)
        .await
        .unwrap();
    let invoices_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM invoices")
        .fetch_one(&pool)
        .await
        .unwrap();
    let products_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM products")
        .fetch_one(&pool)
        .await
        .unwrap();
    let users_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(orders_left, 0);
    assert_eq!(invoices_left, 0);
    assert_eq!(products_left, 0);
    assert_eq!(users_left, 1);

    // Activation, pre-reset backup, error reports, and last_valid_time preserved
    let activations_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM system_activations")
        .fetch_one(&pool)
        .await
        .unwrap();
    let backups_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM backup_records")
        .fetch_one(&pool)
        .await
        .unwrap();
    let err_rep_still_exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM system_error_reports WHERE id = $1")
            .bind(err_report_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let last_valid_time: Option<String> = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'last_valid_time'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap()
    .flatten();
    assert!(activations_left >= 1);
    assert!(backups_left >= 1);
    assert_eq!(err_rep_still_exists, 1);
    assert!(last_valid_time.is_some());

    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .expect("reset clock after stage24");
    seed_defaults(&pool, &admin_hash)
        .await
        .expect("reseed defaults after stage24");
}
