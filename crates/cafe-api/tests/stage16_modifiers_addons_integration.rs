use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use rust_decimal::Decimal;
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
async fn stage16_modifiers_addons_validation_stock_kds_and_printing() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 16 integration test");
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
        .expect("clear branch workflow override for stage16");
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value)
         VALUES ('barista_workflow_mode', 'screen_and_ticket')
         ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
    )
    .execute(&pool)
    .await
    .expect("enable KDS screen mode for stage16");

    let mgr_hash = hash_password("mgrPass#16").unwrap();
    let cash_hash = hash_password("cashPass#16").unwrap();
    let bar_hash = hash_password("barPass#16").unwrap();

    for (uname, pwh, role, name, email) in [
        (
            "stage16_mgr",
            &mgr_hash,
            "branch_manager",
            "Stage16 Manager",
            "s16_mgr@example.com",
        ),
        (
            "stage16_cashier",
            &cash_hash,
            "cashier",
            "Stage16 Cashier",
            "s16_cash@example.com",
        ),
        (
            "stage16_barista",
            &bar_hash,
            "employee",
            "Stage16 Barista",
            "s16_bar@example.com",
        ),
    ] {
        sqlx::query(
            "INSERT INTO users (username, email, password, name, role, branch_id)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (username) WHERE deleted_at IS NULL
             DO UPDATE SET password = EXCLUDED.password, role = EXCLUDED.role, branch_id = EXCLUDED.branch_id",
        )
        .bind(uname)
        .bind(email)
        .bind(pwh)
        .bind(name)
        .bind(role)
        .bind(seed.main_branch_id)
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

    let owner_token = login_as(&state, "admin", "admin123", "10.0.16.1").await;
    let mgr_token = login_as(&state, "stage16_mgr", "mgrPass#16", "10.0.16.2").await;
    let cashier_token = login_as(&state, "stage16_cashier", "cashPass#16", "10.0.16.3").await;
    let barista_token = login_as(&state, "stage16_barista", "barPass#16", "10.0.16.4").await;

    // Open an active shift for cashier if none is currently open
    let active_shift_resp = api_call(
        &state,
        "GET",
        "/api/v1/pos/shifts/active",
        &cashier_token,
        None,
    )
    .await;
    if active_shift_resp.status() == StatusCode::OK {
        let active_json = body_json(active_shift_resp).await;
        if active_json["active_shift"].is_null() {
            let open_resp = api_call(
                &state,
                "POST",
                "/api/v1/pos/shifts/open",
                &cashier_token,
                Some(json!({ "opening_cash": "100.00" })),
            )
            .await;
            assert_eq!(open_resp.status(), StatusCode::CREATED);
        }
    }

    // 1. Create raw material (Fresh Milk 10.0 L) in branch
    let milk_mat_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/materials",
        &mgr_token,
        Some(json!({
            "name": "حليب إضافات Stage16",
            "unit": "l",
            "cost_per_unit": "40.00",
            "min_stock_level": "1",
            "initial_quantity": "10",
            "is_active": true
        })),
    )
    .await;
    assert_eq!(milk_mat_resp.status(), StatusCode::CREATED);
    let milk_mat_id = body_json(milk_mat_resp).await["material_id"]
        .as_i64()
        .unwrap();

    // 2. Owner creates a category and a tea product (untracked direct product stock so modifier material stock is isolated cleanly)
    let cat_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/categories",
        &owner_token,
        Some(json!({
            "name": "مشروبات ساخنة Stage16",
            "name_ar": "مشروبات ساخنة Stage16",
            "name_en": "Hot Drinks S16"
        })),
    )
    .await;
    assert_eq!(cat_resp.status(), StatusCode::CREATED);
    let cat_id = body_json(cat_resp).await["id"].as_i64().unwrap();

    let prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "شاي أحمر Stage16",
            "category_id": cat_id,
            "price": "20.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "stock_unit": "cup",
            "track_inventory": false,
            "sell_by_weight": false,
            "branch_ids": [seed.main_branch_id],
            "variants": [
                {
                    "size": "قياسي",
                    "price": "20.00",
                    "stock_deduction_qty": "1",
                    "stock_deduction_unit": "cup"
                }
            ]
        })),
    )
    .await;
    assert_eq!(prod_resp.status(), StatusCode::CREATED);
    let prod_json = body_json(prod_resp).await;
    let tea_prod_id = prod_json["id"].as_i64().unwrap();
    let tea_var_id = prod_json["variants"][0]["id"].as_i64().unwrap();

    // 3. Owner creates a global REQUIRED SINGLE modifier group linked to the category
    let owner_mod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/modifiers",
        &owner_token,
        Some(json!({
            "name": "نكهة الشاي Stage16",
            "selection_mode": "single",
            "is_required": true,
            "max_selections": 1,
            "is_active": true,
            "category_ids": [cat_id],
            "product_ids": [],
            "options": [
                { "name": "قرنفل", "price": "3.00", "is_active": true },
                { "name": "نعناع", "price": "2.00", "is_active": true }
            ]
        })),
    )
    .await;
    assert_eq!(owner_mod_resp.status(), StatusCode::CREATED);
    let owner_group = body_json(owner_mod_resp).await;
    let owner_group_id = owner_group["id"].as_i64().unwrap();
    let clove_opt_id = owner_group["options"][0]["id"].as_i64().unwrap();
    let mint_opt_id = owner_group["options"][1]["id"].as_i64().unwrap();

    // Cross-scope RBAC guard: Branch Manager cannot update or delete Owner's global modifier group
    let forbidden_update = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/modifiers/{owner_group_id}/update"),
        &mgr_token,
        Some(json!({
            "name": "محاولة تعديل",
            "selection_mode": "single",
            "is_required": false,
            "options": []
        })),
    )
    .await;
    assert_eq!(forbidden_update.status(), StatusCode::FORBIDDEN);

    let forbidden_delete = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/modifiers/{owner_group_id}/delete"),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(forbidden_delete.status(), StatusCode::FORBIDDEN);

    // 4. Branch Manager creates a branch-local MULTIPLE OPTIONAL modifier group (max 2) with raw material deduction
    let mgr_mod_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/modifiers",
        &mgr_token,
        Some(json!({
            "name": "إضافات الكافيه Stage16",
            "selection_mode": "multiple",
            "is_required": false,
            "max_selections": 2,
            "is_active": true,
            "category_ids": [],
            "product_ids": [tea_prod_id],
            "options": [
                {
                    "name": "إضافة حليب",
                    "price": "5.00",
                    "material_id": milk_mat_id,
                    "deduct_quantity": "0.25",
                    "deduct_unit": "l",
                    "is_active": true
                },
                { "name": "كراميل", "price": "4.00", "is_active": true },
                { "name": "بندق", "price": "4.00", "is_active": true }
            ]
        })),
    )
    .await;
    assert_eq!(mgr_mod_resp.status(), StatusCode::CREATED);
    let mgr_group = body_json(mgr_mod_resp).await;
    let mgr_group_id = mgr_group["id"].as_i64().unwrap();
    let milk_opt_id = mgr_group["options"][0]["id"].as_i64().unwrap();
    let caramel_opt_id = mgr_group["options"][1]["id"].as_i64().unwrap();
    let hazelnut_opt_id = mgr_group["options"][2]["id"].as_i64().unwrap();

    // 5. Verify POS Catalog returns modifier_groups & attaches both category-level and product-level groups to Tea
    let pos_cat_resp = api_call(&state, "GET", "/api/v1/pos/catalog", &cashier_token, None).await;
    assert_eq!(pos_cat_resp.status(), StatusCode::OK);
    let pos_cat = body_json(pos_cat_resp).await;
    let tea_in_pos = pos_cat["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"].as_i64() == Some(tea_prod_id))
        .expect("Tea product missing from POS catalog");
    let tea_mod_ids: Vec<i64> = tea_in_pos["modifier_group_ids"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_i64())
        .collect();
    assert!(tea_mod_ids.contains(&owner_group_id));
    assert!(tea_mod_ids.contains(&mgr_group_id));

    // 6. Server-side validation guards (422):
    // 6a. Missing required modifier group
    let missing_req_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "items": [{
                "product_id": tea_prod_id,
                "variant_id": tea_var_id,
                "quantity": 1,
                "modifier_option_ids": [milk_opt_id]
            }]
        })),
    )
    .await;
    assert_eq!(missing_req_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 6b. Selecting >1 option in single-selection group
    let two_in_single_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "items": [{
                "product_id": tea_prod_id,
                "variant_id": tea_var_id,
                "quantity": 1,
                "modifier_option_ids": [clove_opt_id, mint_opt_id]
            }]
        })),
    )
    .await;
    assert_eq!(
        two_in_single_resp.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // 6c. Exceeding max_selections (3 options when max = 2)
    let over_max_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "items": [{
                "product_id": tea_prod_id,
                "variant_id": tea_var_id,
                "quantity": 1,
                "modifier_option_ids": [clove_opt_id, milk_opt_id, caramel_opt_id, hazelnut_opt_id]
            }]
        })),
    )
    .await;
    assert_eq!(over_max_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 7. Valid direct checkout with modifiers: 2 × (20 + 3 + 5 = 28) = 56.00 + deduct 0.50 L Milk (10 -> 9.50)
    let checkout_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "payment_method": "cash",
            "amount_paid": "60.00",
            "items": [{
                "product_id": tea_prod_id,
                "variant_id": tea_var_id,
                "quantity": 2,
                "modifier_option_ids": [clove_opt_id, milk_opt_id]
            }]
        })),
    )
    .await;
    assert_eq!(checkout_resp.status(), StatusCode::CREATED);
    let invoice_json = body_json(checkout_resp).await;
    let inv_id = invoice_json["id"].as_i64().unwrap();
    let order_id = invoice_json["order_id"].as_i64().unwrap();
    let inv_subtotal: Decimal = invoice_json["amount"].as_str().unwrap().parse().unwrap();
    assert_eq!(inv_subtotal, Decimal::from(56));

    // Verify milk raw material deducted by 2 * 0.25 = 0.50 -> 9.50
    let milk_after_checkout: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM branch_material_stock WHERE branch_id = $1 AND material_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(milk_mat_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(milk_after_checkout, "9.5".parse::<Decimal>().unwrap());

    // 8. Verify KDS ticket displays the selected modifiers
    let kds_resp = api_call(&state, "GET", "/api/v1/kds/queue", &barista_token, None).await;
    assert_eq!(kds_resp.status(), StatusCode::OK);
    let kds_list = body_json(kds_resp).await;
    let kds_ticket = kds_list
        .as_array()
        .unwrap()
        .iter()
        .find(|tk| tk["id"].as_i64() == Some(order_id))
        .expect("Ticket should appear on KDS");
    let kds_mods: Vec<&str> = kds_ticket["items"][0]["modifiers"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["modifier_name"].as_str())
        .collect();
    assert!(kds_mods.contains(&"قرنفل"));
    assert!(kds_mods.contains(&"إضافة حليب"));

    // 9. Verify Receipt HTML and Kitchen Ticket HTML render modifiers
    let receipt_html_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/receipt/{inv_id}/html?paper_width_mm=80"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(receipt_html_resp.status(), StatusCode::OK);
    let receipt_html = body_json(receipt_html_resp).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(receipt_html.contains("قرنفل"));
    assert!(receipt_html.contains("إضافة حليب"));

    let kitchen_html_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/kitchen/{order_id}/html?paper_width_mm=80"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(kitchen_html_resp.status(), StatusCode::OK);
    let kitchen_html = body_json(kitchen_html_resp).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(kitchen_html.contains("قرنفل"));
    assert!(kitchen_html.contains("إضافة حليب"));

    // 10. Create an order and cancel it -> verify raw material stock restores cleanly
    let order2_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "items": [{
                "product_id": tea_prod_id,
                "variant_id": tea_var_id,
                "quantity": 2,
                "modifier_option_ids": [mint_opt_id, milk_opt_id]
            }]
        })),
    )
    .await;
    assert_eq!(order2_resp.status(), StatusCode::CREATED);
    let order2_id = body_json(order2_resp).await["id"].as_i64().unwrap();

    let milk_before_cancel: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM branch_material_stock WHERE branch_id = $1 AND material_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(milk_mat_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(milk_before_cancel, Decimal::from(9));

    let cancel_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order2_id}/cancel"),
        &cashier_token,
        Some(json!({})),
    )
    .await;
    assert_eq!(cancel_resp.status(), StatusCode::OK);

    let milk_after_cancel: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM branch_material_stock WHERE branch_id = $1 AND material_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(milk_mat_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(milk_after_cancel, "9.5".parse::<Decimal>().unwrap());

    // Cleanup global modifier group created by Owner so repeated runs stay clean
    let del_owner_mod = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/modifiers/{owner_group_id}/delete"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(del_owner_mod.status(), StatusCode::OK);

    let del_mgr_mod = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/modifiers/{mgr_group_id}/delete"),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(del_mgr_mod.status(), StatusCode::OK);

    sqlx::query("SELECT pg_advisory_unlock(9001001)")
        .execute(&mut *_lock_conn)
        .await
        .ok();
}
