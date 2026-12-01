#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheckItem {
    pub id: String,
    pub label: String,
    pub status: String,
    pub message: Option<String>,
    pub action: Option<String>,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    pub generated_at: String,
    pub library_root: String,
    pub sources: Vec<HealthCheckItem>,
    pub installations: Vec<HealthCheckItem>,
    pub storage: Vec<HealthCheckItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsPaths {
    pub data_dir: String,
    pub log_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsBundle {
    pub generated_at: String,
    pub app_version: String,
    pub os: String,
    pub data_dir: String,
    pub library_root: String,
    pub log_path: String,
    pub health: HealthReport,
    pub logs: Vec<String>,
}

#[tauri::command]
pub fn open_logs_folder(state: State<'_, AppState>) -> Result<(), String> {
    open_path(&logging::log_dir(&state.data_dir))
}

#[tauri::command]
pub async fn run_health_check(state: State<'_, AppState>) -> Result<HealthReport, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || build_health_report(&state))
        .await
        .map_err(|error| format!("Health check task failed: {error}"))?
}

#[tauri::command]
pub fn get_diagnostics_paths(state: State<'_, AppState>) -> DiagnosticsPaths {
    DiagnosticsPaths {
        data_dir: state.data_dir.to_string_lossy().to_string(),
        log_path: logging::log_file_path(&state.data_dir)
            .to_string_lossy()
            .to_string(),
    }
}

#[tauri::command]
pub async fn get_diagnostics_bundle(
    state: State<'_, AppState>,
) -> Result<DiagnosticsBundle, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || build_diagnostics_bundle(&state))
        .await
        .map_err(|error| format!("Diagnostics task failed: {error}"))?
}

fn build_health_report(state: &AppState) -> Result<HealthReport, String> {
    let library_root = library_root_for_app_state(state);
    let fusion = SqliteFusionStorage::new(std::sync::Arc::clone(&state.store));
    let connected_sources = fusion.list_sources().map_err(|err| err.message)?;
    let catalog = fusion.list_catalog().map_err(|err| err.message)?;
    let installations_records = fusion.list_installations().map_err(|err| err.message)?;

    let sources = connected_sources
        .into_iter()
        .map(|source| {
            let source_id = source.index.source_info.id;
            let game_count = catalog
                .iter()
                .filter(|entry| entry.source_id == source_id)
                .count();
            HealthCheckItem {
                id: format!("source:{source_id}"),
                label: source.index.source_info.name,
                status: "ready".to_string(),
                message: Some(format!("{game_count} package(s) · {}", source.url)),
                action: None,
                path: Some(source.url),
            }
        })
        .collect();

    let installations = installations_records
        .into_iter()
        .map(|record| {
            let ready = record.active_snapshot_id.is_some() && record.status != "staging";
            HealthCheckItem {
                id: format!("install:{}::{}", record.game.source_id, record.game.package_id),
                label: format!("{} ({})", record.game.package_id, record.game.source_id),
                status: if ready { "ready" } else { "missing" }.to_string(),
                message: Some(format!(
                    "v{} · {}",
                    record.active_version.as_deref().unwrap_or("unactivated"),
                    record.status
                )),
                action: None,
                path: record
                    .external_workspace_root
                    .or(record.library_root),
            }
        })
        .collect();

    let library_exists = library_root.is_dir();
    let log_path = logging::log_file_path(&state.data_dir);
    let storage = vec![
        HealthCheckItem {
            id: "storage:library-root".to_string(),
            label: "Library root".to_string(),
            status: if library_exists { "ready" } else { "missing" }.to_string(),
            message: Some(if library_exists {
                "Directory is accessible.".to_string()
            } else {
                "Library directory has not been created yet.".to_string()
            }),
            action: None,
            path: Some(library_root.to_string_lossy().to_string()),
        },
        HealthCheckItem {
            id: "storage:logs".to_string(),
            label: "Diagnostics logs".to_string(),
            status: if log_path.exists() { "ready" } else { "missing" }.to_string(),
            message: Some("JSON event log location.".to_string()),
            action: Some("openLogs".to_string()),
            path: Some(log_path.to_string_lossy().to_string()),
        },
    ];

    Ok(HealthReport {
        generated_at: Utc::now().to_rfc3339(),
        library_root: library_root.to_string_lossy().to_string(),
        sources,
        installations,
        storage,
    })
}

fn build_diagnostics_bundle(state: &AppState) -> Result<DiagnosticsBundle, String> {
    let health = build_health_report(state)?;
    let log_path = logging::log_file_path(&state.data_dir);
    Ok(DiagnosticsBundle {
        generated_at: Utc::now().to_rfc3339(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        data_dir: state.data_dir.to_string_lossy().to_string(),
        library_root: library_root_for_app_state(state).to_string_lossy().to_string(),
        log_path: log_path.to_string_lossy().to_string(),
        health,
        logs: logging::tail_log(&state.data_dir, 500),
    })
}
