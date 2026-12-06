use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    Stable,
    Beta,
}

impl UpdateChannel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "stable" => Some(Self::Stable),
            "beta" => Some(Self::Beta),
            _ => None,
        }
    }
}

pub fn default_channel_for_version(version: &str) -> UpdateChannel {
    let trimmed = version.trim().trim_start_matches('v');
    if let Ok(parsed) = semver::Version::parse(trimmed) {
        if parsed.pre.is_empty() {
            return UpdateChannel::Stable;
        }
    }
    if trimmed.contains('-') {
        UpdateChannel::Beta
    } else {
        UpdateChannel::Stable
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactInfo {
    pub filename: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeltaArtifact {
    pub from_version: String,
    pub filename: String,
    pub size: u64,
    pub sha256: String,
    pub changed_files: usize,
    pub deleted_files: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileDigest {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub schema_version: u32,
    pub version: String,
    pub channel: UpdateChannel,
    pub published_at: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_setup: Option<ArtifactInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_bundle: Option<ArtifactInfo>,
    #[serde(default)]
    pub deltas: Vec<DeltaArtifact>,
    #[serde(default)]
    pub files: Vec<FileDigest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchOp {
    Bsdiff,
    Replace,
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchEntry {
    pub path: String,
    pub op: PatchOp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_sha256: Option<String>,
    #[serde(default)]
    pub target_size: u64,
    #[serde(default)]
    pub payload_size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_entry: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchMetadata {
    pub format: String,
    pub from_version: String,
    pub to_version: String,
    pub channel: UpdateChannel,
    pub created_at: String,
    pub total_target_bytes: u64,
    pub total_payload_bytes: u64,
    pub entries: Vec<PatchEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferMode {
    BinaryDelta,
    AppFileDiff,
    FullSetup,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub active_channel: UpdateChannel,
    pub update_available: bool,
    pub latest_version: Option<String>,
    pub latest_channel: Option<UpdateChannel>,
    pub transfer_mode: TransferMode,
    pub download_filename: Option<String>,
    pub download_url: Option<String>,
    pub download_size: u64,
    pub download_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_bundle_filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_bundle_url: Option<String>,
    #[serde(default)]
    pub app_bundle_size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_bundle_sha256: Option<String>,
    pub full_setup_filename: Option<String>,
    pub full_setup_url: Option<String>,
    pub full_setup_size: u64,
    pub saved_bytes: u64,
    pub savings_percent: f64,
    pub changed_files_count: usize,
    pub deleted_files_count: usize,
    pub notes: String,
    pub published_at: Option<String>,
    pub stable_migration_available: bool,
    pub latest_stable_version: Option<String>,
    pub latest_stable_notes: Option<String>,
    #[serde(default)]
    pub expected_files: Vec<FileDigest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedUpdateInfo {
    pub target_version: String,
    pub from_version: String,
    pub channel: UpdateChannel,
    pub transfer_mode: TransferMode,
    pub staged_dir: PathBuf,
    pub reconstructed_files: usize,
    pub deleted_files: usize,
    pub staged_at: String,
}
