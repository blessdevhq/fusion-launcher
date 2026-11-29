//! Typed Tauri commands for Fusion Studio GUI mode over the shared `fusion_source` core.
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter};

pub const STUDIO_PROGRESS_EVENT: &str = "fusion-studio:progress";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioProgressEvent {
    pub operation: String,
    pub stage: String,
    pub step_index: usize,
    pub total_steps: usize,
    pub detail: Option<String>,
}

use crate::fusion_source::adapters::https_url;
use crate::fusion_source::cli_authoring::{
    init_project, pack_recipe_async, publish_github_pages, test_source_async, InitOptions,
    InitReport, InitTemplate, PackOptions, PublishOptions, PublishReport, TestSourceOptions,
    TestSourceReport,
};
use crate::fusion_source::errors::{ErrorCode, FusionError};
use crate::fusion_source::fs_safety;
use crate::fusion_source::packer::{
    ArtifactInspection, ArtifactInspectionOptions, BuildReport, PackerCriticalFile, PackerEngine,
};
use crate::fusion_source::schema::{ArchiveFormat, CriticalFileRole, LocalStore};
use crate::fusion_source::signatures;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioInitRequest {
    pub dir: String,
    pub id: String,
    pub title: Option<String>,
    pub template: InitTemplate,
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioKeygenRequest {
    pub out: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioKeygenGuidance {
    pub key_path: PathBuf,
    pub permissions: String,
    pub summary: String,
    pub ci_secret_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioKeygenReport {
    pub private_key_path: PathBuf,
    pub public_key: String,
    pub backup_guidance: StudioKeygenGuidance,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioCriticalFileInput {
    pub path: String,
    pub role: CriticalFileRole,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioInspectRequest {
    pub file: String,
    pub archive: Option<ArchiveFormat>,
    pub raw_path: Option<String>,
    #[serde(default)]
    pub critical_files: Vec<StudioCriticalFileInput>,
    #[serde(default)]
    pub auto_main_executable: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioPackRequest {
    pub recipe: String,
    pub out: String,
    pub signing_key: Option<String>,
    #[serde(default)]
    pub fetch_external: bool,
    pub external_cache: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioTestRequest {
    pub source_dir: String,
    pub package_id: Option<String>,
    pub build_profile: Option<String>,
    pub controls_profile: Option<String>,
    pub external_cache: Option<String>,
    #[serde(default)]
    pub allow_network: bool,
    #[serde(default)]
    pub approve_env: Vec<String>,
    #[serde(default)]
    pub local_bases: BTreeMap<String, String>,
    #[serde(default)]
    pub user_files: BTreeMap<String, String>,
    #[serde(default)]
    pub raw_paths: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioPublishRequest {
    pub source_dir: String,
    pub out: String,
    pub public_url: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioInspectFolderRequest {
    pub dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioExecutableCandidate {
    pub relative_path: String,
    pub file_name: String,
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioFolderScan {
    pub dir: PathBuf,
    pub folder_name: String,
    pub suggested_id: String,
    pub suggested_title: String,
    pub executables: Vec<StudioExecutableCandidate>,
    pub recommended_executable: Option<String>,
    pub detected_steam_app_id: Option<String>,
    pub volume_root: Option<String>,
    pub library_root: PathBuf,
    pub same_volume_as_library: bool,
    pub suggested_library_root: Option<PathBuf>,
    pub default_project_dir: PathBuf,
    pub default_key_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StudioQuickBuildMode {
    GameModpack,
    PortableApp,
    PcPort,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioQuickBuildRequest {
    pub mode: StudioQuickBuildMode,
    pub project_dir: String,
    pub package_id: String,
    pub title: String,
    pub version: Option<String>,
    pub summary: Option<String>,
    pub maintainer: Option<String>,
    pub source_folder: String,
    pub executable: String,
    pub mod_folder: Option<String>,
    pub user_file_prompt: Option<String>,
    pub signing_key_path: String,
    pub public_url: Option<String>,
    #[serde(default)]
    pub store: Option<LocalStore>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default = "default_true")]
    pub run_clean_test: bool,
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioQuickBuildReport {
    pub source_id: String,
    pub package_id: String,
    pub title: String,
    pub version: String,
    pub mode: StudioQuickBuildMode,
    pub project_dir: PathBuf,
    pub recipe_path: PathBuf,
    pub dist_dir: PathBuf,
    pub site_dir: Option<PathBuf>,
    pub signing_key_path: PathBuf,
    pub key_created: bool,
    pub public_key: String,
    pub backup_guidance: StudioKeygenGuidance,
    pub local_install_ready: bool,
    pub artifacts_count: usize,
    pub manifests_count: usize,
    pub test_report: Option<TestSourceReport>,
    pub publish_report: Option<PublishReport>,
    pub cli_commands: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioProjectSummary {
    pub project_dir: PathBuf,
    pub dist_dir: PathBuf,
    pub site_dir: PathBuf,
    pub recipe_path: PathBuf,
    pub source_id: String,
    pub package_id: String,
    pub title: String,
    pub version: String,
    pub package_count: usize,
    pub package_titles: Vec<String>,
    pub has_dist: bool,
    pub has_site: bool,
    pub local_install_ready: bool,
    pub default_key_path: PathBuf,
    pub key_exists: bool,
    pub has_local_locator: bool,
    pub detected_app_id: Option<String>,
    pub public_url: Option<String>,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioPublishProjectRequest {
    pub project_dir: String,
    pub public_url: String,
    pub signing_key_path: String,
    #[serde(default)]
    pub store: Option<LocalStore>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default = "default_true")]
    pub run_clean_test: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioPublishProjectReport {
    pub source_id: String,
    pub package_id: String,
    pub title: String,
    pub project_dir: PathBuf,
    pub dist_public_dir: PathBuf,
    pub site_dir: PathBuf,
    pub signing_key_path: PathBuf,
    pub key_created: bool,
    pub test_report: Option<TestSourceReport>,
    pub publish_report: PublishReport,
    pub cli_commands: Vec<String>,
}

#[cfg(test)]
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioDeployGithubPagesRequest {
    pub site_dir: String,
    pub owner: String,
    pub repo: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default = "default_true")]
    pub create_repo: bool,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioDeployGithubPagesReport {
    pub repo_url: String,
    pub pages_url: String,
    pub source_index_url: String,
    pub deep_link_url: String,
    pub branch: String,
    pub created_repo: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioOpenFolderRequest {
    pub path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioDeleteProjectRequest {
    pub project_dir: String,
}

pub(crate) fn required_path(raw: &str, label: &str) -> Result<PathBuf, FusionError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            format!("{label} is required."),
        ));
    }
    Ok(PathBuf::from(trimmed))
}

fn optional_trimmed_path(raw: Option<&str>) -> Option<PathBuf> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn optional_trimmed_string(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

pub(crate) fn sanitize_package_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "my-package".to_owned()
    } else {
        trimmed
    }
}

fn humanize_folder_title(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "My Package".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn windows_or_root_volume(path: &Path) -> Option<String> {
    let mut comps = path.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Prefix(prefix)), Some(Component::RootDir)) => {
            let s = prefix.as_os_str().to_string_lossy();
            Some(format!("{s}\\"))
        }
        (Some(Component::RootDir), _) => Some("/".to_owned()),
        _ => None,
    }
}

fn same_volume_best_effort(left: &Path, right: &Path) -> bool {
    if let Ok(same) = fs_safety::same_volume(left, right) {
        return same;
    }
    let left_abs = std::path::absolute(left).unwrap_or_else(|_| left.to_path_buf());
    let right_abs = std::path::absolute(right).unwrap_or_else(|_| right.to_path_buf());
    match (
        windows_or_root_volume(&left_abs),
        windows_or_root_volume(&right_abs),
    ) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(&b),
        _ => false,
    }
}

fn should_skip_scan_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "crack"
            | "cracks"
            | "redist"
            | "_commonredist"
            | "directx"
            | "support"
            | "installers"
            | "installer"
            | "crashdumps"
            | "__pycache__"
            | ".git"
            | "node_modules"
    )
}

fn score_executable(relative: &str, file_name: &str, folder_name: &str, depth: usize) -> i32 {
    let lower_name = file_name.to_ascii_lowercase();
    let stem = lower_name.strip_suffix(".exe").unwrap_or(&lower_name);
    let mut score = (depth as i32) * 100;
    const UTILITY_MARKERS: &[&str] = &[
        "unins",
        "setup",
        "install",
        "redist",
        "vcredist",
        "dxsetup",
        "crash",
        "report",
        "updater",
        "helper",
        "config",
        "benchmark",
        "server",
        "dedicated",
        "prereq",
        "activation",
    ];
    if UTILITY_MARKERS
        .iter()
        .any(|marker| lower_name.contains(marker))
    {
        score += 1000;
    }
    if lower_name.starts_with("play") || lower_name.contains("launcher") {
        score += 20;
    }
    let folder_slug: String = folder_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let stem_slug: String = stem.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if !stem_slug.is_empty() && !folder_slug.is_empty() && folder_slug.contains(&stem_slug) {
        score -= 10;
    }
    let _ = relative;
    score
}

fn collect_executables(root: &Path, folder_name: &str) -> Vec<StudioExecutableCandidate> {
    const MAX_DEPTH: usize = 2;
    const MAX_VISITED: usize = 500;
    let mut visited = 0usize;
    let mut queue = vec![(root.to_path_buf(), String::new(), 0usize)];
    let mut found: Vec<(i32, String, String)> = Vec::new();

    while let Some((dir, prefix, depth)) = queue.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_VISITED {
                break;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            if ft.is_dir() {
                if depth < MAX_DEPTH && !should_skip_scan_dir(&name) {
                    queue.push((entry.path(), rel, depth + 1));
                }
            } else if ft.is_file() && name.to_ascii_lowercase().ends_with(".exe") {
                let score = score_executable(&rel, &name, folder_name, depth);
                found.push((score, rel, name));
            }
        }
        if visited > MAX_VISITED {
            break;
        }
    }

    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    found
        .into_iter()
        .enumerate()
        .map(
            |(index, (_, relative_path, file_name))| StudioExecutableCandidate {
                relative_path,
                file_name,
                recommended: index == 0,
            },
        )
        .collect()
}

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut in_quotes = false;
    let mut current = String::new();
    for ch in line.chars() {
        if ch == '"' {
            if in_quotes {
                tokens.push(std::mem::take(&mut current));
                in_quotes = false;
            } else {
                in_quotes = true;
            }
        } else if in_quotes {
            current.push(ch);
        }
    }
    tokens
}

fn parse_steam_acf_pair(content: &str) -> (Option<String>, Option<String>) {
    let mut app_id = None;
    let mut install_dir = None;
    for line in content.lines() {
        let tokens = extract_quoted_tokens(line);
        if tokens.len() < 2 {
            continue;
        }
        let key = tokens[0].trim();
        let value = tokens[1].trim();
        if key.eq_ignore_ascii_case("appid") && !value.is_empty() {
            app_id = Some(value.to_owned());
        } else if key.eq_ignore_ascii_case("installdir") && !value.is_empty() {
            install_dir = Some(value.to_owned());
        }
        if app_id.is_some() && install_dir.is_some() {
            break;
        }
    }
    (app_id, install_dir)
}

fn detect_steam_app_id(target_dir: &Path) -> Option<String> {
    const MAX_ACF_BYTES: u64 = 512 * 1024;
    let mut current = Some(target_dir);
    for _ in 0..=2 {
        let candidate = current?;
        let install_folder = candidate.file_name().and_then(|name| name.to_str());
        let common_dir = candidate.parent();
        let steamapps_dir = common_dir.and_then(Path::parent);
        let is_steam_layout = install_folder.is_some()
            && common_dir
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("common"))
            && steamapps_dir
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("steamapps"));
        if is_steam_layout {
            if let (Some(install_name), Some(steamapps)) = (install_folder, steamapps_dir) {
                if let Ok(entries) = fs::read_dir(steamapps) {
                    for entry in entries.flatten() {
                        let Ok(ft) = entry.file_type() else {
                            continue;
                        };
                        if ft.is_symlink() || !ft.is_file() {
                            continue;
                        }
                        let file_name = entry.file_name().to_string_lossy().into_owned();
                        let lower_name = file_name.to_ascii_lowercase();
                        if !lower_name.starts_with("appmanifest_") || !lower_name.ends_with(".acf")
                        {
                            continue;
                        }
                        let path = entry.path();
                        let Ok(meta) = fs::metadata(&path) else {
                            continue;
                        };
                        if meta.len() > MAX_ACF_BYTES {
                            continue;
                        }
                        let Ok(content) = fs::read_to_string(&path) else {
                            continue;
                        };
                        let (app_id, install_dir) = parse_steam_acf_pair(&content);
                        if install_dir
                            .as_deref()
                            .is_some_and(|dir| dir.eq_ignore_ascii_case(install_name))
                        {
                            if let Some(id) =
                                app_id.filter(|v| v.bytes().all(|b| b.is_ascii_digit()))
                            {
                                return Some(id);
                            }
                        }
                    }
                }
            }
        }
        current = candidate.parent();
    }
    read_steam_appid_txt(target_dir).or_else(|| {
        let entries = fs::read_dir(target_dir).ok()?;
        for entry in entries.take(64).flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            if let Some(id) = read_steam_appid_txt(&entry.path()) {
                return Some(id);
            }
        }
        None
    })
}

fn read_steam_appid_txt(dir: &Path) -> Option<String> {
    const MAX_APPID_TXT_BYTES: u64 = 64;
    let candidate = dir.join("steam_appid.txt");
    let meta = fs::symlink_metadata(&candidate).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_APPID_TXT_BYTES {
        return None;
    }
    let content = fs::read_to_string(&candidate).ok()?;
    let trimmed = content.trim();
    (!trimmed.is_empty() && trimmed.len() <= 12 && trimmed.bytes().all(|b| b.is_ascii_digit()))
        .then(|| trimmed.to_owned())
}

fn normalize_title_tokens(raw: &str) -> Vec<String> {
    raw.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

fn best_steam_match_for_title(
    cleaned_query: &str,
    hits: &[crate::commands::steam_metadata::SteamSearchHit],
) -> Option<String> {
    let query_tokens = normalize_title_tokens(cleaned_query);
    if query_tokens.is_empty() {
        return None;
    }
    for hit in hits {
        let hit_tokens = normalize_title_tokens(&hit.name);
        let matches_all = query_tokens.iter().all(|tok| hit_tokens.contains(tok));
        if matches_all {
            return Some(hit.app_id.clone());
        }
    }
    None
}

fn validate_package_slug(raw: &str) -> Result<String, FusionError> {
    let trimmed = raw.trim();
    let valid = !trimmed.is_empty()
        && !trimmed.starts_with('-')
        && !trimmed.ends_with('-')
        && trimmed
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'));
    if !valid {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Package ID must use lowercase letters, digits, and single dashes (for example: gta4-modpack).",
        ));
    }
    Ok(trimmed.to_owned())
}

fn normalize_slash_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn validate_executable_relative(source_folder: &Path, raw: &str) -> Result<String, FusionError> {
    let normalized = raw.trim().replace('\\', "/");
    let cleaned = normalized.trim_start_matches('/');
    if cleaned.is_empty() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "Executable path inside the folder is required.",
        ));
    }
    let rel = fs_safety::validate_relative_path(cleaned)?;
    let full = source_folder.join(&rel);
    if !full.is_file() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            format!(
                "Executable '{}' was not found inside the selected folder.",
                cleaned
            ),
        ));
    }
    Ok(cleaned.to_owned())
}

