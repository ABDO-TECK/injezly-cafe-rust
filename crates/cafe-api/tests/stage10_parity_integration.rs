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
async fn stage10_parity_permissions_profile_pos_waiter_kds_manager_and_owner_flows() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 10 parity integration test");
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

    sqlx::query(
        "DELETE FROM table_reservations WHERE table_id IN (SELECT id FROM tables WHERE branch_id = $1 AND number IN (901, 902, 999))",
    )
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM tables WHERE branch_id = $1 AND number IN (901, 902, 999)")
        .bind(seed.main_branch_id)
        .execute(&pool)
        .await
        .unwrap();

    let staff_defs = [
        (
            "stage10_mgr",
            "mgrPass#10",
            "branch_manager",
            "Stage10 Manager",
            "s10_mgr@example.com",
        ),
        (
            "stage10_cashier",
            "cashPass#10",
            "cashier",
            "Stage10 Cashier",
            "s10_cash@example.com",
        ),
        (
            "stage10_waiter",
            "waitPass#10",
            "waiter",
            "Stage10 Waiter",
            "s10_wait@example.com",
        ),
        (
            "stage10_kitchen",
            "kitchPass#10",
            "employee",
            "Stage10 Kitchen",
            "s10_kit@example.com",
        ),
    ];
    for (uname, pass, role, name, email) in staff_defs {
        let p_hash = hash_password(pass).unwrap();
        sqlx::query(
            "INSERT INTO users (username, password, role, branch_id, name, email)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (username) WHERE deleted_at IS NULL
             DO UPDATE SET password = EXCLUDED.password, role = EXCLUDED.role, branch_id = EXCLUDED.branch_id, name = EXCLUDED.name, email = EXCLUDED.email",
        )
        .bind(uname)
        .bind(&p_hash)
        .bind(role)
        .bind(seed.main_branch_id)
        .bind(name)
        .bind(email)
        .execute(&pool)
        .await
        .unwrap();
    }

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.26",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123", "10.0.10.1").await;
    let mgr_token = login_as(&state, "stage10_mgr", "mgrPass#10", "10.0.10.2").await;
    let cashier_token = login_as(&state, "stage10_cashier", "cashPass#10", "10.0.10.3").await;
    let _ = api_call(
        &state,
        "POST",
        "/api/v1/pos/shifts/open",
        &cashier_token,
        Some(json!({ "opening_cash": "0" })),
    )
    .await;
    let waiter_token = login_as(&state, "stage10_waiter", "waitPass#10", "10.0.10.4").await;
    let kitchen_token = login_as(&state, "stage10_kitchen", "kitchPass#10", "10.0.10.5").await;

    // 1. Owner settings: cafe_logo, logo_size, qr_code_url + branch details
    let settings_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(json!({
            "cafe_name": "Injezly Parity Cafe",
            "tax_rate": "14",
            "service_fee_rate": "0",
            "receipt_footer": "شكراً لزيارتكم",
            "cafe_logo": "data:image/png;base64,iVBORw0KGgo=",
            "logo_size": "large",
            "qr_code_url": "https://injezly.example/verify/beta8",
            "timezone": "Africa/Cairo",
            "time_format": "12",
            "show_kitchen_buttons": true,
            "show_financial_details": true
        })),
    )
    .await;
    assert_eq!(settings_resp.status(), StatusCode::OK);
    let settings_json = body_json(settings_resp).await;
    assert_eq!(settings_json["logo_size"], "large");

    let details_resp = api_call(
        &state,
        "GET",
        &format!("/api/v1/owner/branches/{}/details", seed.main_branch_id),
        &owner_token,
        None,
    )
    .await;
    assert_eq!(details_resp.status(), StatusCode::OK);
    let details_json = body_json(details_resp).await;
    assert_eq!(details_json["branch"]["id"], seed.main_branch_id);
    assert!(details_json["staff"].as_array().unwrap().len() >= 4);

    // 2. Shared Profile & Password Change (Waiter)
    let prof_get = api_call(&state, "GET", "/api/v1/auth/profile", &waiter_token, None).await;
    assert_eq!(prof_get.status(), StatusCode::OK);

    let prof_upd = api_call(
        &state,
        "POST",
        "/api/v1/auth/profile",
        &waiter_token,
        Some(json!({
            "name": "Stage10 Waiter Updated",
            "email": "s10_wait@example.com",
            "phone": "01012345678"
        })),
    )
    .await;
    assert_eq!(prof_upd.status(), StatusCode::OK);
    assert_eq!(body_json(prof_upd).await["name"], "Stage10 Waiter Updated");

    let bad_pw = api_call(
        &state,
        "POST",
        "/api/v1/auth/change-password",
        &waiter_token,
        Some(json!({
            "current_password": "wrongPassword",
            "new_password": "waitPass#New10"
        })),
    )
    .await;
    assert_eq!(bad_pw.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let ok_pw = api_call(
        &state,
        "POST",
        "/api/v1/auth/change-password",
        &waiter_token,
        Some(json!({
            "current_password": "waitPass#10",
            "new_password": "waitPass#New10"
        })),
    )
    .await;
    assert_eq!(ok_pw.status(), StatusCode::OK);
    let waiter_token = login_as(&state, "stage10_waiter", "waitPass#New10", "10.0.10.6").await;

    // 3. Manager Table CRUD & Branch Product Pricing + Financial Reports
    let tbl_a_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/tables",
        &mgr_token,
        Some(json!({
            "number": 901,
            "capacity": 4,
            "location": "Terrace"
        })),
    )
    .await;
    assert_eq!(tbl_a_resp.status(), StatusCode::CREATED);
    let tbl_a_id = body_json(tbl_a_resp).await["id"].as_i64().unwrap();

    let tbl_b_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/tables",
        &mgr_token,
        Some(json!({
            "number": 902,
            "capacity": 6,
            "location": "Terrace"
        })),
    )
    .await;
    assert_eq!(tbl_b_resp.status(), StatusCode::CREATED);
    let tbl_b_id = body_json(tbl_b_resp).await["id"].as_i64().unwrap();

    let tbl_upd_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/tables/{tbl_b_id}/update"),
        &mgr_token,
        Some(json!({
            "number": 902,
            "capacity": 8,
            "location": "VIP Terrace"
        })),
    )
    .await;
    assert_eq!(tbl_upd_resp.status(), StatusCode::OK);
    assert_eq!(body_json(tbl_upd_resp).await["capacity"], 8);

    // Temp table create + delete
    let tbl_del_create = api_call(
        &state,
        "POST",
        "/api/v1/manager/tables",
        &mgr_token,
        Some(json!({ "number": 999, "capacity": 2 })),
    )
    .await;
    assert_eq!(tbl_del_create.status(), StatusCode::CREATED);
    let tbl_del_id = body_json(tbl_del_create).await["id"].as_i64().unwrap();
    let tbl_del_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/tables/{tbl_del_id}/delete"),
        &mgr_token,
        Some(json!({})),
    )
    .await;
    assert_eq!(tbl_del_resp.status(), StatusCode::OK);

    let mgr_cat_resp = api_call(&state, "GET", "/api/v1/manager/catalog", &mgr_token, None).await;
    assert_eq!(mgr_cat_resp.status(), StatusCode::OK);
    let mgr_cat_json = body_json(mgr_cat_resp).await;
    let first_cat_id = mgr_cat_json["categories"][0]["id"].as_i64();

    let create_prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/products",
        &mgr_token,
        Some(json!({
            "name": "Stage10 Branch Drink",
            "category_id": first_cat_id,
            "price": "55.00",
            "cost_price": "20.00",
            "use_variants": false,
            "availability": true
        })),
    )
    .await;
    assert_eq!(create_prod_resp.status(), StatusCode::CREATED);
    let created_prod = body_json(create_prod_resp).await;
    let prod_id = created_prod["id"].as_i64().unwrap();
    let variant_id = created_prod["variants"][0]["id"].as_i64().unwrap();

    // Update branch product price
    let upd_prod_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/products/{prod_id}/update"),
        &mgr_token,
        Some(json!({
            "name": "Stage10 Branch Drink",
            "category_id": first_cat_id,
            "price": "60.00",
            "cost_price": "22.00",
            "use_variants": false,
            "availability": true
        })),
    )
    .await;
    assert_eq!(upd_prod_resp.status(), StatusCode::OK);

    // Seed sufficient stock for the created variant in main branch
    sqlx::query(
        "UPDATE inventory SET quantity = 50 WHERE branch_id = $1 AND product_variant_id = $2",
    )
    .bind(seed.main_branch_id)
    .bind(variant_id)
    .execute(&pool)
    .await
    .unwrap();

    // 4. Waiter Merged Reservation + Order Item Qty Edit + 30m Cancel & Restore
    let res_start = (Utc::now() + Duration::minutes(40)).to_rfc3339();
    let merge_resp = api_call(
        &state,
        "POST",
        "/api/v1/floor/reservations/merge",
        &waiter_token,
        Some(json!({
            "table_ids": [tbl_a_id, tbl_b_id],
            "customer_name": "Stage10 Group Guest",
            "customer_phone": "01099887766",
            "reservation_datetime": res_start,
            "persons": 10
        })),
    )
    .await;
    assert_eq!(merge_resp.status(), StatusCode::CREATED);
    let merge_rows = body_json(merge_resp).await;
    let merge_arr = merge_rows.as_array().unwrap();
    assert_eq!(merge_arr.len(), 2);
    let tbl_a_res_id = merge_arr[0]["id"].as_i64().unwrap();

    // Creating a dine-in order on a reserved table must be rejected until seated
    let blocked_reserved_order = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &waiter_token,
        Some(json!({
            "order_type": "dine_in",
            "table_id": tbl_a_id,
            "items": [{ "product_id": prod_id, "variant_id": variant_id, "quantity": 1 }]
        })),
    )
    .await;
    assert_eq!(blocked_reserved_order.status(), StatusCode::CONFLICT);

    // Seat the future reservation early -> table becomes occupied -> order succeeds -> reserving occupied table fails
    let seat_early_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/floor/reservations/{tbl_a_res_id}/status"),
        &waiter_token,
        Some(json!({ "status": "completed" })),
    )
    .await;
    assert_eq!(seat_early_resp.status(), StatusCode::OK);

    let seated_order_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &waiter_token,
        Some(json!({
            "order_type": "dine_in",
            "table_id": tbl_a_id,
            "notes": "Seated guest note",
            "items": [{ "product_id": prod_id, "variant_id": variant_id, "quantity": 1, "notes": "Hot" }]
        })),
    )
    .await;
    assert_eq!(seated_order_resp.status(), StatusCode::CREATED);
    let seated_order_id = body_json(seated_order_resp).await["id"].as_i64().unwrap();

    // Full order edit page backend: update items, per-item note, whole-order note, and cancel cleanup later
    let full_edit_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{seated_order_id}/edit"),
        &waiter_token,
        Some(json!({
            "table_id": tbl_a_id,
            "notes": "Updated kitchen note",
            "items": [
                { "product_id": prod_id, "variant_id": variant_id, "quantity": 2, "notes": "Warm" }
            ]
        })),
    )
    .await;
    assert_eq!(full_edit_resp.status(), StatusCode::OK);
    let full_edit_json = body_json(full_edit_resp).await;
    assert_eq!(full_edit_json["notes"], "Updated kitchen note");
    assert_eq!(full_edit_json["items"][0]["quantity"], 2);
    assert_eq!(full_edit_json["items"][0]["notes"], "Warm");

    // Trying to reserve an occupied table must return 409 Conflict
    let blocked_reserve_occ = api_call(
        &state,
        "POST",
        "/api/v1/floor/reservations",
        &waiter_token,
        Some(json!({
            "table_id": tbl_a_id,
            "customer_name": "Another Guest",
            "reservation_datetime": (Utc::now() + Duration::hours(2)).to_rfc3339(),
            "persons": 2
        })),
    )
    .await;
    assert_eq!(blocked_reserve_occ.status(), StatusCode::CONFLICT);

    // active_only=true returns only pending/confirmed reservations (tbl_a seated is excluded, tbl_b confirmed remains)
    let active_res_resp = api_call(
        &state,
        "GET",
        "/api/v1/floor/reservations?active_only=true",
        &waiter_token,
        None,
    )
    .await;
    assert_eq!(active_res_resp.status(), StatusCode::OK);
    let active_res_json = body_json(active_res_resp).await;
    let active_res_arr = active_res_json.as_array().unwrap();
    assert!(!active_res_arr
        .iter()
        .any(|r| r["id"].as_i64() == Some(tbl_a_res_id)));
    assert!(active_res_arr
        .iter()
        .any(|r| r["table_id"].as_i64() == Some(tbl_b_id)));

    let order_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &cashier_token,
        Some(json!({
            "order_type": "delivery",
            "customer_name": "Stage10 Delivery Customer",
            "customer_phone": "01234567890",
            "customer_address": "15 Nile St",
            "items": [
                {
                    "product_id": prod_id,
                    "variant_id": variant_id,
                    "quantity": 1,
                    "notes": "No sugar"
                }
            ]
        })),
    )
    .await;
    assert_eq!(order_resp.status(), StatusCode::CREATED);
    let order_json = body_json(order_resp).await;
    let order_id = order_json["id"].as_i64().unwrap();
    let item_id = order_json["items"][0]["id"].as_i64().unwrap();

    // Update item quantity 1 -> 3
    let item_upd_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/items/{item_id}/update"),
        &cashier_token,
        Some(json!({ "quantity": 3, "notes": "Extra ice" })),
    )
    .await;
    assert_eq!(item_upd_resp.status(), StatusCode::OK);
    let item_upd_json = body_json(item_upd_resp).await;
    assert_eq!(item_upd_json["items"][0]["quantity"], 3);

    // Barista (employee) cannot mutate item status (403); Cashier/Waiter/Manager can
    let kds_forbidden = api_call(
        &state,
        "POST",
        &format!("/api/v1/orders/{order_id}/items/{item_id}/status"),
        &kitchen_token,
        Some(json!({ "status": "ready" })),
    )
    .await;
    assert_eq!(kds_forbidden.status(), StatusCode::FORBIDDEN);

    let kds_item_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/orders/{order_id}/items/{item_id}/status"),
        &cashier_token,
        Some(json!({ "status": "ready" })),
    )
    .await;
    assert_eq!(kds_item_resp.status(), StatusCode::OK);
    assert_eq!(
        body_json(kds_item_resp).await["items"][0]["status"],
        "ready"
    );

    // Cancel & Restore order within 30 minutes
    let cancel_ord_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/cancel"),
        &cashier_token,
        Some(json!({ "reason": "Wrong entry test" })),
    )
    .await;
    assert_eq!(cancel_ord_resp.status(), StatusCode::OK);
    assert_eq!(body_json(cancel_ord_resp).await["status"], "cancelled");

    let restore_ord_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/restore"),
        &cashier_token,
        Some(json!({})),
    )
    .await;
    assert_eq!(restore_ord_resp.status(), StatusCode::OK);
    assert_eq!(body_json(restore_ord_resp).await["status"], "preparing");

    // 5. Owner Read-Only Billing Guard: Owner and Manager get 403 on /pay; Cashier succeeds
    let owner_pay_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/pay"),
        &owner_token,
        Some(json!({
            "branch_id": seed.main_branch_id,
            "payment_method": "cash",
            "discount": "0"
        })),
    )
    .await;
    assert_eq!(owner_pay_resp.status(), StatusCode::FORBIDDEN);

    let mgr_pay_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/pay"),
        &mgr_token,
        Some(json!({
            "payment_method": "cash",
            "discount": "0"
        })),
    )
    .await;
    assert_eq!(mgr_pay_resp.status(), StatusCode::FORBIDDEN);

    // Verify Manager authorization for discount
    let verify_bad = api_call(
        &state,
        "POST",
        "/api/v1/pos/verify-manager",
        &cashier_token,
        Some(json!({
            "username": "stage10_mgr",
            "password": "wrongPassword",
            "action": "discount"
        })),
    )
    .await;
    assert_eq!(verify_bad.status(), StatusCode::UNAUTHORIZED);

    let verify_ok = api_call(
        &state,
        "POST",
        "/api/v1/pos/verify-manager",
        &cashier_token,
        Some(json!({
            "username": "stage10_mgr",
            "password": "mgrPass#10",
            "action": "discount"
        })),
    )
    .await;
    assert_eq!(verify_ok.status(), StatusCode::OK);
    assert_eq!(body_json(verify_ok).await["authorized"], true);

    // Barista cannot mark order status (403); Waiter picks up from Barista (preparing -> ready) before Cashier payment
    let barista_status_forbidden = api_call(
        &state,
        "POST",
        &format!("/api/v1/orders/{order_id}/status"),
        &kitchen_token,
        Some(json!({ "status": "ready" })),
    )
    .await;
    assert_eq!(barista_status_forbidden.status(), StatusCode::FORBIDDEN);

    let mark_ready_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/orders/{order_id}/status"),
        &cashier_token,
        Some(json!({ "status": "ready" })),
    )
    .await;
    assert_eq!(mark_ready_resp.status(), StatusCode::OK);

    // Cashier pays order -> receives receipt with QR SVG + logo_size
    let pay_ok_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/pay"),
        &cashier_token,
        Some(json!({
            "payment_method": "cash",
            "discount": "5",
            "discount_reason": "VIP"
        })),
    )
    .await;
    assert_eq!(pay_ok_resp.status(), StatusCode::OK);
    let receipt_json = body_json(pay_ok_resp).await;
    let invoice_id = receipt_json["id"].as_i64().unwrap();
    assert_eq!(receipt_json["logo_size"], "large");
    assert!(receipt_json["qr_code_svg"]
        .as_str()
        .unwrap_or("")
        .contains("<svg"));

    // Delivery customer autocomplete search finds customer
    let cust_resp = api_call(
        &state,
        "GET",
        "/api/v1/pos/customers/search?q=012345",
        &cashier_token,
        None,
    )
    .await;
    assert_eq!(cust_resp.status(), StatusCode::OK);
    assert!(!body_json(cust_resp).await.as_array().unwrap().is_empty());

    // Branch Manager financial report & CSV export
    let rpt_resp = api_call(
        &state,
        "GET",
        "/api/v1/manager/reports/financial",
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(rpt_resp.status(), StatusCode::OK);
    assert!(
        body_json(rpt_resp).await["invoices_count"]
            .as_i64()
            .unwrap()
            >= 1
    );

    let csv_resp = api_call(
        &state,
        "GET",
        "/api/v1/manager/reports/export.csv",
        &mgr_token,
        None,
    )
    .await;
    assert_eq!(csv_resp.status(), StatusCode::OK);
    let csv_text = String::from_utf8(body_bytes(csv_resp).await).unwrap();
    assert!(csv_text.contains("section,label,count,amount,extra"));

    // Invoice cancellation: Cashier without manager password fails; with manager password succeeds
    let cancel_inv_bad = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/invoices/{invoice_id}/cancel"),
        &cashier_token,
        Some(json!({ "reason": "Cashier typo" })),
    )
    .await;
    assert_eq!(cancel_inv_bad.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let cancel_inv_ok = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/invoices/{invoice_id}/cancel"),
        &cashier_token,
        Some(json!({
            "reason": "Customer cancelled",
            "manager_username": "stage10_mgr",
            "manager_password": "mgrPass#10"
        })),
    )
    .await;
    assert_eq!(cancel_inv_ok.status(), StatusCode::OK);
    assert_eq!(body_json(cancel_inv_ok).await["status"], "cancelled");
}
