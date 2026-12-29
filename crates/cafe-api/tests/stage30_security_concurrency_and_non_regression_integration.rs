use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::str::FromStr;
use tokio::task::JoinSet;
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
    token: Option<&str>,
    ip: &str,
    payload: Option<Value>,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-forwarded-for", ip);
    if let Some(t) = token {
        builder = builder.header(AUTHORIZATION, format!("Bearer {t}"));
    }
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
    let resp = api_call(
        state,
        "POST",
        "/api/v1/auth/login",
        None,
        ip,
        Some(json!({ "username": username, "password": password })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK, "login failed for {username}");
    body_json(resp).await["token"].as_str().unwrap().to_string()
}

async fn create_test_user(
    state: &AppState,
    owner_token: &str,
    username: &str,
    role: &str,
    label: &str,
    branch_id: i64,
) {
    let resp = api_call(
        state,
        "POST",
        "/api/v1/owner/users",
        Some(owner_token),
        "10.0.30.1",
        Some(json!({
            "username": username,
            "password": "passWord#30",
            "name": label,
            "role": role,
            "branch_id": branch_id
        })),
    )
    .await;
    assert_eq!(
        resp.status(),
        StatusCode::CREATED,
        "failed creating {username}"
    );
}

#[tokio::test]
async fn stage30_security_concurrency_and_non_regression() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 30 integration test");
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

    sqlx::query(
        "DELETE FROM system_settings
         WHERE setting_key IN ('last_valid_time', 'print_template_config', 'payment_methods_json')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM approval_requests WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username LIKE 's30_%'
           AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.37",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.0.30.1").await;

    // Create isolated Branch 2 for cross-branch IDOR checks
    let branch2_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/branches",
        Some(&owner_token),
        "10.0.30.1",
        Some(json!({
            "name": "Stage30 Branch Two",
            "address": "Security Test Ave",
            "phone": "01030000002"
        })),
    )
    .await;
    assert_eq!(branch2_resp.status(), StatusCode::CREATED);
    let branch2_id = body_json(branch2_resp).await["id"].as_i64().unwrap();

    create_test_user(
        &state,
        &owner_token,
        "s30_mgr1",
        "branch_manager",
        "Stage30 Mgr 1",
        branch_id,
    )
    .await;
    create_test_user(
        &state,
        &owner_token,
        "s30_cashier1",
        "cashier",
        "Stage30 Cashier 1",
        branch_id,
    )
    .await;
    create_test_user(
        &state,
        &owner_token,
        "s30_waiter1",
        "waiter",
        "Stage30 Waiter 1",
        branch_id,
    )
    .await;
    create_test_user(
        &state,
        &owner_token,
        "s30_mgr2",
        "branch_manager",
        "Stage30 Mgr 2",
        branch2_id,
    )
    .await;
    create_test_user(
        &state,
        &owner_token,
        "s30_cashier2",
        "cashier",
        "Stage30 Cashier 2",
        branch2_id,
    )
    .await;

    let mgr1_token = login_as(&state, "s30_mgr1", "passWord#30", "10.0.30.2").await;
    let cashier1_token = login_as(&state, "s30_cashier1", "passWord#30", "10.0.30.3").await;
    let waiter1_token = login_as(&state, "s30_waiter1", "passWord#30", "10.0.30.4").await;
    let mgr2_token = login_as(&state, "s30_mgr2", "passWord#30", "10.0.30.5").await;
    let cashier2_token = login_as(&state, "s30_cashier2", "passWord#30", "10.0.30.6").await;

    // Disable shift requirement so direct checkout stress tests focus on POS concurrency
    let mut owner_cfg = body_json(
        api_call(
            &state,
            "GET",
            "/api/v1/owner/settings",
            Some(&owner_token),
            "10.0.30.1",
            None,
        )
        .await,
    )
    .await;
    owner_cfg["require_open_shift_for_sales"] = json!(false);
    let save_owner = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        Some(&owner_token),
        "10.0.30.1",
        Some(owner_cfg),
    )
    .await;
    assert_eq!(save_owner.status(), StatusCode::OK);

    let prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        Some(&owner_token),
        "10.0.30.1",
        Some(json!({
            "name": "Stress Coffee S30",
            "price": 25.0,
            "use_variants": false,
            "availability": true,
            "requires_barista": false,
            "track_inventory": false,
            "branch_ids": [branch_id]
        })),
    )
    .await;
    assert_eq!(prod_resp.status(), StatusCode::CREATED);
    let prod_id = body_json(prod_resp).await["id"].as_i64().unwrap();

    // -------------------------------------------------------------------------
    // 1) Unauthenticated & RBAC Enforcement
    // -------------------------------------------------------------------------
    for path in [
        "/api/v1/pos/orders",
        "/api/v1/owner/overview",
        "/api/v1/approvals",
    ] {
        let resp = api_call(&state, "GET", path, None, "10.0.30.9", None).await;
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "expected 401 without token for {path}"
        );
    }

    for (role_name, tok) in [("cashier", &cashier1_token), ("waiter", &waiter1_token)] {
        for path in [
            "/api/v1/owner/overview",
            "/api/v1/owner/settings",
            "/api/v1/manager/overview",
        ] {
            let resp = api_call(&state, "GET", path, Some(tok), "10.0.30.9", None).await;
            assert_eq!(
                resp.status(),
                StatusCode::FORBIDDEN,
                "expected 403 for {role_name} on {path}"
            );
        }
    }

    let self_req_resp = api_call(
        &state,
        "POST",
        "/api/v1/approvals",
        Some(&cashier1_token),
        "10.0.30.10",
        Some(json!({
            "branch_id": branch_id,
            "action_type": "discount",
            "summary": "Self-approval test",
            "reason": "Security check"
        })),
    )
    .await;
    assert_eq!(self_req_resp.status(), StatusCode::CREATED);
    let b1_req_id = body_json(self_req_resp).await["id"].as_i64().unwrap();

    let self_approve = api_call(
        &state,
        "POST",
        &format!("/api/v1/approvals/{b1_req_id}/approve"),
        Some(&cashier1_token),
        "10.0.30.10",
        Some(json!({ "note": "attempt self approve" })),
    )
    .await;
    assert_eq!(self_approve.status(), StatusCode::FORBIDDEN);

    // -------------------------------------------------------------------------
    // 2) Cross-Branch IDOR Isolation
    // -------------------------------------------------------------------------
    for (label, tok) in [("cashier2", &cashier2_token), ("mgr2", &mgr2_token)] {
        for uri in [
            format!("/api/v1/pos/orders?branch_id={branch_id}"),
            format!("/api/v1/pos/invoices?branch_id={branch_id}"),
            format!("/api/v1/approvals?branch_id={branch_id}"),
        ] {
            let resp = api_call(&state, "GET", &uri, Some(tok), "10.0.30.11", None).await;
            assert_eq!(
                resp.status(),
                StatusCode::FORBIDDEN,
                "expected 403 cross-branch IDOR block for {label} on {uri}"
            );
        }
    }

    let cross_approve = api_call(
        &state,
        "POST",
        &format!("/api/v1/approvals/{b1_req_id}/approve"),
        Some(&mgr2_token),
        "10.0.30.11",
        Some(json!({ "note": "cross branch attack" })),
    )
    .await;
    assert!(
        matches!(
            cross_approve.status(),
            StatusCode::FORBIDDEN | StatusCode::CONFLICT | StatusCode::NOT_FOUND
        ),
        "cross-branch approval must be rejected, got {}",
        cross_approve.status()
    );
    let still_pending = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/approvals/{b1_req_id}"),
            Some(&mgr1_token),
            "10.0.30.11",
            None,
        )
        .await,
    )
    .await;
    assert_eq!(still_pending["status"], "pending");

    // -------------------------------------------------------------------------
    // 3) SQL Injection Safety & Receipt HTML XSS Escaping
    // -------------------------------------------------------------------------
    let xss_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        Some(&cashier1_token),
        "10.0.30.12",
        Some(json!({
            "branch_id": branch_id,
            "order_type": "takeaway",
            "payment_method": "cash",
            "customer_name": "O'Brien <script>alert(1)</script>",
            "notes": "' OR 1=1 -- <b>xss</b>",
            "items": [{ "product_id": prod_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(xss_resp.status(), StatusCode::CREATED);
    let xss_inv_id = body_json(xss_resp).await["id"].as_i64().unwrap();

    let rcpt_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/receipt/{xss_inv_id}/html?branch_id={branch_id}&lang=en"),
        Some(&cashier1_token),
        "10.0.30.12",
        None,
    )
    .await;
    assert_eq!(rcpt_resp.status(), StatusCode::OK);
    let rcpt_html = body_json(rcpt_resp).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        rcpt_html.contains("&lt;script&gt;"),
        "expected escaped script tag in receipt HTML"
    );
    assert!(
        !rcpt_html.contains("<script>"),
        "raw script tag must never appear in receipt HTML"
    );

    // -------------------------------------------------------------------------
    // 4) Concurrency Stress Burst (20 Parallel Checkouts via JoinSet)
    // -------------------------------------------------------------------------
    let baseline_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        Some(&cashier1_token),
        "10.0.30.13",
        Some(json!({
            "branch_id": branch_id,
            "order_type": "takeaway",
            "payment_method": "cash",
            "customer_name": "Baseline S30",
            "items": [{ "product_id": prod_id, "quantity": 2 }]
        })),
    )
    .await;
    assert_eq!(baseline_resp.status(), StatusCode::CREATED);
    let baseline_body = body_json(baseline_resp).await;
    let single_total_str = baseline_body["final_amount"].as_str().unwrap();
    let single_total = Decimal::from_str(single_total_str).expect("parse final_amount");

    let (before_count, before_sum): (i64, Decimal) = sqlx::query_as(
        "SELECT COUNT(*)::BIGINT, COALESCE(SUM(final_amount), 0)
         FROM invoices
         WHERE branch_id = $1 AND status = 'completed' AND deleted_at IS NULL",
    )
    .bind(branch_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let burst_size: usize = 20;
    let mut burst_set = JoinSet::new();
    for i in 0..burst_size {
        let st = state.clone();
        let tok = cashier1_token.clone();
        let ip = format!("10.0.30.{}", 100 + i);
        burst_set.spawn(async move {
            let resp = api_call(
                &st,
                "POST",
                "/api/v1/pos/checkout",
                Some(&tok),
                &ip,
                Some(json!({
                    "branch_id": branch_id,
                    "order_type": "takeaway",
                    "payment_method": "cash",
                    "customer_name": format!("Burst-{i}"),
                    "items": [{ "product_id": prod_id, "quantity": 2 }]
                })),
            )
            .await;
            let status = resp.status();
            let id = if status == StatusCode::CREATED {
                body_json(resp).await["id"].as_i64()
            } else {
                None
            };
            (status, id)
        });
    }

    let mut unique_ids = HashSet::new();
    while let Some(joined) = burst_set.join_next().await {
        let (status, id_opt) = joined.expect("burst task panicked");
        assert_eq!(status, StatusCode::CREATED, "parallel checkout failed");
        let inv_id = id_opt.expect("missing invoice id");
        assert!(unique_ids.insert(inv_id), "duplicate invoice id {inv_id}");
    }
    assert_eq!(unique_ids.len(), burst_size);

    let (after_count, after_sum): (i64, Decimal) = sqlx::query_as(
        "SELECT COUNT(*)::BIGINT, COALESCE(SUM(final_amount), 0)
         FROM invoices
         WHERE branch_id = $1 AND status = 'completed' AND deleted_at IS NULL",
    )
    .bind(branch_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(after_count, before_count + burst_size as i64);
    assert_eq!(
        after_sum,
        before_sum + (single_total * Decimal::from(burst_size as i64))
    );

    // -------------------------------------------------------------------------
    // 5) TOCTOU Race Guard (10 Parallel Consumers of 1 Approval Request)
    // -------------------------------------------------------------------------
    let approve_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/approvals/{b1_req_id}/approve"),
        Some(&mgr1_token),
        "10.0.30.14",
        Some(json!({ "note": "Single-use race check" })),
    )
    .await;
    assert_eq!(approve_resp.status(), StatusCode::OK);

    let racers: usize = 10;
    let mut race_set = JoinSet::new();
    for i in 0..racers {
        let st = state.clone();
        let tok = cashier1_token.clone();
        let ip = format!("10.0.30.{}", 150 + i);
        race_set.spawn(async move {
            let resp = api_call(
                &st,
                "POST",
                "/api/v1/pos/checkout",
                Some(&tok),
                &ip,
                Some(json!({
                    "branch_id": branch_id,
                    "order_type": "takeaway",
                    "payment_method": "cash",
                    "discount": 5.0,
                    "discount_reason": "Race test",
                    "approval_request_id": b1_req_id,
                    "items": [{ "product_id": prod_id, "quantity": 1 }]
                })),
            )
            .await;
            resp.status()
        });
    }

    let mut created_count = 0usize;
    let mut forbidden_count = 0usize;
    while let Some(joined) = race_set.join_next().await {
        let status = joined.expect("race task panicked");
        match status {
            StatusCode::CREATED => created_count += 1,
            StatusCode::FORBIDDEN => forbidden_count += 1,
            other => panic!("unexpected status during approval race: {other}"),
        }
    }
    assert_eq!(created_count, 1, "exactly one racer must consume approval");
    assert_eq!(forbidden_count, racers - 1, "all other racers must get 403");
}
