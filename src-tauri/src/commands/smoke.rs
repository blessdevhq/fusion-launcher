pub(crate) fn run_package_smoke(data_dir: &Path) -> Result<(), String> {
    use std::sync::{Arc, Mutex};

    fs::create_dir_all(data_dir)
        .map_err(|error| format!("Failed to create package smoke data dir: {error}"))?;
    let db_path = data_dir.join("fusion-launcher.db");
    let store = Arc::new(Mutex::new(RepositoryStore::open(&db_path)?));

    // Verify Fusion SQLite storage + offline Fusion Source v1.0 packer/installer lifecycle.
    let input_dir = data_dir.join("smoke-input");
    fs::create_dir_all(&input_dir)
        .map_err(|error| format!("Failed to create package smoke input dir: {error}"))?;
    let exe_bytes = b"fusion-package-smoke-executable";
    fs::write(input_dir.join("main.exe"), exe_bytes)
        .map_err(|error| format!("Failed to write smoke executable: {error}"))?;
    let exe_hash = blake3::hash(exe_bytes).to_hex().to_string();

    let recipe_path = data_dir.join("smoke-recipe.json");
    let recipe = serde_json::json!({
        "source_info": { "id": "package-smoke", "name": "Package Smoke Source" },
        "base_url": "https://offline.fusion.invalid/package-smoke/",
        "games": [{
            "id": "smoke-demo",
            "title": "Package Smoke Demo",
            "version": "1.0.0",
            "layers": [{
                "id": "runtime",
                "kind": "runtime",
                "local_path": "smoke-input",
                "mount_path": "runtime",
                "critical_files": [{ "path": "main.exe", "role": "main_executable" }]
            }],
            "runtime": { "layer_id": "runtime", "executable": "runtime/main.exe" }
        }]
    });
    fs::write(
        &recipe_path,
        serde_json::to_vec(&recipe).map_err(|error| format!("Serialize smoke recipe: {error}"))?,
    )
    .map_err(|error| format!("Failed to write smoke recipe: {error}"))?;

    let source_dir = data_dir.join("smoke-source");
    crate::fusion_source::packer::PackerEngine::new()
        .build_file(&recipe_path, &source_dir)
        .map_err(|error| format!("Package smoke packer failed: {}", error.message))?;

    let library_root = data_dir.join("library");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("Failed to create package smoke Tokio runtime: {error}"))?;
    runtime.block_on(async {
        let offline = crate::fusion_source::offline::OfflineLibrary::open(
            &source_dir,
            &library_root,
            "smoke-demo",
        )
        .await
        .map_err(|error| format!("Open offline library: {}", error.message))?;
        offline
            .install()
            .await
            .map_err(|error| format!("Install offline smoke game: {}", error.message))?;
        offline
            .trust("runtime/main.exe", &exe_hash)
            .await
            .map_err(|error| format!("Trust smoke executable: {}", error.message))?;
        let game_state = offline
            .state()
            .await
            .map_err(|error| format!("Inspect smoke game state: {}", error.message))?;
        if !game_state.installed || !game_state.ready {
            return Err(format!(
                "Package smoke installation did not become ready (installed={}, ready={}).",
                game_state.installed, game_state.ready
            ));
        }
        Ok::<(), String>(())
    })?;

    drop(store);
    let reopened = Arc::new(Mutex::new(RepositoryStore::open(&db_path)?));
    let fusion_storage = SqliteFusionStorage::new(reopened);
    let _sources = fusion_storage
        .list_sources()
        .map_err(|error| format!("Read persisted Fusion sources: {}", error.message))?;
    Ok(())
}
