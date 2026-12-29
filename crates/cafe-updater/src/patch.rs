use crate::manifest::{
    FileDigest, PatchEntry, PatchMetadata, PatchOp, StagedUpdateInfo, TransferMode, UpdateChannel,
};
use crate::UpdaterError;
use qbsdiff::{Bsdiff, Bspatch};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const PATCH_FORMAT_TAG: &str = "INJZPATCH1";
const MIN_BSDIFF_SOURCE_BYTES: usize = 4096;

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn sha256_file(path: &Path) -> Result<String, UpdaterError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn normalize_rel_path(raw: &str) -> Result<String, UpdaterError> {
    let replaced = raw.replace('\\', "/");
    let trimmed = replaced.trim().trim_start_matches("./");
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains(':')
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err(UpdaterError::InvalidPath(raw.to_string()));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(UpdaterError::InvalidPath(raw.to_string()));
        }
        parts.push(seg);
    }
    Ok(parts.join("/"))
}

pub fn is_tracked_app_rel_path(rel: &str) -> bool {
    let Ok(clean) = normalize_rel_path(rel) else {
        return false;
    };
    if clean.starts_with("pgsql/")
        || clean.starts_with("pgdata/")
        || clean.starts_with("backups/")
        || clean.starts_with("updates/")
    {
        return false;
    }
    if clean.starts_with("web/dist/") || clean.starts_with("scripts/") {
        return true;
    }
    if !clean.contains('/') {
        let lower = clean.to_ascii_lowercase();
        if lower == ".env" || lower.starts_with("unins") {
            return false;
        }
        return lower.ends_with(".exe") || lower.ends_with(".dll");
    }
    false
}

fn collect_files_recursive(
    root: &Path,
    cur: &Path,
    out: &mut BTreeMap<String, FileDigest>,
) -> Result<(), UpdaterError> {
    if !cur.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(cur)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files_recursive(root, &path, out)?;
        } else if path.is_file() {
            let rel_raw = path
                .strip_prefix(root)
                .map_err(|_| UpdaterError::InvalidPath(path.display().to_string()))?
                .to_string_lossy()
                .replace('\\', "/");
            if is_tracked_app_rel_path(&rel_raw) {
                let bytes = fs::read(&path)?;
                out.insert(
                    rel_raw.clone(),
                    FileDigest {
                        path: rel_raw,
                        size: bytes.len() as u64,
                        sha256: sha256_hex(&bytes),
                    },
                );
            }
        }
    }
    Ok(())
}

pub fn scan_app_directory(root: &Path) -> Result<Vec<FileDigest>, UpdaterError> {
    let mut map = BTreeMap::new();
    collect_files_recursive(root, root, &mut map)?;
    Ok(map.into_values().collect())
}

