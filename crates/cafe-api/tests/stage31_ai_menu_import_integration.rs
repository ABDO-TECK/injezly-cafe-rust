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
use rust_decimal::Decimal;
use serde_json::{json, Value};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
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
        .header("x-forwarded-for", "10.0.31.10");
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
                .header("x-forwarded-for", "10.0.31.1")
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

async fn create_user(
    state: &AppState,
    owner_token: &str,
    username: &str,
    role: &str,
    branch_id: i64,
) {
    let r = api_call(
        state,
        "POST",
        "/api/v1/owner/users",
        owner_token,
        Some(json!({
            "username": username,
            "password": "passWord#31",
            "name": username,
            "role": role,
            "branch_id": branch_id
        })),
    )
    .await;
    assert_eq!(
        r.status(),
        StatusCode::CREATED,
        "failed creating {username}"
    );
}

#[tokio::test]
async fn stage31_ai_menu_import_and_security() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 31 integration test");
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

    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'ai_menu_import_config'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username LIKE 's31_%' AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "DELETE FROM products WHERE name IN ('إسبريسو س31', 'كابتشينو س31', 'موكا AI س31')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM product_categories WHERE name IN ('قهوة س31', 'مشروبات AI س31')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM modifier_groups WHERE name IN ('إضافات المنيو', 'إضافات AI س31')")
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
    let branch2_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/branches",
        &owner_token,
        Some(json!({
            "name": "Stage31 Branch Two",
            "address": "Menu Import St",
            "phone": "01031000002"
        })),
    )
    .await;
    assert_eq!(branch2_resp.status(), StatusCode::CREATED);
    let branch2_id = body_json(branch2_resp).await["id"].as_i64().unwrap();

    create_user(
        &state,
        &owner_token,
        "s31_mgr1",
        "branch_manager",
        branch_id,
    )
    .await;
    create_user(
        &state,
        &owner_token,
        "s31_mgr2",
        "branch_manager",
        branch2_id,
    )
    .await;
    create_user(&state, &owner_token, "s31_cashier", "cashier", branch_id).await;
    create_user(&state, &owner_token, "s31_waiter", "waiter", branch_id).await;

    let mgr1_token = login_as(&state, "s31_mgr1", "passWord#31").await;
    let mgr2_token = login_as(&state, "s31_mgr2", "passWord#31").await;
    let cashier_token = login_as(&state, "s31_cashier", "passWord#31").await;
    let waiter_token = login_as(&state, "s31_waiter", "passWord#31").await;

    // -------------------------------------------------------------------------
    // 1) RBAC & AES-256-GCM Encrypted AI Settings
    // -------------------------------------------------------------------------
    for tok in [&mgr1_token, &cashier_token, &waiter_token] {
        let r = api_call(&state, "GET", "/api/v1/owner/ai-settings", tok, None).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
    }
    for tok in [&cashier_token, &waiter_token] {
        let r = api_call(
            &state,
            "GET",
            "/api/v1/catalog/menu-import/status",
            tok,
            None,
        )
        .await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        let r2 = api_call(
            &state,
            "POST",
            "/api/v1/catalog/menu-import/analyze",
            tok,
            Some(json!({ "raw_text": "# test\nitem - 10" })),
        )
        .await;
        assert_eq!(r2.status(), StatusCode::FORBIDDEN);
    }

    let secret_key = "AIzaSyStage31TestKeyValue999";
    let save_ai = api_call(
        &state,
        "POST",
        "/api/v1/owner/ai-settings",
        &owner_token,
        Some(json!({
            "enabled": true,
            "provider": "gemini",
            "model": "gemini-helium",
            "api_key": secret_key
        })),
    )
    .await;
    assert_eq!(save_ai.status(), StatusCode::OK);
    let ai_view = body_json(save_ai).await;
    assert_eq!(ai_view["has_api_key"], true);
    assert_eq!(ai_view["ready_for_vision"], true);
    assert!(!ai_view.to_string().contains(secret_key));

    let stored_raw: String = sqlx::query_scalar(
        "SELECT setting_value FROM system_settings WHERE setting_key = 'ai_menu_import_config'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(stored_raw.contains("INJZSEC1:"));
    assert!(!stored_raw.contains(secret_key));

    // -------------------------------------------------------------------------
    // 2) Offline Text Menu Analyze -> Commit -> Skip -> Update Existing
    // -------------------------------------------------------------------------
    let offline_menu = "\
# قهوة س31
إسبريسو س31 - 55
كابتشينو س31: وسط 75 / كبير 95
+ شوت إضافي - 15
";
    let analyze_resp = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/analyze",
        &mgr1_token,
        Some(json!({
            "files": [],
            "raw_text": offline_menu,
            "branch_id": branch_id
        })),
    )
    .await;
    assert_eq!(analyze_resp.status(), StatusCode::OK);
    let draft = body_json(analyze_resp).await;
    assert_eq!(draft["source_mode"], "offline_text");
    assert_eq!(draft["categories"].as_array().unwrap().len(), 1);
    assert_eq!(draft["products"].as_array().unwrap().len(), 2);
    assert_eq!(draft["modifier_groups"].as_array().unwrap().len(), 1);

    let commit_payload = json!({
        "branch_ids": [branch_id],
        "duplicate_policy": "skip",
        "categories": draft["categories"],
        "products": draft["products"],
        "modifier_groups": draft["modifier_groups"]
    });
    let commit1 = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/commit",
        &mgr1_token,
        Some(commit_payload.clone()),
    )
    .await;
    assert_eq!(commit1.status(), StatusCode::OK);
    let res1 = body_json(commit1).await;
    assert_eq!(res1["categories_created"], 1);
    assert_eq!(res1["products_created"], 2);
    assert_eq!(res1["variants_saved"], 3);
    assert_eq!(res1["modifier_groups_created"], 1);

    let track_inv: bool =
        sqlx::query_scalar("SELECT track_inventory FROM products WHERE name = 'إسبريسو س31'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        !track_inv,
        "imported items must default to track_inventory = false"
    );

    // Re-commit with skip policy -> no duplicates
    let commit_skip = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/commit",
        &mgr1_token,
        Some(commit_payload),
    )
    .await;
    assert_eq!(commit_skip.status(), StatusCode::OK);
    let res_skip = body_json(commit_skip).await;
    assert_eq!(res_skip["products_created"], 0);
    assert_eq!(res_skip["products_skipped"], 2);

    // Re-commit with update_existing -> price updated to 65.00
    let mut updated_products = draft["products"].clone();
    updated_products[0]["price"] = json!("65.00");
    let commit_upd = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/commit",
        &mgr1_token,
        Some(json!({
            "branch_ids": [branch_id],
            "duplicate_policy": "update_existing",
            "categories": draft["categories"],
            "products": updated_products,
            "modifier_groups": []
        })),
    )
    .await;
    assert_eq!(commit_upd.status(), StatusCode::OK);
    let res_upd = body_json(commit_upd).await;
    assert_eq!(res_upd["products_updated"], 2);
    let new_price: Decimal =
        sqlx::query_scalar("SELECT price FROM products WHERE name = 'إسبريسو س31'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(new_price, Decimal::from_str("65.00").unwrap());

    // -------------------------------------------------------------------------
    // 3) Mock Gemini Interactions Endpoint (Image + PDF + Key Header)
    // -------------------------------------------------------------------------
    let captured_key = Arc::new(Mutex::new(String::new()));
    let cap_clone = captured_key.clone();
    let mock_router = Router::new().route(
        "/v1beta/interactions",
        post(move |headers: HeaderMap, Json(body): Json<Value>| {
            let cap = cap_clone.clone();
            async move {
                if let Some(v) = headers.get("x-goog-api-key").and_then(|h| h.to_str().ok()) {
                    *cap.lock().unwrap() = v.to_string();
                }
                if body.get("response_format").is_some() {
                    let structured = json!({
                        "categories": [
                            { "name": "مشروبات AI س31", "name_en": "AI Drinks" }
                        ],
                        "products": [
                            {
                                "name": "موكا AI س31",
                                "category_name": "مشروبات AI س31",
                                "price": 80,
                                "use_variants": true,
                                "variants": [
                                    { "size": "وسط", "price": 80 },
                                    { "size": "كبير", "price": 100 }
                                ],
                                "requires_barista": true
                            }
                        ],
                        "modifier_groups": [
                            {
                                "name": "إضافات AI س31",
                                "selection_mode": "multiple",
                                "is_required": false,
                                "category_names": ["مشروبات AI س31"],
                                "options": [
                                    { "name": "كراميل", "price": 12 }
                                ]
                            }
                        ],
                        "warnings": []
                    });
                    Json(json!({ "output_text": structured.to_string() }))
                } else {
                    Json(json!({ "output_text": "OK" }))
                }
            }
        }),
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mock_addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, mock_router).await;
    });

    let cfg_mock = api_call(
        &state,
        "POST",
        "/api/v1/owner/ai-settings",
        &owner_token,
        Some(json!({
            "enabled": true,
            "provider": "gemini",
            "model": "gemini-helium",
            "base_url": format!("http://127.0.0.1:{}", mock_addr.port())
        })),
    )
    .await;
    assert_eq!(cfg_mock.status(), StatusCode::OK);

    let test_conn = api_call(
        &state,
        "POST",
        "/api/v1/owner/ai-settings/test",
        &owner_token,
        None,
    )
    .await;
    assert_eq!(test_conn.status(), StatusCode::OK);
    assert_eq!(body_json(test_conn).await["ok"], true);

    let ai_analyze = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/analyze",
        &owner_token,
        Some(json!({
            "files": [
                { "mime_type": "image/png", "data_base64": "iVBORw0KGgo=", "filename": "p1.png" },
                { "mime_type": "application/pdf", "data_base64": "JVBERi0xLjQ=", "filename": "m.pdf" }
            ],
            "language_hint": "ar/en"
        })),
    )
    .await;
    assert_eq!(ai_analyze.status(), StatusCode::OK);
    assert_eq!(*captured_key.lock().unwrap(), secret_key);
    let ai_draft = body_json(ai_analyze).await;
    assert_eq!(ai_draft["source_mode"], "vision_ai");
    assert_eq!(ai_draft["products"][0]["name"], "موكا AI س31");

    let ai_commit = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/commit",
        &owner_token,
        Some(json!({
            "branch_ids": [branch_id],
            "duplicate_policy": "skip",
            "categories": ai_draft["categories"],
            "products": ai_draft["products"],
            "modifier_groups": ai_draft["modifier_groups"]
        })),
    )
    .await;
    assert_eq!(ai_commit.status(), StatusCode::OK);
    assert_eq!(body_json(ai_commit).await["products_created"], 1);

    // -------------------------------------------------------------------------
    // 4) Cross-Branch IDOR Protection on Commit
    // -------------------------------------------------------------------------
    let idor_commit = api_call(
        &state,
        "POST",
        "/api/v1/catalog/menu-import/commit",
        &mgr2_token,
        Some(json!({
            "branch_ids": [branch_id],
            "duplicate_policy": "skip",
            "categories": [],
            "products": [],
            "modifier_groups": []
        })),
    )
    .await;
    assert_eq!(idor_commit.status(), StatusCode::FORBIDDEN);
}
