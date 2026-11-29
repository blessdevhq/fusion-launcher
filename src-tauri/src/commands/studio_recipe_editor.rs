//! Typed Studio commands to inspect, edit, and validate fusion.recipe.json projects
//! including pinned external HTTPS (.zip) layers with zero manual JSON editing.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter};

use crate::commands::fusion_studio::{
    blocking, required_path, sanitize_package_slug, StudioProgressEvent, STUDIO_PROGRESS_EVENT,
};
use crate::fusion_source::adapters::{
    https_url, ArtifactTransport, Cancellation, SecureHttpsTransport, TransferLimits,
};
use crate::fusion_source::cas::hash_file;
use crate::fusion_source::errors::{ErrorCode, FusionError};
use crate::fusion_source::fs_safety;
use crate::fusion_source::packer::{PackerCriticalFile, PackerRecipe};
use crate::fusion_source::schema::{CriticalFileRole, DigestAlgorithm};

const MAX_WALK_DEPTH: usize = 16;
const MAX_RECIPE_ZIP_ENTRIES: usize = 65_536;
const MAX_RECIPE_ARCHIVE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioLoadProjectRecipeRequest {
    pub project_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioEditableLayer {
    pub id: String,
    pub title: String,
    pub description: String,
    pub kind: String,
    pub origin_kind: String,
    pub locked: bool,
    pub local_path: Option<String>,
    pub mirror_url: Option<String>,
    pub mount_path: String,
    pub optional: bool,
    pub default_enabled: bool,
    pub depends_on: Vec<String>,
    pub critical_files: Vec<PackerCriticalFile>,
    pub writable_copy_paths: Vec<String>,
    pub cached_bytes: Option<u64>,
    pub cached_present: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioProjectRecipeState {
    pub project_dir: PathBuf,
    pub recipe_path: PathBuf,
    pub source_id: String,
    pub source_name: String,
    pub maintainer: String,
    pub package_id: String,
    pub title: String,
    pub version: String,
    pub summary: String,
    pub homepage_url: String,
    pub tags: Vec<String>,
    pub cover_url: String,
    pub has_local_locator: bool,
    pub local_store: Option<String>,
    pub steam_app_id: String,
    pub launch_executable: String,
    pub default_mod_mount_path: String,
    pub layers: Vec<StudioEditableLayer>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioInspectLayerSourceRequest {
    pub project_dir: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub local_path: Option<String>,
    #[serde(default)]
    pub suggested_mount_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioLayerSourceInspection {
    pub origin_kind: String,
    pub suggested_id: String,
    pub suggested_title: String,
    pub local_path: String,
    pub mirror_url: Option<String>,
    pub suggested_mount_path: String,
    pub size_bytes: u64,
    pub blake3: Option<String>,
    pub file_count: usize,
    pub top_level_entries: Vec<String>,
    pub critical_files: Vec<PackerCriticalFile>,
    pub writable_copy_paths: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioSaveLayerInput {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub kind: String,
    #[serde(default)]
    pub local_path: Option<String>,
    #[serde(default)]
    pub mirror_url: Option<String>,
    #[serde(default)]
    pub mount_path: String,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub default_enabled: bool,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub critical_files: Vec<PackerCriticalFile>,
    #[serde(default)]
    pub writable_copy_paths: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StudioSaveProjectRecipeRequest {
    pub project_dir: String,
    #[serde(default)]
    pub source_name: String,
    #[serde(default)]
    pub maintainer: String,
    pub title: String,
    pub version: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub homepage_url: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub steam_app_id: Option<String>,
    pub layers: Vec<StudioSaveLayerInput>,
}

fn normalize_rel_slashes(raw: &str) -> String {
    raw.trim().replace('\\', "/").trim_matches('/').to_owned()
}

fn trim_non_empty(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn default_mount_from_executable(executable: &str) -> String {
    let normalized = normalize_rel_slashes(executable);
    match normalized.rsplit_once('/') {
        Some((parent, _)) if !parent.is_empty() => parent.to_owned(),
        _ => String::new(),
    }
}

fn is_valid_layer_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_'))
}

fn guard_project_dir(raw_dir: &str) -> Result<PathBuf, FusionError> {
    let dir = required_path(raw_dir, "Project folder")?;
    let abs = std::path::absolute(&dir)
        .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
    if !abs.is_dir() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            format!("Project folder does not exist: {}", abs.display()),
        ));
    }
    let _guard = fs_safety::guard(&abs)?;
    Ok(abs)
}

fn read_recipe_json(project_dir: &Path) -> Result<(PathBuf, Value), FusionError> {
    let recipe_path = project_dir.join("fusion.recipe.json");
    if !recipe_path.is_file() {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            format!("fusion.recipe.json not found in {}", project_dir.display()),
        ));
    }
    let meta = fs::symlink_metadata(&recipe_path)
        .map_err(|error| fs_safety::io_error("Inspect fusion.recipe.json", &recipe_path, error))?;
    fs_safety::check_metadata(&meta, &recipe_path)?;
    let bytes = fs::read(&recipe_path)
        .map_err(|error| fs_safety::io_error("Read fusion.recipe.json", &recipe_path, error))?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|error| {
        FusionError::new(
            ErrorCode::InvalidJson,
            format!("Invalid recipe JSON: {error}"),
        )
    })?;
    Ok((recipe_path, value))
}

fn resolve_local_reference(project_dir: &Path, raw: &str) -> PathBuf {
    let candidate = PathBuf::from(raw);
    if candidate.is_absolute() {
        candidate
    } else {
        project_dir.join(candidate)
    }
}

fn compute_dir_bytes(
    root: &Path,
    depth: usize,
    total: &mut u64,
    entries: &mut usize,
) -> Result<(), FusionError> {
    if depth > MAX_WALK_DEPTH {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "Layer folder depth exceeds safety limit.",
        ));
    }
    let read_dir = fs::read_dir(root)
        .map_err(|error| fs_safety::io_error("Read layer directory", root, error))?;
    for entry in read_dir {
        let entry = entry.map_err(|error| fs_safety::io_error("Read layer entry", root, error))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|error| fs_safety::io_error("Inspect layer entry", &path, error))?;
        fs_safety::check_metadata(&meta, &path)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if meta.is_dir() {
            if name == ".git" {
                continue;
            }
            compute_dir_bytes(&path, depth + 1, total, entries)?;
        } else if meta.is_file() {
            *entries += 1;
            if *entries > MAX_RECIPE_ZIP_ENTRIES {
                return Err(FusionError::new(
                    ErrorCode::ArchiveInvalid,
                    "Layer folder file count exceeds safety limit.",
                ));
            }
            *total = total.saturating_add(meta.len());
        }
    }
    Ok(())
}

