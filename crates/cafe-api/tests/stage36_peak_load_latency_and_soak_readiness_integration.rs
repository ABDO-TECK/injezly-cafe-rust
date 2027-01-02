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
use std::time::Instant;
use tokio::task::JoinSet;
use tower::ServiceExt;

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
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

async fn create_user(
    state: &AppState,
    owner_token: &str,
    username: &str,
    role: &str,
    label: &str,
    branch_id: i64,
) -> i64 {
    let resp = api_call(
        state,
        "POST",
        "/api/v1/owner/users",
        Some(owner_token),
        "10.36.0.1",
        Some(json!({
            "username": username,
            "password": "passWord#36",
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
    body_json(resp).await["id"].as_i64().unwrap()
}

fn percentile_ms(samples: &mut [f64], pct: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((samples.len() as f64) * pct).ceil() as usize;
    samples[idx.saturating_sub(1).min(samples.len() - 1)]
}

#[tokio::test]
async fn stage36_peak_load_latency_and_soak_readiness() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 36 integration test");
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
    seed_defaults(&pool, &admin_hash)
        .await
        .expect("seed defaults");

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    sqlx::query(
        "DELETE FROM system_settings
         WHERE setting_key IN ('tax_rate', 'service_fee_rate', 'last_valid_time')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username LIKE 's36_%' AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.40",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.36.0.1").await;

    let branch_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/branches",
        Some(&owner_token),
        "10.36.0.1",
        Some(json!({
            "name": "Stage36 Load Branch",
            "address": "Benchmark Blvd",
            "phone": "01036000001"
        })),
    )
    .await;
    assert_eq!(branch_resp.status(), StatusCode::CREATED);
    let branch_id = body_json(branch_resp).await["id"].as_i64().unwrap();

    let _mgr = create_user(
        &state,
        &owner_token,
        "s36_mgr",
        "branch_manager",
        "S36 Manager",
        branch_id,
    )
    .await;
    let _cashier = create_user(
        &state,
        &owner_token,
        "s36_cashier",
        "cashier",
        "S36 Cashier",
        branch_id,
    )
    .await;
    let _waiter = create_user(
        &state,
        &owner_token,
        "s36_waiter",
        "waiter",
        "S36 Waiter",
        branch_id,
    )
    .await;
    let _barista = create_user(
        &state,
        &owner_token,
        "s36_barista",
        "employee",
        "S36 Barista",
        branch_id,
    )
    .await;

    let manager_token = login_as(&state, "s36_mgr", "passWord#36", "10.36.0.2").await;
    let cashier_token = login_as(&state, "s36_cashier", "passWord#36", "10.36.0.3").await;
    let waiter_token = login_as(&state, "s36_waiter", "passWord#36", "10.36.0.4").await;
    let barista_token = login_as(&state, "s36_barista", "passWord#36", "10.36.0.5").await;

    let prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        Some(&owner_token),
        "10.36.0.1",
        Some(json!({
            "name": "Stage36 Bench Latte",
            "price": 40.0,
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "track_inventory": true,
            "stock_unit": "piece",
            "branch_ids": [branch_id]
        })),
    )
    .await;
    assert_eq!(prod_resp.status(), StatusCode::CREATED);
    let prod_id = body_json(prod_resp).await["id"].as_i64().unwrap();

    let variant_id: i64 =
        sqlx::query_scalar("SELECT id FROM product_variants WHERE product_id = $1 LIMIT 1")
            .bind(prod_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    let stock_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/inventory/adjust",
        Some(&owner_token),
        "10.36.0.1",
        Some(json!({
            "branch_id": branch_id,
            "variant_id": variant_id,
            "mode": "set",
            "amount": 100
        })),
    )
    .await;
    assert_eq!(stock_resp.status(), StatusCode::OK);

    let shift_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        Some(&cashier_token),
        "10.36.0.3",
        Some(json!({ "branch_id": branch_id, "opening_cash": 500.0 })),
    )
    .await;
    assert_eq!(shift_resp.status(), StatusCode::CREATED);

    let deadlocks_before: i64 = sqlx::query_scalar(
        "SELECT COALESCE(deadlocks, 0) FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&pool)
    .await
    .unwrap_or(0);

    // 1. 50-Way Multi-Role Peak Burst
    let mut set = JoinSet::new();
    for i in 0..20usize {
        let st = state.clone();
        let tok = cashier_token.clone();
        let ip = format!("10.36.1.{}", i + 1);
        set.spawn(async move {
            let t0 = Instant::now();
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
                    "customer_name": format!("burst-{i}"),
                    "items": [{ "product_id": prod_id, "quantity": 1 }]
                })),
            )
            .await;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let status = resp.status();
            let inv_id = if status == StatusCode::CREATED {
                body_json(resp).await["id"].as_i64()
            } else {
                None
            };
            ("checkout", status, elapsed_ms, inv_id)
        });
    }

    for i in 0..8usize {
        let st = state.clone();
        let tok = barista_token.clone();
        let ip = format!("10.36.2.{}", i + 1);
        set.spawn(async move {
            let t0 = Instant::now();
            let resp = api_call(
                &st,
                "GET",
                &format!("/api/v1/kds/queue?branch_id={branch_id}"),
                Some(&tok),
                &ip,
                None,
            )
            .await;
            (
                "kds",
                resp.status(),
                t0.elapsed().as_secs_f64() * 1000.0,
                None,
            )
        });
    }

    for i in 0..8usize {
        let st = state.clone();
        let tok = waiter_token.clone();
        let ip = format!("10.36.3.{}", i + 1);
        set.spawn(async move {
            let t0 = Instant::now();
            let resp = api_call(
                &st,
                "GET",
                &format!("/api/v1/floor/tables?branch_id={branch_id}"),
                Some(&tok),
                &ip,
                None,
            )
            .await;
            (
                "floor",
                resp.status(),
                t0.elapsed().as_secs_f64() * 1000.0,
                None,
            )
        });
    }

    for i in 0..7usize {
        let st = state.clone();
        let tok = manager_token.clone();
        let ip = format!("10.36.4.{}", i + 1);
        let uri = if i % 2 == 0 {
            format!("/api/v1/manager/overview?branch_id={branch_id}")
        } else {
            format!("/api/v1/manager/reports/financial?branch_id={branch_id}")
        };
        set.spawn(async move {
            let t0 = Instant::now();
            let resp = api_call(&st, "GET", &uri, Some(&tok), &ip, None).await;
            (
                "manager",
                resp.status(),
                t0.elapsed().as_secs_f64() * 1000.0,
                None,
            )
        });
    }

    for i in 0..7usize {
        let st = state.clone();
        let tok = owner_token.clone();
        let ip = format!("10.36.5.{}", i + 1);
        let uri = match i % 3 {
            0 => format!("/api/v1/owner/reports/financial?branch_id={branch_id}"),
            1 => format!("/api/v1/owner/reports/export.csv?branch_id={branch_id}"),
            _ => format!("/api/v1/owner/reports/export.xlsx?branch_id={branch_id}"),
        };
        set.spawn(async move {
            let t0 = Instant::now();
            let resp = api_call(&st, "GET", &uri, Some(&tok), &ip, None).await;
            (
                "owner",
                resp.status(),
                t0.elapsed().as_secs_f64() * 1000.0,
                None,
            )
        });
    }

    let mut invoice_ids = HashSet::new();
    let mut burst_latencies = Vec::with_capacity(50);
    let mut read_ok = 0usize;
    while let Some(res) = set.join_next().await {
        let (kind, status, ms, inv_id) = res.expect("task join");
        assert!(!status.is_server_error(), "{kind} returned 5xx: {status}");
        burst_latencies.push(ms);
        if kind == "checkout" {
            assert_eq!(status, StatusCode::CREATED, "checkout status {status}");
            let id = inv_id.expect("invoice id");
            assert!(invoice_ids.insert(id), "duplicate invoice id {id}");
        } else {
            assert_eq!(status, StatusCode::OK, "{kind} status {status}");
            read_ok += 1;
        }
    }
    assert_eq!(invoice_ids.len(), 20);
    assert_eq!(read_ok, 30);

    let burst_p95 = percentile_ms(&mut burst_latencies, 0.95);
    eprintln!("Stage36 50-way burst p95={burst_p95:.2}ms (20 checkouts + 30 mixed reads)");

    let stock_after_burst: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(branch_id)
    .bind(variant_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock_after_burst, Decimal::from(80));

    let (burst_cnt, burst_sum): (i64, Decimal) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(final_amount), 0)
         FROM invoices WHERE branch_id = $1 AND status = 'completed' AND deleted_at IS NULL",
    )
    .bind(branch_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(burst_cnt, 20);
    assert_eq!(burst_sum, Decimal::from(800));

    // 2. 3-Round Sustained Mixed Read/Write Soak (30 more two-step orders + concurrent reads)
    for round in 0..3usize {
        let mut rset = JoinSet::new();
        for i in 0..10usize {
            let st = state.clone();
            let tok = cashier_token.clone();
            let ip = format!("10.36.{}.{}", 10 + round, i + 1);
            rset.spawn(async move {
                let ord_resp = api_call(
                    &st,
                    "POST",
                    "/api/v1/pos/orders",
                    Some(&tok),
                    &ip,
                    Some(json!({
                        "branch_id": branch_id,
                        "order_type": "takeaway",
                        "customer_name": format!("soak-{round}-{i}"),
                        "items": [{ "product_id": prod_id, "quantity": 1 }]
                    })),
                )
                .await;
                assert_eq!(ord_resp.status(), StatusCode::CREATED);
                let order_id = body_json(ord_resp).await["id"].as_i64().unwrap();

                let pay_resp = api_call(
                    &st,
                    "POST",
                    &format!("/api/v1/pos/orders/{order_id}/pay"),
                    Some(&tok),
                    &ip,
                    Some(json!({
                        "branch_id": branch_id,
                        "payment_method": "cash",
                        "amount_paid": 50.0
                    })),
                )
                .await;
                assert_eq!(pay_resp.status(), StatusCode::OK);
                let inv_id = body_json(pay_resp).await["id"].as_i64().unwrap();
                Some(inv_id)
            });
        }
        for (idx, (tok, uri)) in [
            (
                barista_token.clone(),
                format!("/api/v1/kds/queue?branch_id={branch_id}"),
            ),
            (
                waiter_token.clone(),
                format!("/api/v1/floor/tables?branch_id={branch_id}"),
            ),
            (
                owner_token.clone(),
                format!("/api/v1/owner/reports/financial?branch_id={branch_id}"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let st = state.clone();
            let ip = format!("10.36.{}.{}", 20 + round, idx + 1);
            rset.spawn(async move {
                let resp = api_call(&st, "GET", &uri, Some(&tok), &ip, None).await;
                assert_eq!(resp.status(), StatusCode::OK);
                None
            });
        }
        while let Some(res) = rset.join_next().await {
            if let Some(inv_id) = res.expect("soak task join") {
                assert!(invoice_ids.insert(inv_id), "duplicate invoice id {inv_id}");
            }
        }
    }

    assert_eq!(invoice_ids.len(), 50);

    let stock_final: Decimal = sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(branch_id)
    .bind(variant_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock_final, Decimal::from(50));

    let (final_cnt, final_sum): (i64, Decimal) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(final_amount), 0)
         FROM invoices WHERE branch_id = $1 AND status = 'completed' AND deleted_at IS NULL",
    )
    .bind(branch_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(final_cnt, 50);
    assert_eq!(final_sum, Decimal::from(2000));

    let deadlocks_after: i64 = sqlx::query_scalar(
        "SELECT COALESCE(deadlocks, 0) FROM pg_stat_database WHERE datname = current_database()",
    )
    .fetch_one(&pool)
    .await
    .unwrap_or(0);
    assert_eq!(
        deadlocks_after, deadlocks_before,
        "unexpected PostgreSQL deadlock(s) during stage36 peak load"
    );
}
