//! Facade tests cross the real SQLite, resolver, CAS and workspace boundaries.
//! Payloads stay local and no commercial content, provider or emulator is used.

use super::adapters::{ArtifactTransport, Cancellation, TransferLimits, TransferReceipt};
use super::canonical::QualifiedGameId;
use super::dto::{GameOptions, InstallRequest, OperationProgress};
use super::errors::{ErrorCode, FusionError};
use super::service::{FusionService, FusionStorage, ProgressSink, ServiceEnvironment};
use super::telemetry::{CrashOutcome, CrashReportBuilder, TelemetrySanitizer};
use super::workspace::WorkspaceSnapshot;
use crate::storage::{fusion_source::SqliteFusionStorage, RepositoryStore};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

const INDEX: &str = "https://example.com/source/index.json";
const MANIFEST: &str = "https://example.com/source/game.json";
const RUNTIME_ONE: &[u8] = b"fixture runtime version one";
const RUNTIME_TWO: &[u8] = b"fixture runtime version two";

#[tokio::test]
async fn manual_backup_copies_current_detached_save_offline_without_switching_version() {
    let f = fixture();
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    let original = active(&f);
    let save = original.workspace_root.join("saves/progress.dat");
    fs::remove_file(&save).unwrap();
    fs::write(&save, b"latest detached save").unwrap();
    f.transport.calls.lock().unwrap().clear();

    let operation = f.service.game_create_save_snapshot(&f.game).await.unwrap();
    assert_eq!(operation.status, "completed");
    let inventory = FusionService::game_list_save_snapshots(&*f.storage, &f.game).unwrap();
    assert_eq!(inventory.snapshots.len(), 1);
    let id = &inventory.snapshots[0].id;
    let backup = f.service.library_root().join(format!(
        ".fusion-source/persistence/{}/{}/snapshots/{id}/workspace/saves/progress.dat",
        f.game.source_id, f.game.package_id
    ));
    assert_eq!(fs::read(backup).unwrap(), b"latest detached save");
    assert_eq!(active(&f).id, original.id);
    assert_eq!(fs::read(save).unwrap(), b"latest detached save");
    assert_eq!(
        fs::read(&original.persistence.bindings[0].persistent_path).unwrap(),
        b"initial save",
        "creating a backup must not overwrite the existing persistent slot"
    );
    assert!(f.transport.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn manual_backup_survives_missing_runtime_cache_without_enabling_launch() {
    use super::cas::CasStore;
    use super::layers::LayerInput;
    use super::workspace::WorkspaceAssembler;

    let f = fixture();
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    let original = active(&f);
    let LayerInput::Cas { digest, .. } = &original.inputs["runtime"] else {
        panic!("fixture runtime must live in CAS");
    };
    let cas = CasStore::open(f.service.library_root()).unwrap();
    let runtime = cas.get(digest).unwrap();
    fs::rename(
        runtime.root.parent().unwrap(),
        f._temporary.path().join("unavailable-runtime-cache"),
    )
    .unwrap();

    let workspace = WorkspaceAssembler::open(f.service.library_root(), &f.game).unwrap();
    assert!(
        workspace.active().is_err(),
        "launch lease still requires CAS"
    );
    let result = f.service.game_create_save_snapshot(&f.game).await.unwrap();
    assert_eq!(result.status, "completed");
    let history = FusionService::game_list_save_snapshots(&*f.storage, &f.game).unwrap();
    assert_eq!(history.snapshots.len(), 1);
    let id = &history.snapshots[0].id;
    let backup = f.service.library_root().join(format!(
        ".fusion-source/persistence/{}/{}/snapshots/{id}/workspace/saves/progress.dat",
        f.game.source_id, f.game.package_id
    ));
    assert_eq!(fs::read(backup).unwrap(), b"initial save");
    assert_eq!(active(&f).id, original.id);
}

#[tokio::test]
async fn manual_backup_rejects_an_active_workspace_lease() {
    use super::workspace::WorkspaceAssembler;

    let f = fixture();
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    let assembler = WorkspaceAssembler::open(f.service.library_root(), &f.game).unwrap();
    let lease = assembler.active().unwrap().unwrap();
    let error = f
        .service
        .game_create_save_snapshot(&f.game)
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::OperationInProgress);
    assert!(
        FusionService::game_list_save_snapshots(&*f.storage, &f.game)
            .unwrap()
            .snapshots
            .is_empty()
    );
    drop(lease);
    assert_eq!(
        f.service
            .game_create_save_snapshot(&f.game)
            .await
            .unwrap()
            .status,
        "completed"
    );
}

#[tokio::test]
async fn manual_backup_does_not_publish_an_empty_save_directory() {
    let f = fixture();
    let mut wire = document("1", RUNTIME_ONE);
    wire["persistence"]["saves_paths"] = json!(["workspace/new-saves"]);
    f.transport.set(INDEX, index(&wire));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&wire).unwrap());
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    let error = f
        .service
        .game_create_save_snapshot(&f.game)
        .await
        .unwrap_err();
    assert_eq!(error.details.get("reason"), Some(&json!("no_save_files")));
    assert!(
        FusionService::game_list_save_snapshots(&*f.storage, &f.game)
            .unwrap()
            .snapshots
            .is_empty()
    );
}

#[tokio::test]
async fn manual_backup_copies_an_owned_save_directory_but_refuses_its_replacement() {
    let f = fixture();
    let mut wire = document("1", RUNTIME_ONE);
    wire["persistence"]["saves_paths"] = json!(["workspace/saves"]);
    f.transport.set(INDEX, index(&wire));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&wire).unwrap());
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    let save_dir = active(&f).workspace_root.join("saves");
    fs::write(save_dir.join("progress.dat"), b"current managed save").unwrap();
    f.service.game_create_save_snapshot(&f.game).await.unwrap();
    let before = FusionService::game_list_save_snapshots(&*f.storage, &f.game).unwrap();
    assert_eq!(before.snapshots.len(), 1);
    assert_eq!(before.snapshots[0].file_count, 1);
    super::persistence::unlink_workspace_save_link(&save_dir).unwrap();
    fs::create_dir(&save_dir).unwrap();
    fs::write(save_dir.join("progress.dat"), b"new unbound save").unwrap();

    assert_eq!(
        f.service
            .game_create_save_snapshot(&f.game)
            .await
            .unwrap_err()
            .code,
        ErrorCode::PersistenceConflict
    );
    let after = FusionService::game_list_save_snapshots(&*f.storage, &f.game).unwrap();
    assert_eq!(after.snapshots.len(), 1);
    assert_eq!(after.snapshots[0].id, before.snapshots[0].id);
}

#[tokio::test]
async fn save_inventory_uses_only_the_active_qualified_installation_root() {
    use super::persistence::PersistenceManager;

    let f = fixture();
    let other_root = f._temporary.path().join("other-library");
    fs::create_dir(&other_root).unwrap();
    let stray = PersistenceManager::open(&other_root, &f.game).unwrap();
    stray.snapshot_before_update().unwrap();
    assert!(
        FusionService::game_list_save_snapshots(&*f.storage, &f.game)
            .unwrap()
            .snapshots
            .is_empty()
    );

    f.transport.set(INDEX, index(&document("1", RUNTIME_ONE)));
    f.transport.set(
        MANIFEST,
        serde_json::to_vec(&document("1", RUNTIME_ONE)).unwrap(),
    );
    f.service.source_add(INDEX).await.unwrap();
    let library = f._temporary.path().join("library");
    f.storage
        .bind_installation_root(&f.game, &library, None)
        .unwrap();
    let manager = PersistenceManager::open(&library, &f.game).unwrap();
    let first = manager.snapshot_before_update().unwrap();
    // Staging without an active installation.
    assert!(
        FusionService::game_list_save_snapshots(&*f.storage, &f.game)
            .unwrap()
            .snapshots
            .is_empty()
    );

    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    let second = manager.snapshot_before_update().unwrap();
    let other_game = QualifiedGameId {
        source_id: "other-source".into(),
        package_id: f.game.package_id.clone(),
    };
    PersistenceManager::open(&library, &other_game)
        .unwrap()
        .snapshot_before_update()
        .unwrap();

    fs::remove_file(manager.root().join(".lock")).unwrap();
    let inventory = FusionService::game_list_save_snapshots(&*f.storage, &f.game).unwrap();
    let snapshots = &inventory.snapshots;
    assert_eq!(snapshots.len(), 2);
    assert_eq!(snapshots[0].id, second.id);
    assert_eq!(snapshots[1].id, first.id);
    assert_eq!(snapshots[0].file_count, second.files.len());
    assert_eq!(snapshots[0].total_bytes, second.total_bytes);
    assert!(!manager.root().join(".lock").exists());
    assert!(chrono::DateTime::parse_from_rfc3339(&snapshots[0].created_at).is_ok());
    assert_eq!(
        serde_json::to_value(&inventory).unwrap(),
        json!({"snapshots": [
            {"id": second.id, "createdAt": snapshots[0].created_at,
             "fileCount": second.files.len(), "totalBytes": second.total_bytes},
            {"id": first.id, "createdAt": snapshots[1].created_at,
             "fileCount": first.files.len(), "totalBytes": first.total_bytes}
        ], "skippedCount": 0, "hasMore": false})
    );
}

