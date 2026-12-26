use axum::body::Body;
use axum::http::{header::AUTHORIZATION, header::CONTENT_TYPE, Request, StatusCode};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use chrono::{Duration, Utc};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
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
async fn stage4_waiter_floor_reservations_requests_kds_and_realtime_hub() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 4 ops/KDS integration test");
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
    sqlx::query("DELETE FROM branch_settings WHERE setting_key = 'barista_workflow_mode'")
        .execute(&pool)
        .await
        .expect("clear branch workflow override for stage4");
    sqlx::query(
        "INSERT INTO system_settings (setting_key, setting_value)
         VALUES ('barista_workflow_mode', 'screen_and_ticket')
         ON CONFLICT (setting_key) DO UPDATE SET setting_value = EXCLUDED.setting_value",
    )
    .execute(&pool)
    .await
    .expect("enable KDS screen mode for stage4");

    let waiter_hash = hash_password("waiterPass#4").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage4_waiter', $1, 'waiter', $2, 'Stage4 Waiter', 's4_waiter@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&waiter_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let kitchen_hash = hash_password("kitchenPass#4").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage4_kitchen', $1, 'employee', $2, 'Stage4 Kitchen', 's4_kitchen@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&kitchen_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let cashier_hash = hash_password("cashierPass#4").unwrap();
    sqlx::query(
        "INSERT INTO users (username, password, role, branch_id, name, email)
         VALUES ('stage4_cashier', $1, 'cashier', $2, 'Stage4 Cashier', 's4_cashier@example.com')
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&cashier_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.31",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.0.4.1").await;
    let waiter_token = login_as(&state, "stage4_waiter", "waiterPass#4", "10.0.4.2").await;
    let kitchen_token = login_as(&state, "stage4_kitchen", "kitchenPass#4", "10.0.4.3").await;
    let cashier_token = login_as(&state, "stage4_cashier", "cashierPass#4", "10.0.4.4").await;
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

    let mut rx = state.realtime.subscribe(seed.main_branch_id).await;

    // Fetch catalog and floor tables to select an available table and product
    let cat_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/pos/catalog")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cat_resp.status(), StatusCode::OK);
    let catalog = body_json(cat_resp).await;
    let prod = &catalog["products"].as_array().unwrap()[0];
    let prod_id = prod["id"].as_i64().unwrap();
    let var_id = prod["variants"].as_array().unwrap()[0]["id"]
        .as_i64()
        .unwrap();

    let tables_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/floor/tables")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(tables_resp.status(), StatusCode::OK);
    let floor_tables = body_json(tables_resp).await;
    let avail_list = floor_tables.as_array().unwrap();
    let order_table_id = avail_list
        .iter()
        .find(|t| t["status"] == "available")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let reserve_table_id = avail_list
        .iter()
        .find(|t| t["status"] == "available" && t["id"].as_i64() != Some(order_table_id))
        .unwrap()["id"]
        .as_i64()
        .unwrap();

    // 1. Waiter creates dine-in order -> shows in KDS queue, floor table, and emits WS event
    let order_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/orders")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(
                    json!({
                        "order_type": "dine_in",
                        "table_id": order_table_id,
                        "items": [
                            { "product_id": prod_id, "variant_id": var_id, "quantity": 1 }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(order_resp.status(), StatusCode::CREATED);
    let order_id = body_json(order_resp).await["id"].as_i64().unwrap();

    let ev1 = rx.recv().await.expect("order_created event");
    assert_eq!(ev1.event, "order_created");
    assert_eq!(ev1.entity_id, order_id);

    let kds_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/kds/queue")
                .header(AUTHORIZATION, format!("Bearer {kitchen_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(kds_resp.status(), StatusCode::OK);
    let kds_list = body_json(kds_resp).await;
    assert!(kds_list
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"].as_i64() == Some(order_id)));

    // 2. Barista display is strictly read-only (403 on status changes); Waiter picks up from Barista (pending -> ready) then delivers to guest/cashier (ready -> delivered)
    let barista_forbidden = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/orders/{order_id}/status"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {kitchen_token}"))
                .body(Body::from(json!({ "status": "preparing" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(barista_forbidden.status(), StatusCode::FORBIDDEN);

    let ready_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/orders/{order_id}/status"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(json!({ "status": "ready" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ready_resp.status(), StatusCode::OK);
    assert_eq!(body_json(ready_resp).await["status"], "ready");

    // Once picked up from Barista (ready), it disappears from the active Barista display queue
    let kds_after_pickup = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/kds/queue")
                .header(AUTHORIZATION, format!("Bearer {kitchen_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(kds_after_pickup.status(), StatusCode::OK);
    assert!(!body_json(kds_after_pickup)
        .await
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"].as_i64() == Some(order_id)));

    let bad_jump = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/orders/{order_id}/status"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(json!({ "status": "pending" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_jump.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let deliv_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/orders/{order_id}/status"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(json!({ "status": "delivered" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(deliv_resp.status(), StatusCode::OK);
    assert_eq!(body_json(deliv_resp).await["status"], "delivered");

    // 3. Auth & branch isolation on WebSocket and KDS routes
    let ws_unauth = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/ws/branch")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ws_unauth.status(), StatusCode::UNAUTHORIZED);

    let ws_cross = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/ws/branch?token={waiter_token}&branch_id={}",
                    seed.main_branch_id + 999
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ws_cross.status(), StatusCode::FORBIDDEN);

    let kds_cross = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/kds/queue?branch_id={}",
                    seed.main_branch_id + 999
                ))
                .header(AUTHORIZATION, format!("Bearer {kitchen_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(kds_cross.status(), StatusCode::FORBIDDEN);

    // 4. Create reservation -> table becomes reserved; cancel -> table available again
    let res_time = (Utc::now() + Duration::hours(2)).to_rfc3339();
    let res_create = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/floor/reservations")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(
                    json!({
                        "table_id": reserve_table_id,
                        "customer_name": "عميل تجربة",
                        "customer_phone": "0100000000",
                        "reservation_datetime": res_time,
                        "persons": 4
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_create.status(), StatusCode::CREATED);
    let res_id = body_json(res_create).await["id"].as_i64().unwrap();

    let status_reserved: String = sqlx::query_scalar("SELECT status FROM tables WHERE id = $1")
        .bind(reserve_table_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status_reserved, "reserved");

    let res_cancel = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/floor/reservations/{res_id}/status"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(json!({ "status": "cancelled" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_cancel.status(), StatusCode::OK);

    let status_avail: String = sqlx::query_scalar("SELECT status FROM tables WHERE id = $1")
        .bind(reserve_table_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status_avail, "available");

    // 5. Table request by waiter (201), waiter respond (403), owner approve (200 creates table)
    let req_create = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/floor/table-requests")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(
                    json!({ "capacity": 6, "location": "التراس", "notes": "ضغط صالة" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(req_create.status(), StatusCode::CREATED);
    let req_id = body_json(req_create).await["id"].as_i64().unwrap();

    let waiter_respond = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/floor/table-requests/{req_id}/respond"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(json!({ "approve": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(waiter_respond.status(), StatusCode::FORBIDDEN);

    let owner_respond = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/floor/table-requests/{req_id}/respond"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .body(Body::from(
                    json!({ "approve": true, "response_notes": "موافق" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(owner_respond.status(), StatusCode::OK);
    let decision = body_json(owner_respond).await;
    assert_eq!(decision["request"]["status"], "approved");
    assert!(decision["created_table"]["id"].as_i64().is_some());

    // 6. Inspect active table order, add & remove items, deliver with release_table=true, and cashier pays
    let cashiers_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/floor/cashiers")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cashiers_resp.status(), StatusCode::OK);
    let cashiers_json = body_json(cashiers_resp).await;
    let cashier_id = cashiers_json.as_array().unwrap()[0]["id"].as_i64().unwrap();

    let t2_order_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/pos/orders")
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(
                    json!({
                        "order_type": "dine_in",
                        "table_id": reserve_table_id,
                        "items": [{ "product_id": prod_id, "variant_id": var_id, "quantity": 1 }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(t2_order_resp.status(), StatusCode::CREATED);
    let t2_order_id = body_json(t2_order_resp).await["id"].as_i64().unwrap();

    let get_detail_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/pos/orders/{t2_order_id}"))
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_detail_resp.status(), StatusCode::OK);
    let detail_json = body_json(get_detail_resp).await;
    assert_eq!(detail_json["items"].as_array().unwrap().len(), 1);

    let add_items_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/pos/orders/{t2_order_id}/items"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(
                    json!({
                        "items": [{ "product_id": prod_id, "variant_id": var_id, "quantity": 2 }]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(add_items_resp.status(), StatusCode::OK);
    let after_add = body_json(add_items_resp).await;
    let added_items = after_add["items"].as_array().unwrap();
    assert_eq!(added_items.len(), 2);
    let second_item_id = added_items[1]["id"].as_i64().unwrap();

    let remove_item_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/pos/orders/{t2_order_id}/items/{second_item_id}/remove"
                ))
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(remove_item_resp.status(), StatusCode::OK);
    assert_eq!(
        body_json(remove_item_resp).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let deliver_release_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/orders/{t2_order_id}/status"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {waiter_token}"))
                .body(Body::from(
                    json!({
                        "status": "delivered",
                        "cashier_id": cashier_id,
                        "release_table": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(deliver_release_resp.status(), StatusCode::OK);
    let released_detail = body_json(deliver_release_resp).await;
    assert_eq!(released_detail["status"], "delivered");
    assert_eq!(released_detail["cashier_id"], cashier_id);

    let tbl_status_after_release: String =
        sqlx::query_scalar("SELECT status FROM tables WHERE id = $1")
            .bind(reserve_table_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(tbl_status_after_release, "available");

    let cashier_pay_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/pos/orders/{t2_order_id}/pay"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(Body::from(json!({ "payment_method": "cash" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cashier_pay_resp.status(), StatusCode::OK);
    assert_eq!(body_json(cashier_pay_resp).await["status"], "completed");
}