fn quote_cli_arg(value: &Path) -> String {
    let text = value.to_string_lossy();
    if text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '\\' | ':' | '=' | '-'))
    {
        text.into_owned()
    } else {
        format!("\"{}\"", text.replace('"', "\\\""))
    }
}

fn ensure_signing_key(
    signing_key_path: &Path,
) -> Result<(bool, String, StudioKeygenGuidance), FusionError> {
    if !signing_key_path.exists() {
        if let Some(parent) = signing_key_path.parent() {
            fs_safety::ensure_directory(parent)?;
        }
        let report = studio_keygen(StudioKeygenRequest {
            out: signing_key_path.to_string_lossy().into_owned(),
        })?;
        Ok((true, report.public_key, report.backup_guidance))
    } else {
        let signing_key = signatures::read_signing_key(signing_key_path)?;
        let encoded = base64::engine::general_purpose::STANDARD
            .encode(signing_key.verifying_key().as_bytes());
        let guidance = StudioKeygenGuidance {
            key_path: signing_key_path.to_path_buf(),
            permissions: "owner-only".to_owned(),
            summary: "Keep this Ed25519 PKCS#8 PEM private key outside repositories and publication directories, and store an encrypted offline backup.".to_owned(),
            ci_secret_name: "FUSION_SIGNING_KEY_PEM".to_owned(),
        };
        Ok((false, encoded, guidance))
    }
}

fn normalize_public_url(raw: &str) -> Result<String, FusionError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(FusionError::new(
            ErrorCode::InvalidUri,
            "Public HTTPS GitHub Pages URL is required.",
        ));
    }
    let parsed = url::Url::parse(trimmed).map_err(|error| {
        FusionError::new(ErrorCode::InvalidUri, format!("Invalid URL: {error}"))
    })?;
    if parsed.scheme() != "https" {
        return Err(FusionError::new(
            ErrorCode::InvalidUri,
            "Public GitHub Pages URL must use https://.",
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(FusionError::new(
            ErrorCode::InvalidUri,
            "Public Pages URL cannot contain query or fragment parameters.",
        ));
    }
    let mut normalized = parsed.to_string();
    if !normalized.ends_with('/') {
        normalized.push('/');
    }
    Ok(normalized)
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, FusionError> + Send + 'static,
) -> Result<T, FusionError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| {
            FusionError::new(ErrorCode::Io, format!("Studio worker failed: {error}"))
        })?
}

pub fn studio_init(request: StudioInitRequest) -> Result<InitReport, FusionError> {
    let dir = required_path(&request.dir, "Project directory")?;
    init_project(InitOptions {
        dir,
        id: request.id.trim().to_owned(),
        title: optional_trimmed_string(request.title.as_deref()),
        template: request.template,
        force: request.force,
    })
}

pub fn studio_keygen(request: StudioKeygenRequest) -> Result<StudioKeygenReport, FusionError> {
    let out = required_path(&request.out, "Signing key output path")?;
    let report = signatures::keygen(&out)?;
    Ok(StudioKeygenReport {
        backup_guidance: StudioKeygenGuidance {
            key_path: report.private_key_path.clone(),
            permissions: "owner-only".to_owned(),
            summary: "Keep this Ed25519 PKCS#8 PEM private key outside repositories and publication directories, and store an encrypted offline backup.".to_owned(),
            ci_secret_name: "FUSION_SIGNING_KEY_PEM".to_owned(),
        },
        private_key_path: report.private_key_path,
        public_key: report.public_key,
    })
}

pub fn studio_inspect(request: StudioInspectRequest) -> Result<ArtifactInspection, FusionError> {
    let file = required_path(&request.file, "Artifact path")?;
    let options = ArtifactInspectionOptions {
        archive: request.archive,
        raw_path: optional_trimmed_string(request.raw_path.as_deref()),
        critical_files: request
            .critical_files
            .into_iter()
            .map(|entry| PackerCriticalFile {
                path: entry.path,
                role: entry.role,
            })
            .collect(),
        auto_main_executable: request.auto_main_executable,
        attestation: None,
        archive_subpath: None,
    };
    PackerEngine::new().inspect_artifact(&file, &options)
}

pub async fn studio_pack(request: StudioPackRequest) -> Result<BuildReport, FusionError> {
    let recipe = required_path(&request.recipe, "Recipe file")?;
    let out = required_path(&request.out, "Distribution output directory")?;
    pack_recipe_async(
        PackOptions {
            recipe,
            out,
            signing_key: optional_trimmed_path(request.signing_key.as_deref()),
            fetch_external: request.fetch_external,
            external_cache: optional_trimmed_path(request.external_cache.as_deref()),
        },
        None,
    )
    .await
}

pub async fn studio_test(request: StudioTestRequest) -> Result<TestSourceReport, FusionError> {
    let source_dir = required_path(&request.source_dir, "Built source directory")?;
    let local_bases = request
        .local_bases
        .into_iter()
        .map(|(layer, path)| Ok((layer, required_path(&path, "Local base path")?)))
        .collect::<Result<BTreeMap<_, _>, FusionError>>()?;
    let user_files = request
        .user_files
        .into_iter()
        .map(|(layer, path)| Ok((layer, required_path(&path, "User file path")?)))
        .collect::<Result<BTreeMap<_, _>, FusionError>>()?;
    test_source_async(
        TestSourceOptions {
            source_dir,
            package_id: optional_trimmed_string(request.package_id.as_deref()),
            build_profile: optional_trimmed_string(request.build_profile.as_deref()),
            controls_profile: optional_trimmed_string(request.controls_profile.as_deref()),
            external_cache: optional_trimmed_path(request.external_cache.as_deref()),
            allow_network: request.allow_network,
            approve_env: request.approve_env,
            local_bases,
            user_files,
            raw_paths: request.raw_paths,
        },
        None,
    )
    .await
}

pub fn studio_publish(request: StudioPublishRequest) -> Result<PublishReport, FusionError> {
    let source_dir = required_path(&request.source_dir, "Built source directory")?;
    let out = required_path(&request.out, "Site output directory")?;
    let public_url = request.public_url.trim().to_owned();
    publish_github_pages(PublishOptions {
        source_dir,
        out,
        public_url,
        title: optional_trimmed_string(request.title.as_deref()),
    })
}

pub fn studio_inspect_folder(
    request: StudioInspectFolderRequest,
    library_root: &Path,
) -> Result<StudioFolderScan, FusionError> {
    let raw_dir = required_path(&request.dir, "Target folder")?;
    let abs_dir = std::path::absolute(&raw_dir)
        .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
    if !abs_dir.is_dir() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            format!("Folder does not exist: {}", abs_dir.display()),
        ));
    }
    let _guard = fs_safety::guard(&abs_dir)?;

    let folder_name = abs_dir
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "My Package".to_owned());
    let suggested_id = sanitize_package_slug(&folder_name);
    let suggested_title = humanize_folder_title(&folder_name);

    let executables = collect_executables(&abs_dir, &folder_name);
    let recommended_executable = executables.first().map(|item| item.relative_path.clone());
    let detected_steam_app_id = detect_steam_app_id(&abs_dir);

    let abs_library =
        std::path::absolute(library_root).unwrap_or_else(|_| library_root.to_path_buf());
    let volume_root = windows_or_root_volume(&abs_dir);
    let same_volume_as_library = same_volume_best_effort(&abs_dir, &abs_library);
    let suggested_library_root = if !same_volume_as_library {
        volume_root
            .as_deref()
            .map(|root| PathBuf::from(root).join("FusionLibrary"))
    } else {
        None
    };

    let studio_root = volume_root
        .as_deref()
        .map(|root| PathBuf::from(root).join("FusionStudio"))
        .unwrap_or_else(|| abs_dir.parent().unwrap_or(&abs_dir).join("FusionStudio"));
    let keys_root = volume_root
        .as_deref()
        .map(|root| PathBuf::from(root).join("FusionKeys"))
        .unwrap_or_else(|| abs_dir.parent().unwrap_or(&abs_dir).join("FusionKeys"));

    Ok(StudioFolderScan {
        dir: abs_dir,
        folder_name,
        suggested_id: suggested_id.clone(),
        suggested_title,
        executables,
        recommended_executable,
        detected_steam_app_id,
        volume_root,
        library_root: abs_library,
        same_volume_as_library,
        suggested_library_root,
        default_project_dir: studio_root.join(&suggested_id),
        default_key_path: keys_root.join(format!("{suggested_id}.pem")),
    })
}

// Resolve without creating directories, so overlap checks cannot write into an input.
fn quick_build_existing_parent(
    path: &Path,
) -> Result<(&Path, fs_safety::DirectoryGuard), FusionError> {
    if path.file_name().is_none()
        || path
            .components()
            .any(|part| part == std::path::Component::ParentDir)
    {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "Quick Build requires a named destination without parent traversal.",
        ));
    }
    for parent in path.ancestors().skip(1) {
        match fs::symlink_metadata(parent) {
            Ok(_) => return Ok((parent, fs_safety::guard(parent)?)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(fs_safety::io_error(
                    "Inspect destination parent",
                    parent,
                    error,
                ))
            }
        }
    }
    Err(FusionError::new(
        ErrorCode::InvalidPath,
        "Quick Build destination has no existing parent directory.",
    ))
}

fn quick_build_parent_is_inside(parent: &Path, directory: &Path) -> Result<bool, FusionError> {
    // Compare filesystem identities rather than spellings (case and 8.3 aliases on Windows).
    let identity = fs_safety::file_identity(directory)?;
    for ancestor in parent.ancestors() {
        if fs_safety::file_identity(ancestor)? == identity {
            return Ok(true);
        }
    }
    Ok(false)
}

fn quick_build_existing_project_error() -> FusionError {
    FusionError::new(
        ErrorCode::InvalidPath,
        "Quick Build requires a new project folder. Choose a path that does not exist yet.",
    )
}

#[cfg(test)]
pub async fn studio_quick_build(
    request: StudioQuickBuildRequest,
) -> Result<StudioQuickBuildReport, FusionError> {
    studio_quick_build_with_progress(request, |_| {}).await
}