fn inspect_cached_target(project_dir: &Path, local_path: Option<&str>) -> (bool, Option<u64>) {
    let Some(raw) = local_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return (false, None);
    };
    let resolved = resolve_local_reference(project_dir, raw);
    let Ok(meta) = fs::symlink_metadata(&resolved) else {
        return (false, None);
    };
    if fs_safety::check_metadata(&meta, &resolved).is_err() {
        return (false, None);
    }
    if meta.is_file() {
        (true, Some(meta.len()))
    } else if meta.is_dir() {
        let mut total = 0u64;
        let mut count = 0usize;
        if compute_dir_bytes(&resolved, 0, &mut total, &mut count).is_ok() {
            (true, Some(total))
        } else {
            (true, None)
        }
    } else {
        (false, None)
    }
}

fn parse_critical_files_value(value: Option<&Value>) -> Vec<PackerCriticalFile> {
    let Some(arr) = value.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| serde_json::from_value::<PackerCriticalFile>(item.clone()).ok())
        .collect()
}

fn parse_string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(str::trim).filter(|s| !s.is_empty()))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub fn studio_load_project_recipe(
    request: StudioLoadProjectRecipeRequest,
) -> Result<StudioProjectRecipeState, FusionError> {
    let project_dir = guard_project_dir(&request.project_dir)?;
    let (recipe_path, value) = read_recipe_json(&project_dir)?;
    project_recipe_state(project_dir, recipe_path, &value)
}

