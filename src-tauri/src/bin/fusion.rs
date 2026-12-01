//! Unified Fusion authoring CLI over the shared `fusion-source-core` library.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use fusion_source_core::cli_authoring::{
    init_project, pack_recipe_async, pin_external_zip_async, publish_github_pages,
    resolve_github_release_asset_async, run_async, test_source_async,
    verify_source_clean_install_async, CleanVerifyOptions, InitOptions, InitTemplate, PackOptions,
    PinOptions, PublishOptions, TestSourceOptions,
};
use fusion_source_core::packer::{
    ArtifactInspectionOptions, PackerAttestationRecipe, PackerCriticalFile, PackerEngine,
};
use fusion_source_core::schema::{ArchiveFormat, CriticalFileRole, SCHEMA_VERSION};
use fusion_source_core::{signatures, ErrorCode, FusionError};

const HELP: &str = r#"fusion — Fusion Source v1 authoring, verification and publishing CLI

Usage:
  fusion init --dir <dir> --id <id> [--title <name>] [--template portable-tool|external-github|managed-portable|steam-layer] [--force]
  fusion keygen --out <private.pem>
  fusion inspect --file <path> [--critical <rel_path>:<role>]... [--archive raw|zip|seven_zip] [--raw-path <rel_path>] [--auto-main-executable] [--release-id <id> --tag <tag> --asset-id <id> --asset-url <https_url>]
  fusion pin --url <https_zip_url> [--file <local.zip>] [--cache-dir <dir>] [--source-root <rel>] [--mount-path <rel>] [--layer-id <id>] [--executable <rel>] [--recipe <fusion.recipe.json>] [--package <id> | --game <id>] [--version <ver>]
  fusion pin-github --repo <owner/name> [--tag <tag>] --asset <filename_or_glob> [--cache-dir <dir>] [--source-root <rel>] [--mount-path <rel>] [--layer-id <id>] [--executable <rel>] [--recipe <fusion.recipe.json>] [--package <id> | --game <id>] [--version <ver>] [--dry-run]
  fusion pack --recipe <fusion.recipe.json|toml> --out <dist_dir> [--signing-key <private.pem>] [--fetch-external] [--external-cache <dir>]
  fusion test --source-dir <dist_dir> [--package <id> | --game <id>] [--build-profile <id>] [--controls-profile <id>] [--external-cache <dir>] [--allow-network] [--approve-env <NAME>]... [--local-base <layer>=<dir>]... [--user-file <layer>=<path>]... [--raw-path <layer>=<rel>]...
  fusion verify --source-dir <dist_dir> [--clean-install] [--package <id> | --game <id>] [--build-profile <id>] [--controls-profile <id>] [--external-cache <dir>] [--allow-network] [--approve-env <NAME>]... [--local-base <layer>=<dir>]... [--user-file <layer>=<path>]... [--raw-path <layer>=<rel>]...
  fusion publish --source-dir <dist_dir> --out <site_dir> --public-url <https://...> [--title <name>]
  fusion --version