fn signed_index(bytes: &[u8], key: &ed25519_dalek::SigningKey) -> Vec<u8> {
    let mut index: super::schema::SourceIndex = serde_json::from_slice(bytes).unwrap();
    super::signatures::sign_index(&mut index, key).unwrap();
    serde_json::to_vec_pretty(&index).unwrap()
}

#[tokio::test]
async fn signed_sources_pin_first_use_and_reject_tampering_and_reconnect_downgrades() {
    let f = fixture();
    let key = ed25519_dalek::SigningKey::from_bytes(&[31; 32]);
    let unsigned = index(&document("1", RUNTIME_ONE));
    let signed = signed_index(&unsigned, &key);
    f.transport.set(INDEX, signed.clone());
    assert!(
        f.service
            .source_preview(INDEX)
            .await
            .unwrap()
            .signature_verified
    );
    f.service.source_add(INDEX).await.unwrap();
    let original = f.storage.list_sources().unwrap()[0].clone();
    let pin = f
        .storage
        .pinned_source_identity("fixture-source", INDEX)
        .unwrap()
        .unwrap();
    assert_eq!(pin.public_key, original.index.source_info.public_key);
    for field in ["manifest_blake3", "manifest_url", "cover_url", "platform"] {
        let mut changed: Value = serde_json::from_slice(&signed).unwrap();
        changed["packages"][0][field] = json!("tampered");
        f.transport
            .set(INDEX, serde_json::to_vec(&changed).unwrap());
        assert_eq!(
            f.service
                .source_refresh("fixture-source")
                .await
                .unwrap_err()
                .code,
            ErrorCode::InvalidSourceSignature
        );
        assert_eq!(f.storage.list_sources().unwrap()[0].index, original.index);
    }
    f.service.source_remove("fixture-source").unwrap();
    assert!(f.storage.list_sources().unwrap().is_empty());
    assert_eq!(
        f.storage
            .pinned_source_identity("fixture-source", INDEX)
            .unwrap(),
        Some(pin)
    );
    // A new, valid self-signature cannot replace the independently stored pin.
    let replacement = ed25519_dalek::SigningKey::from_bytes(&[32; 32]);
    for rejected in [
        unsigned,
        signed_index(&index(&document("1", RUNTIME_ONE)), &replacement),
    ] {
        f.transport.set(INDEX, rejected);
        assert_eq!(
            f.service.source_preview(INDEX).await.unwrap_err().code,
            ErrorCode::InvalidSourceSignature
        );
        assert_eq!(
            f.service.source_add(INDEX).await.unwrap_err().code,
            ErrorCode::InvalidSourceSignature
        );
        assert!(f.storage.list_sources().unwrap().is_empty());
    }
    let mut stripped: Value = serde_json::from_slice(&signed).unwrap();
    stripped.as_object_mut().unwrap().remove("signature");
    f.transport
        .set(INDEX, serde_json::to_vec(&stripped).unwrap());
    assert_eq!(
        f.service.source_add(INDEX).await.unwrap_err().code,
        ErrorCode::InvalidSourceSignature
    );
    f.transport.set(INDEX, signed);
    f.service.source_add(INDEX).await.unwrap();
    assert_eq!(f.storage.list_sources().unwrap()[0].index, original.index);
}

#[tokio::test]
async fn strict_launch_checks_parent_signature_before_refreshing_any_catalog() {
    let f = fixture();
    let child_key = ed25519_dalek::SigningKey::from_bytes(&[41; 32]);
    let parent_key = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
    let parent_url = "https://parent.example/index.json";
    let parent_manifest_url = "https://parent.example/parent.json";
    let mut parent = document("1", RUNTIME_ONE);
    parent["id"] = json!("parent");
    parent.as_object_mut().unwrap().remove("runtime");
    parent["orchestrator"] = json!({"strict_sync":true,"processes":[{"id":"main","executable":"runtime/main.exe","role":"primary"}]});
    let parent_wire = json!({"schema_version":"1.0","source_info":{"id":"parent-source","name":"Parent"},"games":[{"id":"parent","title":"Parent","version":"1","manifest_url":"parent.json","manifest_blake3":hash(&serde_json::to_vec(&parent).unwrap())}]});
    let signed_parent = signed_index(&serde_json::to_vec(&parent_wire).unwrap(), &parent_key);
    let child = json!({"schema_version":"1.0","id":"native-game","title":"Child","version":"1","extends":"parent-source::parent"});
    let signed_child = signed_index(&index(&child), &child_key);
    f.transport.set(INDEX, signed_child.clone());
    f.transport
        .set(MANIFEST, serde_json::to_vec(&child).unwrap());
    f.transport.set(parent_url, signed_parent.clone());
    f.transport
        .set(parent_manifest_url, serde_json::to_vec(&parent).unwrap());
    f.service.source_add(INDEX).await.unwrap();
    f.service.source_add(parent_url).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    f.service
        .game_trust_executable(&f.game, "runtime/main.exe", &hash(RUNTIME_ONE))
        .await
        .unwrap();
    let original = f.storage.list_sources().unwrap();

    let mut next_child: super::schema::SourceIndex = serde_json::from_slice(&signed_child).unwrap();
    next_child.source_info.name = "Refreshed child name".into();
    super::signatures::sign_index(&mut next_child, &child_key).unwrap();
    f.transport
        .set(INDEX, serde_json::to_vec(&next_child).unwrap());
    let mut bad_parent: Value = serde_json::from_slice(&signed_parent).unwrap();
    bad_parent["packages"][0]["manifest_url"] = json!("tampered.json");
    f.transport
        .set(parent_url, serde_json::to_vec(&bad_parent).unwrap());
    assert_eq!(
        f.service.game_launch(&f.game).await.unwrap_err().code,
        ErrorCode::InvalidSourceSignature
    );
    let after = f.storage.list_sources().unwrap();
    for (before, after) in original.iter().zip(&after) {
        assert_eq!(before.index, after.index);
        assert_eq!(before.refreshed_at, after.refreshed_at);
    }
    assert!(
        f.transport
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|url| url.as_str() == parent_url)
            .count()
            >= 2
    );
}

#[derive(Default)]
struct MemoryTransport {
    documents: Mutex<BTreeMap<String, Vec<u8>>>,
    calls: Mutex<Vec<String>>,
    stalled: Mutex<Option<String>>,
}
impl MemoryTransport {
    fn set(&self, url: &str, value: Vec<u8>) {
        self.documents.lock().unwrap().insert(url.into(), value);
    }
}
#[async_trait]
impl ArtifactTransport for MemoryTransport {
    async fn fetch(
        &self,
        url: &str,
        destination: &Path,
        limits: &TransferLimits,
        cancel: &Cancellation,
    ) -> Result<TransferReceipt, FusionError> {
        self.calls.lock().unwrap().push(url.into());
        let stalled = self
            .stalled
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|stalled| stalled == url);
        if stalled {
            cancel.cancelled().await;
            return cancel.check().map(|()| unreachable!());
        }
        cancel.check()?;
        let bytes = self
            .documents
            .lock()
            .unwrap()
            .get(url)
            .cloned()
            .ok_or_else(|| FusionError::new(ErrorCode::Network, "Offline fixture transport."))?;
        if bytes.len() as u64 > limits.max_bytes {
            return Err(FusionError::new(
                ErrorCode::TransferLimitExceeded,
                "Fixture too large.",
            ));
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)
            .unwrap();
        file.write_all(&bytes).unwrap();
        Ok(TransferReceipt {
            bytes: bytes.len() as u64,
            final_url: url.into(),
        })
    }
}
#[derive(Default)]
struct Events(Mutex<Vec<OperationProgress>>);
impl ProgressSink for Events {
    fn emit(&self, event: &OperationProgress) {
        self.0.lock().unwrap().push(event.clone());
    }
}

