use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Utc;
use serde::Serialize;
use tauri::State;

use crate::fusion_source::service::FusionStorage;
use crate::logging;
use crate::storage::fusion_source::SqliteFusionStorage;
use crate::storage::RepositoryStore;
use crate::AppState;

pub mod fusion_source;
pub mod fusion_studio;
pub mod steam_metadata;
pub mod studio_github;
pub mod studio_recipe_editor;

include!("settings.rs");
include!("diagnostics.rs");
include!("smoke.rs");

pub(super) fn lock_store<'a>(
    state: &'a State<'_, AppState>,
) -> Result<std::sync::MutexGuard<'a, RepositoryStore>, String> {
    lock_app_store(state)
}

pub(super) fn lock_app_store(
    state: &AppState,
) -> Result<std::sync::MutexGuard<'_, RepositoryStore>, String> {
    state
        .store
        .lock()
        .map_err(|_| "Repository store lock is poisoned.".to_string())
}

pub(super) fn library_root_for_app_state(state: &AppState) -> PathBuf {
    lock_app_store(state)
        .ok()
        .and_then(|store| store.get_config("library_root").ok().flatten())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.local_data_dir.clone())
}

pub(super) fn open_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }
    #[cfg(windows)]
    {
        Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|error| format!("Failed to open {}: {error}", path.display()))?;
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|error| format!("Failed to open {}: {error}", path.display()))?;
    }
    Ok(())
}

#[tauri::command]
pub fn parse_deep_link(uri: String) -> Result<crate::deep_link::DeepLinkAction, String> {
    crate::deep_link::parse_deep_link(&uri)
}

#[tauri::command]
pub fn take_pending_deep_links(
    limit: usize,
    pending: State<'_, crate::deep_link::PendingDeepLinks>,
) -> Vec<crate::deep_link::DeepLinkAction> {
    pending.take(limit)
}

#[tauri::command]
pub fn register_deep_link_protocol() -> Result<(), String> {
    crate::deep_link::register_windows_protocol()
}

#[cfg(test)]
mod tests {
    #[test]
    fn package_smoke_runs_fusion_source_lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        super::run_package_smoke(dir.path()).unwrap();
    }
}
