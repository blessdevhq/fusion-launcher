use super::*;
use std::collections::HashMap;
use std::io::Write;

fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[derive(Default)]
struct MockTransport {
    routes: Mutex<HashMap<String, PathBuf>>,
}

impl MockTransport {
    fn register(&self, url: impl Into<String>, path: PathBuf) {
        self.routes.lock().unwrap().insert(url.into(), path);
    }
}

#[async_trait]
impl ArtifactTransport for MockTransport {
    async fn fetch(
        &self,
        url: &str,
        destination: &Path,
        _limits: &TransferLimits,
        cancel: &Cancellation,
    ) -> Result<TransferReceipt, FusionError> {
        cancel.check()?;
        let source = self
            .routes
            .lock()
            .unwrap()
            .get(url)
            .cloned()
            .ok_or_else(|| {
                FusionError::new(ErrorCode::Network, format!("No mock route for {url}"))
            })?;
        let bytes = fs::read(&source).map_err(|e| io_error("Read mock route", &source, e))?;
        fs::write(destination, &bytes).map_err(|e| io_error("Write mock route", destination, e))?;
        Ok(TransferReceipt {
            bytes: bytes.len() as u64,
            final_url: url.to_owned(),
        })
    }
}

#[test]
fn init_project_scaffolds_all_templates_and_refuses_overwrite() {
    let temp = tempfile::tempdir().unwrap();
    for (tpl, name) in [
        (InitTemplate::PortableTool, "tool"),
        (InitTemplate::ExternalGithub, "ext"),
        (InitTemplate::ManagedPortable, "managed"),
        (InitTemplate::SteamLayer, "steam"),
    ] {
        let dir = temp.path().join(name);
        let report = init_project(InitOptions {
            dir: dir.clone(),
            id: format!("demo-{name}"),
            title: Some(format!("Demo {name}")),
            template: tpl,
            force: false,
        })
        .unwrap();
        assert!(report.recipe_path.is_file());
        assert!(report.workflow_path.is_file());
        let gitignore = fs::read_to_string(dir.join(".gitignore")).unwrap();
        assert!(gitignore.contains("*.pem"));
        let workflow = fs::read_to_string(&report.workflow_path).unwrap();
        assert!(workflow.contains("upload-pages-artifact"));
        assert!(workflow.contains("FUSION_SIGNING_KEY_PEM"));
        assert!(workflow.contains("fusion test") || workflow.contains("$env:FUSION_BIN test"));

        let err = init_project(InitOptions {
            dir,
            id: format!("demo-{name}"),
            title: None,
            template: tpl,
            force: false,
        })
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::DuplicateId);
    }
}

#[tokio::test]
async fn resolve_github_direct_url_skips_api_and_validates_repo() {
    let resolved = resolve_github_release_asset_async(
        "supertuxkart/stk-code",
        Some("1.5"),
        "SuperTuxKart-1.5-win.zip",
    )
    .await
    .unwrap();
    assert_eq!(resolved.resolved_via, "direct_url");
    assert_eq!(
        resolved.download_url,
        "https://github.com/supertuxkart/stk-code/releases/download/1.5/SuperTuxKart-1.5-win.zip"
    );

    assert_eq!(
        resolve_github_release_asset_async("bad/repo/extra", Some("1.0"), "a.zip")
            .await
            .unwrap_err()
            .code,
        ErrorCode::InvalidManifest
    );
}

