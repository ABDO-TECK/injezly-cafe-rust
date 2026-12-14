use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use chrono::Utc;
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
async fn stage18_shared_materials_and_clock_tolerance() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 18 integration test");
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

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.22",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.0.18.1").await;

    // 1. Clock tolerance & non-decreasing last_valid_time
    let future_120 = Utc::now().timestamp() + 120;
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value, setting_description)
         VALUES ('last_valid_time', $1, 'آخر وقت صالح للنظام')
         ON CONFLICT (setting_key)
         DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_at = NOW()",
    )
    .bind(future_120.to_string())
    .execute(&pool)
    .await
    .unwrap();

    let me_ok = api_call(&state, "GET", "/api/v1/auth/me", &owner_token, None).await;
    assert_eq!(me_ok.status(), StatusCode::OK);

    let stored_after: String = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'last_valid_time' LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let stored_val: i64 = stored_after.trim().parse().unwrap();
    assert!(
        stored_val >= future_120,
        "last_valid_time must never decrease: stored={stored_val}, expected>={future_120}"
    );

    // 16 concurrent /auth/me calls after setting slight forward drift must all succeed (no false tamper race)
    let mut handles = Vec::with_capacity(16);
    for _ in 0..16 {
        let st = state.clone();
        let tok = owner_token.clone();
        handles.push(tokio::spawn(async move {
            api_call(&st, "GET", "/api/v1/auth/me", &tok, None)
                .await
                .status()
        }));
    }
    for h in handles {
        assert_eq!(h.await.unwrap(), StatusCode::OK);
    }

    // Drift beyond CLOCK_ROLLBACK_TOLERANCE_SECS (300s) triggers clock_tampered (400)
    let future_3600 = Utc::now().timestamp() + 3600;
    sqlx::query(
        "UPDATE system_settings SET setting_value = $1 WHERE setting_key = 'last_valid_time'",
    )
        .bind(future_3600.to_string())
        .execute(&pool)
        .await
        .unwrap();

    let me_tampered = api_call(&state, "GET", "/api/v1/auth/me", &owner_token, None).await;
    assert_eq!(me_tampered.status(), StatusCode::BAD_REQUEST);
    let tampered_body = body_json(me_tampered).await;
    assert_eq!(tampered_body["error"], "clock_tampered");

    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .unwrap();

    // 2. Bulk link a shared raw material (100 paper cups) to multiple direct-stock products
    let create_mat_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/materials",
        &owner_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "name": "كوب ورقي Stage18",
            "unit": "piece",
            "cost_per_unit": "1.50",
            "min_stock_level": "10",
            "initial_quantity": "0",
            "is_active": true
        })),
    )
    .await;
    assert_eq!(create_mat_resp.status(), StatusCode::CREATED);
    let cup_mat_id = body_json(create_mat_resp).await["material_id"]
        .as_i64()
        .unwrap();

    let adj_mat_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/materials/adjust",
        &owner_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "material_id": cup_mat_id,
            "mode": "set",
            "amount": "100"
        })),
    )
    .await;
    assert_eq!(adj_mat_resp.status(), StatusCode::OK);

    let prod_a_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "لاتيه Stage18",
            "price": "45.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "stock_unit": "piece",
            "track_inventory": true,
            "sell_by_weight": false,
            "shared_product_stock": false,
            "branch_ids": [seed.main_branch_id],
            "variants": [{
                "size": "قياسي",
                "price": "45.00",
                "stock_deduction_qty": "1",
                "stock_deduction_unit": "piece"
            }]
        })),
    )
    .await;
    assert_eq!(prod_a_resp.status(), StatusCode::CREATED);
    let var_a_id = body_json(prod_a_resp).await["variants"][0]["id"]
        .as_i64()
        .unwrap();

    let prod_b_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "كابتشينو Stage18",
            "price": "42.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "stock_unit": "piece",
            "track_inventory": true,
            "sell_by_weight": false,
            "shared_product_stock": false,
            "branch_ids": [seed.main_branch_id],
            "variants": [{
                "size": "قياسي",
                "price": "42.00",
                "stock_deduction_qty": "1",
                "stock_deduction_unit": "piece"
            }]
        })),
    )
    .await;
    assert_eq!(prod_b_resp.status(), StatusCode::CREATED);
    let var_b_id = body_json(prod_b_resp).await["variants"][0]["id"]
        .as_i64()
        .unwrap();

    let link_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/materials/{cup_mat_id}/link-variants"),
        &owner_token,
        Some(json!({
            "variant_ids": [var_a_id, var_b_id],
            "quantity_required": "1",
            "unit": "piece",
            "mode": "link"
        })),
    )
    .await;
    assert_eq!(link_resp.status(), StatusCode::OK);
    let link_json = body_json(link_resp).await;
    assert_eq!(link_json["affected_variants"], 2);
    assert_eq!(link_json["converted_from_direct"], 2);

    let inv_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/owner/inventory?branch_id={}", seed.main_branch_id),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(inv_resp.status(), StatusCode::OK);
    let inv_rows = body_json(inv_resp).await;
    let inv_arr = inv_rows.as_array().unwrap();
    for target_vid in [var_a_id, var_b_id] {
        let row = inv_arr
            .iter()
            .find(|r| r["variant_id"].as_i64() == Some(target_vid))
            .expect("linked variant present in owner inventory");
        assert_eq!(row["has_recipe"], true);
        assert_eq!(row["available_servings"].as_f64(), Some(100.0));
    }

    // Zero quantity_required must fail with 422 Unprocessable Entity
    let bad_qty_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/materials/{cup_mat_id}/link-variants"),
        &owner_token,
        Some(json!({
            "variant_ids": [var_a_id],
            "quantity_required": "0",
            "unit": "piece",
            "mode": "link"
        })),
    )
    .await;
    assert_eq!(bad_qty_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Unlink var_b -> reverts to direct stock
    let unlink_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/materials/{cup_mat_id}/link-variants"),
        &owner_token,
        Some(json!({
            "variant_ids": [var_b_id],
            "mode": "unlink"
        })),
    )
    .await;
    assert_eq!(unlink_resp.status(), StatusCode::OK);
    let unlink_json = body_json(unlink_resp).await;
    assert_eq!(unlink_json["affected_variants"], 1);
    assert_eq!(unlink_json["reverted_to_direct"], 1);

    // Cross-branch scope enforcement: manager of branch 2 cannot link a material scoped to main_branch_id
    let branch2_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/branches",
        &owner_token,
        Some(json!({
            "name": "فرع Stage18 الثاني",
            "address": "الجيزة"
        })),
    )
    .await;
    assert_eq!(branch2_resp.status(), StatusCode::CREATED);
    let branch2_id = body_json(branch2_resp).await["id"].as_i64().unwrap();

    let mgr2_hash = hash_password("mgrPass#18").unwrap();
    sqlx::query(
        "INSERT INTO users (username, email, password, name, role, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, role = EXCLUDED.role, branch_id = EXCLUDED.branch_id",
    )
    .bind("stage18_mgr2")
    .bind("s18_mgr2@example.com")
    .bind(&mgr2_hash)
    .bind("Stage18 Manager 2")
    .bind("branch_manager")
    .bind(branch2_id)
    .execute(&pool)
    .await
    .unwrap();

    let mgr2_token = login_as(&state, "stage18_mgr2", "mgrPass#18", "10.0.18.2").await;
    let forbidden_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/materials/{cup_mat_id}/link-variants"),
        &mgr2_token,
        Some(json!({
            "variant_ids": [var_a_id],
            "quantity_required": "1",
            "unit": "piece",
            "mode": "link"
        })),
    )
    .await;
    assert_eq!(forbidden_resp.status(), StatusCode::FORBIDDEN);
}