pub fn create_app_bundle_zip(
    app_dir: &Path,
    out_zip: &Path,
) -> Result<Vec<FileDigest>, UpdaterError> {
    if let Some(parent) = out_zip.parent() {
        fs::create_dir_all(parent)?;
    }
    let digests = scan_app_directory(app_dir)?;
    let out_file = File::create(out_zip)?;
    let mut zip = ZipWriter::new(out_file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for item in &digests {
        let src_path = app_dir.join(&item.path);
        let bytes = fs::read(&src_path)?;
        zip.start_file(&item.path, opts)?;
        zip.write_all(&bytes)?;
    }

    let manifest_bytes = serde_json::to_vec_pretty(&digests)?;
    zip.start_file("_bundle_files.json", opts)?;
    zip.write_all(&manifest_bytes)?;
    zip.finish()?;
    Ok(digests)
}

pub fn create_delta_patch(
    old_dir: &Path,
    new_dir: &Path,
    from_version: &str,
    to_version: &str,
    channel: UpdateChannel,
    out_patch: &Path,
) -> Result<PatchMetadata, UpdaterError> {
    if let Some(parent) = out_patch.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut old_map = BTreeMap::new();
    collect_files_recursive(old_dir, old_dir, &mut old_map)?;
    let mut new_map = BTreeMap::new();
    collect_files_recursive(new_dir, new_dir, &mut new_map)?;

    let out_file = File::create(out_patch)?;
    let mut zip = ZipWriter::new(out_file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let mut entries = Vec::new();
    let mut total_target_bytes = 0u64;
    let mut total_payload_bytes = 0u64;

    for (rel, new_digest) in &new_map {
        let new_bytes = fs::read(new_dir.join(rel))?;
        total_target_bytes += new_bytes.len() as u64;

        if let Some(old_digest) = old_map.get(rel) {
            if old_digest.sha256 == new_digest.sha256 {
                // Identical file: 0 bytes transferred.
                continue;
            }
            let old_bytes = fs::read(old_dir.join(rel))?;
            if old_bytes.len() >= MIN_BSDIFF_SOURCE_BYTES
                && new_bytes.len() >= MIN_BSDIFF_SOURCE_BYTES
            {
                let mut diff_bytes = Vec::new();
                Bsdiff::new(&old_bytes, &new_bytes)
                    .compare(Cursor::new(&mut diff_bytes))
                    .map_err(|e| UpdaterError::Patch(format!("bsdiff {rel}: {e}")))?;

                if diff_bytes.len() < (new_bytes.len() * 85) / 100 {
                    let archive_entry = format!("deltas/{rel}.bsdiff");
                    let payload_len = diff_bytes.len() as u64;
                    total_payload_bytes += payload_len;
                    zip.start_file(&archive_entry, opts)?;
                    zip.write_all(&diff_bytes)?;
                    entries.push(PatchEntry {
                        path: rel.clone(),
                        op: PatchOp::Bsdiff,
                        source_sha256: Some(old_digest.sha256.clone()),
                        target_sha256: Some(new_digest.sha256.clone()),
                        target_size: new_bytes.len() as u64,
                        payload_size: payload_len,
                        archive_entry: Some(archive_entry),
                    });
                    continue;
                }
            }
        }

        let archive_entry = format!("files/{rel}");
        let payload_len = new_bytes.len() as u64;
        total_payload_bytes += payload_len;
        zip.start_file(&archive_entry, opts)?;
        zip.write_all(&new_bytes)?;
        entries.push(PatchEntry {
            path: rel.clone(),
            op: PatchOp::Replace,
            source_sha256: old_map.get(rel).map(|d| d.sha256.clone()),
            target_sha256: Some(new_digest.sha256.clone()),
            target_size: new_bytes.len() as u64,
            payload_size: payload_len,
            archive_entry: Some(archive_entry),
        });
    }

    for rel in old_map.keys() {
        if !new_map.contains_key(rel) {
            entries.push(PatchEntry {
                path: rel.clone(),
                op: PatchOp::Delete,
                source_sha256: None,
                target_sha256: None,
                target_size: 0,
                payload_size: 0,
                archive_entry: None,
            });
        }
    }

    let meta = PatchMetadata {
        format: PATCH_FORMAT_TAG.to_string(),
        from_version: from_version.to_string(),
        to_version: to_version.to_string(),
        channel,
        created_at: chrono::Utc::now().to_rfc3339(),
        total_target_bytes,
        total_payload_bytes,
        entries,
    };

    let meta_bytes = serde_json::to_vec_pretty(&meta)?;
    zip.start_file("patch-meta.json", opts)?;
    zip.write_all(&meta_bytes)?;
    zip.finish()?;

    Ok(meta)
}

pub fn read_patch_metadata(patch_path: &Path) -> Result<PatchMetadata, UpdaterError> {
    let file = File::open(patch_path)?;
    let mut zip = ZipArchive::new(file)?;
    let mut meta_entry = zip.by_name("patch-meta.json")?;
    let mut buf = Vec::new();
    meta_entry.read_to_end(&mut buf)?;
    let meta: PatchMetadata = serde_json::from_slice(&buf)?;
    if meta.format != PATCH_FORMAT_TAG {
        return Err(UpdaterError::Patch(format!(
            "unsupported patch format '{}'",
            meta.format
        )));
    }
    Ok(meta)
}

pub fn apply_delta_patch_to_staging(
    install_dir: &Path,
    patch_path: &Path,
    staging_dir: &Path,
) -> Result<StagedUpdateInfo, UpdaterError> {
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir)?;
    }
    let staged_files_dir = staging_dir.join("files");
    fs::create_dir_all(&staged_files_dir)?;

    let meta = read_patch_metadata(patch_path)?;
    let file = File::open(patch_path)?;
    let mut zip = ZipArchive::new(file)?;

    let mut reconstructed_files = 0usize;
    let mut delete_list = Vec::new();

    for entry in &meta.entries {
        let clean_rel = normalize_rel_path(&entry.path)?;
        if !is_tracked_app_rel_path(&clean_rel) {
            return Err(UpdaterError::InvalidPath(entry.path.clone()));
        }

        match entry.op {
            PatchOp::Delete => {
                delete_list.push(clean_rel);
            }
            PatchOp::Bsdiff => {
                let source_path = install_dir.join(&clean_rel);
                if !source_path.is_file() {
                    return Err(UpdaterError::Patch(format!(
                        "missing source file for binary delta: {clean_rel}"
                    )));
                }
                let source_bytes = fs::read(&source_path)?;
                if let Some(ref expected_src) = entry.source_sha256 {
                    let actual_src = sha256_hex(&source_bytes);
                    if &actual_src != expected_src {
                        return Err(UpdaterError::HashMismatch {
                            item: format!("source {clean_rel}"),
                            expected: expected_src.clone(),
                            actual: actual_src,
                        });
                    }
                }

                let archive_name = entry.archive_entry.as_deref().ok_or_else(|| {
                    UpdaterError::Patch(format!("missing delta entry name for {clean_rel}"))
                })?;
                let mut diff_bytes = Vec::new();
                {
                    let mut zf = zip.by_name(archive_name)?;
                    zf.read_to_end(&mut diff_bytes)?;
                }

                let mut reconstructed = Vec::with_capacity(entry.target_size as usize);
                let patcher = Bspatch::new(&diff_bytes)
                    .map_err(|e| UpdaterError::Patch(format!("bspatch header {clean_rel}: {e}")))?;
                patcher
                    .apply(&source_bytes, Cursor::new(&mut reconstructed))
                    .map_err(|e| UpdaterError::Patch(format!("bspatch apply {clean_rel}: {e}")))?;

                let actual_target = sha256_hex(&reconstructed);
                if let Some(ref expected_target) = entry.target_sha256 {
                    if &actual_target != expected_target {
                        return Err(UpdaterError::HashMismatch {
                            item: format!("reconstructed {clean_rel}"),
                            expected: expected_target.clone(),
                            actual: actual_target,
                        });
                    }
                }

                let dest = staged_files_dir.join(&clean_rel);
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&dest, &reconstructed)?;
                reconstructed_files += 1;
            }
            PatchOp::Replace => {
                let archive_name = entry.archive_entry.as_deref().ok_or_else(|| {
                    UpdaterError::Patch(format!("missing replace entry name for {clean_rel}"))
                })?;
                let mut new_bytes = Vec::new();
                {
                    let mut zf = zip.by_name(archive_name)?;
                    zf.read_to_end(&mut new_bytes)?;
                }
                let actual_target = sha256_hex(&new_bytes);
                if let Some(ref expected_target) = entry.target_sha256 {
                    if &actual_target != expected_target {
                        return Err(UpdaterError::HashMismatch {
                            item: format!("replaced {clean_rel}"),
                            expected: expected_target.clone(),
                            actual: actual_target,
                        });
                    }
                }

                let dest = staged_files_dir.join(&clean_rel);
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&dest, &new_bytes)?;
                reconstructed_files += 1;
            }
        }
    }

    fs::write(
        staging_dir.join("delete-list.json"),
        serde_json::to_vec_pretty(&delete_list)?,
    )?;

    let staged = StagedUpdateInfo {
        target_version: meta.to_version,
        from_version: meta.from_version,
        channel: meta.channel,
        transfer_mode: TransferMode::BinaryDelta,
        staged_dir: staging_dir.to_path_buf(),
        reconstructed_files,
        deleted_files: delete_list.len(),
        staged_at: chrono::Utc::now().to_rfc3339(),
    };
    fs::write(
        staging_dir.join("staged-meta.json"),
        serde_json::to_vec_pretty(&staged)?,
    )?;
    Ok(staged)
}

