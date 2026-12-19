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
async fn stage15_inventory_units_branch_settings_shifts_and_receipt_paid_change() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 15 integration test");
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

    // Ensure second branch exists for Owner cross-branch transfer test
    let second_branch_id: i64 =
        sqlx::query_scalar("SELECT id FROM branches WHERE id <> $1 ORDER BY id ASC LIMIT 1")
            .bind(seed.main_branch_id)
            .fetch_optional(&pool)
            .await
            .unwrap()
            .unwrap_or(0);
    let b2_id = if second_branch_id > 0 {
        second_branch_id
    } else {
        sqlx::query_scalar(
            "INSERT INTO branches (name, address, phone) VALUES ('Stage15 Branch 2', 'Alexandria', '01200000015') RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };

    let staff_defs = [
        (
            "stage15_mgr",
            "mgrPass#15",
            "branch_manager",
            "Stage15 Manager",
            "s15_mgr@example.com",
        ),
        (
            "stage15_cashier",
            "cashPass#15",
            "cashier",
            "Stage15 Cashier",
            "s15_cash@example.com",
        ),
    ];
    let staff_hash = hash_password("cashPass#15").unwrap();
    let mgr_hash = hash_password("mgrPass#15").unwrap();
    for (uname, _pw, role, name, email) in staff_defs {
        let pwh = if role == "branch_manager" {
            &mgr_hash
        } else {
            &staff_hash
        };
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

    let owner_token = login_as(&state, "admin", "admin123", "10.0.15.1").await;
    let mgr_token = login_as(&state, "stage15_mgr", "mgrPass#15", "10.0.15.2").await;
    let cashier_token = login_as(&state, "stage15_cashier", "cashPass#15", "10.0.15.3").await;

    // 1. Measurement units metadata endpoint
    let units_resp = api_call(&state, "GET", "/api/v1/meta/units", &owner_token, None).await;
    assert_eq!(units_resp.status(), StatusCode::OK);
    let units = body_json(units_resp).await;
    let codes: Vec<&str> = units
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|u| u["code"].as_str())
        .collect();
    assert!(codes.contains(&"kg"));
    assert!(codes.contains(&"g"));
    assert!(codes.contains(&"l"));
    assert!(codes.contains(&"ml"));
    assert!(codes.contains(&"piece"));
    assert!(codes.contains(&"cup"));

    // 2. Branch Manager creates a branch-local category, updates it, creates a branch product, deletes them cleanly
    let mgr_cat_create = api_call(
        &state,
        "POST",
        "/api/v1/manager/categories",
        &mgr_token,
        Some(json!({ "name": "سوبر ماركت تجريبي", "availability": true })),
    )
    .await;
    assert_eq!(mgr_cat_create.status(), StatusCode::CREATED);
    let mgr_cat_id = body_json(mgr_cat_create).await["id"].as_i64().unwrap();

    let mgr_cat_update = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/categories/{mgr_cat_id}/update"),
        &mgr_token,
        Some(json!({ "name": "سوبر ماركت محدث", "availability": true })),
    )
    .await;
    assert_eq!(mgr_cat_update.status(), StatusCode::OK);
    assert_eq!(body_json(mgr_cat_update).await["name"], "سوبر ماركت محدث");

    let temp_prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/products",
        &mgr_token,
        Some(json!({
            "name": "جبنة رومي قديمة",
            "category_id": mgr_cat_id,
            "price": "200.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": false,
            "stock_unit": "kg",
            "track_inventory": true,
            "sell_by_weight": true,
            "shared_product_stock": false,
            "variants": [{ "size": "قياسي", "price": "200.00", "stock_deduction_qty": "1", "stock_deduction_unit": "kg" }]
        })),
    )
    .await;
    assert_eq!(temp_prod_resp.status(), StatusCode::CREATED);
    let cheese_prod = body_json(temp_prod_resp).await;
    let cheese_prod_id = cheese_prod["id"].as_i64().unwrap();
    let cheese_var_id = cheese_prod["variants"][0]["id"].as_i64().unwrap();

    // Add 5 kg stock to Cheese via Owner Inventory
    let owner_adj_cheese = api_call(
        &state,
        "POST",
        "/api/v1/owner/inventory/adjust",
        &owner_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "variant_id": cheese_var_id,
            "mode": "set",
            "amount": "5",
            "unit_cost": "140.00",
            "min_stock_level": "1",
            "notes": "Stage15 initial cheese stock"
        })),
    )
    .await;
    assert_eq!(owner_adj_cheese.status(), StatusCode::OK);

    // Owner transfers 1.5 kg cheese to Branch 2
    let transfer_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/inventory/transfer",
        &owner_token,
        Some(json!({
            "from_branch_id": seed.main_branch_id,
            "to_branch_id": b2_id,
            "variant_id": cheese_var_id,
            "amount": "1.5",
            "notes": "تحويل فرع 2"
        })),
    )
    .await;
    assert_eq!(transfer_resp.status(), StatusCode::OK);
    let tr_json = body_json(transfer_resp).await;
    assert_eq!(tr_json["from"]["quantity"], 3.5);
    assert_eq!(tr_json["to"]["quantity"], 1.5);

    // 3. Raw materials + Variant Recipe unit conversion + Shared Product Stock across cup sizes
    let milk_mat_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/materials",
        &mgr_token,
        Some(json!({
            "name": "حليب طازج Stage15",
            "unit": "l",
            "cost_per_unit": "35.00",
            "min_stock_level": "2",
            "initial_quantity": "10",
            "is_active": true
        })),
    )
    .await;
    assert_eq!(milk_mat_resp.status(), StatusCode::CREATED);
    let milk_mat_id = body_json(milk_mat_resp).await["material_id"]
        .as_i64()
        .unwrap();

    let coffee_prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "قهوة فرنسية مطحونة Stage15",
            "category_id": mgr_cat_id,
            "price": "30.00",
            "use_variants": true,
            "availability": true,
            "requires_barista": true,
            "stock_unit": "kg",
            "track_inventory": true,
            "sell_by_weight": false,
            "shared_product_stock": true,
            "branch_ids": [seed.main_branch_id],
            "variants": [
                {
                    "size": "صغير",
                    "price": "30.00",
                    "stock_deduction_qty": "15",
                    "stock_deduction_unit": "g"
                },
                {
                    "size": "كبير",
                    "price": "45.00",
                    "stock_deduction_qty": "25",
                    "stock_deduction_unit": "g"
                }
            ]
        })),
    )
    .await;
    assert_eq!(coffee_prod_resp.status(), StatusCode::CREATED);
    let coffee_prod = body_json(coffee_prod_resp).await;
    let coffee_prod_id = coffee_prod["id"].as_i64().unwrap();
    let small_var_id = coffee_prod["variants"][0]["id"].as_i64().unwrap();
    let large_var_id = coffee_prod["variants"][1]["id"].as_i64().unwrap();

    let latte_prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "لاتيه حليب طازج Stage15",
            "category_id": mgr_cat_id,
            "price": "40.00",
            "use_variants": true,
            "availability": true,
            "requires_barista": true,
            "stock_unit": "cup",
            "track_inventory": true,
            "sell_by_weight": false,
            "shared_product_stock": false,
            "branch_ids": [seed.main_branch_id],
            "variants": [
                {
                    "size": "صغير",
                    "price": "40.00",
                    "recipes": [{ "material_id": milk_mat_id, "quantity_required": "150", "unit": "ml" }]
                },
                {
                    "size": "كبير",
                    "price": "55.00",
                    "recipes": [{ "material_id": milk_mat_id, "quantity_required": "250", "unit": "ml" }]
                }
            ]
        })),
    )
    .await;
    assert_eq!(latte_prod_resp.status(), StatusCode::CREATED);
    let latte_prod = body_json(latte_prod_resp).await;
    let latte_prod_id = latte_prod["id"].as_i64().unwrap();
    let latte_small_var_id = latte_prod["variants"][0]["id"].as_i64().unwrap();
    let latte_large_var_id = latte_prod["variants"][1]["id"].as_i64().unwrap();

    // Shared stock lives on first variant in kg: set 1.000 kg coffee beans
    let set_beans = api_call(
        &state,
        "POST",
        "/api/v1/manager/inventory/adjust",
        &mgr_token,
        Some(json!({
            "variant_id": small_var_id,
            "mode": "set",
            "amount": "1",
            "notes": "1 kg coffee beans shared"
        })),
    )
    .await;
    assert_eq!(set_beans.status(), StatusCode::OK);

    // 4. Cashier open-shift sales guard: close any open shift on stage15_cashier first
    let active_res = api_call(
        &state,
        "GET",
        "/api/v1/pos/shifts/active",
        &cashier_token,
        None,
    )
    .await;
    if let Some(sid) = body_json(active_res).await["active_shift"]["id"].as_i64() {
        let _ = api_call(
            &state,
            "POST",
            &format!("/api/v1/pos/shifts/{sid}/close"),
            &cashier_token,
            Some(json!({ "closing_cash": "0" })),
        )
        .await;
    }

    // With require_open_shift_for_sales = true (default), checkout without shift -> 409 Conflict
    let blocked_checkout = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "payment_method": "cash",
            "items": [{ "product_id": cheese_prod_id, "variant_id": cheese_var_id, "quantity": 0.25 }]
        })),
    )
    .await;
    assert_eq!(blocked_checkout.status(), StatusCode::CONFLICT);

    // Open Shift #1
    let shift1_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        &cashier_token,
        Some(json!({ "opening_cash": "100.00" })),
    )
    .await;
    assert_eq!(shift1_resp.status(), StatusCode::CREATED);
    let shift1_id = body_json(shift1_resp).await["id"].as_i64().unwrap();

    // Sell 1 Small cup + 1 Large cup Coffee (15g + 25g beans shared kg),
    // 1 Small cup + 1 Large cup Latte (150ml + 250ml milk from 10L raw material), and 0.25 kg Cheese.
    // Also send amount_paid = 300.00 to verify paid & change persistence + receipt rendering
    let sale1_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "payment_method": "cash",
            "amount_paid": "300.00",
            "items": [
                { "product_id": coffee_prod_id, "variant_id": small_var_id, "quantity": 1 },
                { "product_id": coffee_prod_id, "variant_id": large_var_id, "quantity": 1 },
                { "product_id": latte_prod_id, "variant_id": latte_small_var_id, "quantity": 1 },
                { "product_id": latte_prod_id, "variant_id": latte_large_var_id, "quantity": 1 },
                { "product_id": cheese_prod_id, "variant_id": cheese_var_id, "quantity": 0.25 }
            ]
        })),
    )
    .await;
    assert_eq!(sale1_resp.status(), StatusCode::CREATED);
    let sale1 = body_json(sale1_resp).await;
    let inv1_id = sale1["id"].as_i64().unwrap();
    let actual_paid: Decimal = sale1["amount_paid"].as_str().unwrap().parse().unwrap();
    assert_eq!(actual_paid, Decimal::from(300));
    let final_amt: Decimal = sale1["final_amount"].as_str().unwrap().parse().unwrap();
    let expected_change = (Decimal::from(300) - final_amt)
        .max(Decimal::ZERO)
        .round_dp(2);
    let actual_change: Decimal = sale1["change_amount"].as_str().unwrap().parse().unwrap();
    assert_eq!(actual_change, expected_change);

    // Verify converted stock deductions in PostgreSQL
    let beans_left: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(small_var_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(beans_left, "0.960".parse::<Decimal>().unwrap());

    let cheese_left: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(cheese_var_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cheese_left, "3.250".parse::<Decimal>().unwrap());

    let milk_left: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM branch_material_stock WHERE branch_id = $1 AND material_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(milk_mat_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(milk_left, "9.600".parse::<Decimal>().unwrap());

    // 5. Receipt HTML paid & change toggles (on -> visible, off -> hidden independently)
    let html_both_on = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/receipt/{inv1_id}/html"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(html_both_on.status(), StatusCode::OK);
    let html_str1 = body_json(html_both_on).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(html_str1.contains("المدفوع من العميل"));
    assert!(html_str1.contains("الباقي للعميل"));

    // Turn off show_change_amount while keeping show_amount_paid true
    let mut cur_prn_cfg = body_json(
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
    cur_prn_cfg["template"]["receipt_columns"]["show_amount_paid"] = json!(true);
    cur_prn_cfg["template"]["receipt_columns"]["show_change_amount"] = json!(false);
    let save_prn = api_call(
        &state,
        "POST",
        "/api/v1/printers/settings",
        &cashier_token,
        Some(cur_prn_cfg.clone()),
    )
    .await;
    assert_eq!(save_prn.status(), StatusCode::OK);

    let html_paid_only = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/receipt/{inv1_id}/html"),
        &cashier_token,
        None,
    )
    .await;
    let html_str2 = body_json(html_paid_only).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(html_str2.contains("المدفوع من العميل"));
    assert!(!html_str2.contains("الباقي للعميل"));

    // Restore printer template defaults
    cur_prn_cfg["template"]["receipt_columns"]["show_change_amount"] = json!(true);
    let _ = api_call(
        &state,
        "POST",
        "/api/v1/printers/settings",
        &cashier_token,
        Some(cur_prn_cfg),
    )
    .await;

    // 6. Close Shift #1, open Shift #2 -> reset_order_counter_on_shift resets daily_order_number to #1!
    let close1 = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/shifts/{shift1_id}/close"),
        &cashier_token,
        Some(json!({ "closing_cash": "100.00" })),
    )
    .await;
    assert_eq!(close1.status(), StatusCode::OK);

    let shift2_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        &cashier_token,
        Some(json!({ "opening_cash": "50.00" })),
    )
    .await;
    assert_eq!(shift2_resp.status(), StatusCode::CREATED);
    let shift2_id = body_json(shift2_resp).await["id"].as_i64().unwrap();

    let ord_after_reset = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "items": [{ "product_id": cheese_prod_id, "variant_id": cheese_var_id, "quantity": 0.25 }]
        })),
    )
    .await;
    assert_eq!(ord_after_reset.status(), StatusCode::CREATED);
    assert_eq!(body_json(ord_after_reset).await["daily_order_number"], 1);

    // 7. Branch Manager configures branch settings: allow negative stock + disable require_open_shift_for_sales
    let cur_br_cfg =
        body_json(api_call(&state, "GET", "/api/v1/manager/settings", &mgr_token, None).await)
            .await;
    let mut new_br_cfg = cur_br_cfg.clone();
    new_br_cfg["allow_negative_stock"] = json!(true);
    new_br_cfg["require_open_shift_for_sales"] = json!(false);
    let save_br_cfg = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(new_br_cfg),
    )
    .await;
    assert_eq!(save_br_cfg.status(), StatusCode::OK);
    assert_eq!(body_json(save_br_cfg).await["has_overrides"], true);

    // Close Shift #2, verify Cashier can now sell without an open shift AND can sell into negative stock
    let _ = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/shifts/{shift2_id}/close"),
        &cashier_token,
        Some(json!({ "closing_cash": "50.00" })),
    )
    .await;

    let neg_sale = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "order_type": "takeaway",
            "payment_method": "cash",
            "items": [{ "product_id": cheese_prod_id, "variant_id": cheese_var_id, "quantity": 10 }]
        })),
    )
    .await;
    assert_eq!(neg_sale.status(), StatusCode::CREATED);
    let cheese_neg: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(cheese_var_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(cheese_neg < Decimal::ZERO);

    // 8. Reset branch settings & verify cleanup / deletion of branch products & materials & category
    let reset_br = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &mgr_token,
        Some(json!({})),
    )
    .await;
    assert_eq!(reset_br.status(), StatusCode::OK);
    assert_eq!(body_json(reset_br).await["has_overrides"], false);

    let del_prod = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/products/{cheese_prod_id}/delete"),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(del_prod.status(), StatusCode::OK);

    // Linked material cannot be deleted while variant recipes still reference it
    let del_linked_mat = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/materials/{milk_mat_id}/delete"),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(del_linked_mat.status(), StatusCode::CONFLICT);

    // Fresh unlinked branch material can be deleted cleanly
    let unlinked_mat_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/materials",
        &mgr_token,
        Some(json!({
            "name": "مادة خام مؤقتة Stage15",
            "unit": "g",
            "cost_per_unit": "10",
            "min_stock_level": "1",
            "initial_quantity": "5",
            "is_active": true
        })),
    )
    .await;
    assert_eq!(unlinked_mat_resp.status(), StatusCode::CREATED);
    let unlinked_mat_id = body_json(unlinked_mat_resp).await["material_id"]
        .as_i64()
        .unwrap();
    let del_unlinked_mat = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/materials/{unlinked_mat_id}/delete"),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(del_unlinked_mat.status(), StatusCode::OK);

    // Category containing active sold product (coffee_prod) cannot be deleted
    let del_busy_cat = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/categories/{mgr_cat_id}/delete"),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(del_busy_cat.status(), StatusCode::CONFLICT);

    // Fresh branch-local category + product with no orders can be deleted cleanly in sequence
    let temp_cat_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/categories",
        &mgr_token,
        Some(json!({ "name": "فئة مؤقتة للحذف Stage15", "availability": true })),
    )
    .await;
    assert_eq!(temp_cat_resp.status(), StatusCode::CREATED);
    let temp_cat_id = body_json(temp_cat_resp).await["id"].as_i64().unwrap();

    let temp_item_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/products",
        &mgr_token,
        Some(json!({
            "name": "صنف مؤقت للحذف Stage15",
            "category_id": temp_cat_id,
            "price": "15.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": false,
            "stock_unit": "piece",
            "track_inventory": false
        })),
    )
    .await;
    assert_eq!(temp_item_resp.status(), StatusCode::CREATED);
    let temp_item_id = body_json(temp_item_resp).await["id"].as_i64().unwrap();

    let del_temp_item = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/products/{temp_item_id}/delete"),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(del_temp_item.status(), StatusCode::OK);

    let del_temp_cat = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/categories/{temp_cat_id}/delete"),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(del_temp_cat.status(), StatusCode::OK);
}