pub async fn studio_quick_build_with_progress<F>(
    request: StudioQuickBuildRequest,
    mut on_progress: F,
) -> Result<StudioQuickBuildReport, FusionError>
where
    F: FnMut(StudioProgressEvent),
{
    let has_public_url = optional_trimmed_string(request.public_url.as_deref()).is_some();
    let total_steps = 2 + usize::from(request.run_clean_test) + usize::from(has_public_url);
    let mut current_step = 1usize;
    let emit = |callback: &mut F, stage: &str, step_index: usize, detail: Option<String>| {
        callback(StudioProgressEvent {
            operation: "quick_build".to_owned(),
            stage: stage.to_owned(),
            step_index,
            total_steps,
            detail,
        });
    };

    emit(&mut on_progress, "preparing", current_step, None);
    let outcome: Result<StudioQuickBuildReport, FusionError> = async {
    let package_id = validate_package_slug(&request.package_id)?;
    let title = optional_trimmed_string(Some(&request.title)).ok_or_else(|| {
        FusionError::new(ErrorCode::InvalidManifest, "Package title is required.")
    })?;
    let version =
        optional_trimmed_string(request.version.as_deref()).unwrap_or_else(|| "1.0.0".to_owned());
    let maintainer = optional_trimmed_string(request.maintainer.as_deref())
        .unwrap_or_else(|| "Fusion Community".to_owned());
    let summary = optional_trimmed_string(request.summary.as_deref());

    let project_dir =
        std::path::absolute(required_path(&request.project_dir, "Project folder")?)
            .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
    let source_folder =
        std::path::absolute(required_path(&request.source_folder, "Source folder")?)
            .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
    if !source_folder.is_dir() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            format!(
                "Selected folder does not exist: {}",
                source_folder.display()
            ),
        ));
    }
    let _source_guard = fs_safety::guard(&source_folder)?;
    let executable = validate_executable_relative(&source_folder, &request.executable)?;

    let custom_mod_dir = if matches!(request.mode, StudioQuickBuildMode::GameModpack) {
        optional_trimmed_path(request.mod_folder.as_deref())
            .map(std::path::absolute)
            .transpose()
            .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?
    } else {
        None
    };
    let _mod_guard = custom_mod_dir.as_deref().map(fs_safety::guard).transpose()?;

    let (existing_project_parent, _existing_project_parent_guard) =
        quick_build_existing_parent(&project_dir)?;
    match fs::symlink_metadata(&project_dir) {
        Ok(_) => return Err(quick_build_existing_project_error()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(fs_safety::io_error("Inspect project folder", &project_dir, error)),
    }

    let signing_key_path = std::path::absolute(required_path(
        &request.signing_key_path,
        "Signing key path",
    )?)
    .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
    let key_location_error = || {
        FusionError::new(
            ErrorCode::InvalidPath,
            "Signing key (.pem) must stay outside the project and selected input folders.",
        )
    };
    let project_key = PathBuf::from(normalize_dir_key(&project_dir));
    let signing_key = PathBuf::from(normalize_dir_key(&signing_key_path));
    if signing_key.starts_with(&project_key) || project_key.starts_with(&signing_key) {
        return Err(key_location_error());
    }
    let (existing_key_parent, _existing_key_parent_guard) =
        quick_build_existing_parent(&signing_key_path)?;
    for input in std::iter::once(source_folder.as_path()).chain(custom_mod_dir.as_deref()) {
        if quick_build_parent_is_inside(existing_project_parent, input)? {
            return Err(FusionError::new(
                ErrorCode::InvalidPath,
                "Quick Build project folder must be outside the selected source and mod folders.",
            ));
        }
        if quick_build_parent_is_inside(existing_key_parent, input)? {
            return Err(key_location_error());
        }
    }

    let public_url = optional_trimmed_string(request.public_url.as_deref()).map(|value| {
        if value.ends_with('/') {
            value
        } else {
            format!("{value}/")
        }
    });

    let source_id = format!("{package_id}-source");
    let recipe_path = project_dir.join("fusion.recipe.json");
    let dist_dir = project_dir.join("dist");
    let site_dir = project_dir.join("site");

    let project_parent = project_dir.parent().expect("validated project path has a parent");
    let _project_parent_guard = fs_safety::ensure_directory(project_parent)?;
    // Only the invocation that creates the leaf may initialize or write to it.
    match fs::create_dir(&project_dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(quick_build_existing_project_error());
        }
        Err(error) => return Err(fs_safety::io_error("Reserve project folder", &project_dir, error)),
    }
    let _project_guard = fs_safety::guard(&project_dir)?;
    // A previously nonexistent key parent can resolve differently after reservation
    // (for example, via the project's newly allocated Windows short name).
    let (key_parent, _key_parent_guard) = quick_build_existing_parent(&signing_key_path)?;
    if quick_build_parent_is_inside(key_parent, &project_dir)? {
        return Err(key_location_error());
    }
    match fs::symlink_metadata(&signing_key_path) {
        Ok(metadata) if metadata.is_dir() => return Err(key_location_error()),
        Ok(metadata) => fs_safety::check_metadata(&metadata, &signing_key_path)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(fs_safety::io_error("Inspect signing key", &signing_key_path, error)),
    }
    init_project(InitOptions {
        dir: project_dir.clone(),
        id: package_id.clone(),
        title: Some(title.clone()),
        template: InitTemplate::SteamLayer,
        force: false,
    })?;

    emit(
        &mut on_progress,
        "keygen",
        current_step,
        Some(signing_key_path.to_string_lossy().into_owned()),
    );
    let (key_created, public_key, backup_guidance) = ensure_signing_key(&signing_key_path)?;

    let local_install_ready = public_url.is_none();
    let effective_base_url = public_url
        .clone()
        .unwrap_or_else(|| format!("https://offline.fusion.invalid/{source_id}/"));

    let mut metadata = json!({
        "tags": match request.mode {
            StudioQuickBuildMode::GameModpack => vec!["modpack", "local-locator"],
            StudioQuickBuildMode::PortableApp => vec!["portable", "app"],
            StudioQuickBuildMode::PcPort => vec!["pc-port", "user-provided"],
        },
        "category": match request.mode {
            StudioQuickBuildMode::GameModpack => "modpack",
            StudioQuickBuildMode::PortableApp => "portable-app",
            StudioQuickBuildMode::PcPort => "pc-port",
        }
    });
    if let Some(summary_text) = &summary {
        metadata["summary"] = json!(summary_text);
    }

    let source_folder_norm = normalize_slash_path(&source_folder);
    let is_public = public_url.is_some();
    let trimmed_app_id = optional_trimmed_string(request.app_id.as_deref())
        .map(|raw| crate::commands::steam_metadata::validate_steam_app_id(&raw))
        .transpose()?;
    let validated_cover_url = optional_trimmed_string(request.cover_url.as_deref())
        .map(|raw| {
            https_url(&raw)?;
            Ok::<String, FusionError>(raw)
        })
        .transpose()?;
    let folder_hint = source_folder
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| title.clone());
    let (capabilities_required, layers_json) = match request.mode {
        StudioQuickBuildMode::GameModpack => {
            let mod_local_path = match custom_mod_dir.as_deref() {
                Some(path) => normalize_slash_path(path),
                None => {
                    let starter_dir = project_dir.join("layers").join("fusion-starter");
                    let pack_readme = starter_dir.join("fusion-pack").join("README.txt");
                    if !pack_readme.exists() {
                        fs_safety::atomic_write(
                            &pack_readme,
                            b"Place mod files inside this folder mirroring your game's root layout, then click Build & Verify again in Fusion Studio.\n",
                        )?;
                    }
                    "./layers/fusion-starter".to_owned()
                }
            };
            let locator_store = request.store.unwrap_or_else(|| {
                if trimmed_app_id.is_some() {
                    LocalStore::Steam
                } else {
                    LocalStore::Manual
                }
            });
            let path_hints = if is_public {
                vec![folder_hint]
            } else {
                vec![source_folder_norm.clone()]
            };
            let mut locator_json = json!({
                "reference_dir": source_folder_norm,
                "store": locator_store,
                "path_hints": path_hints,
                "match_by_path_only": true,
                "key_files": [
                    { "path": executable, "role": "main_executable" }
                ]
            });
            if let Some(app_id_value) = &trimmed_app_id {
                locator_json["app_id"] = json!(app_id_value);
            }
            (
                vec![
                    "core.layers.v1",
                    "vfs.hardlink.v1",
                    "local_locator.v1",
                    "persistence.saves.v1",
                ],
                json!([
                    {
                        "id": "base-game",
                        "title": "User-Owned Base Game",
                        "description": "Locates your local installation without modifying original files or copying base game assets into the bundle.",
                        "kind": "base",
                        "local_locator": locator_json
                    },
                    {
                        "id": "mod-layer",
                        "title": "Mod & Config Layer",
                        "kind": "mod",
                        "depends_on": ["base-game"],
                        "local_path": mod_local_path,
                        "archive": "zip",
                        "mount_path": ""
                    }
                ]),
            )
        }
        StudioQuickBuildMode::PortableApp => (
            vec!["core.layers.v1", "vfs.hardlink.v1", "persistence.saves.v1"],
            json!([
                {
                    "id": "app-base",
                    "title": "Portable Application Runtime",
                    "kind": "base",
                    "local_path": source_folder_norm,
                    "archive": "zip",
                    "mount_path": "",
                    "critical_files": [
                        { "path": executable, "role": "main_executable" }
                    ]
                }
            ]),
        ),
        StudioQuickBuildMode::PcPort => {
            let prompt = optional_trimmed_string(request.user_file_prompt.as_deref())
                .unwrap_or_else(|| {
                    "Select your own legally owned game data file. This Source never redistributes copyrighted commercial game assets.".to_owned()
                });
            (
                vec!["core.layers.v1", "vfs.hardlink.v1", "persistence.saves.v1"],
                json!([
                    {
                        "id": "port-runtime",
                        "title": "Fan PC Port Runtime",
                        "kind": "runtime",
                        "local_path": source_folder_norm,
                        "archive": "zip",
                        "mount_path": "",
                        "critical_files": [
                            { "path": executable, "role": "main_executable" }
                        ]
                    },
                    {
                        "id": "user-assets",
                        "title": "User-Provided Game Assets",
                        "kind": "base",
                        "content": "generic",
                        "mount_path": "userdata",
                        "user_provided": {
                            "instructions": prompt,
                            "archive": "raw"
                        }
                    }
                ]),
            )
        }
    };

    let mut package_obj = json!({
        "id": package_id,
        "title": title,
        "version": version,
        "platform": "pc",
        "metadata": metadata,
        "capabilities": {
            "required": capabilities_required,
            "optional": []
        },
        "layers": layers_json,
        "persistence": {
            "data_paths": ["workspace/saves"]
        },
        "launch": {
            "id": "default",
            "executable": executable,
            "args": [],
            "role": "primary"
        }
    });
    if let Some(cover) = validated_cover_url {
        package_obj["cover_url"] = json!(cover);
    }

    let recipe = json!({
        "source_info": {
            "id": source_id,
            "name": format!("{title} Source"),
            "maintainer": maintainer
        },
        "base_url": effective_base_url,
        "packages": [package_obj]
    });

    let recipe_bytes = serde_json::to_vec_pretty(&recipe)
        .map_err(|error| FusionError::new(ErrorCode::InvalidJson, error.to_string()))?;
    fs_safety::atomic_write(&recipe_path, &recipe_bytes)?;

    current_step = 2;
    emit(
        &mut on_progress,
        "packing",
        current_step,
        Some(dist_dir.to_string_lossy().into_owned()),
    );
    let pack_report = pack_recipe_async(
        PackOptions {
            recipe: recipe_path.clone(),
            out: dist_dir.clone(),
            signing_key: Some(signing_key_path.clone()),
            fetch_external: false,
            external_cache: None,
        },
        None,
    )
    .await?;

    let mut temp_user_file: Option<PathBuf> = None;
    let test_report = if request.run_clean_test {
        current_step += 1;
        emit(
            &mut on_progress,
            "verifying",
            current_step,
            Some(package_id.clone()),
        );
        let mut local_bases = BTreeMap::new();
        let mut user_files = BTreeMap::new();
        let mut raw_paths = BTreeMap::new();
        match request.mode {
            StudioQuickBuildMode::GameModpack => {
                local_bases.insert("base-game".to_owned(), source_folder.clone());
            }
            StudioQuickBuildMode::PortableApp => {}
            StudioQuickBuildMode::PcPort => {
                let verify_file =
                    std::env::temp_dir().join(fs_safety::unique_name("fusion-studio-userfile.bin"));
                fs_safety::atomic_write(&verify_file, b"fusion-studio-verify-user-provided")?;
                user_files.insert("user-assets".to_owned(), verify_file.clone());
                raw_paths.insert("user-assets".to_owned(), "user-data.bin".to_owned());
                temp_user_file = Some(verify_file);
            }
        }
        let outcome = test_source_async(
            TestSourceOptions {
                source_dir: dist_dir.clone(),
                package_id: Some(package_id.clone()),
                build_profile: None,
                controls_profile: None,
                external_cache: None,
                allow_network: false,
                approve_env: Vec::new(),
                local_bases,
                user_files,
                raw_paths,
            },
            None,
        )
        .await;
        if let Some(ref temp_file) = temp_user_file {
            let _ = fs::remove_file(temp_file);
        }
        Some(outcome?)
    } else {
        None
    };

    let publish_report = if let Some(ref url) = public_url {
        current_step += 1;
        emit(&mut on_progress, "publishing", current_step, Some(url.clone()));
        let report = publish_github_pages(PublishOptions {
            source_dir: dist_dir.clone(),
            out: site_dir.clone(),
            public_url: url.clone(),
            title: Some(title.clone()),
        })?;
        fs_safety::atomic_write(&site_dir.join(".nojekyll"), b"")?;
        Some(report)
    } else {
        None
    };

    let mut cli_commands = Vec::new();
    if key_created {
        cli_commands.push(format!(
            "fusion keygen --out {}",
            quote_cli_arg(&signing_key_path)
        ));
    }
    cli_commands.push(format!(
        "fusion pack --recipe {} --out {} --signing-key {}",
        quote_cli_arg(&recipe_path),
        quote_cli_arg(&dist_dir),
        quote_cli_arg(&signing_key_path)
    ));
    if request.run_clean_test {
        let mut test_cmd = format!(
            "fusion test --source-dir {} --package {package_id}",
            quote_cli_arg(&dist_dir)
        );
        match request.mode {
            StudioQuickBuildMode::GameModpack => {
                test_cmd.push_str(&format!(
                    " --local-base {}",
                    quote_cli_arg(&PathBuf::from(format!(
                        "base-game={}",
                        source_folder.to_string_lossy()
                    )))
                ));
            }
            StudioQuickBuildMode::PcPort => {
                test_cmd.push_str(
                    " --user-file user-assets=<your-game-file> --raw-path user-assets=user-data.bin",
                );
            }
            StudioQuickBuildMode::PortableApp => {}
        }
        cli_commands.push(test_cmd);
    }
    if let Some(ref url) = public_url {
        cli_commands.push(format!(
            "fusion publish --source-dir {} --out {} --public-url {url}",
            quote_cli_arg(&dist_dir),
            quote_cli_arg(&site_dir)
        ));
    }

    Ok(StudioQuickBuildReport {
        source_id,
        package_id,
        title,
        version,
        mode: request.mode,
        project_dir,
        recipe_path,
        dist_dir,
        site_dir: publish_report.as_ref().map(|_| site_dir),
        signing_key_path,
        key_created,
        public_key,
        backup_guidance,
        local_install_ready,
        artifacts_count: pack_report.artifacts.len(),
        manifests_count: pack_report.manifests.len(),
        test_report,
        publish_report,
        cli_commands,
    })
    }
    .await;

    match &outcome {
        Ok(_) => emit(&mut on_progress, "completed", total_steps, None),
        Err(err) => emit(
            &mut on_progress,
            "failed",
            current_step,
            Some(err.message.clone()),
        ),
    }
    outcome
}

const STUDIO_PROJECTS_CONFIG_KEY: &str = "studio_projects";

fn normalize_dir_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    {
        raw.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        raw.into_owned()
    }
}

fn load_saved_studio_projects(state: &crate::commands::AppState) -> Vec<PathBuf> {
    let Ok(store) = crate::commands::lock_app_store(state) else {
        return Vec::new();
    };
    let Ok(Some(raw)) = store.get_config(STUDIO_PROJECTS_CONFIG_KEY) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

fn record_studio_project(state: &crate::commands::AppState, project_dir: &Path) {
    let Ok(store) = crate::commands::lock_app_store(state) else {
        return;
    };
    let abs = std::path::absolute(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
    let mut entries = store
        .get_config(STUDIO_PROJECTS_CONFIG_KEY)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default();
    let new_key = normalize_dir_key(&abs);
    entries.retain(|item| normalize_dir_key(Path::new(item)) != new_key);
    entries.insert(0, abs.to_string_lossy().into_owned());
    entries.truncate(50);
    if let Ok(encoded) = serde_json::to_string(&entries) {
        let _ = store.set_config(STUDIO_PROJECTS_CONFIG_KEY, &encoded);
    }
}

fn forget_studio_project(state: &crate::commands::AppState, project_dir: &Path) {
    let Ok(store) = crate::commands::lock_app_store(state) else {
        return;
    };
    let abs = std::path::absolute(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
    let mut entries = store
        .get_config(STUDIO_PROJECTS_CONFIG_KEY)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default();
    let target_key = normalize_dir_key(&abs);
    let before = entries.len();
    entries.retain(|item| normalize_dir_key(Path::new(item)) != target_key);
    if entries.len() != before {
        if let Ok(encoded) = serde_json::to_string(&entries) {
            let _ = store.set_config(STUDIO_PROJECTS_CONFIG_KEY, &encoded);
        }
    }
}

fn default_studio_search_roots(library_root: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut push_if_dir = |candidate: PathBuf| {
        let key = normalize_dir_key(&candidate);
        if seen.insert(key) && fs::symlink_metadata(&candidate).is_ok_and(|meta| meta.is_dir()) {
            roots.push(candidate);
        }
    };

    if let Some(root) = windows_or_root_volume(library_root) {
        push_if_dir(PathBuf::from(root).join("FusionStudio"));
    }
    #[cfg(windows)]
    {
        for drive in b'C'..=b'Z' {
            push_if_dir(PathBuf::from(format!("{}:\\FusionStudio", drive as char)));
        }
    }
    roots
}

fn modified_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|dur| u64::try_from(dur.as_millis()).ok())
        .unwrap_or(0)
}

fn default_key_path_for_project(project_dir: &Path, package_id: &str) -> PathBuf {
    let keys_root = windows_or_root_volume(project_dir)
        .map(|root| PathBuf::from(root).join("FusionKeys"))
        .unwrap_or_else(|| {
            project_dir
                .parent()
                .unwrap_or(project_dir)
                .join("FusionKeys")
        });
    keys_root.join(format!("{package_id}.pem"))
}

fn extract_recipe_locator_info(recipe_path: &Path) -> (bool, Option<String>) {
    const MAX_RECIPE_BYTES: u64 = 2 * 1024 * 1024;
    let Ok(meta) = fs::metadata(recipe_path) else {
        return (false, None);
    };
    if !meta.is_file() || meta.len() > MAX_RECIPE_BYTES {
        return (false, None);
    }
    let Ok(bytes) = fs::read(recipe_path) else {
        return (false, None);
    };
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return (false, None);
    };
    let Some(layers) = val
        .get("packages")
        .or_else(|| val.get("games"))
        .and_then(|arr| arr.as_array())
        .and_then(|arr| arr.first())
        .and_then(|pkg| pkg.get("layers"))
        .and_then(|arr| arr.as_array())
    else {
        return (false, None);
    };

    let mut has_locator = false;
    let mut app_id = None;
    for layer in layers {
        if let Some(locator) = layer.get("local_locator").and_then(|v| v.as_object()) {
            has_locator = true;
            if app_id.is_none() {
                app_id = locator
                    .get("app_id")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_owned);
            }
        }
    }
    (has_locator, app_id)
}

fn extract_public_url_from_index(index_path: &Path) -> Option<String> {
    let bytes = fs::read(index_path).ok()?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let pkg = val
        .get("games")
        .or_else(|| val.get("packages"))
        .and_then(|arr| arr.as_array())
        .and_then(|arr| arr.first())?;
    let url = pkg.get("manifest_url").and_then(|v| v.as_str())?;
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return None;
    }
    if url.starts_with("https://offline.fusion.invalid/") {
        return None;
    }
    url.split_once("manifests/")
        .map(|(prefix, _)| prefix.to_owned())
}

