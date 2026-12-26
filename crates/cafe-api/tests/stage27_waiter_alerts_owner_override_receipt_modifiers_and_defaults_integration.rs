use axum::body::Body;
use axum::http::{
    header::{AUTHORIZATION, CONTENT_TYPE},
    Request, StatusCode,
};
use cafe_api::{build_router, AppState};
use cafe_db::{run_migrations, seed::seed_defaults, system_repo};
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::time::Duration;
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
        .header("x-forwarded-for", "10.0.27.10");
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
                .header("x-forwarded-for", "10.0.27.1")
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
async fn stage27_waiter_alerts_owner_override_receipt_modifiers_and_defaults() {
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping Stage 27 integration test");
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
    sqlx::query(
        "DELETE FROM system_settings WHERE setting_key IN ('last_valid_time', 'print_template_config', 'qr_code_url')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.32",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    );

    let owner_token = login_as(&state, "admin", "admin123").await;

    // Prepare test staff for branch
    sqlx::query(
        "UPDATE users SET deleted_at = NOW()
         WHERE username IN ('s27_mgr', 's27_cashier', 's27_waiter', 's27_barista')
           AND deleted_at IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    for (uname, role, label) in [
        ("s27_mgr", "branch_manager", "Stage27 Manager"),
        ("s27_cashier", "cashier", "Stage27 Cashier"),
        ("s27_waiter", "waiter", "Stage27 Waiter"),
        ("s27_barista", "employee", "Stage27 Barista"),
    ] {
        let r = api_call(
            &state,
            "POST",
            "/api/v1/owner/users",
            &owner_token,
            Some(json!({
                "username": uname,
                "password": "passWord#27",
                "name": label,
                "role": role,
                "branch_id": branch_id
            })),
        )
        .await;
        assert_eq!(r.status(), StatusCode::CREATED, "failed creating {uname}");
    }

    let mgr_token = login_as(&state, "s27_mgr", "passWord#27").await;
    let cashier_token = login_as(&state, "s27_cashier", "passWord#27").await;
    let waiter_token = login_as(&state, "s27_waiter", "passWord#27").await;
    let barista_token = login_as(&state, "s27_barista", "passWord#27").await;

    // 1) Default track_inventory == false when omitted on owner & manager product create
    let owner_prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/products",
        &owner_token,
        Some(json!({
            "name": "Stage27 Owner Untracked",
            "price": 35.0,
            "use_variants": false,
            "availability": true,
            "requires_barista": true,
            "branch_ids": [branch_id]
        })),
    )
    .await;
    assert_eq!(owner_prod_resp.status(), StatusCode::CREATED);
    let owner_prod = body_json(owner_prod_resp).await;
    assert_eq!(owner_prod["track_inventory"], false);
    let prod_id = owner_prod["id"].as_i64().unwrap();

    let mgr_prod_resp = api_call(
        &state,
        "POST",
        "/api/v1/manager/products",
        &mgr_token,
        Some(json!({
            "branch_id": branch_id,
            "name": "Stage27 Mgr Untracked",
            "price": 20.0,
            "use_variants": false,
            "availability": true
        })),
    )
    .await;
    assert_eq!(mgr_prod_resp.status(), StatusCode::CREATED);
    let mgr_prod = body_json(mgr_prod_resp).await;
    assert_eq!(mgr_prod["track_inventory"], false);

    // 2) Owner settings authority ("الأدمن فوق كل شئ") + waiter notification settings
    let mut mgr_cfg = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/manager/settings?branch_id={branch_id}"),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    mgr_cfg["branch_id"] = json!(branch_id);
    mgr_cfg["tax_rate"] = json!("12");
    mgr_cfg["barista_workflow_mode"] = json!("screen_only");
    let save_mgr = api_call(
        &state,
        "POST",
        "/api/v1/manager/settings",
        &mgr_token,
        Some(mgr_cfg),
    )
    .await;
    assert_eq!(save_mgr.status(), StatusCode::OK);
    let saved_mgr_json = body_json(save_mgr).await;
    assert_eq!(saved_mgr_json["tax_rate"], "12");
    assert_eq!(saved_mgr_json["has_overrides"], true);

    let mut owner_cfg =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    assert_eq!(owner_cfg["qr_code_url"], "https://injezly.com/");

    owner_cfg["tax_rate"] = json!("15");
    owner_cfg["barista_workflow_mode"] = json!("screen_and_ticket");
    owner_cfg["require_open_shift_for_sales"] = json!(false);
    owner_cfg["waiter_notifications_enabled"] = json!(true);
    owner_cfg["waiter_sound_enabled"] = json!(true);
    owner_cfg["waiter_sound_preset"] = json!("bell");
    owner_cfg["waiter_custom_sound"] = json!("");
    owner_cfg["waiter_custom_sound_name"] = json!("");

    let save_owner = api_call(
        &state,
        "POST",
        "/api/v1/owner/settings",
        &owner_token,
        Some(owner_cfg.clone()),
    )
    .await;
    assert_eq!(save_owner.status(), StatusCode::OK);

    // Branch must immediately reflect Owner's global save with stale overrides cleared
    let branch_after_global = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/manager/settings?branch_id={branch_id}"),
            &mgr_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(branch_after_global["tax_rate"], "15");
    assert_eq!(
        branch_after_global["barista_workflow_mode"],
        "screen_and_ticket"
    );
    assert_eq!(branch_after_global["has_overrides"], false);
    assert_eq!(branch_after_global["waiter_sound_preset"], "bell");

    // Workflow settings expose waiter notification fields
    let wf = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/ops/workflow-settings?branch_id={branch_id}"),
            &waiter_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(wf["waiter_notifications_enabled"], true);
    assert_eq!(wf["waiter_sound_enabled"], true);
    assert_eq!(wf["waiter_sound_preset"], "bell");

    // Owner setting a specific branch only affects that branch, not global settings
    let mut owner_branch_cfg = branch_after_global.clone();
    owner_branch_cfg["branch_id"] = json!(branch_id);
    owner_branch_cfg["tax_rate"] = json!("8");
    let save_owner_branch = api_call(
        &state,
        "POST",
        &format!("/api/v1/manager/settings?branch_id={branch_id}"),
        &owner_token,
        Some(owner_branch_cfg),
    )
    .await;
    assert_eq!(save_owner_branch.status(), StatusCode::OK);

    let global_still =
        body_json(api_call(&state, "GET", "/api/v1/owner/settings", &owner_token, None).await)
            .await;
    assert_eq!(global_still["tax_rate"], "15");

    let branch_specific = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/manager/settings?branch_id={branch_id}"),
            &owner_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(branch_specific["tax_rate"], "8");

    // 3) Barista finishing a dine-in order emits `barista_order_ready` realtime event
    let table_id: i64 =
        sqlx::query_scalar("SELECT id FROM tables WHERE branch_id = $1 ORDER BY number LIMIT 1")
            .bind(branch_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    // Create modifier group with BOTH a paid modifier and a free modifier
    let mod_resp = api_call(
        &state,
        "POST",
        "/api/v1/owner/modifiers",
        &owner_token,
        Some(json!({
            "name": "Stage27 Addons",
            "selection_mode": "multiple",
            "is_required": false,
            "is_active": true,
            "product_ids": [prod_id],
            "options": [
                { "name": "شوت إضافي ستيج27", "price": 10.0, "is_active": true },
                { "name": "بدون سكر ستيج27", "price": 0.0, "is_active": true }
            ]
        })),
    )
    .await;
    assert_eq!(mod_resp.status(), StatusCode::CREATED);
    let mod_group = body_json(mod_resp).await;
    let paid_opt_id = mod_group["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "شوت إضافي ستيج27")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let free_opt_id = mod_group["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "بدون سكر ستيج27")
        .unwrap()["id"]
        .as_i64()
        .unwrap();

    let mut rx = state.realtime.subscribe(branch_id).await;

    let order_resp = api_call(
        &state,
        "POST",
        "/api/v1/pos/orders",
        &waiter_token,
        Some(json!({
            "branch_id": branch_id,
            "order_type": "dine_in",
            "table_id": table_id,
            "items": [{
                "product_id": prod_id,
                "quantity": 1,
                "modifier_option_ids": [paid_opt_id, free_opt_id]
            }]
        })),
    )
    .await;
    assert_eq!(order_resp.status(), StatusCode::CREATED);
    let order = body_json(order_resp).await;
    let order_id = order["id"].as_i64().unwrap();

    let dismiss_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/kds/takeaway/{order_id}/dismiss"),
        &barista_token,
        Some(json!({ "branch_id": branch_id })),
    )
    .await;
    assert_eq!(dismiss_resp.status(), StatusCode::OK);

    let mut saw_ready_event = false;
    for _ in 0..10 {
        match tokio::time::timeout(Duration::from_millis(500), rx.recv()).await {
            Ok(Ok(ev)) if ev.event == "barista_order_ready" && ev.entity_id == order_id => {
                saw_ready_event = true;
                break;
            }
            Ok(Ok(_)) => continue,
            _ => break,
        }
    }
    assert!(
        saw_ready_event,
        "expected barista_order_ready event for order #{order_id}"
    );

    // 4) Receipt defaults (Calibri + https://injezly.com/) & modifiers_display_mode
    let pay_resp = api_call(
        &state,
        "POST",
        &format!("/api/v1/pos/orders/{order_id}/pay"),
        &cashier_token,
        Some(json!({
            "branch_id": branch_id,
            "payment_method": "cash",
            "amount_paid": 100.0
        })),
    )
    .await;
    assert_eq!(pay_resp.status(), StatusCode::OK);
    let paid_json = body_json(pay_resp).await;
    let invoice_id = paid_json["invoice"]["id"].as_i64().unwrap();

    // Default receipt HTML uses Calibri and displays both modifiers
    let default_html_json = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/print/receipt/{invoice_id}/html?branch_id={branch_id}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await;
    let default_html = default_html_json["html"].as_str().unwrap();
    assert!(default_html.contains("'Calibri'"));
    assert!(default_html.contains("شوت إضافي ستيج27"));
    assert!(default_html.contains("بدون سكر ستيج27"));

    let mut prn_cfg = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/printers/settings?branch_id={branch_id}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await;
    assert_eq!(prn_cfg["template"]["typography"]["global_font"], "calibri");
    assert_eq!(
        prn_cfg["template"]["receipt_columns"]["modifiers_display_mode"],
        "all"
    );

    // Switch to paid_only
    prn_cfg["template"]["receipt_columns"]["modifiers_display_mode"] = json!("paid_only");
    let save_paid_only = api_call(
        &state,
        "POST",
        &format!("/api/v1/printers/settings?branch_id={branch_id}"),
        &cashier_token,
        Some(prn_cfg.clone()),
    )
    .await;
    assert_eq!(save_paid_only.status(), StatusCode::OK);

    let paid_only_html = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/print/receipt/{invoice_id}/html?branch_id={branch_id}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(paid_only_html.contains("شوت إضافي ستيج27"));
    assert!(!paid_only_html.contains("بدون سكر ستيج27"));

    // Switch to none
    prn_cfg["template"]["receipt_columns"]["modifiers_display_mode"] = json!("none");
    let save_none = api_call(
        &state,
        "POST",
        &format!("/api/v1/printers/settings?branch_id={branch_id}"),
        &cashier_token,
        Some(prn_cfg),
    )
    .await;
    assert_eq!(save_none.status(), StatusCode::OK);

    let none_html = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/print/receipt/{invoice_id}/html?branch_id={branch_id}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!none_html.contains("شوت إضافي ستيج27"));
    assert!(!none_html.contains("بدون سكر ستيج27"));

    // Kitchen ticket ALWAYS shows both paid and free modifiers
    let kitchen_html = body_json(
        api_call(
            &state,
            "GET",
            &format!("/api/v1/print/kitchen/{order_id}/html?branch_id={branch_id}"),
            &cashier_token,
            None,
        )
        .await,
    )
    .await["html"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(kitchen_html.contains("شوت إضافي ستيج27"));
    assert!(kitchen_html.contains("بدون سكر ستيج27"));

    // Cleanup print template & branch overrides
    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'print_template_config'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM branch_settings WHERE branch_id = $1")
        .bind(branch_id)
        .execute(&pool)
        .await
        .unwrap();
}
