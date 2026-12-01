# `fusion` CLI: Unified Authoring, Testing & Publishing

The unified `fusion` binary exposes domain-neutral Fusion Source v1.0 authoring (`init`, `keygen`, `inspect`, `pin`, `pin-github`, `pack`), clean-install verification (`test`, `verify`), and static GitHub Pages publication (`publish`) over the same shared `fusion-source-core` engine used by Fusion Launcher.

See the [bilingual author quickstart](authoring-quickstart.md) and the [local game + mod template](../examples/templates/local-game-mod/README.md). Set the final `base_url` in the recipe **before** packing; `publish` does not rewrite signed URLs or upload to GitHub.

## Build

```powershell
cargo build --manifest-path src-tauri/Cargo.toml --bin fusion
./target/debug/fusion.exe --help
```

All commands print structured JSON to `stdout` and typed `FusionError` JSON to `stderr`.
Exit codes: `0` success, `1` build/verification failure, `2` invalid CLI arguments.
Signing key lookup order for `pack`: `--signing-key` > `FUSION_SIGNING_KEY` > `FUSION_PACKER_SIGNING_KEY`.

## Quickstart Workflows

### 1. Portable Non-Game / AI Tool (`portable-tool`)

```powershell
fusion init --dir ./my-tool --id my-tool --title "My Tool" --template portable-tool
fusion keygen --out ../keys/my-tool.pem
fusion pack --recipe ./my-tool/fusion.recipe.json --out ./my-tool/dist --signing-key ../keys/my-tool.pem
fusion test --source-dir ./my-tool/dist
fusion publish --source-dir ./my-tool/dist --out ./my-tool/site --public-url https://OWNER.github.io/REPO/
```

### 2. Zero-Rehosting GitHub Release Pinning (`external-github`)

You do **not** need your own CDN or to re-upload multi-gigabyte release archives to publish a Fusion Source. Pin upstream GitHub Releases by `mirrors` URL + verified cached archive digest (`<transport_blake3>.zip`), keep the signed `source-index.json` + manifests on free **GitHub Pages**, and let Fusion Launcher download payloads directly from GitHub Releases with strict hash verification.

```powershell
fusion init --dir ./my-source --id my-port --title "My Port" --template external-github
fusion keygen --out ../keys/my-port.pem
fusion pin-github --repo OWNER/REPO --tag v1.0.0 --asset "*.zip" --cache-dir ./my-source/.fusion-cache --recipe ./my-source/fusion.recipe.json
fusion pack --recipe ./my-source/fusion.recipe.json --out ./my-source/dist --signing-key ../keys/my-port.pem --fetch-external --external-cache ./my-source/.fusion-cache
fusion test --source-dir ./my-source/dist --external-cache ./my-source/.fusion-cache
fusion publish --source-dir ./my-source/dist --out ./my-source/site --public-url https://OWNER.github.io/REPO/
```

## Subcommands

- `fusion init --dir <dir> --id <id> [--title <name>] [--template portable-tool|external-github|managed-portable|steam-layer] [--force]`
  Creates `fusion.recipe.json`, `.gitignore`, `README.md`, and `.github/workflows/publish-fusion-source.yml`.
- `fusion keygen --out <private.pem>`
  Generates a private Ed25519 PKCS#8 PEM key with owner-only permissions and prints its Base64 `public_key` plus `backup_guidance`. Never store `.pem` inside published repositories.
- `fusion inspect --file <path> [--critical <rel_path>:<role>]... [--archive raw|zip|seven_zip] [--raw-path <rel_path>] [--auto-main-executable] [--release-id <id> --tag <tag> --asset-id <id> --asset-url <https_url>]`
  Computes CAS/transport BLAKE3 digests and critical binary inventories for an artifact before adding it to a recipe.
- `fusion pin --url <https_zip_url> [--file <local.zip>] [--cache-dir <dir>] [--source-root <rel>] [--mount-path <rel>] [--layer-id <id>] [--executable <rel>] [--recipe <fusion.recipe.json>] [--package <id> | --game <id>] [--version <ver>]`
  Streams/verifies a ZIP archive to `--cache-dir/<transport_blake3>.zip`, auto-detects `archive_subpath` (`source_root`), runs `PackerEngine::inspect_artifact` / `LayerCache` extraction, detects loadable `.exe`/`.dll`/`.so`/`.dylib` files, and optionally updates `--recipe` atomically in place (`packages` or `games`).
- `fusion pin-github --repo <owner/name> [--tag <tag>] --asset <filename_or_glob> [--recipe <fusion.recipe.json>] [--package <id> | --game <id>] [--dry-run] ...`
  Resolves exact `<tag>` + exact filename directly without calling the GitHub API; uses GitHub Releases API (`GITHUB_TOKEN` optional) when `--tag` is omitted or `--asset` is a glob. Runs `pin` automatically unless `--dry-run` is set.
- `fusion pack --recipe <recipe> --out <dist_dir> [--signing-key <private.pem>] [--fetch-external] [--external-cache <dir>]`
  Builds and signs the repository using `PackerEngine`. Layers declaring external HTTPS `mirrors` keep their external mirrors; passing `--fetch-external` fetches and hash-verifies missing external ZIPs into `--external-cache` so clean CI runs work without committed binaries.
- `fusion test --source-dir <dist_dir> [--package <id> | --game <id>] [--external-cache <dir>] [--allow-network] [--local-base <layer>=<dir>]... [--user-file <layer>=<path>]... [--raw-path <layer>=<rel>]...`
  Verifies all offline manifests/artifacts AND runs an isolated clean installation across every selected package. Supports supplying `--local-base` and `--user-file` layers for `steam-layer` and `user_provided` recipes, plus multi-package override scoping.
- `fusion verify --source-dir <dist_dir> [--clean-install] ...`
  Runs offline `PackerEngine::verify`; with `--clean-install`, runs a single clean installation into an isolated temporary library.
- `fusion publish --source-dir <dist_dir> --out <site_dir> --public-url <https://...> [--title <name>]`
  Requires a valid Ed25519 signature, writes strictly allowlisted public files (`.nojekyll`, `source-index.json`, referenced manifests, any hosted `artifacts/` not using external mirrors, and `index.html` with `fusion://source/add?url=...` and per-package `fusion://preset?...` links), and rejects any `.pem` or `.artifacts.json` leak.
- `fusion --version`
  Prints CLI and schema version metadata as JSON.

## Reference Sources

Three offline-testable recipes live under [`examples/reference-sources/`](../examples/reference-sources/README.md). Executable fixtures are placeholders, not launchable software or playable content:

1. [`01-portable-ai-tool`](../examples/reference-sources/01-portable-ai-tool/README.md) — Domain-neutral portable AI / non-game tool (`packages`, `metadata`, optional addon layer, `config_templates`, and isolated `workspace/userdata` + `workspace/models`).
2. [`02-steam-modpack`](../examples/reference-sources/02-steam-modpack/README.md) — Non-destructive community modpack over a user-owned Steam/GOG/Epic install via `local_locator`, `writable_copy_paths`, INI `config_templates`, and `data_paths` isolation.
3. [`03-fan-pc-port-recomp`](../examples/reference-sources/03-fan-pc-port-recomp/README.md) — Fan PC port / static recompilation Source shipping open runtime + co-op/HD addon layers while requiring a user-owned ROM via `user_provided`.
