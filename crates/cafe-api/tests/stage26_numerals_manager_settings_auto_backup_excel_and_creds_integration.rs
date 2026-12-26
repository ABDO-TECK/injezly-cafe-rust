use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::owner::run_scheduled_backup_if_due;
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use chrono::Local;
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
        .header("x-forwarded-for", "10.0.26.10");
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
    let resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", "10.0.26.1")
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
async fn stage26_numerals_manager_settings_auto_backup_excel_and_creds() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 26 integration test");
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
    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();

    let temp_backup_dir =
        std::env::temp_dir().join(format!("injezly_stage26_bk_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_backup_dir);
    std::fs::create_dir_all(&temp_backup_dir).unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.32",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    )
    .with_backup_dir(temp_backup_dir.clone());

    let owner_token = login_as(&state, "admin", "admin123").await;

    // 1) Relaxed credentials: 1-char username & 4-char password allowed; <4 or empty rejected.
    sqlx::query(
        "UPDATE users SET deleted_at = NOW() WHERE username IN ('x', 'y', 's26_mgr', 's26_cashier') AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    let bad_pw = api_call(
        &state,
        "POST",
        "/api/v1/owner/users",
        &owner_token,
        Some(json!({
            "username": "x",
            "password": "123",
            "name": "Short Pass",
            "role": "cashier",
            "branch_id": branch_id
        })),
    )
    .await;
    assert_eq!(bad_pw.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let bad_un = api_call(
        &state,
        "POST",
        "/api/v1/owner/users",
        &owner_token,
        Some(json!({
            "username": "   ",
            "password": "1234",
            "name": "No User",
            "role": "cashier",
            "branch_id": branch_id
        })),
    )
    .await;
    assert_eq!(bad_un.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let create_x = api_call(
        &state,
        "POST",
        "/api/v1/owner/users",
        &owner_token,
        Some(json!({
            "username": "x",
            "password": "1234",
            "name": "Single Char User",
            "role": "cashier",
            "branch_id": branch_id
        })),
    )
    .await;
    assert_eq!(create_x.status(), StatusCode::CREATED);
    let x_token = login_as(&state, "x", "1234").await;

    let chg_pw = api_call(
        &state,
        "POST",
        "/api/v1/auth/change-password",
        &x_token,
        Some(json!({ "current_password": "1234", "new_password": "5678" })),
    )
    .await;
    assert_eq!(chg_pw.status(), StatusCode::OK);
    let _x_token_new = login_as(&state, "x", "5678").await;

    // Create branch manager & cashier for remaining checks.
    let mgr_hash = hash_password("2468").unwrap();
    let cash_hash = hash_password("1357").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('s26_mgr', $1, 'branch_manager', $2, 'S26 Manager', 's26m@local'),
                ('s26_cashier', $3, 'cashier', $2, 'S26 Cashier', 's26c@local')",
    )
    .bind(&mgr_hash)
    .bind(branch_id)
    .bind(&cash_hash)
    .execute(&pool)
    .await
    .unwrap();
    let mgr_token = login_as(&state, "s26_mgr", "2468").await;
    let cashier_token = login_as(&state, "s26_cashier", "1357").await;

    let create_y = api_call(
        &state,
        "POST",
        "/api/v1/manager/staff",
        &mgr_token,
        Some(json!({
            "branch_id": branch_id,
            "username": "y",
            "password": "4321",
            "name": "Staff Y",
            "role": "employee"
        })),
    )
    .await;
    assert_eq!(create_y.status(), StatusCode::CREATED);
    let y_id = body_json(create_y).await["id"].as_i64().unwrap();
    let _y_tok = login_as(&state, "y", "4321").await;

    let reset_y = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/staff/{y_id}/reset-password"),
        &mgr_token,
        Some(json!({ "branch_id": branch_id, "new_password": "9876" })),
    )
    .await;
    assert_eq!(reset_y.status(), StatusCode::OK);
    let _y_tok2 = login_as(&state, "y", "9876").await;

    // 2) Numeral system + branch address/phone update + display-preferences + PosConfig.
    let get_owner_cfg = api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await;
    assert_eq!(get_owner_cfg.status(), StatusCode::OK);
    let mut owner_cfg = body_json(get_owner_cfg).await;
    owner_cfg["numeral_system"] = json!("arabic_indic");
    owner_cfg["require_open_shift_for_sales"] = json!(false);
    let save_owner_cfg = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(owner_cfg.clone()),
    )
    .await;
    assert_eq!(save_owner_cfg.status(), StatusCode::OK);
    assert_eq!(
        body_json(save_owner_cfg).await["numeral_system"],
        "arabic_indic"
    );

    let dp_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/system/display-preferences?branch_id={branch_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(dp_resp.status(), StatusCode::OK);
    assert_eq!(body_json(dp_resp).await["numeral_system"], "arabic_indic");

    let cat_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/pos/catalog?branch_id={branch_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(cat_resp.status(), StatusCode::OK);
    assert_eq!(
        body_json(cat_resp).await["config"]["numeral_system"],
        "arabic_indic"
    );

    // 3) Create a completed takeaway order & verify kitchen ticket reprint + Arabic-Indic HTML.
    let (product_id, variant_id): (i64, i64) = sqlx::query_as(
        "SELECT pv.product_id, pv.id FROM product_variants pv
         JOIN products p ON p.id = pv.product_id
         WHERE p.availability = TRUE
         ORDER BY pv.id ASC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO inventory (branch_id, product_variant_id, quantity)
         VALUES ($1, $2, 50)
         ON CONFLICT (branch_id, product_variant_id) DO UPDATE SET quantity = 50",
    )
    .bind(branch_id)
    .bind(variant_id)
    .execute(&pool)
    .await
    .unwrap();

    // Ensure preview kitchen printer exists.
    let k_prn_resp = api_call(
        &state,
        "POST",
        "/api/v1/printers",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "name": "S26 Kitchen Preview",
            "role": "kitchen",
            "connection_type": "preview_only",
            "target": "",
            "paper_width_mm": 80,
            "copies": 1,
            "auto_cut": true,
            "open_cash_drawer": false,
            "auto_print": true,
            "is_default": true,
            "is_active": true
        })),
    )
    .await;
    assert_eq!(k_prn_resp.status(), StatusCode::CREATED);

    let checkout_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/checkout",
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "order_type": "takeaway",
            "payment_method": "cash",
            "amount_paid": "500.00",
            "items": [{ "product_id": product_id, "variant_id": variant_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(checkout_resp.status(), StatusCode::CREATED);
    let checkout_json = body_json(checkout_resp).await;
    let order_id = checkout_json["order_id"].as_i64().unwrap();
    let invoice_id = checkout_json["id"].as_i64().unwrap();

    // Reprint kitchen slip for completed takeaway order.
    let k_print = api_call(
        &state,
        "POST",
        &format!("/api/v1/print/kitchen/{order_id}?branch_id={branch_id}"),
        &cashier_token,
        Some(json!({ "branch_id": branch_id })),
    )
    .await;
    assert_eq!(k_print.status(), StatusCode::OK);

    let r_html = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/receipt/{invoice_id}/html?branch_id={branch_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(r_html.status(), StatusCode::OK);
    let r_html_str = body_json(r_html).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        r_html_str.contains('١') || r_html_str.contains('٠') || r_html_str.contains('٥'),
        "receipt HTML should contain Arabic-Indic digits when enabled"
    );

    let k_html = api_call(
        &state,
        "GET",
        &format!("/api/v1/print/kitchen/{order_id}/html?branch_id={branch_id}"),
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(k_html.status(), StatusCode::OK);

    // Branch Manager overrides numeral_system back to western + updates branch address & phone.
    let mgr_get = api_call(
        &state,
        "GET",
        &format!("/api/v1/manager/settings?branch_id={branch_id}"),
        &mgr_token,
        None,
    )
    .await;
    let mut mgr_cfg = body_json(mgr_get).await;
    mgr_cfg["numeral_system"] = json!("western");
    mgr_cfg["branch_address"] = json!("New Stage26 Street");
    mgr_cfg["branch_phone"] = json!("01012345678");
    let mgr_save = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/settings?branch_id={branch_id}"),
        &mgr_token,
        Some(mgr_cfg),
    )
    .await;
    assert_eq!(mgr_save.status(), StatusCode::OK);
    let saved_mgr = body_json(mgr_save).await;
    assert_eq!(saved_mgr["numeral_system"], "western");
    assert_eq!(saved_mgr["branch_address"], "New Stage26 Street");
    assert_eq!(saved_mgr["branch_phone"], "01012345678");

    // 4) Auto-backup schedule (Owner & Branch Manager allowed; Cashier forbidden) + pruning.
    sqlx::query("DELETE FROM backup_records WHERE filename LIKE 'injezly-auto-backup-%'")
        .execute(&pool)
        .await
        .unwrap();
    let cash_sched = api_call(
        &state,
        "GET",
        "/api/v1/backups/schedule",
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(cash_sched.status(), StatusCode::FORBIDDEN);

    let set_sched = api_call(
        &state,
        "POST",
        "/api/v1/backups/schedule",
        &mgr_token,
        Some(json!({
            "enabled": true,
            "frequency": "daily",
            "backup_time": "00:00",
            "weekday": 0,
            "retention_count": 1
        })),
    )
    .await;
    assert_eq!(set_sched.status(), StatusCode::OK);

    let auto1 = run_scheduled_backup_if_due(&state, Local::now())
        .await
        .expect("run auto backup 1");
    assert!(auto1.is_some());

    // Force a second due run by moving last_run_at 2 days back; retention=1 must prune older one.
    sqlx::query(
        "UPDATE system_settings SET setting_value = '2020-01-01T00:00:00Z'
         WHERE setting_key = 'auto_backup_last_run_at'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let auto2 = run_scheduled_backup_if_due(&state, Local::now())
        .await
        .expect("run auto backup 2");
    assert!(auto2.is_some());

    let auto_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM backup_records WHERE filename LIKE 'injezly-auto-backup-%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        auto_count, 1,
        "retention_count=1 should prune older auto backup"
    );

    let run_now = api_call(&state, "POST", "/api/v1/backups/run-now", &mgr_token, None).await;
    assert_eq!(run_now.status(), StatusCode::CREATED);

    let list_bks = api_call(&state, "GET", "/api/v1/backups/list", &mgr_token, None).await;
    assert_eq!(list_bks.status(), StatusCode::OK);
    assert!(body_json(list_bks).await.as_array().unwrap().len() >= 2);

    // 5) Native .xlsx Excel exports for Owner & Branch Manager.
    let today = Local::now().date_naive();
    let owner_xlsx = api_call(
        &state,
        "GET",
        &format!("/api/v1/owner/reports/export.xlsx?start_date={today}&end_date={today}"),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(owner_xlsx.status(), StatusCode::OK);
    assert_eq!(
        owner_xlsx.headers().get(CONTENT_TYPE).unwrap(),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    let xbytes = body_bytes(owner_xlsx).await;
    assert!(xbytes.starts_with(b"PK\x03\x04"), "xlsx must be valid ZIP");

    let mgr_xlsx = api_call(
        &state,
        "GET",
        &format!(
            "/api/v1/manager/reports/export.xlsx?start_date={today}&end_date={today}&branch_id={branch_id}"
        ),
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(mgr_xlsx.status(), StatusCode::OK);
    assert!(body_bytes(mgr_xlsx).await.starts_with(b"PK\x03\x04"));

    // Cleanup & restore defaults.
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE system_settings SET setting_value = 'western' WHERE setting_key = 'numeral_system'",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE system_settings SET setting_value = 'false' WHERE setting_key = 'auto_backup_enabled'",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW() WHERE username IN ('x', 'y', 's26_mgr', 's26_cashier') AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    let _ = std::fs::remove_dir_all(&temp_backup_dir);
    seed_defaults(&pool, &admin_hash).await.unwrap();
}
