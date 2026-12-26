use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::sync::Mutex;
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

async fn wait_for_frame_count(frames: &Arc<Mutex<Vec<Vec<u8>>>>, expected: usize) {
    for _ in 0..40 {
        if frames.lock().await.len() >= expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

#[tokio::test]
async fn stage7_native_escpos_printers_receipts_kitchen_and_drawer_integration() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 7 printer integration test");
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

    let branch2_id: i64 =
        match sqlx::query_scalar::<_, i64>("SELECT id FROM branches WHERE name = $1 LIMIT 1")
            .bind("Stage7 Branch 2")
            .fetch_optional(&pool)
            .await
            .unwrap()
        {
            Some(id) => id,
            None => sqlx::query_scalar::<_, i64>(
                "INSERT INTO branches (name, address) VALUES ($1, $2) RETURNING id",
            )
            .bind("Stage7 Branch 2")
            .bind("Alexandria")
            .fetch_one(&pool)
            .await
            .unwrap(),
        };

    let cashier_hash = hash_password("cashierPass#7").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage7_cashier', $1, 'cashier', $2, 'Stage7 Cashier', 's7_cash@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&cashier_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let b2_mgr_hash = hash_password("managerPass#7").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage7_b2_mgr', $1, 'branch_manager', $2, 'Stage7 B2 Mgr', 's7_b2@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&b2_mgr_hash)
    .bind(branch2_id)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query("DELETE FROM printers WHERE branch_id = $1 AND name LIKE 'Stage7 %'")
        .bind(seed.main_branch_id)
        .execute(&pool)
        .await
        .unwrap();

    // Start mock TCP/9100 thermal printer listener
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let printer_addr = listener.local_addr().unwrap().to_string();
    let captured_frames: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
    let frames_sink = captured_frames.clone();
    let accept_task = tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let mut buf = Vec::new();
            if sock.read_to_end(&mut buf).await.is_ok() && !buf.is_empty() {
                frames_sink.lock().await.push(buf);
            }
        }
    });

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.31",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    )
    .with_node_meta("desktop-master", "0.0.0.0".to_string(), 8080);

    let owner_token = login_as(&state, "admin", "admin123", "10.0.7.1").await;
    let cashier_token = login_as(&state, "stage7_cashier", "cashierPass#7", "10.0.7.2").await;
    let _ = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/shifts/open")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(json!({ "opening_cash": "0" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let b2_mgr_token = login_as(&state, "stage7_b2_mgr", "managerPass#7", "10.0.7.3").await;

    // 1. Master node diagnostics endpoint
    let node_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/system/node-info")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(node_resp.status(), StatusCode::OK);
    let node_json = body_json(node_resp).await;
    assert_eq!(node_json["version"], "0.2.0-beta.31");
    assert_eq!(node_json["node_mode"], "desktop-master");

    // 2. Owner and Branch Manager get 403 trying to register or list printers (Cashier-only module)
    for forbidden_token in [&owner_token, &b2_mgr_token] {
        let forbidden_list = build_router(state.clone(), None)
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/v1/printers?branch_id={}",
                        seed.main_branch_id
                    ))
                    .header(AUTHORIZATION, format!("Bearer {forbidden_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(forbidden_list.status(), StatusCode::FORBIDDEN);

        let forbidden_post = build_router(state.clone(), None)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/printers")
                    .header(AUTHORIZATION, format!("Bearer {forbidden_token}"))
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "branch_id": seed.main_branch_id,
                            "name": "Unauthorized Printer",
                            "role": "receipt",
                            "connection_type": "preview_only"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(forbidden_post.status(), StatusCode::FORBIDDEN);
    }

    // 3. Cashier creates TCP receipt printer (80mm, auto_cut, cash drawer) & preview-only kitchen printer
    let create_receipt_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/printers")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "branch_id": seed.main_branch_id,
                        "name": "Stage7 TCP Receipt",
                        "role": "receipt",
                        "connection_type": "network_tcp",
                        "target": printer_addr,
                        "paper_width_mm": 80,
                        "copies": 1,
                        "auto_cut": true,
                        "open_cash_drawer": true,
                        "auto_print": true,
                        "is_default": true,
                        "is_active": true,
                        "codepage": 0
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_receipt_resp.status(), StatusCode::CREATED);
    let receipt_printer = body_json(create_receipt_resp).await;
    let receipt_printer_id = receipt_printer["id"].as_i64().unwrap();

    let create_kitchen_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/printers")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "branch_id": seed.main_branch_id,
                        "name": "Stage7 Kitchen Preview",
                        "role": "kitchen",
                        "connection_type": "preview_only",
                        "target": "",
                        "paper_width_mm": 58,
                        "copies": 1,
                        "auto_cut": true,
                        "open_cash_drawer": false,
                        "is_default": true,
                        "is_active": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_kitchen_resp.status(), StatusCode::CREATED);
    let kitchen_printer = body_json(create_kitchen_resp).await;
    let kitchen_printer_id = kitchen_printer["id"].as_i64().unwrap();

    // 4. Branch 2 manager gets 403 accessing Branch 1 printers or test print
    let b2_list_forbidden = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/printers?branch_id={}",
                    seed.main_branch_id
                ))
                .header(AUTHORIZATION, format!("Bearer {b2_mgr_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(b2_list_forbidden.status(), StatusCode::FORBIDDEN);

    let b2_test_forbidden = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/printers/{receipt_printer_id}/test"))
                .header(AUTHORIZATION, format!("Bearer {b2_mgr_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "branch_id": seed.main_branch_id }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(b2_test_forbidden.status(), StatusCode::FORBIDDEN);

    // 5. Cashier sends hardware test print -> verify TCP bytes delivered
    let test_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/printers/{receipt_printer_id}/test"))
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(test_resp.status(), StatusCode::OK);
    let test_json = body_json(test_resp).await;
    assert_eq!(test_json["job"]["status"], "sent");
    assert_eq!(test_json["dispatched_hardware"], true);
    assert!(test_json["escpos_hex_prefix"]
        .as_str()
        .unwrap()
        .starts_with("1b40"));

    wait_for_frame_count(&captured_frames, 1).await;
    {
        let frames = captured_frames.lock().await;
        assert_eq!(frames.len(), 1);
        assert!(frames[0].starts_with(&[0x1B, 0x40]));
        assert!(frames[0].windows(4).any(|w| w == [0x1D, 0x56, 0x42, 0x00]));
    }

    // 6. Checkout an invoice so we can print both Receipt (TCP) & Kitchen Ticket (preview_only)
    let cat_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/pos/catalog")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cat_resp.status(), StatusCode::OK);
    let catalog = body_json(cat_resp).await;
    let first_product = catalog["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["variants"]
                .as_array()
                .map(|v| !v.is_empty())
                .unwrap_or(false)
        })
        .unwrap();
    let product_id = first_product["id"].as_i64().unwrap();
    let variant_id = first_product["variants"][0]["id"].as_i64().unwrap();

    // Ensure healthy stock in main branch
    sqlx::query(
        "UPDATE inventory SET quantity = GREATEST(quantity, 20)
         WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(variant_id)
    .execute(&pool)
    .await
    .unwrap();

    let checkout_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/checkout")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "order_type": "takeaway",
                        "payment_method": "cash",
                        "items": [{
                            "product_id": product_id,
                            "variant_id": variant_id,
                            "quantity": 1
                        }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(checkout_resp.status(), StatusCode::CREATED);
    let invoice_json = body_json(checkout_resp).await;
    let invoice_id = invoice_json["id"].as_i64().unwrap();
    let order_id = invoice_json["order_id"].as_i64().unwrap();

    // Auto-printing on checkout dispatches frame #2 (receipt) automatically
    wait_for_frame_count(&captured_frames, 2).await;

    // Print receipt manually -> delivered over TCP with cash drawer kick + cut (frame #3)
    let print_receipt_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/print/receipt/{invoice_id}"))
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(print_receipt_resp.status(), StatusCode::OK);
    let print_receipt_json = body_json(print_receipt_resp).await;
    assert_eq!(print_receipt_json["job"]["status"], "sent");
    assert_eq!(print_receipt_json["job"]["job_type"], "receipt");

    wait_for_frame_count(&captured_frames, 3).await;
    {
        let frames = captured_frames.lock().await;
        assert_eq!(frames.len(), 3);
        assert!(frames[2].windows(2).any(|w| w == [0x1B, 0x70]));
        assert!(frames[2].windows(4).any(|w| w == [0x1D, 0x56, 0x42, 0x00]));
    }

    // Print kitchen ticket -> previewed without drawer kick
    let print_kitchen_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/print/kitchen/{order_id}"))
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(print_kitchen_resp.status(), StatusCode::OK);
    let print_kitchen_json = body_json(print_kitchen_resp).await;
    assert_eq!(print_kitchen_json["job"]["status"], "previewed");
    assert_eq!(print_kitchen_json["dispatched_hardware"], false);
    assert!(print_kitchen_json["preview_text"]
        .as_str()
        .unwrap()
        .contains("KITCHEN #"));

    // Trigger manual cash drawer pulse -> TCP frame #4
    let drawer_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/print/cash-drawer")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(drawer_resp.status(), StatusCode::OK);
    let drawer_json = body_json(drawer_resp).await;
    assert_eq!(drawer_json["job"]["job_type"], "drawer_kick");

    wait_for_frame_count(&captured_frames, 4).await;
    {
        let frames = captured_frames.lock().await;
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[3], vec![0x1B, 0x40, 0x1B, 0x70, 0x00, 0x19, 0xFA]);
    }

    // 7. Verify audit log of print jobs (Cashier only)
    let jobs_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/printers/jobs?branch_id={}&limit=20",
                    seed.main_branch_id
                ))
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(jobs_resp.status(), StatusCode::OK);
    let jobs = body_json(jobs_resp).await;
    let job_types: Vec<&str> = jobs
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|j| j["job_type"].as_str())
        .collect();
    assert!(job_types.contains(&"test_slip"));
    assert!(job_types.contains(&"receipt"));
    assert!(job_types.contains(&"kitchen_ticket"));
    assert!(job_types.contains(&"drawer_kick"));

    // 8. Cashier updates & deletes test printers cleanly
    let update_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/printers/{kitchen_printer_id}/update"))
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "branch_id": seed.main_branch_id,
                        "name": "Stage7 Kitchen 80",
                        "role": "kitchen",
                        "connection_type": "preview_only",
                        "target": "",
                        "paper_width_mm": 80,
                        "copies": 2,
                        "auto_cut": true,
                        "open_cash_drawer": false,
                        "is_default": true,
                        "is_active": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(update_resp.status(), StatusCode::OK);
    assert_eq!(body_json(update_resp).await["copies"], 2);

    for pid in [receipt_printer_id, kitchen_printer_id] {
        let del_resp = build_router(state.clone(), None)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!(
                        "/api/v1/printers/{pid}/delete?branch_id={}",
                        seed.main_branch_id
                    ))
                    .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del_resp.status(), StatusCode::OK);
    }

    accept_task.abort();
}