fn project_recipe_state(
    project_dir: PathBuf,
    recipe_path: PathBuf,
    value: &Value,
) -> Result<StudioProjectRecipeState, FusionError> {
    let source_info = value
        .get("source_info")
        .and_then(|v| v.as_object())
        .ok_or_else(|| {
            FusionError::new(ErrorCode::InvalidManifest, "Recipe missing source_info.")
        })?;
    let source_id = source_info
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    let source_name = source_info
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(&source_id)
        .to_owned();
    let maintainer = source_info
        .get("maintainer")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();

    let pkg = value
        .get("packages")
        .or_else(|| value.get("games"))
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .ok_or_else(|| {
            FusionError::new(
                ErrorCode::InvalidManifest,
                "Recipe must contain at least one package entry.",
            )
        })?;

    let package_id = pkg
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| FusionError::new(ErrorCode::InvalidManifest, "Package missing id."))?
        .to_owned();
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

    let metadata = pkg.get("metadata");
    let summary = metadata
        .and_then(|m| m.get("summary"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    let homepage_url = metadata
        .and_then(|m| m.get("homepage_url"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    let tags = parse_string_array(metadata.and_then(|m| m.get("tags")));
    let cover_url = pkg
        .get("cover_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();

    let mut has_local_locator = false;
    let mut local_store: Option<String> = None;
    let mut steam_app_id = String::new();

    let launch_executable = pkg
        .get("launch")
        .and_then(|l| l.get("executable"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            pkg.get("runtime")
                .and_then(|r| r.get("executable"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or_default()
        .to_owned();
    let default_mod_mount_path = default_mount_from_executable(&launch_executable);

    let mut layers = Vec::new();
    if let Some(raw_layers) = pkg.get("layers").and_then(|v| v.as_array()) {
        for layer in raw_layers {
            let id = layer
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("layer")
                .to_owned();
            let kind = layer
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("mod")
                .to_owned();
            let title = layer
                .get("title")
                .or_else(|| layer.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or(&id)
                .to_owned();
            let description = layer
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned();
            let has_locator = layer.get("local_locator").is_some_and(|v| !v.is_null());
            if let Some(locator) = layer.get("local_locator").and_then(|v| v.as_object()) {
                has_local_locator = true;
                if local_store.is_none() {
                    local_store = locator
                        .get("store")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .map(str::to_owned);
                }
                if steam_app_id.is_empty() {
                    if let Some(app_id_val) = locator
                        .get("app_id")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                    {
                        steam_app_id = app_id_val.to_owned();
                    }
                }
            }
            let has_user_provided = layer.get("user_provided").is_some_and(|v| !v.is_null());
            let locked = has_locator || has_user_provided || kind == "base";

            let local_path = layer
                .get("local_path")
                .or_else(|| layer.get("path"))
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            let mirror_url = layer
                .get("mirrors")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            let mount_path = layer
                .get("mount_path")
                .and_then(|v| v.as_str())
                .map(normalize_rel_slashes)
                .unwrap_or_default();
            let optional = layer
                .get("optional")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let default_enabled = layer
                .get("default_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let depends_on = parse_string_array(layer.get("depends_on"));
            let critical_files = parse_critical_files_value(layer.get("critical_files"));
            let writable_copy_paths = parse_string_array(layer.get("writable_copy_paths"));

            let (cached_present, cached_bytes) = if locked {
                (true, None)
            } else {
                inspect_cached_target(&project_dir, local_path.as_deref())
            };

            let origin_kind = if has_locator {
                "local_locator".to_owned()
            } else if has_user_provided {
                "user_provided".to_owned()
            } else if mirror_url.is_some() {
                "external_https".to_owned()
            } else if local_path
                .as_deref()
                .is_some_and(|raw| resolve_local_reference(&project_dir, raw).is_dir())
            {
                "local_folder".to_owned()
            } else {
                "local_archive".to_owned()
            };

            layers.push(StudioEditableLayer {
                id,
                title,
                description,
                kind,
                origin_kind,
                locked,
                local_path,
                mirror_url,
                mount_path,
                optional,
                default_enabled,
                depends_on,
                critical_files,
                writable_copy_paths,
                cached_bytes,
                cached_present,
            });
        }
    }

    Ok(StudioProjectRecipeState {
        project_dir,
        recipe_path,
        source_id,
        source_name,
        maintainer,
        package_id,
        title,
        version,
        summary,
        homepage_url,
        tags,
        cover_url,
        has_local_locator,
        local_store,
        steam_app_id,
        launch_executable,
        default_mod_mount_path,
        layers,
    })
}

fn sanitize_archive_filename(raw: &str) -> Result<String, FusionError> {
    let trimmed = raw.trim();
    let mut safe = String::new();
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            safe.push(ch);
        } else {
            safe.push('-');
        }
    }
    let clean = safe.trim_matches(['.', '-']).to_owned();
    if clean.is_empty() || !clean.to_ascii_lowercase().ends_with(".zip") {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Please provide a direct HTTPS link ending in .zip (for example a GitHub Releases .zip asset).",
        ));
    }
    Ok(clean)
}

fn derive_title_from_stem(raw_stem: &str) -> String {
    let cleaned = raw_stem
        .trim_end_matches(".zip")
        .trim_end_matches(".ZIP")
        .replace(['_', '-'], " ");
    let compact: Vec<&str> = cleaned.split_whitespace().collect();
    if compact.is_empty() {
        "Mod Layer".to_owned()
    } else {
        compact.join(" ")
    }
}

struct EntryClassification {
    suggested_mount_path: String,
    top_level_entries: Vec<String>,
    critical_files: Vec<PackerCriticalFile>,
    writable_copy_paths: Vec<String>,
    warnings: Vec<String>,
}

fn classify_file_entries(
    relative_entries: &[String],
    suggested_mount_raw: Option<&str>,
) -> Result<EntryClassification, FusionError> {
    if relative_entries.is_empty() {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Selected archive or folder contains no files.",
        ));
    }

    let mut top_set = BTreeSet::new();
    let mut critical_files = Vec::new();
    let mut writable_copy_paths = Vec::new();
    let mut warnings = Vec::new();
    let mut has_ivsdk_dep = false;

    const INJECTOR_BASENAMES: &[&str] = &[
        "dinput8.dll",
        "version.dll",
        "winmm.dll",
        "dsound.dll",
        "xlive.dll",
        "dxgi.dll",
    ];
    const KNOWN_SUBFOLDERS: &[&str] = &[
        "plugins", "update", "scripts", "common", "pc", "data", "mods", "bin", "x64", "x86", "asi",
        "textures", "shaders",
    ];

    for rel in relative_entries {
        if let Some((top, _)) = rel.split_once('/') {
            top_set.insert(top.to_owned());
        } else {
            top_set.insert(rel.clone());
        }
        let lower = rel.to_ascii_lowercase();
        let basename = lower.rsplit('/').next().unwrap_or(&lower);
        if basename.contains("ivsdkdotnet") || lower.ends_with(".ivsdk.dll") {
            has_ivsdk_dep = true;
        }
        if lower.ends_with(".exe") {
            critical_files.push(PackerCriticalFile {
                path: rel.clone(),
                role: CriticalFileRole::MainExecutable,
            });
        } else if lower.ends_with(".asi") || INJECTOR_BASENAMES.contains(&basename) {
            critical_files.push(PackerCriticalFile {
                path: rel.clone(),
                role: CriticalFileRole::InjectorDll,
            });
        } else if lower.ends_with(".dll") {
            critical_files.push(PackerCriticalFile {
                path: rel.clone(),
                role: CriticalFileRole::CoreLibrary,
            });
        } else if lower.ends_with(".ini")
            || lower.ends_with(".cfg")
            || lower.ends_with(".toml")
            || basename == "commandline.txt"
        {
            writable_copy_paths.push(rel.clone());
        }
    }

    let initial_mount = suggested_mount_raw
        .map(normalize_rel_slashes)
        .unwrap_or_default();
    let suggested_mount_path = if !initial_mount.is_empty() {
        let prefix = format!("{}/", initial_mount.to_ascii_lowercase());
        if relative_entries
            .iter()
            .all(|entry| entry.to_ascii_lowercase().starts_with(&prefix))
        {
            String::new()
        } else {
            initial_mount
        }
    } else {
        String::new()
    };

    if top_set.len() == 1 {
        let sole_top = top_set.iter().next().expect("single top entry");
        let sole_lower = sole_top.to_ascii_lowercase();
        let has_nested = relative_entries.iter().any(|entry| entry.contains('/'));
        if has_nested
            && !KNOWN_SUBFOLDERS.contains(&sole_lower.as_str())
            && !sole_lower.eq_ignore_ascii_case(&suggested_mount_path)
            && !suggested_mount_raw
                .map(normalize_rel_slashes)
                .is_some_and(|raw| raw.eq_ignore_ascii_case(&sole_lower))
        {
            warnings.push(format!(
                "All files inside this package sit under a single top-level folder '{sole_top}/'. Check mount_path or extract its contents so it overlays cleanly."
            ));
        }
    }
    if has_ivsdk_dep {
        warnings.push(
            "Detected IVSDKDotNet script files (.ivsdk.dll) — ensure IV-SDK-DotNet and required helper libraries are also layered if needed."
                .to_owned(),
        );
    }

    let top_level_entries: Vec<String> = top_set.into_iter().take(12).collect();
    Ok(EntryClassification {
        suggested_mount_path,
        top_level_entries,
        critical_files,
        writable_copy_paths,
        warnings,
    })
}

fn inspect_zip_entries(archive_path: &Path) -> Result<Vec<String>, FusionError> {
    let file = fs_safety::open_read(archive_path)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|error| {
        FusionError::new(
            ErrorCode::ArchiveInvalid,
            format!("Invalid ZIP archive: {error}"),
        )
    })?;
    let max_entries = MAX_RECIPE_ZIP_ENTRIES;
    if zip.len() > max_entries {
        return Err(FusionError::new(
            ErrorCode::ArchiveInvalid,
            "ZIP archive entry count exceeds safety limit.",
        ));
    }
    let mut entries = Vec::new();
    for idx in 0..zip.len() {
        let entry = zip
            .by_index(idx)
            .map_err(|error| FusionError::new(ErrorCode::ArchiveInvalid, error.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let normalized = entry.name().replace('\\', "/");
        fs_safety::validate_relative_path(&normalized)?;
        entries.push(normalized);
    }
    entries.sort();
    Ok(entries)
}

fn walk_folder_entries(
    base: &Path,
    current: &Path,
    depth: usize,
    entries: &mut Vec<String>,
    total_bytes: &mut u64,
) -> Result<(), FusionError> {
    if depth > MAX_WALK_DEPTH {
        return Err(FusionError::new(
            ErrorCode::InvalidPath,
            "Folder nesting exceeds safety limit.",
        ));
    }
    let read_dir = fs::read_dir(current)
        .map_err(|error| fs_safety::io_error("Read folder entries", current, error))?;
    for entry in read_dir {
        let entry =
            entry.map_err(|error| fs_safety::io_error("Read folder entry", current, error))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|error| fs_safety::io_error("Inspect folder entry", &path, error))?;
        fs_safety::check_metadata(&meta, &path)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if meta.is_dir() {
            if name == ".git" {
                continue;
            }
            walk_folder_entries(base, &path, depth + 1, entries, total_bytes)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(base)
                .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
            let normalized = rel.to_string_lossy().replace('\\', "/");
            fs_safety::validate_relative_path(&normalized)?;
            entries.push(normalized);
            if entries.len() > MAX_RECIPE_ZIP_ENTRIES {
                return Err(FusionError::new(
                    ErrorCode::ArchiveInvalid,
                    "Folder file count exceeds safety limit.",
                ));
            }
            *total_bytes = total_bytes.saturating_add(meta.len());
        }
    }
    Ok(())
}

pub async fn studio_inspect_layer_source_with_progress<F>(
    request: StudioInspectLayerSourceRequest,
    transport: Option<Arc<dyn ArtifactTransport>>,
    mut on_progress: F,
) -> Result<StudioLayerSourceInspection, FusionError>
where
    F: FnMut(StudioProgressEvent),
{
    let emit = |callback: &mut F,
                stage: &str,
                step_index: usize,
                total_steps: usize,
                detail: Option<String>| {
        callback(StudioProgressEvent {
            operation: "inspect_layer".to_owned(),
            stage: stage.to_owned(),
            step_index,
            total_steps,
            detail,
        });
    };

    let mut current_step = 1usize;
    let mut total_steps = 1usize;

    let outcome: Result<StudioLayerSourceInspection, FusionError> = async {
        let project_dir = guard_project_dir(&request.project_dir)?;
        let url_opt = trim_non_empty(request.url.as_deref());
        let local_opt = trim_non_empty(request.local_path.as_deref());
        let suggested_mount = request.suggested_mount_path.clone();

        if let Some(url_str) = url_opt {
            total_steps = 2;
            let parsed = https_url(&url_str)?;
            let last_seg = parsed
                .path_segments()
                .and_then(|mut segs| segs.next_back())
                .unwrap_or_default()
                .to_owned();
            let filename = sanitize_archive_filename(&last_seg)?;
            emit(
                &mut on_progress,
                "downloading",
                1,
                2,
                Some(filename.clone()),
            );

            let cache_dir = project_dir.join(".fusion-cache");
            fs_safety::ensure_directory(&cache_dir)?;
            let _cache_guard = fs_safety::guard(&cache_dir)?;
            let dest_zip = cache_dir.join(&filename);
            let staged_tmp = cache_dir.join(fs_safety::unique_name("studio-download"));

            let client = transport.unwrap_or_else(|| Arc::new(SecureHttpsTransport));
            let limits = TransferLimits {
                max_bytes: MAX_RECIPE_ARCHIVE_BYTES,
                timeout: Duration::from_secs(900),
            };
            let fetch_result = client
                .fetch(&url_str, &staged_tmp, &limits, &Cancellation::default())
                .await;
            let receipt = match fetch_result {
                Ok(receipt) => receipt,
                Err(err) => {
                    let _ = fs::remove_file(&staged_tmp);
                    return Err(err);
                }
            };
            if let Err(err) = https_url(&receipt.final_url) {
                let _ = fs::remove_file(&staged_tmp);
                return Err(err);
            }
            if dest_zip.exists() {
                fs::remove_file(&dest_zip).map_err(|error| {
                    let _ = fs::remove_file(&staged_tmp);
                    fs_safety::io_error("Replace cached ZIP", &dest_zip, error)
                })?;
            }
            fs::rename(&staged_tmp, &dest_zip).map_err(|error| {
                let _ = fs::remove_file(&staged_tmp);
                fs_safety::io_error("Save downloaded ZIP", &dest_zip, error)
            })?;

            current_step = 2;
            emit(&mut on_progress, "inspecting", 2, 2, Some(filename.clone()));

            let dest_clone = dest_zip.clone();
            let suggested_clone = suggested_mount.clone();
            let stem = filename
                .trim_end_matches(".zip")
                .trim_end_matches(".ZIP")
                .to_owned();
            let (entries, size_bytes, digest, classification) = blocking(move || {
                let meta = fs::symlink_metadata(&dest_clone)
                    .map_err(|error| fs_safety::io_error("Stat cached ZIP", &dest_clone, error))?;
                fs_safety::check_metadata(&meta, &dest_clone)?;
                let entries = inspect_zip_entries(&dest_clone)?;
                let digest = hash_file(&dest_clone, DigestAlgorithm::Blake3)?;
                let classification = classify_file_entries(&entries, suggested_clone.as_deref())?;
                Ok((entries, meta.len(), digest, classification))
            })
            .await?;

            let EntryClassification {
                suggested_mount_path,
                top_level_entries,
                critical_files,
                writable_copy_paths,
                warnings,
            } = classification;
            return Ok(StudioLayerSourceInspection {
                origin_kind: "external_https".to_owned(),
                suggested_id: sanitize_package_slug(&stem),
                suggested_title: derive_title_from_stem(&stem),
                local_path: format!("./.fusion-cache/{filename}"),
                mirror_url: Some(url_str),
                suggested_mount_path,
                size_bytes,
                blake3: Some(digest),
                file_count: entries.len(),
                top_level_entries,
                critical_files,
                writable_copy_paths,
                warnings,
            });
        }

        let Some(raw_local) = local_opt else {
            return Err(FusionError::new(
                ErrorCode::InvalidManifest,
                "Provide either an HTTPS .zip link or a local folder / .zip path.",
            ));
        };

        emit(
            &mut on_progress,
            "inspecting",
            1,
            1,
            Some(raw_local.clone()),
        );
        let resolved = std::path::absolute(resolve_local_reference(&project_dir, &raw_local))
            .map_err(|error| FusionError::new(ErrorCode::InvalidPath, error.to_string()))?;
        let project_clone = project_dir.clone();
        let suggested_clone = suggested_mount.clone();
        blocking(move || {
            let meta = fs::symlink_metadata(&resolved)
                .map_err(|error| fs_safety::io_error("Inspect local source", &resolved, error))?;
            fs_safety::check_metadata(&meta, &resolved)?;

            let formatted_local = if let Ok(rel) = resolved.strip_prefix(&project_clone) {
                format!("./{}", rel.to_string_lossy().replace('\\', "/"))
            } else {
                resolved.to_string_lossy().replace('\\', "/")
            };

            let file_name = resolved
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "mod-layer".to_owned());

            if meta.is_dir() {
                let mut entries = Vec::new();
                let mut total_bytes = 0u64;
                walk_folder_entries(&resolved, &resolved, 0, &mut entries, &mut total_bytes)?;
                entries.sort();
                let EntryClassification {
                    suggested_mount_path,
                    top_level_entries,
                    critical_files,
                    writable_copy_paths,
                    warnings,
                } = classify_file_entries(&entries, suggested_clone.as_deref())?;
                return Ok(StudioLayerSourceInspection {
                    origin_kind: "local_folder".to_owned(),
                    suggested_id: sanitize_package_slug(&file_name),
                    suggested_title: derive_title_from_stem(&file_name),
                    local_path: formatted_local,
                    mirror_url: None,
                    suggested_mount_path,
                    size_bytes: total_bytes,
                    blake3: None,
                    file_count: entries.len(),
                    top_level_entries,
                    critical_files,
                    writable_copy_paths,
                    warnings,
                });
            }

            if !file_name.to_ascii_lowercase().ends_with(".zip") {
                return Err(FusionError::new(
                    ErrorCode::ArchiveInvalid,
                    "Only folders or .zip archives are supported in the layer inspector.",
                ));
            }
            let entries = inspect_zip_entries(&resolved)?;
            let digest = hash_file(&resolved, DigestAlgorithm::Blake3)?;
            let EntryClassification {
                suggested_mount_path,
                top_level_entries,
                critical_files,
                writable_copy_paths,
                warnings,
            } = classify_file_entries(&entries, suggested_clone.as_deref())?;
            Ok(StudioLayerSourceInspection {
                origin_kind: "local_archive".to_owned(),
                suggested_id: sanitize_package_slug(file_name.trim_end_matches(".zip")),
                suggested_title: derive_title_from_stem(&file_name),
                local_path: formatted_local,
                mirror_url: None,
                suggested_mount_path,
                size_bytes: meta.len(),
                blake3: Some(digest),
                file_count: entries.len(),
                top_level_entries,
                critical_files,
                writable_copy_paths,
                warnings,
            })
        })
        .await
    }
    .await;

    match &outcome {
        Ok(_) => emit(
            &mut on_progress,
            "completed",
            total_steps,
            total_steps,
            None,
        ),
        Err(err) => emit(
            &mut on_progress,
            "failed",
            current_step,
            total_steps,
            Some(err.message.clone()),
        ),
    }
    outcome
}

fn serialize_editable_layer(
    layer: &StudioSaveLayerInput,
    base_layer_id: Option<&str>,
) -> Result<Value, FusionError> {
    let id = layer.id.trim().to_owned();
    if !is_valid_layer_id(&id) {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            format!("Layer ID '{id}' must contain only letters, digits, '-' or '_'."),
        ));
    }
    let title = layer.title.trim();
    if title.is_empty() {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            format!("Layer '{id}' requires a title."),
        ));
    }
    let kind = layer.kind.trim();
    if !matches!(
        kind,
        "mod" | "addon" | "runtime" | "patch" | "shared_deps" | "shader_cache"
    ) {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            format!("Unsupported layer kind '{kind}' for layer '{id}'."),
        ));
    }
    let local_path = trim_non_empty(layer.local_path.as_deref()).ok_or_else(|| {
        FusionError::new(
            ErrorCode::InvalidManifest,
            format!("Layer '{id}' requires a local folder or cached .zip path."),
        )
    })?;

    let mut depends_on: Vec<String> = layer
        .depends_on
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if depends_on.is_empty() {
        if let Some(base_id) = base_layer_id {
            depends_on.push(base_id.to_owned());
        }
    }

    let mut obj = Map::new();
    obj.insert("id".to_owned(), json!(id));
    obj.insert("title".to_owned(), json!(title));
    if let Some(desc) = trim_non_empty(Some(&layer.description)) {
        obj.insert("description".to_owned(), json!(desc));
    }
    obj.insert("kind".to_owned(), json!(kind));
    obj.insert("archive".to_owned(), json!("zip"));
    if !depends_on.is_empty() {
        obj.insert("depends_on".to_owned(), json!(depends_on));
    }
    obj.insert("local_path".to_owned(), json!(local_path));
    if let Some(mirror) = trim_non_empty(layer.mirror_url.as_deref()) {
        https_url(&mirror)?;
        obj.insert("mirrors".to_owned(), json!([mirror]));
    }
    obj.insert(
        "mount_path".to_owned(),
        json!(normalize_rel_slashes(&layer.mount_path)),
    );
    if layer.optional {
        obj.insert("optional".to_owned(), json!(true));
        if layer.default_enabled {
            obj.insert("default_enabled".to_owned(), json!(true));
        }
    }
    if !layer.critical_files.is_empty() {
        let mut critical = Vec::with_capacity(layer.critical_files.len());
        for cf in &layer.critical_files {
            let norm = normalize_rel_slashes(&cf.path);
            fs_safety::validate_relative_path(&norm)?;
            critical.push(PackerCriticalFile {
                path: norm,
                role: cf.role,
            });
        }
        obj.insert("critical_files".to_owned(), json!(critical));
    }
    let writable: Vec<String> = layer
        .writable_copy_paths
        .iter()
        .map(|p| normalize_rel_slashes(p))
        .filter(|p| !p.is_empty())
        .collect();
    if !writable.is_empty() {
        for p in &writable {
            fs_safety::validate_relative_path(p)?;
        }
        obj.insert("writable_copy_paths".to_owned(), json!(writable));
    }
    Ok(Value::Object(obj))
}

