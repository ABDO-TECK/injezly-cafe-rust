use crate::manifest::{
    ArtifactInfo, DeltaArtifact, ReleaseManifest, StagedUpdateInfo, TransferMode, UpdateChannel,
    UpdateCheckResult,
};
use crate::patch::{apply_delta_patch_to_staging, sha256_file, stage_app_bundle_diff};
use crate::UpdaterError;
use semver::Version;
use serde::Deserialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct UpdateFeedConfig {
    pub channel: UpdateChannel,
    pub github_repo: String,
    pub custom_feed_url: String,
    pub github_token: String,
    pub auto_check: bool,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    url: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    published_at: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct MultiFeedEnvelope {
    #[serde(default)]
    releases: Vec<ReleaseManifest>,
    #[serde(default)]
    stable: Option<ReleaseManifest>,
    #[serde(default)]
    beta: Option<ReleaseManifest>,
}

fn parse_semver(raw: &str) -> Option<Version> {
    Version::parse(raw.trim().trim_start_matches('v')).ok()
}

fn extract_url_host(url: &str) -> Option<String> {
    let (_, after_scheme) = url.split_once("://")?;
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next()?
    } else {
        authority.split(':').next()?
    };
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

fn is_forbidden_metadata_host(host: &str) -> bool {
    matches!(
        host,
        "169.254.169.254"
            | "169.254.170.2"
            | "metadata.google.internal"
            | "metadata.goog"
            | "fd00:ec2::254"
            | "0.0.0.0"
    )
}

pub fn validate_github_repo(raw: &str) -> Result<String, UpdaterError> {
    let trimmed = raw.trim();
    let mut parts = trimmed.split('/');
    let Some(owner) = parts.next() else {
        return Err(UpdaterError::Config(
            "github_repo must be configured as 'owner/repo'".to_string(),
        ));
    };
    let Some(repo) = parts.next() else {
        return Err(UpdaterError::Config(
            "github_repo must be configured as 'owner/repo'".to_string(),
        ));
    };
    if parts.next().is_some() {
        return Err(UpdaterError::Config(
            "github_repo must be configured as 'owner/repo'".to_string(),
        ));
    }
    let valid_seg = |s: &str| {
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.len() <= 100
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    };
    if !valid_seg(owner) || !valid_seg(repo) {
        return Err(UpdaterError::Config(
            "github_repo contains invalid characters".to_string(),
        ));
    }
    Ok(format!("{owner}/{repo}"))
}

pub fn validate_feed_url(raw: &str) -> Result<String, UpdaterError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(UpdaterError::Config(
            "custom_feed_url contains invalid whitespace or control characters".to_string(),
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    let is_https = lower.starts_with("https://");
    let is_http = lower.starts_with("http://");
    if !is_https && !is_http {
        return Err(UpdaterError::Config(
            "custom_feed_url must use https:// (or http://localhost / http://127.0.0.1 for local testing)".to_string(),
        ));
    }
    let Some(host) = extract_url_host(trimmed) else {
        return Err(UpdaterError::Config(
            "custom_feed_url has an invalid host or forbidden userinfo".to_string(),
        ));
    };
    if is_forbidden_metadata_host(&host) {
        return Err(UpdaterError::Config(
            "custom_feed_url points to a forbidden metadata host".to_string(),
        ));
    }
    if is_http && host != "127.0.0.1" && host != "localhost" && host != "::1" {
        return Err(UpdaterError::Config(
            "custom_feed_url must use https:// except for localhost/127.0.0.1".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_download_filename(raw: &str) -> Result<&str, UpdaterError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains("..")
        || trimmed.contains(['/', '\\', ':', '\0'])
        || trimmed.chars().any(char::is_control)
    {
        return Err(UpdaterError::InvalidPath(format!(
            "invalid download filename: {raw}"
        )));
    }
    Ok(trimmed)
}

fn should_send_github_token(url: &str, custom_feed_url: &str) -> bool {
    let Some(host) = extract_url_host(url) else {
        return false;
    };
    const TRUSTED_GITHUB_HOSTS: &[&str] = &[
        "api.github.com",
        "github.com",
        "objects.githubusercontent.com",
        "uploads.github.com",
        "release-assets.githubusercontent.com",
    ];
    if TRUSTED_GITHUB_HOSTS.contains(&host.as_str()) {
        return true;
    }
    if !custom_feed_url.trim().is_empty() {
        if let Some(feed_host) = extract_url_host(custom_feed_url.trim()) {
            return host == feed_host;
        }
    }
    false
}

pub fn resolve_channel_manifests(
    current_version: &str,
    cfg: &UpdateFeedConfig,
    candidates: Vec<ReleaseManifest>,
) -> UpdateCheckResult {
    let cur_ver = parse_semver(current_version).unwrap_or_else(|| Version::new(0, 0, 0));

    let mut with_ver: Vec<(Version, ReleaseManifest)> = candidates
        .into_iter()
        .filter_map(|m| parse_semver(&m.version).map(|v| (v, m)))
        .collect();
    with_ver.sort_by(|a, b| b.0.cmp(&a.0));

    let latest_stable = with_ver
        .iter()
        .find(|(v, m)| v.pre.is_empty() && m.channel == UpdateChannel::Stable)
        .cloned();
    let latest_beta = with_ver.first().cloned();

    let picked = match cfg.channel {
        UpdateChannel::Stable => latest_stable.clone(),
        UpdateChannel::Beta => latest_beta,
    };

    let (stable_migration_available, latest_stable_version, latest_stable_notes) =
        if let Some((ref st_ver, ref st_manifest)) = latest_stable {
            let can_migrate = cfg.channel == UpdateChannel::Beta && *st_ver >= cur_ver;
            (
                can_migrate,
                Some(st_manifest.version.clone()),
                if st_manifest.notes.trim().is_empty() {
                    None
                } else {
                    Some(st_manifest.notes.clone())
                },
            )
        } else {
            (false, None, None)
        };

    let Some((target_ver, manifest)) = picked else {
        return UpdateCheckResult {
            current_version: current_version.to_string(),
            active_channel: cfg.channel,
            update_available: false,
            latest_version: None,
            latest_channel: None,
            transfer_mode: TransferMode::None,
            download_filename: None,
            download_url: None,
            download_size: 0,
            download_sha256: None,
            app_bundle_filename: None,
            app_bundle_url: None,
            app_bundle_size: 0,
            app_bundle_sha256: None,
            full_setup_filename: None,
            full_setup_url: None,
            full_setup_size: 0,
            saved_bytes: 0,
            savings_percent: 0.0,
            changed_files_count: 0,
            deleted_files_count: 0,
            notes: String::new(),
            published_at: None,
            stable_migration_available,
            latest_stable_version,
            latest_stable_notes,
            expected_files: Vec::new(),
        };
    };

    let cross_channel_switch =
        !cur_ver.pre.is_empty() && cfg.channel == UpdateChannel::Stable && target_ver >= cur_ver;
    let update_available = target_ver > cur_ver || cross_channel_switch;

    let matching_delta: Option<&DeltaArtifact> = manifest.deltas.iter().find(|d| {
        d.from_version.trim_start_matches('v') == current_version.trim_start_matches('v')
    });

    let full_setup_size = manifest.full_setup.as_ref().map(|a| a.size).unwrap_or(0);
    let full_setup_filename = manifest.full_setup.as_ref().map(|a| a.filename.clone());
    let full_setup_url = manifest
        .full_setup
        .as_ref()
        .and_then(|a| a.download_url.clone());

    let app_bundle_size = manifest.app_bundle.as_ref().map(|a| a.size).unwrap_or(0);
    let app_bundle_filename = manifest.app_bundle.as_ref().map(|a| a.filename.clone());
    let app_bundle_url = manifest
        .app_bundle
        .as_ref()
        .and_then(|a| a.download_url.clone());
    let app_bundle_sha256 = manifest.app_bundle.as_ref().map(|a| a.sha256.clone());

    let (
        transfer_mode,
        download_filename,
        download_url,
        download_size,
        download_sha256,
        changed_files_count,
        deleted_files_count,
    ) = if let Some(delta) = matching_delta {
        (
            TransferMode::BinaryDelta,
            Some(delta.filename.clone()),
            delta.download_url.clone(),
            delta.size,
            Some(delta.sha256.clone()),
            delta.changed_files,
            delta.deleted_files,
        )
    } else if let Some(ref bundle) = manifest.app_bundle {
        (
            TransferMode::AppFileDiff,
            Some(bundle.filename.clone()),
            bundle.download_url.clone(),
            bundle.size,
            Some(bundle.sha256.clone()),
            manifest.files.len(),
            0,
        )
    } else if let Some(ref setup) = manifest.full_setup {
        (
            TransferMode::FullSetup,
            Some(setup.filename.clone()),
            setup.download_url.clone(),
            setup.size,
            Some(setup.sha256.clone()),
            manifest.files.len(),
            0,
        )
    } else {
        (TransferMode::None, None, None, 0, None, 0, 0)
    };

    let (saved_bytes, savings_percent) =
        if full_setup_size > 0 && download_size > 0 && full_setup_size > download_size {
            let saved = full_setup_size - download_size;
            let pct = ((saved as f64 / full_setup_size as f64) * 1000.0).round() / 10.0;
            (saved, pct)
        } else {
            (0, 0.0)
        };

    UpdateCheckResult {
        current_version: current_version.to_string(),
        active_channel: cfg.channel,
        update_available,
        latest_version: Some(manifest.version),
        latest_channel: Some(manifest.channel),
        transfer_mode,
        download_filename,
        download_url,
        download_size,
        download_sha256,
        app_bundle_filename,
        app_bundle_url,
        app_bundle_size,
        app_bundle_sha256,
        full_setup_filename,
        full_setup_url,
        full_setup_size,
        saved_bytes,
        savings_percent,
        changed_files_count,
        deleted_files_count,
        notes: manifest.notes,
        published_at: Some(manifest.published_at),
        stable_migration_available,
        latest_stable_version,
        latest_stable_notes,
        expected_files: manifest.files,
    }
}

fn build_http_client(current_version: &str) -> Result<reqwest::Client, UpdaterError> {
    Ok(reqwest::Client::builder()
        .user_agent(format!("InjezlyCafe-Updater/{current_version}"))
        .timeout(Duration::from_secs(120))
        .build()?)
}

fn apply_auth(req: reqwest::RequestBuilder, token: &str) -> reqwest::RequestBuilder {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        req
    } else {
        req.bearer_auth(trimmed)
    }
}

fn rewrite_artifact_url(info: &mut ArtifactInfo, assets: &[GithubAsset], use_api_asset_url: bool) {
    if let Some(asset) = assets.iter().find(|a| a.name == info.filename) {
        info.download_url = Some(if use_api_asset_url {
            asset.url.clone()
        } else {
            asset.browser_download_url.clone()
        });
    }
}

fn parse_custom_feed_payload(raw: &[u8]) -> Result<Vec<ReleaseManifest>, UpdaterError> {
    if let Ok(single) = serde_json::from_slice::<ReleaseManifest>(raw) {
        return Ok(vec![single]);
    }
    if let Ok(list) = serde_json::from_slice::<Vec<ReleaseManifest>>(raw) {
        return Ok(list);
    }
    let env: MultiFeedEnvelope = serde_json::from_slice(raw)?;
    let mut out = env.releases;
    if let Some(s) = env.stable {
        out.push(s);
    }
    if let Some(b) = env.beta {
        out.push(b);
    }
    Ok(out)
}

pub async fn fetch_update_check(
    current_version: &str,
    cfg: &UpdateFeedConfig,
) -> Result<UpdateCheckResult, UpdaterError> {
    let client = build_http_client(current_version)?;

    let candidates = if !cfg.custom_feed_url.trim().is_empty() {
        let feed_url = validate_feed_url(&cfg.custom_feed_url)?;
        let mut req = client.get(&feed_url);
        req = apply_auth(req, &cfg.github_token);
        let resp = req.send().await?;
        if !resp.status().is_success() {
            return Err(UpdaterError::Feed(format!(
                "update feed '{}' returned HTTP {}",
                feed_url,
                resp.status()
            )));
        }
        let body = resp.bytes().await?;
        parse_custom_feed_payload(&body)?
    } else {
        let repo = validate_github_repo(&cfg.github_repo)?;

        let releases_url = format!("https://api.github.com/repos/{repo}/releases?per_page=15");
        let resp = apply_auth(
            client
                .get(&releases_url)
                .header("Accept", "application/vnd.github+json"),
            &cfg.github_token,
        )
        .send()
        .await?;

        if resp.status() == reqwest::StatusCode::NOT_FOUND && cfg.github_token.trim().is_empty() {
            return Err(UpdaterError::Feed(format!(
                "Repository '{repo}' returned 404. If it is private, add a read-only GitHub token in Update Settings or set a custom HTTPS update feed URL."
            )));
        }
        if !resp.status().is_success() {
            return Err(UpdaterError::Feed(format!(
                "GitHub releases API returned HTTP {}",
                resp.status()
            )));
        }

        let releases: Vec<GithubRelease> = resp.json().await?;
        let has_token = !cfg.github_token.trim().is_empty();
        let mut manifests = Vec::new();

        for rel in releases.into_iter().filter(|r| !r.draft) {
            let Some(manifest_asset) = rel.assets.iter().find(|a| a.name == "update-manifest.json")
            else {
                continue;
            };

            let manifest_resp = if has_token {
                apply_auth(
                    client
                        .get(&manifest_asset.url)
                        .header("Accept", "application/octet-stream"),
                    &cfg.github_token,
                )
                .send()
                .await?
            } else {
                client
                    .get(&manifest_asset.browser_download_url)
                    .send()
                    .await?
            };

            if !manifest_resp.status().is_success() {
                continue;
            }

            let bytes = manifest_resp.bytes().await?;
            let Ok(mut manifest) = serde_json::from_slice::<ReleaseManifest>(&bytes) else {
                continue;
            };

            if manifest.notes.trim().is_empty() {
                if let Some(ref body) = rel.body {
                    manifest.notes = body.clone();
                }
            }
            if manifest.published_at.trim().is_empty() {
                if let Some(ref pub_at) = rel.published_at {
                    manifest.published_at = pub_at.clone();
                }
            }
            if rel.prerelease && manifest.channel == UpdateChannel::Stable {
                manifest.channel = UpdateChannel::Beta;
            }
            if let Some(ref mut setup) = manifest.full_setup {
                rewrite_artifact_url(setup, &rel.assets, has_token);
            }
            if let Some(ref mut bundle) = manifest.app_bundle {
                rewrite_artifact_url(bundle, &rel.assets, has_token);
            }
            for delta in &mut manifest.deltas {
                if let Some(asset) = rel.assets.iter().find(|a| a.name == delta.filename) {
                    delta.download_url = Some(if has_token {
                        asset.url.clone()
                    } else {
                        asset.browser_download_url.clone()
                    });
                }
            }
            let _ = &rel.tag_name;
            manifests.push(manifest);
        }

        manifests
    };

    Ok(resolve_channel_manifests(current_version, cfg, candidates))
}

async fn download_verified_file(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    custom_feed_url: &str,
    dest: &Path,
    expected_sha256: Option<&str>,
) -> Result<(), UpdaterError> {
    validate_feed_url(url)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut req = client.get(url);
    if url.contains("api.github.com") {
        req = req.header("Accept", "application/octet-stream");
    }
    if should_send_github_token(url, custom_feed_url) {
        req = apply_auth(req, token);
    }

    let resp = req.send().await?;
    if !resp.status().is_success() {
        return Err(UpdaterError::Feed(format!(
            "download failed ({}) with HTTP {}",
            url,
            resp.status()
        )));
    }
    let bytes = resp.bytes().await?;
    let mut out = File::create(dest)?;
    out.write_all(&bytes)?;
    out.flush()?;

    if let Some(expected) = expected_sha256 {
        let actual = sha256_file(dest)?;
        if actual != expected {
            let _ = fs::remove_file(dest);
            return Err(UpdaterError::HashMismatch {
                item: dest.display().to_string(),
                expected: expected.to_string(),
                actual,
            });
        }
    }
    Ok(())
}

pub async fn download_and_stage_update(
    current_version: &str,
    check: &UpdateCheckResult,
    cfg: &UpdateFeedConfig,
    install_dir: &Path,
    updates_dir: &Path,
) -> Result<StagedUpdateInfo, UpdaterError> {
    if !check.update_available {
        return Err(UpdaterError::Config(
            "no update is available on the selected channel".to_string(),
        ));
    }
    let target_version = check
        .latest_version
        .as_deref()
        .ok_or_else(|| UpdaterError::Config("missing target version".to_string()))?;
    let target_channel = check.latest_channel.unwrap_or(check.active_channel);

    let client = build_http_client(current_version)?;
    let downloads_dir = updates_dir.join("downloads");
    let staging_dir = updates_dir.join("staged");
    fs::create_dir_all(&downloads_dir)?;

    if check.transfer_mode == TransferMode::BinaryDelta {
        if let (Some(filename), Some(url)) = (&check.download_filename, &check.download_url) {
            let safe_filename = validate_download_filename(filename)?;
            let patch_path = downloads_dir.join(safe_filename);
            download_verified_file(
                &client,
                url,
                &cfg.github_token,
                &cfg.custom_feed_url,
                &patch_path,
                check.download_sha256.as_deref(),
            )
            .await?;

            match apply_delta_patch_to_staging(install_dir, &patch_path, &staging_dir) {
                Ok(staged) => return Ok(staged),
                Err(delta_err) => {
                    // Fallback automatically to slim app_bundle diff if local binary digest differs.
                    if let (Some(bundle_name), Some(bundle_url)) =
                        (&check.app_bundle_filename, &check.app_bundle_url)
                    {
                        let safe_bundle = validate_download_filename(bundle_name)?;
                        let bundle_path = downloads_dir.join(safe_bundle);
                        download_verified_file(
                            &client,
                            bundle_url,
                            &cfg.github_token,
                            &cfg.custom_feed_url,
                            &bundle_path,
                            check.app_bundle_sha256.as_deref(),
                        )
                        .await?;
                        return stage_app_bundle_diff(
                            install_dir,
                            &bundle_path,
                            target_version,
                            current_version,
                            target_channel,
                            &check.expected_files,
                            &staging_dir,
                        );
                    }
                    return Err(delta_err);
                }
            }
        }
    }

    if let (Some(bundle_name), Some(bundle_url)) =
        (&check.app_bundle_filename, &check.app_bundle_url)
    {
        let safe_bundle = validate_download_filename(bundle_name)?;
        let bundle_path = downloads_dir.join(safe_bundle);
        download_verified_file(
            &client,
            bundle_url,
            &cfg.github_token,
            &cfg.custom_feed_url,
            &bundle_path,
            check.app_bundle_sha256.as_deref(),
        )
        .await?;
        return stage_app_bundle_diff(
            install_dir,
            &bundle_path,
            target_version,
            current_version,
            target_channel,
            &check.expected_files,
            &staging_dir,
        );
    }

    Err(UpdaterError::Feed(
        "release does not contain a delta patch or app-files bundle; download the full Setup installer manually"
            .to_string(),
    ))
}
