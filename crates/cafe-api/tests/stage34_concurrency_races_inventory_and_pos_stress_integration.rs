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
use rust_decimal::Decimal;
use serde_json::{json, Value};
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
        "10.0.34.1",
        Some(json!({
            "username": username,
            "password": "passWord#34",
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

async fn create_tracked_product(
    state: &AppState,
    pool: &sqlx::PgPool,
    owner_token: &str,
    name: &str,
    price: f64,
    branch_ids: &[i64],
) -> (i64, i64) {
    let resp = api_call(
        state,
        "POST",
        "/api/v1/owner/products",
        Some(owner_token),
        "10.0.34.1",
        Some(json!({
            "name": name,
            "price": price,
            "use_variants": false,
            "availability": true,
            "requires_barista": false,
            "track_inventory": true,
            "stock_unit": "piece",
            "branch_ids": branch_ids
        })),
    )
    .await;
    assert_eq!(
        resp.status(),
        StatusCode::CREATED,
        "failed creating product {name}"
    );
    let prod_id = body_json(resp).await["id"].as_i64().unwrap();
    let variant_id: i64 = sqlx::query_scalar(
        "SELECT id FROM product_variants WHERE product_id = $1 ORDER BY id ASC LIMIT 1",
    )
    .bind(prod_id)
    .fetch_one(pool)
    .await
    .unwrap();
    (prod_id, variant_id)
}

async fn set_variant_stock(
    state: &AppState,
    owner_token: &str,
    branch_id: i64,
    variant_id: i64,
    qty: f64,
) {
    let resp = api_call(
        state,
        "POST",
        "/api/v1/owner/inventory/adjust",
        Some(owner_token),
        "10.0.34.1",
        Some(json!({
            "branch_id": branch_id,
            "variant_id": variant_id,
            "mode": "set",
            "amount": qty
        })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK, "failed setting stock");
}

async fn get_variant_stock(pool: &sqlx::PgPool, branch_id: i64, variant_id: i64) -> Decimal {
    sqlx::query_scalar(
        "SELECT quantity FROM inventory WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(branch_id)
    .bind(variant_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn get_material_stock(pool: &sqlx::PgPool, branch_id: i64, material_id: i64) -> Decimal {
    sqlx::query_scalar(
        "SELECT quantity FROM branch_material_stock WHERE branch_id = $1 AND material_id = $2",
    )
    .bind(branch_id)
    .bind(material_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn stage34_concurrency_races_inventory_and_pos_stress() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 34 integration test");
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
    let b1 = seed.main_branch_id;

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    sqlx::query(
        "DELETE FROM system_settings
         WHERE setting_key IN ('last_valid_time', 'allow_negative_stock')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(b1)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username LIKE 's34_%' AND deleted_at IS NULL",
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

    let owner_token = login_as(&state, "admin", "admin123", "10.0.34.1").await;

    let b2_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/branches",
        Some(&owner_token),
        "10.0.34.1",
        Some(json!({
            "name": "Stage34 Branch Two",
            "address": "Concurrency Way",
            "phone": "01034000002"
        })),
    )
    .await;
    assert_eq!(b2_resp.status(), StatusCode::CREATED);
    let b2 = body_json(b2_resp).await["id"].as_i64().unwrap();

    let _mgr1 = create_user(
        &state,
        &owner_token,
        "s34_mgr1",
        "branch_manager",
        "S34 Mgr 1",
        b1,
    )
    .await;
    let _cash1 = create_user(
        &state,
        &owner_token,
        "s34_cashier1",
        "cashier",
        "S34 Cashier 1",
        b1,
    )
    .await;
    let shift_cashier_id = create_user(
        &state,
        &owner_token,
        "s34_shift_cashier",
        "cashier",
        "S34 Shift Cashier",
        b1,
    )
    .await;

    let cash1_token = login_as(&state, "s34_cashier1", "passWord#34", "10.0.34.2").await;
    let shift_cash_token = login_as(&state, "s34_shift_cashier", "passWord#34", "10.0.34.3").await;

    // Save original owner settings and enable strict inventory checks for concurrency tests.
    let orig_owner_cfg = body_json(
        api_call(
            &state,
            "GET",
            "/api/v1/owner/settings",
            Some(&owner_token),
            "10.0.34.1",
            None,
        )
        .await,
    )
    .await;
    let mut cfg = orig_owner_cfg.clone();
    cfg["inventory_enabled"] = json!(true);
    cfg["allow_negative_stock"] = json!(false);
    cfg["require_open_shift_for_sales"] = json!(false);
    let save_cfg = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        Some(&owner_token),
        "10.0.34.1",
        Some(cfg),
    )
    .await;
    assert_eq!(save_cfg.status(), StatusCode::OK);

    // -------------------------------------------------------------------------
    // 1) Last-Item Inventory & Shared-Material Race
    // -------------------------------------------------------------------------
    let (limited_prod, limited_var) =
        create_tracked_product(&state, &pool, &owner_token, "S34 Limited Bean", 30.0, &[b1]).await;
    set_variant_stock(&state, &owner_token, b1, limited_var, 5.0).await;

    let mut set = JoinSet::new();
    for i in 0..20 {
        let st = state.clone();
        let tok = cash1_token.clone();
        let ip = format!("10.0.34.{}", 10 + i);
        set.spawn(async move {
            api_call(
                &st,
                "POST",
                "/api/v1/pos/checkout",
                Some(&tok),
                &ip,
                Some(json!({
                    "branch_id": b1,
                    "order_type": "takeaway",
                    "payment_method": "cash",
                    "items": [{ "product_id": limited_prod, "quantity": 1 }]
                })),
            )
            .await
            .status()
        });
    }
    let (mut ok_cnt, mut reject_cnt) = (0usize, 0usize);
    while let Some(res) = set.join_next().await {
        match res.expect("task panicked") {
            StatusCode::CREATED => ok_cnt += 1,
            StatusCode::UNPROCESSABLE_ENTITY => reject_cnt += 1,
            other => panic!("unexpected status in last-item race: {other}"),
        }
    }
    assert_eq!(ok_cnt, 5);
    assert_eq!(reject_cnt, 15);
    assert_eq!(
        get_variant_stock(&pool, b1, limited_var).await,
        Decimal::ZERO
    );
    let hist_sum: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(change_amount), 0)
         FROM inventory_history
         WHERE branch_id = $1 AND product_variant_id = $2 AND type = 'order'",
    )
    .bind(b1)
    .bind(limited_var)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(hist_sum.round_dp(3), Decimal::from(-5));

    // Shared raw material race: 500 ml milk, 100 ml per latte, 15 parallel buyers -> 5 succeed.
    let (latte_prod, latte_var) =
        create_tracked_product(&state, &pool, &owner_token, "S34 Latte", 45.0, &[b1]).await;
    let milk_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/materials",
        Some(&owner_token),
        "10.0.34.1",
        Some(json!({
            "name": "S34 Milk",
            "unit": "ml",
            "cost_per_unit": 0.1,
            "min_stock_level": 0,
            "initial_quantity": 0,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(milk_resp.status(), StatusCode::CREATED);
    let milk_id = body_json(milk_resp).await["material_id"].as_i64().unwrap();

    let adj_milk = api_call(
        &state,
        "POST",
        "/api/v1/owner/materials/adjust",
        Some(&owner_token),
        "10.0.34.1",
        Some(json!({
            "branch_id": b1,
            "material_id": milk_id,
            "mode": "set",
            "amount": 500
        })),
    )
    .await;
    assert_eq!(adj_milk.status(), StatusCode::OK);

    let link_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/materials/{milk_id}/link-variants"),
        Some(&owner_token),
        "10.0.34.1",
        Some(json!({
            "variant_ids": [latte_var],
            "quantity_required": 100,
            "unit": "ml",
            "mode": "link"
        })),
    )
    .await;
    assert_eq!(link_resp.status(), StatusCode::OK);

    let mut mat_set = JoinSet::new();
    for i in 0..15 {
        let st = state.clone();
        let tok = cash1_token.clone();
        let ip = format!("10.0.34.{}", 40 + i);
        mat_set.spawn(async move {
            api_call(
                &st,
                "POST",
                "/api/v1/pos/checkout",
                Some(&tok),
                &ip,
                Some(json!({
                    "branch_id": b1,
                    "order_type": "takeaway",
                    "payment_method": "cash",
                    "items": [{ "product_id": latte_prod, "quantity": 1 }]
                })),
            )
            .await
            .status()
        });
    }
    let (mut mat_ok, mut mat_rej) = (0usize, 0usize);
    while let Some(res) = mat_set.join_next().await {
        match res.expect("material race task panicked") {
            StatusCode::CREATED => mat_ok += 1,
            StatusCode::UNPROCESSABLE_ENTITY => mat_rej += 1,
            other => panic!("unexpected status in material race: {other}"),
        }
    }
    assert_eq!(mat_ok, 5);
    assert_eq!(mat_rej, 10);
    assert_eq!(get_material_stock(&pool, b1, milk_id).await, Decimal::ZERO);

    // -------------------------------------------------------------------------
    // 2) Cross-Order Multi-Item Deadlock Stress (20 Parallel [A,B] vs [B,A])
    // -------------------------------------------------------------------------
    let (prod_a, var_a) =
        create_tracked_product(&state, &pool, &owner_token, "S34 Pair A", 20.0, &[b1]).await;
    let (prod_b, var_b) =
        create_tracked_product(&state, &pool, &owner_token, "S34 Pair B", 25.0, &[b1]).await;
    set_variant_stock(&state, &owner_token, b1, var_a, 50.0).await;
    set_variant_stock(&state, &owner_token, b1, var_b, 50.0).await;

    let mut dl_set = JoinSet::new();
    for i in 0..20 {
        let st = state.clone();
        let tok = cash1_token.clone();
        let ip = format!("10.0.34.{}", 60 + i);
        let items = if i % 2 == 0 {
            json!([
                { "product_id": prod_a, "quantity": 1 },
                { "product_id": prod_b, "quantity": 1 }
            ])
        } else {
            json!([
                { "product_id": prod_b, "quantity": 1 },
                { "product_id": prod_a, "quantity": 1 }
            ])
        };
        dl_set.spawn(async move {
            api_call(
                &st,
                "POST",
                "/api/v1/pos/checkout",
                Some(&tok),
                &ip,
                Some(json!({
                    "branch_id": b1,
                    "order_type": "takeaway",
                    "payment_method": "cash",
                    "items": items
                })),
            )
            .await
            .status()
        });
    }
    while let Some(res) = dl_set.join_next().await {
        assert_eq!(
            res.expect("deadlock stress task panicked"),
            StatusCode::CREATED
        );
    }
    assert_eq!(get_variant_stock(&pool, b1, var_a).await, Decimal::from(30));
    assert_eq!(get_variant_stock(&pool, b1, var_b).await, Decimal::from(30));

    // -------------------------------------------------------------------------
    // 3) Bidirectional Branch Inventory & Material Transfer Stress
    // -------------------------------------------------------------------------
    let (_tr_prod, tr_var) = create_tracked_product(
        &state,
        &pool,
        &owner_token,
        "S34 Transfer Prod",
        15.0,
        &[b1, b2],
    )
    .await;
    set_variant_stock(&state, &owner_token, b1, tr_var, 100.0).await;
    set_variant_stock(&state, &owner_token, b2, tr_var, 100.0).await;

    let mut tr_set = JoinSet::new();
    for i in 0..20 {
        let st = state.clone();
        let tok = owner_token.clone();
        let (from_b, to_b, amt) = if i < 10 { (b1, b2, 2) } else { (b2, b1, 1) };
        tr_set.spawn(async move {
            api_call(
                &st,
                "POST",
                "/api/v1/owner/inventory/transfer",
                Some(&tok),
                "10.0.34.1",
                Some(json!({
                    "from_branch_id": from_b,
                    "to_branch_id": to_b,
                    "variant_id": tr_var,
                    "amount": amt
                })),
            )
            .await
            .status()
        });
    }
    while let Some(res) = tr_set.join_next().await {
        assert_eq!(res.expect("transfer task panicked"), StatusCode::OK);
    }
    assert_eq!(
        get_variant_stock(&pool, b1, tr_var).await,
        Decimal::from(90)
    );
    assert_eq!(
        get_variant_stock(&pool, b2, tr_var).await,
        Decimal::from(110)
    );

    let tr_mat_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/materials",
        Some(&owner_token),
        "10.0.34.1",
        Some(json!({
            "name": "S34 Transfer Mat",
            "unit": "piece",
            "cost_per_unit": 1.0,
            "min_stock_level": 0,
            "initial_quantity": 0,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(tr_mat_resp.status(), StatusCode::CREATED);
    let tr_mat_id = body_json(tr_mat_resp).await["material_id"]
        .as_i64()
        .unwrap();
    for br in [b1, b2] {
        let r = api_call(
            &state,
            "POST",
            "/api/v1/owner/materials/adjust",
            Some(&owner_token),
            "10.0.34.1",
            Some(json!({
                "branch_id": br,
                "material_id": tr_mat_id,
                "mode": "set",
                "amount": 100
            })),
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK);
    }
    let mut trm_set = JoinSet::new();
    for i in 0..20 {
        let st = state.clone();
        let tok = owner_token.clone();
        let (from_b, to_b, amt) = if i < 10 { (b1, b2, 2) } else { (b2, b1, 1) };
        trm_set.spawn(async move {
            api_call(
                &st,
                "POST",
                "/api/v1/owner/materials/transfer",
                Some(&tok),
                "10.0.34.1",
                Some(json!({
                    "from_branch_id": from_b,
                    "to_branch_id": to_b,
                    "material_id": tr_mat_id,
                    "amount": amt
                })),
            )
            .await
            .status()
        });
    }
    while let Some(res) = trm_set.join_next().await {
        assert_eq!(
            res.expect("material transfer task panicked"),
            StatusCode::OK
        );
    }
    assert_eq!(
        get_material_stock(&pool, b1, tr_mat_id).await,
        Decimal::from(90)
    );
    assert_eq!(
        get_material_stock(&pool, b2, tr_mat_id).await,
        Decimal::from(110)
    );

    // -------------------------------------------------------------------------
    // 4) Double-Pay, Double-Cancel & cancel_order vs cancel_invoice Races
    // -------------------------------------------------------------------------
    let ord_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        Some(&cash1_token),
        "10.0.34.2",
        Some(json!({
            "branch_id": b1,
            "order_type": "takeaway",
            "items": [{ "product_id": prod_a, "quantity": 2 }]
        })),
    )
    .await;
    assert_eq!(ord_resp.status(), StatusCode::CREATED);
    let ord_id = body_json(ord_resp).await["id"].as_i64().unwrap();
    assert_eq!(get_variant_stock(&pool, b1, var_a).await, Decimal::from(28));

    let mut pay_set = JoinSet::new();
    for i in 0..10 {
        let st = state.clone();
        let tok = cash1_token.clone();
        let ip = format!("10.0.34.{}", 100 + i);
        pay_set.spawn(async move {
            let resp = api_call(
                &st,
                "POST",
                &format!("/api/v1/pos/orders/{ord_id}/pay"),
                Some(&tok),
                &ip,
                Some(json!({ "branch_id": b1, "payment_method": "cash" })),
            )
            .await;
            let status = resp.status();
            let id = if status == StatusCode::OK {
                body_json(resp).await["id"].as_i64()
            } else {
                None
            };
            (status, id)
        });
    }
    let (mut pay_ok, mut pay_conflict, mut inv_id_opt) = (0usize, 0usize, None);
    while let Some(res) = pay_set.join_next().await {
        let (st, id) = res.expect("double-pay task panicked");
        match st {
            StatusCode::OK => {
                pay_ok += 1;
                inv_id_opt = id;
            }
            StatusCode::CONFLICT => pay_conflict += 1,
            other => panic!("unexpected status in double-pay race: {other}"),
        }
    }
    assert_eq!(pay_ok, 1);
    assert_eq!(pay_conflict, 9);
    let inv_id = inv_id_opt.expect("missing invoice id");
    let inv_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM invoices WHERE order_id = $1 AND deleted_at IS NULL",
    )
    .bind(ord_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(inv_count, 1);

    // Double-cancel invoice -> exactly 1 succeeds, stock restored exactly +2 (28 -> 30).
    let mut ci_set = JoinSet::new();
    for _ in 0..10 {
        let st = state.clone();
        let tok = owner_token.clone();
        ci_set.spawn(async move {
            api_call(
                &st,
                "POST",
                &format!("/api/v1/pos/invoices/{inv_id}/cancel"),
                Some(&tok),
                "10.0.34.1",
                Some(json!({ "branch_id": b1, "reason": "Double cancel race" })),
            )
            .await
            .status()
        });
    }
    let (mut ci_ok, mut ci_conflict) = (0usize, 0usize);
    while let Some(res) = ci_set.join_next().await {
        match res.expect("double-cancel task panicked") {
            StatusCode::OK => ci_ok += 1,
            StatusCode::CONFLICT => ci_conflict += 1,
            other => panic!("unexpected status in double-cancel race: {other}"),
        }
    }
    assert_eq!(ci_ok, 1);
    assert_eq!(ci_conflict, 9);
    assert_eq!(get_variant_stock(&pool, b1, var_a).await, Decimal::from(30));

    // Concurrent cancel_order vs cancel_invoice race on same paid order.
    let paid2_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        Some(&cash1_token),
        "10.0.34.2",
        Some(json!({
            "branch_id": b1,
            "order_type": "takeaway",
            "payment_method": "cash",
            "items": [{ "product_id": prod_a, "quantity": 3 }]
        })),
    )
    .await;
    assert_eq!(paid2_resp.status(), StatusCode::CREATED);
    let paid2 = body_json(paid2_resp).await;
    let inv2_id = paid2["id"].as_i64().unwrap();
    let ord2_id = paid2["order_id"].as_i64().unwrap();
    assert_eq!(get_variant_stock(&pool, b1, var_a).await, Decimal::from(27));

    let mut cross_set = JoinSet::new();
    for i in 0..10 {
        let st = state.clone();
        if i < 5 {
            let tok = cash1_token.clone();
            cross_set.spawn(async move {
                api_call(
                    &st,
                    "POST",
                    &format!("/api/v1/pos/orders/{ord2_id}/cancel"),
                    Some(&tok),
                    "10.0.34.2",
                    Some(json!({
                        "branch_id": b1,
                        "reason": "Cross race order cancel",
                        "manager_username": "s34_mgr1",
                        "manager_password": "passWord#34"
                    })),
                )
                .await
                .status()
            });
        } else {
            let tok = owner_token.clone();
            cross_set.spawn(async move {
                api_call(
                    &st,
                    "POST",
                    &format!("/api/v1/pos/invoices/{inv2_id}/cancel"),
                    Some(&tok),
                    "10.0.34.1",
                    Some(json!({ "branch_id": b1, "reason": "Cross race inv cancel" })),
                )
                .await
                .status()
            });
        }
    }
    let mut cross_ok = 0usize;
    let mut cross_rejected = 0usize;
    while let Some(res) = cross_set.join_next().await {
        match res.expect("cross-cancel task panicked") {
            StatusCode::OK => cross_ok += 1,
            StatusCode::CONFLICT | StatusCode::UNPROCESSABLE_ENTITY => cross_rejected += 1,
            other => panic!("unexpected status in cross-cancel race: {other}"),
        }
    }
    assert_eq!(cross_ok, 1);
    assert_eq!(cross_rejected, 9);
    assert_eq!(get_variant_stock(&pool, b1, var_a).await, Decimal::from(30));

    // -------------------------------------------------------------------------
    // 5) Double Shift Open Race (10 Parallel Open Requests)
    // -------------------------------------------------------------------------
    let mut shift_set = JoinSet::new();
    for i in 0..10 {
        let st = state.clone();
        let tok = shift_cash_token.clone();
        let ip = format!("10.0.34.{}", 130 + i);
        shift_set.spawn(async move {
            api_call(
                &st,
                "POST",
                "/api/v1/pos/shifts/open",
                Some(&tok),
                &ip,
                Some(json!({ "branch_id": b1, "opening_cash": 100.0 })),
            )
            .await
            .status()
        });
    }
    let (mut sh_ok, mut sh_conflict) = (0usize, 0usize);
    while let Some(res) = shift_set.join_next().await {
        match res.expect("shift open task panicked") {
            StatusCode::CREATED => sh_ok += 1,
            StatusCode::CONFLICT => sh_conflict += 1,
            other => panic!("unexpected status in shift open race: {other}"),
        }
    }
    assert_eq!(sh_ok, 1);
    assert_eq!(sh_conflict, 9);
    let open_shifts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM cashier_shifts WHERE cashier_id = $1 AND status = 'open'",
    )
    .bind(shift_cashier_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(open_shifts, 1);

    // -------------------------------------------------------------------------
    // 6) Overlapping Merged Reservations Deadlock & Double-Booking Race
    // -------------------------------------------------------------------------
    let t1_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/tables",
        Some(&owner_token),
        "10.0.34.1",
        Some(json!({ "branch_id": b1, "number": 941, "capacity": 4, "location": "S34 Hall" })),
    )
    .await;
    assert_eq!(t1_resp.status(), StatusCode::CREATED);
    let t1 = body_json(t1_resp).await["id"].as_i64().unwrap();

    let t2_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/tables",
        Some(&owner_token),
        "10.0.34.1",
        Some(json!({ "branch_id": b1, "number": 942, "capacity": 4, "location": "S34 Hall" })),
    )
    .await;
    assert_eq!(t2_resp.status(), StatusCode::CREATED);
    let t2 = body_json(t2_resp).await["id"].as_i64().unwrap();

    let res_dt = (Utc::now() + Duration::hours(3)).to_rfc3339();
    let mut res_set = JoinSet::new();
    for i in 0..10 {
        let st = state.clone();
        let tok = cash1_token.clone();
        let dt = res_dt.clone();
        let ids = if i % 2 == 0 {
            vec![t1, t2]
        } else {
            vec![t2, t1]
        };
        res_set.spawn(async move {
            api_call(
                &st,
                "POST",
                "/api/v1/floor/reservations/merge",
                Some(&tok),
                "10.0.34.2",
                Some(json!({
                    "branch_id": b1,
                    "table_ids": ids,
                    "customer_name": format!("Race Guest {i}"),
                    "reservation_datetime": dt,
                    "persons": 6
                })),
            )
            .await
            .status()
        });
    }
    let (mut res_ok, mut res_conflict) = (0usize, 0usize);
    while let Some(res) = res_set.join_next().await {
        match res.expect("merged reservation task panicked") {
            StatusCode::CREATED => res_ok += 1,
            StatusCode::CONFLICT => res_conflict += 1,
            other => panic!("unexpected status in merged reservation race: {other}"),
        }
    }
    assert_eq!(res_ok, 1);
    assert_eq!(res_conflict, 9);

    // -------------------------------------------------------------------------
    // 7) Input & Arithmetic Bounds Abuse Checks
    // -------------------------------------------------------------------------
    let (b2_only_prod, _b2_only_var) =
        create_tracked_product(&state, &pool, &owner_token, "S34 B2 Only", 10.0, &[b2]).await;

    for bad_qty in [0, -3, 10_001] {
        let r = api_call(
            &state,
            "POST",
            "/api/v1/pos/checkout",
            Some(&cash1_token),
            "10.0.34.2",
            Some(json!({
                "branch_id": b1,
                "order_type": "takeaway",
                "payment_method": "cash",
                "items": [{ "product_id": prod_a, "quantity": bad_qty }]
            })),
        )
        .await;
        assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    let too_many_items: Vec<Value> = (0..201)
        .map(|_| json!({ "product_id": prod_a, "quantity": 1 }))
        .collect();
    assert_eq!(
        api_call(
            &state,
            "POST",
            "/api/v1/pos/checkout",
            Some(&cash1_token),
            "10.0.34.2",
            Some(json!({
                "branch_id": b1,
                "order_type": "takeaway",
                "payment_method": "cash",
                "items": too_many_items
            })),
        )
        .await
        .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );

    for bad_discount in [-5.0, 999_999.0] {
        assert_eq!(
            api_call(
                &state,
                "POST",
                "/api/v1/pos/checkout",
                Some(&cash1_token),
                "10.0.34.2",
                Some(json!({
                    "branch_id": b1,
                    "order_type": "takeaway",
                    "payment_method": "cash",
                    "discount": bad_discount,
                    "items": [{ "product_id": prod_a, "quantity": 1 }]
                })),
            )
            .await
            .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    for bad_paid in [-1.0, 20_000_000.0] {
        assert_eq!(
            api_call(
                &state,
                "POST",
                "/api/v1/pos/checkout",
                Some(&cash1_token),
                "10.0.34.2",
                Some(json!({
                    "branch_id": b1,
                    "order_type": "takeaway",
                    "payment_method": "cash",
                    "amount_paid": bad_paid,
                    "items": [{ "product_id": prod_a, "quantity": 1 }]
                })),
            )
            .await
            .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    assert_eq!(
        api_call(
            &state,
            "POST",
            "/api/v1/pos/checkout",
            Some(&cash1_token),
            "10.0.34.2",
            Some(json!({
                "branch_id": b1,
                "order_type": "takeaway",
                "payment_method": "cash",
                "items": [{ "product_id": b2_only_prod, "quantity": 1 }]
            })),
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );

    // -------------------------------------------------------------------------
    // 8) Verify Migration 0014 Hot-Path Indexes Exist
    // -------------------------------------------------------------------------
    let expected_indexes = [
        "idx_orders_branch_created",
        "idx_orders_table_active",
        "idx_invoices_branch_status_created",
        "idx_activity_log_created_desc",
        "idx_reservations_table_active",
    ];
    let existing: Vec<String> = sqlx::query_scalar(
        "SELECT indexname FROM pg_indexes WHERE schemaname = 'public' AND indexname = ANY($1)",
    )
    .bind(&expected_indexes[..])
    .fetch_all(&pool)
    .await
    .unwrap();
    for idx in expected_indexes {
        assert!(
            existing.iter().any(|e| e == idx),
            "missing migration 0014 index: {idx}"
        );
    }

    // -------------------------------------------------------------------------
    // Teardown: restore owner settings & remove Stage 34 sessions/users
    // -------------------------------------------------------------------------
    let _ = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        Some(&owner_token),
        "10.0.34.1",
        Some(orig_owner_cfg),
    )
    .await;
    sqlx::query("DELETE FROM table_reservations WHERE table_id = ANY($1)")
        .bind([t1, t2].as_slice())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "DELETE FROM user_sessions
         WHERE user_id IN (SELECT id FROM users WHERE username LIKE 's34_%')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username LIKE 's34_%' AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .unwrap();
}
