use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{
    generate_serial, read_hardware_fingerprint, verify_serial_constant_time,
};
use cafe_security::password::hash_password;
use chrono::Utc;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn stage1_end_to_end_postgres_auth_rbac_clock_and_activation() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping PostgreSQL integration test");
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
    let seed1 = seed_defaults(&pool, &admin_hash).await.expect("first seed");
    let seed2 = seed_defaults(&pool, &admin_hash)
        .await
        .expect("idempotent second seed");
    assert_eq!(seed1.main_branch_id, seed2.main_branch_id);
    assert_eq!(seed1.admin_user_id, seed2.admin_user_id);

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    // Reset monotonic clock so test always starts clean
    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .expect("reset clock");

    let state = AppState::new(
        Some(pool.clone()),
        "0.1.0-alpha.3",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    // Unauthenticated /branches must fail with 401
    let unauth_branches = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/branches")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_branches.status(), StatusCode::UNAUTHORIZED);

    // 1. Admin login + /auth/me + /owner/ping
    let login_req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "username": "admin", "password": "admin123" }).to_string(),
        ))
        .unwrap();
    let login_resp = build_router(state.clone(), None)
        .oneshot(login_req)
        .await
        .unwrap();
    assert_eq!(login_resp.status(), StatusCode::OK);
    let set_cookie = login_resp
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.contains("injezly_session="));
    let login_json = body_json(login_resp).await;
    let admin_token = login_json["token"].as_str().unwrap().to_string();
    assert_eq!(login_json["redirect_path"], "/admin");
    assert_eq!(login_json["user"]["branch_name"], "الفرع الرئيسي");

    let admin_branches = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/branches")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(admin_branches.status(), StatusCode::OK);
    let admin_branches_json = body_json(admin_branches).await;
    assert!(!admin_branches_json["branches"]
        .as_array()
        .unwrap()
        .is_empty());

    let me_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(me_resp.status(), StatusCode::OK);

    let owner_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/owner/ping")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(owner_resp.status(), StatusCode::OK);

    // 2. Legacy Laravel $2y$ bcrypt cashier auto-upgrades to Argon2id on login
    let legacy_hash = bcrypt::hash("cashierPass#1", 4)
        .unwrap()
        .replacen("$2b$", "$2y$", 1);
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('cashier_test', $1, 'cashier', $2, 'Test Cashier', 'cashier@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&legacy_hash)
    .bind(seed1.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let cashier_login = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "10.0.0.2")
                .body(Body::from(
                    json!({ "username": "cashier_test", "password": "cashierPass#1" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cashier_login.status(), StatusCode::OK);
    let cashier_json = body_json(cashier_login).await;
    let cashier_token = cashier_json["token"].as_str().unwrap().to_string();
    assert_eq!(cashier_json["redirect_path"], "/cashier");
    assert_eq!(cashier_json["user"]["branch_name"], "الفرع الرئيسي");

    let cashier_branches = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/branches")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cashier_branches.status(), StatusCode::OK);
    let cashier_branches_json = body_json(cashier_branches).await;
    let cashier_list = cashier_branches_json["branches"].as_array().unwrap();
    assert_eq!(cashier_list.len(), 1);
    assert_eq!(cashier_list[0]["id"], seed1.main_branch_id);

    let stored_after: String =
        sqlx::query_scalar("SELECT password FROM users WHERE username = 'cashier_test'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        stored_after.starts_with("$argon2id$"),
        "expected bcrypt hash to be upgraded to Argon2id, got {stored_after}"
    );

    // Cashier blocked from owner endpoint (403), allowed on branch scope check (200)
    let forbidden_owner = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/owner/ping")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(forbidden_owner.status(), StatusCode::FORBIDDEN);

    let branch_ok = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/branch/scope-check")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(branch_ok.status(), StatusCode::OK);
    let branch_json = body_json(branch_ok).await;
    assert_eq!(branch_json["branch_id"], seed1.main_branch_id);

    // 3. Rate limiter triggers 429 on 6th failed attempt
    for _ in 0..5 {
        let resp = build_router(state.clone(), None)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header(CONTENT_TYPE, "application/json")
                    .header("x-forwarded-for", "10.0.0.99")
                    .body(Body::from(
                        json!({ "username": "admin", "password": "wrong" }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }
    let blocked = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "10.0.0.99")
                .body(Body::from(
                    json!({ "username": "admin", "password": "wrong" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);

    // 4. Monotonic clock rollback detection returns 400
    let future_ts = (Utc::now().timestamp() + 3600).to_string();
    sqlx::query(
        "UPDATE system_settings SET setting_value = $1 WHERE setting_key = 'last_valid_time'",
    )
    .bind(&future_ts)
    .execute(&pool)
    .await
    .unwrap();

    let clock_err = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(clock_err.status(), StatusCode::BAD_REQUEST);

    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .unwrap();

    // 5. Logout revokes session -> 401
    let logout_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/logout")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(logout_resp.status(), StatusCode::OK);

    let after_logout = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(AUTHORIZATION, format!("Bearer {admin_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(after_logout.status(), StatusCode::UNAUTHORIZED);

    assert!(system_repo::is_system_activated(
        &pool,
        &expected_serial,
        &fp.processor_id,
        &fp.hdd_id,
        verify_serial_constant_time
    )
    .await
    .unwrap());
}