fn collect_package_titles(arr: &[serde_json::Value]) -> Vec<String> {
    arr.iter()
        .filter_map(|entry| {
            entry
                .get("title")
                .and_then(|v| v.as_str())
                .or_else(|| entry.get("id").and_then(|v| v.as_str()))
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        })
        .collect()
}

fn extract_recipe_packages(recipe_path: &Path) -> (Option<String>, Option<String>, Vec<String>) {
    let Ok(bytes) = fs::read(recipe_path) else {
        return (None, None, Vec::new());
    };
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return (None, None, Vec::new());
    };
    let Some(arr) = val
        .get("packages")
        .or_else(|| val.get("games"))
        .and_then(|v| v.as_array())
    else {
        return (None, None, Vec::new());
    };
    let titles = collect_package_titles(arr);
    let Some(pkg) = arr.first() else {
        return (None, None, titles);
    };
    let title = pkg
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    let version = pkg
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    (title, version, titles)
}

fn inspect_project_dir(project_dir: &Path) -> Option<StudioProjectSummary> {
    let abs = std::path::absolute(project_dir).ok()?;
    if fs_safety::guard(&abs).is_err() {
        return None;
    }
    let dist_dir = abs.join("dist");
    let site_dir = abs.join("site");
    let recipe_path = abs.join("fusion.recipe.json");
    let index_path = dist_dir.join("source-index.json");
    let site_index_path = site_dir.join("source-index.json");
    let has_site = site_index_path.is_file() && site_dir.join("index.html").is_file();
    let (has_local_locator, detected_app_id) = extract_recipe_locator_info(&recipe_path);
    let public_url = extract_public_url_from_index(&site_index_path)
        .or_else(|| extract_public_url_from_index(&index_path));

    if index_path.is_file() {
        let bytes = fs::read(&index_path).ok()?;
        let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let source_id = val.pointer("/source_info/id")?.as_str()?.to_owned();
        let pkg_arr = val
            .get("games")
            .or_else(|| val.get("packages"))
            .and_then(|arr| arr.as_array())?;
        let pkg = pkg_arr.first()?;
        let package_id = pkg.get("id")?.as_str()?.to_owned();
        let (recipe_title, recipe_version, recipe_titles) = extract_recipe_packages(&recipe_path);
        let title = recipe_title.unwrap_or_else(|| {
            pkg.get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(&package_id)
                .to_owned()
        });
        let version = recipe_version.unwrap_or_else(|| {
            pkg.get("version")
                .and_then(|v| v.as_str())
                .unwrap_or("1.0.0")
                .to_owned()
        });
        let package_titles = if recipe_titles.is_empty() {
            let indexed = collect_package_titles(pkg_arr);
            if indexed.is_empty() {
                vec![title.clone()]
            } else {
                indexed
            }
        } else {
            recipe_titles
        };
        let package_count = package_titles.len().max(1);
        let local_install_ready = pkg
            .get("manifest_url")
            .and_then(|v| v.as_str())
            .is_some_and(|url| url.starts_with("https://offline.fusion.invalid/"));
        let default_key_path = default_key_path_for_project(&abs, &package_id);
        let key_exists = default_key_path.is_file();
        return Some(StudioProjectSummary {
            project_dir: abs,
            dist_dir,
            site_dir,
            recipe_path,
            source_id,
            package_id,
            title,
            version,
            package_count,
            package_titles,
            has_dist: true,
            has_site,
            local_install_ready,
            default_key_path,
            key_exists,
            has_local_locator,
            detected_app_id,
            public_url,
            updated_at_ms: modified_ms(&index_path),
        });
    }

    if recipe_path.is_file() {
        let bytes = fs::read(&recipe_path).ok()?;
        let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let source_id = val.pointer("/source_info/id")?.as_str()?.to_owned();
        let pkg_arr = val
            .get("packages")
            .or_else(|| val.get("games"))
            .and_then(|arr| arr.as_array())?;
        let pkg = pkg_arr.first()?;
        let package_id = pkg.get("id")?.as_str()?.to_owned();
        let title = pkg
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(&package_id)
            .to_owned();
        let version = pkg
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("1.0.0")
            .to_owned();
        let mut package_titles = collect_package_titles(pkg_arr);
        if package_titles.is_empty() {
            package_titles.push(title.clone());
        }
        let package_count = package_titles.len().max(1);
        let default_key_path = default_key_path_for_project(&abs, &package_id);
        let key_exists = default_key_path.is_file();
        return Some(StudioProjectSummary {
            project_dir: abs,
            dist_dir,
            site_dir,
            recipe_path: recipe_path.clone(),
            source_id,
            package_id,
            title,
            version,
            package_count,
            package_titles,
            has_dist: false,
            has_site,
            local_install_ready: false,
            default_key_path,
            key_exists,
            has_local_locator,
            detected_app_id,
            public_url,
            updated_at_ms: modified_ms(&recipe_path),
        });
    }

    None
}

pub fn studio_list_projects(
    saved_dirs: &[PathBuf],
    search_roots: &[PathBuf],
) -> Vec<StudioProjectSummary> {
    let mut candidates = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut push_candidate = |dir: PathBuf| {
        let abs = std::path::absolute(&dir).unwrap_or(dir);
        let key = normalize_dir_key(&abs);
        if seen.insert(key) {
            candidates.push(abs);
        }
    };

    for dir in saved_dirs {
        push_candidate(dir.clone());
    }
    for root in search_roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry
                .file_type()
                .is_ok_and(|ft| ft.is_dir() && !ft.is_symlink())
            {
                push_candidate(entry.path());
            }
        }
    }

    let mut projects: Vec<StudioProjectSummary> = candidates
        .iter()
        .filter_map(|dir| inspect_project_dir(dir))
        .collect();
    projects.sort_by(|a, b| {
        b.updated_at_ms
            .cmp(&a.updated_at_ms)
            .then_with(|| a.title.cmp(&b.title))
    });
    projects
}

#[tauri::command]
pub async fn fusion_studio_inspect_folder(
    request: StudioInspectFolderRequest,
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<StudioFolderScan, FusionError> {
    let library_root = crate::commands::library_root_for_app_state(&state);
    let mut scan = blocking(move || studio_inspect_folder(request, &library_root)).await?;
    if scan.detected_steam_app_id.is_none() {
        let query = crate::commands::steam_metadata::clean_game_search_query(&scan.suggested_title);
        if !query.is_empty() {
            if let Ok(Ok(hits)) = tokio::time::timeout(
                std::time::Duration::from_secs(4),
                crate::commands::steam_metadata::steam_search_apps(&query, None),
            )
            .await
            {
                scan.detected_steam_app_id = best_steam_match_for_title(&query, &hits);
            }
        }
    }
    Ok(scan)
}

#[tauri::command]
pub async fn fusion_studio_quick_build(
    request: StudioQuickBuildRequest,
    app: AppHandle,
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<StudioQuickBuildReport, FusionError> {
    let report = studio_quick_build_with_progress(request, |event| {
        let _ = app.emit(STUDIO_PROGRESS_EVENT, &event);
    })
    .await?;
    record_studio_project(&state, &report.project_dir);
    Ok(report)
}

#[tauri::command]
pub async fn fusion_studio_list_projects(
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<Vec<StudioProjectSummary>, FusionError> {
    let saved = load_saved_studio_projects(&state);
    let library_root = crate::commands::library_root_for_app_state(&state);
    let roots = default_studio_search_roots(&library_root);
    blocking(move || Ok(studio_list_projects(&saved, &roots))).await
}

pub fn studio_delete_project(request: StudioDeleteProjectRequest) -> Result<(), FusionError> {
    let raw = required_path(&request.project_dir, "Project folder")?;
    let abs = std::path::absolute(&raw)
        .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
    if abs.parent().is_none() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "Refusing to delete a drive root.",
        ));
    }
    if !abs.is_dir() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            format!("Project folder does not exist: {}", abs.display()),
        ));
    }
    {
        let _guard = fs_safety::guard(&abs)?;
        let is_studio_project = abs.join("fusion.recipe.json").is_file()
            || abs.join("dist").join("source-index.json").is_file();
        if !is_studio_project {
            return Err(FusionError::new(
                ErrorCode::InvalidPath,
                "Refusing to delete a folder that does not contain fusion.recipe.json or dist/source-index.json.",
            ));
        }
    }
    fs_safety::safe_remove_tree(&abs)
}

#[tauri::command]
pub async fn fusion_studio_open_folder(
    request: StudioOpenFolderRequest,
) -> Result<(), FusionError> {
    let raw = required_path(&request.path, "Folder path")?;
    let abs = std::path::absolute(&raw)
        .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
    blocking(move || {
        let _guard = fs_safety::guard(&abs)?;
        crate::commands::open_path(&abs).map_err(|message| FusionError::new(ErrorCode::Io, message))
    })
    .await
}

#[tauri::command]
pub async fn fusion_studio_delete_project(
    request: StudioDeleteProjectRequest,
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<(), FusionError> {
    let project_path = PathBuf::from(&request.project_dir);
    blocking(move || studio_delete_project(request)).await?;
    forget_studio_project(&state, &project_path);
    Ok(())
}

#[tauri::command]
pub async fn fusion_studio_init(request: StudioInitRequest) -> Result<InitReport, FusionError> {
    blocking(move || studio_init(request)).await
}

#[tauri::command]
pub async fn fusion_studio_keygen(
    request: StudioKeygenRequest,
) -> Result<StudioKeygenReport, FusionError> {
    blocking(move || studio_keygen(request)).await
}

#[tauri::command]
pub async fn fusion_studio_inspect(
    request: StudioInspectRequest,
) -> Result<ArtifactInspection, FusionError> {
    blocking(move || studio_inspect(request)).await
}

#[tauri::command]
pub async fn fusion_studio_pack(
    request: StudioPackRequest,
    app: AppHandle,
) -> Result<BuildReport, FusionError> {
    let detail = Some(request.out.clone());
    let _ = app.emit(
        STUDIO_PROGRESS_EVENT,
        &StudioProgressEvent {
            operation: "pack".to_owned(),
            stage: "packing".to_owned(),
            step_index: 1,
            total_steps: 1,
            detail: detail.clone(),
        },
    );
    let result = studio_pack(request).await;
    let final_event = match &result {
        Ok(_) => StudioProgressEvent {
            operation: "pack".to_owned(),
            stage: "completed".to_owned(),
            step_index: 1,
            total_steps: 1,
            detail,
        },
        Err(err) => StudioProgressEvent {
            operation: "pack".to_owned(),
            stage: "failed".to_owned(),
            step_index: 1,
            total_steps: 1,
            detail: Some(err.message.clone()),
        },
    };
    let _ = app.emit(STUDIO_PROGRESS_EVENT, &final_event);
    result
}

#[tauri::command]
pub async fn fusion_studio_test(
    request: StudioTestRequest,
    app: AppHandle,
) -> Result<TestSourceReport, FusionError> {
    let detail = Some(request.source_dir.clone());
    let _ = app.emit(
        STUDIO_PROGRESS_EVENT,
        &StudioProgressEvent {
            operation: "test".to_owned(),
            stage: "verifying".to_owned(),
            step_index: 1,
            total_steps: 1,
            detail: detail.clone(),
        },
    );
    let result = studio_test(request).await;
    let final_event = match &result {
        Ok(_) => StudioProgressEvent {
            operation: "test".to_owned(),
            stage: "completed".to_owned(),
            step_index: 1,
            total_steps: 1,
            detail,
        },
        Err(err) => StudioProgressEvent {
            operation: "test".to_owned(),
            stage: "failed".to_owned(),
            step_index: 1,
            total_steps: 1,
            detail: Some(err.message.clone()),
        },
    };
    let _ = app.emit(STUDIO_PROGRESS_EVENT, &final_event);
    result
}

#[tauri::command]
pub async fn fusion_studio_publish(
    request: StudioPublishRequest,
) -> Result<PublishReport, FusionError> {
    blocking(move || studio_publish(request)).await
}

// Signed local and publication indexes are both identity anchors. A recipe
// declaring a key is also pinned, even before it has been built.
fn studio_publish_pinned_key(
    project_dir: &Path,
    recipe: &serde_json::Value,
    source_id: &str,
) -> Result<Option<String>, FusionError> {
    let mut pinned = match recipe.pointer("/source_info/public_key") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(key)) => Some(key.clone()),
        _ => return Err(publish_identity_error()),
    };
    for relative in [
        "dist/source-index.json",
        "dist-public/source-index.json",
        "site/source-index.json",
    ] {
        let path = project_dir.join(relative);
        match fs::symlink_metadata(&path) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(fs_safety::io_error("Inspect source index", &path, error)),
        }
        let mut text = String::new();
        fs_safety::open_read(&path)?
            .read_to_string(&mut text)
            .map_err(|_| publish_identity_error())?;
        let wire = signatures::parse_wire_index(&text)?;
        if signatures::verify_wire_index(&wire, None, None)? {
            let key = wire
                .pointer("/source_info/public_key")
                .and_then(|key| key.as_str())
                .ok_or_else(publish_identity_error)?;
            if signatures::source_id(&wire)? != source_id
                || pinned.as_deref().is_some_and(|expected| expected != key)
            {
                return Err(publish_identity_error());
            }
            pinned = Some(key.to_owned());
        }
    }
    Ok(pinned)
}

fn publish_identity_error() -> FusionError {
    FusionError::new(
        ErrorCode::InvalidSourceSignature,
        "Publish requires the original Source identity and its existing signing key. Restore the original key from backup.",
    )
}