#[tokio::test]
async fn pin_updates_recipe_with_relative_path_and_pack_fetches_external_in_clean_ci() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();

    let upstream_dir = root.join("upstream");
    fs::create_dir(&upstream_dir).unwrap();
    let upstream_zip = upstream_dir.join("GamePort-1.5-win.zip");
    write_zip(
        &upstream_zip,
        &[
            ("GamePort-1.5-win/gameport.exe", b"MZ-gameport"),
            ("GamePort-1.5-win/helper.dll", b"DLL-helper"),
        ],
    );
    let url = "https://github.com/example/gameport/releases/download/v1.5/GamePort-1.5-win.zip";
    let transport = Arc::new(MockTransport::default());
    transport.register(url, upstream_zip.clone());

    let repo = root.join("author-repo");
    init_project(InitOptions {
        dir: repo.clone(),
        id: "gameport".into(),
        title: Some("GamePort".into()),
        template: InitTemplate::ExternalGithub,
        force: false,
    })
    .unwrap();

    let cache_dir = repo.join(".fusion-cache");
    let recipe_path = repo.join("fusion.recipe.json");
    let pin = pin_external_zip_async(
        PinOptions {
            url: url.into(),
            local_file: None,
            cache_dir: cache_dir.clone(),
            source_root: None,
            mount_path: "app".into(),
            layer_id: "runtime".into(),
            executable: None,
            recipe: Some(recipe_path.clone()),
            game_id: None,
            version: Some("1.5.0".into()),
        },
        Some(transport.clone()),
    )
    .await
    .unwrap();
    assert_eq!(pin.recipe_updated.as_deref(), Some(recipe_path.as_path()));
    assert_eq!(pin.source_root, "GamePort-1.5-win");
    assert_eq!(
        pin.suggested_executable.as_deref(),
        Some("app/gameport.exe")
    );
    let rel_local = pin.layer_recipe["local_path"].as_str().unwrap();
    assert!(rel_local.starts_with(".fusion-cache/"), "got {rel_local}");
    assert!(!rel_local.contains('\\'));

    // Simulate clean CI: delete .fusion-cache completely and pack with --fetch-external.
    fs::remove_dir_all(&cache_dir).unwrap();
    let key_dir = root.join("keys");
    fs::create_dir(&key_dir).unwrap();
    let key_path = key_dir.join("gameport.pem");
    crate::signatures::keygen(&key_path).unwrap();

    let dist = root.join("dist");
    pack_recipe_async(
        PackOptions {
            recipe: recipe_path.clone(),
            out: dist.clone(),
            signing_key: Some(key_path.clone()),
            fetch_external: true,
            external_cache: Some(cache_dir.clone()),
        },
        Some(transport.clone()),
    )
    .await
    .unwrap();
    assert!(cache_dir
        .join(format!("{}.zip", pin.transport_blake3))
        .is_file());

    // Verify clean install using external_cache without network access.
    let report = test_source_async(
        TestSourceOptions {
            source_dir: dist,
            external_cache: Some(cache_dir.clone()),
            allow_network: false,
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();
    assert!(report.all_passed);

    // Tampered upstream archive must be rejected with TransportDigestMismatch.
    write_zip(&upstream_zip, &[("GamePort-1.5-win/gameport.exe", b"EVIL")]);
    fs::remove_dir_all(&cache_dir).unwrap();
    let dist2 = root.join("dist2");
    let err = pack_recipe_async(
        PackOptions {
            recipe: recipe_path,
            out: dist2,
            signing_key: Some(key_path),
            fetch_external: true,
            external_cache: Some(cache_dir),
        },
        Some(transport),
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::TransportDigestMismatch);
}

#[tokio::test]
async fn portable_tool_template_init_pack_test_and_publish_preserves_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let proj = root.join("tool-src");
    init_project(InitOptions {
        dir: proj.clone(),
        id: "ai-helper".into(),
        title: Some("AI Helper".into()),
        template: InitTemplate::PortableTool,
        force: false,
    })
    .unwrap();
    fs::create_dir_all(proj.join("payload")).unwrap();
    fs::write(proj.join("payload/tool.exe"), b"MZ-portable-tool").unwrap();

    let key_dir = root.join("keys");
    fs::create_dir(&key_dir).unwrap();
    let key_path = key_dir.join("ai-helper.pem");
    let key_identity = crate::signatures::keygen(&key_path).unwrap();

    let dist = root.join("dist");
    pack_recipe_async(
        PackOptions {
            recipe: proj.join("fusion.recipe.json"),
            out: dist.clone(),
            signing_key: Some(key_path),
            fetch_external: false,
            external_cache: None,
        },
        None,
    )
    .await
    .unwrap();

    let test_report = test_source_async(
        TestSourceOptions {
            source_dir: dist.clone(),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();
    assert!(test_report.signature_verified);
    assert_eq!(test_report.packages_tested, 1);
    assert!(test_report.all_passed);

    let site = root.join("site");
    let wrong_site = root.join("wrong-site");
    let mismatch = publish_github_pages(PublishOptions {
        source_dir: dist.clone(),
        out: wrong_site.clone(),
        public_url: "https://different.example/ai-helper/".into(),
        title: None,
    })
    .unwrap_err();
    assert_eq!(mismatch.code, ErrorCode::InvalidUri);
    assert!(!wrong_site.exists());
    let pub_report = publish_github_pages(PublishOptions {
        source_dir: dist,
        out: site.clone(),
        public_url: "https://owner.github.io/ai-helper/".into(),
        title: None,
    })
    .unwrap();
    assert_eq!(pub_report.packages_published, 1);
    assert_eq!(pub_report.games_published, 1);
    assert_eq!(
        pub_report.deep_link_url,
        "fusion://source/add?url=https%3A%2F%2Fowner.github.io%2Fai-helper%2Fsource-index.json"
    );
    assert!(pub_report
        .files_written
        .iter()
        .any(|f| f.starts_with("artifacts/") && site.join(f).is_file()));
    let preset = pub_report.preset_links.get("ai-helper").unwrap();
    assert!(preset.starts_with("fusion://preset?"));
    let html = fs::read_to_string(site.join("index.html")).unwrap();
    assert!(html.contains(&preset.replace('&', "&amp;")));
    assert!(html.contains(&pub_report.deep_link_url));
    assert!(html.contains(&key_identity.public_key));
    assert!(html.contains("Portable package for AI Helper"));
    assert!(html.contains("MIT"));
    assert!(!pub_report
        .files_written
        .iter()
        .any(|f| f.ends_with(".artifacts.json") || f.ends_with(".pem")));

    let published_index: SourceIndex =
        serde_json::from_slice(&fs::read(site.join("source-index.json")).unwrap()).unwrap();
    assert_eq!(
        published_index.packages[0]
            .metadata
            .get("category")
            .and_then(Value::as_str),
        Some("tool")
    );
}

#[tokio::test]
async fn steam_layer_template_packs_and_passes_test_source_with_local_base() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let proj = root.join("steam-src");
    init_project(InitOptions {
        dir: proj.clone(),
        id: "classic-mod".into(),
        title: Some("Classic Mod".into()),
        template: InitTemplate::SteamLayer,
        force: false,
    })
    .unwrap();
    fs::create_dir_all(proj.join("steam-reference")).unwrap();
    fs::write(proj.join("steam-reference/game.exe"), b"MZ-base-game").unwrap();
    fs::create_dir_all(proj.join("mod-files")).unwrap();
    fs::write(proj.join("mod-files/patch.dat"), b"mod-bytes").unwrap();

    let key_dir = root.join("keys");
    fs::create_dir(&key_dir).unwrap();
    let key_path = key_dir.join("classic.pem");
    crate::signatures::keygen(&key_path).unwrap();

    let dist = root.join("dist");
    pack_recipe_async(
        PackOptions {
            recipe: proj.join("fusion.recipe.json"),
            out: dist.clone(),
            signing_key: Some(key_path),
            fetch_external: false,
            external_cache: None,
        },
        None,
    )
    .await
    .unwrap();

    let report = test_source_async(
        TestSourceOptions {
            source_dir: dist,
            local_bases: BTreeMap::from([("base-game".into(), proj.join("steam-reference"))]),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(report.packages_tested, 1);
    assert_eq!(report.profiles_tested, 1);
    assert!(report.all_passed);
}

#[tokio::test]
async fn reference_sources_pack_test_and_publish_end_to_end() {
    let ref_root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/reference-sources");
    let temp = tempfile::tempdir().unwrap();
    let work = temp.path();

    // 1. Portable AI / Non-Game Tool
    let src1 = ref_root.join("01-portable-ai-tool");
    let key1 = work.join("ai-tool.pem");
    let dist1 = work.join("dist-ai-tool");
    let site1 = work.join("site-ai-tool");
    crate::signatures::keygen(&key1).unwrap();
    pack_recipe_async(
        PackOptions {
            recipe: src1.join("fusion.recipe.json"),
            out: dist1.clone(),
            signing_key: Some(key1),
            fetch_external: false,
            external_cache: None,
        },
        None,
    )
    .await
    .unwrap();
    let test1 = test_source_async(
        TestSourceOptions {
            source_dir: dist1.clone(),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(test1.packages_tested, 1);
    assert!(test1.all_passed);
    let pub1 = publish_github_pages(PublishOptions {
        source_dir: dist1,
        out: site1.clone(),
        public_url: "https://blessdevhq.github.io/fusion-ref-ai-tool/".into(),
        title: None,
    })
    .unwrap();
    assert_eq!(pub1.packages_published, 1);
    let index1: SourceIndex =
        serde_json::from_slice(&fs::read(site1.join("source-index.json")).unwrap()).unwrap();
    assert_eq!(
        index1.packages[0]
            .metadata
            .get("category")
            .and_then(Value::as_str),
        Some("ai-tool")
    );
    let html1 = fs::read_to_string(site1.join("index.html")).unwrap();
    let preset1 = pub1.preset_links.get("local-whisper-studio").unwrap();
    assert!(html1.contains(&preset1.replace('&', "&amp;")));

    // 2. Non-Destructive Modpack over Steam/GOG/Epic
    let src2 = ref_root.join("02-steam-modpack");
    let key2 = work.join("steam-modpack.pem");
    let dist2 = work.join("dist-steam-modpack");
    let site2 = work.join("site-steam-modpack");
    crate::signatures::keygen(&key2).unwrap();
    pack_recipe_async(
        PackOptions {
            recipe: src2.join("fusion.recipe.json"),
            out: dist2.clone(),
            signing_key: Some(key2),
            fetch_external: false,
            external_cache: None,
        },
        None,
    )
    .await
    .unwrap();
    let test2 = test_source_async(
        TestSourceOptions {
            source_dir: dist2.clone(),
            local_bases: BTreeMap::from([("base-game".into(), src2.join("test-local-base"))]),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(test2.packages_tested, 1);
    assert_eq!(test2.profiles_tested, 1);
    assert!(test2.all_passed);
    let pub2 = publish_github_pages(PublishOptions {
        source_dir: dist2,
        out: site2.clone(),
        public_url: "https://blessdevhq.github.io/fusion-ref-steam-modpack/".into(),
        title: None,
    })
    .unwrap();
    assert_eq!(pub2.packages_published, 1);
    assert!(fs::read_dir(site2.join("artifacts"))
        .unwrap()
        .next()
        .is_some());
    let index2: SourceIndex =
        serde_json::from_slice(&fs::read(site2.join("source-index.json")).unwrap()).unwrap();
    assert_eq!(
        index2.packages[0]
            .metadata
            .get("category")
            .and_then(Value::as_str),
        Some("modpack")
    );
    let html2 = fs::read_to_string(site2.join("index.html")).unwrap();
    assert!(html2.contains("Local Game Install"));
    let preset2 = pub2.preset_links.get("classic-rpg-remaster").unwrap();
    assert!(html2.contains(&preset2.replace('&', "&amp;")));

    // 3. Fan PC Port / Recompilation with user_provided ROM layer
    let src3 = ref_root.join("03-fan-pc-port-recomp");
    let key3 = work.join("pc-port.pem");
    let dist3 = work.join("dist-pc-port");
    let site3 = work.join("site-pc-port");
    crate::signatures::keygen(&key3).unwrap();
    let build3 = pack_recipe_async(
        PackOptions {
            recipe: src3.join("fusion.recipe.json"),
            out: dist3.clone(),
            signing_key: Some(key3),
            fetch_external: false,
            external_cache: None,
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(build3.artifacts.len(), 2);
    let test3 = test_source_async(
        TestSourceOptions {
            source_dir: dist3.clone(),
            user_files: BTreeMap::from([(
                "user-owned-rom".into(),
                src3.join("test-user-dump/sample-owned.z64"),
            )]),
            raw_paths: BTreeMap::from([("user-owned-rom".into(), "game.z64".into())]),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(test3.packages_tested, 1);
    assert_eq!(test3.profiles_tested, 1);
    assert!(test3.all_passed);
    let pub3 = publish_github_pages(PublishOptions {
        source_dir: dist3,
        out: site3.clone(),
        public_url: "https://blessdevhq.github.io/fusion-ref-pc-port/".into(),
        title: None,
    })
    .unwrap();
    assert_eq!(pub3.packages_published, 1);
    let index3: SourceIndex =
        serde_json::from_slice(&fs::read(site3.join("source-index.json")).unwrap()).unwrap();
    assert_eq!(
        index3.packages[0]
            .metadata
            .get("category")
            .and_then(Value::as_str),
        Some("pc-port")
    );
    let html3 = fs::read_to_string(site3.join("index.html")).unwrap();
    assert!(html3.contains("User Provided"));
    let preset3 = pub3.preset_links.get("classic64-recomp").unwrap();
    assert!(html3.contains(&preset3.replace('&', "&amp;")));
}

#[tokio::test]
async fn standard_v1_external_mirror_layer_verifies_offline_and_omits_binary_from_site() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let key = root.join("author.pem");
    let dist = root.join("dist");
    let site = root.join("site");
    let base_dir = root.join("base-game");
    let external_zip = root.join("cache/external-mod.zip");
    let config_dir = root.join("layers/config");
    fs::create_dir_all(&base_dir).unwrap();
    fs::create_dir_all(external_zip.parent().unwrap()).unwrap();
    fs::create_dir_all(&config_dir).unwrap();
    fs::write(base_dir.join("game.exe"), b"MZ-base-game").unwrap();
    fs::write(config_dir.join("user.ini"), b"[Settings]\nquality=high\n").unwrap();

    write_zip(&external_zip, &[("dinput8.dll", b"MZ-external-injector")]);

    crate::signatures::keygen(&key).unwrap();
    let recipe = json!({
        "base_url": "https://author.example/gta4-remaster/",
        "source_info": {
            "id": "ext-v1-source",
            "name": "External Mirror v1 Source"
        },
        "packages": [
            {
                "id": "ext-v1-pack",
                "title": "External Mirror Pack",
                "version": "1.1.0",
                "platform": "pc",
                "launch": {
                    "id": "default",
                    "executable": "game.exe",
                    "args": [],
                    "role": "primary"
                },
                "layers": [
                    {
                        "id": "base-game",
                        "kind": "base",
                        "local_locator": {
                            "store": "manual",
                            "path_hints": ["base-game"],
                            "reference_dir": base_dir,
                            "key_files": [{ "path": "game.exe", "role": "main_executable" }]
                        }
                    },
                    {
                        "id": "ext-mod",
                        "kind": "mod",
                        "depends_on": ["base-game"],
                        "local_path": external_zip,
                        "archive": "zip",
                        "mount_path": "",
                        "mirrors": ["https://github.com/example/mod/releases/download/v1.0/mod.zip"],
                        "critical_files": [{ "path": "dinput8.dll", "role": "injector_dll" }]
                    },
                    {
                        "id": "config",
                        "kind": "mod",
                        "depends_on": ["ext-mod"],
                        "local_path": config_dir,
                        "archive": "zip",
                        "mount_path": "",
                        "writable_copy_paths": ["user.ini"]
                    }
                ]
            }
        ]
    });
    let recipe_path = root.join("fusion.recipe.json");
    fs::write(&recipe_path, serde_json::to_vec_pretty(&recipe).unwrap()).unwrap();

    let build = pack_recipe_async(
        PackOptions {
            recipe: recipe_path,
            out: dist.clone(),
            signing_key: Some(key),
            fetch_external: false,
            external_cache: None,
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(build.artifacts.len(), 2);

    let report = test_source_async(
        TestSourceOptions {
            source_dir: dist.clone(),
            package_id: None,
            allow_network: false,
            local_bases: BTreeMap::from([("base-game".into(), base_dir)]),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();
    assert!(report.all_passed);

    let ext_digest = build
        .artifacts
        .iter()
        .find(|a| a.layer_id == "ext-mod")
        .unwrap()
        .transport_digest
        .value
        .clone();
    let cfg_digest = build
        .artifacts
        .iter()
        .find(|a| a.layer_id == "config")
        .unwrap()
        .transport_digest
        .value
        .clone();

    let pub_report = publish_github_pages(PublishOptions {
        source_dir: dist,
        out: site.clone(),
        public_url: "https://author.example/gta4-remaster/".into(),
        title: None,
    })
    .unwrap();
    assert_eq!(pub_report.packages_published, 1);

    assert!(!site
        .join("artifacts")
        .join(format!("{ext_digest}.zip"))
        .exists());
    assert!(site
        .join("artifacts")
        .join(format!("{cfg_digest}.zip"))
        .is_file());
    let html = fs::read_to_string(site.join("index.html")).unwrap();
    assert!(html.contains("Pinned External HTTPS"));
    assert!(html.contains("Source Hosted"));
}

#[tokio::test]
async fn multi_package_test_source_scopes_overrides_and_rejects_unknown_layer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let key = root.join("multi.pem");
    let dist = root.join("dist");
    let base_dir = root.join("base-a");
    let standalone_dir = root.join("pkg-b");
    fs::create_dir_all(&base_dir).unwrap();
    fs::create_dir_all(&standalone_dir).unwrap();
    fs::write(base_dir.join("game.exe"), b"MZ-base-a").unwrap();
    fs::write(standalone_dir.join("tool.exe"), b"MZ-tool-b").unwrap();

    crate::signatures::keygen(&key).unwrap();
    let recipe = json!({
        "base_url": "https://multi.example/src/",
        "source_info": {
            "id": "multi-pkg-source",
            "name": "Multi Package Source"
        },
        "packages": [
            {
                "id": "pkg-mod",
                "title": "Modded Package",
                "version": "1.0.0",
                "launch": { "id": "default", "executable": "game.exe", "args": [], "role": "primary" },
                "layers": [{
                    "id": "base-a",
                    "kind": "base",
                    "local_locator": {
                        "store": "manual",
                        "reference_dir": base_dir,
                        "key_files": [{ "path": "game.exe", "role": "main_executable" }]
                    }
                }]
            },
            {
                "id": "pkg-standalone",
                "title": "Standalone Package",
                "version": "1.0.0",
                "launch": { "id": "default", "executable": "tool.exe", "args": [], "role": "primary" },
                "layers": [{
                    "id": "tool-runtime",
                    "kind": "runtime",
                    "local_path": standalone_dir,
                    "archive": "zip",
                    "auto_main_executable": true
                }]
            }
        ]
    });
    let recipe_path = root.join("fusion.recipe.json");
    fs::write(&recipe_path, serde_json::to_vec_pretty(&recipe).unwrap()).unwrap();

    pack_recipe_async(
        PackOptions {
            recipe: recipe_path,
            out: dist.clone(),
            signing_key: Some(key),
            fetch_external: false,
            external_cache: None,
        },
        None,
    )
    .await
    .unwrap();

    let report = test_source_async(
        TestSourceOptions {
            source_dir: dist.clone(),
            local_bases: BTreeMap::from([("base-a".into(), base_dir)]),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(report.packages_tested, 2);
    assert!(report.all_passed);

    let err = test_source_async(
        TestSourceOptions {
            source_dir: dist,
            local_bases: BTreeMap::from([("no-such-layer".into(), standalone_dir)]),
            ..Default::default()
        },
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownAddon);
}
