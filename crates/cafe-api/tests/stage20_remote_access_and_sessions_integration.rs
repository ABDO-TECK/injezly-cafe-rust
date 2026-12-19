use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::realtime::{execute_ws_rpc_with_ip, WsRpcRequest};
use cafe_api::{build_api_router, build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use tower::ServiceExt;

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

async fn api_call_from_ip(
    state: &AppState,
    method: &str,
    uri: &str,
    token: &str,
    ip: &str,
    payload: Option<Value>,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .header("x-forwarded-for", ip);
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

async fn login_attempt(
    state: &AppState,
    username: &str,
    password: &str,
    ip: &str,
) -> axum::response::Response {
    build_router(state.clone(), None)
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
        .unwrap()
}

#[tokio::test]
async fn stage20_remote_access_role_guards_read_only_and_sessions() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 20 integration test");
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

    let staff_hash = hash_password("passWord#20").unwrap();
    for (username, email, name, role) in [
        (
            "stage20_mgr",
            "s20_mgr@example.com",
            "Stage20 Manager",
            "branch_manager",
        ),
        (
            "stage20_cashier",
            "s20_cashier@example.com",
            "Stage20 Cashier",
            "cashier",
        ),
    ] {
        sqlx::query(
            "INSERT INTO users (username, email, password, name, role, branch_id)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (username) WHERE deleted_at IS NULL
             DO UPDATE SET password = EXCLUDED.password, role = EXCLUDED.role, branch_id = EXCLUDED.branch_id",
        )
        .bind(username)
        .bind(email)
        .bind(&staff_hash)
        .bind(name)
        .bind(role)
        .bind(seed.main_branch_id)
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

    // Ensure baseline remote access policy is off
    sqlx::query(
        "DELETE FROM system_settings
         WHERE setting_key IN (
           'remote_access_enabled',
           'remote_allow_branch_manager',
           'remote_read_only',
           'remote_custom_cidrs'
         )",
    )
    .execute(&pool)
    .await
    .unwrap();

    // 1. Disabled by default: remote Tailscale login denied, local LAN login allowed
    let disabled_remote = login_attempt(&state, "admin", "admin123", "100.64.10.5").await;
    assert_eq!(disabled_remote.status(), StatusCode::FORBIDDEN);

    let local_login = login_attempt(&state, "admin", "admin123", "192.168.1.25").await;
    assert_eq!(local_login.status(), StatusCode::OK);
    let owner_local_token = body_json(local_login).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    let me_local = body_json(
        api_call_from_ip(
            &state,
            "GET",
            "/api/v1/auth/me",
            &owner_local_token,
            "192.168.1.25",
            None,
        )
        .await,
    )
    .await;
    assert_eq!(me_local["access_mode"], "local");
    assert_eq!(me_local["remote_read_only"], false);

    // 2. Enable remote access for Owner only
    let enable_owner_only = api_call_from_ip(
        &state,
        "POST",
        "/api/v1/owner/remote-access",
        &owner_local_token,
        "192.168.1.25",
        Some(json!({
            "remote_access_enabled": true,
            "remote_allow_branch_manager": false,
            "remote_read_only": false,
            "remote_custom_cidrs": ""
        })),
    )
    .await;
    assert_eq!(enable_owner_only.status(), StatusCode::OK);

    let owner_remote_login = login_attempt(&state, "admin", "admin123", "100.64.10.5").await;
    assert_eq!(owner_remote_login.status(), StatusCode::OK);
    let owner_remote_token = body_json(owner_remote_login).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    let me_remote = body_json(
        api_call_from_ip(
            &state,
            "GET",
            "/api/v1/auth/me",
            &owner_remote_token,
            "100.64.10.5",
            None,
        )
        .await,
    )
    .await;
    assert_eq!(me_remote["access_mode"], "remote");
    assert_eq!(me_remote["remote_read_only"], false);

    let mgr_denied = login_attempt(&state, "stage20_mgr", "passWord#20", "100.64.10.6").await;
    assert_eq!(mgr_denied.status(), StatusCode::FORBIDDEN);

    let cashier_denied =
        login_attempt(&state, "stage20_cashier", "passWord#20", "100.64.10.7").await;
    assert_eq!(cashier_denied.status(), StatusCode::FORBIDDEN);

    let denied_logged: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM activity_log
            WHERE action = 'محاولة دخول عن بُعد مرفوضة'
              AND ip_address = '100.64.10.7'
        )",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(denied_logged);

    // 3. Allow Branch Manager remotely while keeping Cashier restricted to LAN
    let allow_mgr = api_call_from_ip(
        &state,
        "POST",
        "/api/v1/owner/remote-access",
        &owner_local_token,
        "192.168.1.25",
        Some(json!({
            "remote_access_enabled": true,
            "remote_allow_branch_manager": true,
            "remote_read_only": false,
            "remote_custom_cidrs": ""
        })),
    )
    .await;
    assert_eq!(allow_mgr.status(), StatusCode::OK);

    let mgr_remote_login = login_attempt(&state, "stage20_mgr", "passWord#20", "100.64.10.6").await;
    assert_eq!(mgr_remote_login.status(), StatusCode::OK);
    let mgr_remote_token = body_json(mgr_remote_login).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    let mgr_ov = api_call_from_ip(
        &state,
        "GET",
        "/api/v1/manager/overview",
        &mgr_remote_token,
        "100.64.10.6",
        None,
    )
    .await;
    assert_eq!(mgr_ov.status(), StatusCode::OK);

    let cashier_still_denied =
        login_attempt(&state, "stage20_cashier", "passWord#20", "100.64.10.7").await;
    assert_eq!(cashier_still_denied.status(), StatusCode::FORBIDDEN);

    let cashier_local_login =
        login_attempt(&state, "stage20_cashier", "passWord#20", "192.168.1.30").await;
    assert_eq!(cashier_local_login.status(), StatusCode::OK);
    let cashier_local_token = body_json(cashier_local_login).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    let cashier_token_from_remote = api_call_from_ip(
        &state,
        "GET",
        "/api/v1/auth/me",
        &cashier_local_token,
        "100.64.10.7",
        None,
    )
    .await;
    assert_eq!(cashier_token_from_remote.status(), StatusCode::FORBIDDEN);

    // 4. Read-only mode blocks HTTP & WebSocket RPC mutations from remote while local still works
    let enable_ro = api_call_from_ip(
        &state,
        "POST",
        "/api/v1/owner/remote-access",
        &owner_local_token,
        "192.168.1.25",
        Some(json!({
            "remote_access_enabled": true,
            "remote_allow_branch_manager": true,
            "remote_read_only": true,
            "remote_custom_cidrs": ""
        })),
    )
    .await;
    assert_eq!(enable_ro.status(), StatusCode::OK);

    let remote_get_ok = api_call_from_ip(
        &state,
        "GET",
        "/api/v1/owner/overview",
        &owner_remote_token,
        "100.64.10.5",
        None,
    )
    .await;
    assert_eq!(remote_get_ok.status(), StatusCode::OK);

    let me_ro = body_json(
        api_call_from_ip(
            &state,
            "GET",
            "/api/v1/auth/me",
            &owner_remote_token,
            "100.64.10.5",
            None,
        )
        .await,
    )
    .await;
    assert_eq!(me_ro["remote_read_only"], true);

    let remote_post_blocked = api_call_from_ip(
        &state,
        "POST",
        "/api/v1/owner/remote-access",
        &owner_remote_token,
        "100.64.10.5",
        Some(json!({
            "remote_access_enabled": true,
            "remote_allow_branch_manager": false,
            "remote_read_only": false,
            "remote_custom_cidrs": ""
        })),
    )
    .await;
    assert_eq!(remote_post_blocked.status(), StatusCode::FORBIDDEN);

    let ws_rpc_blocked = execute_ws_rpc_with_ip(
        build_api_router(state.clone()),
        &owner_remote_token,
        WsRpcRequest {
            id: "s20-ro".to_string(),
            method: "POST".to_string(),
            path: "/api/v1/owner/remote-access".to_string(),
            body: Some(json!({
                "remote_access_enabled": true,
                "remote_allow_branch_manager": false,
                "remote_read_only": false,
                "remote_custom_cidrs": ""
            })),
        },
        Some(IpAddr::V4(Ipv4Addr::new(100, 64, 10, 5))),
    )
    .await;
    assert_eq!(ws_rpc_blocked.status, 403);

    // 5. Custom VPN CIDR validation and ZeroTier classification
    for bad_cidr in ["not-a-cidr", "0.0.0.0/0"] {
        let bad_resp = api_call_from_ip(
            &state,
            "POST",
            "/api/v1/owner/remote-access",
            &owner_local_token,
            "192.168.1.25",
            Some(json!({
                "remote_access_enabled": true,
                "remote_allow_branch_manager": true,
                "remote_read_only": false,
                "remote_custom_cidrs": bad_cidr
            })),
        )
        .await;
        assert_eq!(bad_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    let zt_ok = api_call_from_ip(
        &state,
        "POST",
        "/api/v1/owner/remote-access",
        &owner_local_token,
        "192.168.1.25",
        Some(json!({
            "remote_access_enabled": true,
            "remote_allow_branch_manager": true,
            "remote_read_only": false,
            "remote_custom_cidrs": "10.147.20.0/24"
        })),
    )
    .await;
    assert_eq!(zt_ok.status(), StatusCode::OK);

    let me_zt = body_json(
        api_call_from_ip(
            &state,
            "GET",
            "/api/v1/auth/me",
            &owner_remote_token,
            "10.147.20.15",
            None,
        )
        .await,
    )
    .await;
    assert_eq!(me_zt["access_mode"], "remote");

    let cashier_zt_denied =
        login_attempt(&state, "stage20_cashier", "passWord#20", "10.147.20.15").await;
    assert_eq!(cashier_zt_denied.status(), StatusCode::FORBIDDEN);

    // 6. Active Sessions listing and remote session revocation
    let overview_resp = api_call_from_ip(
        &state,
        "GET",
        "/api/v1/owner/remote-access",
        &owner_local_token,
        "192.168.1.25",
        None,
    )
    .await;
    assert_eq!(overview_resp.status(), StatusCode::OK);
    let overview_json = body_json(overview_resp).await;
    let sessions = overview_json["sessions"].as_array().unwrap();
    assert!(sessions.iter().any(|s| s["is_current"] == true));
    assert!(sessions.iter().any(|s| s["is_remote"] == true));

    let revoke_resp = api_call_from_ip(
        &state,
        "POST",
        "/api/v1/owner/sessions/revoke-remote",
        &owner_local_token,
        "192.168.1.25",
        None,
    )
    .await;
    assert_eq!(revoke_resp.status(), StatusCode::OK);
    assert!(
        body_json(revoke_resp).await["revoked_count"]
            .as_u64()
            .unwrap()
            >= 2
    );

    let after_revoke = api_call_from_ip(
        &state,
        "GET",
        "/api/v1/auth/me",
        &owner_remote_token,
        "100.64.10.5",
        None,
    )
    .await;
    assert_eq!(after_revoke.status(), StatusCode::UNAUTHORIZED);

    // 7. Anti-spoofing: non-loopback ConnectInfo beats spoofed X-Forwarded-For: 127.0.0.1
    let mut spoof_req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", "127.0.0.1")
        .body(Body::from(
            json!({ "username": "stage20_cashier", "password": "passWord#20" }).to_string(),
        ))
        .unwrap();
    let remote_sock = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(100, 64, 10, 9)), 55555);
    spoof_req.extensions_mut().insert(ConnectInfo(remote_sock));
    let spoof_resp = build_router(state.clone(), None)
        .oneshot(spoof_req)
        .await
        .unwrap();
    assert_eq!(spoof_resp.status(), StatusCode::FORBIDDEN);

    // Reset baseline remote access policy cleanly
    let reset_resp = api_call_from_ip(
        &state,
        "POST",
        "/api/v1/owner/remote-access",
        &owner_local_token,
        "192.168.1.25",
        Some(json!({
            "remote_access_enabled": false,
            "remote_allow_branch_manager": false,
            "remote_read_only": false,
            "remote_custom_cidrs": ""
        })),
    )
    .await;
    assert_eq!(reset_resp.status(), StatusCode::OK);
}