struct Fixture {
    _temporary: tempfile::TempDir,
    service: FusionService,
    storage: Arc<SqliteFusionStorage>,
    transport: Arc<MemoryTransport>,
    events: Arc<Events>,
    game: QualifiedGameId,
    request: InstallRequest,
}
fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}
fn document(version: &str, runtime: &[u8]) -> Value {
    json!({"schema_version":"1.0","id":"native-game","title":"Integration fixture","version":version,"platform":"pc",
      "layers":[
       {"id":"base","kind":"base","source":{"kind":"user_provided"}},
       {"id":"runtime","kind":"runtime","depends_on":["base"],"mount_path":"runtime","source":{"kind":"user_provided"},"critical_files":[{"path":"main.exe","blake3":hash(runtime),"role":"main_executable"}]},
       {"id":"shader","kind":"shader_cache","optional":true,"source":{"kind":"user_provided"},"mount_path":"cache"}],
      "runtime":{"layer_id":"runtime","executable":"runtime/main.exe"},"persistence":{"saves_paths":["workspace/saves/progress.dat"]}})
}
fn index(document: &Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"schema_version":"1.0","source_info":{"id":"fixture-source","name":"Fixture source","telemetry_endpoint":"https://example.com/report"},"games":[{"id":"native-game","title":"Integration fixture","version":document["version"],"manifest_url":"game.json","manifest_blake3":hash(&serde_json::to_vec(document).unwrap())}]})).unwrap()
}
fn fixture() -> Fixture {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let library = root.join("library");
    let appdata = root.join("appdata");
    let local = root.join("local-appdata");
    let base = root.join("user-base");
    let runtime = root.join("user-runtime");
    for path in [&library, &appdata, &local, &base.join("saves"), &runtime] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(base.join("data.bin"), b"large immutable base fixture").unwrap();
    fs::write(base.join("saves/progress.dat"), b"initial save").unwrap();
    fs::write(runtime.join("main.exe"), RUNTIME_ONE).unwrap();
    let transport = Arc::new(MemoryTransport::default());
    let events = Arc::new(Events::default());
    let storage = Arc::new(SqliteFusionStorage::new(Arc::new(Mutex::new(
        RepositoryStore::open(&root.join("test.db")).unwrap(),
    ))));
    let service = FusionService::open(
        &library,
        storage.clone(),
        transport.clone(),
        events.clone(),
        ServiceEnvironment {
            appdata,
            local_appdata: local,
            display_width: 1920,
            display_height: 1080,
            refresh_rate: 60,
        },
    )
    .unwrap();
    let game = QualifiedGameId {
        source_id: "fixture-source".into(),
        package_id: "native-game".into(),
    };
    let request = InstallRequest {
        user_files: BTreeMap::from([
            ("base".into(), base.to_string_lossy().into()),
            ("runtime".into(), runtime.to_string_lossy().into()),
        ]),
        ..InstallRequest::default()
    };
    let document = document("1", RUNTIME_ONE);
    transport.set(INDEX, index(&document));
    transport.set(MANIFEST, serde_json::to_vec(&document).unwrap());
    Fixture {
        _temporary: temporary,
        service,
        storage,
        transport,
        events,
        game,
        request,
    }
}
fn active(fixture: &Fixture) -> WorkspaceSnapshot {
    serde_json::from_str(
        &fixture
            .storage
            .get_active_snapshot(&fixture.game)
            .unwrap()
            .unwrap()
            .snapshot_json,
    )
    .unwrap()
}

#[tokio::test]
async fn catalog_batches_local_readiness_and_applied_options_without_fetching_manifests() {
    let f = fixture();
    let mut wire = document("1", RUNTIME_ONE);
    wire["cover_url"] = json!("https://example.com/cover.webp");
    wire["layers"][2]["title"] = json!("Кеш шейдеров");
    wire["layers"][2]["description"] = json!("Уменьшает задержки при первом запуске.");
    f.transport.set(INDEX, index(&wire));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&wire).unwrap());
    f.service.source_add(INDEX).await.unwrap();
    assert!(!f.service.source_list_catalog().unwrap()[0].ready_to_play);
    let first = f.service.game_get_state(&f.game).await.unwrap();
    assert!(first.applied_options.is_none());
    assert_eq!(
        first.default_runtime_channel,
        Some(super::schema::RuntimeChannel::Pinned)
    );
    assert_eq!(first.addons[0].title.as_deref(), Some("Кеш шейдеров"));
    assert_eq!(
        first.addons[0].description.as_deref(),
        Some("Уменьшает задержки при первом запуске.")
    );
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    let untrusted = f.service.source_list_catalog().unwrap();
    assert!(untrusted[0].installed);
    assert!(!untrusted[0].ready_to_play);
    assert!(untrusted[0].active_snapshot_id.is_some());
    assert_eq!(untrusted[0].platform.as_deref(), Some("pc"));
    assert_eq!(
        untrusted[0].cover_url.as_deref(),
        Some("https://example.com/cover.webp")
    );
    f.storage
        .trust_executable(&f.game, "wrong/main.exe", &hash(RUNTIME_ONE))
        .unwrap();
    assert!(!f.service.source_list_catalog().unwrap()[0].ready_to_play);
    f.service
        .game_trust_executable(&f.game, "runtime/main.exe", &hash(RUNTIME_ONE))
        .await
        .unwrap();
    let calls = f.transport.calls.lock().unwrap().len();
    assert!(f.service.source_list_catalog().unwrap()[0].ready_to_play);
    assert_eq!(f.transport.calls.lock().unwrap().len(), calls);
    let changed = f
        .service
        .game_set_options(
            &f.game,
            GameOptions {
                enabled_addons: Some(["shader".into()].into_iter().collect()),
                runtime_channel: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(changed.options.enabled_addons.as_ref().unwrap().len(), 1);
    assert!(changed
        .applied_options
        .as_ref()
        .unwrap()
        .enabled_addons
        .as_ref()
        .unwrap()
        .is_empty());
    assert!(changed.external_workspace_root.is_none());
    // Desired settings and an unsupported current source do not disable the active snapshot.
    let mut newer = document("2", RUNTIME_TWO);
    newer["capabilities"] = json!({"required":["future.runtime.v99"]});
    f.transport.set(INDEX, index(&newer));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&newer).unwrap());
    f.service.source_refresh("fixture-source").await.unwrap();
    f.service.game_get_state(&f.game).await.unwrap();
    assert!(f.service.source_list_catalog().unwrap()[0].ready_to_play);
    let operation = f.storage.begin_operation(&f.game, "update").unwrap();
    assert!(!f.service.source_list_catalog().unwrap()[0].ready_to_play);
    f.storage
        .finish_operation(&operation.id, "completed")
        .unwrap();
    assert!(f.service.source_list_catalog().unwrap()[0].ready_to_play);
    let conn = rusqlite::Connection::open(f._temporary.path().join("test.db")).unwrap();
    conn.execute(
        "UPDATE fusion_workspace_snapshots SET snapshot_json=snapshot_json || ' '",
        [],
    )
    .unwrap();
    let damaged = f.service.source_list_catalog().unwrap();
    assert!(damaged[0].installed);
    assert!(!damaged[0].ready_to_play);
}

