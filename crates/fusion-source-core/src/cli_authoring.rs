//! Shared authoring, pinning, clean-install verification and GitHub Pages
//! publication helpers over pure domain-neutral Fusion Source v1.0 contracts.

#[cfg(test)]
#[path = "cli_authoring_tests.rs"]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::AsyncReadExt;

use super::adapters::{
    https_url, ArtifactTransport, Cancellation, SecureHttpsTransport, TransferLimits,
    TransferProgressSink, TransferReceipt,
};
use super::canonical::{CanonicalLayer, QualifiedGameId};
use super::cas::{hash_file, CasFile};
use super::dto::{GameOptions, InstallRequest};
use super::errors::{ErrorCode, FusionError};
use super::evolution::SchemaUpcaster;
use super::fs_safety::{self, io_error};
use super::layers::LayerCache;
use super::packer::{
    filter_cas_files_by_subpath, BuildReport, PackerCriticalFile, PackerEngine, PackerRecipe,
};
use super::schema::{
    ArchiveFormat, CriticalFileRole, DigestAlgorithm, DigestSpec, LayerContent, LayerKind,
    LayerSource, LayerSpec, SourceIndex,
};
use super::service::{FusionService, FusionStorage, NoProgress, ServiceEnvironment};
use super::workspace::{WorkspaceAssembler, WorkspaceSnapshot};
use crate::storage::{fusion_source::SqliteFusionStorage, RepositoryStore};

const LOCAL_VERIFY_ROOT: &str = "https://offline.fusion.invalid/local-verify/";
const MAX_PIN_ARCHIVE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InitTemplate {
    PortableTool,
    ExternalGithub,
    ManagedPortable,
    SteamLayer,
}

