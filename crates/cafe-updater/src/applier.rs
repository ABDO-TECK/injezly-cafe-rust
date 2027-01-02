use crate::manifest::StagedUpdateInfo;
use crate::UpdaterError;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

const EMBEDDED_APPLY_SCRIPT: &str = include_str!("../../../installer/scripts/apply-update.ps1");

#[derive(Debug, Clone, Serialize)]
struct ApplyPlan {
    parent_pid: u32,
    target_version: String,
    from_version: String,
    target_dir: PathBuf,
    staged_files_dir: PathBuf,
    delete_list_path: PathBuf,
    rollback_dir: PathBuf,
    relaunch_exe: PathBuf,
    log_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplyLaunchResult {
    pub launched: bool,
    pub target_version: String,
    pub requires_elevation: bool,
    pub script_path: PathBuf,
    pub plan_path: PathBuf,
    pub log_path: PathBuf,
}

fn dir_is_writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".injezly_update_write_probe");
    if fs::write(&probe, b"ok").is_ok() {
        let _ = fs::remove_file(&probe);
        true
    } else {
        false
    }
}

fn resolve_apply_script(install_dir: &Path, updates_dir: &Path) -> Result<PathBuf, UpdaterError> {
    let installed_script = install_dir.join("scripts").join("apply-update.ps1");
    if installed_script.is_file() {
        return Ok(installed_script);
    }
    let fallback_script = updates_dir.join("apply-update.ps1");
    fs::create_dir_all(updates_dir)?;
    fs::write(&fallback_script, EMBEDDED_APPLY_SCRIPT)?;
    Ok(fallback_script)
}

pub fn prepare_apply_plan(
    install_dir: &Path,
    updates_dir: &Path,
    relaunch_exe: &Path,
) -> Result<(StagedUpdateInfo, ApplyLaunchResult), UpdaterError> {
    let staging_dir = updates_dir.join("staged");
    let meta_path = staging_dir.join("staged-meta.json");
    if !meta_path.is_file() {
        return Err(UpdaterError::Config(
            "no verified update is staged; download or import an update first".to_string(),
        ));
    }
    let staged: StagedUpdateInfo = serde_json::from_slice(&fs::read(&meta_path)?)?;
    crate::patch::validate_version_segment(&staged.from_version)?;
    crate::patch::validate_version_segment(&staged.target_version)?;
    let staged_files_dir = staging_dir.join("files");
    if !staged_files_dir.is_dir() {
        return Err(UpdaterError::Config(
            "staged files directory is missing".to_string(),
        ));
    }

    let delete_list_path = staging_dir.join("delete-list.json");
    let rollback_dir = updates_dir.join("rollback").join(&staged.from_version);
    let log_path = updates_dir.join("update.log");
    let plan_path = updates_dir.join("apply-plan.json");

    let plan = ApplyPlan {
        parent_pid: std::process::id(),
        target_version: staged.target_version.clone(),
        from_version: staged.from_version.clone(),
        target_dir: install_dir.to_path_buf(),
        staged_files_dir,
        delete_list_path,
        rollback_dir,
        relaunch_exe: relaunch_exe.to_path_buf(),
        log_path: log_path.clone(),
    };
    fs::create_dir_all(updates_dir)?;
    fs::write(&plan_path, serde_json::to_vec_pretty(&plan)?)?;

    let script_path = resolve_apply_script(install_dir, updates_dir)?;
    let requires_elevation = cfg!(windows) && !dir_is_writable(install_dir);

    Ok((
        staged.clone(),
        ApplyLaunchResult {
            launched: false,
            target_version: staged.target_version,
            requires_elevation,
            script_path,
            plan_path,
            log_path,
        },
    ))
}

pub fn launch_staged_update(
    install_dir: &Path,
    updates_dir: &Path,
    relaunch_exe: &Path,
) -> Result<ApplyLaunchResult, UpdaterError> {
    #[allow(unused_mut)]
    let (_staged, mut result) = prepare_apply_plan(install_dir, updates_dir, relaunch_exe)?;

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = result.script_path.display().to_string();
        let plan = result.plan_path.display().to_string();

        if result.requires_elevation {
            let ps_arg = format!(
                "-NoProfile -ExecutionPolicy Bypass -File \"{}\" -PlanPath \"{}\"",
                script.replace('"', "`\""),
                plan.replace('"', "`\"")
            );
            let launcher = format!(
                "Start-Process -FilePath 'powershell.exe' -ArgumentList '{}' -Verb RunAs -WindowStyle Hidden",
                ps_arg.replace('\'', "''")
            );
            let status = Command::new("powershell.exe")
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    &launcher,
                ])
                .status()?;
            if !status.success() {
                return Err(UpdaterError::Patch(
                    "elevated update launcher was cancelled or failed".to_string(),
                ));
            }
        } else {
            Command::new("powershell.exe")
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    &script,
                    "-PlanPath",
                    &plan,
                ])
                .spawn()?;
        }
        result.launched = true;
    }

    Ok(result)
}
