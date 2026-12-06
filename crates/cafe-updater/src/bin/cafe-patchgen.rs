use cafe_updater::manifest::{ArtifactInfo, DeltaArtifact, ReleaseManifest, UpdateChannel};
use cafe_updater::patch::{
    apply_delta_patch_to_staging, create_app_bundle_zip, create_delta_patch, scan_app_directory,
    sha256_file,
};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
}

fn arg_values(args: &[String], flag: &str) -> Vec<String> {
    args.windows(2)
        .filter(|w| w[0] == flag)
        .map(|w| w[1].clone())
        .collect()
}

fn verify_dirs_match(expected_dir: &Path, staged_files_dir: &Path) -> Result<(), String> {
    let expected = scan_app_directory(expected_dir).map_err(|e| e.to_string())?;
    for item in expected {
        let staged_file = staged_files_dir.join(&item.path);
        if staged_file.is_file() {
            let actual = sha256_file(&staged_file).map_err(|e| e.to_string())?;
            if actual != item.sha256 {
                return Err(format!(
                    "reconstructed file {} hash mismatch: expected {}, got {}",
                    item.path, item.sha256, actual
                ));
            }
        }
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err("Usage: cafe-patchgen <bundle|delta|verify|manifest> [options]".to_string());
    };

    match cmd {
        "bundle" => {
            let app_dir = PathBuf::from(
                arg_value(&args, "--app-dir").ok_or("--app-dir is required")?,
            );
            let out = PathBuf::from(arg_value(&args, "--out").ok_or("--out is required")?);
            let digests = create_app_bundle_zip(&app_dir, &out).map_err(|e| e.to_string())?;
            let size = fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            println!(
                "Created app bundle {} ({} files, {} bytes)",
                out.display(),
                digests.len(),
                size
            );
        }
        "delta" => {
            let old_dir = PathBuf::from(arg_value(&args, "--old").ok_or("--old is required")?);
            let new_dir = PathBuf::from(arg_value(&args, "--new").ok_or("--new is required")?);
            let from_ver = arg_value(&args, "--from-version").ok_or("--from-version is required")?;
            let to_ver = arg_value(&args, "--to-version").ok_or("--to-version is required")?;
            let ch_raw = arg_value(&args, "--channel").unwrap_or_else(|| "beta".to_string());
            let channel =
                UpdateChannel::parse(&ch_raw).ok_or_else(|| format!("invalid channel {ch_raw}"))?;
            let out = PathBuf::from(arg_value(&args, "--out").ok_or("--out is required")?);
            let meta =
                create_delta_patch(&old_dir, &new_dir, &from_ver, &to_ver, channel, &out)
                    .map_err(|e| e.to_string())?;
            let size = fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            println!(
                "Created binary delta {} ({} -> {}, {} entries, {} bytes)",
                out.display(),
                from_ver,
                to_ver,
                meta.entries.len(),
                size
            );
        }
        "verify" => {
            let old_dir = PathBuf::from(arg_value(&args, "--old").ok_or("--old is required")?);
            let patch = PathBuf::from(arg_value(&args, "--patch").ok_or("--patch is required")?);
            let expected_new = PathBuf::from(
                arg_value(&args, "--expected-new").ok_or("--expected-new is required")?,
            );
            let tmp_stage = env::temp_dir().join(format!(
                "injezly_patch_verify_{}_{}",
                process::id(),
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
            ));
            let staged = apply_delta_patch_to_staging(&old_dir, &patch, &tmp_stage)
                .map_err(|e| e.to_string())?;
            let check = verify_dirs_match(&expected_new, &tmp_stage.join("files"));
            let _ = fs::remove_dir_all(&tmp_stage);
            check?;
            println!(
                "Verified delta {} -> {} ({} reconstructed, {} deleted)",
                staged.from_version,
                staged.target_version,
                staged.reconstructed_files,
                staged.deleted_files
            );
        }
        "manifest" => {
            let version = arg_value(&args, "--version").ok_or("--version is required")?;
            let ch_raw = arg_value(&args, "--channel").unwrap_or_else(|| "beta".to_string());
            let channel =
                UpdateChannel::parse(&ch_raw).ok_or_else(|| format!("invalid channel {ch_raw}"))?;
            let app_dir = PathBuf::from(
                arg_value(&args, "--app-dir").ok_or("--app-dir is required")?,
            );
            let out = PathBuf::from(arg_value(&args, "--out").ok_or("--out is required")?);

            let notes = match arg_value(&args, "--notes-file") {
                Some(path) => fs::read_to_string(path).unwrap_or_default(),
                None => arg_value(&args, "--notes").unwrap_or_default(),
            };

            let full_setup = match arg_value(&args, "--setup") {
                Some(path) => {
                    let p = PathBuf::from(path);
                    let filename = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .ok_or("invalid --setup filename")?
                        .to_string();
                    Some(ArtifactInfo {
                        filename,
                        size: fs::metadata(&p).map_err(|e| e.to_string())?.len(),
                        sha256: sha256_file(&p).map_err(|e| e.to_string())?,
                        download_url: None,
                    })
                }
                None => None,
            };

            let app_bundle = match arg_value(&args, "--app-bundle") {
                Some(path) => {
                    let p = PathBuf::from(path);
                    let filename = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .ok_or("invalid --app-bundle filename")?
                        .to_string();
                    Some(ArtifactInfo {
                        filename,
                        size: fs::metadata(&p).map_err(|e| e.to_string())?.len(),
                        sha256: sha256_file(&p).map_err(|e| e.to_string())?,
                        download_url: None,
                    })
                }
                None => None,
            };

            let mut deltas = Vec::new();
            for d_path in arg_values(&args, "--delta") {
                let p = PathBuf::from(d_path);
                let meta =
                    cafe_updater::patch::read_patch_metadata(&p).map_err(|e| e.to_string())?;
                let changed_files = meta
                    .entries
                    .iter()
                    .filter(|e| e.op != cafe_updater::manifest::PatchOp::Delete)
                    .count();
                let deleted_files = meta
                    .entries
                    .iter()
                    .filter(|e| e.op == cafe_updater::manifest::PatchOp::Delete)
                    .count();
                let filename = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or("invalid --delta filename")?
                    .to_string();
                deltas.push(DeltaArtifact {
                    from_version: meta.from_version,
                    filename,
                    size: fs::metadata(&p).map_err(|e| e.to_string())?.len(),
                    sha256: sha256_file(&p).map_err(|e| e.to_string())?,
                    changed_files,
                    deleted_files,
                    download_url: None,
                });
            }

            let files = scan_app_directory(&app_dir).map_err(|e| e.to_string())?;
            let manifest = ReleaseManifest {
                schema_version: 1,
                version,
                channel,
                published_at: chrono::Utc::now().to_rfc3339(),
                notes,
                full_setup,
                app_bundle,
                deltas,
                files,
            };

            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
            fs::write(&out, bytes).map_err(|e| e.to_string())?;
            println!("Generated update manifest {}", out.display());
        }
        other => {
            return Err(format!("Unknown cafe-patchgen subcommand '{other}'"));
        }
    }

    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("cafe-patchgen error: {err}");
        process::exit(1);
    }
}
