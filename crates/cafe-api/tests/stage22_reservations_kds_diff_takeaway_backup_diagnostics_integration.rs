use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::backup::encrypt_backup_payload;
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
                .header("x-forwarded-for", "192.168.1.35")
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

#[tokio::test]
async fn stage22_reservations_kds_diff_takeaway_backup_diagnostics() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 22 integration test");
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
    sqlx::query("DELETE FROM branch_settings WHERE setting_key = 'barista_workflow_mode'")
        .execute(&pool)
        .await
        .expect("clear branch workflow override for stage22");
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value)
         VALUES ('barista_workflow_mode', 'screen_and_ticket')
         ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
    )
    .execute(&pool)
    .await
    .expect("enable KDS screen mode for stage22");

    let admin_hash = hash_password("admin123").expect("hash admin password");
    let seed = seed_defaults(&pool, &admin_hash)
        .await
        .expect("seed defaults");
    let bid = seed.main_branch_id;

    let staff_hash = hash_password("passWord#22").unwrap();
    for (username, email, name, role) in [
        (
            "stage22_mgr",
            "s22_mgr@example.com",
            "Stage22 Manager",
            "branch_manager",
        ),
        (
            "stage22_cashier",
            "s22_cashier@example.com",
            "Stage22 Cashier",
            "cashier",
        ),
        (
            "stage22_barista",
            "s22_barista@example.com",
            "Stage22 Barista",
            "employee",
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
        "0.2.0-beta.26",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login(&state, "admin", "admin123").await;
    let cashier_token = login(&state, "stage22_cashier", "passWord#22").await;
    let barista_token = login(&state, "stage22_barista", "passWord#22").await;

    // Ensure open shift is not required and inventory does not block test orders
    let base_owner_settings =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    let mut cfg = base_owner_settings.clone();
    cfg["require_open_shift_for_sales"] = json!(false);
    cfg["allow_negative_stock"] = json!(true);
    let resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(cfg),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let reset_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &owner_token,
        Some(json!({ "branch_id": bid })),
    )
    .await;
    assert_eq!(reset_resp.status(), StatusCode::OK);

    let catalog = body_json(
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
    let products = catalog["products"].as_array().unwrap();
    assert!(products.len() >= 2, "need at least 2 seeded products");
    let prod_a_id = products[0]["id"].as_i64().unwrap();
    let prod_a_var = products[0]["variants"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|v| v["id"].as_i64());
    let prod_b_id = products[1]["id"].as_i64().unwrap();
    let prod_b_var = products[1]["variants"]
        .as_array()
        .and_then(|arr| arr.first())
        .and_then(|v| v["id"].as_i64());

    let tables = catalog["tables"].as_array().unwrap();
    assert!(tables.len() >= 2, "need at least 2 seeded tables");
    let tbl_1 = tables[0]["id"].as_i64().unwrap();
    let tbl_2 = tables[1]["id"].as_i64().unwrap();

    // Ensure products require barista for KDS assertions
    sqlx::query("UPDATE products SET requires_barista = TRUE WHERE id IN ($1, $2)")
        .bind(prod_a_id)
        .bind(prod_b_id)
        .execute(&pool)
        .await
        .unwrap();

    // 1. Cashier Table Reservations (single + merge + status update)
    let dt = (Utc::now() + Duration::hours(3)).to_rfc3339();
    let single_res = api_call(
        &state,
        "POST",
        "/api/v1/floor/reservations",
        &cashier_token,
        Some(json!({
            "branch_id": bid,
            "table_id": tbl_1,
            "customer_name": "Cashier Guest",
            "reservation_datetime": dt,
            "persons": 2
        })),
    )
    .await;
    assert_eq!(single_res.status(), StatusCode::CREATED);
    let single_res_id = body_json(single_res).await["id"].as_i64().unwrap();

    let cancel_single = api_call(
        &state,
        "POST",
        &format!("/api/v1/floor/reservations/{single_res_id}/status"),
        &cashier_token,
        Some(json!({ "branch_id": bid, "status": "cancelled" })),
    )
    .await;
    assert_eq!(cancel_single.status(), StatusCode::OK);

    let merge_res = api_call(
        &state,
        "POST",
        "/api/v1/floor/reservations/merge",
        &cashier_token,
        Some(json!({
            "branch_id": bid,
            "table_ids": [tbl_1, tbl_2],
            "customer_name": "Merged Guest",
            "reservation_datetime": (Utc::now() + Duration::hours(5)).to_rfc3339(),
            "persons": 6
        })),
    )
    .await;
    assert_eq!(merge_res.status(), StatusCode::CREATED);
    let merge_arr = body_json(merge_res).await;
    for row in merge_arr.as_array().unwrap() {
        let rid = row["id"].as_i64().unwrap();
        let cancel_resp = api_call(
            &state,
            "POST",
            &format!("/api/v1/floor/reservations/{rid}/status"),
            &cashier_token,
            Some(json!({ "branch_id": bid, "status": "cancelled" })),
        )
        .await;
        assert_eq!(cancel_resp.status(), StatusCode::OK);
    }

    // 2. Barista KDS modified order & newly added items differentiation
    let create_dine = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "branch_id": bid,
            "order_type": "dine_in",
            "table_id": tbl_1,
            "items": [{
                "product_id": prod_a_id,
                "variant_id": prod_a_var,
                "quantity": 1,
                "modifier_option_ids": []
            }]
        })),
    )
    .await;
    assert_eq!(create_dine.status(), StatusCode::CREATED);
    let dine_order_id = body_json(create_dine).await["id"].as_i64().unwrap();

    let dismiss_1 = api_call(
        &state,
        "POST",
        &format!("/api/v1/kds/takeaway/{dine_order_id}/dismiss"),
        &barista_token,
        Some(json!({ "branch_id": bid })),
    )
    .await;
    assert_eq!(dismiss_1.status(), StatusCode::OK);

    let edit_dine = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{dine_order_id}/edit"),
        &cashier_token,
        Some(json!({
            "branch_id": bid,
            "table_id": tbl_1,
            "items": [
                {
                    "product_id": prod_a_id,
                    "variant_id": prod_a_var,
                    "quantity": 2,
                    "modifier_option_ids": []
                },
                {
                    "product_id": prod_b_id,
                    "variant_id": prod_b_var,
                    "quantity": 1,
                    "modifier_option_ids": []
                }
            ]
        })),
    )
    .await;
    assert_eq!(edit_dine.status(), StatusCode::OK);

    let queue = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/kds/queue?branch_id={bid}"),
            &barista_token,
            None,
        )
        .await,
    )
    .await;
    let ticket = queue
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"].as_i64() == Some(dine_order_id))
        .expect("modified order should reappear in KDS queue");
    assert_eq!(ticket["needs_kitchen_attention"], json!(true));
    let t_items = ticket["items"].as_array().unwrap();
    let a_ready = t_items
        .iter()
        .any(|i| i["product_id"].as_i64() == Some(prod_a_id) && i["status"] == "ready");
    let a_pending = t_items
        .iter()
        .any(|i| i["product_id"].as_i64() == Some(prod_a_id) && i["status"] == "pending");
    let b_pending = t_items
        .iter()
        .any(|i| i["product_id"].as_i64() == Some(prod_b_id) && i["status"] == "pending");
    assert!(
        a_ready,
        "existing qty of product A must remain marked ready"
    );
    assert!(a_pending, "added qty of product A must be marked pending");
    assert!(b_pending, "newly added product B must be marked pending");

    let dismiss_2 = api_call(
        &state,
        "POST",
        &format!("/api/v1/kds/takeaway/{dine_order_id}/dismiss"),
        &barista_token,
        Some(json!({ "branch_id": bid })),
    )
    .await;
    assert_eq!(dismiss_2.status(), StatusCode::OK);
    let cleared_flag: bool =
        sqlx::query_scalar("SELECT needs_kitchen_attention FROM orders WHERE id = $1")
            .bind(dine_order_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!cleared_flag, "dismiss must clear needs_kitchen_attention");

    // 3. Editing paid Takeaway order while still in kitchen syncs linked invoice
    let checkout_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "branch_id": bid,
            "order_type": "takeaway",
            "payment_method": "cash",
            "items": [{
                "product_id": prod_a_id,
                "variant_id": prod_a_var,
                "quantity": 1,
                "modifier_option_ids": []
            }]
        })),
    )
    .await;
    assert_eq!(checkout_resp.status(), StatusCode::CREATED);
    let receipt = body_json(checkout_resp).await;
    let inv_id = receipt["id"].as_i64().unwrap();
    let takeaway_order_id = receipt["order_id"].as_i64().unwrap();
    let old_total = receipt["final_amount"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();

    let edit_takeaway = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{takeaway_order_id}/edit"),
        &cashier_token,
        Some(json!({
            "branch_id": bid,
            "items": [
                {
                    "product_id": prod_a_id,
                    "variant_id": prod_a_var,
                    "quantity": 1,
                    "modifier_option_ids": []
                },
                {
                    "product_id": prod_b_id,
                    "variant_id": prod_b_var,
                    "quantity": 1,
                    "modifier_option_ids": []
                }
            ]
        })),
    )
    .await;
    assert_eq!(edit_takeaway.status(), StatusCode::OK);
    let (new_inv_total_str, inv_items_count): (String, i64) = sqlx::query_as(
        "SELECT i.final_amount::TEXT,
                (SELECT COUNT(*) FROM invoice_items ii WHERE ii.invoice_id = i.id)
         FROM invoices i WHERE i.id = $1",
    )
    .bind(inv_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let new_total = new_inv_total_str.parse::<f64>().unwrap();
    assert!(
        new_total > old_total,
        "paid takeaway invoice total must update"
    );
    assert_eq!(inv_items_count, 2, "paid takeaway invoice items must sync");

    // 4. Hardened backup & restore (v2 WITH product_modifier_groups + legacy v1 snapshot)
    let mod_grp_id: i64 = sqlx::query_scalar(
        "INSERT INTO modifier_groups (branch_id, name, selection_mode, is_required, is_active)
         VALUES ($1, 'Stage22 Group', 'multiple', FALSE, TRUE)
         RETURNING id",
    )
    .bind(bid)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO product_modifier_groups (product_id, modifier_group_id)
         VALUES ($1, $2)
         ON CONFLICT DO NOTHING",
    )
    .bind(prod_a_id)
    .bind(mod_grp_id)
    .execute(&pool)
    .await
    .unwrap();

    let create_bk = api_call(&state, "POST", "/api/v1/owner/backups", &owner_token, None).await;
    assert_eq!(create_bk.status(), StatusCode::CREATED);
    let bk_json = body_json(create_bk).await;
    let bk_id = bk_json["id"].as_i64().unwrap();
    let bk_fname = bk_json["filename"].as_str().unwrap().to_string();

    let restore_v2 = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/backups/{bk_id}/restore"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(restore_v2.status(), StatusCode::OK);
    let v2_summary = body_json(restore_v2).await;
    assert_eq!(v2_summary["format"], json!("injezly-cafe-backup-v2"));
    let safety_1 = v2_summary["safety_backup_filename"]
        .as_str()
        .unwrap()
        .to_string();
    let mod_link_still_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(
             SELECT 1 FROM product_modifier_groups
             WHERE product_id = $1 AND modifier_group_id = $2
         )",
    )
    .bind(prod_a_id)
    .bind(mod_grp_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        mod_link_still_exists,
        "product_modifier_groups must restore cleanly"
    );

    // Synthetic legacy v1 snapshot with dangling shift_id & missing users/cashier_shifts
    let secret = format!("injezly-dev|{}", state.activation_salt);
    let v1_snapshot = json!({
        "format": "injezly-cafe-backup-v1",
        "created_at": Utc::now(),
        "tables": {
            "branches": [{
                "id": bid,
                "name": "Main Branch",
                "address": "Cairo",
                "phone": "01000000000"
            }],
            "product_categories": [{
                "id": 1,
                "name": "Coffee",
                "availability": true
            }],
            "products": [{
                "id": prod_a_id,
                "name": "Legacy Coffee",
                "category_id": 1,
                "category": "Coffee",
                "base_price": "25.00",
                "availability": true,
                "use_variants": false
            }],
            "tables": [{
                "id": tbl_1,
                "branch_id": bid,
                "number": 1,
                "status": "available",
                "capacity": 4
            }],
            "orders": [{
                "id": 500,
                "branch_id": bid,
                "table_id": tbl_1,
                "waiter_id": 999999,
                "shift_id": 999999,
                "status": "pending",
                "amount": "25.00",
                "order_type": "dine_in"
            }]
        }
    });
    let v1_encrypted = encrypt_backup_payload(v1_snapshot.to_string().as_bytes(), &secret).unwrap();
    let restore_v1 = api_call_raw(
        &state,
        "POST",
        "/api/v1/owner/backups/restore-upload",
        &owner_token,
        v1_encrypted,
    )
    .await;
    assert_eq!(restore_v1.status(), StatusCode::OK);
    let v1_summary = body_json(restore_v1).await;
    assert_eq!(v1_summary["format"], json!("injezly-cafe-backup-v1"));
    let safety_2 = v1_summary["safety_backup_filename"]
        .as_str()
        .unwrap()
        .to_string();

    // Restore v2 backup immediately so full dataset is cleanly back
    let restore_back = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/backups/{bk_id}/restore"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(restore_back.status(), StatusCode::OK);
    let safety_3 = body_json(restore_back).await["safety_backup_filename"]
        .as_str()
        .unwrap()
        .to_string();

    // 5. System error reports & diagnostics bundle
    let submit_err = api_call(
        &state,
        "POST",
        "/api/v1/diagnostics/reports",
        &owner_token,
        Some(json!({
            "source": "user_report",
            "module": "backups",
            "title": "Stage22 Test Issue",
            "message": "Simulated customer error report"
        })),
    )
    .await;
    assert_eq!(submit_err.status(), StatusCode::CREATED);
    let err_id = body_json(submit_err).await["id"].as_i64().unwrap();

    let list_owner = body_json(
        api_call(
            &state,
            "GET",
            "/api/v1/diagnostics/reports",
            &owner_token,
            None,
        )
        .await,
    )
    .await;
    assert!(list_owner
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["id"].as_i64() == Some(err_id)));

    // Re-login manager (session was revoked by restore) and verify manager can resolve
    let mgr_token_2 = login(&state, "stage22_mgr", "passWord#22").await;
    let resolve_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/diagnostics/reports/{err_id}/resolve"),
        &mgr_token_2,
        Some(json!({ "is_resolved": true, "branch_id": bid })),
    )
    .await;
    assert_eq!(resolve_resp.status(), StatusCode::OK);
    assert_eq!(body_json(resolve_resp).await["is_resolved"], json!(true));

    let bundle_resp = api_call(
        &state,
        "GET",
        "/api/v1/diagnostics/bundle",
        &owner_token,
        None,
    )
    .await;
    assert_eq!(bundle_resp.status(), StatusCode::OK);
    let bundle_json = body_json(bundle_resp).await;
    assert_eq!(bundle_json["app_version"], json!("0.2.0-beta.26"));
    assert!(bundle_json["database"]["migrations"].is_array());
    assert!(bundle_json["database"]["reports"].is_array());

    // Cleanup using preserved owner_token
    let owner_restore = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(base_owner_settings),
    )
    .await;
    assert_eq!(owner_restore.status(), StatusCode::OK);
    let mgr_reset = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &owner_token,
        Some(json!({ "branch_id": bid })),
    )
    .await;
    assert_eq!(mgr_reset.status(), StatusCode::OK);
    sqlx::query("DELETE FROM invoices WHERE order_id IN ($1, $2)")
        .bind(dine_order_id)
        .bind(takeaway_order_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM orders WHERE id IN ($1, $2)")
        .bind(dine_order_id)
        .bind(takeaway_order_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE tables SET status = 'available' WHERE id IN ($1, $2)")
        .bind(tbl_1)
        .bind(tbl_2)
        .execute(&pool)
        .await
        .unwrap();
    let _ = sqlx::query("DELETE FROM modifier_groups WHERE id = $1")
        .bind(mod_grp_id)
        .execute(&pool)
        .await;
    let _ = sqlx::query("DELETE FROM system_error_reports WHERE id = $1")
        .bind(err_id)
        .execute(&pool)
        .await;
    for fname in [bk_fname, safety_1, safety_2, safety_3] {
        let _ = sqlx::query("DELETE FROM backup_records WHERE filename = $1")
            .bind(&fname)
            .execute(&pool)
            .await;
        let _ = tokio::fs::remove_file(state.backup_dir.join(&fname)).await;
    }
}
