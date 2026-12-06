pub mod applier;
pub mod client;
pub mod manifest;
pub mod patch;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum UpdaterError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Zip archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("HTTP client error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Invalid update path: {0}")]
    InvalidPath(String),
    #[error("SHA-256 verification failed for {item} (expected {expected}, got {actual})")]
    HashMismatch {
        item: String,
        expected: String,
        actual: String,
    },
    #[error("Update patch error: {0}")]
    Patch(String),
    #[error("Update feed error: {0}")]
    Feed(String),
    #[error("Update configuration error: {0}")]
    Config(String),
}

#[cfg(test)]
mod tests {
    use crate::client::{resolve_channel_manifests, UpdateFeedConfig};
    use crate::manifest::{
        ArtifactInfo, DeltaArtifact, PatchOp, ReleaseManifest, TransferMode, UpdateChannel,
    };
    use crate::patch::{
        apply_delta_patch_to_staging, create_app_bundle_zip, create_delta_patch,
        scan_app_directory, sha256_file, sha256_hex, stage_app_bundle_diff,
    };
    use std::fs;
    use std::path::Path;

    fn temp_test_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "injezly_updater_test_{}_{}_{}",
            tag,
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_sample_tree(root: &Path, binary_seed: u8, web_version: &str) {
        fs::create_dir_all(root.join("web/dist/assets")).unwrap();
        fs::create_dir_all(root.join("scripts")).unwrap();
        fs::create_dir_all(root.join("pgsql/bin")).unwrap();

        // Simulate a 512 KB compiled executable where almost all bytes stay identical.
        let mut exe_bytes = vec![0x4Au8; 512 * 1024];
        for (i, b) in exe_bytes.iter_mut().enumerate().step_by(97) {
            *b = ((i as u8) ^ 0xA5).wrapping_add(1);
        }
        exe_bytes[1024..1040].fill(binary_seed);
        exe_bytes[250_000..250_032].fill(binary_seed.wrapping_add(7));

        fs::write(root.join("InjezlyCafe.exe"), &exe_bytes).unwrap();
        fs::write(root.join("cafe-server.exe"), b"server-unchanged-binary").unwrap();
        fs::write(root.join("vcruntime140.dll"), b"msvc-runtime-unchanged").unwrap();
        fs::write(
            root.join("web/dist/index.html"),
            format!("<html>{web_version}</html>"),
        )
        .unwrap();
        fs::write(
            root.join(format!("web/dist/assets/index-{web_version}.js")),
            format!("console.log('{web_version}');"),
        )
        .unwrap();
        fs::write(root.join("scripts/init-db.ps1"), b"# init-db").unwrap();
        // Should NEVER be tracked in app updates:
        fs::write(root.join("pgsql/bin/postgres.exe"), b"pg-binary").unwrap();
        fs::write(root.join(".env"), b"DATABASE_URL=secret").unwrap();
    }

