use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::backup::sha256_hex;
use cafe_security::password::hash_password;
use chrono::Utc;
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
    let data = body_json(resp).await;
    data["token"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn stage6_owner_branches_catalog_reports_settings_currencies_and_encrypted_backups() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 6 owner integration test");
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

    let mgr_hash = hash_password("managerPass#6").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage6_manager', $1, 'branch_manager', $2, 'Stage6 Manager', 's6_mgr@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&mgr_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query("DELETE FROM currencies WHERE code = 'KWD'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username = 'stage6_new_bm' AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    let backup_dir =
        std::env::temp_dir().join(format!("injezly_stage6_backups_{}", std::process::id()));
    let _ = tokio::fs::remove_dir_all(&backup_dir).await;

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.12",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    )
    .with_backup_dir(backup_dir.clone());

    let owner_token = login_as(&state, "admin", "admin123", "10.0.6.1").await;
    let mgr_token = login_as(&state, "stage6_manager", "managerPass#6", "10.0.6.2").await;

    // 1. RBAC: branch_manager gets 403 on Owner endpoints
    let mgr_forbidden = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/owner/overview")
                .header(AUTHORIZATION, format!("Bearer {mgr_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mgr_forbidden.status(), StatusCode::FORBIDDEN);

    let mgr_backup_forbidden = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/owner/backups")
                .header(AUTHORIZATION, format!("Bearer {mgr_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mgr_backup_forbidden.status(), StatusCode::FORBIDDEN);

    // 2. Owner Overview: 7-day sales array + branch performance
    let ov_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/owner/overview")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ov_resp.status(), StatusCode::OK);
    let ov = body_json(ov_resp).await;
    assert_eq!(ov["sales_last_7_days"].as_array().unwrap().len(), 7);
    assert!(!ov["branch_performance"].as_array().unwrap().is_empty());

    // 3. Branches CRUD: create -> update -> delete
    let br_create = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/branches")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({
                        "name": "فرع المرحلة 6 المؤقت",
                        "address": "التجمع الخامس",
                        "phone": "0100666666"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(br_create.status(), StatusCode::CREATED);
    let new_branch_id = body_json(br_create).await["id"].as_i64().unwrap();

    let br_update = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/branches/{new_branch_id}/update"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({
                        "name": "فرع الزمالك المحدث",
                        "address": "شارع 26 يوليو",
                        "phone": "0100777777"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(br_update.status(), StatusCode::OK);
    assert_eq!(body_json(br_update).await["name"], "فرع الزمالك المحدث");

    let br_delete = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/branches/{new_branch_id}/delete"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(br_delete.status(), StatusCode::OK);

    // 4. Central Catalog CRUD: category -> product with 2 variants -> update -> delete both
    let cat_create = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/categories")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({
                        "name": "Stage6 Specialty",
                        "name_ar": "مختصة مرحلة 6",
                        "name_en": "Stage6 Specialty",
                        "availability": true,
                        "branch_ids": [seed.main_branch_id]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cat_create.status(), StatusCode::CREATED);
    let new_cat_id = body_json(cat_create).await["id"].as_i64().unwrap();

    let prod_create = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/products")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({
                        "name": "V60 أثيوبي تجريبي",
                        "category_id": new_cat_id,
                        "price": "110.00",
                        "cost_price": "35.00",
                        "use_variants": true,
                        "availability": true,
                        "branch_ids": [seed.main_branch_id],
                        "variants": [
                            { "size": "وسط", "price": "110.00", "cost_price": "35.00" },
                            { "size": "كبير", "price": "140.00", "cost_price": "45.00" }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_create.status(), StatusCode::CREATED);
    let created_prod = body_json(prod_create).await;
    let new_prod_id = created_prod["id"].as_i64().unwrap();
    assert_eq!(created_prod["variants"].as_array().unwrap().len(), 2);

    let prod_update = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/products/{new_prod_id}/update"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({
                        "name": "V60 كولومبي محدث",
                        "category_id": new_cat_id,
                        "price": "120.00",
                        "use_variants": false,
                        "availability": true,
                        "branch_ids": [seed.main_branch_id],
                        "variants": [{ "size": "قياسي", "price": "120.00", "cost_price": "38.00" }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_update.status(), StatusCode::OK);
    assert_eq!(body_json(prod_update).await["name"], "V60 كولومبي محدث");

    let prod_delete = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/products/{new_prod_id}/delete"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(prod_delete.status(), StatusCode::OK);

    let cat_delete = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/categories/{new_cat_id}/delete"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cat_delete.status(), StatusCode::OK);

    // 5. All-Branches Users CRUD + self-delete guard
    let user_create = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/users")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({
                        "username": "stage6_new_bm",
                        "password": "bmPass#666",
                        "name": "مدير فرع جديد",
                        "email": "s6bm@example.com",
                        "role": "branch_manager",
                        "branch_id": seed.main_branch_id
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(user_create.status(), StatusCode::CREATED);
    let new_user_id = body_json(user_create).await["id"].as_i64().unwrap();

    let user_reset = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/users/{new_user_id}/reset-password"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({ "new_password": "bmUpdated#6" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(user_reset.status(), StatusCode::OK);

    let self_del = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/users/{}/delete", seed.admin_user_id))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(self_del.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let user_del = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/users/{new_user_id}/delete"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(user_del.status(), StatusCode::OK);

    // 6. Financial Report + CSV Export after POS direct checkout
    let pos_cat_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/pos/catalog?branch_id={}",
                    seed.main_branch_id
                ))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let pos_cat = body_json(pos_cat_resp).await;
    let first_prod = &pos_cat["products"].as_array().unwrap()[0];
    let pos_prod_id = first_prod["id"].as_i64().unwrap();
    let pos_var_id = first_prod["variants"].as_array().unwrap()[0]["id"]
        .as_i64()
        .unwrap();

    let checkout_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/checkout")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({
                        "branch_id": seed.main_branch_id,
                        "order_type": "takeaway",
                        "payment_method": "cash",
                        "items": [{ "product_id": pos_prod_id, "variant_id": pos_var_id, "quantity": 1 }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(checkout_resp.status(), StatusCode::CREATED);

    let today = Utc::now().date_naive();
    let rep_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/owner/reports/financial?start_date={today}&end_date={today}"
                ))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rep_resp.status(), StatusCode::OK);
    let rep = body_json(rep_resp).await;
    assert!(rep["invoices_count"].as_i64().unwrap() >= 1);
    assert!(!rep["payment_breakdown"].as_array().unwrap().is_empty());
    assert!(!rep["top_products"].as_array().unwrap().is_empty());

    let csv_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/owner/reports/export.csv?start_date={today}&end_date={today}"
                ))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(csv_resp.status(), StatusCode::OK);
    assert!(csv_resp
        .headers()
        .get(CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("text/csv"));
    let csv_text = String::from_utf8(body_bytes(csv_resp).await).unwrap();
    assert!(csv_text.starts_with('\u{FEFF}'));
    assert!(csv_text.contains("summary,net_sales"));

    // 7. System Settings & Currencies (with restore)
    let cur_settings_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/owner/settings")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let orig_settings = body_json(cur_settings_resp).await;

    let mut updated_settings = orig_settings.clone();
    updated_settings["cafe_name"] = json!("Injezly Test Roastery");
    updated_settings["tax_rate"] = json!("14");
    updated_settings["service_fee_rate"] = json!("5");

    let save_settings = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/settings")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(updated_settings.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(save_settings.status(), StatusCode::OK);

    let pos_after_settings = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/pos/catalog?branch_id={}",
                    seed.main_branch_id
                ))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let cat_cfg = body_json(pos_after_settings).await;
    assert_eq!(cat_cfg["config"]["cafe_name"], "Injezly Test Roastery");
    assert_eq!(cat_cfg["config"]["tax_rate"], "14");

    // Restore original settings
    let _ = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/settings")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(orig_settings.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    // Currencies lifecycle
    let cur_list_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/owner/currencies")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let cur_list = body_json(cur_list_resp).await;
    let egp_id = cur_list
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["code"] == "EGP")
        .unwrap()["id"]
        .as_i64()
        .unwrap();

    let cur_create = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/currencies")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({
                        "name": "دينار كويتي",
                        "code": "KWD",
                        "symbol": "د.ك",
                        "exchange_rate": "0.0064"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cur_create.status(), StatusCode::CREATED);
    let kwd_id = body_json(cur_create).await["id"].as_i64().unwrap();

    let set_kwd_def = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/currencies/{kwd_id}/default"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(set_kwd_def.status(), StatusCode::OK);

    let del_default_fail = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/currencies/{kwd_id}/delete"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_default_fail.status(), StatusCode::CONFLICT);

    let restore_egp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/currencies/{egp_id}/default"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(restore_egp.status(), StatusCode::OK);

    let del_kwd = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/currencies/{kwd_id}/delete"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_kwd.status(), StatusCode::OK);

    // 8. Encrypted Backups: create -> verify(true) -> download(checksum) -> tamper -> verify(false) -> delete
    let bk_create = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/backups")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bk_create.status(), StatusCode::CREATED);
    let bk = body_json(bk_create).await;
    let bk_id = bk["id"].as_i64().unwrap();
    let bk_filename = bk["filename"].as_str().unwrap().to_string();
    let bk_checksum = bk["checksum_sha256"].as_str().unwrap().to_string();

    let bk_verify_ok = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/backups/{bk_id}/verify"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bk_verify_ok.status(), StatusCode::OK);
    let v_ok = body_json(bk_verify_ok).await;
    assert_eq!(v_ok["valid"], true);
    assert_eq!(v_ok["checksum_match"], true);
    assert_eq!(v_ok["decrypt_ok"], true);

    let bk_dl = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/owner/backups/{bk_id}/download"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bk_dl.status(), StatusCode::OK);
    let dl_bytes = body_bytes(bk_dl).await;
    assert_eq!(sha256_hex(&dl_bytes), bk_checksum);

    let disk_path = backup_dir.join(&bk_filename);
    let mut disk_bytes = tokio::fs::read(&disk_path).await.unwrap();
    let last_idx = disk_bytes.len() - 1;
    disk_bytes[last_idx] ^= 0xFF;
    tokio::fs::write(&disk_path, &disk_bytes).await.unwrap();

    let bk_verify_tampered = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/backups/{bk_id}/verify"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bk_verify_tampered.status(), StatusCode::OK);
    let v_bad = body_json(bk_verify_tampered).await;
    assert_eq!(v_bad["valid"], false);
    assert_eq!(v_bad["checksum_match"], false);

    let bk_del = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/owner/backups/{bk_id}/delete"))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bk_del.status(), StatusCode::OK);
    assert!(!disk_path.exists());
    let _ = tokio::fs::remove_dir_all(&backup_dir).await;
}