#[tokio::test]
async fn setup_lists_disabled_user_shader_without_selecting_it_or_saving_options() {
    let f = fixture();
    let mut wire = document("1", RUNTIME_ONE);
    wire["layers"][2]["title"] = json!("Shader cache");
    wire["layers"][2]["source"]["instructions"] = json!("Choose your own shader cache.");
    f.transport.set(INDEX, index(&wire));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&wire).unwrap());
    f.service.source_add(INDEX).await.unwrap();

    let state = f.service.game_get_state(&f.game).await.unwrap();
    assert_eq!(state.user_layers.len(), 3);
    assert!(state.options.enabled_addons.is_none());
    assert!(
        !state
            .addons
            .iter()
            .find(|addon| addon.id == "shader")
            .unwrap()
            .enabled
    );
    let serialized = serde_json::to_value(&state).unwrap();
    let requirements = serialized["userLayers"].as_array().unwrap();
    for id in ["base", "runtime"] {
        let requirement = requirements
            .iter()
            .find(|layer| layer["layerId"] == id)
            .unwrap();
        assert_eq!(requirement["optional"], json!(false));
        assert_eq!(requirement["title"], Value::Null);
        assert_eq!(requirement["rawPathRequired"], json!(true));
    }
    let shader = requirements
        .iter()
        .find(|layer| layer["layerId"] == "shader")
        .unwrap();
    assert_eq!(
        shader,
        &json!({
            "layerId": "shader",
            "title": "Shader cache",
            "optional": true,
            "instructions": "Choose your own shader cache.",
            "archive": "raw",
            "rawPathRequired": true
        })
    );

    // Setup metadata must not require a disabled shader's files during execution.
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    assert_eq!(active(&f).plan.selected_layers, vec!["base", "runtime"]);
    let installed = f.service.game_get_state(&f.game).await.unwrap();
    assert!(installed.options.enabled_addons.is_none());
    assert!(
        !installed
            .addons
            .iter()
            .find(|addon| addon.id == "shader")
            .unwrap()
            .enabled
    );
}

#[tokio::test]
async fn user_import_path_errors_identify_the_layer() {
    for relative_selection in [true, false] {
        let f = fixture();
        f.service.source_add(INDEX).await.unwrap();
        let mut request = f.request.clone();
        if relative_selection {
            request
                .user_files
                .insert("base".into(), "relative.bin".into());
        } else {
            request
                .raw_paths
                .insert("base".into(), "../escape.bin".into());
        }
        let error = f.service.game_install(&f.game, request).await.unwrap_err();
        assert_eq!(error.details.get("layerId"), Some(&json!("base")));
    }
}

#[tokio::test]
async fn user_import_digest_error_identifies_the_layer_and_preserves_digest_details() {
    let f = fixture();
    let mut wire = document("1", RUNTIME_ONE);
    let expected = hash(b"expected user-owned base");
    let actual = hash(b"wrong user-owned base");
    wire["layers"][0]["transport_digest"] = json!({
        "algorithm": "blake3",
        "value": expected
    });
    f.transport.set(INDEX, index(&wire));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&wire).unwrap());
    f.service.source_add(INDEX).await.unwrap();
    let file = f._temporary.path().join("wrong-base.bin");
    fs::write(&file, b"wrong user-owned base").unwrap();
    let mut request = f.request.clone();
    request
        .user_files
        .insert("base".into(), file.to_string_lossy().into());
    request.raw_paths.insert("base".into(), "data.bin".into());

    let error = f.service.game_install(&f.game, request).await.unwrap_err();
    assert_eq!(error.code, ErrorCode::IntegrityViolation);
    assert_eq!(error.details.get("expected"), Some(&json!(expected)));
    assert_eq!(error.details.get("actual"), Some(&json!(actual)));
    assert_eq!(error.details.get("layerId"), Some(&json!("base")));
}

#[tokio::test]
async fn adding_source_only_fetches_compact_index_and_manifest_cache_is_hash_bound() {
    let f = fixture();
    let preview = f.service.source_preview(INDEX).await.unwrap();
    assert_eq!(preview.game_count, 1);
    assert!(!preview.signature_verified);
    f.service.source_add(INDEX).await.unwrap();
    assert!(f
        .transport
        .calls
        .lock()
        .unwrap()
        .iter()
        .all(|url| url == INDEX));
    assert!(!f.service.library_root().join(".fusion-source/cas").exists());
    let catalog = f.service.source_list_catalog().unwrap();
    assert_eq!(catalog[0].kind, "fusion_source");
    assert!(!catalog[0].installed);
    let first = f.service.game_get_state(&f.game).await.unwrap();
    assert!(!first.installed);
    assert_eq!(first.user_layers.len(), 3);
    assert_eq!(first.addons.len(), 1);
    f.service.game_get_state(&f.game).await.unwrap();
    assert_eq!(
        f.transport
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|url| url.as_str() == MANIFEST)
            .count(),
        1
    );
    let mut bad = document("2", RUNTIME_TWO);
    bad["title"] = json!("new version");
    f.transport.set(INDEX, index(&bad));
    f.transport.set(MANIFEST, b"tampered manifest".to_vec());
    f.service.source_refresh("fixture-source").await.unwrap();
    assert_eq!(
        f.service.game_get_state(&f.game).await.unwrap_err().code,
        ErrorCode::ManifestDigestMismatch
    );
}

#[tokio::test]
async fn install_exact_trust_runtime_update_and_rollback_keep_latest_saves() {
    let f = fixture();
    f.service.source_add(INDEX).await.unwrap();
    let installed = f
        .service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    assert_eq!(installed.status, "completed");
    let initial = active(&f);
    let state = f.service.game_get_state(&f.game).await.unwrap();
    assert!(state.installed);
    assert!(!state.ready);
    assert_eq!(state.executables.len(), 1);
    assert_eq!(
        f.service
            .game_trust_executable(&f.game, "runtime/main.exe", &"a".repeat(64))
            .await
            .unwrap_err()
            .code,
        ErrorCode::UntrustedExecutable
    );
    f.service
        .game_trust_executable(&f.game, "runtime/main.exe", &hash(RUNTIME_ONE))
        .await
        .unwrap();
    assert!(f.service.game_get_state(&f.game).await.unwrap().ready);
    fs::write(
        initial.workspace_root.join("saves/progress.dat"),
        b"latest save",
    )
    .unwrap();
    let runtime_path = Path::new(&f.request.user_files["runtime"]);
    fs::write(runtime_path.join("main.exe"), RUNTIME_TWO).unwrap();
    let next = document("2", RUNTIME_TWO);
    f.transport.set(INDEX, index(&next));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&next).unwrap());
    f.service.source_refresh("fixture-source").await.unwrap();
    let request = InstallRequest {
        user_files: BTreeMap::from([("runtime".into(), runtime_path.to_string_lossy().into())]),
        ..InstallRequest::default()
    };
    f.service.game_update(&f.game, request).await.unwrap();
    let updated = active(&f);
    assert!(updated.delta.reused.contains(&"base".into()));
    assert_eq!(
        fs::read(updated.workspace_root.join("saves/progress.dat")).unwrap(),
        b"latest save"
    );
    assert!(!f.service.game_get_state(&f.game).await.unwrap().ready);
    f.service.game_rollback(&f.game).await.unwrap();
    let rolled = active(&f);
    assert_eq!(rolled.id, initial.id);
    assert_eq!(
        fs::read(rolled.workspace_root.join("saves/progress.dat")).unwrap(),
        b"latest save"
    );
    assert!(f.service.game_get_state(&f.game).await.unwrap().ready);
    f.service.game_remove(&f.game).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    // SQLite intentionally retains old snapshot ownership history. It must not
    // make a fresh workspace advertise rollback to an uninstalled predecessor.
    assert!(
        !f.service
            .game_get_state(&f.game)
            .await
            .unwrap()
            .rollback_available
    );
    let events = f.events.0.lock().unwrap();
    for pair in events
        .windows(2)
        .filter(|pair| pair[0].operation_id == pair[1].operation_id)
    {
        assert!(pair[0].sequence < pair[1].sequence);
    }
}