    #[test]
    fn binary_delta_patch_reconstructs_exact_target_with_high_savings() {
        let root = temp_test_dir("delta_roundtrip");
        let old_dir = root.join("old");
        let new_dir = root.join("new");
        let install_dir = root.join("installed");
        let staging_dir = root.join("staged");
        let patch_path = root.join("patch.injzpatch");

        write_sample_tree(&old_dir, 1, "b4");
        write_sample_tree(&new_dir, 2, "b5");
        write_sample_tree(&install_dir, 1, "b4");

        // Ignored files check
        let tracked = scan_app_directory(&old_dir).unwrap();
        assert!(!tracked.iter().any(|d| d.path.starts_with("pgsql/")));
        assert!(!tracked.iter().any(|d| d.path == ".env"));

        let meta = create_delta_patch(
            &old_dir,
            &new_dir,
            "0.2.0-beta.4",
            "0.2.0-beta.5",
            UpdateChannel::Beta,
            &patch_path,
        )
        .unwrap();

        // Unchanged cafe-server.exe, vcruntime140.dll, scripts/init-db.ps1 were skipped!
        assert!(!meta
            .entries
            .iter()
            .any(|e| e.path == "cafe-server.exe" || e.path == "vcruntime140.dll"));

        let exe_entry = meta
            .entries
            .iter()
            .find(|e| e.path == "InjezlyCafe.exe")
            .expect("exe entry");
        assert_eq!(exe_entry.op, PatchOp::Bsdiff);
        assert!(exe_entry.payload_size < (512 * 1024) / 10);

        let del_entry = meta
            .entries
            .iter()
            .find(|e| e.path == "web/dist/assets/index-b4.js")
            .expect("old hashed js deleted");
        assert_eq!(del_entry.op, PatchOp::Delete);

        let staged = apply_delta_patch_to_staging(&install_dir, &patch_path, &staging_dir).unwrap();
        assert_eq!(staged.deleted_files, 1);
        assert_eq!(
            sha256_file(&staging_dir.join("files/InjezlyCafe.exe")).unwrap(),
            sha256_file(&new_dir.join("InjezlyCafe.exe")).unwrap()
        );
        assert_eq!(
            sha256_file(&staging_dir.join("files/web/dist/index.html")).unwrap(),
            sha256_file(&new_dir.join("web/dist/index.html")).unwrap()
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bundle_diff_skips_unchanged_and_rejects_tampered_digest() {
        let root = temp_test_dir("bundle_diff");
        let install_dir = root.join("installed");
        let new_dir = root.join("new");
        let bundle_zip = root.join("app-files.zip");
        let staging_dir = root.join("staged");

        write_sample_tree(&install_dir, 1, "b4");
        write_sample_tree(&new_dir, 2, "b5");

        let mut digests = create_app_bundle_zip(&new_dir, &bundle_zip).unwrap();
        let staged = stage_app_bundle_diff(
            &install_dir,
            &bundle_zip,
            "0.2.0-beta.5",
            "0.2.0-beta.4",
            UpdateChannel::Beta,
            &digests,
            &staging_dir,
        )
        .unwrap();

        // Unchanged files should NOT be written to staging_dir/files!
        assert!(!staging_dir.join("files/cafe-server.exe").exists());
        assert!(staging_dir.join("files/InjezlyCafe.exe").is_file());
        assert_eq!(staged.deleted_files, 1);

        // Tamper expected hash and verify rejection
        digests[0].sha256 = sha256_hex(b"tampered");
        let err = stage_app_bundle_diff(
            &install_dir,
            &bundle_zip,
            "0.2.0-beta.5",
            "0.2.0-beta.4",
            UpdateChannel::Beta,
            &digests,
            &staging_dir,
        )
        .unwrap_err();
        assert!(err.to_string().contains("SHA-256 verification failed"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dual_channel_resolver_selects_delta_and_detects_beta_to_stable_migration() {
        let manifest_beta = ReleaseManifest {
            schema_version: 1,
            version: "0.2.0-beta.5".to_string(),
            channel: UpdateChannel::Beta,
            published_at: "2026-12-06T00:00:00Z".to_string(),
            notes: "Delta updater beta".to_string(),
            full_setup: Some(ArtifactInfo {
                filename: "Injezly-Cafe-0.2.0-beta.5-Windows-x64-Setup.exe".to_string(),
                size: 49_000_000,
                sha256: "setuphash".to_string(),
                download_url: Some("https://example.test/setup.exe".to_string()),
            }),
            app_bundle: Some(ArtifactInfo {
                filename: "Injezly-Cafe-0.2.0-beta.5-app-files.zip".to_string(),
                size: 8_000_000,
                sha256: "bundlehash".to_string(),
                download_url: Some("https://example.test/bundle.zip".to_string()),
            }),
            deltas: vec![DeltaArtifact {
                from_version: "0.2.0-beta.4".to_string(),
                filename: "Injezly-Cafe-delta-0.2.0-beta.4-to-0.2.0-beta.5.injzpatch".to_string(),
                size: 1_100_000,
                sha256: "deltahash".to_string(),
                changed_files: 3,
                deleted_files: 2,
                download_url: Some("https://example.test/delta.injzpatch".to_string()),
            }],
            files: Vec::new(),
        };

        let manifest_stable = ReleaseManifest {
            schema_version: 1,
            version: "1.0.0".to_string(),
            channel: UpdateChannel::Stable,
            published_at: "2026-12-10T00:00:00Z".to_string(),
            notes: "First production release".to_string(),
            full_setup: Some(ArtifactInfo {
                filename: "Injezly-Cafe-1.0.0-Windows-x64-Setup.exe".to_string(),
                size: 49_500_000,
                sha256: "stablesetup".to_string(),
                download_url: Some("https://example.test/stable-setup.exe".to_string()),
            }),
            app_bundle: Some(ArtifactInfo {
                filename: "Injezly-Cafe-1.0.0-app-files.zip".to_string(),
                size: 8_100_000,
                sha256: "stablebundle".to_string(),
                download_url: Some("https://example.test/stable-bundle.zip".to_string()),
            }),
            deltas: Vec::new(),
            files: Vec::new(),
        };

        let beta_cfg = UpdateFeedConfig {
            channel: UpdateChannel::Beta,
            github_repo: "ABDO-TECK/injezly-cafe-rust".to_string(),
            custom_feed_url: String::new(),
            github_token: String::new(),
            auto_check: true,
        };
        let res_beta =
            resolve_channel_manifests("0.2.0-beta.4", &beta_cfg, vec![manifest_beta.clone()]);
        assert!(res_beta.update_available);
        assert_eq!(res_beta.transfer_mode, TransferMode::BinaryDelta);
        assert_eq!(res_beta.download_size, 1_100_000);
        assert!(res_beta.savings_percent > 95.0);
        assert!(!res_beta.stable_migration_available);

        // When v1.0.0 Stable ships, beta user sees stable migration banner & can switch to Stable!
        let res_with_stable = resolve_channel_manifests(
            "0.2.0-beta.5",
            &beta_cfg,
            vec![manifest_beta.clone(), manifest_stable.clone()],
        );
        assert!(res_with_stable.stable_migration_available);
        assert_eq!(
            res_with_stable.latest_stable_version.as_deref(),
            Some("1.0.0")
        );

        let stable_cfg = UpdateFeedConfig {
            channel: UpdateChannel::Stable,
            ..beta_cfg
        };
        let res_stable = resolve_channel_manifests(
            "0.2.0-beta.5",
            &stable_cfg,
            vec![manifest_beta, manifest_stable],
        );
        assert!(res_stable.update_available);
        assert_eq!(res_stable.latest_version.as_deref(), Some("1.0.0"));
        assert_eq!(res_stable.transfer_mode, TransferMode::AppFileDiff);
    }
}