Output is structured JSON on stdout; typed FusionError diagnostics are JSON on stderr.
Exit codes: 0 success, 1 operation/verification failure, 2 invalid arguments.
Signing key: --signing-key takes priority over FUSION_SIGNING_KEY and FUSION_PACKER_SIGNING_KEY.
"#;

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help,
    Version,
    Keygen {
        out: PathBuf,
    },
    Init {
        dir: PathBuf,
        id: String,
        title: Option<String>,
        template: InitTemplate,
        force: bool,
    },
    Inspect {
        file: PathBuf,
        options: Box<ArtifactInspectionOptions>,
    },
    Pin {
        url: String,
        local_file: Option<PathBuf>,
        cache_dir: PathBuf,
        source_root: Option<String>,
        mount_path: String,
        layer_id: String,
        executable: Option<String>,
        recipe: Option<PathBuf>,
        game_id: Option<String>,
        version: Option<String>,
    },
    PinGithub {
        repo: String,
        tag: Option<String>,
        asset: String,
        cache_dir: PathBuf,
        source_root: Option<String>,
        mount_path: String,
        layer_id: String,
        executable: Option<String>,
        recipe: Option<PathBuf>,
        game_id: Option<String>,
        version: Option<String>,
        dry_run: bool,
    },
    Pack {
        recipe: PathBuf,
        out: PathBuf,
        signing_key: Option<PathBuf>,
        fetch_external: bool,
        external_cache: Option<PathBuf>,
    },
    Test {
        source_dir: PathBuf,
        package_id: Option<String>,
        build_profile: Option<String>,
        controls_profile: Option<String>,
        external_cache: Option<PathBuf>,
        allow_network: bool,
        approve_env: Vec<String>,
        local_bases: BTreeMap<String, PathBuf>,
        user_files: BTreeMap<String, PathBuf>,
        raw_paths: BTreeMap<String, String>,
    },
    Verify {
        source_dir: PathBuf,
        clean_install: bool,
        game_id: Option<String>,
        build_profile: Option<String>,
        controls_profile: Option<String>,
        external_cache: Option<PathBuf>,
        allow_network: bool,
        approve_env: Vec<String>,
        local_bases: BTreeMap<String, PathBuf>,
        user_files: BTreeMap<String, PathBuf>,
        raw_paths: BTreeMap<String, String>,
    },
    Publish {
        source_dir: PathBuf,
        out: PathBuf,
        public_url: String,
        title: Option<String>,
    },
}

fn argument_error(message: impl Into<String>) -> FusionError {
    FusionError::new(ErrorCode::InvalidManifest, message)
        .with_detail("context", "cli_arguments")
        .with_detail("help", "Run fusion --help for usage.")
}

fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Command, FusionError> {
    let mut arguments = arguments.into_iter();
    let Some(command) = arguments.next() else {
        return Ok(Command::Help);
    };
    if command == "--help" || command == "-h" || command == "help" {
        return Ok(Command::Help);
    }
    if command == "--version" || command == "-V" || command == "version" {
        return Ok(Command::Version);
    }
    let command = command
        .to_str()
        .ok_or_else(|| argument_error("Command must be Unicode."))?;
    let (allowed, flags, repeatable): (&[&str], &[&str], &[&str]) = match command {
        "keygen" => (&["--out"], &[], &[]),
        "init" => (
            &["--dir", "--id", "--title", "--template", "--force"],
            &["--force"],
            &[],
        ),
        "inspect" => (
            &[
                "--file",
                "--critical",
                "--archive",
                "--raw-path",
                "--auto-main-executable",
                "--release-id",
                "--tag",
                "--asset-id",
                "--asset-url",
            ],
            &["--auto-main-executable"],
            &["--critical"],
        ),
        "pin" => (
            &[
                "--url",
                "--file",
                "--cache-dir",
                "--source-root",
                "--mount-path",
                "--layer-id",
                "--executable",
                "--recipe",
                "--package",
                "--game",
                "--version",
            ],
            &[],
            &[],
        ),
        "pin-github" => (
            &[
                "--repo",
                "--tag",
                "--asset",
                "--cache-dir",
                "--source-root",
                "--mount-path",
                "--layer-id",
                "--executable",
                "--recipe",
                "--package",
                "--game",
                "--version",
                "--dry-run",
            ],
            &["--dry-run"],
            &[],
        ),
        "pack" => (
            &[
                "--recipe",
                "--out",
                "--signing-key",
                "--fetch-external",
                "--external-cache",
            ],
            &["--fetch-external"],
            &[],
        ),
        "test" => (
            &[
                "--source-dir",
                "--package",
                "--game",
                "--build-profile",
                "--controls-profile",
                "--external-cache",
                "--allow-network",
                "--approve-env",
                "--local-base",
                "--user-file",
                "--raw-path",
            ],
            &["--allow-network"],
            &["--approve-env", "--local-base", "--user-file", "--raw-path"],
        ),
        "verify" => (
            &[
                "--source-dir",
                "--clean-install",
                "--package",
                "--game",
                "--build-profile",
                "--controls-profile",
                "--external-cache",
                "--allow-network",
                "--approve-env",
                "--local-base",
                "--user-file",
                "--raw-path",
            ],
            &["--clean-install", "--allow-network"],
            &["--approve-env", "--local-base", "--user-file", "--raw-path"],
        ),
        "publish" => (
            &["--source-dir", "--out", "--public-url", "--title"],
            &[],
            &[],
        ),
        _ => return Err(argument_error(format!("Unknown command: {command}"))),
    };

    let mut values = BTreeMap::<String, Vec<OsString>>::new();
    while let Some(option) = arguments.next() {
        if option == "--help" || option == "-h" {
            return Ok(Command::Help);
        }
        let option = option
            .to_str()
            .ok_or_else(|| argument_error("Option names must be Unicode."))?;
        if !allowed.contains(&option) {
            return Err(argument_error(format!(
                "Unknown option for {command}: {option}"
            )));
        }
        if values.contains_key(option) && !repeatable.contains(&option) {
            return Err(argument_error(format!("Option supplied twice: {option}")));
        }
        let value = if flags.contains(&option) {
            OsString::from("true")
        } else {
            let value = arguments
                .next()
                .ok_or_else(|| argument_error(format!("Missing value for {option}")))?;
            if value.to_string_lossy().starts_with("--") {
                return Err(argument_error(format!("Missing value for {option}")));
            }
            value
        };
        values.entry(option.to_owned()).or_default().push(value);
    }

    let required_path = |key: &str| -> Result<PathBuf, FusionError> {
        let value = values
            .get(key)
            .and_then(|v| v.first())
            .ok_or_else(|| argument_error(format!("Required option: {key}")))?;
        if value.is_empty() {
            return Err(argument_error(format!("Empty path for {key}")));
        }
        Ok(PathBuf::from(value))
    };
    let optional_path = |key: &str| -> Result<Option<PathBuf>, FusionError> {
        values
            .get(key)
            .and_then(|v| v.first())
            .map(|value| {
                if value.is_empty() {
                    return Err(argument_error(format!("Empty path for {key}")));
                }
                Ok(PathBuf::from(value))
            })
            .transpose()
    };
    let required_string = |key: &str| -> Result<String, FusionError> {
        let value = values
            .get(key)
            .and_then(|v| v.first())
            .ok_or_else(|| argument_error(format!("Required option: {key}")))?;
        value
            .to_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| argument_error(format!("{key} requires nonempty Unicode text.")))
    };
    let optional_string = |key: &str, allow_empty: bool| -> Result<Option<String>, FusionError> {
        values
            .get(key)
            .and_then(|v| v.first())
            .map(|value| {
                value
                    .to_str()
                    .filter(|s| allow_empty || !s.is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| argument_error(format!("{key} requires valid text.")))
            })
            .transpose()
    };

    let parse_kv_pairs = |key: &str| -> Result<BTreeMap<String, String>, FusionError> {
        let mut out = BTreeMap::new();
        for value in values.get(key).into_iter().flatten() {
            let text = value
                .to_str()
                .ok_or_else(|| argument_error(format!("{key} requires valid Unicode text.")))?;
            let (lhs, rhs) = text
                .split_once('=')
                .ok_or_else(|| argument_error(format!("{key} expects <layer_id>=<value>.")))?;
            if lhs.is_empty() || rhs.is_empty() {
                return Err(argument_error(format!(
                    "{key} requires non-empty layer ID and value."
                )));
            }
            if out.insert(lhs.to_owned(), rhs.to_owned()).is_some() {
                return Err(argument_error(format!(
                    "{key} received duplicate layer ID '{lhs}'."
                )));
            }
        }
        Ok(out)
    };
    let resolve_target_package = |pkg: Option<String>, game: Option<String>| match (pkg, game) {
        (Some(_), Some(_)) => Err(argument_error("Pass either --package or --game, not both.")),
        (Some(id), None) | (None, Some(id)) => Ok(Some(id)),
        (None, None) => Ok(None),
    };

    match command {
        "keygen" => Ok(Command::Keygen {
            out: required_path("--out")?,
        }),
        "init" => {
            let template = match optional_string("--template", false)? {
                Some(raw) => InitTemplate::parse(&raw)?,
                None => InitTemplate::ExternalGithub,
            };
            Ok(Command::Init {
                dir: required_path("--dir")?,
                id: required_string("--id")?,
                title: optional_string("--title", false)?,
                template,
                force: values.contains_key("--force"),
            })
        }
        "inspect" => {
            let archive = optional_string("--archive", false)?
                .map(|value| match value.as_str() {
                    "raw" => Ok(ArchiveFormat::Raw),
                    "zip" => Ok(ArchiveFormat::Zip),
                    "seven_zip" | "7z" => Ok(ArchiveFormat::SevenZip),
                    _ => Err(argument_error("--archive must be raw, zip or seven_zip.")),
                })
                .transpose()?;
            let critical_files = values
                .get("--critical")
                .into_iter()
                .flatten()
                .map(|value| {
                    let value = value
                        .to_str()
                        .ok_or_else(|| argument_error("Critical paths must be Unicode."))?;
                    let (path, role) = value.rsplit_once(':').ok_or_else(|| {
                        argument_error("--critical expects <relative_path>:<role>.")
                    })?;
                    let role = match role {
                        "main_executable" | "MainExecutable" => CriticalFileRole::MainExecutable,
                        "injector_dll" | "InjectorDll" => CriticalFileRole::InjectorDll,
                        "core_library" | "CoreLibrary" => CriticalFileRole::CoreLibrary,
                        _ => {
                            return Err(argument_error(
                                "Unknown critical role. Use main_executable, injector_dll or core_library.",
                            ))
                        }
                    };
                    Ok(PackerCriticalFile {
                        path: path.to_owned(),
                        role,
                    })
                })
                .collect::<Result<Vec<_>, FusionError>>()?;
            let release_id = optional_string("--release-id", false)?;
            let release_tag = optional_string("--tag", false)?;
            let asset_id = optional_string("--asset-id", false)?;
            let asset_url = optional_string("--asset-url", false)?;
            let attestation = match (release_id, release_tag, asset_id, asset_url) {
                (None, None, None, None) => None,
                (Some(release_id), Some(tag), Some(asset_id), Some(asset_url)) => {
                    Some(PackerAttestationRecipe {
                        release_id,
                        release_tag: Some(tag),
                        asset_id,
                        asset_url,
                        tool_versions: BTreeMap::new(),
                    })
                }
                _ => {
                    return Err(argument_error(
                        "Attestation requires --release-id, --tag, --asset-id and --asset-url together.",
                    ))
                }
            };
            Ok(Command::Inspect {
                file: required_path("--file")?,
                options: Box::new(ArtifactInspectionOptions {
                    archive,
                    raw_path: optional_string("--raw-path", false)?,
                    critical_files,
                    auto_main_executable: values.contains_key("--auto-main-executable"),
                    attestation,
                    archive_subpath: None,
                }),
            })
        }
        "pin" => Ok(Command::Pin {
            url: required_string("--url")?,
            local_file: optional_path("--file")?,
            cache_dir: optional_path("--cache-dir")?
                .unwrap_or_else(|| PathBuf::from(".fusion-cache")),
            source_root: optional_string("--source-root", true)?,
            mount_path: optional_string("--mount-path", true)?.unwrap_or_else(|| "app".into()),
            layer_id: optional_string("--layer-id", false)?.unwrap_or_else(|| "runtime".into()),
            executable: optional_string("--executable", false)?,
            recipe: optional_path("--recipe")?,
            game_id: resolve_target_package(
                optional_string("--package", false)?,
                optional_string("--game", false)?,
            )?,
            version: optional_string("--version", false)?,
        }),
        "pin-github" => Ok(Command::PinGithub {
            repo: required_string("--repo")?,
            tag: optional_string("--tag", false)?,
            asset: required_string("--asset")?,
            cache_dir: optional_path("--cache-dir")?
                .unwrap_or_else(|| PathBuf::from(".fusion-cache")),
            source_root: optional_string("--source-root", true)?,
            mount_path: optional_string("--mount-path", true)?.unwrap_or_else(|| "app".into()),
            layer_id: optional_string("--layer-id", false)?.unwrap_or_else(|| "runtime".into()),
            executable: optional_string("--executable", false)?,
            recipe: optional_path("--recipe")?,
            game_id: resolve_target_package(
                optional_string("--package", false)?,
                optional_string("--game", false)?,
            )?,
            version: optional_string("--version", false)?,
            dry_run: values.contains_key("--dry-run"),
        }),
        "pack" => Ok(Command::Pack {
            recipe: required_path("--recipe")?,
            out: required_path("--out")?,
            signing_key: optional_path("--signing-key")?,
            fetch_external: values.contains_key("--fetch-external"),
            external_cache: optional_path("--external-cache")?,
        }),
        "test" => {
            let approve_env = values
                .get("--approve-env")
                .into_iter()
                .flatten()
                .map(|value| {
                    value
                        .to_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .ok_or_else(|| {
                            argument_error("--approve-env requires nonempty Unicode names.")
                        })
                })
                .collect::<Result<Vec<_>, FusionError>>()?;
            let local_bases = parse_kv_pairs("--local-base")?
                .into_iter()
                .map(|(k, v)| (k, PathBuf::from(v)))
                .collect();
            let user_files = parse_kv_pairs("--user-file")?
                .into_iter()
                .map(|(k, v)| (k, PathBuf::from(v)))
                .collect();
            let raw_paths = parse_kv_pairs("--raw-path")?;
            Ok(Command::Test {
                source_dir: required_path("--source-dir")?,
                package_id: resolve_target_package(
                    optional_string("--package", false)?,
                    optional_string("--game", false)?,
                )?,
                build_profile: optional_string("--build-profile", false)?,
                controls_profile: optional_string("--controls-profile", false)?,
                external_cache: optional_path("--external-cache")?,
                allow_network: values.contains_key("--allow-network"),
                approve_env,
                local_bases,
                user_files,
                raw_paths,
            })
        }
        "verify" => {
            let approve_env = values
                .get("--approve-env")
                .into_iter()
                .flatten()
                .map(|value| {
                    value
                        .to_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .ok_or_else(|| {
                            argument_error("--approve-env requires nonempty Unicode names.")
                        })
                })
                .collect::<Result<Vec<_>, FusionError>>()?;
            let local_bases = parse_kv_pairs("--local-base")?
                .into_iter()
                .map(|(k, v)| (k, PathBuf::from(v)))
                .collect();
            let user_files = parse_kv_pairs("--user-file")?
                .into_iter()
                .map(|(k, v)| (k, PathBuf::from(v)))
                .collect();
            let raw_paths = parse_kv_pairs("--raw-path")?;
            Ok(Command::Verify {
                source_dir: required_path("--source-dir")?,
                clean_install: values.contains_key("--clean-install"),
                game_id: resolve_target_package(
                    optional_string("--package", false)?,
                    optional_string("--game", false)?,
                )?,
                build_profile: optional_string("--build-profile", false)?,
                controls_profile: optional_string("--controls-profile", false)?,
                external_cache: optional_path("--external-cache")?,
                allow_network: values.contains_key("--allow-network"),
                approve_env,
                local_bases,
                user_files,
                raw_paths,
            })
        }
        "publish" => Ok(Command::Publish {
            source_dir: required_path("--source-dir")?,
            out: required_path("--out")?,
            public_url: required_string("--public-url")?,
            title: optional_string("--title", false)?,
        }),
        _ => unreachable!("known command"),
    }
}