#[tokio::test]
async fn corrupted_update_preserves_active_snapshot_and_offline_launch_readiness() {
    let f = fixture();
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    f.service
        .game_trust_executable(&f.game, "runtime/main.exe", &hash(RUNTIME_ONE))
        .await
        .unwrap();
    let initial = active(&f);
    let next = document("2", RUNTIME_TWO);
    f.transport.set(INDEX, index(&next));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&next).unwrap());
    f.service.source_refresh("fixture-source").await.unwrap();
    assert!(f
        .service
        .game_update(&f.game, f.request.clone())
        .await
        .is_err());
    assert_eq!(active(&f).id, initial.id);
    // Advertise a never-cached version, then lose its manifest server. The old
    // trusted snapshot stays launchable while the update is merely unavailable.
    let uncached = document("3", RUNTIME_TWO);
    f.transport.set(INDEX, index(&uncached));
    f.service.source_refresh("fixture-source").await.unwrap();
    f.transport.documents.lock().unwrap().remove(MANIFEST);
    let state = f.service.game_get_state(&f.game).await.unwrap();
    assert!(state.ready);
    assert!(!state.warnings.is_empty());
    assert_eq!(
        f.service.source_remove("fixture-source").unwrap_err().code,
        ErrorCode::SnapshotConflict
    );
    f.service.game_remove(&f.game).await.unwrap();
    assert!(!f.service.source_list_catalog().unwrap()[0].installed);
    f.service.source_remove("fixture-source").unwrap();
    assert!(f.service.source_list_catalog().unwrap().is_empty());
}

#[tokio::test]
async fn cancel_stalled_transport_releases_operation_and_cannot_activate() {
    let f = fixture();
    f.service.source_add(INDEX).await.unwrap();
    *f.transport.stalled.lock().unwrap() = Some(MANIFEST.into());
    let service = f.service.clone();
    let game = f.game.clone();
    let request = f.request.clone();
    let pending = tokio::spawn(async move { service.game_install(&game, request).await });
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            if f.service.has_active_operations() {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        f.service
            .game_install(&f.game, f.request.clone())
            .await
            .unwrap_err()
            .code,
        ErrorCode::OperationInProgress
    );
    f.service.game_cancel(&f.game).unwrap();
    assert_eq!(
        pending.await.unwrap().unwrap_err().code,
        ErrorCode::Cancelled
    );
    assert!(!f.service.has_active_operations());
    assert!(f.storage.get_active_snapshot(&f.game).unwrap().is_none());
    assert_eq!(
        f.events.0.lock().unwrap().last().unwrap().status,
        "cancelled"
    );
}

#[tokio::test]
async fn crash_preview_and_export_only_use_locally_sanitized_report() {
    let f = fixture();
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    let snapshot = active(&f);
    let sanitizer = TelemetrySanitizer::for_snapshot(&snapshot);
    let report = CrashReportBuilder::build(
        &snapshot,
        CrashOutcome {
            primary_exit_code: 17,
            user_cancelled: false,
        },
        &format!(
            "Failure at {} with Bearer secret-token",
            snapshot.workspace_root.display()
        ),
        &sanitizer,
    )
    .unwrap()
    .unwrap();
    let stored = f.storage.put_crash(&report).unwrap();
    let state = f.service.game_get_state(&f.game).await.unwrap();
    assert_eq!(state.crash_report_ids, vec![stored.id.clone()]);
    assert_eq!(state.crash_reports[0].report_id, stored.id);
    assert_eq!(state.crash_reports[0].created_at, stored.created_at);
    assert_eq!(state.crash_reports[0].exit_code, Some(17));
    assert_eq!(
        state.crash_reports[0].crash_signature_hash.as_deref(),
        stored.report["crashSignatureHash"].as_str()
    );
    let preview = f.service.crash_preview(&stored.id).unwrap();
    assert!(preview.can_send);
    let export = f.service.crash_send_target(&stored.id).unwrap();
    let body = String::from_utf8(export.body().to_vec()).unwrap();
    assert!(!body.contains(&snapshot.workspace_root.to_string_lossy().to_string()));
    assert!(!body.contains("secret-token"));
    assert_eq!(export.endpoint(), "https://example.com/report");
    f.service.crash_mark_sent(&stored.id).unwrap();
    assert!(!f.service.crash_preview(&stored.id).unwrap().can_send);
    assert!(f.service.crash_send_target(&stored.id).is_err());
}

#[tokio::test]
async fn activation_and_uninstall_crash_boundaries_reconcile_from_owned_filesystem_state() {
    let f = fixture();
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    let installed = active(&f);
    // Model a crash after the atomic FS switch and before SQLite activation.
    f.storage.remove_installation(&f.game).unwrap();
    f.storage
        .bind_installation_root(&f.game, f.service.library_root(), None)
        .unwrap();
    assert_eq!(
        f.storage.get_installation(&f.game).unwrap().unwrap().status,
        "staging"
    );
    let repaired = f.service.game_get_state(&f.game).await.unwrap();
    assert!(repaired.installed);
    assert_eq!(
        repaired.active_snapshot_id.as_deref(),
        Some(installed.id.as_str())
    );
    // Model a crash after committed FS uninstall and before SQLite removal.
    super::workspace::WorkspaceAssembler::open(f.service.library_root(), &f.game)
        .unwrap()
        .remove_installation()
        .unwrap();
    assert!(f.storage.get_active_snapshot(&f.game).unwrap().is_some());
    assert!(!f.service.game_get_state(&f.game).await.unwrap().installed);
    assert!(f.storage.get_active_snapshot(&f.game).unwrap().is_none());
}

#[tokio::test]
async fn source_extends_are_resolved_on_demand_and_cycles_block_only_the_requested_game() {
    let f = fixture();
    let mut base = document("1", RUNTIME_ONE);
    base["id"] = json!("parent");
    let child = json!({"schema_version":"1.0","id":"native-game","title":"Inherited game","version":"1","extends":"parent"});
    let mut source: Value = serde_json::from_slice(&index(&child)).unwrap();
    source["games"].as_array_mut().unwrap().push(json!({"id":"parent","title":"Base","version":"1","manifest_url":"parent.json","manifest_blake3":hash(&serde_json::to_vec(&base).unwrap())}));
    f.transport.set(INDEX, serde_json::to_vec(&source).unwrap());
    f.transport
        .set(MANIFEST, serde_json::to_vec(&child).unwrap());
    f.transport.set(
        "https://example.com/source/parent.json",
        serde_json::to_vec(&base).unwrap(),
    );
    f.service.source_add(INDEX).await.unwrap();
    let state = f.service.game_get_state(&f.game).await.unwrap();
    assert_eq!(state.user_layers.len(), 3);
    base["extends"] = json!("native-game");
    source["games"][1]["manifest_blake3"] = json!(hash(&serde_json::to_vec(&base).unwrap()));
    f.transport.set(INDEX, serde_json::to_vec(&source).unwrap());
    f.transport.set(
        "https://example.com/source/parent.json",
        serde_json::to_vec(&base).unwrap(),
    );
    f.service.source_refresh("fixture-source").await.unwrap();
    assert_eq!(
        f.service.game_get_state(&f.game).await.unwrap_err().code,
        ErrorCode::ExtendsCycle
    );
    assert_eq!(f.service.source_list_catalog().unwrap().len(), 2);
}

#[tokio::test]
async fn recovery_inspection_holds_the_workspace_lock_for_empty_and_active_states() {
    let f = fixture();
    let assembler =
        super::workspace::WorkspaceAssembler::open(f.service.library_root(), &f.game).unwrap();
    assembler
        .inspect_active(|lease, can_rollback| {
            assert!(lease.is_none());
            assert!(!can_rollback);
            assert_eq!(
                assembler.active().err().unwrap().code,
                ErrorCode::OperationInProgress
            );
            Ok(())
        })
        .unwrap();
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    assembler
        .inspect_active(|lease, can_rollback| {
            assert!(lease.is_some());
            assert!(!can_rollback);
            assert_eq!(
                assembler.active().err().unwrap().code,
                ErrorCode::OperationInProgress
            );
            Ok(())
        })
        .unwrap();
}