fn update_editable_layer(
    mut original: Value,
    previous: &StudioEditableLayer,
    edited: &StudioSaveLayerInput,
    base_layer_id: Option<&str>,
) -> Result<Value, FusionError> {
    let prior = StudioSaveLayerInput {
        id: previous.id.clone(),
        title: previous.title.clone(),
        description: previous.description.clone(),
        kind: previous.kind.clone(),
        local_path: previous.local_path.clone(),
        mirror_url: previous.mirror_url.clone(),
        mount_path: previous.mount_path.clone(),
        optional: previous.optional,
        default_enabled: previous.default_enabled,
        depends_on: previous.depends_on.clone(),
        critical_files: previous.critical_files.clone(),
        writable_copy_paths: previous.writable_copy_paths.clone(),
    };
    let before = serialize_editable_layer(&prior, None)?;
    let after = serialize_editable_layer(edited, None)?;
    if before["local_path"] != after["local_path"] || before["mirrors"] != after["mirrors"] {
        return serialize_editable_layer(edited, base_layer_id);
    }
    if let Some(fields) = original.as_object_mut() {
        for key in [
            "title",
            "description",
            "kind",
            "mount_path",
            "optional",
            "default_enabled",
            "depends_on",
            "critical_files",
            "writable_copy_paths",
        ] {
            if before.get(key) != after.get(key) {
                if let Some(value) = after.get(key) {
                    fields.insert(key.to_owned(), value.clone());
                } else {
                    fields.remove(key);
                }
            }
        }
    }
    Ok(original)
}