fn run(command: Command) -> Result<(), FusionError> {
    let output = match command {
        Command::Help => {
            print!("{HELP}");
            return Ok(());
        }
        Command::Version => Ok(serde_json::json!({
            "name": "fusion",
            "version": env!("CARGO_PKG_VERSION"),
            "schemaVersion": SCHEMA_VERSION
        })),
        Command::Keygen { out } => {
            let report = signatures::keygen(&out)?;
            Ok(serde_json::json!({
                "private_key_path": report.private_key_path,
                "public_key": report.public_key,
                "backup_guidance": {
                    "keyPath": report.private_key_path,
                    "permissions": "owner-only",
                    "summary": "Keep this Ed25519 PKCS#8 PEM private key outside repositories and publication directories, and store an encrypted offline backup.",
                    "ciSecretName": "FUSION_SIGNING_KEY_PEM"
                }
            }))
        }
        Command::Init {
            dir,
            id,
            title,
            template,
            force,
        } => serde_json::to_value(init_project(InitOptions {
            dir,
            id,
            title,
            template,
            force,
        })?),
        Command::Inspect { file, options } => {
            serde_json::to_value(PackerEngine::new().inspect_artifact(&file, &options)?)
        }
        Command::Pin {
            url,
            local_file,
            cache_dir,
            source_root,
            mount_path,
            layer_id,
            executable,
            recipe,
            game_id,
            version,
        } => {
            let report = run_async(pin_external_zip_async(
                PinOptions {
                    url,
                    local_file,
                    cache_dir,
                    source_root,
                    mount_path,
                    layer_id,
                    executable,
                    recipe,
                    game_id,
                    version,
                },
                None,
            ))?;
            serde_json::to_value(report)
        }
        Command::PinGithub {
            repo,
            tag,
            asset,
            cache_dir,
            source_root,
            mount_path,
            layer_id,
            executable,
            recipe,
            game_id,
            version,
            dry_run,
        } => {
            let resolved = run_async(resolve_github_release_asset_async(
                &repo,
                tag.as_deref(),
                &asset,
            ))?;
            if dry_run {
                serde_json::to_value(resolved)
            } else {
                let effective_version = version.or_else(|| {
                    recipe.as_ref().and_then(|_| {
                        let clean = resolved.tag.trim_start_matches('v').trim();
                        (!clean.is_empty()).then(|| clean.to_owned())
                    })
                });
                let report = run_async(pin_external_zip_async(
                    PinOptions {
                        url: resolved.download_url.clone(),
                        local_file: None,
                        cache_dir,
                        source_root,
                        mount_path,
                        layer_id,
                        executable,
                        recipe,
                        game_id,
                        version: effective_version,
                    },
                    None,
                ))?;
                serde_json::to_value(serde_json::json!({
                    "github": resolved,
                    "pin": report,
                }))
            }
        }
        Command::Pack {
            recipe,
            out,
            signing_key,
            fetch_external,
            external_cache,
        } => {
            let signing_key = signing_key
                .or_else(|| std::env::var_os("FUSION_SIGNING_KEY").map(PathBuf::from))
                .or_else(|| std::env::var_os("FUSION_PACKER_SIGNING_KEY").map(PathBuf::from));
            serde_json::to_value(run_async(pack_recipe_async(
                PackOptions {
                    recipe,
                    out,
                    signing_key,
                    fetch_external,
                    external_cache,
                },
                None,
            ))?)
        }
        Command::Test {
            source_dir,
            package_id,
            build_profile,
            controls_profile,
            external_cache,
            allow_network,
            approve_env,
            local_bases,
            user_files,
            raw_paths,
        } => {
            let report = run_async(test_source_async(
                TestSourceOptions {
                    source_dir,
                    package_id,
                    build_profile,
                    controls_profile,
                    external_cache,
                    allow_network,
                    approve_env,
                    local_bases,
                    user_files,
                    raw_paths,
                },
                None,
            ))?;
            serde_json::to_value(report)
        }
        Command::Verify {
            source_dir,
            clean_install,
            game_id,
            build_profile,
            controls_profile,
            external_cache,
            allow_network,
            approve_env,
            local_bases,
            user_files,
            raw_paths,
        } => {
            if clean_install {
                let report = run_async(verify_source_clean_install_async(
                    CleanVerifyOptions {
                        source_dir,
                        game_id,
                        build_profile,
                        controls_profile,
                        external_cache,
                        allow_network,
                        approve_env,
                        local_bases,
                        user_files,
                        raw_paths,
                    },
                    None,
                ))?;
                serde_json::to_value(report)
            } else {
                serde_json::to_value(PackerEngine::new().verify(&source_dir)?)
            }
        }
        Command::Publish {
            source_dir,
            out,
            public_url,
            title,
        } => serde_json::to_value(publish_github_pages(PublishOptions {
            source_dir,
            out,
            public_url,
            title,
        })?),
    }
    .map_err(|e| FusionError::new(ErrorCode::InvalidJson, e.to_string()))?;

    println!(
        "{}",
        serde_json::to_string_pretty(&output)
            .map_err(|e| FusionError::new(ErrorCode::InvalidJson, e.to_string()))?
    );
    Ok(())
}

