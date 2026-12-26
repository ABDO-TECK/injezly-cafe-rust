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
    let data = body_json(resp).await;
    data["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn stage3_cashier_pos_catalog_orders_checkout_and_stock_integrity() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 3 POS integration test");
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

    let cashier_hash = hash_password("cashierPass#3").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('pos_cashier', $1, 'cashier', $2, 'POS Cashier', 'pos_cashier@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&cashier_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let waiter_hash = hash_password("waiterPass#3").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('pos_waiter', $1, 'waiter', $2, 'POS Waiter', 'pos_waiter@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&waiter_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.31",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let cashier_token = login_as(&state, "pos_cashier", "cashierPass#3", "10.0.3.1").await;
    let waiter_token = login_as(&state, "pos_waiter", "waiterPass#3", "10.0.3.2").await;

    let open_shift_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/shifts/open")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(json!({ "opening_cash": "0" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(matches!(
        open_shift_resp.status(),
        StatusCode::CREATED | StatusCode::CONFLICT
    ));

    // 1. Load branch POS catalog
    let cat_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/pos/catalog")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cat_resp.status(), StatusCode::OK);
    let catalog = body_json(cat_resp).await;
    let categories = catalog["categories"].as_array().unwrap();
    let products = catalog["products"].as_array().unwrap();
    let tables = catalog["tables"].as_array().unwrap();
    assert!(categories.len() >= 4);
    assert!(products.len() >= 8);
    assert!(tables.len() >= 6);

    let first_product = &products[0];
    let first_prod_id = first_product["id"].as_i64().unwrap();
    let first_variant = &first_product["variants"].as_array().unwrap()[0];
    let first_var_id = first_variant["id"].as_i64().unwrap();
    let unit_price: f64 = first_variant["price"].as_str().unwrap().parse().unwrap();
    let initial_stock = first_variant["stock_qty"].as_i64().unwrap();
    let table_id = tables[0]["id"].as_i64().unwrap();

    // Ensure variant has ample stock even if tests are rerun sequentially
    if initial_stock < 10 {
        sqlx::query(
            "UPDATE inventory SET quantity = 50 WHERE branch_id = $1 AND product_variant_id = $2",
        )
        .bind(seed.main_branch_id)
        .bind(first_var_id)
        .execute(&pool)
        .await
        .unwrap();
    }
    let stock_before: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(first_var_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // 2. Direct POS checkout deducts inventory and returns authoritative invoice receipt
    let checkout_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/checkout")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(
                    json!({
                        "order_type": "takeaway",
                        "payment_method": "cash",
                        "discount": "5.00",
                        "discount_reason": "VIP",
                        "items": [
                            { "product_id": first_prod_id, "variant_id": first_var_id, "quantity": 2 }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(checkout_resp.status(), StatusCode::CREATED);
    let receipt = body_json(checkout_resp).await;
    let expected_sub = unit_price * 2.0;
    let actual_sub: f64 = receipt["amount"].as_str().unwrap().parse().unwrap();
    assert!((actual_sub - expected_sub).abs() < 0.01);
    assert_eq!(receipt["discount"], "5.00");
    assert_eq!(receipt["items"].as_array().unwrap().len(), 1);

    let stock_after_checkout: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(first_var_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock_after_checkout, stock_before - Decimal::from(2));

    // 3. Create dine-in order -> table occupied -> pay existing order -> table available -> replay 409
    let create_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/orders")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(
                    json!({
                        "order_type": "dine_in",
                        "table_id": table_id,
                        "items": [
                            { "product_id": first_prod_id, "variant_id": first_var_id, "quantity": 1 }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_resp.status(), StatusCode::CREATED);
    let created_order = body_json(create_resp).await;
    let order_id = created_order["id"].as_i64().unwrap();
    assert_eq!(created_order["status"], "pending");

    let table_status_during: String = sqlx::query_scalar("SELECT status FROM tables WHERE id = $1")
        .bind(table_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(table_status_during, "occupied");

    let pay_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/pos/orders/{order_id}/pay"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(
                    json!({ "payment_method": "credit_card", "discount": "0.00" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pay_resp.status(), StatusCode::OK);
    let paid_receipt = body_json(pay_resp).await;
    let paid_invoice_id = paid_receipt["id"].as_i64().unwrap();

    let table_status_after: String = sqlx::query_scalar("SELECT status FROM tables WHERE id = $1")
        .bind(table_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(table_status_after, "available");

    // Paying same order twice must fail cleanly with 409 Conflict
    let double_pay = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/pos/orders/{order_id}/pay"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(json!({ "payment_method": "cash" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(double_pay.status(), StatusCode::CONFLICT);

    // 4. Create & cancel order restores stock
    let stock_before_cancel: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(first_var_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let order2_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/orders")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(
                    json!({
                        "order_type": "takeaway",
                        "items": [
                            { "product_id": first_prod_id, "variant_id": first_var_id, "quantity": 3 }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(order2_resp.status(), StatusCode::CREATED);
    let order2_id = body_json(order2_resp).await["id"].as_i64().unwrap();

    let cancel_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/pos/orders/{order2_id}/cancel"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(json!({ "reason": "طلب ملغى" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cancel_resp.status(), StatusCode::OK);
    assert_eq!(body_json(cancel_resp).await["status"], "cancelled");

    let stock_after_cancel: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(first_var_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock_after_cancel, stock_before_cancel);

    // 5. Cross-branch request -> 403, Waiter checkout -> 403, Excess qty -> 422
    let cross_branch = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/pos/catalog?branch_id={}",
                    seed.main_branch_id + 999
                ))
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cross_branch.status(), StatusCode::FORBIDDEN);

    let waiter_checkout = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/checkout")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(
                    json!({
                        "order_type": "takeaway",
                        "payment_method": "cash",
                        "items": [
                            { "product_id": first_prod_id, "variant_id": first_var_id, "quantity": 1 }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(waiter_checkout.status(), StatusCode::FORBIDDEN);

    let overstock = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/checkout")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(
                    json!({
                        "order_type": "takeaway",
                        "payment_method": "cash",
                        "items": [
                            { "product_id": first_prod_id, "variant_id": first_var_id, "quantity": 99999 }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(overstock.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 6. Invoice receipt & shift summary endpoints
    let inv_get = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/pos/invoices/{paid_invoice_id}"))
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(inv_get.status(), StatusCode::OK);

    let shift_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/pos/shift-summary")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(shift_resp.status(), StatusCode::OK);
    let shift = body_json(shift_resp).await;
    assert!(shift["completed_invoices"].as_i64().unwrap() >= 2);
}
