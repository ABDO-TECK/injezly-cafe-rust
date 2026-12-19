use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use chrono::{Duration, Utc};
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
        .header("x-forwarded-for", "192.168.1.30");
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

async fn api_call_raw(
    state: &AppState,
    method: &str,
    uri: &str,
    token: &str,
    bytes: Vec<u8>,
) -> axum::response::Response {
    build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .header(CONTENT_TYPE, "application/octet-stream")
                .header("x-forwarded-for", "192.168.1.30")
                .body(Body::from(bytes))
                .unwrap(),
        )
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
                .header("x-forwarded-for", "192.168.1.30")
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
async fn stage21_kds_layout_pos_unavailable_waiter_guards_and_full_backup_restore() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 21 integration test");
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
    let bid = seed.main_branch_id;

    let staff_hash = hash_password("passWord#21").unwrap();
    for (username, email, name, role) in [
        (
            "stage21_mgr",
            "s21_mgr@example.com",
            "Stage21 Manager",
            "branch_manager",
        ),
        (
            "stage21_cashier",
            "s21_cashier@example.com",
            "Stage21 Cashier",
            "cashier",
        ),
        (
            "stage21_waiter",
            "s21_waiter@example.com",
            "Stage21 Waiter",
            "waiter",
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
        .bind(username)
        .bind(email)
        .bind(&staff_hash)
        .bind(name)
        .bind(role)
        .bind(bid)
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
        "0.2.0-beta.25",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login(&state, "admin", "admin123").await;
    let mgr_token = login(&state, "stage21_mgr", "passWord#21").await;
    let cashier_token = login(&state, "stage21_cashier", "passWord#21").await;
    let waiter_token = login(&state, "stage21_waiter", "passWord#21").await;

    // 1. Owner & Branch Manager KDS layout and workflow inheritance
    let base_owner_settings =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    let original_cafe_name = base_owner_settings["cafe_name"]
        .as_str()
        .unwrap_or("Injezly Cafe")
        .to_string();

    let mut owner_update = base_owner_settings.clone();
    owner_update["barista_grid_columns"] = json!(4);
    owner_update["barista_card_density"] = json!("compact");
    owner_update["barista_max_rows"] = json!(2);
    owner_update["require_open_shift_for_sales"] = json!(false);
    let resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(owner_update),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let reset_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &mgr_token,
        Some(json!({ "branch_id": bid })),
    )
    .await;
    assert_eq!(reset_resp.status(), StatusCode::OK);

    let inherited_wf = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/ops/workflow-settings?branch_id={bid}"),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(inherited_wf["barista_grid_columns"], json!(4));
    assert_eq!(inherited_wf["barista_card_density"], json!("compact"));
    assert_eq!(inherited_wf["barista_max_rows"], json!(2));

    let mut mgr_settings = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/manager/settings?branch_id={bid}"),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    mgr_settings["branch_id"] = json!(bid);
    mgr_settings["barista_grid_columns"] = json!(3);
    mgr_settings["barista_card_density"] = json!("comfortable");
    mgr_settings["barista_max_rows"] = json!(1);
    mgr_settings["barista_workflow_mode"] = json!("screen_only");
    mgr_settings["require_open_shift_for_sales"] = json!(false);
    let resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(mgr_settings.clone()),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let overridden_wf = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/ops/workflow-settings?branch_id={bid}"),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(overridden_wf["barista_grid_columns"], json!(3));
    assert_eq!(overridden_wf["barista_card_density"], json!("comfortable"));
    assert_eq!(overridden_wf["barista_max_rows"], json!(1));
    assert_eq!(overridden_wf["barista_workflow_mode"], json!("screen_only"));

    // 2. Unavailable products visibility & order rejection in POS
    let catalog_before = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/pos/catalog?branch_id={bid}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await;
    let first_product = catalog_before["products"][0].clone();
    let prod_id = first_product["id"].as_i64().unwrap();
    let first_variant_id = first_product["variants"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|v| v["id"].as_i64());
    let table_id = catalog_before["tables"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|t| t["id"].as_i64())
        .unwrap();

    let disable_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/availability/products/{prod_id}"),
        &mgr_token,
        Some(json!({ "branch_id": bid, "is_available": false })),
    )
    .await;
    assert_eq!(disable_resp.status(), StatusCode::OK);

    // Hidden when show_unavailable_products_in_pos = false
    mgr_settings["show_unavailable_products_in_pos"] = json!(false);
    let resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(mgr_settings.clone()),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let cat_hidden = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/pos/catalog?branch_id={bid}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await;
    let found_hidden = cat_hidden["products"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"].as_i64() == Some(prod_id));
    assert!(
        !found_hidden,
        "disabled product should be hidden when flag is false"
    );

    // Shown with is_available = false when show_unavailable_products_in_pos = true
    mgr_settings["show_unavailable_products_in_pos"] = json!(true);
    let resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(mgr_settings.clone()),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let cat_shown = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/pos/catalog?branch_id={bid}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await;
    let shown_item = cat_shown["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"].as_i64() == Some(prod_id))
        .expect("disabled product should appear when flag is true");
    assert_eq!(shown_item["is_available"], json!(false));

    // Ordering the unavailable product must be rejected with 422
    let order_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "branch_id": bid,
            "order_type": "takeaway",
            "items": [{
                "product_id": prod_id,
                "variant_id": first_variant_id,
                "quantity": 1,
                "notes": null,
                "modifier_option_ids": []
            }]
        })),
    )
    .await;
    assert_eq!(order_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Re-enable product
    let enable_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/availability/products/{prod_id}"),
        &mgr_token,
        Some(json!({ "branch_id": bid, "is_available": true })),
    )
    .await;
    assert_eq!(enable_resp.status(), StatusCode::OK);

    // 3. Waiter permission enforcement (table requests & reservations)
    mgr_settings["allow_waiter_table_requests"] = json!(false);
    mgr_settings["allow_waiter_reservations"] = json!(false);
    let resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(mgr_settings.clone()),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let req_denied = api_call(
        &state,
        "POST",
        "/api/v1/floor/table-requests",
        &waiter_token,
        Some(json!({ "branch_id": bid, "capacity": 4 })),
    )
    .await;
    assert_eq!(req_denied.status(), StatusCode::FORBIDDEN);

    let future_dt = (Utc::now() + Duration::hours(2)).to_rfc3339();
    let res_denied = api_call(
        &state,
        "POST",
        "/api/v1/floor/reservations",
        &waiter_token,
        Some(json!({
            "branch_id": bid,
            "table_id": table_id,
            "customer_name": "Stage21 Guest",
            "reservation_datetime": future_dt,
            "persons": 2
        })),
    )
    .await;
    assert_eq!(res_denied.status(), StatusCode::FORBIDDEN);

    mgr_settings["allow_waiter_table_requests"] = json!(true);
    mgr_settings["allow_waiter_reservations"] = json!(true);
    let resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(mgr_settings),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    // 4. Full logical backup (v2) & transactional restore (saved + upload)
    let create_bk_resp =
        api_call(&state, "POST", "/api/v1/owner/backups", &owner_token, None).await;
    assert_eq!(create_bk_resp.status(), StatusCode::CREATED);
    let created_bk = body_json(create_bk_resp).await;
    let backup_id = created_bk["id"].as_i64().unwrap();
    let backup_filename = created_bk["filename"].as_str().unwrap().to_string();

    let mut mutated_owner =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    mutated_owner["cafe_name"] = json!("Mutated Temp Cafe");
    mutated_owner["barista_grid_columns"] = json!(6);
    let resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(mutated_owner.clone()),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let restore_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/backups/{backup_id}/restore"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(restore_resp.status(), StatusCode::OK);
    let restore_summary = body_json(restore_resp).await;
    assert_eq!(restore_summary["format"], json!("injezly-cafe-backup-v2"));
    assert!(restore_summary["tables_restored"].as_u64().unwrap_or(0) > 0);
    let safety_filename = restore_summary["safety_backup_filename"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!safety_filename.is_empty());

    // Owner session must still be alive after restore
    let me_resp = api_call(&state, "GET", "/api/v1/auth/me", &owner_token, None).await;
    assert_eq!(me_resp.status(), StatusCode::OK);

    let restored_owner =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    assert_eq!(restored_owner["cafe_name"], json!(original_cafe_name));
    assert_eq!(restored_owner["barista_grid_columns"], json!(4));

    // Download backup bytes & test restore-upload endpoint
    let dl_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/owner/backups/{backup_id}/download"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(dl_resp.status(), StatusCode::OK);
    let raw_bk_bytes = body_bytes(dl_resp).await;
    assert!(!raw_bk_bytes.is_empty());

    mutated_owner["cafe_name"] = json!("Mutated Again Cafe");
    let resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(mutated_owner),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let upload_resp = api_call_raw(
        &state,
        "POST",
        "/api/v1/owner/backups/restore-upload",
        &owner_token,
        raw_bk_bytes,
    )
    .await;
    assert_eq!(upload_resp.status(), StatusCode::OK);
    let upload_summary = body_json(upload_resp).await;
    assert_eq!(upload_summary["format"], json!("injezly-cafe-backup-v2"));
    let safety_filename_2 = upload_summary["safety_backup_filename"]
        .as_str()
        .unwrap()
        .to_string();

    let restored_again =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    assert_eq!(restored_again["cafe_name"], json!(original_cafe_name));
    let me_again = api_call(&state, "GET", "/api/v1/auth/me", &owner_token, None).await;
    assert_eq!(me_again.status(), StatusCode::OK);

    // Cleanup using owner_token (non-owner sessions are invalidated on restore)
    let owner_restore_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(base_owner_settings),
    )
    .await;
    assert_eq!(owner_restore_resp.status(), StatusCode::OK);
    let mgr_reset_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &owner_token,
        Some(json!({ "branch_id": bid })),
    )
    .await;
    assert_eq!(mgr_reset_resp.status(), StatusCode::OK);
    for fname in [backup_filename, safety_filename, safety_filename_2] {
        let _ = sqlx::query("DELETE FROM backup_records WHERE filename = $1")
            .bind(&fname)
            .execute(&pool)
            .await;
        let _ = tokio::fs::remove_file(state.backup_dir.join(&fname)).await;
    }
}
