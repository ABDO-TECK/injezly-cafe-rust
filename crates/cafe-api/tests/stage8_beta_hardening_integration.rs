use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Method, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_domain::{calculate_invoice_totals, ServiceChargeType};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use std::str::FromStr;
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
async fn stage8_beta_cors_concurrency_precision_isolation_and_revocation() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 8 Beta hardening integration test");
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
    sqlx::query("DELETE FROM branch_settings WHERE setting_key = 'barista_workflow_mode'")
        .execute(&pool)
        .await
        .expect("clear branch workflow override for stage8");
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value)
         VALUES ('barista_workflow_mode', 'screen_and_ticket')
         ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
    )
    .execute(&pool)
    .await
    .expect("enable KDS screen mode for stage8");

    let branch2_id: i64 =
        match sqlx::query_scalar::<_, i64>("SELECT id FROM branches WHERE name = $1 LIMIT 1")
            .bind("Stage8 Branch 2")
            .fetch_optional(&pool)
            .await
            .unwrap()
        {
            Some(id) => id,
            None => sqlx::query_scalar::<_, i64>(
                "INSERT INTO branches (name, address) VALUES ($1, $2) RETURNING id",
            )
            .bind("Stage8 Branch 2")
            .bind("Giza")
            .fetch_one(&pool)
            .await
            .unwrap(),
        };

    let cashier_hash = hash_password("cashierPass#8").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage8_cashier', $1, 'cashier', $2, 'Stage8 Cashier', 's8_cash@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&cashier_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let b2_mgr_hash = hash_password("managerPass#8").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage8_b2_mgr', $1, 'branch_manager', $2, 'Stage8 B2 Mgr', 's8_b2@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&b2_mgr_hash)
    .bind(branch2_id)
    .execute(&pool)
    .await
    .unwrap();

    let temp_staff_hash = hash_password("staffPass#8").unwrap();
    let temp_staff_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage8_revoke_user', $1, 'cashier', $2, 'Stage8 Revoke', 's8_rev@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id
         RETURNING id",
    )
    .bind(&temp_staff_hash)
    .bind(seed.main_branch_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.28",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    // 1. Tauri v2 WebView2 CORS + preflight verification (credentials + origin mirror)
    let cors_get = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .header("origin", "http://tauri.localhost")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cors_get.status(), StatusCode::OK);
    assert_eq!(
        cors_get
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        "http://tauri.localhost"
    );
    assert_eq!(
        cors_get
            .headers()
            .get("access-control-allow-credentials")
            .unwrap(),
        "true"
    );

    let cors_preflight = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/api/v1/auth/login")
                .header("origin", "http://tauri.localhost")
                .header("access-control-request-method", "POST")
                .header(
                    "access-control-request-headers",
                    "authorization, content-type",
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cors_preflight.status(), StatusCode::OK);
    assert_eq!(
        cors_preflight
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        "http://tauri.localhost"
    );
    assert_eq!(
        cors_preflight
            .headers()
            .get("access-control-allow-credentials")
            .unwrap(),
        "true"
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.0.8.1").await;
    let cashier_token = login_as(&state, "stage8_cashier", "cashierPass#8", "10.0.8.2").await;
    let _ = build_router(state.clone(), None)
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
    let b2_mgr_token = login_as(&state, "stage8_b2_mgr", "managerPass#8", "10.0.8.3").await;
    let revoke_token = login_as(&state, "stage8_revoke_user", "staffPass#8", "10.0.8.4").await;

    // Fetch a variant in main branch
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
    let prod = catalog["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["variants"]
                .as_array()
                .map(|v| !v.is_empty())
                .unwrap_or(false)
        })
        .unwrap();
    let product_id = prod["id"].as_i64().unwrap();
    let variant_id = prod["variants"][0]["id"].as_i64().unwrap();
    let unit_price = Decimal::from_str(prod["variants"][0]["price"].as_str().unwrap()).unwrap();

    sqlx::query(
        "UPDATE inventory SET quantity = 25
         WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(variant_id)
    .execute(&pool)
    .await
    .unwrap();

    // 2. Concurrent double-payment idempotency check
    let create_ord_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/orders")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "order_type": "takeaway",
                        "items": [{
                            "product_id": product_id,
                            "variant_id": variant_id,
                            "quantity": 1
                        }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_ord_resp.status(), StatusCode::CREATED);
    let order_json = body_json(create_ord_resp).await;
    let order_id = order_json["id"].as_i64().unwrap();

    let pay_uri = format!("/api/v1/pos/orders/{order_id}/pay");
    let pay_body = json!({ "payment_method": "cash" }).to_string();
    let req1 = Request::builder()
        .method("POST")
        .uri(&pay_uri)
        .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(pay_body.clone()))
        .unwrap();
    let req2 = Request::builder()
        .method("POST")
        .uri(&pay_uri)
        .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(pay_body))
        .unwrap();

    let app1 = build_router(state.clone(), None);
    let app2 = build_router(state.clone(), None);
    let (r1, r2) = tokio::join!(app1.oneshot(req1), app2.oneshot(req2));
    let mut statuses = vec![r1.unwrap().status(), r2.unwrap().status()];
    statuses.sort_by_key(|s| s.as_u16());
    assert_eq!(statuses, vec![StatusCode::OK, StatusCode::CONFLICT]);

    let inv_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM invoices WHERE order_id = $1 AND deleted_at IS NULL",
    )
    .bind(order_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(inv_count, 1);

    // 3. Concurrent inventory oversell prevention (stock=3, two concurrent qty=2 checkouts)
    sqlx::query(
        "UPDATE inventory SET quantity = 3
         WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(variant_id)
    .execute(&pool)
    .await
    .unwrap();

    let co_body = json!({
        "order_type": "takeaway",
        "payment_method": "cash",
        "items": [{
            "product_id": product_id,
            "variant_id": variant_id,
            "quantity": 2
        }]
    })
    .to_string();
    let co1 = Request::builder()
        .method("POST")
        .uri("/api/v1/pos/checkout")
        .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(co_body.clone()))
        .unwrap();
    let co2 = Request::builder()
        .method("POST")
        .uri("/api/v1/pos/checkout")
        .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(co_body))
        .unwrap();

    let (cr1, cr2) = tokio::join!(
        build_router(state.clone(), None).oneshot(co1),
        build_router(state.clone(), None).oneshot(co2)
    );
    let mut co_statuses = vec![cr1.unwrap().status(), cr2.unwrap().status()];
    co_statuses.sort_by_key(|s| s.as_u16());
    assert_eq!(
        co_statuses,
        vec![StatusCode::CREATED, StatusCode::UNPROCESSABLE_ENTITY]
    );

    let remaining_qty: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(variant_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining_qty, Decimal::from(1));

    // 4. Exact base-10 decimal precision verification with tax=14.50% and service=12.25%
    sqlx::query(
        "UPDATE inventory SET quantity = 30
         WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(variant_id)
    .execute(&pool)
    .await
    .unwrap();

    let prev_tax: String = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'tax_rate'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let prev_svc: String = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'service_fee_rate'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    sqlx::query(
        "UPDATE system_settings SET setting_value = '14.50' WHERE setting_key = 'tax_rate'",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE system_settings SET setting_value = '12.25' WHERE setting_key = 'service_fee_rate'",
    )
    .execute(&pool)
    .await
    .unwrap();

    let discount = Decimal::from_str("3.33").unwrap();
    let qty = Decimal::from(3);
    let expected = calculate_invoice_totals(
        unit_price * qty,
        discount,
        Decimal::from_str("14.50").unwrap(),
        ServiceChargeType::Percentage,
        Decimal::from_str("12.25").unwrap(),
    )
    .unwrap();

    let dec_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/checkout")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "order_type": "takeaway",
                        "payment_method": "credit_card",
                        "discount": "3.33",
                        "discount_reason": "Beta precision test",
                        "items": [{
                            "product_id": product_id,
                            "variant_id": variant_id,
                            "quantity": 3
                        }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dec_resp.status(), StatusCode::CREATED);
    let dec_inv = body_json(dec_resp).await;
    assert_eq!(
        Decimal::from_str(dec_inv["amount"].as_str().unwrap()).unwrap(),
        expected.subtotal
    );
    assert_eq!(
        Decimal::from_str(dec_inv["tax_amount"].as_str().unwrap()).unwrap(),
        expected.tax_amount
    );
    assert_eq!(
        Decimal::from_str(dec_inv["service_charge"].as_str().unwrap()).unwrap(),
        expected.service_charge_amount
    );
    assert_eq!(
        Decimal::from_str(dec_inv["final_amount"].as_str().unwrap()).unwrap(),
        expected.final_amount
    );

    // Restore default tax/service rates immediately
    sqlx::query("UPDATE system_settings SET setting_value = $1 WHERE setting_key = 'tax_rate'")
        .bind(&prev_tax)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE system_settings SET setting_value = $1 WHERE setting_key = 'service_fee_rate'",
    )
    .bind(&prev_svc)
    .execute(&pool)
    .await
    .unwrap();

    // 5. Cross-branch isolation sweep for Branch 2 manager trying Branch 1 & Owner endpoints
    for uri in [
        format!("/api/v1/pos/catalog?branch_id={}", seed.main_branch_id),
        format!("/api/v1/kds/queue?branch_id={}", seed.main_branch_id),
        format!("/api/v1/floor/tables?branch_id={}", seed.main_branch_id),
        format!("/api/v1/manager/overview?branch_id={}", seed.main_branch_id),
        format!("/api/v1/printers?branch_id={}", seed.main_branch_id),
        "/api/v1/owner/overview".to_string(),
    ] {
        let forbidden = build_router(state.clone(), None)
            .oneshot(
                Request::builder()
                    .uri(&uri)
                    .header(AUTHORIZATION, format!("Bearer {b2_mgr_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            forbidden.status(),
            StatusCode::FORBIDDEN,
            "expected 403 for {uri}"
        );
    }

    // 6. Session revocation on password reset
    let me_before = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(AUTHORIZATION, format!("Bearer {revoke_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_before.status(), StatusCode::OK);

    let reset_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/owner/users/{temp_staff_id}/reset-password"
                ))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "new_password": "newRevokePass#8" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reset_resp.status(), StatusCode::OK);

    let me_after = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(AUTHORIZATION, format!("Bearer {revoke_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_after.status(), StatusCode::UNAUTHORIZED);
}