pub fn studio_save_project_recipe(
    request: StudioSaveProjectRecipeRequest,
) -> Result<StudioProjectRecipeState, FusionError> {
    let project_dir = guard_project_dir(&request.project_dir)?;
    let (recipe_path, mut value) = read_recipe_json(&project_dir)?;
    let previous = project_recipe_state(project_dir.clone(), recipe_path.clone(), &value)?;

    let title = request.title.trim().to_owned();
    if title.is_empty() {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Package title is required.",
        ));
    }
    let version = request.version.trim().to_owned();
    if version.is_empty() {
        return Err(FusionError::new(
            ErrorCode::InvalidManifest,
            "Package version is required.",
        ));
    }

    if let Some(source_info) = value.get_mut("source_info").and_then(|v| v.as_object_mut()) {
        if let Some(name) = trim_non_empty(Some(&request.source_name)) {
            source_info.insert("name".to_owned(), json!(name));
        }
        if let Some(maintainer) = trim_non_empty(Some(&request.maintainer)) {
            source_info.insert("maintainer".to_owned(), json!(maintainer));
        } else {
            source_info.remove("maintainer");
        }
    }

    let pkg_key = if value.get("packages").is_some() {
        "packages"
    } else {
        "games"
    };
    let pkg = value
        .get_mut(pkg_key)
        .and_then(|v| v.as_array_mut())
        .and_then(|arr| arr.first_mut())
        .and_then(|v| v.as_object_mut())
        .ok_or_else(|| {
            FusionError::new(
                ErrorCode::InvalidManifest,
                "Recipe must contain at least one package entry.",
            )
        })?;

    pkg.insert("title".to_owned(), json!(title));
    pkg.insert("version".to_owned(), json!(version));

    let mut meta_obj = pkg
        .get("metadata")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    if let Some(summary) = trim_non_empty(Some(&request.summary)) {
        meta_obj.insert("summary".to_owned(), json!(summary));
    } else {
        meta_obj.remove("summary");
    }
    if let Some(homepage) = trim_non_empty(Some(&request.homepage_url)) {
        https_url(&homepage)?;
        meta_obj.insert("homepage_url".to_owned(), json!(homepage));
    } else {
        meta_obj.remove("homepage_url");
    }
    let clean_tags: Vec<String> = request
        .tags
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if !clean_tags.is_empty() {
        meta_obj.insert("tags".to_owned(), json!(clean_tags));
    } else {
        meta_obj.remove("tags");
    }
    if !meta_obj.is_empty() {
        pkg.insert("metadata".to_owned(), Value::Object(meta_obj));
    } else {
        pkg.remove("metadata");
    }

    if let Some(raw_cover) = &request.cover_url {
        if let Some(clean_cover) = trim_non_empty(Some(raw_cover)) {
            https_url(&clean_cover)?;
            pkg.insert("cover_url".to_owned(), json!(clean_cover));
        } else {
            pkg.remove("cover_url");
        }
    }

    let validated_app_id_update = request
        .steam_app_id
        .as_deref()
        .map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                crate::commands::steam_metadata::validate_steam_app_id(trimmed).map(Some)
            }
        })
        .transpose()?;

    let existing_layers = pkg
        .get("layers")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let base_layer_id = existing_layers.iter().find_map(|layer| {
        (layer.get("kind").and_then(Value::as_str) == Some("base"))
            .then(|| layer.get("id").and_then(Value::as_str).map(str::to_owned))
            .flatten()
    });
    let mut seen_ids = BTreeSet::new();
    let mut requested = BTreeMap::new();
    for (position, layer) in request.layers.iter().enumerate() {
        let id = layer.id.trim();
        if requested.insert(id, (position, layer)).is_some() {
            return Err(FusionError::new(
                ErrorCode::InvalidManifest,
                format!("Duplicate layer ID '{id}'."),
            ));
        }
    }
    let mut rebuilt_layers = Vec::new();
    for (mut layer, previous_layer) in existing_layers.into_iter().zip(previous.layers.iter()) {
        let id = previous_layer.id.as_str();
        if !seen_ids.insert(id) {
            return Err(FusionError::new(
                ErrorCode::InvalidManifest,
                format!("Duplicate original layer ID '{id}'."),
            ));
        }
        if previous_layer.locked {
            if requested.contains_key(id) {
                return Err(FusionError::new(
                    ErrorCode::InvalidManifest,
                    format!("Locked layer '{id}' cannot be replaced."),
                ));
            }
            if let Some(ref maybe_app_id) = validated_app_id_update {
                if let Some(locator) = layer
                    .get_mut("local_locator")
                    .and_then(|v| v.as_object_mut())
                {
                    if let Some(app_id) = maybe_app_id {
                        locator.insert("store".to_owned(), json!("steam"));
                        locator.insert("app_id".to_owned(), json!(app_id));
                    } else {
                        locator.insert("store".to_owned(), json!("manual"));
                        locator.remove("app_id");
                    }
                }
            }
            rebuilt_layers.push(layer);
        } else if let Some((_, input)) = requested.get(id) {
            rebuilt_layers.push(update_editable_layer(
                layer,
                previous_layer,
                input,
                base_layer_id.as_deref(),
            )?);
        }
    }
    for layer_input in &request.layers {
        if !seen_ids.contains(layer_input.id.trim()) {
            rebuilt_layers.push(serialize_editable_layer(
                layer_input,
                base_layer_id.as_deref(),
            )?);
        }
    }
    // Honor the drawer's ordering within each run of editable neighbors.
    for group in rebuilt_layers.split_mut(|layer| {
        layer
            .get("id")
            .and_then(Value::as_str)
            .is_none_or(|id| !requested.contains_key(id))
    }) {
        group.sort_by_key(|layer| {
            layer
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| requested.get(id))
                .map_or(usize::MAX, |(position, _)| *position)
        });
    }
    pkg.insert("layers".to_owned(), Value::Array(rebuilt_layers));

    let _: PackerRecipe = serde_json::from_value(value.clone()).map_err(|error| {
        FusionError::new(
            ErrorCode::InvalidManifest,
            format!("Saved recipe failed validation: {error}"),
        )
    })?;

    let formatted = serde_json::to_vec_pretty(&value)
        .map_err(|error| FusionError::new(ErrorCode::InvalidJson, error.to_string()))?;
    fs_safety::atomic_write(&recipe_path, &formatted)?;

    studio_load_project_recipe(StudioLoadProjectRecipeRequest {
        project_dir: request.project_dir,
    })
}

