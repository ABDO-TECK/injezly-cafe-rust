use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::anchors::ANCHOR_FILENAME;
use cafe_security::license::{
    generate_ed25519_keypair, sign_license_payload, unix_to_utc, utc_to_day_index,
    LicenseFileEnvelope, LicensePlan,
};
use cafe_security::password::hash_password;
use chrono::Utc;
use http_body_util::BodyExt;
use serde_json::{json, Value};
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

async fn public_call(
    state: &AppState,
    method: &str,
    uri: &str,
    payload: Option<Value>,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-forwarded-for", "10.0.25.10");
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

async fn auth_call(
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
        .header("x-forwarded-for", "10.0.25.10");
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

async fn login_as(state: &AppState, username: &str, password: &str) -> String {
    let resp = public_call(
        state,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": password })),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK, "login failed for {username}");
    body_json(resp).await["token"].as_str().unwrap().to_string()
}

async fn set_clock(state: &AppState, now_unix: i64, live_drift: Option<i64>) {
    let mut guard = state.clock_runtime.write().await;
    guard.boot_wall_unix = now_unix;
    guard.test_now_unix_override = Some(now_unix);
    guard.test_live_drift_override = live_drift;
}

#[tokio::test]
async fn stage25_hardware_trial_timed_license_and_clock_guard() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 25 integration test");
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

    // Clean licensing and clock tables for an isolated production scenario.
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

    let _cpu_guard = EnvGuard::set("INJEZLY_HW_CPU", "STAGE25-CPU-ORIG");
    let _hdd_guard = EnvGuard::set("INJEZLY_HW_HDD", "STAGE25-INST-VOL|STAGE25-DATA-VOL");

    let temp_data_dir =
        std::env::temp_dir().join(format!("injezly_stage25_lic_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_data_dir);
    std::fs::create_dir_all(&temp_data_dir).expect("create temp data dir");

    let temp_backup_dir =
        std::env::temp_dir().join(format!("injezly_stage25_bk_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_backup_dir);
    std::fs::create_dir_all(&temp_backup_dir).expect("create temp backup dir");

    let (sk, pk) = generate_ed25519_keypair();
    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.31",
        "INJEZLY_CAFE_2024".to_string(),
        true,
    )
    .with_data_dir(temp_data_dir.clone())
    .with_backup_dir(temp_backup_dir.clone())
    .with_external_anchors(true)
    .with_license_public_key(pk);

    // Ensure base_now is strictly ahead of any invoices created by earlier tests.
    let base_now = Utc::now().timestamp() + 120;
    set_clock(&state, base_now, None).await;

    // 0) Simulate a legacy pre-beta.30 dev-activation row ('legacy', machine_code IS NULL).
    // Production mode must deactivate it smoothly and fall through to 14-day trial.
    system_repo::activate_system(&pool, "LEGACY-DEV-KEY", "OLD-CPU", "OLD-HDD")
        .await
        .unwrap();

    // 1) Auto-provision 14-day free trial on first production status check.
    let act_resp = public_call(&state, "GET", "/api/v1/system/activation", None).await;
    assert_eq!(act_resp.status(), StatusCode::OK);
    let act = body_json(act_resp).await;
    assert_eq!(act["activated"], true);
    assert_eq!(act["license_mode"], "trial");
    assert_eq!(act["plan_code"], "trial_14d");
    assert_eq!(act["days_remaining"], 14);
    assert_eq!(act["clock_status"], "valid");
    let legacy_still_active: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM system_activations WHERE serial_key = 'LEGACY-DEV-KEY' AND is_activated = TRUE",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(legacy_still_active, 0);
    let machine_code = act["machine_code"].as_str().unwrap().to_string();
    assert!(machine_code.starts_with("MC-"));
    assert!(
        temp_data_dir.join(ANCHOR_FILENAME).exists(),
        "external .lic_anchor file must be created on trial provision"
    );

    let owner_token = login_as(&state, "admin", "admin123").await;
    let lic_resp = auth_call(&state, "GET", "/api/v1/owner/license", &owner_token, None).await;
    assert_eq!(lic_resp.status(), StatusCode::OK);
    let lic = body_json(lic_resp).await;
    assert_eq!(lic["machine_code"], machine_code);
    assert_eq!(lic["license_mode"], "trial");

    // 2) Deleting system_activations does NOT reset the trial start anchor.
    sqlx::query("DELETE FROM system_activations")
        .execute(&pool)
        .await
        .unwrap();
    let after_del_resp = public_call(&state, "GET", "/api/v1/system/activation", None).await;
    assert_eq!(after_del_resp.status(), StatusCode::OK);
    let after_del = body_json(after_del_resp).await;
    assert_eq!(after_del["activated"], true);
    assert_eq!(after_del["license_mode"], "trial");
    assert_eq!(after_del["expires_at"], act["expires_at"]);

    // 3) Advance past 14 days (in 2 valid steps <=14d offline limit) to trigger expiry.
    let t10 = base_now + 10 * 86_400;
    set_clock(&state, t10, None).await;
    let mid_resp = public_call(&state, "GET", "/api/v1/system/activation", None).await;
    assert_eq!(body_json(mid_resp).await["activated"], true);

    let t15 = base_now + 15 * 86_400;
    set_clock(&state, t15, None).await;
    let exp_resp = public_call(&state, "GET", "/api/v1/system/activation", None).await;
    assert_eq!(exp_resp.status(), StatusCode::OK);
    let exp = body_json(exp_resp).await;
    assert_eq!(exp["activated"], false);
    assert_eq!(exp["license_mode"], "expired");
    assert_eq!(exp["clock_status"], "valid");

    let locked_resp = auth_call(&state, "GET", "/api/v1/owner/license", &owner_token, None).await;
    assert_eq!(locked_resp.status(), StatusCode::FORBIDDEN);

    // 4) Reject legacy HMAC serial and wrong-machine INJ2 serial in production.
    let legacy_fp = read_hardware_fingerprint();
    let legacy_serial = generate_serial(
        &legacy_fp.processor_id,
        &legacy_fp.hdd_id,
        "INJEZLY_CAFE_2024",
    );
    let legacy_resp = public_call(
        &state,
        "POST",
        "/api/v1/system/activation",
        Some(json!({ "serial_key": legacy_serial })),
    )
    .await;
    assert_eq!(legacy_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let day_t15 = utc_to_day_index(unix_to_utc(t15));
    let wrong_mc_serial = sign_license_payload(
        &sk,
        "MC-AAAA-BBBB-CCCC-DDDD",
        LicensePlan::Month1,
        30,
        day_t15,
        10_001,
    );
    let wrong_mc_resp = public_call(
        &state,
        "POST",
        "/api/v1/system/activation",
        Some(json!({ "serial_key": wrong_mc_serial })),
    )
    .await;
    assert_eq!(wrong_mc_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Apply valid 1-month INJ2 serial.
    let m1_serial =
        sign_license_payload(&sk, &machine_code, LicensePlan::Month1, 30, day_t15, 20_001);
    let m1_resp = public_call(
        &state,
        "POST",
        "/api/v1/system/activation",
        Some(json!({ "serial_key": m1_serial })),
    )
    .await;
    assert_eq!(m1_resp.status(), StatusCode::OK);
    let m1 = body_json(m1_resp).await;
    assert_eq!(m1["activated"], true);
    assert_eq!(m1["license_mode"], "paid");
    assert_eq!(m1["plan_code"], "1m");
    assert_eq!(m1["days_remaining"], 30);

    // 5) Replay of the exact same key_id returns 409 Conflict.
    let replay_resp = public_call(
        &state,
        "POST",
        "/api/v1/system/activation",
        Some(json!({ "serial_key": m1_serial })),
    )
    .await;
    assert_eq!(replay_resp.status(), StatusCode::CONFLICT);

    // 6) Early renewal via .injzlic JSON envelope stacks days (30 + 90 = 120).
    let m3_serial =
        sign_license_payload(&sk, &machine_code, LicensePlan::Month3, 90, day_t15, 20_002);
    let envelope = LicenseFileEnvelope {
        format: "injezly-license".to_string(),
        version: 2,
        machine_code: machine_code.clone(),
        plan_code: "3m".to_string(),
        duration_days: 90,
        key_id: 20_002,
        issued_at: unix_to_utc(t15).to_rfc3339(),
        customer_name: Some("Stage25 Cafe".to_string()),
        serial_key: m3_serial,
    };
    let renew_resp = auth_call(
        &state,
        "POST",
        "/api/v1/owner/license/renew",
        &owner_token,
        Some(json!({ "serial_key": serde_json::to_string(&envelope).unwrap() })),
    )
    .await;
    assert_eq!(renew_resp.status(), StatusCode::OK);
    let renewed = body_json(renew_resp).await;
    assert_eq!(renewed["activated"], true);
    assert_eq!(renewed["license_mode"], "paid");
    assert!(
        renewed["days_remaining"].as_i64().unwrap() >= 119,
        "early renewal should stack onto existing expiry"
    );

    // 7) Hardware mismatch locks system (CPU or partition change).
    std::env::set_var("INJEZLY_HW_CPU", "STAGE25-CPU-CHANGED");
    *state.hw_cache.write().await = None;
    let hw_cpu_resp = public_call(&state, "GET", "/api/v1/system/activation", None).await;
    let hw_cpu = body_json(hw_cpu_resp).await;
    assert_eq!(hw_cpu["activated"], false);
    assert_eq!(hw_cpu["license_mode"], "hardware_mismatch");
    let hw_locked = auth_call(&state, "GET", "/api/v1/owner/license", &owner_token, None).await;
    assert_eq!(hw_locked.status(), StatusCode::FORBIDDEN);

    // Restore CPU, verify partition change also triggers mismatch with a fresh activation.
    std::env::set_var("INJEZLY_HW_CPU", "STAGE25-CPU-ORIG");
    let lt_serial = sign_license_payload(
        &sk,
        &machine_code,
        LicensePlan::Lifetime,
        0,
        day_t15,
        20_003,
    );
    let lt_resp = public_call(
        &state,
        "POST",
        "/api/v1/system/activation",
        Some(json!({ "serial_key": lt_serial })),
    )
    .await;
    assert_eq!(lt_resp.status(), StatusCode::OK);
    let lt = body_json(lt_resp).await;
    assert_eq!(lt["activated"], true);
    assert_eq!(lt["license_mode"], "lifetime");
    assert!(lt["expires_at"].is_null());

    std::env::set_var("INJEZLY_HW_HDD", "STAGE25-INST-MOVED|STAGE25-DATA-VOL");
    *state.hw_cache.write().await = None;
    let hw_vol_resp = public_call(&state, "GET", "/api/v1/system/activation", None).await;
    assert_eq!(
        body_json(hw_vol_resp).await["license_mode"],
        "hardware_mismatch"
    );

    // Restore original partition and re-activate lifetime for clock guard tests.
    std::env::set_var("INJEZLY_HW_HDD", "STAGE25-INST-VOL|STAGE25-DATA-VOL");
    let lt2_serial = sign_license_payload(
        &sk,
        &machine_code,
        LicensePlan::Lifetime,
        0,
        day_t15,
        20_004,
    );
    let lt2_resp = public_call(
        &state,
        "POST",
        "/api/v1/system/activation",
        Some(json!({ "serial_key": lt2_serial })),
    )
    .await;
    assert_eq!(lt2_resp.status(), StatusCode::OK);

    // 8) 3-layer clock guard checks (rollback, live drift, offline forward jump > 14d, CLK2 unlock).
    // 8a) Backward rollback by 1 hour.
    set_clock(&state, t15 - 3_600, None).await;
    let rb_resp = public_call(&state, "GET", "/api/v1/system/activation", None).await;
    assert_eq!(body_json(rb_resp).await["clock_status"], "rolled_back");
    let rb_api = auth_call(&state, "GET", "/api/v1/owner/license", &owner_token, None).await;
    assert_eq!(rb_api.status(), StatusCode::BAD_REQUEST);

    // 8b) Live monotonic drift (+600s).
    set_clock(&state, t15, Some(600)).await;
    let ld_resp = public_call(&state, "GET", "/api/v1/system/activation", None).await;
    assert_eq!(body_json(ld_resp).await["clock_status"], "live_drift");

    // 8c) Offline forward jump (+20 days > 14d cap) must NOT poison last_valid_time.
    let t35 = t15 + 20 * 86_400;
    set_clock(&state, t35, None).await;
    let fj_resp = public_call(&state, "GET", "/api/v1/system/activation", None).await;
    assert_eq!(body_json(fj_resp).await["clock_status"], "forward_jumped");
    let saved_last: String = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'last_valid_time'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        saved_last,
        t15.to_string(),
        "forward_jumped must not poison last_valid_time"
    );

    // 8d) Apply one-time CLK2 unlock code to clear clock lock; replay returns 409.
    let day_t35 = utc_to_day_index(unix_to_utc(t35));
    let clk_code = sign_license_payload(
        &sk,
        &machine_code,
        LicensePlan::ClockUnlockOnce,
        0,
        day_t35,
        30_001,
    );
    assert!(clk_code.starts_with("CLK2-"));
    let unlock_resp = public_call(
        &state,
        "POST",
        "/api/v1/system/clock/recheck",
        Some(json!({ "unlock_code": clk_code })),
    )
    .await;
    assert_eq!(unlock_resp.status(), StatusCode::OK);
    let unlocked = body_json(unlock_resp).await;
    assert_eq!(unlocked["clock_status"], "valid");

    let clk_replay = public_call(
        &state,
        "POST",
        "/api/v1/system/clock/recheck",
        Some(json!({ "unlock_code": clk_code })),
    )
    .await;
    assert_eq!(clk_replay.status(), StatusCode::CONFLICT);

    // 9) Full database reset preserves license, used keys, trial state, and last_valid_time.
    let before_used_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM used_license_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    let before_last_valid: String = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'last_valid_time'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let reset_resp = auth_call(
        &state,
        "POST",
        "/api/v1/owner/database/reset",
        &owner_token,
        Some(json!({
            "password": "admin123",
            "confirmation_text": "RESET",
            "seed_sample_menu": false
        })),
    )
    .await;
    assert_eq!(reset_resp.status(), StatusCode::OK);

    let after_used_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM used_license_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    let after_trial_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM license_trial_state")
        .fetch_one(&pool)
        .await
        .unwrap();
    let after_last_valid: String = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'last_valid_time'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let after_act_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM system_activations WHERE is_activated = TRUE")
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(after_used_count, before_used_count);
    assert_eq!(after_trial_count, 1);
    assert_eq!(after_last_valid, before_last_valid);
    assert_eq!(after_act_count, 1);

    // Clean up and restore dev defaults so sibling tests stay isolated.
    drop(_cpu_guard);
    drop(_hdd_guard);
    let _ = std::fs::remove_dir_all(&temp_data_dir);
    let _ = std::fs::remove_dir_all(&temp_backup_dir);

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
    let expected_legacy =
        generate_serial(&real_fp.processor_id, &real_fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(
        &pool,
        &expected_legacy,
        &real_fp.processor_id,
        &real_fp.hdd_id,
    )
    .await
    .unwrap();
    seed_defaults(&pool, &admin_hash).await.unwrap();
}