pub fn stage_app_bundle_diff(
    install_dir: &Path,
    bundle_zip: &Path,
    target_version: &str,
    from_version: &str,
    channel: UpdateChannel,
    expected_files: &[FileDigest],
    staging_dir: &Path,
) -> Result<StagedUpdateInfo, UpdaterError> {
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir)?;
    }
    let staged_files_dir = staging_dir.join("files");
    fs::create_dir_all(&staged_files_dir)?;

    let expected_map: BTreeMap<String, String> = expected_files
        .iter()
        .map(|f| (f.path.clone(), f.sha256.clone()))
        .collect();

    let file = File::open(bundle_zip)?;
    let mut zip = ZipArchive::new(file)?;
    let mut present_rel_paths = BTreeSet::new();
    let mut reconstructed_files = 0usize;

    for idx in 0..zip.len() {
        let mut entry = zip.by_index(idx)?;
        if !entry.is_file() {
            continue;
        }
        let raw_name = entry.name()?.into_owned();
        if raw_name == "_bundle_files.json" {
            continue;
        }
        let clean_rel = normalize_rel_path(&raw_name)?;
        if !is_tracked_app_rel_path(&clean_rel) {
            continue;
        }
        present_rel_paths.insert(clean_rel.clone());

        let mut new_bytes = Vec::new();
        entry.read_to_end(&mut new_bytes)?;
        let new_hash = sha256_hex(&new_bytes);

        if let Some(expected_hash) = expected_map.get(&clean_rel) {
            if expected_hash != &new_hash {
                return Err(UpdaterError::HashMismatch {
                    item: format!("bundle {clean_rel}"),
                    expected: expected_hash.clone(),
                    actual: new_hash,
                });
            }
        }

        let current_path = install_dir.join(&clean_rel);
        if current_path.is_file() {
            if let Ok(cur_hash) = sha256_file(&current_path) {
                if cur_hash == new_hash {
                    // Unchanged file: skip writing to staging.
                    continue;
                }
            }
        }

        let dest = staged_files_dir.join(&clean_rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, &new_bytes)?;
        reconstructed_files += 1;
    }

    let mut delete_list = Vec::new();
    let current_assets_dir = install_dir.join("web").join("dist").join("assets");
    if current_assets_dir.is_dir() {
        for item in fs::read_dir(&current_assets_dir)? {
            let item = item?;
            let path = item.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    let rel = format!("web/dist/assets/{name}");
                    if !present_rel_paths.contains(&rel) {
                        delete_list.push(rel);
                    }
                }
            }
        }
    }

    fs::write(
        staging_dir.join("delete-list.json"),
        serde_json::to_vec_pretty(&delete_list)?,
    )?;

    let staged = StagedUpdateInfo {
        target_version: target_version.to_string(),
        from_version: from_version.to_string(),
        channel,
        transfer_mode: TransferMode::AppFileDiff,
        staged_dir: staging_dir.to_path_buf(),
        reconstructed_files,
        deleted_files: delete_list.len(),
        staged_at: chrono::Utc::now().to_rfc3339(),
    };
    fs::write(
        staging_dir.join("staged-meta.json"),
        serde_json::to_vec_pretty(&staged)?,
    )?;
    Ok(staged)
}