fn check_publish_key_location(
    project_dir: &Path,
    signing_key_path: &Path,
    key_parent: &Path,
    recipe: &crate::fusion_source::packer::PackerRecipe,
) -> Result<(), FusionError> {
    let overlap = || {
        FusionError::new(
            ErrorCode::InvalidPath,
            "The signing key must stay outside the project and all published layer inputs.",
        )
    };
    if quick_build_parent_is_inside(key_parent, project_dir)? {
        return Err(overlap());
    }
    let key_identity = match fs::symlink_metadata(signing_key_path) {
        Ok(_) => Some(fs_safety::file_identity(signing_key_path)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(overlap()),
    };
    for input in recipe
        .packages
        .iter()
        .flat_map(|pkg| &pkg.layers)
        .filter_map(|layer| layer.local_path.as_ref())
    {
        let input = std::path::absolute(project_dir.join(input)).map_err(|_| {
            FusionError::new(
                ErrorCode::InvalidPath,
                "Cannot resolve a published layer input.",
            )
        })?;
        if normalize_dir_key(&input) == normalize_dir_key(signing_key_path) {
            return Err(overlap());
        }
        let metadata = fs::symlink_metadata(&input)
            .map_err(|e| fs_safety::io_error("Inspect published layer input", &input, e))?;
        fs_safety::check_metadata(&metadata, &input)?;
        if metadata.is_dir() && quick_build_parent_is_inside(key_parent, &input)? {
            return Err(overlap());
        }
        if let Some(identity) = &key_identity {
            if &fs_safety::file_identity(&input)? == identity {
                return Err(overlap());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub async fn studio_publish_project(
    request: StudioPublishProjectRequest,
) -> Result<StudioPublishProjectReport, FusionError> {
    studio_publish_project_with_progress(request, |_| {}).await
}

pub async fn studio_publish_project_with_progress<F>(
    request: StudioPublishProjectRequest,
    mut on_progress: F,
) -> Result<StudioPublishProjectReport, FusionError>
where
    F: FnMut(StudioProgressEvent),
{
    let total_steps = 3 + usize::from(request.run_clean_test);
    let mut current_step = 1usize;
    let emit = |callback: &mut F, stage: &str, step_index: usize, detail: Option<String>| {
        callback(StudioProgressEvent {
            operation: "publish_project".to_owned(),
            stage: stage.to_owned(),
            step_index,
            total_steps,
            detail,
        });
    };

    emit(&mut on_progress, "preparing", current_step, None);
    let outcome: Result<StudioPublishProjectReport, FusionError> = async {
        let project_dir =
            std::path::absolute(required_path(&request.project_dir, "Project folder")?)
                .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
        if !project_dir.is_dir() {
            return Err(FusionError::new(
                ErrorCode::InvalidPath,
                format!("Project folder does not exist: {}", project_dir.display()),
            ));
        }
        let _project_guard = fs_safety::guard(&project_dir)?;

        let source_recipe_path = project_dir.join("fusion.recipe.json");
        if !source_recipe_path.is_file() {
            return Err(FusionError::new(
                ErrorCode::InvalidPath,
                format!("fusion.recipe.json not found in {}", project_dir.display()),
            ));
        }

        let public_url = normalize_public_url(&request.public_url)?;
        let signing_key_path = std::path::absolute(required_path(
            &request.signing_key_path,
            "Signing key path",
        )?)
        .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
        let (key_parent, _key_parent_guard) = quick_build_existing_parent(&signing_key_path)?;

        let recipe_bytes = fs::read(&source_recipe_path)
            .map_err(|e| fs_safety::io_error("Read fusion.recipe.json", &source_recipe_path, e))?;
        let mut recipe_val: serde_json::Value =
            serde_json::from_slice(&recipe_bytes).map_err(|e| {
                FusionError::new(ErrorCode::InvalidJson, format!("Invalid recipe JSON: {e}"))
            })?;

        let source_id = recipe_val
            .pointer("/source_info/id")
            .and_then(|v| v.as_str())
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| {
                FusionError::new(ErrorCode::InvalidManifest, "Recipe missing source_info.id.")
            })?
            .to_owned();

        let typed_recipe: crate::fusion_source::packer::PackerRecipe =
            serde_json::from_value(recipe_val.clone())
                .map_err(|e| FusionError::new(ErrorCode::InvalidManifest, e.to_string()))?;
        check_publish_key_location(&project_dir, &signing_key_path, key_parent, &typed_recipe)?;
        let pinned_key = studio_publish_pinned_key(&project_dir, &recipe_val, &source_id)?;
        if let Some(expected) = &pinned_key {
            let key = signatures::read_signing_key(&signing_key_path)
                .map_err(|_| publish_identity_error())?;
            let actual =
                base64::engine::general_purpose::STANDARD.encode(key.verifying_key().as_bytes());
            if &actual != expected {
                return Err(publish_identity_error());
            }
            recipe_val["source_info"]["public_key"] = json!(expected);
        }
        let trimmed_app_id = optional_trimmed_string(request.app_id.as_deref())
            .map(|raw| crate::commands::steam_metadata::validate_steam_app_id(&raw))
            .transpose()?;
        let effective_store = request.store.unwrap_or_else(|| {
            if trimmed_app_id.is_some() {
                LocalStore::Steam
            } else {
                LocalStore::Manual
            }
        });

        let mut persisted_recipe = recipe_val.clone();
        let mut persisted_changed = false;

        let mut local_bases: BTreeMap<String, PathBuf> = BTreeMap::new();
        let mut user_provided_layers: Vec<String> = Vec::new();
        let mut package_id_opt: Option<String> = None;
        let mut title_opt: Option<String> = None;

        if let Some(root_obj) = recipe_val.as_object_mut() {
            root_obj.insert("base_url".to_owned(), json!(public_url));
        }
        let pkg_key = if recipe_val.get("packages").is_some() {
            "packages"
        } else {
            "games"
        };
        if let Some(persisted_pkgs) = persisted_recipe
            .get_mut(pkg_key)
            .and_then(|v| v.as_array_mut())
        {
            for (pkg_idx, pkg) in persisted_pkgs.iter_mut().enumerate() {
                if pkg_idx != 0 {
                    continue;
                }
                if let Some(layers) = pkg.get_mut("layers").and_then(|v| v.as_array_mut()) {
                    for layer in layers.iter_mut() {
                        if let Some(locator) = layer
                            .get_mut("local_locator")
                            .and_then(|v| v.as_object_mut())
                        {
                            let store_val = json!(effective_store);
                            if locator.get("store") != Some(&store_val) {
                                locator.insert("store".to_owned(), store_val);
                                persisted_changed = true;
                            }
                            if let Some(ref app_id_val) = trimmed_app_id {
                                let id_val = json!(app_id_val);
                                if locator.get("app_id") != Some(&id_val) {
                                    locator.insert("app_id".to_owned(), id_val);
                                    persisted_changed = true;
                                }
                            } else if locator.remove("app_id").is_some() {
                                persisted_changed = true;
                            }
                        }
                    }
                }
            }
        }
        if persisted_changed {
            let persisted_bytes = serde_json::to_vec_pretty(&persisted_recipe)
                .map_err(|e| FusionError::new(ErrorCode::InvalidJson, e.to_string()))?;
            fs_safety::atomic_write(&source_recipe_path, &persisted_bytes)?;
        }
        let packages = recipe_val
            .get_mut(pkg_key)
            .and_then(|v| v.as_array_mut())
            .ok_or_else(|| {
                FusionError::new(
                    ErrorCode::InvalidManifest,
                    "Recipe must contain at least one package entry.",
                )
            })?;
        for (pkg_idx, pkg) in packages.iter_mut().enumerate() {
            let pkg_id = pkg
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| "package".to_owned());
            let pkg_title = pkg
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| pkg_id.clone());
            if package_id_opt.is_none() {
                package_id_opt = Some(pkg_id);
                title_opt = Some(pkg_title.clone());
            }

            if let Some(layers) = pkg.get_mut("layers").and_then(|v| v.as_array_mut()) {
                for layer in layers.iter_mut() {
                    let layer_id = layer
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("base-game")
                        .to_owned();
                    if layer.get("user_provided").is_some_and(|v| !v.is_null()) {
                        user_provided_layers.push(layer_id.clone());
                    }
                    if let Some(locator) = layer
                        .get_mut("local_locator")
                        .and_then(|v| v.as_object_mut())
                    {
                        let ref_dir = locator
                            .get("reference_dir")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|v| !v.is_empty())
                            .map(str::to_owned);
                        if let Some(ref ref_dir_str) = ref_dir {
                            local_bases.insert(layer_id.clone(), PathBuf::from(ref_dir_str));
                        }
                        let folder_hint = ref_dir
                            .as_deref()
                            .and_then(|dir| Path::new(dir).file_name())
                            .map(|name| name.to_string_lossy().into_owned())
                            .filter(|name| !name.trim().is_empty())
                            .unwrap_or_else(|| pkg_title.clone());
                        locator.insert("path_hints".to_owned(), json!([folder_hint]));
                        if pkg_idx == 0 {
                            locator.insert("store".to_owned(), json!(effective_store));
                            if let Some(ref app_id_val) = trimmed_app_id {
                                locator.insert("app_id".to_owned(), json!(app_id_val));
                            } else {
                                locator.remove("app_id");
                            }
                        }
                    }
                }
            }
        }

        let package_id = package_id_opt.ok_or_else(|| {
            FusionError::new(
                ErrorCode::InvalidManifest,
                "Recipe must contain at least one package entry.",
            )
        })?;
        let title = title_opt.unwrap_or_else(|| package_id.clone());

        let key_created = if pinned_key.is_some() {
            false
        } else {
            ensure_signing_key(&signing_key_path)?.0
        };
        let publish_recipe_path = project_dir.join("fusion.publish.recipe.json");
        let dist_public_dir = project_dir.join("dist-public");
        let site_dir = project_dir.join("site");

        let publish_recipe_bytes = serde_json::to_vec_pretty(&recipe_val)
            .map_err(|e| FusionError::new(ErrorCode::InvalidJson, e.to_string()))?;
        fs_safety::atomic_write(&publish_recipe_path, &publish_recipe_bytes)?;

        current_step = 2;
        emit(
            &mut on_progress,
            "packing",
            current_step,
            Some(dist_public_dir.to_string_lossy().into_owned()),
        );
        let _pack_report = pack_recipe_async(
            PackOptions {
                recipe: publish_recipe_path.clone(),
                out: dist_public_dir.clone(),
                signing_key: Some(signing_key_path.clone()),
                fetch_external: false,
                external_cache: None,
            },
            None,
        )
        .await?;

        let mut temp_verify_files: Vec<PathBuf> = Vec::new();
        let test_report = if request.run_clean_test {
            current_step += 1;
            emit(
                &mut on_progress,
                "verifying",
                current_step,
                Some(package_id.clone()),
            );
            let mut user_files = BTreeMap::new();
            let mut raw_paths = BTreeMap::new();
            for layer_id in &user_provided_layers {
                let verify_file =
                    std::env::temp_dir().join(fs_safety::unique_name("fusion-studio-userfile.bin"));
                fs_safety::atomic_write(&verify_file, b"fusion-studio-verify-user-provided")?;
                user_files.insert(layer_id.clone(), verify_file.clone());
                raw_paths.insert(layer_id.clone(), "user-data.bin".to_owned());
                temp_verify_files.push(verify_file);
            }
            let verify_outcome = test_source_async(
                TestSourceOptions {
                    source_dir: dist_public_dir.clone(),
                    package_id: None,
                    build_profile: None,
                    controls_profile: None,
                    external_cache: None,
                    allow_network: false,
                    approve_env: Vec::new(),
                    local_bases: local_bases.clone(),
                    user_files,
                    raw_paths,
                },
                None,
            )
            .await;
            for temp_file in &temp_verify_files {
                let _ = fs::remove_file(temp_file);
            }
            Some(verify_outcome?)
        } else {
            None
        };

        current_step += 1;
        emit(
            &mut on_progress,
            "publishing",
            current_step,
            Some(public_url.clone()),
        );
        let publish_report = publish_github_pages(PublishOptions {
            source_dir: dist_public_dir.clone(),
            out: site_dir.clone(),
            public_url: public_url.clone(),
            title: Some(title.clone()),
        })?;
        fs_safety::atomic_write(&site_dir.join(".nojekyll"), b"")?;

        let mut cli_commands = Vec::new();
        cli_commands.push(format!(
            "fusion pack --recipe {} --out {} --signing-key {}",
            quote_cli_arg(&publish_recipe_path),
            quote_cli_arg(&dist_public_dir),
            quote_cli_arg(&signing_key_path)
        ));
        if request.run_clean_test {
            let mut test_cmd = format!(
                "fusion test --source-dir {} --package {package_id}",
                quote_cli_arg(&dist_public_dir)
            );
            for (layer_id, base_path) in &local_bases {
                test_cmd.push_str(&format!(
                    " --local-base {}",
                    quote_cli_arg(&PathBuf::from(format!(
                        "{layer_id}={}",
                        base_path.to_string_lossy()
                    )))
                ));
            }
            cli_commands.push(test_cmd);
        }
        cli_commands.push(format!(
            "fusion publish --source-dir {} --out {} --public-url {public_url}",
            quote_cli_arg(&dist_public_dir),
            quote_cli_arg(&site_dir)
        ));

        Ok(StudioPublishProjectReport {
            source_id,
            package_id,
            title,
            project_dir,
            dist_public_dir,
            site_dir,
            signing_key_path,
            key_created,
            test_report,
            publish_report,
            cli_commands,
        })
    }
    .await;

    match &outcome {
        Ok(_) => emit(&mut on_progress, "completed", total_steps, None),
        Err(err) => emit(
            &mut on_progress,
            "failed",
            current_step,
            Some(err.message.clone()),
        ),
    }
    outcome
}

pub(crate) fn new_background_command(program: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

#[cfg(test)]
fn is_valid_github_owner(owner: &str) -> bool {
    !owner.is_empty()
        && owner.len() <= 39
        && !owner.starts_with('-')
        && !owner.ends_with('-')
        && !owner.contains("--")
        && owner
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-'))
}

#[cfg(test)]
fn is_valid_github_repo(repo: &str) -> bool {
    !repo.is_empty()
        && repo.len() <= 100
        && repo != "."
        && repo != ".."
        && !repo.contains("..")
        && !repo.starts_with('-')
        && repo
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.'))
}

#[cfg(test)]
fn audit_site_tree(root: &Path, depth: usize) -> Result<(), FusionError> {
    if depth > 20 {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "Site directory nesting exceeds safety limit.",
        ));
    }
    let entries =
        fs::read_dir(root).map_err(|e| fs_safety::io_error("Audit site directory", root, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| fs_safety::io_error("Read site entry", root, e))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| fs_safety::io_error("Inspect site entry", &path, e))?;
        if meta.file_type().is_symlink() {
            return Err(FusionError::new(
                ErrorCode::InvalidPath,
                format!(
                    "Refusing to publish symlink inside site/: {}",
                    path.display()
                ),
            ));
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if meta.is_dir() {
            if name == ".git" {
                continue;
            }
            audit_site_tree(&path, depth + 1)?;
        } else if lower.ends_with(".pem") || lower.ends_with(".key") {
            return Err(FusionError::new(
                ErrorCode::InvalidPath,
                format!(
                    "Refusing to publish private key file detected inside site/: {}",
                    path.display()
                ),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
pub fn validate_github_deploy_inputs(
    site_dir: &Path,
    owner: &str,
    repo: &str,
) -> Result<(PathBuf, String, String), FusionError> {
    let clean_owner = owner.trim();
    let clean_repo = repo.trim();
    if !is_valid_github_owner(clean_owner) {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "GitHub owner login contains unsupported characters.",
        ));
    }
    if !is_valid_github_repo(clean_repo) {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Repository name may only contain letters, digits, dashes, underscores, or dots.",
        ));
    }

    let abs_site = std::path::absolute(site_dir)
        .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
    if !abs_site.is_dir() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            format!(
                "Published site directory does not exist: {}",
                abs_site.display()
            ),
        ));
    }
    let _site_guard = fs_safety::guard(&abs_site)?;

    let index_path = abs_site.join("source-index.json");
    let html_path = abs_site.join("index.html");
    if !index_path.is_file() || !html_path.is_file() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "site/ must contain source-index.json and index.html before deploying.",
        ));
    }
    let index_bytes = fs::read(&index_path)
        .map_err(|e| fs_safety::io_error("Read site source-index.json", &index_path, e))?;
    if String::from_utf8_lossy(&index_bytes).contains("https://offline.fusion.invalid/") {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "site/source-index.json still points to offline.fusion.invalid; rebuild site/ with your GitHub Pages URL first.",
        ));
    }
    audit_site_tree(&abs_site, 0)?;

    Ok((abs_site, clean_owner.to_owned(), clean_repo.to_owned()))
}

