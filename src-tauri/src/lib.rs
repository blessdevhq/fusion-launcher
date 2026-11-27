use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tauri::{Emitter, Manager};

mod app_update;
mod commands;
pub mod deep_link;
pub use fusion_source_core as fusion_source;
pub(crate) use fusion_source_core::{net, storage, torrent_engine};
mod libtorrent_engine;
mod local_sources;
mod logging;
#[cfg(windows)]
mod windows_sidecar;

use storage::RepositoryStore;

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<Mutex<RepositoryStore>>,
    /// Roaming AppData: SQLite DB, logs, and config live here.
    pub data_dir: PathBuf,
    /// Default root for large managed Fusion Content (`AppData\Local` unless
    /// overridden by the `library_root` config key).
    pub local_data_dir: PathBuf,
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|error| setup_error(error.to_string()))?;
            std::fs::create_dir_all(&data_dir).map_err(|error| setup_error(error.to_string()))?;
            let local_data_dir = app
                .path()
                .app_local_data_dir()
                .map_err(|error| setup_error(error.to_string()))?;
            std::fs::create_dir_all(&local_data_dir)
                .map_err(|error| setup_error(error.to_string()))?;
            let database_path = prepare_database_path(&data_dir).map_err(setup_error)?;
            logging::initialize(&data_dir);
            let repository_store = RepositoryStore::open(&database_path).map_err(setup_error)?;
            let store = Arc::new(Mutex::new(repository_store));

            let app_state = AppState {
                store,
                data_dir,
                local_data_dir,
            };
            app.manage(app_state.clone());
            app.manage(
                commands::fusion_source::FusionBridge::new(app.handle(), &app_state)
                    .map_err(|error| setup_error(error.to_string()))?,
            );

            #[cfg(windows)]
            let _ = deep_link::register_windows_protocol();

            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                for arg in std::env::args().skip(1) {
                    if arg.starts_with("fusion://") || arg.starts_with("fusion:") {
                        if let Ok(action) = deep_link::parse_deep_link(&arg) {
                            let _ = app_handle.emit("fusion:deep-link", action);
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::fusion_source::fusion_source_preview,
            commands::fusion_source::fusion_source_preview_local,
            commands::fusion_source::fusion_source_add_local,
            commands::fusion_source::fusion_source_add,
            commands::fusion_source::fusion_source_list,
            commands::fusion_source::fusion_source_refresh,
            commands::fusion_source::fusion_source_remove,
            commands::fusion_source::fusion_source_list_catalog,
            commands::fusion_source::fusion_game_get_state,
            commands::fusion_source::fusion_game_list_save_snapshots,
            commands::fusion_source::fusion_game_create_save_snapshot,
            commands::fusion_source::fusion_game_restore_save_snapshot,
            commands::fusion_source::fusion_game_set_options,
            commands::fusion_source::fusion_game_install,
            commands::fusion_source::fusion_game_update,
            commands::fusion_source::fusion_game_cancel,
            commands::fusion_source::fusion_game_rollback,
            commands::fusion_source::fusion_game_launch,
            commands::fusion_source::fusion_game_remove,
            commands::fusion_source::fusion_game_trust_executable,
            commands::fusion_source::fusion_crash_preview,
            commands::fusion_source::fusion_crash_send,
            commands::fusion_source::fusion_crash_discard,
            commands::parse_deep_link,
            commands::register_deep_link_protocol,
            commands::get_library_root,
            commands::set_library_root,
            commands::open_logs_folder,
            commands::run_health_check,
            commands::get_diagnostics_paths,
            commands::get_diagnostics_bundle,
            app_update::check_app_update,
            app_update::install_app_update
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Fusion Launcher");
}

pub fn run_package_smoke() -> Result<(), String> {
    let data_dir = std::env::var_os("FUSION_LAUNCHER_PACKAGE_SMOKE_DATA_DIR")
        .or_else(|| std::env::var_os("RETROHYDRA_PACKAGE_SMOKE_DATA_DIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("fusion-launcher-package-smoke"));
    commands::run_package_smoke(&data_dir)
}

fn prepare_database_path(data_dir: &Path) -> Result<PathBuf, String> {
    let current = data_dir.join("fusion-launcher.db");
    if current.exists() {
        return Ok(current);
    }

    for legacy in legacy_database_candidates(data_dir) {
        if legacy.exists() {
            std::fs::copy(&legacy, &current).map_err(|error| {
                format!(
                    "Failed to migrate legacy database from {} to {}: {error}",
                    legacy.display(),
                    current.display()
                )
            })?;
            return Ok(current);
        }
    }

    Ok(current)
}

fn legacy_database_candidates(data_dir: &Path) -> Vec<PathBuf> {
    let mut candidates = vec![data_dir.join("retrohydra.db")];
    if let Some(parent) = data_dir.parent() {
        candidates.push(parent.join("app.retrohydra.launcher").join("retrohydra.db"));
        candidates.push(parent.join("RetroHydra").join("retrohydra.db"));
    }
    candidates
}

fn setup_error(message: String) -> std::io::Error {
    std::io::Error::other(message)
}

#[cfg(test)]
mod tests {
    use super::prepare_database_path;

    #[test]
    fn migrates_legacy_database_in_current_data_dir() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("retrohydra.db"), b"legacy").unwrap();

        let path = prepare_database_path(dir.path()).unwrap();

        assert_eq!(path, dir.path().join("fusion-launcher.db"));
        assert_eq!(std::fs::read(path).unwrap(), b"legacy");
    }

    #[test]
    fn keeps_existing_fusion_launcher_database() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fusion-launcher.db"), b"current").unwrap();
        std::fs::write(dir.path().join("retrohydra.db"), b"legacy").unwrap();

        let path = prepare_database_path(dir.path()).unwrap();

        assert_eq!(path, dir.path().join("fusion-launcher.db"));
        assert_eq!(std::fs::read(path).unwrap(), b"current");
    }
}