fn diagnostic(error: &FusionError) {
    eprintln!(
        "{}",
        serde_json::to_string(error).unwrap_or_else(|_| error.to_string())
    );
}

fn main() -> ExitCode {
    match parse(std::env::args_os().skip(1)) {
        Err(error) => {
            diagnostic(&error);
            ExitCode::from(2)
        }
        Ok(command) => match run(command) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                diagnostic(&error);
                ExitCode::from(1)
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_all_subcommands_and_flags() {
        assert_eq!(parse(args(&[])).unwrap(), Command::Help);
        assert_eq!(parse(args(&["--version"])).unwrap(), Command::Version);
        assert_eq!(
            parse(args(&[
                "init",
                "--dir",
                "proj",
                "--id",
                "my-tool",
                "--template",
                "portable-tool",
            ]))
            .unwrap(),
            Command::Init {
                dir: PathBuf::from("proj"),
                id: "my-tool".into(),
                title: None,
                template: InitTemplate::PortableTool,
                force: false,
            }
        );
        assert_eq!(
            parse(args(&[
                "init",
                "--dir",
                "proj",
                "--id",
                "my-mod",
                "--template",
                "steam-layer",
                "--force"
            ]))
            .unwrap(),
            Command::Init {
                dir: PathBuf::from("proj"),
                id: "my-mod".into(),
                title: None,
                template: InitTemplate::SteamLayer,
                force: true,
            }
        );
        assert!(matches!(
            parse(args(&[
                "inspect",
                "--file",
                "pkg.zip",
                "--critical",
                "bin/app.exe:main_executable",
                "--critical",
                "lib.dll:core_library",
                "--auto-main-executable",
                "--release-id",
                "42",
                "--tag",
                "v1",
                "--asset-id",
                "99",
                "--asset-url",
                "https://example.org/pkg.zip",
            ]))
            .unwrap(),
            Command::Inspect { .. }
        ));
        assert_eq!(
            parse(args(&[
                "pin-github",
                "--repo",
                "owner/repo",
                "--tag",
                "v1",
                "--asset",
                "*.zip",
                "--dry-run"
            ]))
            .unwrap(),
            Command::PinGithub {
                repo: "owner/repo".into(),
                tag: Some("v1".into()),
                asset: "*.zip".into(),
                cache_dir: PathBuf::from(".fusion-cache"),
                source_root: None,
                mount_path: "app".into(),
                layer_id: "runtime".into(),
                executable: None,
                recipe: None,
                game_id: None,
                version: None,
                dry_run: true,
            }
        );
        assert_eq!(
            parse(args(&[
                "pack",
                "--recipe",
                "fusion.recipe.json",
                "--out",
                "dist",
                "--fetch-external",
                "--external-cache",
                ".fusion-cache"
            ]))
            .unwrap(),
            Command::Pack {
                recipe: PathBuf::from("fusion.recipe.json"),
                out: PathBuf::from("dist"),
                signing_key: None,
                fetch_external: true,
                external_cache: Some(PathBuf::from(".fusion-cache")),
            }
        );
        assert_eq!(
            parse(args(&[
                "test",
                "--source-dir",
                "dist",
                "--package",
                "my-tool",
                "--approve-env",
                "DATA_DIR",
                "--local-base",
                "base=F:\\Steam\\Game",
                "--user-file",
                "rom=F:\\Roms\\game.bin",
                "--raw-path",
                "rom=game.bin",
            ]))
            .unwrap(),
            Command::Test {
                source_dir: PathBuf::from("dist"),
                package_id: Some("my-tool".into()),
                build_profile: None,
                controls_profile: None,
                external_cache: None,
                allow_network: false,
                approve_env: vec!["DATA_DIR".into()],
                local_bases: BTreeMap::from([("base".into(), PathBuf::from("F:\\Steam\\Game"))]),
                user_files: BTreeMap::from([("rom".into(), PathBuf::from("F:\\Roms\\game.bin"))]),
                raw_paths: BTreeMap::from([("rom".into(), "game.bin".into())]),
            }
        );
        assert_eq!(
            parse(args(&[
                "verify",
                "--source-dir",
                "dist",
                "--clean-install",
                "--approve-env",
                "DATA_DIR",
                "--approve-env",
                "SAVE_DIR"
            ]))
            .unwrap(),
            Command::Verify {
                source_dir: PathBuf::from("dist"),
                clean_install: true,
                game_id: None,
                build_profile: None,
                controls_profile: None,
                external_cache: None,
                allow_network: false,
                approve_env: vec!["DATA_DIR".into(), "SAVE_DIR".into()],
                local_bases: BTreeMap::new(),
                user_files: BTreeMap::new(),
                raw_paths: BTreeMap::new(),
            }
        );
        assert_eq!(
            parse(args(&[
                "publish",
                "--source-dir",
                "dist",
                "--out",
                "site",
                "--public-url",
                "https://owner.github.io/repo/"
            ]))
            .unwrap(),
            Command::Publish {
                source_dir: PathBuf::from("dist"),
                out: PathBuf::from("site"),
                public_url: "https://owner.github.io/repo/".into(),
                title: None,
            }
        );
    }

    #[test]
    fn rejects_unknown_duplicate_and_missing_arguments() {
        for bad in [
            &["nope"][..],
            &["init", "--dir", "proj"][..],
            &[
                "pack", "--recipe", "r.json", "--recipe", "r2.json", "--out", "dist",
            ][..],
            &["publish", "--source-dir", "dist", "--out", "site"][..],
            &["pin", "--url", "--file", "a.zip"][..],
            &[
                "test",
                "--source-dir",
                "dist",
                "--package",
                "a",
                "--game",
                "b",
            ][..],
            &["test", "--source-dir", "dist", "--local-base", "missing_eq"][..],
            &[
                "test",
                "--source-dir",
                "dist",
                "--local-base",
                "base=a",
                "--local-base",
                "base=b",
            ][..],
            &["inspect", "--file", "a.zip", "--tag", "v1"][..],
        ] {
            assert_eq!(
                parse(args(bad)).unwrap_err().code,
                ErrorCode::InvalidManifest,
                "accepted invalid args: {bad:?}"
            );
        }
    }
}
