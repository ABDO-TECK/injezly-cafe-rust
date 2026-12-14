use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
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
async fn stage17_inventory_capacity_node_ports_and_cookie_ws() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 17 integration test");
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

    let mgr_hash = hash_password("mgrPass#17").unwrap();
    sqlx::query(
        "INSERT INTO users (username, email, password, name, role, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, role = EXCLUDED.role, branch_id = EXCLUDED.branch_id",
    )
    .bind("stage17_mgr")
    .bind("s17_mgr@example.com")
    .bind(&mgr_hash)
    .bind("Stage17 Manager")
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
        "0.2.0-beta.21",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    )
    .with_node_meta("desktop-master", "0.0.0.0".to_string(), 18080)
    .with_preferred_port(8080);

    let owner_token = login_as(&state, "admin", "admin123", "10.0.17.1").await;
    let mgr_token = login_as(&state, "stage17_mgr", "mgrPass#17", "10.0.17.2").await;

    // 1. Verify /api/v1/system/node-info exposes both bind_port and preferred_port
    let node_resp = api_call(
        &state,
        "GET",
        "/api/v1/system/node-info",
        &owner_token,
        None,
    )
    .await;
    assert_eq!(node_resp.status(), StatusCode::OK);
    let node_json = body_json(node_resp).await;
    assert_eq!(node_json["bind_port"], 18080);
    assert_eq!(node_json["preferred_port"], 8080);

    // 2. Create two raw materials: 1 kg coffee beans (1000g) and 5 L fresh milk (5000ml)
    let beans_mat = body_json(
        api_call(
            &state,
            "POST",
            "/api/v1/manager/materials",
            &mgr_token,
            Some(json!({
                "name": "بُن فلات Stage17",
                "unit": "kg",
                "cost_per_unit": "400.00",
                "min_stock_level": "0.2",
                "initial_quantity": "1",
                "is_active": true
            })),
        )
        .await,
    )
    .await;
    let beans_id = beans_mat["material_id"].as_i64().unwrap();

    let milk_mat = body_json(
        api_call(
            &state,
            "POST",
            "/api/v1/manager/materials",
            &mgr_token,
            Some(json!({
                "name": "حليب فلات Stage17",
                "unit": "l",
                "cost_per_unit": "45.00",
                "min_stock_level": "1",
                "initial_quantity": "5",
                "is_active": true
            })),
        )
        .await,
    )
    .await;
    let milk_id = milk_mat["material_id"].as_i64().unwrap();

    let cat_json = body_json(
        api_call(
            &state,
            "POST",
            "/api/v1/manager/categories",
            &mgr_token,
            Some(json!({ "name": "مشروبات مختصة Stage17" })),
        )
        .await,
    )
    .await;
    let cat_id = cat_json["id"].as_i64().unwrap();

    // 3. Create Flat White recipe product (18g beans -> 55 cups, 180ml milk -> 27 cups)
    let flat_white_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/products",
        &mgr_token,
        Some(json!({
            "name": "فلات وايت Stage17",
            "category_id": cat_id,
            "price": "55.00",
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "stock_unit": "cup",
            "track_inventory": true,
            "sell_by_weight": false,
            "shared_product_stock": false,
            "variants": [{
                "size": "قياسي",
                "price": "55.00",
                "stock_deduction_qty": "1",
                "stock_deduction_unit": "cup",
                "recipes": [
                    { "material_id": beans_id, "quantity_required": "18", "unit": "g" },
                    { "material_id": milk_id, "quantity_required": "180", "unit": "ml" }
                ]
            }]
        })),
    )
    .await;
    assert_eq!(flat_white_resp.status(), StatusCode::CREATED);
    let flat_white_var_id = body_json(flat_white_resp).await["variants"][0]["id"]
        .as_i64()
        .unwrap();

    // 4. Create Shared-Stock bulk product (1 kg beans -> 66 Small cups @ 15g, 40 Large cups @ 25g)
    let espresso_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/products",
        &mgr_token,
        Some(json!({
            "name": "بُن سائب Stage17",
            "category_id": cat_id,
            "price": "30.00",
            "use_variants": true,
            "availability": true,
            "requires_barista": true,
            "stock_unit": "kg",
            "track_inventory": true,
            "sell_by_weight": false,
            "shared_product_stock": true,
            "variants": [
                { "size": "صغير", "price": "30.00", "stock_deduction_qty": "15", "stock_deduction_unit": "g" },
                { "size": "كبير", "price": "45.00", "stock_deduction_qty": "25", "stock_deduction_unit": "g" }
            ]
        })),
    )
    .await;
    assert_eq!(espresso_resp.status(), StatusCode::CREATED);
    let espresso_json = body_json(espresso_resp).await;
    let esp_small_id = espresso_json["variants"][0]["id"].as_i64().unwrap();
    let esp_large_id = espresso_json["variants"][1]["id"].as_i64().unwrap();

    let adj_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/inventory/adjust",
        &mgr_token,
        Some(json!({
            "variant_id": esp_small_id,
            "mode": "set",
            "amount": "1.0"
        })),
    )
    .await;
    assert_eq!(adj_resp.status(), StatusCode::OK);

    // Verify Manager Inventory and Owner Inventory both return hydrated servings capacity
    let mgr_inv_resp = api_call(&state, "GET", "/api/v1/manager/inventory", &mgr_token, None).await;
    assert_eq!(mgr_inv_resp.status(), StatusCode::OK);
    let mgr_inv = body_json(mgr_inv_resp).await;
    let mgr_rows = mgr_inv.as_array().unwrap();

    let fw_row = mgr_rows
        .iter()
        .find(|r| r["variant_id"].as_i64() == Some(flat_white_var_id))
        .expect("Flat White row present in manager inventory");
    assert_eq!(fw_row["has_recipe"], true);
    assert_eq!(fw_row["available_servings"].as_f64().unwrap() as i64, 27);
    assert_eq!(fw_row["limiting_material_name"], "حليب فلات Stage17");
    assert_eq!(fw_row["recipe_components"].as_array().unwrap().len(), 2);

    let small_row = mgr_rows
        .iter()
        .find(|r| r["variant_id"].as_i64() == Some(esp_small_id))
        .unwrap();
    let large_row = mgr_rows
        .iter()
        .find(|r| r["variant_id"].as_i64() == Some(esp_large_id))
        .unwrap();
    assert_eq!(small_row["available_servings"].as_f64().unwrap() as i64, 66);
    assert_eq!(large_row["available_servings"].as_f64().unwrap() as i64, 40);

    let owner_inv_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/owner/inventory?branch_id={}", seed.main_branch_id),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(owner_inv_resp.status(), StatusCode::OK);
    let owner_fw = body_json(owner_inv_resp)
        .await
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["variant_id"].as_i64() == Some(flat_white_var_id))
        .unwrap()
        .clone();
    assert_eq!(owner_fw["available_servings"].as_f64().unwrap() as i64, 27);

    // 5. Real WebSocket over Cookie header (no ?token= and no Authorization header)
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = build_router(state.clone(), None);
    let server_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });

    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let upgrade_req = format!(
        "GET /ws/app HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\
         Cookie: injezly_session={mgr_token}\r\n\
         \r\n"
    );
    stream.write_all(upgrade_req.as_bytes()).await.unwrap();

    // Read HTTP 101 Switching Protocols + initial Connected WS frame
    let mut buf = vec![0u8; 4096];
    let mut collected = Vec::new();
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(rem, stream.read(&mut buf)).await {
            Ok(Ok(n)) if n > 0 => {
                collected.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&collected);
                if text.contains("101") && text.contains("\"connected\"") {
                    break;
                }
            }
            _ => break,
        }
    }
    let initial_text = String::from_utf8_lossy(&collected).to_string();
    assert!(
        initial_text.contains("101 Switching Protocols"),
        "expected 101 upgrade via cookie, got: {initial_text}"
    );
    assert!(
        initial_text.contains("\"connected\""),
        "expected connected WS frame via cookie, got: {initial_text}"
    );

    // Send a masked RFC-6455 text frame (0x00 mask = identity XOR) containing {"type":"ping"}
    let payload = br#"{"type":"ping"}"#;
    let mut frame = Vec::with_capacity(6 + payload.len());
    frame.push(0x81);
    frame.push(0x80 | (payload.len() as u8));
    frame.extend_from_slice(&[0, 0, 0, 0]);
    frame.extend_from_slice(payload);
    stream.write_all(&frame).await.unwrap();

    let mut pong_buf = vec![0u8; 1024];
    let n = tokio::time::timeout(
        tokio::time::Duration::from_secs(3),
        stream.read(&mut pong_buf),
    )
    .await
    .unwrap()
    .unwrap();
    let pong_text = String::from_utf8_lossy(&pong_buf[..n]);
    assert!(
        pong_text.contains("\"pong\""),
        "expected pong WS frame on cookie session, got: {pong_text}"
    );

    server_handle.abort();

    sqlx::query("SELECT pg_advisory_unlock(9001001)")
        .execute(&mut *_lock_conn)
        .await
        .ok();
}