#[tauri::command]
pub async fn fusion_studio_load_project_recipe(
    request: StudioLoadProjectRecipeRequest,
) -> Result<StudioProjectRecipeState, FusionError> {
    blocking(move || studio_load_project_recipe(request)).await
}

#[tauri::command]
pub async fn fusion_studio_inspect_layer_source(
    request: StudioInspectLayerSourceRequest,
    app: AppHandle,
) -> Result<StudioLayerSourceInspection, FusionError> {
    studio_inspect_layer_source_with_progress(request, None, |event| {
        let _ = app.emit(STUDIO_PROGRESS_EVENT, &event);
    })
    .await
}

#[tauri::command]
pub async fn fusion_studio_save_project_recipe(
    request: StudioSaveProjectRecipeRequest,
) -> Result<StudioProjectRecipeState, FusionError> {
    blocking(move || studio_save_project_recipe(request)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::fusion_studio::{
        studio_quick_build, StudioQuickBuildMode, StudioQuickBuildRequest,
    };
    use crate::fusion_source::adapters::TransferReceipt;
    use async_trait::async_trait;
    use std::io::Write;

    struct FakeZipTransport {
        bytes: Vec<u8>,
    }

    #[async_trait]
    impl ArtifactTransport for FakeZipTransport {
        async fn fetch(
            &self,
            url: &str,
            destination: &Path,
            _limits: &TransferLimits,
            _cancel: &Cancellation,
        ) -> Result<TransferReceipt, FusionError> {
            fs::write(destination, &self.bytes).unwrap();
            Ok(TransferReceipt {
                bytes: self.bytes.len() as u64,
                final_url: url.to_owned(),
            })
        }
    }

    fn build_zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            for (name, body) in files {
                writer
                    .start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                writer.write_all(body).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[tokio::test]
    async fn load_and_save_project_recipe_preserves_base_locator_and_updates_version_and_layers() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let base_dir = root.join("Grand Theft Auto IV");
        let project_dir = root.join("studio").join("gta4");
        let key_path = root.join("keys").join("gta4.pem");
        fs::create_dir_all(base_dir.join("GTAIV")).unwrap();
        fs::write(base_dir.join("GTAIV/GTAIV.exe"), b"MZ-gta4").unwrap();

        studio_quick_build(StudioQuickBuildRequest {
            mode: StudioQuickBuildMode::GameModpack,
            project_dir: project_dir.to_string_lossy().into_owned(),
            package_id: "grand-theft-auto-iv".into(),
            title: "Grand Theft Auto IV".into(),
            version: Some("1.0.0".into()),
            summary: None,
            maintainer: None,
            source_folder: base_dir.to_string_lossy().into_owned(),
            executable: "GTAIV/GTAIV.exe".into(),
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

        let loaded = studio_load_project_recipe(StudioLoadProjectRecipeRequest {
            project_dir: project_dir.to_string_lossy().into_owned(),
        })
        .unwrap();
        assert_eq!(loaded.default_mod_mount_path, "GTAIV");
        assert_eq!(loaded.version, "1.0.0");
        assert!(loaded.has_local_locator);
        assert_eq!(loaded.local_store.as_deref(), Some("manual"));
        assert!(loaded.steam_app_id.is_empty());
        assert!(loaded.cover_url.is_empty());
        assert!(loaded
            .layers
            .iter()
            .any(|l| l.id == "base-game" && l.locked));

        let cached_zip = project_dir.join(".fusion-cache/FusionFix.zip");
        fs::create_dir_all(cached_zip.parent().unwrap()).unwrap();
        fs::write(
            &cached_zip,
            build_zip_bytes(&[("dinput8.dll", b"MZ"), ("plugins/Fix.ini", b"a=1\n")]),
        )
        .unwrap();

        let saved = studio_save_project_recipe(StudioSaveProjectRecipeRequest {
            project_dir: project_dir.to_string_lossy().into_owned(),
            source_name: "GTA IV Remastered Source".into(),
            maintainer: "Author".into(),
            title: "Grand Theft Auto IV: Remastered".into(),
            version: "1.1.0".into(),
            summary: "Modern shaders and QoL.".into(),
            homepage_url: "https://github.com/example/fix".into(),
            tags: vec!["modpack".into(), "graphics".into()],
            cover_url: Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/library_600x900_2x.jpg".into()),
            steam_app_id: Some("12210".into()),
            layers: vec![
                StudioSaveLayerInput {
                    id: "fusionfix".into(),
                    title: "FusionFix".into(),
                    description: "Core fixes".into(),
                    kind: "mod".into(),
                    local_path: Some("./.fusion-cache/FusionFix.zip".into()),
                    mirror_url: Some(
                        "https://github.com/example/fix/releases/download/v1.0/FusionFix.zip"
                            .into(),
                    ),
                    mount_path: "GTAIV".into(),
                    optional: false,
                    default_enabled: false,
                    depends_on: vec![],
                    critical_files: vec![PackerCriticalFile {
                        path: "dinput8.dll".into(),
                        role: CriticalFileRole::InjectorDll,
                    }],
                    writable_copy_paths: vec!["plugins/Fix.ini".into()],
                },
                StudioSaveLayerInput {
                    id: "project2dfx".into(),
                    title: "Project2DFX".into(),
                    description: "Night lights".into(),
                    kind: "addon".into(),
                    local_path: Some("./layers/fusion-starter".into()),
                    mirror_url: None,
                    mount_path: "GTAIV".into(),
                    optional: true,
                    default_enabled: true,
                    depends_on: vec!["fusionfix".into()],
                    critical_files: vec![],
                    writable_copy_paths: vec![],
                },
            ],
        })
        .unwrap();

        assert_eq!(saved.version, "1.1.0");
        assert_eq!(saved.title, "Grand Theft Auto IV: Remastered");
        assert_eq!(
            saved.cover_url,
            "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/12210/library_600x900_2x.jpg"
        );
        assert_eq!(saved.local_store.as_deref(), Some("steam"));
        assert_eq!(saved.steam_app_id, "12210");
        assert_eq!(saved.layers.len(), 3);
        assert_eq!(saved.layers[0].id, "base-game");
        assert_eq!(saved.layers[1].id, "fusionfix");
        assert_eq!(saved.layers[1].origin_kind, "external_https");
        assert_eq!(saved.layers[2].id, "project2dfx");
        assert!(saved.layers[2].optional);
        assert!(saved.layers[2].default_enabled);

        // Clearing steam_app_id switches store back to manual cleanly.
        let cleared = studio_save_project_recipe(StudioSaveProjectRecipeRequest {
            project_dir: project_dir.to_string_lossy().into_owned(),
            source_name: saved.source_name.clone(),
            maintainer: saved.maintainer.clone(),
            title: saved.title.clone(),
            version: saved.version.clone(),
            summary: saved.summary.clone(),
            homepage_url: saved.homepage_url.clone(),
            tags: saved.tags.clone(),
            cover_url: Some(String::new()),
            steam_app_id: Some(String::new()),
            layers: vec![],
        })
        .unwrap();
        assert_eq!(cleared.local_store.as_deref(), Some("manual"));
        assert!(cleared.steam_app_id.is_empty());
        assert!(cleared.cover_url.is_empty());
    }

    #[test]
    fn title_only_save_preserves_original_layers() {
        let temp = tempfile::tempdir().unwrap();
        let project_dir = temp.path().to_string_lossy().into_owned();
        let recipe_path = temp.path().join("fusion.recipe.json");
        let original_layers = json!([
            {
                "id": "base", "kind": "base",
                "user_provided": {"archive": "zip"}
            },
            {
                "id": "raw", "name": "Raw layer", "kind": "mod",
                "path": "./payload.bin", "archive": "raw", "raw_path": "data.bin",
                "depends_on": [], "optional": false
            },
            {
                "id": "personal", "kind": "addon",
                "user_provided": {"archive": "zip"}
            },
            {
                "id": "zip", "title": "ZIP layer", "kind": "mod", "optional": true,
                "local_path": "./payload.zip", "archive": "zip", "archive_subpath": "payload",
                "mirrors": ["https://example.com/payload.zip", "https://example.org/payload.zip"],
                "auto_main_executable": true
            },
            {
                "id": "after-zip", "kind": "mod", "local_path": "./after.zip", "archive": "zip"
            }
        ]);
        let recipe = json!({
            "source_info": {"id": "demo", "name": "Demo"},
            "packages": [{
                "id": "demo", "title": "Before", "version": "1.0.0", "layers": original_layers
            }]
        });
        fs::write(&recipe_path, serde_json::to_vec(&recipe).unwrap()).unwrap();

        let loaded = studio_load_project_recipe(StudioLoadProjectRecipeRequest {
            project_dir: project_dir.clone(),
        })
        .unwrap();
        let layers = loaded
            .layers
            .into_iter()
            .filter(|layer| !layer.locked)
            .map(|layer| StudioSaveLayerInput {
                id: layer.id,
                title: layer.title,
                description: layer.description,
                kind: layer.kind,
                local_path: layer.local_path,
                mirror_url: layer.mirror_url,
                mount_path: layer.mount_path,
                optional: layer.optional,
                default_enabled: layer.optional && layer.default_enabled,
                depends_on: layer.depends_on,
                critical_files: layer.critical_files,
                writable_copy_paths: layer.writable_copy_paths,
            })
            .collect();
        let mut request = StudioSaveProjectRecipeRequest {
            project_dir,
            source_name: loaded.source_name,
            maintainer: loaded.maintainer,
            title: "After".into(),
            version: loaded.version,
            summary: loaded.summary,
            homepage_url: loaded.homepage_url,
            tags: loaded.tags,
            cover_url: None,
            steam_app_id: None,
            layers,
        };
        let saved = studio_save_project_recipe(request.clone()).unwrap();

        assert_eq!(saved.title, "After");
        let persisted: Value = serde_json::from_slice(&fs::read(&recipe_path).unwrap()).unwrap();
        assert_eq!(persisted["packages"][0]["layers"], original_layers);

        request.layers.swap(1, 2);
        request.layers[2].mount_path = "mods".into();
        studio_save_project_recipe(request).unwrap();
        let persisted: Value = serde_json::from_slice(&fs::read(recipe_path).unwrap()).unwrap();
        let mut expected = original_layers;
        expected.as_array_mut().unwrap().swap(3, 4);
        expected[4]["mount_path"] = json!("mods");
        assert_eq!(persisted["packages"][0]["layers"], expected);
    }

    #[tokio::test]
    async fn inspect_layer_source_downloads_external_zip_and_detects_dlls_inis_and_warnings() {
        let temp = tempfile::tempdir().unwrap();
        let project_dir = temp.path().join("proj");
        fs::create_dir_all(&project_dir).unwrap();

        let bytes = build_zip_bytes(&[
            ("dinput8.dll", b"MZ-inj"),
            ("d3d9.dll", b"MZ-core"),
            ("plugins/Mod.asi", b"MZ-asi"),
            ("plugins/Mod.ini", b"[Settings]\n"),
            ("update/data.txt", b"ok"),
        ]);
        let transport: Arc<dyn ArtifactTransport> = Arc::new(FakeZipTransport { bytes });
        let mut stages = Vec::new();
        let report = studio_inspect_layer_source_with_progress(
            StudioInspectLayerSourceRequest {
                project_dir: project_dir.to_string_lossy().into_owned(),
                url: Some(
                    "https://github.com/ThirteenAG/GTAIV.EFLC.FusionFix/releases/download/v5.1.2/GTAIV.EFLC.FusionFix.zip"
                        .into(),
                ),
                local_path: None,
                suggested_mount_path: Some("GTAIV".into()),
            },
            Some(transport),
            |ev| stages.push(ev.stage),
        )
        .await
        .unwrap();

        assert_eq!(report.origin_kind, "external_https");
        assert_eq!(
            report.local_path,
            "./.fusion-cache/GTAIV.EFLC.FusionFix.zip"
        );
        assert_eq!(report.suggested_mount_path, "GTAIV");
        assert!(report.blake3.is_some());
        assert_eq!(report.file_count, 5);
        assert_eq!(report.writable_copy_paths, vec!["plugins/Mod.ini"]);
        assert_eq!(report.critical_files.len(), 3);
        assert!(report.warnings.is_empty());
        assert!(stages.contains(&"downloading".to_owned()));
        assert!(stages.contains(&"inspecting".to_owned()));
        assert_eq!(stages.last().map(String::as_str), Some("completed"));

        // Double-mount avoidance when ZIP files already start with GTAIV/.
        let pre_mounted_bytes = build_zip_bytes(&[
            ("GTAIV/plugins/Other.asi", b"MZ"),
            ("GTAIV/IVSDKDotNet/scripts/Foo.ivsdk.dll", b"MZ"),
        ]);
        let transport2: Arc<dyn ArtifactTransport> = Arc::new(FakeZipTransport {
            bytes: pre_mounted_bytes,
        });
        let report2 = studio_inspect_layer_source_with_progress(
            StudioInspectLayerSourceRequest {
                project_dir: project_dir.to_string_lossy().into_owned(),
                url: Some("https://example.org/OtherMod.zip".into()),
                local_path: None,
                suggested_mount_path: Some("GTAIV".into()),
            },
            Some(transport2),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(report2.suggested_mount_path, "");
        assert!(!report2.warnings.is_empty());
    }

    #[tokio::test]
    async fn inspect_layer_source_rejects_non_https_and_non_zip_urls() {
        let temp = tempfile::tempdir().unwrap();
        let project_dir = temp.path().join("proj");
        fs::create_dir_all(&project_dir).unwrap();

        let http_err = studio_inspect_layer_source_with_progress(
            StudioInspectLayerSourceRequest {
                project_dir: project_dir.to_string_lossy().into_owned(),
                url: Some("http://example.org/mod.zip".into()),
                local_path: None,
                suggested_mount_path: None,
            },
            None,
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(http_err.code, ErrorCode::InvalidUri);

        let html_err = studio_inspect_layer_source_with_progress(
            StudioInspectLayerSourceRequest {
                project_dir: project_dir.to_string_lossy().into_owned(),
                url: Some(
                    "https://github.com/ThirteenAG/GTAIV.EFLC.FusionFix/releases/tag/v5.1.2".into(),
                ),
                local_path: None,
                suggested_mount_path: None,
            },
            None,
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(html_err.code, ErrorCode::InvalidManifest);
    }
}