#[tauri::command]
pub async fn fusion_studio_publish_project(
    request: StudioPublishProjectRequest,
    app: AppHandle,
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<StudioPublishProjectReport, FusionError> {
    let report = studio_publish_project_with_progress(request, |event| {
        let _ = app.emit(STUDIO_PROGRESS_EVENT, &event);
    })
    .await?;
    record_studio_project(&state, &report.project_dir);
    Ok(report)
}

#[tauri::command]
pub async fn fusion_studio_github_status(
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<crate::commands::studio_github::StudioGithubStatus, FusionError> {
    Ok(crate::commands::studio_github::studio_github_status_with_state(&state).await)
}

#[tauri::command]
pub async fn fusion_studio_github_device_start(
    request: crate::commands::studio_github::StudioGithubDeviceStartRequest,
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<crate::commands::studio_github::StudioGithubDeviceStartReport, FusionError> {
    crate::commands::studio_github::studio_github_device_start_with_state(request, &state).await
}

#[tauri::command]
pub async fn fusion_studio_github_device_poll(
    request: crate::commands::studio_github::StudioGithubDevicePollRequest,
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<crate::commands::studio_github::StudioGithubDevicePollReport, FusionError> {
    crate::commands::studio_github::studio_github_device_poll_with_state(request, &state).await
}

#[tauri::command]
pub async fn fusion_studio_github_logout(
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<(), FusionError> {
    crate::commands::studio_github::studio_github_logout_with_state(&state)
}

#[tauri::command]
pub async fn fusion_studio_deploy_github_pages(app: AppHandle) -> Result<(), FusionError> {
    crate::commands::studio_github::deploy_site_via_github_api(|event| {
        let _ = app.emit(STUDIO_PROGRESS_EVENT, &event);
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[tokio::test]
    async fn studio_commands_end_to_end_init_keygen_inspect_pack_test_publish() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let proj = root.join("src");
        let key_path = root.join("keys/studio-demo.pem");
        fs::create_dir_all(key_path.parent().unwrap()).unwrap();

        let init = studio_init(StudioInitRequest {
            dir: proj.to_string_lossy().into_owned(),
            id: "studio-demo".into(),
            title: Some("Studio Demo".into()),
            template: InitTemplate::PortableTool,
            force: false,
        })
        .unwrap();
        assert_eq!(init.template, InitTemplate::PortableTool);
        assert!(init.recipe_path.is_file());
        let public_url = "https://example.github.io/studio-demo/";
        let mut recipe: serde_json::Value =
            serde_json::from_slice(&fs::read(&init.recipe_path).unwrap()).unwrap();
        recipe["base_url"] = json!(public_url);
        fs::write(
            &init.recipe_path,
            serde_json::to_vec_pretty(&recipe).unwrap(),
        )
        .unwrap();

        fs::create_dir_all(proj.join("payload")).unwrap();
        let exe_path = proj.join("payload/tool.exe");
        fs::write(&exe_path, b"MZ-studio-test").unwrap();

        let keygen = studio_keygen(StudioKeygenRequest {
            out: key_path.to_string_lossy().into_owned(),
        })
        .unwrap();
        assert!(!keygen.public_key.is_empty());
        assert_eq!(
            keygen.backup_guidance.ci_secret_name,
            "FUSION_SIGNING_KEY_PEM"
        );
        assert_eq!(keygen.backup_guidance.permissions, "owner-only");

        let inspection = studio_inspect(StudioInspectRequest {
            file: exe_path.to_string_lossy().into_owned(),
            archive: Some(ArchiveFormat::Raw),
            raw_path: Some("tool.exe".into()),
            critical_files: vec![StudioCriticalFileInput {
                path: "tool.exe".into(),
                role: CriticalFileRole::MainExecutable,
            }],
            auto_main_executable: false,
        })
        .unwrap();
        assert_eq!(inspection.size_bytes, 14);
        assert_eq!(inspection.critical_files.len(), 1);

        let dist = root.join("dist");
        let pack = studio_pack(StudioPackRequest {
            recipe: init.recipe_path.to_string_lossy().into_owned(),
            out: dist.to_string_lossy().into_owned(),
            signing_key: Some(key_path.to_string_lossy().into_owned()),
            fetch_external: false,
            external_cache: None,
        })
        .await
        .unwrap();
        assert_eq!(pack.artifacts.len(), 1);

        let test_report = studio_test(StudioTestRequest {
            source_dir: dist.to_string_lossy().into_owned(),
            package_id: None,
            build_profile: None,
            controls_profile: None,
            external_cache: None,
            allow_network: false,
            approve_env: Vec::new(),
            local_bases: BTreeMap::new(),
            user_files: BTreeMap::new(),
            raw_paths: BTreeMap::new(),
        })
        .await
        .unwrap();
        assert_eq!(test_report.packages_tested, 1);
        assert!(test_report.all_passed);

        let site = root.join("site");
        let publish = studio_publish(StudioPublishRequest {
            source_dir: dist.to_string_lossy().into_owned(),
            out: site.to_string_lossy().into_owned(),
            public_url: public_url.into(),
            title: None,
        })
        .unwrap();
        assert_eq!(publish.packages_published, 1);
        assert!(publish.preset_links.contains_key("studio-demo"));
        assert!(site.join("index.html").is_file());
        assert!(fs::read_dir(site.join("artifacts"))
            .unwrap()
            .next()
            .is_some());
    }

    #[tokio::test]
    async fn studio_commands_reject_empty_paths_and_unsigned_publish() {
        let key_err = studio_keygen(StudioKeygenRequest { out: "   ".into() }).unwrap_err();
        assert_eq!(key_err.code, ErrorCode::InvalidPath);

        let pack_err = studio_pack(StudioPackRequest {
            recipe: "".into(),
            out: "dist".into(),
            signing_key: None,
            fetch_external: false,
            external_cache: None,
        })
        .await
        .unwrap_err();
        assert_eq!(pack_err.code, ErrorCode::InvalidPath);

        let temp = tempfile::tempdir().unwrap();
        let err = studio_publish(StudioPublishRequest {
            source_dir: temp.path().join("missing").to_string_lossy().into_owned(),
            out: temp.path().join("site").to_string_lossy().into_owned(),
            public_url: "https://example.github.io/missing/".into(),
            title: None,
        })
        .unwrap_err();
        assert_ne!(err.code, ErrorCode::InvalidPath);
    }

    #[test]
    fn studio_inspect_folder_ranks_executables_and_skips_crack_dirs() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let game_dir = root.join("Grand Theft Auto IV");
        let lib_dir = root.join("Library");
        fs::create_dir_all(game_dir.join("Crack")).unwrap();
        fs::create_dir_all(&lib_dir).unwrap();
        fs::write(game_dir.join("GTAIV.exe"), b"MZ").unwrap();
        fs::write(game_dir.join("PlayGTAIV.exe"), b"MZ").unwrap();
        fs::write(game_dir.join("unins000.exe"), b"MZ").unwrap();
        fs::write(game_dir.join("Crack/fake.exe"), b"MZ").unwrap();

        let scan = studio_inspect_folder(
            StudioInspectFolderRequest {
                dir: game_dir.to_string_lossy().into_owned(),
            },
            &lib_dir,
        )
        .unwrap();

        assert_eq!(scan.suggested_id, "grand-theft-auto-iv");
        assert_eq!(scan.recommended_executable.as_deref(), Some("GTAIV.exe"));
        assert!(!scan
            .executables
            .iter()
            .any(|item| item.relative_path.to_ascii_lowercase().contains("crack")));
        assert!(scan.same_volume_as_library);
        assert!(scan.suggested_library_root.is_none());
        assert!(!scan.default_key_path.starts_with(&scan.default_project_dir));
    }

    #[tokio::test]
    async fn studio_quick_build_game_modpack_local_install_ready_and_ships_zero_base_bytes() {
        use crate::fusion_source::service::{NoProgress, ServiceEnvironment};
        use crate::local_sources::LocalSourceCandidate;
        use crate::storage::fusion_source::SqliteFusionStorage;
        use crate::storage::RepositoryStore;
        use std::sync::{Arc, Mutex};

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let base_dir = root.join("GTAIV");
        let mod_dir = root.join("my-mods");
        let project_dir = root.join("studio-proj");
        let key_path = root.join("keys/gta4.pem");
        fs::create_dir_all(&base_dir).unwrap();
        fs::create_dir_all(&mod_dir).unwrap();
        fs::write(base_dir.join("GTAIV.exe"), b"MZ-base-exe").unwrap();
        fs::write(base_dir.join("bigdata.bin"), b"COMMERCIAL-BASE-BYTES").unwrap();
        fs::write(mod_dir.join("mod.ini"), b"[Mod]\nenabled=1\n").unwrap();

        let report = studio_quick_build(StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::GameModpack,
            project_dir: project_dir.to_string_lossy().into_owned(),
            package_id: "gta4-clean-mod".into(),
            title: "GTA IV Clean Mod".into(),
            version: Some("1.0.0".into()),
            summary: Some("Layered modpack test".into()),
            maintainer: None,
            source_folder: base_dir.to_string_lossy().into_owned(),
            executable: "GTAIV.exe".into(),
            mod_folder: Some(mod_dir.to_string_lossy().into_owned()),
            user_file_prompt: None,
            signing_key_path: key_path.to_string_lossy().into_owned(),
            public_url: None,
            store: None,
            app_id: None,
            cover_url: None,
            run_clean_test: true,
        })
        .await
        .unwrap();

        assert!(report.key_created);
        assert!(report.local_install_ready);
        assert!(report.test_report.as_ref().is_some_and(|t| t.all_passed));
        assert!(report.publish_report.is_none());
        assert_eq!(report.source_id, "gta4-clean-mod-source");

        let index_text = fs::read_to_string(report.dist_dir.join("source-index.json")).unwrap();
        assert!(index_text.contains("https://offline.fusion.invalid/gta4-clean-mod-source/"));

        fn contains_marker(dir: &Path, marker: &[u8]) -> bool {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let p = entry.path();
                if p.is_dir() {
                    if contains_marker(&p, marker) {
                        return true;
                    }
                } else if fs::read(&p)
                    .map(|bytes| bytes.windows(marker.len()).any(|w| w == marker))
                    .unwrap_or(false)
                {
                    return true;
                }
            }
            false
        }
        assert!(
            !contains_marker(&report.dist_dir, b"COMMERCIAL-BASE-BYTES"),
            "dist/ must never contain commercial base game payload bytes"
        );

        let library = root.join("launcher-lib");
        fs::create_dir_all(&library).unwrap();
        let store = RepositoryStore::open(&root.join("launcher.sqlite")).unwrap();
        let storage = Arc::new(SqliteFusionStorage::new(Arc::new(Mutex::new(store))));
        let candidate = LocalSourceCandidate::open(
            &report.dist_dir,
            &library,
            storage,
            ServiceEnvironment {
                appdata: root.join("appdata"),
                local_appdata: root.join("localappdata"),
                display_width: 1920,
                display_height: 1080,
                refresh_rate: 60,
            },
        )
        .unwrap();
        let preview = candidate.preview().await.unwrap();
        assert_eq!(preview.source.source_id, "gta4-clean-mod-source");
        assert_eq!(preview.source.game_count, 1);
        let _ = Arc::new(NoProgress);
    }

    #[tokio::test]
    async fn studio_quick_build_portable_app_and_pc_port_end_to_end() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();

        let app_dir = root.join("app-src");
        fs::create_dir_all(&app_dir).unwrap();
        fs::write(app_dir.join("tool.exe"), b"MZ-portable-tool").unwrap();
        let portable = studio_quick_build(StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::PortableApp,
            project_dir: root.join("portable-proj").to_string_lossy().into_owned(),
            package_id: "whisper-studio".into(),
            title: "Whisper Studio".into(),
            version: None,
            summary: None,
            maintainer: None,
            source_folder: app_dir.to_string_lossy().into_owned(),
            executable: "tool.exe".into(),
            mod_folder: None,
            user_file_prompt: None,
            signing_key_path: root.join("keys/whisper.pem").to_string_lossy().into_owned(),
            public_url: Some("https://owner.github.io/whisper-studio".into()),
            store: None,
            app_id: None,
            cover_url: None,
            run_clean_test: true,
        })
        .await
        .unwrap();
        assert!(!portable.local_install_ready);
        assert!(portable.test_report.as_ref().is_some_and(|t| t.all_passed));
        assert!(portable
            .site_dir
            .as_ref()
            .is_some_and(|site| site.join("index.html").is_file()));

        let port_dir = root.join("port-src");
        fs::create_dir_all(&port_dir).unwrap();
        fs::write(port_dir.join("recomp.exe"), b"MZ-port-exe").unwrap();
        let pc_port = studio_quick_build(StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::PcPort,
            project_dir: root.join("port-proj").to_string_lossy().into_owned(),
            package_id: "classic-recomp".into(),
            title: "Classic Recomp".into(),
            version: Some("0.2.0".into()),
            summary: None,
            maintainer: None,
            source_folder: port_dir.to_string_lossy().into_owned(),
            executable: "recomp.exe".into(),
            mod_folder: None,
            user_file_prompt: Some("Pick your own game archive".into()),
            signing_key_path: root.join("keys/recomp.pem").to_string_lossy().into_owned(),
            public_url: None,
            store: None,
            app_id: None,
            cover_url: None,
            run_clean_test: true,
        })
        .await
        .unwrap();
        assert!(pc_port.local_install_ready);
        assert!(pc_port.test_report.as_ref().is_some_and(|t| t.all_passed));
    }

    fn quick_build_fixture(root: &Path) -> StudioQuickBuildRequest {
        let source = root.join("app");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("app.exe"), b"MZ").unwrap();
        StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::PortableApp,
            project_dir: root.join("project").to_string_lossy().into_owned(),
            package_id: "quick-build-guard".into(),
            title: "Quick Build Guard".into(),
            version: None,
            summary: None,
            maintainer: None,
            source_folder: source.to_string_lossy().into_owned(),
            executable: "app.exe".into(),
            mod_folder: None,
            user_file_prompt: None,
            signing_key_path: root.join("keys/new.pem").to_string_lossy().into_owned(),
            public_url: Some("https://example.invalid/guard/".into()),
            store: None,
            app_id: None,
            cover_url: None,
            run_clean_test: false,
        }
    }

    #[tokio::test]
    async fn studio_quick_build_preserves_existing_project_and_outputs() {
        let temp = tempfile::tempdir().unwrap();
        let request = quick_build_fixture(temp.path());
        let project = PathBuf::from(&request.project_dir);
        fs::create_dir_all(project.join("dist")).unwrap();
        fs::create_dir_all(project.join("site")).unwrap();
        let existing = [
            ("fusion.recipe.json", b"user recipe".as_slice()),
            ("dist/source-index.json", b"user source index".as_slice()),
            ("site/index.html", b"user site".as_slice()),
        ];
        for (path, bytes) in existing {
            fs::write(project.join(path), bytes).unwrap();
        }
        let key = PathBuf::from(&request.signing_key_path);

        let result = studio_quick_build(request).await;

        for (path, bytes) in existing {
            assert_eq!(fs::read(project.join(path)).unwrap(), bytes, "{path}");
        }
        assert!(!key.parent().unwrap().exists());
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidPath);
    }

    #[tokio::test]
    async fn studio_quick_build_rejects_even_an_empty_existing_directory() {
        let temp = tempfile::tempdir().unwrap();
        let request = quick_build_fixture(temp.path());
        let project = PathBuf::from(&request.project_dir);
        let key = PathBuf::from(&request.signing_key_path);
        fs::create_dir(&project).unwrap();

        let result = studio_quick_build(request).await;

        assert!(fs::read_dir(project).unwrap().next().is_none());
        assert!(!key.parent().unwrap().exists());
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidPath);
    }

    #[tokio::test]
    async fn studio_quick_build_rejects_project_inside_source_before_creating_parents() {
        let temp = tempfile::tempdir().unwrap();
        let mut request = quick_build_fixture(temp.path());
        #[cfg(windows)]
        let source = temp.path().join("APP");
        #[cfg(not(windows))]
        let source = PathBuf::from(&request.source_folder);
        let new_parent = source.join("new-parent");
        request.project_dir = new_parent.join("project").to_string_lossy().into_owned();
        let key = PathBuf::from(&request.signing_key_path);

        let result = studio_quick_build(request).await;

        assert!(!new_parent.exists());
        assert!(!key.parent().unwrap().exists());
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidPath);
    }

    #[tokio::test]
    async fn studio_quick_build_rejects_project_inside_custom_mod_payload() {
        let temp = tempfile::tempdir().unwrap();
        let mut request = quick_build_fixture(temp.path());
        let mods = temp.path().join("mods");
        fs::create_dir(&mods).unwrap();
        request.mode = StudioQuickBuildMode::GameModpack;
        request.mod_folder = Some(mods.to_string_lossy().into_owned());
        request.project_dir = mods.join("project").to_string_lossy().into_owned();
        let key = PathBuf::from(&request.signing_key_path);

        let result = studio_quick_build(request).await;

        assert!(fs::read_dir(mods).unwrap().next().is_none());
        assert!(!key.parent().unwrap().exists());
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidPath);
    }

    #[tokio::test]
    async fn studio_quick_build_rejects_signing_key_inside_payload() {
        let temp = tempfile::tempdir().unwrap();
        let mut request = quick_build_fixture(temp.path());
        let key = PathBuf::from(&request.source_folder).join("keys/new.pem");
        request.signing_key_path = key.to_string_lossy().into_owned();
        let project = PathBuf::from(&request.project_dir);

        let result = studio_quick_build(request).await;

        assert!(!key.parent().unwrap().exists());
        assert!(!project.exists());
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidPath);
    }

    #[tokio::test]
    async fn studio_quick_build_rejects_key_inside_project_dir() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let app_dir = root.join("app");
        let proj_dir = root.join("proj");
        fs::create_dir_all(&app_dir).unwrap();
        fs::write(app_dir.join("app.exe"), b"MZ").unwrap();

        let err = studio_quick_build(StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::PortableApp,
            project_dir: proj_dir.to_string_lossy().into_owned(),
            package_id: "bad-key-loc".into(),
            title: "Bad Key".into(),
            version: None,
            summary: None,
            maintainer: None,
            source_folder: app_dir.to_string_lossy().into_owned(),
            executable: "app.exe".into(),
            mod_folder: None,
            user_file_prompt: None,
            signing_key_path: proj_dir.join("secret.pem").to_string_lossy().into_owned(),
            public_url: None,
            store: None,
            app_id: None,
            cover_url: None,
            run_clean_test: false,
        })
        .await
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidPath);
    }

    #[tokio::test]
    async fn studio_quick_build_emits_ordered_progress_stages() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let app_dir = root.join("app");
        fs::create_dir_all(&app_dir).unwrap();
        fs::write(app_dir.join("app.exe"), b"MZ-progress-test").unwrap();

        let mut events = Vec::new();
        let report = studio_quick_build_with_progress(
            StudioQuickBuildRequest {
                mode: StudioQuickBuildMode::PortableApp,
                project_dir: root.join("proj").to_string_lossy().into_owned(),
                package_id: "progress-demo".into(),
                title: "Progress Demo".into(),
                version: None,
                summary: None,
                maintainer: None,
                source_folder: app_dir.to_string_lossy().into_owned(),
                executable: "app.exe".into(),
                mod_folder: None,
                user_file_prompt: None,
                signing_key_path: root
                    .join("keys/progress.pem")
                    .to_string_lossy()
                    .into_owned(),
                public_url: None,
                store: None,
                app_id: None,
                cover_url: None,
                run_clean_test: true,
            },
            |ev| events.push(ev),
        )
        .await
        .unwrap();

        assert_eq!(report.source_id, "progress-demo-source");
        let stages: Vec<&str> = events.iter().map(|ev| ev.stage.as_str()).collect();
        assert_eq!(
            stages,
            vec!["preparing", "keygen", "packing", "verifying", "completed"]
        );
        assert!(events.iter().all(|ev| ev.step_index >= 1
            && ev.step_index <= ev.total_steps
            && ev.total_steps == 3));
    }

    #[tokio::test]
    async fn studio_list_projects_discovers_built_and_saved_projects_sorted_newest_first() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let studio_root = root.join("FusionStudio");
        let built_proj = studio_root.join("built-app");
        let saved_only_proj = root.join("custom-recipe-proj");
        let app_dir = root.join("app-src");
        fs::create_dir_all(&app_dir).unwrap();
        fs::write(app_dir.join("app.exe"), b"MZ").unwrap();

        let report = studio_quick_build(StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::PortableApp,
            project_dir: built_proj.to_string_lossy().into_owned(),
            package_id: "built-app".into(),
            title: "Built App".into(),
            version: Some("1.2.0".into()),
            summary: None,
            maintainer: None,
            source_folder: app_dir.to_string_lossy().into_owned(),
            executable: "app.exe".into(),
            mod_folder: None,
            user_file_prompt: None,
            signing_key_path: root.join("keys/built.pem").to_string_lossy().into_owned(),
            public_url: None,
            store: None,
            app_id: None,
            cover_url: None,
            run_clean_test: false,
        })
        .await
        .unwrap();

        let _init = studio_init(StudioInitRequest {
            dir: saved_only_proj.to_string_lossy().into_owned(),
            id: "recipe-only".into(),
            title: Some("Recipe Only".into()),
            template: InitTemplate::SteamLayer,
            force: false,
        })
        .unwrap();

        let listed = studio_list_projects(
            &[saved_only_proj.clone(), report.project_dir.clone()],
            &[studio_root],
        );
        assert_eq!(listed.len(), 2);
        let built_item = listed.iter().find(|p| p.package_id == "built-app").unwrap();
        assert!(built_item.has_dist);
        assert!(built_item.local_install_ready);
        assert_eq!(built_item.version, "1.2.0");

        let recipe_item = listed
            .iter()
            .find(|p| p.package_id == "recipe-only")
            .unwrap();
        assert!(!recipe_item.has_dist);
        assert!(!recipe_item.local_install_ready);
    }

    #[test]
    fn studio_delete_project_removes_studio_dir_and_rejects_unrelated_dir() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let proj = root.join("proj");
        let unrelated = root.join("unrelated");
        let external_key = root.join("keys/keep.pem");
        fs::create_dir_all(&unrelated).unwrap();
        fs::create_dir_all(external_key.parent().unwrap()).unwrap();
        fs::write(unrelated.join("keep.txt"), b"safe").unwrap();
        fs::write(&external_key, b"keep-key").unwrap();

        studio_init(StudioInitRequest {
            dir: proj.to_string_lossy().into_owned(),
            id: "delete-demo".into(),
            title: Some("Delete Demo".into()),
            template: InitTemplate::PortableTool,
            force: false,
        })
        .unwrap();

        let err = studio_delete_project(StudioDeleteProjectRequest {
            project_dir: unrelated.to_string_lossy().into_owned(),
        })
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidPath);
        assert!(unrelated.join("keep.txt").is_file());

        studio_delete_project(StudioDeleteProjectRequest {
            project_dir: proj.to_string_lossy().into_owned(),
        })
        .unwrap();
        assert!(!proj.exists());
        assert!(external_key.is_file());
    }

    #[tokio::test]
    async fn studio_quick_build_public_modpack_strips_private_local_path_hints() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let base_dir = root.join("private-hydra-root").join("Grand Theft Auto IV");
        fs::create_dir_all(&base_dir).unwrap();
        fs::write(base_dir.join("GTAIV.exe"), b"MZ-gta4-public").unwrap();

        let report = studio_quick_build(StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::GameModpack,
            project_dir: root.join("pub-proj").to_string_lossy().into_owned(),
            package_id: "gta4-public-starter".into(),
            title: "GTA IV Starter".into(),
            version: None,
            summary: None,
            maintainer: None,
            source_folder: base_dir.to_string_lossy().into_owned(),
            executable: "GTAIV.exe".into(),
            mod_folder: None,
            user_file_prompt: None,
            signing_key_path: root.join("keys/pub.pem").to_string_lossy().into_owned(),
            public_url: Some("https://blessdevhq.github.io/fusion-gta4-source/".into()),
            store: None,
            app_id: Some("12210".into()),
            cover_url: None,
            run_clean_test: true,
        })
        .await
        .unwrap();

        assert!(!report.local_install_ready);
        assert!(report.test_report.as_ref().is_some_and(|t| t.all_passed));
        let site = report.site_dir.expect("site dir must be staged");
        assert!(site.join("index.html").is_file());
        assert!(site.join(".nojekyll").is_file());
        assert!(site.join("source-index.json").is_file());

        let published_manifest = fs::read_dir(site.join("manifests"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                name.ends_with(".json") && !name.ends_with(".artifacts.json")
            })
            .expect("hashed published manifest in site/manifests");
        let manifest_text = fs::read_to_string(published_manifest).unwrap();
        assert!(!manifest_text.contains("private-hydra-root"));
        assert!(
            manifest_text.contains("\"app_id\":\"12210\"")
                || manifest_text.contains("\"app_id\": \"12210\"")
        );
        assert!(
            manifest_text.contains("\"store\":\"steam\"")
                || manifest_text.contains("\"store\": \"steam\"")
        );
        assert!(manifest_text.contains("Grand Theft Auto IV"));
    }

    #[test]
    fn studio_inspect_folder_detects_steam_appid_from_acf() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let steamapps = root.join("SteamLibrary").join("steamapps");
        let game_sub = steamapps
            .join("common")
            .join("Grand Theft Auto IV")
            .join("GTAIV");
        let non_steam = root.join("HydraGames").join("SomeGame");
        let lib_dir = root.join("Library");
        fs::create_dir_all(&game_sub).unwrap();
        fs::create_dir_all(&non_steam).unwrap();
        fs::create_dir_all(&lib_dir).unwrap();
        fs::write(game_sub.join("GTAIV.exe"), b"MZ").unwrap();
        fs::write(non_steam.join("game.exe"), b"MZ").unwrap();
        fs::write(
            steamapps.join("appmanifest_12210.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"12210\"\n\t\"installdir\"\t\t\"Grand Theft Auto IV\"\n}\n",
        )
        .unwrap();

        let steam_scan = studio_inspect_folder(
            StudioInspectFolderRequest {
                dir: game_sub.to_string_lossy().into_owned(),
            },
            &lib_dir,
        )
        .unwrap();
        assert_eq!(steam_scan.detected_steam_app_id.as_deref(), Some("12210"));

        let non_steam_scan = studio_inspect_folder(
            StudioInspectFolderRequest {
                dir: non_steam.to_string_lossy().into_owned(),
            },
            &lib_dir,
        )
        .unwrap();
        assert!(non_steam_scan.detected_steam_app_id.is_none());
    }

    #[tokio::test]
    async fn studio_publish_project_requires_the_signed_local_identity() {
        let temp = tempfile::tempdir().unwrap();
        let mut quick = quick_build_fixture(temp.path());
        quick.public_url = None;
        let original_key = PathBuf::from(&quick.signing_key_path);
        let project = PathBuf::from(&quick.project_dir);
        let local = studio_quick_build(quick).await.unwrap();
        let index = project.join("dist/source-index.json");
        let original = fs::read(&index).unwrap();
        let recipe = project.join("fusion.recipe.json");
        let recipe_before = fs::read(&recipe).unwrap();
        let publish = |key: &Path| StudioPublishProjectRequest {
            project_dir: project.to_string_lossy().into_owned(),
            public_url: "https://example.org/project/".into(),
            signing_key_path: key.to_string_lossy().into_owned(),
            store: None,
            app_id: None,
            run_clean_test: false,
        };

        let missing = temp.path().join("missing/new.pem");
        let other = temp.path().join("keys/other.pem");
        signatures::keygen(&other).unwrap();
        let wrong = studio_publish_project(publish(&other)).await;
        let absent = studio_publish_project(publish(&missing)).await;
        for error in [wrong.unwrap_err(), absent.unwrap_err()] {
            assert_eq!(error.code, ErrorCode::InvalidSourceSignature);
        }
        assert!(!missing.parent().unwrap().exists());
        for path in ["fusion.publish.recipe.json", "dist-public", "site"] {
            assert!(!project.join(path).exists(), "unexpected output: {path}");
        }
        assert_eq!(fs::read(&recipe).unwrap(), recipe_before);

        let mut modified: serde_json::Value = serde_json::from_slice(&original).unwrap();
        modified["source_info"]["name"] = json!("Changed without resigning");
        fs::write(&index, serde_json::to_vec(&modified).unwrap()).unwrap();
        assert_eq!(
            studio_publish_project(publish(&original_key))
                .await
                .unwrap_err()
                .code,
            ErrorCode::InvalidSourceSignature
        );
        fs::write(&index, &original).unwrap();

        let copied = temp.path().join("keys/restored.pem");
        fs::copy(&original_key, &copied).unwrap();
        let report = studio_publish_project(publish(&copied)).await.unwrap();
        assert!(!report.key_created);
        let site = fs::read_to_string(report.site_dir.join("source-index.json")).unwrap();
        let wire = signatures::parse_wire_index(&site).unwrap();
        assert!(signatures::verify_wire_index(&wire, None, None).unwrap());
        assert_eq!(signatures::source_id(&wire).unwrap(), local.source_id);
        assert_eq!(wire["source_info"]["public_key"], json!(local.public_key));
        assert_eq!(fs::read(&index).unwrap(), original);
    }

    #[tokio::test]
    async fn studio_publish_project_checks_external_payload_before_generating_a_key() {
        let temp = tempfile::tempdir().unwrap();
        let quick = quick_build_fixture(temp.path());
        let project = PathBuf::from(&quick.project_dir);
        let app = PathBuf::from(&quick.source_folder);
        studio_quick_build(quick).await.unwrap();
        // Simulate an imported, as-yet unsigned project with the same recipe.
        fs_safety::safe_remove_tree(&project.join("dist")).unwrap();
        #[cfg(windows)]
        let app = app.with_file_name("APP");
        let key = app.join("fresh/new.pem");
        let result = studio_publish_project(StudioPublishProjectRequest {
            project_dir: project.to_string_lossy().into_owned(),
            public_url: "https://example.org/project/".into(),
            signing_key_path: key.to_string_lossy().into_owned(),
            store: None,
            app_id: None,
            run_clean_test: false,
        })
        .await;
        assert!(
            !key.parent().unwrap().exists(),
            "created a key inside the payload"
        );
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidPath);
        assert!(!project.join("fusion.publish.recipe.json").exists());
    }

    #[tokio::test]
    async fn studio_publish_project_reuses_existing_local_project_without_breaking_local_dist() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let base_dir = root.join("private-local-games").join("Grand Theft Auto IV");
        let project_dir = root.join("studio").join("gta4");
        let key_path = root.join("keys").join("gta4.pem");
        fs::create_dir_all(&base_dir).unwrap();
        fs::write(base_dir.join("GTAIV.exe"), b"MZ-gta4-reuse").unwrap();

        let local_build = studio_quick_build(StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::GameModpack,
            project_dir: project_dir.to_string_lossy().into_owned(),
            package_id: "gta4-starter".into(),
            title: "Grand Theft Auto IV".into(),
            version: Some("1.0.0".into()),
            summary: None,
            maintainer: None,
            source_folder: base_dir.to_string_lossy().into_owned(),
            executable: "GTAIV.exe".into(),
            mod_folder: None,
            user_file_prompt: None,
            signing_key_path: key_path.to_string_lossy().into_owned(),
            public_url: None,
            store: None,
            app_id: None,
            cover_url: None,
            run_clean_test: true,
        })
        .await
        .unwrap();
        assert!(local_build.local_install_ready);

        let report = studio_publish_project(StudioPublishProjectRequest {
            project_dir: project_dir.to_string_lossy().into_owned(),
            public_url: "https://blessdevhq.github.io/fusion-gta4-source".into(),
            signing_key_path: key_path.to_string_lossy().into_owned(),
            store: None,
            app_id: Some("12210".into()),
            run_clean_test: true,
        })
        .await
        .unwrap();

        assert!(!report.key_created);
        assert!(report.test_report.as_ref().is_some_and(|t| t.all_passed));
        assert!(report.site_dir.join("index.html").is_file());
        assert!(report.site_dir.join(".nojekyll").is_file());
        assert!(report.site_dir.join("source-index.json").is_file());

        // Original offline dist/ stays untouched so local Library install keeps working.
        let local_index = fs::read_to_string(project_dir.join("dist/source-index.json")).unwrap();
        assert!(local_index.contains("https://offline.fusion.invalid/"));

        let published_manifest = fs::read_dir(report.site_dir.join("manifests"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .find(|path| {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                name.ends_with(".json") && !name.ends_with(".artifacts.json")
            })
            .expect("published manifest in site/manifests");
        let manifest_text = fs::read_to_string(published_manifest).unwrap();
        assert!(!manifest_text.contains("private-local-games"));
        assert!(
            manifest_text.contains("\"store\":\"steam\"")
                || manifest_text.contains("\"store\": \"steam\"")
        );
        assert!(
            manifest_text.contains("\"app_id\":\"12210\"")
                || manifest_text.contains("\"app_id\": \"12210\"")
        );
    }

    #[test]
    fn validate_github_deploy_inputs_rejects_pem_and_invalid_repo_and_accepts_clean_site() {
        let temp = tempfile::tempdir().unwrap();
        let site = temp.path().join("site");
        fs::create_dir_all(&site).unwrap();
        fs::write(site.join("index.html"), b"<html></html>").unwrap();
        fs::write(
            site.join("source-index.json"),
            b"{\"source_info\":{\"id\":\"demo\"}}",
        )
        .unwrap();

        assert!(validate_github_deploy_inputs(&site, "blessdevhq", "fusion-gta4-source").is_ok());

        let bad_repo = validate_github_deploy_inputs(&site, "blessdevhq", "../escape").unwrap_err();
        assert_eq!(bad_repo.code, ErrorCode::InvalidManifest);

        let bad_owner = validate_github_deploy_inputs(&site, "bad owner", "repo").unwrap_err();
        assert_eq!(bad_owner.code, ErrorCode::InvalidManifest);

        let offline_site = temp.path().join("offline-site");
        fs::create_dir_all(&offline_site).unwrap();
        fs::write(offline_site.join("index.html"), b"<html></html>").unwrap();
        fs::write(
            offline_site.join("source-index.json"),
            b"{\"manifest_url\":\"https://offline.fusion.invalid/demo/\"}",
        )
        .unwrap();
        let offline_err =
            validate_github_deploy_inputs(&offline_site, "blessdevhq", "fusion-gta4-source")
                .unwrap_err();
        assert_eq!(offline_err.code, ErrorCode::InvalidManifest);

        fs::write(site.join("secret.pem"), b"PRIVATE KEY").unwrap();
        let pem_err =
            validate_github_deploy_inputs(&site, "blessdevhq", "fusion-gta4-source").unwrap_err();
        assert_eq!(pem_err.code, ErrorCode::InvalidPath);
    }

    #[tokio::test]
    async fn studio_publish_project_reads_updated_recipe_identity_and_skips_external_mirror_files()
    {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let base_dir = root.join("base-game");
        let project_dir = root.join("studio").join("gta4");
        let key_path = root.join("keys").join("gta4.pem");
        let ext_zip = project_dir.join(".fusion-cache").join("external-mod.zip");
        fs::create_dir_all(&base_dir).unwrap();
        fs::write(base_dir.join("GTAIV.exe"), b"MZ-gta4-base").unwrap();

        studio_quick_build(StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::GameModpack,
            project_dir: project_dir.to_string_lossy().into_owned(),
            package_id: "grand-theft-auto-iv".into(),
            title: "Grand Theft Auto IV".into(),
            version: Some("1.0.0".into()),
            summary: None,
            maintainer: None,
            source_folder: base_dir.to_string_lossy().into_owned(),
            executable: "GTAIV.exe".into(),
            mod_folder: None,
            user_file_prompt: None,
            signing_key_path: key_path.to_string_lossy().into_owned(),
            public_url: None,
            store: None,
            app_id: None,
            cover_url: None,
            run_clean_test: false,
        })
        .await
        .unwrap();

        // Seed the cache only after Quick Build creates the new project.
        fs::create_dir_all(ext_zip.parent().unwrap()).unwrap();
        let zf = fs::File::create(&ext_zip).unwrap();
        let mut zw = zip::ZipWriter::new(zf);
        zw.start_file("dinput8.dll", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zw, b"MZ-fusionfix").unwrap();
        zw.finish().unwrap();

        // Update fusion.recipe.json to v1.1.0 with an external HTTPS mirror layer while dist/ is still v1.0.0.
        let updated_recipe = json!({
            "base_url": "https://offline.fusion.invalid/grand-theft-auto-iv-source/",
            "source_info": {
                "id": "grand-theft-auto-iv-source",
                "name": "Grand Theft Auto IV Remastered Source"
            },
            "packages": [
                {
                    "id": "grand-theft-auto-iv",
                    "title": "Grand Theft Auto IV — Remastered",
                    "version": "1.1.0",
                    "platform": "pc",
                    "launch": {
                        "id": "default",
                        "executable": "GTAIV.exe",
                        "args": [],
                        "role": "primary"
                    },
                    "layers": [
                        {
                            "id": "base-game",
                            "kind": "base",
                            "local_locator": {
                                "store": "manual",
                                "reference_dir": base_dir,
                                "key_files": [{ "path": "GTAIV.exe", "role": "main_executable" }]
                            }
                        },
                        {
                            "id": "fusionfix",
                            "kind": "mod",
                            "depends_on": ["base-game"],
                            "local_path": "./.fusion-cache/external-mod.zip",
                            "archive": "zip",
                            "mount_path": "",
                            "mirrors": ["https://github.com/example/fusionfix/releases/download/v5.1.2/GTAIV.EFLC.FusionFix.zip"],
                            "critical_files": [{ "path": "dinput8.dll", "role": "injector_dll" }]
                        },
                        {
                            "id": "mod-layer",
                            "kind": "mod",
                            "depends_on": ["fusionfix"],
                            "local_path": "./layers/fusion-starter",
                            "archive": "zip",
                            "mount_path": ""
                        }
                    ]
                }
            ]
        });
        fs::write(
            project_dir.join("fusion.recipe.json"),
            serde_json::to_vec_pretty(&updated_recipe).unwrap(),
        )
        .unwrap();

        let listed = studio_list_projects(std::slice::from_ref(&project_dir), &[]);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].version, "1.1.0");
        assert_eq!(listed[0].title, "Grand Theft Auto IV — Remastered");

        let report = studio_publish_project(StudioPublishProjectRequest {
            project_dir: project_dir.to_string_lossy().into_owned(),
            public_url: "https://blessdevhq.github.io/fusion-grand-theft-auto-iv".into(),
            signing_key_path: key_path.to_string_lossy().into_owned(),
            store: None,
            app_id: Some("12210".into()),
            run_clean_test: true,
        })
        .await
        .unwrap();

        assert!(report.test_report.as_ref().is_some_and(|t| t.all_passed));
        let site_artifacts: Vec<_> = fs::read_dir(report.site_dir.join("artifacts"))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        // Only the source-hosted mod-layer ZIP should be copied into site/artifacts/, never external-mod.zip.
        assert_eq!(site_artifacts.len(), 1);
        let site_index = fs::read_to_string(report.site_dir.join("source-index.json")).unwrap();
        assert!(site_index.contains("\"1.1.0\""));

        // Persisted fusion.recipe.json should retain original base_url & reference_dir while saving store + app_id.
        let persisted_recipe: serde_json::Value =
            serde_json::from_slice(&fs::read(project_dir.join("fusion.recipe.json")).unwrap())
                .unwrap();
        assert_eq!(
            persisted_recipe
                .pointer("/base_url")
                .and_then(|v| v.as_str()),
            Some("https://offline.fusion.invalid/grand-theft-auto-iv-source/")
        );
        assert_eq!(
            persisted_recipe
                .pointer("/packages/0/layers/0/local_locator/store")
                .and_then(|v| v.as_str()),
            Some("steam")
        );
        assert_eq!(
            persisted_recipe
                .pointer("/packages/0/layers/0/local_locator/app_id")
                .and_then(|v| v.as_str()),
            Some("12210")
        );
        assert!(persisted_recipe
            .pointer("/packages/0/layers/0/local_locator/reference_dir")
            .and_then(|v| v.as_str())
            .is_some());
    }

    #[test]
    fn detect_steam_app_id_reads_nested_steam_appid_txt() {
        let temp = tempfile::tempdir().unwrap();
        let game_root = temp.path().join("HydraGames").join("GTA IV");
        let sub = game_root.join("GTAIV");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("steam_appid.txt"), "12210\n").unwrap();

        assert_eq!(detect_steam_app_id(&game_root).as_deref(), Some("12210"));

        fs::write(sub.join("steam_appid.txt"), "not-digits\n").unwrap();
        assert!(detect_steam_app_id(&game_root).is_none());
    }

    #[tokio::test]
    async fn studio_publish_project_preserves_secondary_package_locator_in_multi_package_recipe() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let base_dir_0 = root.join("base-ce");
        let base_dir_1 = root.join("base-1070");
        let project_dir = root.join("studio").join("gta4-multi");
        let key_path = root.join("keys").join("gta4.pem");
        let mod0_dir = project_dir.join("layers").join("mod0");
        let mod1_dir = project_dir.join("layers").join("mod1");
        fs::create_dir_all(&base_dir_0).unwrap();
        fs::create_dir_all(&base_dir_1).unwrap();
        fs::create_dir_all(&mod0_dir).unwrap();
        fs::create_dir_all(&mod1_dir).unwrap();
        fs::write(base_dir_0.join("GTAIV.exe"), b"MZ-ce").unwrap();
        fs::write(base_dir_1.join("GTAIV.exe"), b"MZ-1070").unwrap();
        fs::write(mod0_dir.join("readme0.txt"), b"remastered").unwrap();
        fs::write(mod1_dir.join("readme1.txt"), b"coop").unwrap();

        let recipe = json!({
            "base_url": "https://offline.fusion.invalid/gta4-multi/",
            "source_info": {
                "id": "gta4-multi-source",
                "name": "GTA IV Multi Source"
            },
            "packages": [
                {
                    "id": "gta4-remastered",
                    "title": "GTA IV Remastered",
                    "version": "1.1.2",
                    "platform": "pc",
                    "launch": { "id": "default", "executable": "GTAIV.exe", "args": [], "role": "primary" },
                    "layers": [
                        {
                            "id": "base-game",
                            "kind": "base",
                            "local_locator": {
                                "store": "steam",
                                "app_id": "12210",
                                "reference_dir": base_dir_0,
                                "path_hints": [base_dir_0],
                                "key_files": [{ "path": "GTAIV.exe", "role": "main_executable" }]
                            }
                        },
                        {
                            "id": "mod0",
                            "kind": "mod",
                            "depends_on": ["base-game"],
                            "local_path": "./layers/mod0",
                            "archive": "zip",
                            "mount_path": ""
                        }
                    ]
                },
                {
                    "id": "gta4-coop",
                    "title": "GTA IV Co-op",
                    "version": "1.0.0",
                    "platform": "pc",
                    "launch": { "id": "default", "executable": "GTAIV.exe", "args": [], "role": "primary" },
                    "layers": [
                        {
                            "id": "base-game-1070",
                            "kind": "base",
                            "local_locator": {
                                "store": "manual",
                                "reference_dir": base_dir_1,
                                "path_hints": [base_dir_1],
                                "key_files": [{ "path": "GTAIV.exe", "role": "main_executable" }]
                            }
                        },
                        {
                            "id": "mod1",
                            "kind": "mod",
                            "depends_on": ["base-game-1070"],
                            "local_path": "./layers/mod1",
                            "archive": "zip",
                            "mount_path": ""
                        }
                    ]
                }
            ]
        });
        fs::write(
            project_dir.join("fusion.recipe.json"),
            serde_json::to_vec_pretty(&recipe).unwrap(),
        )
        .unwrap();

        let report = studio_publish_project(StudioPublishProjectRequest {
            project_dir: project_dir.to_string_lossy().into_owned(),
            public_url: "https://example.invalid/gta4-multi".into(),
            signing_key_path: key_path.to_string_lossy().into_owned(),
            store: Some(LocalStore::Steam),
            app_id: Some("12210".into()),
            run_clean_test: true,
        })
        .await
        .unwrap();

        assert_eq!(report.publish_report.packages_published, 2);
        assert!(report.test_report.as_ref().is_some_and(|t| t.all_passed));

        let persisted_recipe: serde_json::Value =
            serde_json::from_slice(&fs::read(project_dir.join("fusion.recipe.json")).unwrap())
                .unwrap();
        assert_eq!(
            persisted_recipe
                .pointer("/packages/0/layers/0/local_locator/store")
                .and_then(|v| v.as_str()),
            Some("steam")
        );
        assert_eq!(
            persisted_recipe
                .pointer("/packages/0/layers/0/local_locator/app_id")
                .and_then(|v| v.as_str()),
            Some("12210")
        );
        assert_eq!(
            persisted_recipe
                .pointer("/packages/1/layers/0/local_locator/store")
                .and_then(|v| v.as_str()),
            Some("manual")
        );
        assert!(persisted_recipe
            .pointer("/packages/1/layers/0/local_locator/app_id")
            .is_none());

        let site_index: serde_json::Value =
            serde_json::from_slice(&fs::read(report.site_dir.join("source-index.json")).unwrap())
                .unwrap();
        let pkg_list = site_index
            .get("packages")
            .or_else(|| site_index.get("games"))
            .and_then(|v| v.as_array())
            .unwrap();
        let coop_entry = pkg_list
            .iter()
            .find(|entry| entry["id"].as_str() == Some("gta4-coop"))
            .unwrap();
        let manifest_url = coop_entry["manifest_url"].as_str().unwrap();
        let manifest_rel = manifest_url
            .strip_prefix("https://example.invalid/gta4-multi/")
            .unwrap_or(manifest_url);
        let coop_manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(report.site_dir.join(manifest_rel)).unwrap()).unwrap();
        let coop_locator = &coop_manifest["layers"][0]["source"]["locator"];
        assert_eq!(coop_locator["store"].as_str(), Some("manual"));
        assert!(coop_locator.get("app_id").is_none_or(|v| v.is_null()));
        assert_eq!(coop_locator["path_hints"], json!(["base-1070"]));
        assert!(coop_locator
            .get("reference_dir")
            .is_none_or(|v| v.is_null()));

        let listed = studio_list_projects(std::slice::from_ref(&project_dir), &[]);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].package_count, 2);
        assert_eq!(
            listed[0].package_titles,
            vec!["GTA IV Remastered".to_owned(), "GTA IV Co-op".to_owned()]
        );
    }
}
