use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;

use crate::adapters::Cancellation;
use crate::cas::validate_hash;
use crate::errors::{ErrorCode, FusionError};
use crate::fs_safety;
use crate::layers::LayerInput;
use crate::schema::{CriticalFileSpec, LocalLocatorSpec, LocalStore};

struct CancelHashOnDrop(Cancellation);
impl Drop for CancelHashOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

#[async_trait]
pub trait StorefrontInventory: Send + Sync {
    /// Read-only inventory integration. Never grants write authority over any
    /// candidate root and never starts the storefront or installs a game.
    async fn candidates(
        &self,
        store: LocalStore,
        app_id: Option<&str>,
        cancel: &Cancellation,
    ) -> Result<Vec<PathBuf>, FusionError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocatedBase {
    pub root: PathBuf,
    pub volume_id: String,
    pub library_volume_id: String,
    pub key_digests: BTreeMap<String, String>,
}

impl LocatedBase {
    pub fn layer_input(&self) -> LayerInput {
        LayerInput::LocalDirectory {
            root: self.root.clone(),
            key_digests: self.key_digests.clone(),
        }
    }
}

pub struct LocalLocatorResolver {
    inventory: Option<Arc<dyn StorefrontInventory>>,
    extra_candidates: Vec<PathBuf>,
}

impl Default for LocalLocatorResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalLocatorResolver {
    pub fn new() -> Self {
        Self {
            inventory: None,
            extra_candidates: Vec::new(),
        }
    }
    pub fn with_inventory(mut self, inventory: Arc<dyn StorefrontInventory>) -> Self {
        self.inventory = Some(inventory);
        self
    }
    pub fn with_candidates(mut self, candidates: impl IntoIterator<Item = PathBuf>) -> Self {
        self.extra_candidates.extend(candidates);
        self
    }

    pub fn candidate_has_key_files(root: &Path, keys: &[CriticalFileSpec]) -> bool {
        if keys.is_empty() || fs_safety::guard(root).is_err() {
            return false;
        }
        keys.iter().all(|key| {
            let Ok(relative) = fs_safety::validate_relative_path(&key.path) else {
                return false;
            };
            let path = root.join(relative);
            let Some(parent) = path.parent() else {
                return false;
            };
            if fs_safety::guard(parent).is_err() {
                return false;
            }
            std::fs::symlink_metadata(&path).ok().is_some_and(|meta| {
                fs_safety::check_metadata(&meta, &path).is_ok() && meta.is_file()
            })
        })
    }

    pub async fn resolve(
        &self,
        locator: &LocalLocatorSpec,
        library_root: &Path,
        cancel: &Cancellation,
    ) -> Result<LocatedBase, FusionError> {
        cancel.check()?;
        if locator.key_files.is_empty() {
            return Err(FusionError::new(
                ErrorCode::InvalidManifest,
                "Local discovery requires a critical key-file inventory.",
            ));
        }
        let _library = fs_safety::guard(library_root)?;
        let library_volume_id = fs_safety::file_identity(library_root)?.volume.to_string();
        let mut candidates = self.extra_candidates.clone();
        candidates.extend(locator.path_hints.iter().map(PathBuf::from));
        if let Some(inventory) = &self.inventory {
            candidates.extend(
                inventory
                    .candidates(locator.store, locator.app_id.as_deref(), cancel)
                    .await?,
            );
        }
        let mut seen = BTreeSet::new();
        let mut failures = 0usize;
        for candidate in candidates {
            cancel.check()?;
            if !seen.insert(candidate.to_string_lossy().to_ascii_lowercase()) {
                continue;
            }
            let keys = locator.key_files.clone();
            let match_by_path_only = locator.match_by_path_only;
            let cancellation = cancel.clone();
            let library_volume = library_volume_id.clone();
            let abort = Cancellation::default();
            let abort_guard = CancelHashOnDrop(abort.clone());
            let result =
                tokio::task::spawn_blocking(move || -> Result<LocatedBase, FusionError> {
                    let _root = fs_safety::guard(&candidate)?;
                    let mut key_digests = BTreeMap::new();
                    for key in &keys {
                        cancellation.check()?;
                        abort.check()?;
                        let relative = fs_safety::validate_relative_path(&key.path)?;
                        validate_hash(&key.blake3)?;
                        let path = candidate.join(relative);
                        let mut file = fs_safety::open_read(&path)?;
                        let mut hash = blake3::Hasher::new();
                        let mut buffer = [0u8; 64 * 1024];
                        loop {
                            cancellation.check()?;
                            abort.check()?;
                            let size = file.read(&mut buffer).map_err(|error| {
                                fs_safety::io_error("Verify local installation", &path, error)
                            })?;
                            if size == 0 {
                                break;
                            }
                            hash.update(&buffer[..size]);
                        }
                        let actual = hash.finalize().to_hex().to_string();
                        if !match_by_path_only && !actual.eq_ignore_ascii_case(&key.blake3) {
                            return Err(FusionError::new(
                                ErrorCode::LocalBaseModified,
                                "The local installation's key-file digest changed.",
                            ));
                        }
                        if match_by_path_only {
                            key_digests.insert(key.path.to_lowercase(), actual);
                        }
                    }
                    Ok(LocatedBase {
                        volume_id: fs_safety::file_identity(&candidate)?.volume.to_string(),
                        root: candidate,
                        library_volume_id: library_volume,
                        key_digests,
                    })
                })
                .await
                .map_err(|_| {
                    FusionError::new(
                        ErrorCode::Io,
                        "The local installation verification worker failed.",
                    )
                })?;
            drop(abort_guard);
            match result {
                Ok(found) => return Ok(found),
                Err(error) if error.code == ErrorCode::Cancelled => return Err(error),
                Err(_) => {
                    failures += 1;
                }
            }
        }
        Err(FusionError::new(
            ErrorCode::LocalBaseModified,
            "No discovered local installation matches the required key files.",
        )
        .with_detail("candidatesRejected", failures))
    }
}
