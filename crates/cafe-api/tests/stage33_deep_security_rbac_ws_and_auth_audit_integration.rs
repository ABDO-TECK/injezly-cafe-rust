use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::realtime::{execute_ws_rpc, execute_ws_rpc_with_ip, WsRpcRequest};
use cafe_api::{build_api_router, build_router, AppState};
use cafe_db::{auth_repo::is_session_token_valid, run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::license::{
    generate_ed25519_keypair, sign_license_payload, unix_to_utc, utc_to_day_index, LicensePlan,
};
use cafe_security::password::hash_password;
use cafe_security::tokens::hash_session_token;
use chrono::Utc;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use tokio::task::JoinSet;
use tokio::time::{timeout, Duration};
use tower::ServiceExt;

struct EnvGuard {
    key: &'static str,
    prev: Option<String>,
}

impl EnvGuard {
    fn set(key: &'static str, value: &str) -> Self {
        let prev = std::env::var(key).ok();
        std::env::set_var(key, value);
        Self { key, prev }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match &self.prev {
            Some(v) => std::env::set_var(self.key, v),
            None => std::env::remove_var(self.key),
        }
    }
}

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

async fn create_test_user(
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
        "10.0.33.1",
        Some(json!({
            "username": username,
            "password": "passWord#33",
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

#[tokio::test]
async fn stage33_deep_security_rbac_ws_and_auth_audit() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 33 integration test");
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
         WHERE setting_key IN (
           'last_valid_time',
           'remote_access_enabled',
           'remote_allow_branch_manager',
           'remote_read_only',
           'remote_custom_cidrs'
         )",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username LIKE 's33_%' AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.38",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.0.33.1").await;

    let branch2_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/branches",
        Some(&owner_token),
        "10.0.33.1",
        Some(json!({
            "name": "Stage33 Branch Two",
            "address": "Audit Ave",
            "phone": "01033000002"
        })),
    )
    .await;
    assert_eq!(branch2_resp.status(), StatusCode::CREATED);
    let branch2_id = body_json(branch2_resp).await["id"].as_i64().unwrap();

    let _mgr1_id = create_test_user(
        &state,
        &owner_token,
        "s33_mgr1",
        "branch_manager",
        "S33 Mgr 1",
        branch_id,
    )
    .await;
    let _cash1_id = create_test_user(
        &state,
        &owner_token,
        "s33_cashier1",
        "cashier",
        "S33 Cashier 1",
        branch_id,
    )
    .await;
    let _wait1_id = create_test_user(
        &state,
        &owner_token,
        "s33_waiter1",
        "waiter",
        "S33 Waiter 1",
        branch_id,
    )
    .await;
    let _bar1_id = create_test_user(
        &state,
        &owner_token,
        "s33_barista1",
        "employee",
        "S33 Barista 1",
        branch_id,
    )
    .await;
    let _mgr2_id = create_test_user(
        &state,
        &owner_token,
        "s33_mgr2",
        "branch_manager",
        "S33 Mgr 2",
        branch2_id,
    )
    .await;
    let _cash2_id = create_test_user(
        &state,
        &owner_token,
        "s33_cashier2",
        "cashier",
        "S33 Cashier 2",
        branch2_id,
    )
    .await;
    let _wait2_id = create_test_user(
        &state,
        &owner_token,
        "s33_waiter2",
        "waiter",
        "S33 Waiter 2",
        branch2_id,
    )
    .await;
    let _rate_user_id = create_test_user(
        &state,
        &owner_token,
        "s33_rate_user",
        "waiter",
        "S33 Rate User",
        branch_id,
    )
    .await;
    let pw_user_id = create_test_user(
        &state,
        &owner_token,
        "s33_pw_user",
        "waiter",
        "S33 Pw User",
        branch_id,
    )
    .await;
    let staff_del_id = create_test_user(
        &state,
        &owner_token,
        "s33_staff_del",
        "waiter",
        "S33 Staff Del",
        branch_id,
    )
    .await;
    let role_user_id = create_test_user(
        &state,
        &owner_token,
        "s33_role_user",
        "waiter",
        "S33 Role User",
        branch_id,
    )
    .await;

    let mgr1_token = login_as(&state, "s33_mgr1", "passWord#33", "10.0.33.2").await;
    let cash1_token = login_as(&state, "s33_cashier1", "passWord#33", "10.0.33.3").await;
    let wait1_token = login_as(&state, "s33_waiter1", "passWord#33", "10.0.33.4").await;
    let bar1_token = login_as(&state, "s33_barista1", "passWord#33", "10.0.33.5").await;
    let mgr2_token = login_as(&state, "s33_mgr2", "passWord#33", "10.0.33.6").await;
    let cash2_token = login_as(&state, "s33_cashier2", "passWord#33", "10.0.33.7").await;
    let wait2_token = login_as(&state, "s33_waiter2", "passWord#33", "10.0.33.8").await;

    // -------------------------------------------------------------------------
    // 1) 5-Role RBAC Matrix, Cross-Branch IDOR & Least-Privilege node-info
    // -------------------------------------------------------------------------
    for (role_label, tok) in [("waiter", &wait1_token), ("barista", &bar1_token)] {
        for (method, path) in [
            ("GET", "/api/v1/pos/invoices"),
            ("POST", "/api/v1/pos/checkout"),
            ("GET", "/api/v1/printers"),
            ("GET", "/api/v1/manager/overview"),
            ("GET", "/api/v1/owner/overview"),
            ("GET", "/api/v1/diagnostics/reports"),
            ("GET", "/api/v1/backups/list"),
        ] {
            let body = if path == "/api/v1/pos/checkout" {
                Some(json!({
                    "branch_id": branch_id,
                    "order_type": "takeaway",
                    "payment_method": "cash",
                    "items": []
                }))
            } else {
                None
            };
            let resp = api_call(&state, method, path, Some(tok), "10.0.33.20", body).await;
            assert_eq!(
                resp.status(),
                StatusCode::FORBIDDEN,
                "expected 403 for {role_label} on {method} {path}"
            );
        }
    }

    for path in [
        "/api/v1/manager/overview",
        "/api/v1/owner/overview",
        "/api/v1/diagnostics/bundle",
        "/api/v1/backups/list",
    ] {
        let resp = api_call(&state, "GET", path, Some(&cash1_token), "10.0.33.21", None).await;
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "expected 403 for cashier on {path}"
        );
    }

    for (method, path) in [
        ("GET", "/api/v1/owner/overview"),
        ("GET", "/api/v1/owner/updates/config"),
        ("GET", "/api/v1/owner/backups"),
        ("POST", "/api/v1/owner/database/reset"),
    ] {
        let body = if path == "/api/v1/owner/database/reset" {
            Some(json!({
                "password": "dummy",
                "confirmation_text": "RESET",
                "seed_sample_menu": false
            }))
        } else {
            None
        };
        let resp = api_call(&state, method, path, Some(&mgr1_token), "10.0.33.22", body).await;
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "expected 403 for manager on {method} {path}"
        );
    }

    // Cross-branch IDOR checks
    for (label, tok) in [
        ("mgr2", &mgr2_token),
        ("cashier2", &cash2_token),
        ("waiter2", &wait2_token),
    ] {
        for uri in [
            format!("/api/v1/pos/orders?branch_id={branch_id}"),
            format!("/api/v1/approvals?branch_id={branch_id}"),
            format!("/api/v1/floor/tables?branch_id={branch_id}"),
            format!("/api/v1/floor/reservations?branch_id={branch_id}"),
            format!("/ws/branch?branch_id={branch_id}&token={tok}"),
            format!("/ws/app?branch_id={branch_id}&token={tok}"),
        ] {
            let resp = api_call(&state, "GET", &uri, Some(tok), "10.0.33.23", None).await;
            assert_eq!(
                resp.status(),
                StatusCode::FORBIDDEN,
                "expected 403 cross-branch block for {label} on {uri}"
            );
        }
    }

    for uri in [
        format!("/api/v1/pos/invoices?branch_id={branch_id}"),
        format!("/api/v1/pos/shifts?branch_id={branch_id}"),
        format!("/api/v1/printers?branch_id={branch_id}"),
    ] {
        let resp = api_call(&state, "GET", &uri, Some(&cash2_token), "10.0.33.24", None).await;
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "expected 403 cross-branch block for cashier2 on {uri}"
        );
    }

    let diag_idor = api_call(
        &state,
        "GET",
        &format!("/api/v1/diagnostics/reports?branch_id={branch_id}"),
        Some(&mgr2_token),
        "10.0.33.24",
        None,
    )
    .await;
    assert_eq!(diag_idor.status(), StatusCode::FORBIDDEN);

    // Least-privilege backup_dir exposure in node-info
    for (label, tok, expect_non_empty) in [
        ("owner", &owner_token, true),
        ("manager", &mgr1_token, true),
        ("cashier", &cash1_token, false),
        ("waiter", &wait1_token, false),
        ("barista", &bar1_token, false),
    ] {
        let resp = api_call(
            &state,
            "GET",
            "/api/v1/system/node-info",
            Some(tok),
            "10.0.33.25",
            None,
        )
        .await;
        assert_eq!(resp.status(), StatusCode::OK);
        let dir = body_json(resp).await["backup_dir"]
            .as_str()
            .unwrap_or("")
            .to_string();
        assert_eq!(
            !dir.is_empty(),
            expect_non_empty,
            "unexpected backup_dir exposure for {label}: {dir:?}"
        );
    }

    // -------------------------------------------------------------------------
    // 2) Database License Tampering Detection (Production Mode)
    // -------------------------------------------------------------------------
    {
        sqlx::query("DELETE FROM used_license_keys")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM license_trial_state")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM system_activations")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
            .execute(&pool)
            .await
            .unwrap();

        let _cpu_guard = EnvGuard::set("INJEZLY_HW_CPU", "STAGE33-CPU-AUDIT");
        let _hdd_guard = EnvGuard::set("INJEZLY_HW_HDD", "STAGE33-INST-VOL|STAGE33-DATA-VOL");

        let temp_data_dir =
            std::env::temp_dir().join(format!("injezly_stage33_lic_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_data_dir);
        std::fs::create_dir_all(&temp_data_dir).unwrap();

        let (sk, pk) = generate_ed25519_keypair();
        let prod_state = AppState::new(
            Some(pool.clone()),
            "0.2.0-beta.38",
            "INJEZLY_CAFE_2024".to_string(),
            true,
        )
        .with_data_dir(temp_data_dir.clone())
        .with_external_anchors(true)
        .with_license_public_key(pk);

        let now_ts = Utc::now().timestamp() + 120;
        {
            let mut g = prod_state.clock_runtime.write().await;
            g.boot_wall_unix = now_ts;
            g.test_now_unix_override = Some(now_ts);
        }
        let today_idx = utc_to_day_index(unix_to_utc(now_ts));

        let init_act = api_call(
            &prod_state,
            "GET",
            "/api/v1/system/activation",
            None,
            "127.0.0.1",
            None,
        )
        .await;
        assert_eq!(init_act.status(), StatusCode::OK);
        let mc = body_json(init_act).await["machine_code"]
            .as_str()
            .unwrap()
            .to_string();

        // Activate valid 1-month key #1
        let k1 = sign_license_payload(&sk, &mc, LicensePlan::Month1, 30, today_idx, 91_001);
        let act1 = api_call(
            &prod_state,
            "POST",
            "/api/v1/system/activation",
            None,
            "127.0.0.1",
            Some(json!({ "serial_key": k1 })),
        )
        .await;
        assert_eq!(act1.status(), StatusCode::OK);

        // Tamper A: Escalate paid 1m row to lifetime with NULL expiry in PostgreSQL
        sqlx::query(
            "UPDATE system_activations
             SET license_mode = 'lifetime', plan_code = 'lifetime', expires_at = NULL
             WHERE is_activated = TRUE",
        )
        .execute(&pool)
        .await
        .unwrap();
        let tampered_a = body_json(
            api_call(
                &prod_state,
                "GET",
                "/api/v1/system/activation",
                None,
                "127.0.0.1",
                None,
            )
            .await,
        )
        .await;
        assert_eq!(tampered_a["activated"], false);
        assert_eq!(tampered_a["license_mode"], "tampered");

        // Activate valid 1-month key #2 and test Tamper B: inflate expires_at +500d
        let k2 = sign_license_payload(&sk, &mc, LicensePlan::Month1, 30, today_idx, 91_002);
        let act2 = api_call(
            &prod_state,
            "POST",
            "/api/v1/system/activation",
            None,
            "127.0.0.1",
            Some(json!({ "serial_key": k2 })),
        )
        .await;
        assert_eq!(act2.status(), StatusCode::OK);
        sqlx::query(
            "UPDATE system_activations
             SET expires_at = NOW() + INTERVAL '500 days'
             WHERE is_activated = TRUE",
        )
        .execute(&pool)
        .await
        .unwrap();
        let tampered_b = body_json(
            api_call(
                &prod_state,
                "GET",
                "/api/v1/system/activation",
                None,
                "127.0.0.1",
                None,
            )
            .await,
        )
        .await;
        assert_eq!(tampered_b["activated"], false);
        assert_eq!(tampered_b["license_mode"], "tampered");

        // Activate valid 1-month key #3 and test Tamper C: corrupt signature bytes
        let k3 = sign_license_payload(&sk, &mc, LicensePlan::Month1, 30, today_idx, 91_003);
        let act3 = api_call(
            &prod_state,
            "POST",
            "/api/v1/system/activation",
            None,
            "127.0.0.1",
            Some(json!({ "serial_key": k3 })),
        )
        .await;
        assert_eq!(act3.status(), StatusCode::OK);
        let mut corrupted = k3.clone();
        let flip_idx = corrupted
            .char_indices()
            .filter(|&(_, c)| c != '-')
            .nth_back(1)
            .unwrap()
            .0;
        let orig_ch = corrupted.as_bytes()[flip_idx] as char;
        corrupted.replace_range(flip_idx..=flip_idx, if orig_ch == 'A' { "B" } else { "A" });
        sqlx::query("UPDATE system_activations SET serial_key = $1 WHERE is_activated = TRUE")
            .bind(&corrupted)
            .execute(&pool)
            .await
            .unwrap();
        let tampered_c = body_json(
            api_call(
                &prod_state,
                "GET",
                "/api/v1/system/activation",
                None,
                "127.0.0.1",
                None,
            )
            .await,
        )
        .await;
        assert_eq!(tampered_c["activated"], false);
        assert_eq!(tampered_c["license_mode"], "tampered");

        drop(_cpu_guard);
        drop(_hdd_guard);
        let _ = std::fs::remove_dir_all(&temp_data_dir);

        sqlx::query("DELETE FROM used_license_keys")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM license_trial_state")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM system_activations")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
            .execute(&pool)
            .await
            .unwrap();

        let real_fp = read_hardware_fingerprint();
        let real_serial =
            generate_serial(&real_fp.processor_id, &real_fp.hdd_id, "INJEZLY_CAFE_2024");
        system_repo::activate_system(
            &pool,
            &real_serial,
            &real_fp.processor_id,
            &real_fp.hdd_id,
        )
        .await
        .unwrap();
        *state.hw_cache.write().await = None;
    }

    // -------------------------------------------------------------------------
    // 3) Brute-Force Rate Limiting & Remote Activation Guard
    // -------------------------------------------------------------------------
    for attempt in 1..=5 {
        let resp = api_call(
            &state,
            "POST",
            "/api/v1/pos/verify-manager",
            Some(&cash1_token),
            "10.0.33.30",
            Some(json!({
                "username": "s33_mgr1",
                "password": format!("wrong-{attempt}"),
                "action": "discount"
            })),
        )
        .await;
        assert_eq!(
            resp.status(),
            StatusCode::UNAUTHORIZED,
            "attempt {attempt} should be 401"
        );
    }
    let mgr_blocked = api_call(
        &state,
        "POST",
        "/api/v1/pos/verify-manager",
        Some(&cash1_token),
        "10.0.33.30",
        Some(json!({
            "username": "s33_mgr1",
            "password": "passWord#33",
            "action": "discount"
        })),
    )
    .await;
    assert_eq!(mgr_blocked.status(), StatusCode::TOO_MANY_REQUESTS);

    let rate_user_token = login_as(&state, "s33_rate_user", "passWord#33", "10.0.33.31").await;
    for attempt in 1..=5 {
        let resp = api_call(
            &state,
            "POST",
            "/api/v1/auth/change-password",
            Some(&rate_user_token),
            "10.0.33.31",
            Some(json!({
                "current_password": format!("wrong-{attempt}"),
                "new_password": "newPass#33"
            })),
        )
        .await;
        assert_eq!(
            resp.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "change-password attempt {attempt} should be 422"
        );
    }
    let chpw_blocked = api_call(
        &state,
        "POST",
        "/api/v1/auth/change-password",
        Some(&rate_user_token),
        "10.0.33.31",
        Some(json!({
            "current_password": "passWord#33",
            "new_password": "newPass#33"
        })),
    )
    .await;
    assert_eq!(chpw_blocked.status(), StatusCode::TOO_MANY_REQUESTS);

    let remote_act = api_call(
        &state,
        "POST",
        "/api/v1/system/activation",
        None,
        "100.64.55.9",
        Some(json!({ "serial_key": "INVALID-REMOTE" })),
    )
    .await;
    assert_eq!(remote_act.status(), StatusCode::FORBIDDEN);

    for attempt in 1..=5 {
        let resp = api_call(
            &state,
            "POST",
            "/api/v1/system/activation",
            None,
            "10.0.33.88",
            Some(json!({ "serial_key": format!("BAD-KEY-{attempt}") })),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
    let act_blocked = api_call(
        &state,
        "POST",
        "/api/v1/system/activation",
        None,
        "10.0.33.88",
        Some(json!({ "serial_key": "BAD-KEY-6" })),
    )
    .await;
    assert_eq!(act_blocked.status(), StatusCode::TOO_MANY_REQUESTS);

    // -------------------------------------------------------------------------
    // 4) Session Revocation Lifecycle & WS Revocation Signal
    // -------------------------------------------------------------------------
    let mut global_rx = state.realtime.subscribe_global();

    let pw_tok_a = login_as(&state, "s33_pw_user", "passWord#33", "10.0.33.40").await;
    let pw_tok_b = login_as(&state, "s33_pw_user", "passWord#33", "10.0.33.41").await;

    let ch_ok = api_call(
        &state,
        "POST",
        "/api/v1/auth/change-password",
        Some(&pw_tok_a),
        "10.0.33.40",
        Some(json!({
            "current_password": "passWord#33",
            "new_password": "changed#33"
        })),
    )
    .await;
    assert_eq!(ch_ok.status(), StatusCode::OK);

    // Receive session_revoked broadcast for pw_user_id
    let mut saw_revoked = false;
    for _ in 0..5 {
        if let Ok(Ok(ev)) = timeout(Duration::from_secs(2), global_rx.recv()).await {
            if ev.event == "session_revoked" && ev.entity_id == pw_user_id {
                saw_revoked = true;
                break;
            }
        }
    }
    assert!(saw_revoked, "expected session_revoked global event");

    let tok_a_me = api_call(
        &state,
        "GET",
        "/api/v1/auth/me",
        Some(&pw_tok_a),
        "10.0.33.40",
        None,
    )
    .await;
    assert_eq!(
        tok_a_me.status(),
        StatusCode::OK,
        "current session must stay active after password change"
    );
    let tok_b_me = api_call(
        &state,
        "GET",
        "/api/v1/auth/me",
        Some(&pw_tok_b),
        "10.0.33.41",
        None,
    )
    .await;
    assert_eq!(
        tok_b_me.status(),
        StatusCode::UNAUTHORIZED,
        "other session must be revoked after password change"
    );
    assert!(
        !is_session_token_valid(&pool, &hash_session_token(&pw_tok_b))
            .await
            .unwrap()
    );

    // Owner resets password -> even tok_a is revoked immediately
    let owner_reset = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/users/{pw_user_id}/reset-password"),
        Some(&owner_token),
        "10.0.33.1",
        Some(json!({ "new_password": "resetByOwner#33" })),
    )
    .await;
    assert_eq!(owner_reset.status(), StatusCode::OK);
    let tok_a_after_reset = api_call(
        &state,
        "GET",
        "/api/v1/auth/me",
        Some(&pw_tok_a),
        "10.0.33.40",
        None,
    )
    .await;
    assert_eq!(tok_a_after_reset.status(), StatusCode::UNAUTHORIZED);

    // Manager resets staff password & deletes staff -> immediate session revocation
    let del_tok_1 = login_as(&state, "s33_staff_del", "passWord#33", "10.0.33.42").await;
    let mgr_reset = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/staff/{staff_del_id}/reset-password"),
        Some(&mgr1_token),
        "10.0.33.2",
        Some(json!({ "branch_id": branch_id, "new_password": "mgrReset#33" })),
    )
    .await;
    assert_eq!(mgr_reset.status(), StatusCode::OK);
    assert_eq!(
        api_call(
            &state,
            "GET",
            "/api/v1/auth/me",
            Some(&del_tok_1),
            "10.0.33.42",
            None
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );

    let del_tok_2 = login_as(&state, "s33_staff_del", "mgrReset#33", "10.0.33.43").await;
    let mgr_del = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/staff/{staff_del_id}/delete"),
        Some(&mgr1_token),
        "10.0.33.2",
        Some(json!({ "branch_id": branch_id })),
    )
    .await;
    assert_eq!(mgr_del.status(), StatusCode::OK);
    assert_eq!(
        api_call(
            &state,
            "GET",
            "/api/v1/auth/me",
            Some(&del_tok_2),
            "10.0.33.43",
            None
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );

    // Owner changes role -> existing session revoked immediately
    let role_tok = login_as(&state, "s33_role_user", "passWord#33", "10.0.33.44").await;
    let role_upd = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/users/{role_user_id}/update"),
        Some(&owner_token),
        "10.0.33.1",
        Some(json!({
            "name": "S33 Role User",
            "role": "cashier",
            "branch_id": branch_id
        })),
    )
    .await;
    assert_eq!(role_upd.status(), StatusCode::OK);
    assert_eq!(
        api_call(
            &state,
            "GET",
            "/api/v1/auth/me",
            Some(&role_tok),
            "10.0.33.44",
            None
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );

    // -------------------------------------------------------------------------
    // 5) WebSocket RPC Path Guards & Revoked Token Rejection
    // -------------------------------------------------------------------------
    let api_router = build_api_router(state.clone());
    for bad_path in [
        "/not-api/health",
        "/api/v1/../ws/app",
        "/api/v1/owner/overview#frag",
        "/api/v1/owner\\overview",
        "/api/v1/owner/over view",
    ] {
        let res = execute_ws_rpc(
            api_router.clone(),
            &owner_token,
            WsRpcRequest {
                id: "bad-rpc".to_string(),
                method: "GET".to_string(),
                path: bad_path.to_string(),
                body: None,
            },
        )
        .await;
        assert_eq!(
            res.status, 400,
            "expected 400 for bad WS RPC path {bad_path}"
        );
        assert_eq!(res.body["error"], "invalid_ws_rpc");
    }

    let revoked_rpc = execute_ws_rpc_with_ip(
        api_router,
        &pw_tok_b,
        WsRpcRequest {
            id: "revoked-rpc".to_string(),
            method: "GET".to_string(),
            path: "/api/v1/auth/me".to_string(),
            body: None,
        },
        Some(IpAddr::V4(Ipv4Addr::new(10, 0, 33, 41))),
    )
    .await;
    assert_eq!(revoked_rpc.status, 401);

    // -------------------------------------------------------------------------
    // 6) Concurrent Login Burst (20 Parallel Argon2id Logins via JoinSet)
    // -------------------------------------------------------------------------
    let burst_count: usize = 20;
    let mut set = JoinSet::new();
    for i in 0..burst_count {
        let st = state.clone();
        let ip = format!("10.0.33.{}", 100 + i);
        set.spawn(async move {
            let resp = api_call(
                &st,
                "POST",
                "/api/v1/auth/login",
                None,
                &ip,
                Some(json!({
                    "username": "s33_cashier1",
                    "password": "passWord#33"
                })),
            )
            .await;
            let status = resp.status();
            let token = if status == StatusCode::OK {
                body_json(resp).await["token"].as_str().map(ToString::to_string)
            } else {
                None
            };
            (status, token)
        });
    }

    let mut tokens = HashSet::new();
    while let Some(res) = set.join_next().await {
        let (status, tok_opt) = res.expect("login burst task panicked");
        assert_eq!(status, StatusCode::OK);
        let tok = tok_opt.expect("missing token");
        assert!(tokens.insert(tok), "duplicate token issued");
    }
    assert_eq!(tokens.len(), burst_count);

    // Clean up Stage 33 users/sessions so sibling tests stay isolated.
    sqlx::query(
        "DELETE FROM user_sessions
         WHERE user_id IN (SELECT id FROM users WHERE username LIKE 's33_%')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username LIKE 's33_%' AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .unwrap();
}