impl InitTemplate {
    pub fn parse(raw: &str) -> Result<Self, FusionError> {
        match raw {
            "portable-tool" => Ok(Self::PortableTool),
            "external-github" => Ok(Self::ExternalGithub),
            "managed-portable" => Ok(Self::ManagedPortable),
            "steam-layer" => Ok(Self::SteamLayer),
            _ => Err(invalid(
                "Unknown template. Use portable-tool, external-github, managed-portable or steam-layer.",
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct InitOptions {
    pub dir: PathBuf,
    pub id: String,
    pub title: Option<String>,
    pub template: InitTemplate,
    pub force: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitReport {
    pub dir: PathBuf,
    pub template: InitTemplate,
    pub recipe_path: PathBuf,
    pub workflow_path: PathBuf,
    pub files_written: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct PinOptions {
    pub url: String,
    pub local_file: Option<PathBuf>,
    pub cache_dir: PathBuf,
    pub source_root: Option<String>,
    pub mount_path: String,
    pub layer_id: String,
    pub executable: Option<String>,
    pub recipe: Option<PathBuf>,
    pub game_id: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinReport {
    pub url: String,
    pub cached_zip: PathBuf,
    pub size_bytes: u64,
    pub transport_blake3: String,
    pub inventory_blake3: String,
    pub source_root: String,
    pub mount_path: String,
    pub file_count: usize,
    pub suggested_executable: Option<String>,
    pub critical_files: Vec<PackerCriticalFile>,
    pub layer_recipe: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recipe_updated: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct PackOptions {
    pub recipe: PathBuf,
    pub out: PathBuf,
    pub signing_key: Option<PathBuf>,
    pub fetch_external: bool,
    pub external_cache: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedGithubAsset {
    pub repo: String,
    pub tag: String,
    pub asset_name: String,
    pub download_url: String,
    pub resolved_via: String,
}

#[derive(Debug, Clone, Default)]
pub struct CleanVerifyOptions {
    pub source_dir: PathBuf,
    pub game_id: Option<String>,
    pub build_profile: Option<String>,
    pub controls_profile: Option<String>,
    pub external_cache: Option<PathBuf>,
    pub allow_network: bool,
    pub approve_env: Vec<String>,
    pub local_bases: BTreeMap<String, PathBuf>,
    pub user_files: BTreeMap<String, PathBuf>,
    pub raw_paths: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct TestSourceOptions {
    pub source_dir: PathBuf,
    pub package_id: Option<String>,
    pub build_profile: Option<String>,
    pub controls_profile: Option<String>,
    pub external_cache: Option<PathBuf>,
    pub allow_network: bool,
    pub approve_env: Vec<String>,
    pub local_bases: BTreeMap<String, PathBuf>,
    pub user_files: BTreeMap<String, PathBuf>,
    pub raw_paths: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSourceReport {
    pub source_id: String,
    pub signature_verified: bool,
    pub manifests_verified: usize,
    pub artifacts_verified: usize,
    pub packages_tested: usize,
    pub profiles_tested: usize,
    pub all_passed: bool,
    pub results: Vec<CleanVerifyReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanVerifyReport {
    pub source_id: String,
    pub game_id: String,
    pub build_profile_id: Option<String>,
    pub controls_profile_id: Option<String>,
    pub signature_verified: bool,
    pub manifests_verified: usize,
    pub artifacts_verified: usize,
    pub clean_install_passed: bool,
    pub snapshot_id: String,
    pub manifest_blake3: String,
    pub rendered_configs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PublishOptions {
    pub source_dir: PathBuf,
    pub out: PathBuf,
    pub public_url: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishReport {
    pub source_id: String,
    pub site_dir: PathBuf,
    pub public_index_url: String,
    pub deep_link_url: String,
    pub games_published: usize,
    pub packages_published: usize,
    #[serde(default)]
    pub preset_links: BTreeMap<String, String>,
    pub signature_verified: bool,
    pub files_written: Vec<String>,
}

fn invalid(message: impl Into<String>) -> FusionError {
    FusionError::new(ErrorCode::InvalidManifest, message)
}

fn validate_identifier(raw: &str, label: &str) -> Result<(), FusionError> {
    if raw.is_empty()
        || raw.len() > 64
        || !raw
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(invalid(format!(
            "{label} must be 1..=64 ASCII alphanumeric, '-' or '_' characters."
        )));
    }
    Ok(())
}

fn is_loadable(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "exe" | "dll" | "so" | "dylib"
            )
        })
}

fn is_hex_blake3(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn init_project(options: InitOptions) -> Result<InitReport, FusionError> {
    validate_identifier(&options.id, "Project id")?;
    let root = std::path::absolute(&options.dir)
        .map_err(|e| io_error("Resolve init directory", &options.dir, e))?;
    fs::create_dir_all(&root).map_err(|e| io_error("Create init directory", &root, e))?;
    let _guard = fs_safety::guard(&root)?;
    let recipe_path = root.join("fusion.recipe.json");
    if recipe_path.exists() && !options.force {
        return Err(FusionError::new(
            ErrorCode::DuplicateId,
            "fusion.recipe.json already exists; pass --force to overwrite.",
        ));
    }
    let title = options
        .title
        .clone()
        .unwrap_or_else(|| options.id.replace(['-', '_'], " "));
    let source_id = format!("{}-source", options.id);
    let recipe = match options.template {
        InitTemplate::PortableTool => json!({
            "source_info": {
                "id": source_id,
                "name": format!("{title} Source"),
                "maintainer": "replace-with-author-or-github-handle"
            },
            "base_url": format!("https://owner.github.io/{}/", options.id),
            "packages": [{
                "id": options.id,
                "title": title,
                "version": "1.0.0",
                "metadata": {
                    "category": "tool",
                    "summary": format!("Portable package for {title}"),
                    "license": "MIT",
                    "tags": ["portable", "tool"]
                },
                "capabilities": {
                    "required": ["core.layers.v1", "vfs.hardlink.v1", "persistence.saves.v1"],
                    "optional": []
                },
                "layers": [{
                    "id": "app-runtime",
                    "kind": "runtime",
                    "local_path": "./payload",
                    "archive": "zip",
                    "mount_path": "app",
                    "auto_main_executable": true
                }],
                "persistence": {
                    "data_paths": ["workspace/userdata"]
                },
                "launch": {
                    "id": "default",
                    "executable": "app/tool.exe",
                    "args": [],
                    "role": "primary"
                }
            }]
        }),
        InitTemplate::ExternalGithub => json!({
            "source_info": {
                "id": source_id,
                "name": format!("{title} Source"),
                "maintainer": "replace-with-author-or-github-handle"
            },
            "base_url": format!("https://owner.github.io/{}/", options.id),
            "packages": [{
                "id": options.id,
                "title": title,
                "version": "1.0.0",
                "metadata": {
                    "category": "tool",
                    "summary": format!("External GitHub release package for {title}"),
                    "tags": ["external-github"]
                },
                "layers": [{
                    "id": "runtime",
                    "kind": "runtime",
                    "local_path": format!(".fusion-cache/{}.zip", "0".repeat(64)),
                    "archive": "zip",
                    "mount_path": "app",
                    "mirrors": ["https://github.com/OWNER/REPO/releases/download/TAG/ARCHIVE.zip"],
                    "auto_main_executable": true
                }],
                "persistence": {
                    "data_paths": ["workspace/userdata"]
                },
                "launch": {
                    "id": "default",
                    "executable": "app/app.exe",
                    "args": [],
                    "role": "primary"
                }
            }]
        }),
        InitTemplate::ManagedPortable => json!({
            "source_info": {
                "id": source_id,
                "name": format!("{title} Source"),
                "maintainer": "replace-with-author-or-github-handle"
            },
            "base_url": format!("https://owner.github.io/{}/", options.id),
            "packages": [{
                "id": options.id,
                "title": title,
                "version": "1.0.0",
                "capabilities": {
                    "required": ["core.layers.v1", "vfs.hardlink.v1", "persistence.saves.v1"],
                    "optional": []
                },
                "layers": [{
                    "id": "app-runtime",
                    "kind": "runtime",
                    "local_path": "./payload",
                    "archive": "zip",
                    "mount_path": "app",
                    "auto_main_executable": true
                }],
                "persistence": {
                    "data_paths": ["workspace/userdata"]
                },
                "launch": {
                    "id": "default",
                    "executable": "app/app.exe",
                    "args": [],
                    "role": "primary"
                }
            }]
        }),
        InitTemplate::SteamLayer => json!({
            "source_info": {
                "id": source_id,
                "name": format!("{title} Source"),
                "maintainer": "replace-with-author-or-github-handle"
            },
            "base_url": format!("https://owner.github.io/{}/", options.id),
            "packages": [{
                "id": options.id,
                "title": title,
                "version": "1.0.0",
                "platform": "pc",
                "capabilities": {
                    "required": ["core.layers.v1", "vfs.hardlink.v1", "local_locator.v1"],
                    "optional": []
                },
                "layers": [
                    {
                        "id": "base-game",
                        "kind": "base",
                        "local_locator": {
                            "reference_dir": "./steam-reference",
                            "store": "steam",
                            "app_id": "REPLACE_STEAM_APP_ID",
                            "path_hints": ["REPLACE_GAME_FOLDER"],
                            "key_files": [
                                { "path": "game.exe", "role": "main_executable" }
                            ]
                        }
                    },
                    {
                        "id": "mod-layer",
                        "kind": "mod",
                        "local_path": "./mod-files",
                        "archive": "zip",
                        "depends_on": ["base-game"]
                    }
                ],
                "launch": {
                    "id": "default",
                    "executable": "game.exe",
                    "args": [],
                    "role": "primary"
                }
            }]
        }),
    };

    let workflow_dir = root.join(".github").join("workflows");
    fs::create_dir_all(&workflow_dir)
        .map_err(|e| io_error("Create workflow dir", &workflow_dir, e))?;
    let workflow_path = workflow_dir.join("publish-fusion-source.yml");
    let gitignore_path = root.join(".gitignore");
    let readme_path = root.join("README.md");

    let workflow = r#"name: Publish Fusion Source

on:
  push:
    branches: [main]
  workflow_dispatch:

permissions:
  contents: read
  pages: write
  id-token: write

concurrency:
  group: pages
  cancel-in-progress: false

jobs:
  build-and-publish:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - name: Locate or build fusion CLI
        shell: pwsh
        run: |
          if ($env:FUSION_CLI_BIN -and (Test-Path $env:FUSION_CLI_BIN)) {
            "FUSION_BIN=$env:FUSION_CLI_BIN" | Out-File -FilePath $env:GITHUB_ENV -Append
          } elseif (Get-Command fusion -ErrorAction SilentlyContinue) {
            "FUSION_BIN=fusion" | Out-File -FilePath $env:GITHUB_ENV -Append
          } elseif (Test-Path ".\src-tauri\Cargo.toml") {
            cargo build --manifest-path .\src-tauri\Cargo.toml --locked --bin fusion
            "FUSION_BIN=.\target\debug\fusion.exe" | Out-File -FilePath $env:GITHUB_ENV -Append
          } else {
            throw "Set FUSION_CLI_BIN (or add fusion to PATH) before running CI publication."
          }
      - name: Write signing key
        shell: pwsh
        env:
          FUSION_SIGNING_KEY_PEM: ${{ secrets.FUSION_SIGNING_KEY_PEM }}
        run: |
          if (-not $env:FUSION_SIGNING_KEY_PEM) { throw "Set secret FUSION_SIGNING_KEY_PEM" }
          $keyPath = Join-Path $env:RUNNER_TEMP "fusion-signing.pem"
          [System.IO.File]::WriteAllText($keyPath, $env:FUSION_SIGNING_KEY_PEM)
          "FUSION_SIGNING_KEY_PATH=$keyPath" | Out-File -FilePath $env:GITHUB_ENV -Append
      - name: Pack, verify and stage GitHub Pages site
        shell: pwsh
        run: |
          & $env:FUSION_BIN pack --recipe .\fusion.recipe.json --out .\dist --signing-key $env:FUSION_SIGNING_KEY_PATH --fetch-external --external-cache .\.fusion-cache
          & $env:FUSION_BIN test --source-dir .\dist --external-cache .\.fusion-cache
          & $env:FUSION_BIN publish --source-dir .\dist --out .\site --public-url "https://${{ github.repository_owner }}.github.io/${{ github.event.repository.name }}/"
      - name: Cleanup key
        if: always()
        shell: pwsh
        run: |
          if ($env:FUSION_SIGNING_KEY_PATH -and (Test-Path $env:FUSION_SIGNING_KEY_PATH)) {
            Remove-Item -Force $env:FUSION_SIGNING_KEY_PATH
          }
      - uses: actions/upload-pages-artifact@v3
        with:
          path: ./site
      - uses: actions/deploy-pages@v4
"#;

    let gitignore = "*.pem\n.fusion-cache/\ndist/\nsite/\n";
    let readme = format!(
        "# {title} — Fusion Source\n\n\
        ## Quick workflow\n\n\
        1. Generate an offline signing key outside your repo (keep a backup!):\n\
           ```powershell\n\
           fusion keygen --out ../keys/{id}.pem\n\
           ```\n\
        2. Resolve & pin an external GitHub Release directly into `fusion.recipe.json` (zero re-hosting):\n\
           ```powershell\n\
           fusion pin-github --repo OWNER/REPO --tag TAG --asset '*.zip' --cache-dir ./.fusion-cache --recipe ./fusion.recipe.json\n\
           ```\n\
        3. Pack & test every package in a clean isolated library (CI-safe with `--fetch-external`):\n\
           ```powershell\n\
           fusion pack --recipe ./fusion.recipe.json --out ./dist --signing-key ../keys/{id}.pem --fetch-external --external-cache ./.fusion-cache\n\
           fusion test --source-dir ./dist --external-cache ./.fusion-cache\n\
           ```\n\
        4. Stage static GitHub Pages output (`source-index.json`, `index.html` with `fusion://source/add` link):\n\
           ```powershell\n\
           fusion publish --source-dir ./dist --out ./site --public-url https://OWNER.github.io/REPO/\n\
           ```\n",
        id = options.id
    );

    let mut files_written = Vec::new();
    let recipe_bytes = serde_json::to_vec_pretty(&recipe)
        .map_err(|e| invalid(format!("Cannot encode recipe: {e}")))?;
    fs_safety::atomic_write(&recipe_path, &recipe_bytes)?;
    files_written.push(recipe_path.clone());
    fs_safety::atomic_write(&workflow_path, workflow.as_bytes())?;
    files_written.push(workflow_path.clone());
    if !gitignore_path.exists() || options.force {
        fs_safety::atomic_write(&gitignore_path, gitignore.as_bytes())?;
        files_written.push(gitignore_path);
    }
    if !readme_path.exists() || options.force {
        fs_safety::atomic_write(&readme_path, readme.as_bytes())?;
        files_written.push(readme_path);
    }

    Ok(InitReport {
        dir: root,
        template: options.template,
        recipe_path,
        workflow_path,
        files_written,
    })
}

pub async fn resolve_github_release_asset_async(
    repo: &str,
    tag: Option<&str>,
    asset_pattern: &str,
) -> Result<ResolvedGithubAsset, FusionError> {
    let parts: Vec<&str> = repo.split('/').collect();
    if parts.len() != 2
        || parts.iter().any(|part| {
            part.is_empty()
                || *part == "."
                || *part == ".."
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
    {
        return Err(invalid("GitHub repo must use <owner>/<name> format."));
    }
    if asset_pattern.is_empty() || asset_pattern.contains(['/', '\\']) {
        return Err(invalid("Asset selector must be a plain filename or glob."));
    }
    let has_glob = asset_pattern.contains(['*', '?', '[', ']']);
    if let Some(exact_tag) = tag.filter(|t| !t.is_empty()) {
        fs_safety::validate_relative_path(exact_tag)?;
        if !has_glob {
            let url =
                format!("https://github.com/{repo}/releases/download/{exact_tag}/{asset_pattern}");
            https_url(&url)?;
            return Ok(ResolvedGithubAsset {
                repo: repo.to_owned(),
                tag: exact_tag.to_owned(),
                asset_name: asset_pattern.to_owned(),
                download_url: url,
                resolved_via: "direct_url".into(),
            });
        }
    }

    let api_url = match tag {
        Some(t) if !t.is_empty() => {
            format!("https://api.github.com/repos/{repo}/releases/tags/{t}")
        }
        _ => format!("https://api.github.com/repos/{repo}/releases/latest"),
    };
    let parsed_api = https_url(&api_url)?;
    let pattern = glob::Pattern::new(asset_pattern)
        .map_err(|e| invalid(format!("Invalid asset glob '{asset_pattern}': {e}")))?;

    let mut request = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .user_agent(crate::net::HTTP_USER_AGENT)
        .build()
        .map_err(|e| FusionError::new(ErrorCode::Network, e.to_string()))?
        .get(parsed_api);
    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        if !token.trim().is_empty() {
            request = request.bearer_auth(token.trim());
        }
    }
    let response = request.send().await.map_err(|e| {
        FusionError::new(
            ErrorCode::Network,
            format!("GitHub API request failed: {e}"),
        )
    })?;
    if !response.status().is_success() {
        return Err(FusionError::new(
            ErrorCode::ProviderResolutionFailed,
            format!("GitHub API returned HTTP {}", response.status().as_u16()),
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| FusionError::new(ErrorCode::Network, e.to_string()))?;
    if bytes.len() > crate::net::JSON_BODY_LIMIT {
        return Err(FusionError::new(
            ErrorCode::TransferLimitExceeded,
            "GitHub API response exceeded byte limit.",
        ));
    }
    #[derive(Deserialize)]
    struct ApiRelease {
        tag_name: String,
        #[serde(default)]
        draft: bool,
        assets: Vec<ApiAsset>,
    }
    #[derive(Deserialize)]
    struct ApiAsset {
        name: String,
        browser_download_url: String,
    }
    let release: ApiRelease = serde_json::from_slice(&bytes)
        .map_err(|e| FusionError::new(ErrorCode::ProviderResolutionFailed, e.to_string()))?;
    if release.draft {
        return Err(FusionError::new(
            ErrorCode::ProviderResolutionFailed,
            "Matched GitHub release is still a draft.",
        ));
    }
    let matches: Vec<ApiAsset> = release
        .assets
        .into_iter()
        .filter(|asset| pattern.matches(&asset.name))
        .collect();
    match matches.len() {
        0 => Err(FusionError::new(
            ErrorCode::ProviderResolutionFailed,
            format!(
                "No release assets matched '{asset_pattern}' in {repo} ({}).",
                release.tag_name
            ),
        )),
        1 => {
            let asset = matches.into_iter().next().expect("checked len");
            https_url(&asset.browser_download_url)?;
            Ok(ResolvedGithubAsset {
                repo: repo.to_owned(),
                tag: release.tag_name,
                asset_name: asset.name,
                download_url: asset.browser_download_url,
                resolved_via: "github_api".into(),
            })
        }
        n => {
            let names: Vec<String> = matches.into_iter().map(|a| a.name).collect();
            Err(FusionError::new(
                ErrorCode::ProviderResolutionFailed,
                format!("Ambiguous asset glob '{asset_pattern}': matched {n} assets: {names:?}"),
            ))
        }
    }
}

pub async fn pin_external_zip_async(
    options: PinOptions,
    transport: Option<Arc<dyn ArtifactTransport>>,
) -> Result<PinReport, FusionError> {
    https_url(&options.url)?;
    validate_identifier(&options.layer_id, "Layer id")?;
    if !options.mount_path.is_empty() {
        fs_safety::validate_relative_path(&options.mount_path)?;
    }
    if let Some(root) = &options.source_root {
        if !root.is_empty() {
            fs_safety::validate_relative_path(root)?;
        }
    }
    let cache_dir = std::path::absolute(&options.cache_dir)
        .map_err(|e| io_error("Resolve cache directory", &options.cache_dir, e))?;
    fs::create_dir_all(&cache_dir)
        .map_err(|e| io_error("Create cache directory", &cache_dir, e))?;
    let _cache_guard = fs_safety::guard(&cache_dir)?;

    let staged = cache_dir.join(fs_safety::unique_name("pin-stage"));
    let cleanup = StagedFileGuard(&staged);
    let size_bytes = if let Some(local) = &options.local_file {
        let local =
            std::path::absolute(local).map_err(|e| io_error("Resolve local artifact", local, e))?;
        let reader = fs_safety::open_read(&local)?;
        let len = reader
            .metadata()
            .map_err(|e| io_error("Inspect local artifact", &local, e))?
            .len();
        drop(reader);
        if len > MAX_PIN_ARCHIVE_BYTES {
            return Err(FusionError::new(
                ErrorCode::TransferLimitExceeded,
                "Artifact archive exceeds ZIP byte limit.",
            ));
        }
        fs_safety::copy_file(&local, &staged)?;
        len
    } else {
        let transport = transport.unwrap_or_else(|| Arc::new(SecureHttpsTransport));
        let receipt = transport
            .fetch(
                &options.url,
                &staged,
                &TransferLimits {
                    max_bytes: MAX_PIN_ARCHIVE_BYTES,
                    timeout: Duration::from_secs(300),
                },
                &Cancellation::default(),
            )
            .await?;
        https_url(&receipt.final_url)?;
        receipt.bytes
    };

    let transport_blake3 = hash_file(&staged, DigestAlgorithm::Blake3)?;
    let cached_zip = cache_dir.join(format!("{transport_blake3}.zip"));
    if cached_zip.exists() {
        let existing_hash = hash_file(&cached_zip, DigestAlgorithm::Blake3)?;
        if existing_hash != transport_blake3 {
            fs::rename(&staged, &cached_zip)
                .map_err(|e| io_error("Replace cached ZIP", &cached_zip, e))?;
        } else {
            let _ = fs::remove_file(&staged);
        }
    } else {
        fs::rename(&staged, &cached_zip)
            .map_err(|e| io_error("Promote cached ZIP", &cached_zip, e))?;
    }
    cleanup.disarm();

    let source_root = match options.source_root {
        Some(explicit) => explicit,
        None => detect_zip_source_root(&cached_zip)?,
    };

    let scratch_parent = cache_dir.join(fs_safety::unique_name("pin-cas"));
    fs::create_dir(&scratch_parent)
        .map_err(|e| io_error("Create pin scratch dir", &scratch_parent, e))?;
    let _scratch_cleanup = TempDirGuard(&scratch_parent);

    let cache = LayerCache::open(&scratch_parent)?;
    let archive_subpath = (!source_root.is_empty()).then_some(source_root.clone());
    let probe_layer = LayerSpec {
        id: options.layer_id.clone(),
        title: None,
        description: None,
        kind: LayerKind::Runtime,
        content: LayerContent::Generic,
        depends_on: Vec::new(),
        source: LayerSource::UserProvided {
            instructions: None,
            archive: ArchiveFormat::Zip,
        },
        transport_digest: Some(DigestSpec {
            algorithm: DigestAlgorithm::Blake3,
            value: transport_blake3.clone(),
        }),
        size_bytes: Some(size_bytes),
        mount_path: options.mount_path.clone(),
        archive_subpath: archive_subpath.clone(),
        optional: false,
        default_enabled: false,
        writable_copy_paths: Vec::new(),
        critical_files: Vec::new(),
        dynamic_provider: None,
        patch: None,
    };
    let object = cache.object(&cache.prepare_artifact(
        &CanonicalLayer::from(probe_layer),
        &cached_zip,
        None,
        None,
    )?)?;
    let scoped_files = filter_cas_files_by_subpath(&object.files, archive_subpath.as_deref())?;
    let inventory_blake3 = object.digest.clone();

    let (suggested_executable, critical_files) = collect_critical_files(
        &options.mount_path,
        &scoped_files,
        options.executable.as_deref(),
    )?;

    let portable_local_path = resolve_portable_cache_path(
        options.recipe.as_deref(),
        &options.cache_dir,
        &cached_zip,
        &transport_blake3,
    );

    let mut layer_recipe = json!({
        "id": options.layer_id,
        "kind": "runtime",
        "local_path": portable_local_path,
        "archive": "zip",
        "mount_path": options.mount_path,
        "mirrors": [options.url],
        "critical_files": critical_files,
    });
    if let Some(subpath) = &archive_subpath {
        layer_recipe["archive_subpath"] = Value::String(subpath.clone());
    }

    let mut report = PinReport {
        url: options.url,
        cached_zip,
        size_bytes,
        transport_blake3,
        inventory_blake3,
        source_root,
        mount_path: options.mount_path,
        file_count: scoped_files.len(),
        suggested_executable,
        critical_files,
        layer_recipe,
        recipe_updated: None,
    };

    if let Some(recipe_path) = &options.recipe {
        let updated = apply_pin_to_recipe(
            recipe_path,
            options.game_id.as_deref(),
            options.version.as_deref(),
            &report,
            &options.layer_id,
        )?;
        report.recipe_updated = Some(updated);
    }

    Ok(report)
}

fn resolve_portable_cache_path(
    recipe: Option<&Path>,
    raw_cache_dir: &Path,
    cached_zip: &Path,
    transport_blake3: &str,
) -> String {
    if let Some(recipe_path) = recipe {
        if let Some(recipe_parent) = std::path::absolute(recipe_path)
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
        {
            if let (Ok(canon_dir), Ok(canon_zip)) = (
                fs::canonicalize(&recipe_parent),
                fs::canonicalize(cached_zip),
            ) {
                if let Ok(rel) = canon_zip.strip_prefix(&canon_dir) {
                    return rel.to_string_lossy().replace('\\', "/");
                }
            }
        }
    }
    if raw_cache_dir.is_relative() {
        let rel = raw_cache_dir
            .join(format!("{transport_blake3}.zip"))
            .to_string_lossy()
            .replace('\\', "/");
        return rel.trim_start_matches("./").to_owned();
    }
    cached_zip.to_string_lossy().to_string()
}

pub fn apply_pin_to_recipe(
    recipe_path: &Path,
    game_id: Option<&str>,
    version: Option<&str>,
    pin: &PinReport,
    layer_id: &str,
) -> Result<PathBuf, FusionError> {
    let abs_recipe = std::path::absolute(recipe_path)
        .map_err(|e| io_error("Resolve recipe path", recipe_path, e))?;
    let bytes = fs::read(&abs_recipe).map_err(|e| io_error("Read recipe", &abs_recipe, e))?;
    let mut root: Value = serde_json::from_slice(&bytes).map_err(|e| {
        invalid(format!(
            "Recipe must be valid JSON to update with --recipe: {e}"
        ))
    })?;

    let packages_key = if root.get("packages").is_some() {
        "packages"
    } else {
        "games"
    };
    let packages = root
        .get_mut(packages_key)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("Recipe must contain a packages or games array."))?;
    let pkg_index = if let Some(target_id) = game_id {
        packages
            .iter()
            .position(|g| g.get("id").and_then(Value::as_str) == Some(target_id))
            .ok_or_else(|| invalid(format!("Package '{target_id}' not found in recipe.")))?
    } else if packages.is_empty() {
        return Err(invalid("Recipe packages array is empty."));
    } else {
        0
    };
    let package = &mut packages[pkg_index];

    if let Some(ver) = version.filter(|v| !v.is_empty()) {
        package["version"] = Value::String(ver.to_owned());
    }

    let layers = package
        .get_mut("layers")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| invalid("Target package recipe must contain a layers array."))?;
    if let Some(existing) = layers
        .iter_mut()
        .find(|l| l.get("id").and_then(Value::as_str) == Some(layer_id))
    {
        *existing = pin.layer_recipe.clone();
    } else {
        layers.push(pin.layer_recipe.clone());
    }

    if let Some(exe) = &pin.suggested_executable {
        if let Some(launch) = package.get_mut("launch").and_then(Value::as_object_mut) {
            launch.insert("executable".into(), Value::String(exe.clone()));
        } else if let Some(runtime) = package.get_mut("runtime").and_then(Value::as_object_mut) {
            runtime.insert("layer_id".into(), Value::String(layer_id.to_owned()));
            runtime.insert("executable".into(), Value::String(exe.clone()));
        } else {
            package["launch"] = json!({
                "id": "default",
                "executable": exe,
                "args": [],
                "role": "primary"
            });
        }
    }

    let _validated: PackerRecipe = serde_json::from_value(root.clone()).map_err(|e| {
        invalid(format!(
            "Updated recipe failed PackerRecipe validation: {e}"
        ))
    })?;
    let formatted = serde_json::to_vec_pretty(&root)
        .map_err(|e| invalid(format!("Serialize updated recipe: {e}")))?;
    fs_safety::atomic_write(&abs_recipe, &formatted)?;
    Ok(abs_recipe)
}

pub async fn pack_recipe_async(
    options: PackOptions,
    transport: Option<Arc<dyn ArtifactTransport>>,
) -> Result<BuildReport, FusionError> {
    let engine = PackerEngine::new();
    let abs_recipe = std::path::absolute(&options.recipe)
        .map_err(|e| io_error("Resolve recipe path", &options.recipe, e))?;
    if !options.fetch_external {
        return engine.build_file_with_signing_key(
            &abs_recipe,
            &options.out,
            options.signing_key.as_deref(),
        );
    }

    let recipe_dir = abs_recipe
        .parent()
        .ok_or_else(|| invalid("Recipe path has no parent directory."))?;
    let mut recipe = PackerEngine::read_recipe(&abs_recipe)?;
    let cache_dir = match &options.external_cache {
        Some(dir) => {
            std::path::absolute(dir).map_err(|e| io_error("Resolve external cache dir", dir, e))?
        }
        None => recipe_dir.join(".fusion-cache"),
    };
    fs::create_dir_all(&cache_dir)
        .map_err(|e| io_error("Create external cache dir", &cache_dir, e))?;
    let _cache_guard = fs_safety::guard(&cache_dir)?;

    let client = transport.unwrap_or_else(|| Arc::new(SecureHttpsTransport));
    let source_base = recipe.base_url.as_deref().map(str::to_owned);

    for package in &mut recipe.packages {
        for layer in &mut package.layers {
            let external_mirror = layer
                .mirrors
                .iter()
                .find(|m| {
                    m.starts_with("https://")
                        && !m.starts_with("artifacts/")
                        && !source_base
                            .as_deref()
                            .is_some_and(|base| m.starts_with(base))
                })
                .cloned();
            let Some(mirror_url) = external_mirror else {
                continue;
            };
            https_url(&mirror_url)?;

            let resolved_local = layer.local_path.as_ref().map(|p| {
                if p.is_absolute() {
                    p.clone()
                } else {
                    recipe_dir.join(p)
                }
            });
            let expected_hash = layer
                .local_path
                .as_ref()
                .and_then(|p| p.file_stem())
                .and_then(|s| s.to_str())
                .filter(|s| is_hex_blake3(s))
                .map(|s| s.to_ascii_lowercase());

            if let Some(existing) = resolved_local.as_ref().filter(|p| p.is_file()) {
                let hash_ok = match &expected_hash {
                    Some(expected) => hash_file(existing, DigestAlgorithm::Blake3)
                        .is_ok_and(|actual| actual == *expected),
                    None => true,
                };
                if hash_ok {
                    continue;
                }
            }

            let ext = match layer.archive.unwrap_or(ArchiveFormat::Zip) {
                ArchiveFormat::Raw => "bin",
                ArchiveFormat::Zip => "zip",
                ArchiveFormat::SevenZip => "7z",
            };
            if let Some(expected) = &expected_hash {
                let cached = cache_dir.join(format!("{expected}.{ext}"));
                if cached.is_file()
                    && hash_file(&cached, DigestAlgorithm::Blake3)
                        .is_ok_and(|actual| actual == *expected)
                {
                    layer.local_path = Some(cached);
                    continue;
                }
            }

            let staged = cache_dir.join(fs_safety::unique_name("pack-fetch"));
            let stage_guard = StagedFileGuard(&staged);
            let receipt = client
                .fetch(
                    &mirror_url,
                    &staged,
                    &TransferLimits {
                        max_bytes: MAX_PIN_ARCHIVE_BYTES,
                        timeout: Duration::from_secs(300),
                    },
                    &Cancellation::default(),
                )
                .await?;
            https_url(&receipt.final_url)?;
            let actual_hash = hash_file(&staged, DigestAlgorithm::Blake3)?;
            if let Some(expected) = &expected_hash {
                if &actual_hash != expected {
                    return Err(FusionError::new(
                        ErrorCode::TransportDigestMismatch,
                        format!(
                            "Fetched external archive for '{}' failed transport BLAKE3 verification.",
                            layer.id
                        ),
                    ));
                }
            }
            let cached_file = cache_dir.join(format!("{actual_hash}.{ext}"));
            if cached_file.exists() {
                fs::remove_file(&cached_file)
                    .map_err(|e| io_error("Replace stale cached archive", &cached_file, e))?;
            }
            fs::rename(&staged, &cached_file)
                .map_err(|e| io_error("Promote fetched external archive", &cached_file, e))?;
            stage_guard.disarm();
            layer.local_path = Some(cached_file);
        }
    }

    engine.build_with_signing_key(
        &recipe,
        recipe_dir,
        &options.out,
        options.signing_key.as_deref(),
    )
}

fn detect_zip_source_root(archive: &Path) -> Result<String, FusionError> {
    let input = fs_safety::open_read(archive)?;
    let mut zip = zip::ZipArchive::new(input)
        .map_err(|_| invalid("Pinned artifact is not a valid ZIP archive."))?;
    let mut top_dirs = BTreeSet::new();
    let mut has_root_file = false;
    for idx in 0..zip.len() {
        let entry = zip
            .by_index(idx)
            .map_err(|_| invalid("Invalid ZIP entry during root detection."))?;
        let name = if entry.is_dir() {
            entry.name().strip_suffix('/').unwrap_or(entry.name())
        } else {
            entry.name()
        };
        if name.is_empty() {
            continue;
        }
        fs_safety::validate_relative_path(name)?;
        if let Some((first, _)) = name.split_once('/') {
            top_dirs.insert(first.to_owned());
        } else if entry.is_dir() {
            top_dirs.insert(name.to_owned());
        } else {
            has_root_file = true;
        }
    }
    if !has_root_file && top_dirs.len() == 1 {
        Ok(top_dirs.into_iter().next().unwrap_or_default())
    } else {
        Ok(String::new())
    }
}

fn collect_critical_files(
    mount_path: &str,
    files: &[CasFile],
    preferred_exe: Option<&str>,
) -> Result<(Option<String>, Vec<PackerCriticalFile>), FusionError> {
    let mount = |rel: &str| {
        if mount_path.is_empty() {
            rel.to_owned()
        } else {
            format!("{mount_path}/{rel}")
        }
    };
    let exes: Vec<(String, String)> = files
        .iter()
        .filter(|f| {
            Path::new(&f.path)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        })
        .map(|f| (f.path.clone(), mount(&f.path)))
        .collect();
    let main_exe_workspace = if let Some(pref) = preferred_exe {
        Some(pref.to_owned())
    } else if exes.len() == 1 {
        exes.first().map(|(_, ws)| ws.clone())
    } else {
        None
    };

    let mut critical = Vec::new();
    for file in files {
        if !is_loadable(&file.path) {
            continue;
        }
        let mounted = mount(&file.path);
        let role = if main_exe_workspace.as_deref().is_some_and(|exe| {
            exe.eq_ignore_ascii_case(&mounted) || exe.eq_ignore_ascii_case(&file.path)
        }) || Path::new(&file.path)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            CriticalFileRole::MainExecutable
        } else {
            CriticalFileRole::CoreLibrary
        };
        critical.push(PackerCriticalFile {
            path: file.path.clone(),
            role,
        });
    }
    Ok((
        main_exe_workspace.or_else(|| exes.into_iter().next().map(|(_, ws)| ws)),
        critical,
    ))
}

struct CleanVerifyTransport {
    source_dir: PathBuf,
    source_prefixes: Vec<String>,
    external_files: BTreeMap<String, PathBuf>,
    fallback: Option<Arc<dyn ArtifactTransport>>,
}

impl CleanVerifyTransport {
    fn resolve_source_path(&self, url: &str) -> Result<Option<PathBuf>, FusionError> {
        for prefix in &self.source_prefixes {
            if let Some(rel) = url.strip_prefix(prefix) {
                if rel.contains(['%', '?', '#', '\\']) {
                    return Err(invalid(
                        "Encoded paths are not allowed during verification.",
                    ));
                }
                let validated = fs_safety::validate_relative_path(rel)?;
                return Ok(Some(self.source_dir.join(validated)));
            }
        }
        Ok(None)
    }
}

#[async_trait]
impl ArtifactTransport for CleanVerifyTransport {
    async fn fetch(
        &self,
        url: &str,
        destination: &Path,
        limits: &TransferLimits,
        cancel: &Cancellation,
    ) -> Result<TransferReceipt, FusionError> {
        self.fetch_with_progress(url, destination, limits, cancel, None)
            .await
    }

    async fn fetch_with_progress(
        &self,
        url: &str,
        destination: &Path,
        limits: &TransferLimits,
        cancel: &Cancellation,
        progress: Option<Arc<dyn TransferProgressSink>>,
    ) -> Result<TransferReceipt, FusionError> {
        limits.validate()?;
        cancel.check()?;
        let local = if let Some(path) = self.resolve_source_path(url)? {
            Some(path)
        } else {
            self.external_files.get(url).cloned()
        };
        if let Some(source) = local {
            let _source_guard = fs_safety::guard(
                source
                    .parent()
                    .ok_or_else(|| invalid("Local source artifact has no parent."))?,
            )?;
            let input = fs_safety::open_read(&source)?;
            let size = input
                .metadata()
                .map_err(|e| io_error("Inspect local artifact", &source, e))?
                .len();
            if size > limits.max_bytes {
                return Err(FusionError::new(
                    ErrorCode::TransferLimitExceeded,
                    "Local file exceeds transfer limit.",
                ));
            }
            let _dest_guard = fs_safety::guard(
                destination
                    .parent()
                    .ok_or_else(|| invalid("Destination has no parent."))?,
            )?;
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                options.custom_flags(0x00200000);
            }
            let mut output = options
                .open(destination)
                .map_err(|e| io_error("Open verify transfer output", destination, e))?;
            let mut input = tokio::fs::File::from_std(input);
            let started = Instant::now();
            let mut total = 0u64;
            let mut buffer = [0u8; 64 * 1024];
            loop {
                cancel.check()?;
                if started.elapsed() > limits.timeout {
                    return Err(FusionError::new(
                        ErrorCode::TransferLimitExceeded,
                        "Local verify transfer timed out.",
                    ));
                }
                let count = input
                    .read(&mut buffer)
                    .await
                    .map_err(|e| io_error("Read local artifact", &source, e))?;
                if count == 0 {
                    break;
                }
                total += count as u64;
                if total > limits.max_bytes {
                    return Err(FusionError::new(
                        ErrorCode::TransferLimitExceeded,
                        "Local artifact grew beyond limit.",
                    ));
                }
                output
                    .write_all(&buffer[..count])
                    .map_err(|e| io_error("Write verify transfer output", destination, e))?;
            }
            output
                .flush()
                .map_err(|e| io_error("Flush verify transfer output", destination, e))?;
            return Ok(TransferReceipt {
                bytes: total,
                final_url: url.to_owned(),
            });
        }
        match &self.fallback {
            Some(transport) => {
                transport
                    .fetch_with_progress(url, destination, limits, cancel, progress)
                    .await
            }
            None => Err(FusionError::new(
                ErrorCode::Network,
                format!(
                    "Clean verification of external URL '{url}' requires --external-cache or --allow-network."
                ),
            )),
        }
    }
}

fn resolve_indexed_manifest_path(
    source_dir: &Path,
    entry: &super::schema::SourcePackageEntry,
) -> Result<(String, String), FusionError> {
    let immutable_rel = format!("manifests/{}-{}.json", entry.id, entry.manifest_blake3);
    if entry.manifest_url.contains(':') {
        let parsed = url::Url::parse(&entry.manifest_url)
            .map_err(|e| invalid(format!("Invalid manifest_url: {e}")))?;
        let base = if let Some(prefix) = entry.manifest_url.strip_suffix(&immutable_rel) {
            prefix.to_owned()
        } else if let Some((prefix, _)) = entry.manifest_url.rsplit_once("manifests/") {
            prefix.to_owned()
        } else {
            let mut root = parsed.clone();
            root.set_path("/");
            root.to_string()
        };
        let path_rel = if source_dir.join(&immutable_rel).is_file() {
            immutable_rel
        } else {
            entry
                .manifest_url
                .strip_prefix(&base)
                .map(str::to_owned)
                .unwrap_or(immutable_rel)
        };
        Ok((base, path_rel))
    } else {
        Ok((LOCAL_VERIFY_ROOT.to_owned(), entry.manifest_url.clone()))
    }
}

pub async fn verify_source_clean_install_async(
    options: CleanVerifyOptions,
    network_transport: Option<Arc<dyn ArtifactTransport>>,
) -> Result<CleanVerifyReport, FusionError> {
    let source_dir = std::path::absolute(&options.source_dir)
        .map_err(|e| io_error("Resolve source directory", &options.source_dir, e))?;
    let engine = PackerEngine::new();
    let audit = engine.verify(&source_dir)?;
    let index_bytes = fs::read(source_dir.join("source-index.json"))
        .map_err(|e| io_error("Read source-index.json", &source_dir, e))?;
    let index: SourceIndex = serde_json::from_slice(&index_bytes)
        .map_err(|e| invalid(format!("Invalid source-index.json: {e}")))?;

    let entry =
        match &options.game_id {
            Some(id) => index.packages.iter().find(|g| g.id == *id).ok_or_else(|| {
                invalid(format!("Package '{id}' not found in source-index.json."))
            })?,
            None => index
                .packages
                .first()
                .ok_or_else(|| invalid("source-index.json contains no packages."))?,
        };

    let (source_base, manifest_rel) = resolve_indexed_manifest_path(&source_dir, entry)?;
    let index_url = format!("{source_base}source-index.json");
    let manifest_bytes =
        fs::read(source_dir.join(fs_safety::validate_relative_path(&manifest_rel)?))
            .map_err(|e| io_error("Read manifest", &source_dir, e))?;
    let manifest = SchemaUpcaster::parse_game_manifest(
        std::str::from_utf8(&manifest_bytes)
            .map_err(|e| FusionError::new(ErrorCode::InvalidJson, e.to_string()))?,
    )?;

    let abs_cache_root = options
        .external_cache
        .as_ref()
        .map(|cache_root| {
            std::path::absolute(cache_root)
                .map_err(|e| io_error("Resolve external cache", cache_root, e))
        })
        .transpose()?;
    let mut external_files = BTreeMap::new();
    for layer in &manifest.layers {
        let (LayerSource::Remote { mirrors, archive }, Some(digest)) =
            (&layer.source, &layer.transport_digest)
        else {
            continue;
        };
        if digest.algorithm != DigestAlgorithm::Blake3 {
            continue;
        }
        let ext = match archive {
            ArchiveFormat::Raw => "bin",
            ArchiveFormat::Zip => "zip",
            ArchiveFormat::SevenZip => "7z",
        };
        let filename = format!("{}.{ext}", digest.value);
        let source_artifact = source_dir.join("artifacts").join(&filename);
        let local_copy = if source_artifact.is_file() {
            Some(source_artifact)
        } else if let Some(cache_root) = &abs_cache_root {
            let cached = cache_root.join(&filename);
            if cached.is_file()
                && hash_file(&cached, DigestAlgorithm::Blake3)
                    .is_ok_and(|actual| actual == digest.value)
            {
                Some(cached)
            } else {
                None
            }
        } else {
            None
        };
        let Some(candidate) = local_copy else {
            continue;
        };
        for mirror in mirrors {
            if mirror.starts_with("artifacts/") || mirror.starts_with(&source_base) {
                continue;
            }
            external_files
                .entry(mirror.clone())
                .or_insert_with(|| candidate.clone());
        }
    }

    let default_temp = std::env::temp_dir();
    let mut base_temp_root: Option<PathBuf> = None;
    if let Some(first_local) = options.local_bases.values().next() {
        let abs_local = std::path::absolute(first_local)
            .map_err(|e| io_error("Resolve local base directory", first_local, e))?;
        if !fs_safety::same_volume(&abs_local, &default_temp).unwrap_or(true) {
            if let Some(parent) = abs_local.parent() {
                if parent != source_dir && !parent.starts_with(&source_dir) {
                    let candidate = parent.join(fs_safety::unique_name(".fusion-cli-verify"));
                    if fs::create_dir(&candidate).is_ok() {
                        base_temp_root = Some(candidate);
                    }
                }
            }
        }
    }
    let root = match base_temp_root {
        Some(dir) => dir,
        None => {
            let dir = default_temp.join(fs_safety::unique_name("fusion-cli-verify"));
            fs::create_dir(&dir).map_err(|e| io_error("Create verify scratch dir", &dir, e))?;
            dir
        }
    };
    let _scratch_guard = TempDirGuard(&root);
    let library = root.join("library");
    let appdata = root.join("appdata");
    let local_appdata = root.join("localappdata");
    for path in [&library, &appdata, &local_appdata] {
        fs::create_dir(path).map_err(|e| io_error("Create verify dir", path, e))?;
    }

    let transport = Arc::new(CleanVerifyTransport {
        source_dir: source_dir.clone(),
        source_prefixes: vec![
            source_base.clone(),
            LOCAL_VERIFY_ROOT.to_owned(),
            format!("https://offline.fusion.invalid/{}/", index.source_info.id),
        ],
        external_files,
        fallback: if options.allow_network {
            Some(network_transport.unwrap_or_else(|| Arc::new(SecureHttpsTransport)))
        } else {
            None
        },
    });

    let store = RepositoryStore::open(&root.join("verify.sqlite"))
        .map_err(|e| FusionError::new(ErrorCode::Io, e))?;
    let storage = Arc::new(SqliteFusionStorage::new(Arc::new(Mutex::new(store))));
    let qid = QualifiedGameId {
        source_id: index.source_info.id.clone(),
        package_id: entry.id.clone(),
    };
    let service = FusionService::open(
        &library,
        storage.clone(),
        transport,
        Arc::new(NoProgress),
        ServiceEnvironment {
            appdata,
            local_appdata,
            display_width: 1920,
            display_height: 1080,
            refresh_rate: 60,
        },
    )?;
    service.source_add(&index_url).await?;
    service
        .game_set_options(&qid, GameOptions::default())
        .await?;
    let mut install_request = InstallRequest::default();
    for (layer_id, path) in &options.local_bases {
        let abs = std::path::absolute(path)
            .map_err(|e| io_error("Resolve local base directory", path, e))?;
        install_request
            .local_paths
            .insert(layer_id.clone(), abs.to_string_lossy().into_owned());
    }
    for (layer_id, path) in &options.user_files {
        let abs =
            std::path::absolute(path).map_err(|e| io_error("Resolve user file path", path, e))?;
        install_request
            .user_files
            .insert(layer_id.clone(), abs.to_string_lossy().into_owned());
    }
    install_request.raw_paths = options.raw_paths.clone();
    let progress = service.game_install(&qid, install_request).await?;
    if let Some(err) = progress.error {
        return Err(err);
    }
    if progress.status != "completed" {
        return Err(FusionError::new(
            ErrorCode::IntegrityViolation,
            "Clean verification install did not complete cleanly.",
        ));
    }
    let verify_result: Result<(String, Vec<String>), FusionError> = async {
        let state = service.game_get_state(&qid).await?;
        let snapshot_id = state.active_snapshot_id.ok_or_else(|| {
            FusionError::new(
                ErrorCode::IntegrityViolation,
                "Active workspace snapshot missing after clean install.",
            )
        })?;
        let active_row = storage.get_active_snapshot(&qid)?.ok_or_else(|| {
            FusionError::new(
                ErrorCode::IntegrityViolation,
                "Active snapshot row missing from SQLite storage.",
            )
        })?;
        let snapshot: WorkspaceSnapshot = serde_json::from_str(&active_row.snapshot_json)
            .map_err(|_| invalid("Invalid workspace snapshot JSON."))?;
        let lease = WorkspaceAssembler::open(&library, &qid)?
            .active()?
            .ok_or_else(|| invalid("Active workspace lease missing."))?;
        lease.verify_execution_contract()?;

        let mut rendered_configs = Vec::new();
        for tpl in &manifest.config_templates {
            let tpl_path = snapshot
                .workspace_root
                .join(fs_safety::validate_relative_path(&tpl.path)?);
            if !tpl_path.is_file() {
                return Err(FusionError::new(
                    ErrorCode::IntegrityViolation,
                    format!(
                        "Rendered config '{}' missing after clean install.",
                        tpl.path
                    ),
                ));
            }
            rendered_configs.push(tpl.path.clone());
        }
        Ok((snapshot_id, rendered_configs))
    }
    .await;
    let _ = service.game_remove(&qid).await;
    let (snapshot_id, rendered_configs) = verify_result?;

    Ok(CleanVerifyReport {
        source_id: index.source_info.id,
        game_id: entry.id.clone(),
        build_profile_id: options.build_profile,
        controls_profile_id: options.controls_profile,
        signature_verified: audit.signature_verified,
        manifests_verified: audit.manifests_verified,
        artifacts_verified: audit.artifacts_verified,
        clean_install_passed: true,
        snapshot_id,
        manifest_blake3: entry.manifest_blake3.clone(),
        rendered_configs,
    })
}

pub async fn test_source_async(
    options: TestSourceOptions,
    network_transport: Option<Arc<dyn ArtifactTransport>>,
) -> Result<TestSourceReport, FusionError> {
    let source_dir = std::path::absolute(&options.source_dir)
        .map_err(|e| io_error("Resolve source directory", &options.source_dir, e))?;
    let engine = PackerEngine::new();
    let audit = engine.verify(&source_dir)?;
    let index_bytes = fs::read(source_dir.join("source-index.json"))
        .map_err(|e| io_error("Read source-index.json", &source_dir, e))?;
    let index: SourceIndex = serde_json::from_slice(&index_bytes)
        .map_err(|e| invalid(format!("Invalid source-index.json: {e}")))?;

    let targets: Vec<&super::schema::SourcePackageEntry> = match &options.package_id {
        Some(id) => vec![index
            .packages
            .iter()
            .find(|entry| entry.id == *id)
            .ok_or_else(|| invalid(format!("Package '{id}' not found in source-index.json.")))?],
        None => {
            if index.packages.is_empty() {
                return Err(invalid("source-index.json contains no packages."));
            }
            index.packages.iter().collect()
        }
    };

    let mut parsed_targets = Vec::with_capacity(targets.len());
    for entry in &targets {
        let (_, manifest_rel) = resolve_indexed_manifest_path(&source_dir, entry)?;
        let manifest_bytes =
            fs::read(source_dir.join(fs_safety::validate_relative_path(&manifest_rel)?))
                .map_err(|e| io_error("Read manifest", &source_dir, e))?;
        let manifest = SchemaUpcaster::parse_game_manifest(
            std::str::from_utf8(&manifest_bytes)
                .map_err(|e| FusionError::new(ErrorCode::InvalidJson, e.to_string()))?,
        )?;
        parsed_targets.push((*entry, manifest));
    }

    let is_multi_package = parsed_targets.len() > 1;
    if is_multi_package {
        let all_layer_ids: BTreeSet<&str> = parsed_targets
            .iter()
            .flat_map(|(_, manifest)| manifest.layers.iter().map(|layer| layer.id.as_str()))
            .collect();
        for layer_id in options.local_bases.keys() {
            if !all_layer_ids.contains(layer_id.as_str()) {
                return Err(FusionError::new(
                    ErrorCode::UnknownAddon,
                    "Local base override references an unselected layer.",
                )
                .with_detail("layerId", layer_id));
            }
        }
        for layer_id in options.user_files.keys() {
            if !all_layer_ids.contains(layer_id.as_str()) {
                return Err(FusionError::new(
                    ErrorCode::UnknownAddon,
                    "User file override references an unselected layer.",
                )
                .with_detail("layerId", layer_id));
            }
        }
        for layer_id in options.raw_paths.keys() {
            if !all_layer_ids.contains(layer_id.as_str()) {
                return Err(FusionError::new(
                    ErrorCode::UnknownAddon,
                    "User file override references an unselected layer.",
                )
                .with_detail("layerId", layer_id));
            }
        }
    }

    let mut results = Vec::new();
    for (entry, manifest) in parsed_targets {
        let has_layer = |layer_id: &str| manifest.layers.iter().any(|layer| layer.id == layer_id);
        let scoped_local_bases = if is_multi_package {
            options
                .local_bases
                .iter()
                .filter(|(layer_id, _)| has_layer(layer_id))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        } else {
            options.local_bases.clone()
        };
        let scoped_user_files = if is_multi_package {
            options
                .user_files
                .iter()
                .filter(|(layer_id, _)| has_layer(layer_id))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        } else {
            options.user_files.clone()
        };
        let scoped_raw_paths = if is_multi_package {
            options
                .raw_paths
                .iter()
                .filter(|(layer_id, _)| has_layer(layer_id))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        } else {
            options.raw_paths.clone()
        };

        let report = verify_source_clean_install_async(
            CleanVerifyOptions {
                source_dir: source_dir.clone(),
                game_id: Some(entry.id.clone()),
                build_profile: options.build_profile.clone(),
                controls_profile: options.controls_profile.clone(),
                external_cache: options.external_cache.clone(),
                allow_network: options.allow_network,
                approve_env: options.approve_env.clone(),
                local_bases: scoped_local_bases,
                user_files: scoped_user_files,
                raw_paths: scoped_raw_paths,
            },
            network_transport.clone(),
        )
        .await?;
        results.push(report);
    }

    let packages_tested = targets.len();
    Ok(TestSourceReport {
        source_id: index.source_info.id,
        signature_verified: audit.signature_verified,
        manifests_verified: audit.manifests_verified,
        artifacts_verified: audit.artifacts_verified,
        packages_tested,
        profiles_tested: results.len(),
        all_passed: true,
        results,
    })
}

pub fn publish_github_pages(options: PublishOptions) -> Result<PublishReport, FusionError> {
    let source_dir = std::path::absolute(&options.source_dir)
        .map_err(|e| io_error("Resolve source directory", &options.source_dir, e))?;
    let out_dir = std::path::absolute(&options.out)
        .map_err(|e| io_error("Resolve site output directory", &options.out, e))?;
    if out_dir == source_dir || out_dir.starts_with(&source_dir) || source_dir.starts_with(&out_dir)
    {
        return Err(invalid(
            "Site output directory must be separate from source-dir.",
        ));
    }

    let parsed_url = https_url(&options.public_url)?;
    if parsed_url.query().is_some() || parsed_url.fragment().is_some() {
        return Err(FusionError::new(
            ErrorCode::InvalidUri,
            "Public Pages URL cannot contain query or fragment parameters.",
        ));
    }
    let mut base_url = parsed_url.to_string();
    if !base_url.ends_with('/') {
        base_url.push('/');
    }

    let engine = PackerEngine::new();
    let audit = engine.verify(&source_dir)?;
    if !audit.signature_verified {
        return Err(FusionError::new(
            ErrorCode::InvalidSourceSignature,
            "GitHub Pages publication requires a signed Source index.",
        ));
    }

    let index_bytes = fs::read(source_dir.join("source-index.json"))
        .map_err(|e| io_error("Read source-index.json", &source_dir, e))?;
    let index: SourceIndex = serde_json::from_slice(&index_bytes)
        .map_err(|e| invalid(format!("Invalid source-index.json: {e}")))?;

    // A Pages bundle cannot relocate signed absolute manifest URLs. Packing against a
    // different base also leaves locally hosted artifacts pointing outside this site.
    for entry in &index.packages {
        if entry.manifest_url.contains(':') {
            let expected = format!(
                "{base_url}manifests/{}-{}.json",
                entry.id, entry.manifest_blake3
            );
            if entry.manifest_url != expected {
                return Err(FusionError::new(
                    ErrorCode::InvalidUri,
                    format!("Package '{}' has a signed manifest URL outside this Pages layout. Set the recipe base_url to the publish --public-url and repack with the same signing key.", entry.id),
                ));
            }
        }
    }

    let parent = out_dir
        .parent()
        .ok_or_else(|| invalid("Site output directory must have a parent."))?;
    fs::create_dir_all(parent).map_err(|e| io_error("Create site parent", parent, e))?;
    let stage = parent.join(format!(".{}", fs_safety::unique_name("fusion-pages")));
    fs::create_dir(&stage).map_err(|e| io_error("Create Pages stage", &stage, e))?;
    let stage_guard = TempDirGuard(&stage);

    let mut written = Vec::new();
    fs_safety::atomic_write(&stage.join(".nojekyll"), b"")?;
    written.push(".nojekyll".to_owned());
    fs_safety::atomic_write(&stage.join("source-index.json"), &index_bytes)?;
    written.push("source-index.json".to_owned());

    struct PublishedCard {
        id: String,
        title: String,
        version: String,
        origins: Vec<String>,
        metadata: BTreeMap<String, Value>,
        preset_url: String,
    }
    let mut cards = Vec::new();
    let mut preset_links = BTreeMap::new();
    let public_index_url = format!("{base_url}source-index.json");
    let encoded_index: String =
        url::form_urlencoded::byte_serialize(public_index_url.as_bytes()).collect();

    for entry in &index.packages {
        let manifest_rel = if entry.manifest_url.contains(':') {
            let expected_hash_rel =
                format!("manifests/{}-{}.json", entry.id, entry.manifest_blake3);
            if source_dir.join(&expected_hash_rel).is_file() {
                expected_hash_rel
            } else {
                return Err(invalid(
                    "Published package manifest file missing beside source-index.json.",
                ));
            }
        } else {
            let _ = fs_safety::validate_relative_path(&entry.manifest_url)?;
            entry.manifest_url.clone()
        };
        let manifest_bytes = fs::read(source_dir.join(&manifest_rel))
            .map_err(|e| io_error("Read published manifest", &source_dir, e))?;
        if blake3::hash(&manifest_bytes).to_hex().as_str() != entry.manifest_blake3 {
            return Err(FusionError::new(
                ErrorCode::ManifestDigestMismatch,
                "Manifest digest differs from signed source-index.json.",
            ));
        }
        let dest_manifest = stage.join(&manifest_rel);
        if let Some(p) = dest_manifest.parent() {
            fs::create_dir_all(p).map_err(|e| io_error("Create manifest parent", p, e))?;
        }
        fs_safety::atomic_write(&dest_manifest, &manifest_bytes)?;
        written.push(manifest_rel.clone());

        let parsed_manifest = SchemaUpcaster::parse_game_manifest(
            std::str::from_utf8(&manifest_bytes)
                .map_err(|e| FusionError::new(ErrorCode::InvalidJson, e.to_string()))?,
        )?;
        for layer in &parsed_manifest.layers {
            if let LayerSource::Remote { mirrors, .. } = &layer.source {
                for mirror in mirrors {
                    let rel_str = if mirror.starts_with("artifacts/") {
                        Some(mirror.as_str())
                    } else {
                        mirror
                            .strip_prefix(&base_url)
                            .filter(|rel| rel.starts_with("artifacts/"))
                    };
                    if let Some(rel_str) = rel_str {
                        let rel_owned = rel_str.to_owned();
                        if written.contains(&rel_owned) {
                            continue;
                        }
                        let rel = fs_safety::validate_relative_path(rel_str)?;
                        let src_art = source_dir.join(&rel);
                        let dst_art = stage.join(&rel);
                        if let Some(p) = dst_art.parent() {
                            fs::create_dir_all(p)
                                .map_err(|e| io_error("Create artifact dir", p, e))?;
                        }
                        fs_safety::atomic_copy_file(&src_art, &dst_art)?;
                        written.push(rel_owned);
                    }
                }
            }
        }

        let mut origins = Vec::new();
        for layer in &parsed_manifest.layers {
            match &layer.source {
                LayerSource::LocalLocator { .. } => origins.push("Local Game Install".into()),
                LayerSource::UserProvided { .. } => origins.push("User Provided".into()),
                LayerSource::Remote { mirrors, .. } => {
                    let source_hosted = mirrors.iter().any(|mirror| {
                        mirror.starts_with("artifacts/")
                            || mirror
                                .strip_prefix(&base_url)
                                .is_some_and(|rel| rel.starts_with("artifacts/"))
                    });
                    origins.push(
                        if source_hosted {
                            "Source Hosted"
                        } else {
                            "Pinned External HTTPS"
                        }
                        .into(),
                    );
                }
            }
        }
        origins.sort();
        origins.dedup();
        let encoded_id: String =
            url::form_urlencoded::byte_serialize(entry.id.as_bytes()).collect();
        let preset_url = format!("fusion://preset?source={encoded_index}&package={encoded_id}");
        preset_links.insert(entry.id.clone(), preset_url.clone());

        let mut metadata = entry.metadata.clone();
        for (k, v) in parsed_manifest.metadata {
            metadata.insert(k, v);
        }
        cards.push(PublishedCard {
            id: entry.id.clone(),
            title: entry.title.clone(),
            version: entry.version.clone(),
            origins,
            metadata,
            preset_url,
        });
    }

    let deep_link_url = format!("fusion://source/add?url={encoded_index}");
    let site_title = options
        .title
        .unwrap_or_else(|| index.source_info.name.clone());
    let key_preview = index
        .source_info
        .public_key
        .as_deref()
        .unwrap_or("unsigned");
    let maintainer = index
        .source_info
        .maintainer
        .as_deref()
        .unwrap_or("Community Author");

    let mut cards_html = String::new();
    for card in &cards {
        let mut badges_vec = card.origins.clone();
        if let Some(cat) = card.metadata.get("category").and_then(Value::as_str) {
            badges_vec.push(cat.to_owned());
        }
        if let Some(lic) = card.metadata.get("license").and_then(Value::as_str) {
            badges_vec.push(lic.to_owned());
        }
        if let Some(tags) = card.metadata.get("tags").and_then(Value::as_array) {
            for tag in tags.iter().filter_map(Value::as_str) {
                badges_vec.push(format!("#{tag}"));
            }
        }
        let badges: String = badges_vec
            .iter()
            .map(|o| format!("<span class=\"badge\">{}</span>", escape_html(o)))
            .collect::<Vec<_>>()
            .join(" ");
        let summary_line = card
            .metadata
            .get("summary")
            .and_then(Value::as_str)
            .map(|summary| format!("<p class=\"meta\">{}</p>", escape_html(summary)))
            .unwrap_or_default();
        cards_html.push_str(&format!(
            "<article class=\"card\"><div class=\"card-head\"><h3>{}</h3><span class=\"ver\">v{}</span></div><p class=\"id\">{}</p>{}<div class=\"badges\">{}</div><a class=\"card-cta\" href=\"{}\">Open package in Fusion</a></article>\n",
            escape_html(&card.title),
            escape_html(&card.version),
            escape_html(&card.id),
            summary_line,
            badges,
            escape_html(&card.preset_url)
        ));
    }

    let html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title} — Fusion Source</title>\n<style>\n:root{{color-scheme:dark;--bg:#070808;--panel:rgba(255,255,255,0.04);--line:rgba(255,255,255,0.12);--text:#f6f7f2;--muted:rgba(236,240,235,0.68);--accent:#69e68f;}}\n*{{box-sizing:border-box;}}body{{margin:0;background:var(--bg);color:var(--text);font-family:Inter,system-ui,-apple-system,sans-serif;line-height:1.5;padding:40px 20px;}}\n.wrap{{max-width:860px;margin:0 auto;}}.hero{{border:1px solid var(--line);background:var(--panel);border-radius:18px;padding:28px;margin-bottom:24px;}}\nh1{{margin:0 0 8px;font-size:28px;}}.sub{{color:var(--muted);margin:0 0 20px;}}\n.cta{{display:inline-block;background:var(--accent);color:#06120a;font-weight:700;text-decoration:none;padding:12px 20px;border-radius:10px;margin-right:12px;}}\n.code{{display:block;margin-top:16px;padding:12px;border-radius:10px;border:1px solid var(--line);background:#0c0f0e;font-family:ui-monospace,Consolas,monospace;font-size:13px;word-break:break-all;color:#d6f5df;}}\n.key{{margin-top:10px;font-size:12px;color:var(--muted);word-break:break-all;}}\n.grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:16px;}}\n.card{{border:1px solid var(--line);background:var(--panel);border-radius:14px;padding:18px;}}\n.card-head{{display:flex;justify-content:space-between;align-items:baseline;gap:8px;}}h3{{margin:0;font-size:18px;}}.ver{{color:var(--accent);font-family:ui-monospace,monospace;font-size:13px;}}\n.id,.meta{{color:var(--muted);font-size:13px;margin:6px 0;}}.badges{{display:flex;flex-wrap:wrap;gap:6px;margin-top:10px;}}\n.badge{{border:1px solid var(--line);border-radius:999px;padding:3px 10px;font-size:12px;color:var(--muted);}}\n.card-cta{{display:inline-block;margin-top:12px;color:var(--accent);font-size:13px;font-weight:600;text-decoration:none;border-bottom:1px solid rgba(105,230,143,0.4);}}\n</style>\n</head>\n<body>\n<main class=\"wrap\">\n<section class=\"hero\">\n<h1>{title}</h1>\n<p class=\"sub\">Source ID: <code>{source_id}</code> · Author: {maintainer} · Ed25519 Signed</p>\n<a class=\"cta\" href=\"{deep_link}\">Open in Fusion Launcher</a>\n<code class=\"code\">{index_url}</code>\n<p class=\"key\">Publisher Ed25519 Public Key: <code>{pub_key}</code></p>\n</section>\n<section class=\"grid\">\n{cards}\n</section>\n</main>\n</body>\n</html>\n",
        title = escape_html(&site_title),
        source_id = escape_html(&index.source_info.id),
        maintainer = escape_html(maintainer),
        deep_link = escape_html(&deep_link_url),
        index_url = escape_html(&public_index_url),
        pub_key = escape_html(key_preview),
        cards = cards_html,
    );
    fs_safety::atomic_write(&stage.join("index.html"), html.as_bytes())?;
    written.push("index.html".to_owned());

    for rel in &written {
        if rel.ends_with(".pem")
            || rel.ends_with(".artifacts.json")
            || rel.contains(".fusion-packer")
        {
            return Err(FusionError::new(
                ErrorCode::InvalidPath,
                format!("Forbidden private file '{rel}' attempted publication."),
            ));
        }
    }

    if out_dir.exists() {
        fs_safety::safe_remove_tree(&out_dir)?;
    }
    fs::rename(&stage, &out_dir).map_err(|e| io_error("Publish Pages directory", &out_dir, e))?;
    stage_guard.disarm();

    let count = cards.len();
    Ok(PublishReport {
        source_id: index.source_info.id,
        site_dir: out_dir,
        public_index_url,
        deep_link_url,
        games_published: count,
        packages_published: count,
        preset_links,
        signature_verified: audit.signature_verified,
        files_written: written,
    })
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

struct StagedFileGuard<'a>(&'a Path);
impl<'a> StagedFileGuard<'a> {
    fn disarm(self) {
        std::mem::forget(self);
    }
}
impl Drop for StagedFileGuard<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0);
    }
}

struct TempDirGuard<'a>(&'a Path);
impl<'a> TempDirGuard<'a> {
    fn disarm(self) {
        std::mem::forget(self);
    }
}
impl Drop for TempDirGuard<'_> {
    fn drop(&mut self) {
        let _ = fs_safety::safe_remove_tree(self.0);
    }
}

pub fn run_async<T>(
    fut: impl std::future::Future<Output = Result<T, FusionError>>,
) -> Result<T, FusionError> {
    let rt = tokio::runtime::Runtime::new().map_err(|e| {
        FusionError::new(
            ErrorCode::Io,
            format!("Failed to create Tokio runtime: {e}"),
        )
    })?;
    rt.block_on(fut)
}
