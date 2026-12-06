use axum::extract::{Path, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use axum::routing::get;
use axum::Router;
use cafe_api::{build_router, AppState};
use cafe_db::system_repo;
use cafe_security::activation::{generate_serial, read_hardware_fingerprint};
use cafe_security::password::hash_password;
use cafe_updater::manifest::{ArtifactInfo, DeltaArtifact, ReleaseManifest, UpdateChannel};
use cafe_updater::patch::{create_app_bundle_zip, create_delta_patch, sha256_file};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use std::fs;
use std::path::Path as StdPath;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower::ServiceExt;

async fn setup_test_db() -> Option<sqlx::PgPool> {
    let url = std::env::var("DATABASE_URL").ok()?;
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .ok()?;
    cafe_db::run_migrations(&pool).await.ok()?;
    let admin_hash = hash_password("admin123").ok()?;
    cafe_db::seed::seed_defaults(&pool, &admin_hash)
        .await
        .ok()?;
    Some(pool)
}

async fn body_json(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

async fn login_as(state: &AppState, username: &str, password: &str, ip: &str) -> String {
    let app = build_router(state.clone(), None);
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-for", ip)
                .body(axum::body::Body::from(
                    serde_json::to_vec(&json!({
                        "username": username,
                        "password": password
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "login failed for {username}");
    let json = body_json(resp).await;
    json["token"].as_str().unwrap().to_string()
}

fn write_mock_install(dir: &StdPath, seed: u8, tag: &str) {
    fs::create_dir_all(dir.join("web/dist/assets")).unwrap();
    fs::create_dir_all(dir.join("scripts")).unwrap();

    let mut exe = vec![0x5Au8; 256 * 1024];
    for (idx, byte) in exe.iter_mut().enumerate().step_by(71) {
        *byte = ((idx as u8) ^ 0x33).wrapping_add(5);
    }
    exe[4096..4128].fill(seed);
    fs::write(dir.join("InjezlyCafe.exe"), &exe).unwrap();
    fs::write(dir.join("cafe-server.exe"), b"unchanged-server").unwrap();
    fs::write(
        dir.join("web/dist/index.html"),
        format!("<html>{tag}</html>"),
    )
    .unwrap();
    fs::write(
        dir.join(format!("web/dist/assets/app-{tag}.js")),
        format!("console.log('{tag}');"),
    )
    .unwrap();
    fs::write(dir.join("scripts/init-db.ps1"), b"# init-db").unwrap();
}

#[derive(Clone)]
struct MockFeedState {
    feed_json: Arc<Vec<u8>>,
    artifacts_dir: std::path::PathBuf,
}

async fn serve_feed(
    State(st): State<MockFeedState>,
) -> (
    StatusCode,
    [(axum::http::header::HeaderName, &'static str); 1],
    Vec<u8>,
) {
    (
        StatusCode::OK,
        [(CONTENT_TYPE, "application/json")],
        (*st.feed_json).clone(),
    )
}

async fn serve_artifact(
    State(st): State<MockFeedState>,
    Path(filename): Path<String>,
) -> Result<Vec<u8>, StatusCode> {
    if filename.contains("..") || filename.contains('/') || filename.contains('\\') {
        return Err(StatusCode::BAD_REQUEST);
    }
    fs::read(st.artifacts_dir.join(filename)).map_err(|_| StatusCode::NOT_FOUND)
}

#[tokio::test]
async fn stage9_updater_channels_binary_delta_and_local_patch() {
    let Some(pool) = setup_test_db().await else {
        eprintln!("skipping stage9_updater_integration: DATABASE_URL not reachable");
        return;
    };

    let mut _lock_conn = pool.acquire().await.expect("acquire lock connection");
    sqlx::query("SELECT pg_advisory_lock(9001001)")
        .execute(&mut *_lock_conn)
        .await
        .expect("acquire global integration lock");

    let seed = cafe_db::seed::seed_defaults(&pool, &hash_password("admin123").unwrap())
        .await
        .unwrap();

    let fp = read_hardware_fingerprint();
    let expected_serial = generate_serial(&fp.processor_id, &fp.hdd_id, "INJEZLY_CAFE_2024");
    system_repo::activate_system(&pool, &expected_serial, &fp.processor_id, &fp.hdd_id)
        .await
        .expect("activate system");

    sqlx::query("DELETE FROM system_settings WHERE setting_key = 'last_valid_time'")
        .execute(&pool)
        .await
        .expect("reset clock");

    let cashier_hash = hash_password("cashierPass#9").unwrap();
    sqlx::query(
        "INSERT INTO users (username, name, email, password, role, branch_id)
         VALUES ('stage9_cashier', 'Cashier Nine', 'c9@injezly.local', $1, 'cashier', $2)
         ON CONFLICT (username) WHERE deleted_at IS NULL
         DO UPDATE SET password = EXCLUDED.password, branch_id = EXCLUDED.branch_id",
    )
    .bind(&cashier_hash)
    .bind(seed.main_branch_id)
    .execute(&pool)
    .await
    .unwrap();

    let tmp_root = std::env::temp_dir().join(format!(
        "injezly_stage9_test_{}_{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&tmp_root);
    let install_dir = tmp_root.join("install");
    let new_beta_dir = tmp_root.join("new_beta");
    let new_stable_dir = tmp_root.join("new_stable");
    let updates_dir = tmp_root.join("updates");
    let feed_artifacts = tmp_root.join("artifacts");
    fs::create_dir_all(&feed_artifacts).unwrap();

    write_mock_install(&install_dir, 1, "b5");
    write_mock_install(&new_beta_dir, 2, "b6");
    write_mock_install(&new_stable_dir, 3, "v1");

    let delta_name = "Injezly-Cafe-delta-0.2.0-beta.5-to-0.2.0-beta.6.injzpatch";
    let delta_path = feed_artifacts.join(delta_name);
    let delta_meta = create_delta_patch(
        &install_dir,
        &new_beta_dir,
        "0.2.0-beta.5",
        "0.2.0-beta.6",
        UpdateChannel::Beta,
        &delta_path,
    )
    .unwrap();

    let bundle_name = "Injezly-Cafe-0.2.0-beta.6-app-files.zip";
    let bundle_path = feed_artifacts.join(bundle_name);
    let beta_files = create_app_bundle_zip(&new_beta_dir, &bundle_path).unwrap();

    let stable_bundle_name = "Injezly-Cafe-1.0.0-app-files.zip";
    let stable_bundle_path = feed_artifacts.join(stable_bundle_name);
    let stable_files = create_app_bundle_zip(&new_stable_dir, &stable_bundle_path).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base_url = format!("http://{addr}");

    let manifest_beta = ReleaseManifest {
        schema_version: 1,
        version: "0.2.0-beta.6".to_string(),
        channel: UpdateChannel::Beta,
        published_at: "2026-12-06T12:00:00Z".to_string(),
        notes: "Beta 6 delta update".to_string(),
        full_setup: Some(ArtifactInfo {
            filename: "Injezly-Cafe-0.2.0-beta.6-Windows-x64-Setup.exe".to_string(),
            size: 49_000_000,
            sha256: "setup-sha".to_string(),
            download_url: Some(format!("{base_url}/files/setup-beta6.exe")),
        }),
        app_bundle: Some(ArtifactInfo {
            filename: bundle_name.to_string(),
            size: fs::metadata(&bundle_path).unwrap().len(),
            sha256: sha256_file(&bundle_path).unwrap(),
            download_url: Some(format!("{base_url}/files/{bundle_name}")),
        }),
        deltas: vec![DeltaArtifact {
            from_version: "0.2.0-beta.5".to_string(),
            filename: delta_name.to_string(),
            size: fs::metadata(&delta_path).unwrap().len(),
            sha256: sha256_file(&delta_path).unwrap(),
            changed_files: delta_meta
                .entries
                .iter()
                .filter(|e| e.op != cafe_updater::manifest::PatchOp::Delete)
                .count(),
            deleted_files: delta_meta
                .entries
                .iter()
                .filter(|e| e.op == cafe_updater::manifest::PatchOp::Delete)
                .count(),
            download_url: Some(format!("{base_url}/files/{delta_name}")),
        }],
        files: beta_files,
    };

    let manifest_stable = ReleaseManifest {
        schema_version: 1,
        version: "1.0.0".to_string(),
        channel: UpdateChannel::Stable,
        published_at: "2026-12-08T12:00:00Z".to_string(),
        notes: "Production v1.0.0 release".to_string(),
        full_setup: Some(ArtifactInfo {
            filename: "Injezly-Cafe-1.0.0-Windows-x64-Setup.exe".to_string(),
            size: 49_500_000,
            sha256: "stable-setup-sha".to_string(),
            download_url: Some(format!("{base_url}/files/setup-1.0.0.exe")),
        }),
        app_bundle: Some(ArtifactInfo {
            filename: stable_bundle_name.to_string(),
            size: fs::metadata(&stable_bundle_path).unwrap().len(),
            sha256: sha256_file(&stable_bundle_path).unwrap(),
            download_url: Some(format!("{base_url}/files/{stable_bundle_name}")),
        }),
        deltas: Vec::new(),
        files: stable_files,
    };

    let feed_json = serde_json::to_vec(&json!({
        "releases": [manifest_beta, manifest_stable]
    }))
    .unwrap();

    let feed_router = Router::new()
        .route("/feed.json", get(serve_feed))
        .route("/files/{filename}", get(serve_artifact))
        .with_state(MockFeedState {
            feed_json: Arc::new(feed_json),
            artifacts_dir: feed_artifacts.clone(),
        });

    let server_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, feed_router).await;
    });

    let state = AppState::new(
        Some(pool.clone()),
        "0.2.0-beta.5",
        "INJEZLY_CAFE_2024".to_string(),
        false,
    )
    .with_update_paths(install_dir.clone(), updates_dir.clone());

    let owner_token = login_as(&state, "admin", "admin123", "10.0.9.1").await;
    let cashier_token = login_as(&state, "stage9_cashier", "cashierPass#9", "10.0.9.2").await;

    // 1. RBAC: non-owner gets 403
    let cashier_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .uri("/api/v1/owner/updates/config")
                .header(AUTHORIZATION, format!("Bearer {cashier_token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cashier_resp.status(), StatusCode::FORBIDDEN);

    // 2. Configure mock feed on Beta channel
    let cfg_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/updates/config")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(
                    serde_json::to_vec(&json!({
                        "channel": "beta",
                        "custom_feed_url": format!("{base_url}/feed.json")
                    }))
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cfg_resp.status(), StatusCode::OK);

    // 3. Check updates: receives Stable v1.0.0 as latest on Beta channel? Wait — Beta includes 1.0.0 if 1.0.0 > 0.2.0-beta.6, OR wait:
    // 1.0.0 > 0.2.0-beta.6 in semver, and stable_migration_available is true! Let's check check response:
    let check_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/updates/check")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(b"{}".to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(check_resp.status(), StatusCode::OK);
    let check_json = body_json(check_resp).await;
    assert_eq!(check_json["update_available"], true);
    assert_eq!(check_json["stable_migration_available"], true);
    assert_eq!(check_json["latest_stable_version"], "1.0.0");

    // 4. Download via HTTP & stage diff, verify staged SHA-256 matches target
    let dl_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/owner/updates/download")
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .header(CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(b"{}".to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(dl_resp.status(), StatusCode::OK);
    let dl_json = body_json(dl_resp).await;
    assert_eq!(dl_json["target_version"], "1.0.0");
    assert!(dl_json["reconstructed_files"].as_u64().unwrap() >= 2);
    assert_eq!(
        sha256_file(&updates_dir.join("staged/files/InjezlyCafe.exe")).unwrap(),
        sha256_file(&new_stable_dir.join("InjezlyCafe.exe")).unwrap()
    );

    // 5. Offline binary delta upload (/owner/updates/stage-local)
    let delta_bytes = fs::read(&delta_path).unwrap();
    let local_resp = build_router(state.clone(), None)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/api/v1/owner/updates/stage-local?filename={delta_name}"
                ))
                .header(AUTHORIZATION, format!("Bearer {owner_token}"))
                .header(CONTENT_TYPE, "application/octet-stream")
                .body(axum::body::Body::from(delta_bytes))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(local_resp.status(), StatusCode::OK);
    let local_json = body_json(local_resp).await;
    assert_eq!(local_json["target_version"], "0.2.0-beta.6");
    assert_eq!(local_json["transfer_mode"], "binary_delta");
    assert_eq!(
        sha256_file(&updates_dir.join("staged/files/InjezlyCafe.exe")).unwrap(),
        sha256_file(&new_beta_dir.join("InjezlyCafe.exe")).unwrap()
    );

    server_handle.abort();
    let _ = fs::remove_dir_all(&tmp_root);
}
