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
async fn stage5_branch_manager_overview_inventory_availability_and_staff() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 5 branch manager integration test");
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

    let manager_hash = hash_password("managerPass#5").unwrap();
    let manager_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage5_manager', $1, 'branch_manager', $2, 'Stage5 Manager', 's5_mgr@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id
         RETURNING id",
    )
    .bind(&manager_hash)
    .bind(seed.main_branch_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let cashier_hash = hash_password("cashierPass#5").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage5_cashier', $1, 'cashier', $2, 'Stage5 Cashier', 's5_cashier@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&cashier_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username = 'stage5_new_waiter' AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.22",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let manager_token = login_as(&state, "stage5_manager", "managerPass#5", "10.0.5.1").await;
    let cashier_token = login_as(&state, "stage5_cashier", "cashierPass#5", "10.0.5.2").await;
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
    let mut rx = state.realtime.subscribe(seed.main_branch_id).await;

    // 1. RBAC & branch isolation checks
    let cashier_forbidden = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/manager/overview")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cashier_forbidden.status(), StatusCode::FORBIDDEN);

    let cross_branch_forbidden = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/manager/overview?branch_id={}",
                    seed.main_branch_id + 999
                ))
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cross_branch_forbidden.status(), StatusCode::FORBIDDEN);

    // 2. Branch overview KPIs
    let overview_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/manager/overview")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(overview_resp.status(), StatusCode::OK);
    let overview = body_json(overview_resp).await;
    assert_eq!(overview["branch_id"].as_i64(), Some(seed.main_branch_id));
    assert!(overview["staff_count"].as_i64().unwrap() >= 2);

    // 3. Inventory list + add/remove/set + over-remove validation + history + WS event
    let inv_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/manager/inventory")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(inv_resp.status(), StatusCode::OK);
    let inv_list = body_json(inv_resp).await;
    let first_inv = &inv_list.as_array().unwrap()[0];
    let target_variant_id = first_inv["variant_id"].as_i64().unwrap();
    let initial_qty = first_inv["quantity"].as_i64().unwrap();

    let add_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/manager/inventory/adjust")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(
                    json!({
                        "variant_id": target_variant_id,
                        "mode": "add",
                        "amount": 10,
                        "notes": "توريد مرحلة 5"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(add_resp.status(), StatusCode::OK);
    let added_item = body_json(add_resp).await;
    assert_eq!(added_item["quantity"].as_i64(), Some(initial_qty + 10));

    let inv_ev = rx.recv().await.expect("inventory_updated event");
    assert_eq!(inv_ev.event, "inventory_updated");
    assert_eq!(inv_ev.entity_id, target_variant_id);

    let over_remove_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/manager/inventory/adjust")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(
                    json!({
                        "variant_id": target_variant_id,
                        "mode": "remove",
                        "amount": initial_qty + 100
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(over_remove_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let remove_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/manager/inventory/adjust")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(
                    json!({
                        "variant_id": target_variant_id,
                        "mode": "remove",
                        "amount": 4,
                        "notes": "تسوية جرد"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(remove_resp.status(), StatusCode::OK);
    assert_eq!(
        body_json(remove_resp).await["quantity"].as_i64(),
        Some(initial_qty + 6)
    );

    let set_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/manager/inventory/adjust")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(
                    json!({
                        "variant_id": target_variant_id,
                        "mode": "set",
                        "amount": initial_qty,
                        "notes": "إرجاع للرصيد الأصلي"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(set_resp.status(), StatusCode::OK);
    assert_eq!(
        body_json(set_resp).await["quantity"].as_i64(),
        Some(initial_qty)
    );

    let hist_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/manager/inventory/history?limit=10")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(hist_resp.status(), StatusCode::OK);
    let history = body_json(hist_resp).await;
    let hist_arr = history.as_array().unwrap();
    assert!(hist_arr.iter().any(|h| {
        h["product_variant_id"].as_i64() == Some(target_variant_id)
            && h["type"] == "add"
            && h["old_quantity"].as_i64() == Some(initial_qty)
            && h["new_quantity"].as_i64() == Some(initial_qty + 10)
    }));
    assert!(hist_arr.iter().any(|h| {
        h["product_variant_id"].as_i64() == Some(target_variant_id)
            && h["type"] == "remove"
            && h["change_amount"].as_i64() == Some(-4)
    }));

    // 4. Branch-level menu availability & POS catalog / order enforcement
    let avail_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/manager/availability")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(avail_resp.status(), StatusCode::OK);
    let avail = body_json(avail_resp).await;
    let test_cat_id = avail["categories"].as_array().unwrap()[0]["id"]
        .as_i64()
        .unwrap();
    let multi_prod = avail["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["variants"].as_array().unwrap().len() >= 2)
        .unwrap_or(&avail["products"].as_array().unwrap()[0]);
    let test_prod_id = multi_prod["id"].as_i64().unwrap();
    let test_var_id = multi_prod["variants"].as_array().unwrap()[0]["id"]
        .as_i64()
        .unwrap();

    // Toggle product OFF -> hidden from POS catalog & POS order returns 422
    let prod_off = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/manager/availability/products/{test_prod_id}"
                ))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(json!({ "is_available": false }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_off.status(), StatusCode::OK);

    let pos_cat_off = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/pos/catalog")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let cat_off_json = body_json(pos_cat_off).await;
    assert!(!cat_off_json["products"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"].as_i64() == Some(test_prod_id)));

    let order_blocked = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/orders")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(
                    json!({
                        "order_type": "takeaway",
                        "items": [{ "product_id": test_prod_id, "variant_id": test_var_id, "quantity": 1 }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(order_blocked.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Toggle product ON -> visible in POS catalog again
    let prod_on = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/manager/availability/products/{test_prod_id}"
                ))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(json!({ "is_available": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_on.status(), StatusCode::OK);

    // Toggle variant OFF -> reflected in POS catalog -> restore ON
    let var_off = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/manager/availability/variants/{test_var_id}"
                ))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(json!({ "is_available": false }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(var_off.status(), StatusCode::OK);

    let pos_cat_var_off = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/pos/catalog")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let cat_var_json = body_json(pos_cat_var_off).await;
    let found_prod = cat_var_json["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"].as_i64() == Some(test_prod_id))
        .unwrap();
    let found_var = found_prod["variants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"].as_i64() == Some(test_var_id))
        .unwrap();
    assert_eq!(found_var["is_available"], false);

    let var_on = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/manager/availability/variants/{test_var_id}"
                ))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(json!({ "is_available": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(var_on.status(), StatusCode::OK);

    // Toggle category OFF -> hidden from POS categories -> restore ON
    let cat_off = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/manager/availability/categories/{test_cat_id}"
                ))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(json!({ "is_available": false }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cat_off.status(), StatusCode::OK);

    let pos_cat_hidden = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/pos/catalog")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(!body_json(pos_cat_hidden).await["categories"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["id"].as_i64() == Some(test_cat_id)));

    let cat_on = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/manager/availability/categories/{test_cat_id}"
                ))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(json!({ "is_available": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cat_on.status(), StatusCode::OK);

    // 5. Branch staff management + session revocation
    let bad_role = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/manager/staff")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(
                    json!({
                        "username": "stage5_illegal_owner",
                        "password": "password123",
                        "name": "Bad Owner",
                        "role": "owner"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_role.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let staff_create = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/manager/staff")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(
                    json!({
                        "username": "stage5_new_waiter",
                        "password": "waiterInit#5",
                        "name": "نادل تجريبي",
                        "email": "s5_new@example.com",
                        "phone": "01055555555",
                        "role": "waiter"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(staff_create.status(), StatusCode::CREATED);
    let new_staff_id = body_json(staff_create).await["id"].as_i64().unwrap();

    let dup_staff = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/manager/staff")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(
                    json!({
                        "username": "stage5_new_waiter",
                        "password": "waiterInit#5",
                        "name": "نادل مكرر",
                        "role": "waiter"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dup_staff.status(), StatusCode::CONFLICT);

    let old_staff_token = login_as(&state, "stage5_new_waiter", "waiterInit#5", "10.0.5.3").await;

    let staff_update = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/manager/staff/{new_staff_id}/update"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(
                    json!({
                        "name": "كاشير محدث",
                        "email": "s5_updated@example.com",
                        "phone": "01099999999",
                        "role": "cashier"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(staff_update.status(), StatusCode::OK);
    assert_eq!(body_json(staff_update).await["role"], "cashier");

    let reset_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/manager/staff/{new_staff_id}/reset-password"
                ))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::from(
                    json!({ "new_password": "newPass#555" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reset_resp.status(), StatusCode::OK);

    let old_me = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(AUTHORIZATION, format!("Bearer {old_staff_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(old_me.status(), StatusCode::UNAUTHORIZED);

    let new_staff_token = login_as(&state, "stage5_new_waiter", "newPass#555", "10.0.5.4").await;

    let self_del = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/manager/staff/{manager_id}/delete"))
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(self_del.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let del_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/manager/staff/{new_staff_id}/delete"))
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_resp.status(), StatusCode::OK);

    let deleted_me = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(AUTHORIZATION, format!("Bearer {new_staff_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(deleted_me.status(), StatusCode::UNAUTHORIZED);

    let staff_list = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/manager/staff")
                .header(AUTHORIZATION, format!("Bearer {manager_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(staff_list.status(), StatusCode::OK);
    assert!(!body_json(staff_list)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["id"].as_i64() == Some(new_staff_id)));
}
