use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use cafe_updater::patch::PATCH_FORMAT_TAG;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::fs;
use std::io::{Cursor, Write};
use tower::ServiceExt;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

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

async fn api_call_raw(
    state: &AppState,
    method: &str,
    uri: &str,
    token: &str,
    ip: &str,
    bytes: Vec<u8>,
) -> axum::response::Response {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-forwarded-for", ip)
        .header(AUTHORIZATION, format!("Bearer {token}"))
        .header(CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(bytes))
        .unwrap();
    build_router(state.clone(), None)
        .oneshot(req)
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
        "10.0.35.1",
        Some(json!({
            "username": username,
            "password": "passWord#35",
            "name": label,
            "role": role,
            "branch_id": branch_id
        })),
    )
    .await;
    assert_eq!(
        resp.status(),
        StatusCode::CREATED,
        "failed to create {username}"
    );
    body_json(resp).await["id"].as_i64().unwrap()
}

fn build_zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zw = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, data) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(data).unwrap();
        }
        zw.finish().unwrap();
    }
    cursor.into_inner()
}

#[tokio::test]
async fn stage35_print_backup_updater_ai_and_tamper_hardening() {
    let Ok(db_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 35 integration test");
        return;
    };
    let pool = cafe_db::create_pool(&db_url)
        .await
        .expect("connect to PostgreSQL");
    let mut _lock_conn = pool.acquire().await.expect("acquire lock connection");
    sqlx::query("SELECT pg_advisory_lock(9001001)")
        .execute(&mut *_lock_conn)
        .await
        .expect("acquire global integration lock");

    run_migrations(&pool).await.expect("migrations");
    let admin_hash = hash_password("admin123").expect("hash");
    seed_defaults(&pool, &admin_hash).await.expect("seed");

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    sqlx::query(
        "DELETE FROM system_settings
         WHERE setting_key IN (
             'last_valid_time',
             'update_github_token',
             'update_custom_feed_url',
             'update_github_repo',
             'ai_menu_import_config'
         )",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username LIKE 'stage35_%' AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    let tmp_root = std::env::temp_dir().join(format!(
        "injezly_stage35_{}_{}",
        std::process::id(),
        chrono::Utc::now().timestamp_millis()
    ));
    let backup_dir = tmp_root.join("backups");
    let install_dir = tmp_root.join("install");
    let updates_dir = tmp_root.join("updates");
    fs::create_dir_all(&backup_dir).unwrap();
    fs::create_dir_all(&install_dir).unwrap();
    fs::create_dir_all(&updates_dir).unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.40",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    )
    .with_backup_dir(backup_dir.clone())
    .with_update_paths(install_dir.clone(), updates_dir.clone());

    let owner_token = login_as(&state, "admin", "admin123", "10.0.35.10").await;

    let branch_resp = api_call(
        &state,
        "GET",
        "/api/v1/owner/branches",
        Some(&owner_token),
        "10.0.35.10",
        None,
    )
    .await;
    assert_eq!(branch_resp.status(), StatusCode::OK);
    let branches = body_json(branch_resp).await;
    let branch_id = branches[0]["id"].as_i64().unwrap();

    let _mgr_id = create_test_user(
        &state,
        &owner_token,
        "stage35_manager",
        "branch_manager",
        "Stage 35 Manager",
        branch_id,
    )
    .await;
    let _cashier_id = create_test_user(
        &state,
        &owner_token,
        "stage35_cashier",
        "cashier",
        "Stage 35 Cashier",
        branch_id,
    )
    .await;
    let manager_token = login_as(&state, "stage35_manager", "passWord#35", "10.0.35.11").await;
    let cashier_token = login_as(&state, "stage35_cashier", "passWord#35", "10.0.35.12").await;

    // 1. Diagnostics secret redaction (Owner + BranchManager + fallback JSONL)
    let fake_gh_token = "ghp_SecretTokenTest1234567890";
    let fake_ai_key = "AIzaSyFakeKeyForDiagAudit987654";

    let up_cfg_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/updates/config",
        Some(&owner_token),
        "10.0.35.10",
        Some(json!({ "github_token": fake_gh_token })),
    )
    .await;
    assert_eq!(up_cfg_resp.status(), StatusCode::OK);

    let ai_cfg_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/ai-settings",
        Some(&owner_token),
        "10.0.35.10",
        Some(json!({
            "enabled": true,
            "provider": "gemini",
            "api_key": fake_ai_key
        })),
    )
    .await;
    assert_eq!(ai_cfg_resp.status(), StatusCode::OK);

    // Confirm update_github_token is stored encrypted at rest (INJZSEC1:)
    let stored_gh_token: Option<String> = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'update_github_token'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap()
    .flatten();
    let stored_gh_val = stored_gh_token.expect("stored update_github_token");
    assert!(
        stored_gh_val.starts_with("INJZSEC1:"),
        "expected encrypted GitHub token, got plaintext prefix"
    );
    assert!(!stored_gh_val.contains(fake_gh_token));

    // Submit error report containing inline secrets
    let report_resp = api_call(
        &state,
        "POST",
        "/api/v1/diagnostics/reports",
        Some(&cashier_token),
        "10.0.35.12",
        Some(json!({
            "title": "Diag leak test Bearer secret-tok-999",
            "message": "AIzaSyInlineSecret12345 failed with postgres://admin:SuperPass@127.0.0.1/db",
            "technical_details": "Authorization: Bearer another-secret-777"
        })),
    )
    .await;
    assert_eq!(report_resp.status(), StatusCode::CREATED);

    for (label, tok) in [("owner", &owner_token), ("manager", &manager_token)] {
        let bundle_resp = api_call(
            &state,
            "GET",
            "/api/v1/diagnostics/bundle",
            Some(tok),
            "10.0.35.10",
            None,
        )
        .await;
        assert_eq!(
            bundle_resp.status(),
            StatusCode::OK,
            "bundle failed for {label}"
        );
        let bundle_text = String::from_utf8(body_bytes(bundle_resp).await).unwrap();
        for forbidden in [
            fake_gh_token,
            fake_ai_key,
            "INJZSEC1:",
            "secret-tok-999",
            "another-secret-777",
            "SuperPass",
            "AIzaSyInlineSecret12345",
            "\"update_github_token\"",
            "\"ai_menu_import_config\"",
        ] {
            assert!(
                !bundle_text.contains(forbidden),
                "diagnostics bundle for {label} leaked forbidden string: {forbidden}"
            );
        }
    }

    let jsonl_path = tmp_root.join("error-reports.jsonl");
    let jsonl_text = fs::read_to_string(&jsonl_path).unwrap_or_default();
    assert!(jsonl_text.contains("[REDACTED]"));
    for forbidden in ["secret-tok-999", "SuperPass", "AIzaSyInlineSecret12345"] {
        assert!(
            !jsonl_text.contains(forbidden),
            "fallback JSONL leaked forbidden string: {forbidden}"
        );
    }

    // 2. Printing XSS / SVG logo / CSS @font-face / target validation
    for bad_printer in [
        json!({
            "name": "Evil Win File",
            "role": "receipt",
            "connection_type": "raw_device",
            "target": "C:\\Windows\\system.ini"
        }),
        json!({
            "name": "Evil Unix File",
            "role": "receipt",
            "connection_type": "raw_device",
            "target": "/etc/passwd"
        }),
        json!({
            "name": "Evil Metadata SSRF",
            "role": "receipt",
            "connection_type": "network_tcp",
            "target": "169.254.169.254:80"
        }),
    ] {
        let resp = api_call(
            &state,
            "POST",
            "/api/v1/printers",
            Some(&cashier_token),
            "10.0.35.12",
            Some(bad_printer),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    let ok_printer_resp = api_call(
        &state,
        "POST",
        "/api/v1/printers",
        Some(&cashier_token),
        "10.0.35.12",
        Some(json!({
            "name": "Stage 35 Safe Preview",
            "role": "receipt",
            "connection_type": "preview_only",
            "target": ""
        })),
    )
    .await;
    assert_eq!(ok_printer_resp.status(), StatusCode::CREATED);

    let preview_resp = api_call(
        &state,
        "POST",
        "/api/v1/printers/preview-layout",
        Some(&cashier_token),
        "10.0.35.12",
        Some(json!({
            "sample_type": "receipt",
            "layout": {
                "paper_width_mm": 80,
                "printable_width_mm": 72,
                "font_size_px": 12,
                "font_weight": 600,
                "border_width_pt": 1.0,
                "margin_mm": 2,
                "print_scale": 100,
                "line_height_pct": 125
            },
            "cafe_logo": "data:image/svg+xml;base64,PHN2ZyBvbmxvYWQ9YWxlcnQoMSk+PC9zdmc+",
            "receipt_footer": "<script>alert(1)</script>",
            "template": {
                "custom_fonts": [{
                    "id": "evil_font",
                    "name": "Evil",
                    "format": "woff2",
                    "data_url": "data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg=="
                }]
            }
        })),
    )
    .await;
    assert_eq!(preview_resp.status(), StatusCode::OK);
    let preview_html = body_json(preview_resp).await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!preview_html.contains("data:image/svg+xml"));
    assert!(!preview_html.contains("<script>alert(1)</script>"));
    assert!(!preview_html.contains("data:text/html"));

    // 3. CSV Formula Injection neutralization
    let cat_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/categories",
        Some(&owner_token),
        "10.0.35.10",
        Some(json!({
            "name": "Stage35 Cat",
            "name_ar": "تصنيف 35",
            "name_en": "Cat 35",
            "display_order": 99
        })),
    )
    .await;
    assert_eq!(cat_resp.status(), StatusCode::CREATED);
    let cat_id = body_json(cat_resp).await["id"].as_i64().unwrap();

    let prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        Some(&owner_token),
        "10.0.35.10",
        Some(json!({
            "category_id": cat_id,
            "name": "=CMD|' /C calc'!A0",
            "price": 25.0,
            "use_variants": false,
            "availability": true,
            "requires_barista": false,
            "branch_ids": [branch_id]
        })),
    )
    .await;
    assert_eq!(prod_resp.status(), StatusCode::CREATED);
    let prod_json = body_json(prod_resp).await;
    let prod_id = prod_json["id"].as_i64().unwrap();

    let shift_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        Some(&cashier_token),
        "10.0.35.12",
        Some(json!({ "opening_cash": 100.0 })),
    )
    .await;
    assert!(
        shift_resp.status() == StatusCode::CREATED || shift_resp.status() == StatusCode::CONFLICT
    );

    let order_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        Some(&cashier_token),
        "10.0.35.12",
        Some(json!({
            "branch_id": branch_id,
            "order_type": "takeaway",
            "items": [{ "product_id": prod_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(order_resp.status(), StatusCode::CREATED);
    let order_id = body_json(order_resp).await["id"].as_i64().unwrap();

    let pay_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/pay"),
        Some(&cashier_token),
        "10.0.35.12",
        Some(json!({
            "branch_id": branch_id,
            "payment_method": "cash",
            "amount_paid": 30.0
        })),
    )
    .await;
    assert_eq!(pay_resp.status(), StatusCode::OK);

    let csv_resp = api_call(
        &state,
        "GET",
        "/api/v1/owner/reports/export.csv",
        Some(&owner_token),
        "10.0.35.10",
        None,
    )
    .await;
    assert_eq!(csv_resp.status(), StatusCode::OK);
    let csv_text = String::from_utf8(body_bytes(csv_resp).await).unwrap();
    assert!(
        csv_text.contains("product,'=CMD|' /C calc'!A0,"),
        "expected formula cell neutralized in CSV, got:\n{csv_text}"
    );

    // 4. Encrypted backup tamper resistance
    let create_bk_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/backups",
        Some(&owner_token),
        "10.0.35.10",
        None,
    )
    .await;
    assert_eq!(create_bk_resp.status(), StatusCode::CREATED);
    let bk_id = body_json(create_bk_resp).await["id"].as_i64().unwrap();

    let verify_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/backups/{bk_id}/verify"),
        Some(&owner_token),
        "10.0.35.10",
        None,
    )
    .await;
    assert_eq!(verify_resp.status(), StatusCode::OK);
    assert_eq!(body_json(verify_resp).await["valid"], true);

    let dl_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/owner/backups/{bk_id}/download"),
        Some(&owner_token),
        "10.0.35.10",
        None,
    )
    .await;
    assert_eq!(dl_resp.status(), StatusCode::OK);
    let mut tampered = body_bytes(dl_resp).await;
    let last = tampered.len() - 1;
    tampered[last] ^= 0xAA;

    let tampered_restore = api_call_raw(
        &state,
        "POST",
        "/api/v1/owner/backups/restore-upload",
        &owner_token,
        "10.0.35.10",
        tampered,
    )
    .await;
    assert_eq!(tampered_restore.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let garbage_restore = api_call_raw(
        &state,
        "POST",
        "/api/v1/owner/backups/restore-upload",
        &owner_token,
        "10.0.35.10",
        b"not-a-valid-backup".to_vec(),
    )
    .await;
    assert_eq!(garbage_restore.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 5. Updater hardening (repo/URL validation, Zip Slip, version path traversal)
    for bad_cfg in [
        json!({ "github_repo": "evil/repo/../../x" }),
        json!({ "custom_feed_url": "http://169.254.169.254/latest/meta-data" }),
        json!({ "custom_feed_url": "http://example.com/feed.json" }),
    ] {
        let resp = api_call(
            &state,
            "POST",
            "/api/v1/owner/updates/config",
            Some(&owner_token),
            "10.0.35.10",
            Some(bad_cfg),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    let slip_zip = build_zip_bytes(&[("../escape.exe", b"evil-payload")]);
    let slip_resp = api_call_raw(
        &state,
        "POST",
        "/api/v1/owner/updates/stage-local?filename=evil.zip",
        &owner_token,
        "10.0.35.10",
        slip_zip,
    )
    .await;
    assert_eq!(slip_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!updates_dir.join("escape.exe").exists());
    assert!(!tmp_root.join("escape.exe").exists());

    let bad_meta = json!({
        "format": PATCH_FORMAT_TAG,
        "from_version": "../../escape",
        "to_version": "1.0.0",
        "channel": "beta",
        "created_at": "2026-01-01T00:00:00Z",
        "total_target_bytes": 1,
        "total_payload_bytes": 1,
        "entries": []
    });
    let bad_patch = build_zip_bytes(&[("patch-meta.json", bad_meta.to_string().as_bytes())]);
    let bad_patch_resp = api_call_raw(
        &state,
        "POST",
        "/api/v1/owner/updates/stage-local?filename=bad.injzpatch",
        &owner_token,
        "10.0.35.10",
        bad_patch,
    )
    .await;
    assert_eq!(bad_patch_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 6. AI Menu Import SSRF protection (preserving 127.0.0.1 for Ollama)
    for bad_ai in [
        json!({ "enabled": true, "provider": "openai_compatible", "base_url": "http://169.254.169.254/latest/meta-data" }),
        json!({ "enabled": true, "provider": "openai_compatible", "base_url": "http://metadata.google.internal" }),
        json!({ "enabled": true, "provider": "openai_compatible", "base_url": "https://user:pass@evil.example" }),
    ] {
        let resp = api_call(
            &state,
            "POST",
            "/api/v1/owner/ai-settings",
            Some(&owner_token),
            "10.0.35.10",
            Some(bad_ai),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    let ollama_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/ai-settings",
        Some(&owner_token),
        "10.0.35.10",
        Some(json!({
            "enabled": true,
            "provider": "ollama",
            "base_url": "http://127.0.0.1:11434"
        })),
    )
    .await;
    assert_eq!(ollama_resp.status(), StatusCode::OK);

    let _ = fs::remove_dir_all(&tmp_root);
}
