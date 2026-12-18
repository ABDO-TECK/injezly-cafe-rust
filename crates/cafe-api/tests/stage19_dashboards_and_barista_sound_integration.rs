use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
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
        .header(AUTHORIZATION, format!("Bearer {token}"));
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

#[tokio::test]
async fn stage19_dashboards_stock_accuracy_and_barista_sound() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 19 integration test");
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

    let mgr_hash = hash_password("mgrPass#19").unwrap();
    sqlx::query(
        "INSERT INTO users (username, email, password, name, role, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, role = EXCLUDED.role, branch_id = EXCLUDED.branch_id",
    )
    .bind("stage19_mgr")
    .bind("s19_mgr@example.com")
    .bind(&mgr_hash)
    .bind("Stage19 Manager")
    .bind("branch_manager")
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.24",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.0.19.1").await;
    let mgr_token = login_as(&state, "stage19_mgr", "mgrPass#19", "10.0.19.2").await;

    // Ensure clean branch settings baseline
    let _ = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &mgr_token,
        None,
    )
    .await;

    let base_mgr_ov =
        body_json(api_call(&state, "GET", "/api/v1/manager/overview", &mgr_token, None).await)
            .await;
    let base_owner_ov = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/owner/overview?branch_id={}", seed.main_branch_id),
            &owner_token,
            None,
        )
        .await,
    )
    .await;

    let base_mgr_out = base_mgr_ov["out_of_stock_count"].as_i64().unwrap();
    let base_mgr_rec_out = base_mgr_ov["recipe_out_of_stock_count"].as_i64().unwrap();
    let base_mgr_mat_out = base_mgr_ov["materials_out_of_stock_count"]
        .as_i64()
        .unwrap();
    let base_owner_out = base_owner_ov["out_of_stock_count"].as_i64().unwrap();
    let base_owner_rec_out = base_owner_ov["recipe_out_of_stock_count"].as_i64().unwrap();

    // 1. Create shared raw material with 100 cups
    let cup_mat = body_json(
        api_call(
            &state,
            "POST",
            "/api/v1/owner/materials",
            &owner_token,
            Some(json!({
                "branch_id": seed.main_branch_id,
                "name": "كوب ورقي Stage19",
                "unit": "piece",
                "cost_per_unit": "1.25",
                "min_stock_level": "10",
                "initial_quantity": "100",
                "is_active": true
            })),
        )
        .await,
    )
    .await;
    let cup_mat_id = cup_mat["material_id"].as_i64().unwrap();

    // 2. Create recipe-based product (1 cup/sale, direct inventory row stays 0)
    let recipe_prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "مشروب Stage19 بالوصفة",
            "price": "40.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "stock_unit": "piece",
            "track_inventory": true,
            "sell_by_weight": false,
            "shared_product_stock": false,
            "branch_ids": [seed.main_branch_id],
            "variants": [{
                "size": "قياسي",
                "price": "40.00",
                "stock_deduction_qty": "1",
                "stock_deduction_unit": "piece",
                "recipes": [
                    { "material_id": cup_mat_id, "quantity_required": "1", "unit": "piece" }
                ]
            }]
        })),
    )
    .await;
    assert_eq!(recipe_prod_resp.status(), StatusCode::CREATED);

    // 3. Create shared_product_stock=true multi-variant item with 1.0 kg on variant #1 (variant #2 direct row = 0)
    let shared_prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "بُن Stage19 المشترك",
            "price": "30.00",
            "use_variants": true,
            "availability": true,
            "requires_barista": true,
            "stock_unit": "kg",
            "track_inventory": true,
            "sell_by_weight": false,
            "shared_product_stock": true,
            "branch_ids": [seed.main_branch_id],
            "variants": [
                { "size": "صغير", "price": "30.00", "stock_deduction_qty": "20", "stock_deduction_unit": "g" },
                { "size": "كبير", "price": "45.00", "stock_deduction_qty": "30", "stock_deduction_unit": "g" }
            ]
        })),
    )
    .await;
    assert_eq!(shared_prod_resp.status(), StatusCode::CREATED);
    let shared_small_id = body_json(shared_prod_resp).await["variants"][0]["id"]
        .as_i64()
        .unwrap();

    let adj_shared = api_call(
        &state,
        "POST",
        "/api/v1/owner/inventory/adjust",
        &owner_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "variant_id": shared_small_id,
            "mode": "set",
            "amount": "1.0"
        })),
    )
    .await;
    assert_eq!(adj_shared.status(), StatusCode::OK);

    // Neither recipe item nor variant #2 of shared stock should trigger false out-of-stock alerts
    let healthy_mgr_ov =
        body_json(api_call(&state, "GET", "/api/v1/manager/overview", &mgr_token, None).await)
            .await;
    assert_eq!(
        healthy_mgr_ov["out_of_stock_count"].as_i64().unwrap(),
        base_mgr_out
    );
    assert_eq!(
        healthy_mgr_ov["recipe_out_of_stock_count"]
            .as_i64()
            .unwrap(),
        base_mgr_rec_out
    );

    let healthy_owner_ov = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/owner/overview?branch_id={}", seed.main_branch_id),
            &owner_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(
        healthy_owner_ov["out_of_stock_count"].as_i64().unwrap(),
        base_owner_out
    );
    assert_eq!(
        healthy_owner_ov["recipe_out_of_stock_count"]
            .as_i64()
            .unwrap(),
        base_owner_rec_out
    );

    // Deplete cup material to 0 -> both material + recipe out_of_stock increment & surface in critical_stock_watch
    let zero_cup = api_call(
        &state,
        "POST",
        "/api/v1/owner/materials/adjust",
        &owner_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "material_id": cup_mat_id,
            "mode": "set",
            "amount": "0"
        })),
    )
    .await;
    assert_eq!(zero_cup.status(), StatusCode::OK);

    let empty_mgr_ov =
        body_json(api_call(&state, "GET", "/api/v1/manager/overview", &mgr_token, None).await)
            .await;
    assert_eq!(
        empty_mgr_ov["materials_out_of_stock_count"]
            .as_i64()
            .unwrap(),
        base_mgr_mat_out + 1
    );
    assert_eq!(
        empty_mgr_ov["recipe_out_of_stock_count"].as_i64().unwrap(),
        base_mgr_rec_out + 1
    );

    let empty_owner_ov = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/owner/overview?branch_id={}", seed.main_branch_id),
            &owner_token,
            None,
        )
        .await,
    )
    .await;
    let watch = empty_owner_ov["critical_stock_watch"].as_array().unwrap();
    assert!(
        watch
            .iter()
            .any(|row| row["kind"] == "material" && row["name"] == "كوب ورقي Stage19"),
        "expected depleted material in critical_stock_watch: {watch:?}"
    );

    // Disabling inventory_enabled on branch zeros out stock alert counters on branch overview
    let mut mgr_cfg =
        body_json(api_call(&state, "GET", "/api/v1/manager/settings", &mgr_token, None).await)
            .await;
    mgr_cfg["inventory_enabled"] = json!(false);
    let save_disabled = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(mgr_cfg),
    )
    .await;
    assert_eq!(save_disabled.status(), StatusCode::OK);

    let disabled_ov =
        body_json(api_call(&state, "GET", "/api/v1/manager/overview", &mgr_token, None).await)
            .await;
    assert_eq!(disabled_ov["inventory_enabled"], false);
    assert_eq!(disabled_ov["out_of_stock_count"], 0);
    assert_eq!(disabled_ov["recipe_out_of_stock_count"], 0);
    assert_eq!(disabled_ov["materials_out_of_stock_count"], 0);

    // Reset branch overrides so Section 4 tests clean inheritance before branch override
    let _ = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &mgr_token,
        None,
    )
    .await;

    // 4. Barista sound settings: global custom upload + branch inheritance + branch override + invalid MIME
    let mut owner_cfg =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    owner_cfg["barista_sound_preset"] = json!("custom");
    owner_cfg["barista_custom_sound"] = json!("data:audio/mpeg;base64,SUQzBAAAAAA=");
    owner_cfg["barista_custom_sound_name"] = json!("cafe-bell.mp3");

    let save_owner_sound = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(owner_cfg.clone()),
    )
    .await;
    assert_eq!(save_owner_sound.status(), StatusCode::OK);

    let wf_global = body_json(
        api_call(
            &state,
            "GET",
            "/api/v1/ops/workflow-settings",
            &owner_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(wf_global["barista_sound_preset"], "custom");
    assert_eq!(
        wf_global["barista_custom_sound"],
        "data:audio/mpeg;base64,SUQzBAAAAAA="
    );
    assert_eq!(wf_global["barista_custom_sound_name"], "cafe-bell.mp3");

    // Manager without overrides inherits owner's custom sound
    let wf_inherited = body_json(
        api_call(
            &state,
            "GET",
            &format!(
                "/api/v1/ops/workflow-settings?branch_id={}",
                seed.main_branch_id
            ),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(wf_inherited["barista_sound_preset"], "custom");

    let mut branch_override =
        body_json(api_call(&state, "GET", "/api/v1/manager/settings", &mgr_token, None).await)
            .await;
    branch_override["barista_sound_preset"] = json!("bell");
    branch_override["barista_custom_sound"] = json!("");
    branch_override["barista_custom_sound_name"] = json!("");
    let save_mgr_sound = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(branch_override),
    )
    .await;
    assert_eq!(save_mgr_sound.status(), StatusCode::OK);

    let wf_branch = body_json(
        api_call(
            &state,
            "GET",
            &format!(
                "/api/v1/ops/workflow-settings?branch_id={}",
                seed.main_branch_id
            ),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(wf_branch["barista_sound_preset"], "bell");

    // Global owner setting must stay intact
    let owner_cfg_after =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    assert_eq!(owner_cfg_after["barista_sound_preset"], "custom");

    // Invalid audio MIME type rejected with 422
    let mut bad_cfg = owner_cfg.clone();
    bad_cfg["barista_custom_sound"] = json!("data:text/plain;base64,aGk=");
    let bad_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(bad_cfg),
    )
    .await;
    assert_eq!(bad_resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Reset branch and owner sound overrides cleanly
    let _ = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings/reset",
        &mgr_token,
        None,
    )
    .await;
    owner_cfg["barista_sound_preset"] = json!("chime");
    owner_cfg["barista_custom_sound"] = json!("");
    owner_cfg["barista_custom_sound_name"] = json!("");
    let _ = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(owner_cfg),
    )
    .await;
}