#[tokio::test]
async fn update_repairs_a_missing_writable_injector_without_losing_saves_or_early_activation() {
    let f = fixture();
    let injector = b"fixture injector DLL";
    fs::write(
        Path::new(&f.request.user_files["runtime"]).join("injector.dll"),
        injector,
    )
    .unwrap();
    let mut manifest = document("1", RUNTIME_ONE);
    manifest["layers"][1]["writable_copy_paths"] = json!(["injector.dll"]);
    manifest["layers"][1]["critical_files"]
        .as_array_mut()
        .unwrap()
        .push(json!({"path":"injector.dll","blake3":hash(injector),"role":"injector_dll"}));
    f.transport.set(INDEX, index(&manifest));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&manifest).unwrap());
    f.service.source_add(INDEX).await.unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    f.service
        .game_trust_executable(&f.game, "runtime/main.exe", &hash(RUNTIME_ONE))
        .await
        .unwrap();
    f.service
        .game_trust_executable(&f.game, "runtime/injector.dll", &hash(injector))
        .await
        .unwrap();
    let initial = active(&f);
    let cached = super::layers::LayerCache::open(f.service.library_root())
        .unwrap()
        .object(&initial.inputs["runtime"])
        .unwrap();
    assert!(cached
        .root
        .join("injector.dll")
        .metadata()
        .unwrap()
        .permissions()
        .readonly());
    fs::write(
        initial.workspace_root.join("saves/progress.dat"),
        b"save after last launch",
    )
    .unwrap();
    fs::remove_file(initial.workspace_root.join("runtime/injector.dll")).unwrap();
    let state = f.service.game_get_state(&f.game).await.unwrap();
    assert!(state.installed);
    assert!(!state.ready);
    assert!(state
        .blockers
        .iter()
        .any(|error| error.code == ErrorCode::MissingInjectorDll));
    assert_eq!(
        f.service.game_launch(&f.game).await.unwrap_err().code,
        ErrorCode::MissingInjectorDll
    );

    // A broken replacement must not activate merely because the old snapshot
    // already needs repair. Its current saves remain outside both candidates.
    let mut broken = manifest.clone();
    broken["version"] = json!("2");
    broken["config_templates"] =
        json!([{"id":"invalid","path":"settings.ini","format":"ini","template":"[unfinished"}]);
    f.transport.set(INDEX, index(&broken));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&broken).unwrap());
    f.service.source_refresh("fixture-source").await.unwrap();
    assert_eq!(
        f.service
            .game_update(&f.game, InstallRequest::default())
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidTemplate
    );
    assert_eq!(active(&f).id, initial.id);
    assert_eq!(
        fs::read(initial.workspace_root.join("saves/progress.dat")).unwrap(),
        b"save after last launch"
    );

    manifest["version"] = json!("2");
    f.transport.set(INDEX, index(&manifest));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&manifest).unwrap());
    f.service.source_refresh("fixture-source").await.unwrap();
    f.service
        .game_update(&f.game, InstallRequest::default())
        .await
        .unwrap();
    let repaired = active(&f);
    assert_ne!(repaired.id, initial.id);
    assert!(repaired.delta.reused.contains(&"base".to_owned()));
    assert!(repaired.delta.reused.contains(&"runtime".to_owned()));
    assert_eq!(
        fs::read(repaired.workspace_root.join("runtime/injector.dll")).unwrap(),
        injector
    );
    assert_eq!(
        fs::read(cached.root.join("injector.dll")).unwrap(),
        injector
    );
    assert_eq!(
        fs::read(repaired.workspace_root.join("saves/progress.dat")).unwrap(),
        b"save after last launch"
    );
    assert!(f.service.game_get_state(&f.game).await.unwrap().ready);
}

#[tokio::test]
async fn invalid_external_workspace_root_does_not_wedge_staging_install() {
    let f = fixture();
    let wire = document("1", RUNTIME_ONE);
    f.transport.set(INDEX, index(&wire));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&wire).unwrap());
    f.service.source_add(INDEX).await.unwrap();

    let not_a_directory = f._temporary.path().join("regular-file.txt");
    fs::write(&not_a_directory, b"not a directory").unwrap();
    let mut bad_request = f.request.clone();
    bad_request.external_workspace_root = Some(not_a_directory.to_string_lossy().into_owned());
    assert!(f.service.game_install(&f.game, bad_request).await.is_err());
    assert!(f
        .storage
        .get_installation(&f.game)
        .unwrap()
        .is_none_or(|record| record.status != "staging"));

    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    assert!(f.service.game_get_state(&f.game).await.unwrap().installed);
}

#[tokio::test]
async fn manual_local_locator_installs_via_local_paths_reuses_on_update_and_suggests_for_forks() {
    let f = fixture();
    let base_dir = f._temporary.path().join("user-base");
    let data_hash = hash(b"large immutable base fixture");
    let mut fork_a = document("1", RUNTIME_ONE);
    fork_a["layers"][0] = json!({
        "id": "base",
        "kind": "base",
        "source": {
            "kind": "local_locator",
            "locator": {
                "store": "manual",
                "path_hints": [],
                "key_files": [{"path": "data.bin", "blake3": data_hash, "role": "core_library"}]
            }
        }
    });
    let mut fork_b = fork_a.clone();
    fork_b["id"] = json!("fork-b");
    fork_b["title"] = json!("Fork B");

    let fork_a_bytes = serde_json::to_vec(&fork_a).unwrap();
    let fork_b_bytes = serde_json::to_vec(&fork_b).unwrap();
    let index_bytes = serde_json::to_vec(&json!({
        "schema_version": "1.0",
        "source_info": {"id": "fixture-source", "name": "Fixture source"},
        "games": [
            {"id": "native-game", "title": "Integration fixture", "version": "1", "manifest_url": "game.json", "manifest_blake3": hash(&fork_a_bytes)},
            {"id": "fork-b", "title": "Fork B", "version": "1", "manifest_url": "fork-b.json", "manifest_blake3": hash(&fork_b_bytes)}
        ]
    }))
    .unwrap();
    f.transport.set(INDEX, index_bytes);
    f.transport.set(MANIFEST, fork_a_bytes);
    f.transport
        .set("https://example.com/source/fork-b.json", fork_b_bytes);
    f.service.source_add(INDEX).await.unwrap();

    // Missing manual local_paths cannot install; supplying local_paths succeeds.
    let runtime_path = f.request.user_files["runtime"].clone();
    let mut missing_local = InstallRequest {
        user_files: BTreeMap::from([("runtime".into(), runtime_path.clone())]),
        ..InstallRequest::default()
    };
    assert_eq!(
        f.service
            .game_install(&f.game, missing_local.clone())
            .await
            .unwrap_err()
            .code,
        ErrorCode::LocalBaseModified
    );

    missing_local
        .local_paths
        .insert("base".into(), base_dir.to_string_lossy().into_owned());
    f.service
        .game_install(&f.game, missing_local)
        .await
        .unwrap();
    let installed_a = f.service.game_get_state(&f.game).await.unwrap();
    assert_eq!(
        installed_a.local_layers[0].current_path.as_deref(),
        Some(base_dir.to_string_lossy().as_ref())
    );

    // Update with empty local_paths automatically reuses the previously bound LocalDirectory.
    let mut fork_a_v2 = fork_a;
    fork_a_v2["version"] = json!("2");
    let fork_a_v2_bytes = serde_json::to_vec(&fork_a_v2).unwrap();
    let fork_b_bytes_again = serde_json::to_vec(&fork_b).unwrap();
    f.transport.set(
        INDEX,
        serde_json::to_vec(&json!({
            "schema_version": "1.0",
            "source_info": {"id": "fixture-source", "name": "Fixture source"},
            "games": [
                {"id": "native-game", "title": "Integration fixture", "version": "2", "manifest_url": "game.json", "manifest_blake3": hash(&fork_a_v2_bytes)},
                {"id": "fork-b", "title": "Fork B", "version": "1", "manifest_url": "fork-b.json", "manifest_blake3": hash(&fork_b_bytes_again)}
            ]
        }))
        .unwrap(),
    );
    f.transport.set(MANIFEST, fork_a_v2_bytes);
    f.service.source_refresh("fixture-source").await.unwrap();
    f.service
        .game_update(&f.game, InstallRequest::default())
        .await
        .unwrap();
    assert_eq!(
        f.service
            .game_get_state(&f.game)
            .await
            .unwrap()
            .active_version
            .as_deref(),
        Some("2")
    );

    // Fork B suggests Fork A's base folder in 1-click, does not silently bind without local_paths,
    // and installs cleanly once confirmed.
    let fork_b_id = QualifiedGameId {
        source_id: "fixture-source".into(),
        package_id: "fork-b".into(),
    };
    let state_b = f.service.game_get_state(&fork_b_id).await.unwrap();
    assert_eq!(state_b.local_layers.len(), 1);
    assert_eq!(
        state_b.local_layers[0].suggested_paths,
        vec![base_dir.to_string_lossy().into_owned()]
    );
    assert_eq!(
        f.service
            .game_install(
                &fork_b_id,
                InstallRequest {
                    user_files: BTreeMap::from([("runtime".into(), runtime_path.clone())]),
                    ..InstallRequest::default()
                }
            )
            .await
            .unwrap_err()
            .code,
        ErrorCode::LocalBaseModified
    );
    f.service
        .game_install(
            &fork_b_id,
            InstallRequest {
                user_files: BTreeMap::from([("runtime".into(), runtime_path)]),
                local_paths: BTreeMap::from([(
                    "base".into(),
                    base_dir.to_string_lossy().into_owned(),
                )]),
                ..InstallRequest::default()
            },
        )
        .await
        .unwrap();
    assert!(
        f.service
            .game_get_state(&fork_b_id)
            .await
            .unwrap()
            .installed
    );
}

