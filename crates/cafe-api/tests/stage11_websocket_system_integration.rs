use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::realtime::{execute_ws_rpc, RealtimeEvent, WsRpcRequest};
use cafe_api::{build_api_router, build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::sync::broadcast;
use tokio::time::{timeout, Duration};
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
    body_json(resp).await["token"].as_str().unwrap().to_string()
}

async fn recv_matching_event(
    rx: &mut broadcast::Receiver<RealtimeEvent>,
    expected_event: &str,
) -> RealtimeEvent {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let ev = timeout(remaining, rx.recv())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for WS event `{expected_event}`"))
            .expect("realtime channel open");
        if ev.event == expected_event {
            return ev;
        }
    }
}

#[tokio::test]
async fn stage11_full_system_websocket_rpc_and_realtime_sync() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 11 WebSocket integration test");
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

    let staff_defs = [
        (
            "stage11_cashier",
            "cashPass#11",
            "cashier",
            "Stage11 Cashier",
            "s11_cash@example.com",
        ),
        (
            "stage11_waiter",
            "waitPass#11",
            "waiter",
            "Stage11 Waiter",
            "s11_wait@example.com",
        ),
        (
            "stage11_barista",
            "barPass#11",
            "employee",
            "Stage11 Barista",
            "s11_bar@example.com",
        ),
    ];
    for (uname, pass, role, name, email) in staff_defs {
        let p_hash = hash_password(pass).unwrap();
        sqlx::query(
            "INSERT INTO users (username, password, role, branch_id, name, email)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (username) WHERE deleted_at IS NULL
             DO UPDATE SET password = EXCLUDED.password, role = EXCLUDED.role, branch_id = EXCLUDED.branch_id, name = EXCLUDED.name, email = EXCLUDED.email",
        )
        .bind(uname)
        .bind(&p_hash)
        .bind(role)
        .bind(seed.main_branch_id)
        .bind(name)
        .bind(email)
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
    let api_router = build_api_router(state.clone());

    let owner_token = login_as(&state, "admin", "admin123", "10.0.11.1").await;
    let cashier_token = login_as(&state, "stage11_cashier", "cashPass#11", "10.0.11.2").await;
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
    let waiter_token = login_as(&state, "stage11_waiter", "waitPass#11", "10.0.11.3").await;
    let barista_token = login_as(&state, "stage11_barista", "barPass#11", "10.0.11.4").await;

    // 1. /ws/app authentication & branch-scope guards
    let unauth_ws = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/ws/app")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_ws.status(), StatusCode::UNAUTHORIZED);

    let wrong_branch_ws = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/ws/app?branch_id={}&token={waiter_token}",
                    seed.main_branch_id + 9999
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_branch_ws.status(), StatusCode::FORBIDDEN);

    // 2. Invalid WS RPC path rejected cleanly with 400
    let bad_rpc = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "bad-1".to_string(),
            method: "GET".to_string(),
            path: "/not-api/health".to_string(),
            body: None,
        },
    )
    .await;
    assert_eq!(bad_rpc.status, 400);
    assert_eq!(bad_rpc.body["error"], "invalid_ws_rpc");

    // Subscribe across global, owner all-branches firehose, and main branch
    let mut global_rx = state.realtime.subscribe_global();
    let mut all_branches_rx = state.realtime.subscribe_all_branches();
    let mut branch_rx = state.realtime.subscribe(seed.main_branch_id).await;

    // 3. Owner Admin CRUD flows over WebSocket RPC -> live broadcasts
    let cat_res = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "ws-cat-1".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/owner/categories".to_string(),
            body: Some(json!({
                "name": "WS Specialty",
                "name_ar": "مختصة عبر WebSocket",
                "name_en": "WS Specialty",
                "availability": true,
                "branch_ids": [seed.main_branch_id]
            })),
        },
    )
    .await;
    assert_eq!(cat_res.status, 201);
    let cat_id = cat_res.body["id"].as_i64().unwrap();
    assert_eq!(
        recv_matching_event(&mut global_rx, "catalog_updated")
            .await
            .branch_id,
        0
    );
    assert_eq!(
        recv_matching_event(&mut branch_rx, "catalog_updated")
            .await
            .entity_id,
        cat_id
    );

    let prod_res = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "ws-prod-1".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/owner/products".to_string(),
            body: Some(json!({
                "name": "WS Pour Over",
                "category_id": cat_id,
                "price": "45.00",
                "use_variants": false,
                "availability": true,
                "branch_ids": [seed.main_branch_id],
                "variants": []
            })),
        },
    )
    .await;
    assert_eq!(prod_res.status, 201);
    let prod_id = prod_res.body["id"].as_i64().unwrap();
    let var_id = prod_res.body["variants"][0]["id"].as_i64().unwrap();
    let _ = recv_matching_event(&mut global_rx, "catalog_updated").await;

    let inv_res = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "ws-inv-1".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/manager/inventory/adjust".to_string(),
            body: Some(json!({
                "branch_id": seed.main_branch_id,
                "variant_id": var_id,
                "mode": "add",
                "amount": 20,
                "notes": "WS Initial Stock"
            })),
        },
    )
    .await;
    assert_eq!(inv_res.status, 200);
    assert_eq!(
        recv_matching_event(&mut branch_rx, "inventory_updated")
            .await
            .entity_id,
        var_id
    );

    let set_res = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "ws-set-1".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/owner/settings".to_string(),
            body: Some(json!({
                "cafe_name": "Injezly WS Realtime Cafe",
                "tax_rate": "14",
                "service_fee_rate": "0",
                "receipt_footer": "WS Live",
                "cafe_logo": "",
                "logo_size": "medium",
                "qr_code_url": "",
                "timezone": "Africa/Cairo",
                "time_format": "12",
                "show_kitchen_buttons": true,
                "show_financial_details": true
            })),
        },
    )
    .await;
    assert_eq!(set_res.status, 200);
    let _ = recv_matching_event(&mut global_rx, "settings_updated").await;

    let cur_res = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "ws-cur-1".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/owner/currencies".to_string(),
            body: Some(json!({
                "name": "WS Dollar",
                "code": "WSD",
                "symbol": "$",
                "exchange_rate": "50.0000"
            })),
        },
    )
    .await;
    assert_eq!(cur_res.status, 201);
    let cur_id = cur_res.body["id"].as_i64().unwrap();
    let _ = recv_matching_event(&mut global_rx, "currency_updated").await;

    let br_res = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "ws-br-1".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/owner/branches".to_string(),
            body: Some(json!({
                "name": "WS Live Branch",
                "address": "Cairo Downtown",
                "phone": "01000000011"
            })),
        },
    )
    .await;
    assert_eq!(br_res.status, 201);
    let br_id = br_res.body["id"].as_i64().unwrap();
    assert_eq!(
        recv_matching_event(&mut global_rx, "branch_updated")
            .await
            .entity_id,
        br_id
    );

    // 4. Profile update via WebSocket RPC broadcasts profile_updated globally
    let prof_res = execute_ws_rpc(
        api_router.clone(),
        &waiter_token,
        WsRpcRequest {
            id: "ws-prof-1".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/auth/profile".to_string(),
            body: Some(json!({
                "name": "Stage11 Waiter Updated",
                "email": "s11_wait@example.com",
                "phone": "01011112222"
            })),
        },
    )
    .await;
    assert_eq!(prof_res.status, 200);
    assert_eq!(
        recv_matching_event(&mut global_rx, "profile_updated")
            .await
            .status
            .as_deref(),
        Some("updated")
    );

    // 5. Waiter/Cashier POS flow via WebSocket RPC -> all-branches firehose receives live events
    let create_ord = execute_ws_rpc(
        api_router.clone(),
        &cashier_token,
        WsRpcRequest {
            id: "ws-ord-1".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/pos/orders".to_string(),
            body: Some(json!({
                "order_type": "takeaway",
                "notes": "WS Order Note",
                "items": [{ "product_id": prod_id, "variant_id": var_id, "quantity": 1 }]
            })),
        },
    )
    .await;
    assert_eq!(create_ord.status, 201);
    let ord_id = create_ord.body["id"].as_i64().unwrap();
    assert_eq!(
        recv_matching_event(&mut all_branches_rx, "order_created")
            .await
            .entity_id,
        ord_id
    );

    // 6. RBAC parity over WebSocket RPC: Barista gets 403 on status mutation
    let barista_forbidden = execute_ws_rpc(
        api_router.clone(),
        &barista_token,
        WsRpcRequest {
            id: "ws-bar-403".to_string(),
            method: "POST".to_string(),
            path: format!("/api/v1/orders/{ord_id}/status"),
            body: Some(json!({ "status": "ready" })),
        },
    )
    .await;
    assert_eq!(barista_forbidden.status, 403);

    // 7. Cashier direct checkout via WebSocket RPC -> emits order_paid & inventory_updated
    let checkout_res = execute_ws_rpc(
        api_router.clone(),
        &cashier_token,
        WsRpcRequest {
            id: "ws-chk-1".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/pos/checkout".to_string(),
            body: Some(json!({
                "order_type": "takeaway",
                "payment_method": "cash",
                "items": [{ "product_id": prod_id, "variant_id": var_id, "quantity": 1 }]
            })),
        },
    )
    .await;
    assert_eq!(checkout_res.status, 201);
    let _ = recv_matching_event(&mut all_branches_rx, "order_paid").await;
    let _ = recv_matching_event(&mut branch_rx, "inventory_updated").await;

    // 8. Owner cleans up created test currency/branch/product/category via WS RPC
    let del_br = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "ws-del-br".to_string(),
            method: "POST".to_string(),
            path: format!("/api/v1/owner/branches/{br_id}/delete"),
            body: None,
        },
    )
    .await;
    assert_eq!(del_br.status, 200);
    assert_eq!(
        recv_matching_event(&mut global_rx, "branch_updated")
            .await
            .status
            .as_deref(),
        Some("deleted")
    );

    let _ = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "ws-del-cur".to_string(),
            method: "POST".to_string(),
            path: format!("/api/v1/owner/currencies/{cur_id}/delete"),
            body: None,
        },
    )
    .await;
    let _ = execute_ws_rpc(
        api_router.clone(),
        &owner_token,
        WsRpcRequest {
            id: "ws-del-prod".to_string(),
            method: "POST".to_string(),
            path: format!("/api/v1/owner/products/{prod_id}/delete"),
            body: None,
        },
    )
    .await;
    let _ = execute_ws_rpc(
        api_router,
        &owner_token,
        WsRpcRequest {
            id: "ws-del-cat".to_string(),
            method: "POST".to_string(),
            path: format!("/api/v1/owner/categories/{cat_id}/delete"),
            body: None,
        },
    )
    .await;
}
