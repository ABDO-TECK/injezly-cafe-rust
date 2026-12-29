use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    HeaderMap, Request, StatusCode,
};
use axum::{routing::post, Json, Router};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tower::ServiceExt;

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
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
        .header("x-forwarded-for", "10.0.32.10");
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
                .header("x-forwarded-for", "10.0.32.1")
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
async fn stage32_branch_edit_lang_and_proxy() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 32 integration test");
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
    let main_branch_id = seed.main_branch_id;

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'ai_menu_import_config'")
        .execute(&pool)
        .await
        .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.37",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );
    let owner_token = login_as(&state, "admin", "admin123").await;

    // ---------------------------------------------------------
    // 1. Main branch rename + re-seed MUST NOT create duplicate
    // ---------------------------------------------------------
    let before_branches =
        body_json(api_call(&state, "GET", "/api/v1/owner/branches", &owner_token, None).await)
            .await;
    let initial_count = before_branches.as_array().unwrap().len();
    let orig_branch = before_branches
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"].as_i64() == Some(main_branch_id))
        .unwrap()
        .clone();
    let orig_name = orig_branch["name"].as_str().unwrap().to_string();
    let orig_addr = orig_branch["address"].as_str().unwrap().to_string();

    let renamed = "فرع المعادي الرئيسي (Stage 32)";
    let update_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/branches/{main_branch_id}/update"),
        &owner_token,
        Some(json!({
            "name": renamed,
            "address": "المعادي - شارع 9",
            "phone": "01000000032",
            "manager_id": orig_branch["manager_id"]
        })),
    )
    .await;
    assert_eq!(update_resp.status(), StatusCode::OK);
    assert_eq!(body_json(update_resp).await["name"], renamed);

    // Simulate desktop restart re-running seed_defaults
    let reseed = seed_defaults(&pool, &admin_hash)
        .await
        .expect("re-seed defaults after rename");
    assert_eq!(reseed.main_branch_id, main_branch_id);

    let after_branches =
        body_json(api_call(&state, "GET", "/api/v1/owner/branches", &owner_token, None).await)
            .await;
    assert_eq!(
        after_branches.as_array().unwrap().len(),
        initial_count,
        "re-seeding after renaming main branch must not insert a duplicate branch"
    );
    let updated_row = after_branches
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"].as_i64() == Some(main_branch_id))
        .unwrap();
    assert_eq!(updated_row["name"], renamed);

    // Restore original main branch name/address so other tests see defaults
    let _ = api_call(
        &state,
        "POST",
        &format!("/api/v1/owner/branches/{main_branch_id}/update"),
        &owner_token,
        Some(json!({
            "name": orig_name,
            "address": orig_addr,
            "phone": orig_branch["phone"],
            "manager_id": orig_branch["manager_id"]
        })),
    )
    .await;

    // ---------------------------------------------------------
    // 2. Arabic vs English localization on Menu Import
    // ---------------------------------------------------------
    let sample_text = "# مشروبات\nشاي بدون سعر\n+ نعناع - 5";

    let ar_draft_resp = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/analyze",
        &owner_token,
        Some(json!({
            "files": [],
            "raw_text": sample_text,
            "ui_lang": "ar"
        })),
    )
    .await;
    assert_eq!(ar_draft_resp.status(), StatusCode::OK);
    let ar_draft = body_json(ar_draft_resp).await;
    assert_eq!(
        ar_draft["products"][0]["warning"],
        "يرجى مراجعة السعر (0.00)"
    );
    assert_eq!(ar_draft["modifier_groups"][0]["name"], "إضافات المنيو");

    let en_draft_resp = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/analyze",
        &owner_token,
        Some(json!({
            "files": [],
            "raw_text": sample_text,
            "ui_lang": "en"
        })),
    )
    .await;
    assert_eq!(en_draft_resp.status(), StatusCode::OK);
    let en_draft = body_json(en_draft_resp).await;
    assert_eq!(
        en_draft["products"][0]["warning"],
        "Please review price (0.00)"
    );
    assert_eq!(en_draft["modifier_groups"][0]["name"], "Menu Add-ons");

    // Missing API key errors match requested ui_lang
    let missing_ar = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/analyze",
        &owner_token,
        Some(json!({
            "files": [{
                "mime_type": "image/png",
                "data_base64": "iVBORw0KGgo=",
                "filename": "menu.png"
            }],
            "ui_lang": "ar"
        })),
    )
    .await;
    assert_eq!(missing_ar.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let missing_ar_msg = body_json(missing_ar).await["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        missing_ar_msg.contains("مفتاح API"),
        "expected Arabic message, got: {missing_ar_msg}"
    );

    let missing_en = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/analyze",
        &owner_token,
        Some(json!({
            "files": [{
                "mime_type": "image/png",
                "data_base64": "iVBORw0KGgo=",
                "filename": "menu.png"
            }],
            "ui_lang": "en"
        })),
    )
    .await;
    assert_eq!(missing_en.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let missing_en_msg = body_json(missing_en).await["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        missing_en_msg.contains("API key"),
        "expected English message, got: {missing_en_msg}"
    );

    // ---------------------------------------------------------
    // 3. Injezly AI Proxy mock server headers & localized 429
    // ---------------------------------------------------------
    let seen_headers: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let return_429: Arc<Mutex<bool>> = Arc::new(Mutex::new(false));
    let seen_clone = seen_headers.clone();
    let flag_clone = return_429.clone();

    let mock_app = Router::new().route(
        "/analyze",
        post(move |headers: HeaderMap, Json(body): Json<Value>| {
            let seen = seen_clone.clone();
            let flag = flag_clone.clone();
            async move {
                if body.get("ping").and_then(Value::as_bool) == Some(true) {
                    return (StatusCode::OK, Json(json!({ "ok": true })));
                }
                let mc = headers
                    .get("x-injezly-machine-code")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                let ver = headers
                    .get("x-injezly-app-version")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                let lang = headers
                    .get("x-injezly-lang")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                seen.lock().unwrap().push((mc, ver, lang));

                if *flag.lock().unwrap() {
                    return (
                        StatusCode::TOO_MANY_REQUESTS,
                        Json(json!({
                            "error": "daily_quota_exceeded",
                            "message_ar": "تم الوصول للحد اليومي التجريبي",
                            "message_en": "Test daily quota reached"
                        })),
                    );
                }
                (
                    StatusCode::OK,
                    Json(json!({
                        "categories": [{ "name": "مشروبات ساخنة" }],
                        "products": [{
                            "name": "موكا",
                            "category_name": "مشروبات ساخنة",
                            "price": 85,
                            "use_variants": false,
                            "variants": [],
                            "requires_barista": true
                        }],
                        "modifier_groups": [],
                        "warnings": []
                    })),
                )
            }
        }),
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, mock_app).await;
    });

    let proxy_url = format!("http://{addr}/analyze");
    let save_cfg = api_call(
        &state,
        "POST",
        "/api/v1/owner/ai-settings",
        &owner_token,
        Some(json!({
            "enabled": true,
            "provider": "injezly_proxy",
            "base_url": proxy_url,
            "model": "default"
        })),
    )
    .await;
    assert_eq!(save_cfg.status(), StatusCode::OK);

    let test_conn = api_call(
        &state,
        "POST",
        "/api/v1/owner/ai-settings/test",
        &owner_token,
        Some(json!({
            "enabled": true,
            "provider": "injezly_proxy",
            "base_url": proxy_url,
            "ui_lang": "ar"
        })),
    )
    .await;
    assert_eq!(test_conn.status(), StatusCode::OK);
    assert_eq!(body_json(test_conn).await["ok"], true);

    let proxy_ok = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/analyze",
        &owner_token,
        Some(json!({
            "files": [{
                "mime_type": "image/png",
                "data_base64": "iVBORw0KGgo=",
                "filename": "menu.png"
            }],
            "ui_lang": "ar"
        })),
    )
    .await;
    assert_eq!(proxy_ok.status(), StatusCode::OK);
    let proxy_draft = body_json(proxy_ok).await;
    assert_eq!(proxy_draft["provider_used"], "injezly_proxy");
    assert_eq!(proxy_draft["products"][0]["name"], "موكا");

    let recorded = seen_headers.lock().unwrap().clone();
    assert_eq!(recorded.len(), 1);
    assert!(!recorded[0].0.is_empty(), "machine code header required");
    assert_eq!(recorded[0].1, "0.2.0-beta.37");
    assert_eq!(recorded[0].2, "ar");

    *return_429.lock().unwrap() = true;
    let err_ar = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/analyze",
        &owner_token,
        Some(json!({
            "files": [{
                "mime_type": "image/png",
                "data_base64": "iVBORw0KGgo=",
                "filename": "menu.png"
            }],
            "ui_lang": "ar"
        })),
    )
    .await;
    assert_eq!(err_ar.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        body_json(err_ar).await["message"],
        "تم الوصول للحد اليومي التجريبي"
    );

    let err_en = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/analyze",
        &owner_token,
        Some(json!({
            "files": [{
                "mime_type": "image/png",
                "data_base64": "iVBORw0KGgo=",
                "filename": "menu.png"
            }],
            "ui_lang": "en"
        })),
    )
    .await;
    assert_eq!(err_en.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        body_json(err_en).await["message"],
        "Test daily quota reached"
    );

    // Cleanup
    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'ai_menu_import_config'")
        .execute(&pool)
        .await
        .unwrap();
}