#[tokio::test]
async fn local_paths_rejects_non_locator_layer_and_relative_paths() {
    let f = fixture();
    let wire = document("1", RUNTIME_ONE);
    f.transport.set(INDEX, index(&wire));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&wire).unwrap());
    f.service.source_add(INDEX).await.unwrap();

    let mut non_locator = f.request.clone();
    non_locator.local_paths.insert(
        "base".into(),
        f._temporary
            .path()
            .join("user-base")
            .to_string_lossy()
            .into_owned(),
    );
    assert_eq!(
        f.service
            .game_install(&f.game, non_locator)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidManifest
    );

    let mut locator_doc = wire;
    locator_doc["layers"][0] = json!({
        "id": "base",
        "kind": "base",
        "source": {
            "kind": "local_locator",
            "locator": {
                "store": "manual",
                "path_hints": [],
                "key_files": [{"path": "data.bin", "blake3": hash(b"large immutable base fixture"), "role": "core_library"}]
            }
        }
    });
    f.transport.set(INDEX, index(&locator_doc));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&locator_doc).unwrap());
    f.service.source_refresh("fixture-source").await.unwrap();

    let mut relative = f.request.clone();
    relative.user_files.remove("base");
    relative
        .local_paths
        .insert("base".into(), "relative/path".into());
    assert_eq!(
        f.service
            .game_install(&f.game, relative)
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidPath
    );
}

#[tokio::test]
async fn save_restore_restores_detached_file_and_directory_saves_and_keeps_safety_backup() {
    let f = fixture();
    let mut manifest = document("1", RUNTIME_ONE);
    manifest["persistence"]["saves_paths"] = json!(["workspace/saves", "workspace/profile.dat"]);
    f.transport.set(INDEX, index(&manifest));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&manifest).unwrap());
    f.service.source_add(INDEX).await.unwrap();

    // Pre-seed an existing persistent File slot + Directory slot so install binds both kinds cleanly.
    let data_root = f
        .service
        .library_root()
        .join(".fusion-source/persistence")
        .join(&f.game.source_id)
        .join(&f.game.package_id)
        .join("data/workspace");
    fs::create_dir_all(data_root.join("saves")).unwrap();
    fs::write(data_root.join("saves/progress.dat"), b"save-v1").unwrap();
    fs::write(data_root.join("profile.dat"), b"profile-v1").unwrap();

    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();

    let backup = f.service.game_create_save_snapshot(&f.game).await.unwrap();
    assert_eq!(backup.phase, "completed");
    let snapshots = FusionService::game_list_save_snapshots(&*f.storage, &f.game).unwrap();
    assert_eq!(snapshots.snapshots.len(), 1);
    let target_id = snapshots.snapshots[0].id.clone();

    // Mutate directory save, add an extra file, and atomically replace profile.dat.
    let current = active(&f);
    fs::write(
        current.workspace_root.join("saves/progress.dat"),
        b"save-v2",
    )
    .unwrap();
    fs::write(current.workspace_root.join("saves/extra.dat"), b"extra-v2").unwrap();
    super::fs_safety::atomic_write(&current.workspace_root.join("profile.dat"), b"profile-v2")
        .unwrap();
    drop(current);

    let restored = f
        .service
        .game_restore_save_snapshot(&f.game, &target_id)
        .await
        .unwrap();
    assert_eq!(restored.phase, "completed");

    let after = active(&f);
    assert_eq!(
        fs::read(after.workspace_root.join("saves/progress.dat")).unwrap(),
        b"save-v1"
    );
    assert!(!after.workspace_root.join("saves/extra.dat").exists());
    assert_eq!(
        fs::read(after.workspace_root.join("profile.dat")).unwrap(),
        b"profile-v1"
    );

    // Concurrent restore while workspace lease is held fails cleanly with OperationInProgress.
    let assembler =
        super::workspace::WorkspaceAssembler::open(f.service.library_root(), &f.game).unwrap();
    let _lease = assembler.active().unwrap().unwrap();
    let busy = f
        .service
        .game_restore_save_snapshot(&f.game, &target_id)
        .await
        .unwrap_err();
    assert_eq!(busy.code, ErrorCode::OperationInProgress);
    drop(_lease);

    let all_snapshots = FusionService::game_list_save_snapshots(&*f.storage, &f.game).unwrap();
    assert_eq!(all_snapshots.snapshots.len(), 2);
    let safety_id = all_snapshots
        .snapshots
        .iter()
        .find(|item| item.id != target_id)
        .unwrap()
        .id
        .clone();
    let safety_root = f
        .service
        .library_root()
        .join(".fusion-source/persistence")
        .join(&f.game.source_id)
        .join(&f.game.package_id)
        .join("snapshots")
        .join(safety_id);
    assert_eq!(
        fs::read(safety_root.join("workspace/saves/progress.dat")).unwrap(),
        b"save-v2"
    );
    assert_eq!(
        fs::read(safety_root.join("workspace/saves/extra.dat")).unwrap(),
        b"extra-v2"
    );
    assert_eq!(
        fs::read(safety_root.join("workspace/profile.dat")).unwrap(),
        b"profile-v2"
    );

    // Invalid backup ID fails cleanly without mutating live saves.
    let missing = f
        .service
        .game_restore_save_snapshot(&f.game, "../invalid")
        .await
        .unwrap_err();
    assert_eq!(missing.code, ErrorCode::SnapshotNotFound);
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn save_restore_native_child() {
    let Some(library) = std::env::var_os("FUSION_RESTORE_TEST_LIBRARY") else {
        return;
    };
    let game = QualifiedGameId {
        source_id: "fixture-source".into(),
        package_id: "native-game".into(),
    };
    let assembler =
        super::workspace::WorkspaceAssembler::open(std::path::Path::new(&library), &game).unwrap();
    let action = std::env::var("FUSION_RESTORE_TEST_POINT").unwrap();
    let point = match action.as_str() {
        "parked" => ("parked", 1),
        "replaced" => ("replaced", 0),
        "rebound" => ("rebound", 0),
        "undo_parked" => ("undo_parked", 1),
        "retired" => ("retired", 0),
        _ => panic!("unknown restore checkpoint"),
    };
    super::persistence::CRASH_AT.with(|value| value.set(Some(point)));
    if action == "undo_parked" {
        assembler.active().unwrap();
    } else {
        let active = std::env::var("FUSION_RESTORE_TEST_ACTIVE").unwrap();
        let target = std::env::var("FUSION_RESTORE_TEST_BACKUP").unwrap();
        assembler
            .restore_saves(&active, &target, &Default::default())
            .unwrap();
    }
    panic!("expected native process exit at {point:?}");
}

#[cfg(any(windows, target_os = "linux"))]
#[tokio::test]
async fn save_restore_recovers_before_reopening_active_workspace_after_process_exit() {
    use super::persistence::PersistenceManager;

    let f = fixture();
    let library = f.service.library_root();
    let persistence = PersistenceManager::open(library, &f.game).unwrap();
    let mut manifest = document("1", RUNTIME_ONE);
    manifest["persistence"]["saves_paths"] = json!(["workspace/saves", "workspace/profile.dat"]);
    f.transport.set(INDEX, index(&manifest));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&manifest).unwrap());
    f.service.source_add(INDEX).await.unwrap();
    let data = persistence.root().join("data/workspace");
    fs::create_dir_all(data.join("saves")).unwrap();
    fs::write(data.join("saves/progress.dat"), b"archived-save").unwrap();
    fs::write(data.join("profile.dat"), b"archived-profile").unwrap();
    let unrelated = data.join("unrelated.dat");
    fs::write(&unrelated, b"unrelated").unwrap();
    let untouched = super::fs_safety::file_identity(&unrelated).unwrap();
    f.service
        .game_install(&f.game, f.request.clone())
        .await
        .unwrap();
    f.service.game_create_save_snapshot(&f.game).await.unwrap();
    let inventory = FusionService::game_list_save_snapshots(&*f.storage, &f.game).unwrap();
    let backup_id = &inventory.snapshots[0].id;
    let snapshot = active(&f);
    let save = snapshot.workspace_root.join("saves/progress.dat");
    let profile = snapshot.workspace_root.join("profile.dat");
    fs::write(&save, b"live-save").unwrap();
    super::fs_safety::atomic_write(&profile, b"detached-live-profile").unwrap();

    let interrupt = |point: &str| {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "service_tests::save_restore_native_child",
                "--nocapture",
            ])
            .env("FUSION_RESTORE_TEST_LIBRARY", library)
            .env("FUSION_RESTORE_TEST_ACTIVE", &snapshot.id)
            .env("FUSION_RESTORE_TEST_BACKUP", backup_id)
            .env("FUSION_RESTORE_TEST_POINT", point)
            .output()
            .unwrap();
        assert_eq!(
            result.status.code(),
            Some(73),
            "{point}: {}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    };

    for point in ["replaced", "parked", "rebound", "retired"] {
        interrupt(point);
        if point == "replaced" {
            // An impossible state must block launch rather than silently adopt
            // the partially restored saves. Put the old slot back and retry.
            let parked = persistence.root().join(".restore-pending/previous/0");
            let moved = persistence.root().join("test-moved-original");
            fs::rename(&parked, &moved).unwrap();
            let reopened = super::workspace::WorkspaceAssembler::open(library, &f.game).unwrap();
            let error = reopened
                .active()
                .expect_err("incomplete journal blocks launch");
            assert_eq!(error.code, ErrorCode::PersistenceConflict);
            assert!(PersistenceManager::has_pending_restore(library, &f.game).unwrap());
            fs::rename(&moved, &parked).unwrap();
        }
        if point == "rebound" {
            assert_eq!(fs::read(&profile).unwrap(), b"archived-profile");
            interrupt("undo_parked");
        }
        let committed = point == "retired";
        assert_eq!(
            PersistenceManager::has_pending_restore(library, &f.game).unwrap(),
            !committed
        );
        let reopened = super::workspace::WorkspaceAssembler::open(library, &f.game).unwrap();
        let lease = reopened.active().unwrap().unwrap();
        assert_eq!(lease.snapshot.id, snapshot.id);
        assert_eq!(
            fs::read(&save).unwrap(),
            if committed {
                &b"archived-save"[..]
            } else {
                b"live-save"
            }
        );
        assert_eq!(
            fs::read(&profile).unwrap(),
            if committed {
                &b"archived-profile"[..]
            } else {
                b"detached-live-profile"
            }
        );
        assert_eq!(
            super::fs_safety::file_identity(&profile).unwrap(),
            super::fs_safety::file_identity(&data.join("profile.dat")).unwrap(),
        );
        assert_eq!(
            super::fs_safety::file_identity(&unrelated).unwrap(),
            untouched
        );
        assert!(!PersistenceManager::has_pending_restore(library, &f.game).unwrap());
    }
}

#[tokio::test]
async fn match_by_path_only_locator_supports_cross_store_binaries_and_pins_install_time_blake3() {
    let f = fixture();
    let root = f._temporary.path();
    let library = root.join("library");
    let author_bytes = b"MZ-author-hydra-exe";
    let steam_bytes = b"MZ-friend-steam-exe";
    let author_digest = hash(author_bytes);
    let steam_digest = hash(steam_bytes);
    assert_ne!(author_digest, steam_digest);

    let steam_dir = root.join("SteamLibrary/steamapps/common/SampleGame");
    fs::create_dir_all(steam_dir.join("bin")).unwrap();
    fs::write(steam_dir.join("bin/game.exe"), steam_bytes).unwrap();
    fs::write(steam_dir.join("data.bin"), b"shared-assets").unwrap();

    // Strict mode (default match_by_path_only = false) rejects a different store binary.
    let strict_doc = json!({
        "schema_version": "1.0",
        "id": "native-game",
        "title": "Cross Store Game",
        "version": "1.0.0",
        "platform": "pc",
        "layers": [
            {
                "id": "base",
                "kind": "base",
                "source": {
                    "kind": "local_locator",
                    "locator": {
                        "store": "steam",
                        "app_id": "12210",
                        "path_hints": [steam_dir.to_string_lossy().into_owned()],
                        "key_files": [
                            {"path": "bin/game.exe", "blake3": author_digest, "role": "main_executable"}
                        ]
                    }
                }
            }
        ],
        "launch": {"id": "default", "executable": "bin/game.exe", "args": [], "role": "primary"}
    });
    f.transport.set(INDEX, index(&strict_doc));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&strict_doc).unwrap());
    f.service.source_add(INDEX).await.unwrap();
    let strict_req = InstallRequest {
        local_paths: BTreeMap::from([("base".into(), steam_dir.to_string_lossy().into_owned())]),
        ..Default::default()
    };
    let strict_err = f
        .service
        .game_install(&f.game, strict_req)
        .await
        .unwrap_err();
    assert_eq!(strict_err.code, ErrorCode::LocalBaseModified);

    // Cross-store mode (match_by_path_only = true) installs over the Steam binary and pins Steam's BLAKE3.
    let mut flexible_doc = strict_doc;
    flexible_doc["version"] = json!("1.1.1");
    flexible_doc["layers"][0]["source"]["locator"]["match_by_path_only"] = json!(true);
    f.transport.set(INDEX, index(&flexible_doc));
    f.transport
        .set(MANIFEST, serde_json::to_vec(&flexible_doc).unwrap());
    f.service.source_refresh(&f.game.source_id).await.unwrap();

    let flex_req = InstallRequest {
        local_paths: BTreeMap::from([("base".into(), steam_dir.to_string_lossy().into_owned())]),
        ..Default::default()
    };
    let installed = f.service.game_install(&f.game, flex_req).await.unwrap();
    assert_eq!(installed.status, "completed");

    let state = f.service.game_get_state(&f.game).await.unwrap();
    let main_exe = state
        .executables
        .iter()
        .find(|exe| exe.path == "bin/game.exe")
        .expect("installed locator executable");
    assert_eq!(main_exe.blake3, steam_digest);
    assert!(!main_exe.trusted);

    // Launching requires trusting the actual Steam binary digest.
    let launch_blocked = f.service.game_launch(&f.game).await.unwrap_err();
    assert_eq!(launch_blocked.code, ErrorCode::UntrustedExecutable);

    f.service
        .game_trust_executable(&f.game, "bin/game.exe", &steam_digest)
        .await
        .unwrap();
    let trusted_state = f.service.game_get_state(&f.game).await.unwrap();
    assert!(trusted_state.blockers.is_empty());

    // PreLaunchIntegrityGuard still detects post-install tampering of the Steam executable.
    let lease = super::workspace::WorkspaceAssembler::open(&library, &f.game)
        .unwrap()
        .active()
        .unwrap()
        .unwrap();
    let snapshot = lease.snapshot.clone();
    drop(lease);
    fs::write(steam_dir.join("bin/game.exe"), b"tampered-after-install").unwrap();
    let guard_err =
        super::integrity::PreLaunchIntegrityGuard::verify_integrity(&snapshot).unwrap_err();
    assert_eq!(guard_err.code, ErrorCode::LocalBaseModified);
}
