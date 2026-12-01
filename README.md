# Fusion (Fusion Launcher)

[Русская версия](README.ru.md)

![Fusion Launcher key visual](public/fusion/hero-key-visual.png)

**Status:** Windows preview; the next public beta requires [release acceptance](docs/release-checklist.md).
**Repository:** [blessdevhq/fusion-launcher](https://github.com/blessdevhq/fusion-launcher)

**Fusion** (distributed on Windows as **Fusion Launcher**) is an open platform for packaging, distributing, installing, updating, and running **layered software builds, modpacks, fan PC ports, recompilations, translations, and portable tool/AI bundles** on the open **Fusion Source v1.0** standard.

Built with Next.js 15, Tauri 2, Rust, and local-first SQLite storage.

## Two Modes on One Open Core (`fusion-source-core`)

Fusion Launcher, Fusion Studio, and the standalone CLI share the Rust workspace crate [`fusion-source-core`](crates/fusion-source-core/).

- **Fusion Launcher** *(Windows preview)*: connect direct HTTPS or local Sources, install layered packages with immutable BLAKE3 CAS deduplication, keep user saves/data isolated outside replaceable workspace snapshots, approve critical executables by exact BLAKE3 hash, and roll back cleanly between versions.
- **Fusion Studio** *(Stage 6 preview in integration; not in the public release)*: desktop authoring over the same engine as `fusion init / pack / test / publish`. Use the CLI for the workflow below; native Studio and hosted-publication acceptance remain open.

**Initial focus:** empowering creators of fan builds, PC ports, recompilations, translations, and modpacks layered non-destructively over users' existing games (Steam, GOG, Epic, or user-owned dumps), while keeping the underlying protocol completely domain-neutral for portable apps and AI toolkits.

## Core Capabilities (Fusion Source v1.0)

- **Layered, non-destructive workspaces:** immutable read-only BLAKE3 Content-Addressed Store (CAS) paired with hardlink projection, private writable copies (`writable_copy_paths`), config templates (`TOML`/`INI`/`JSON`), and non-destructive local base discovery for Steam, GOG, Epic, or manual folders without modifying original files.
- **Zero vendor lock-in:** authors choose where to host files — static HTTPS, GitHub Releases, mirrors, local directories, or BitTorrent (via the libtorrent sidecar) work as first-class transports with no central monopoly registry.
- **Cryptographic verification & explicit trust:** Ed25519-signed source indexes with pinned public keys, raw-byte manifest BLAKE3 verification, explicit per-binary BLAKE3 trust approvals (`critical_files`), and opt-in sanitized crash previews.
- **Isolated persistence & atomic rollback:** user saves and runtime data live outside versioned workspace snapshots, survive updates, and never get overwritten when rolling back binaries.
- **Forward-compatible evolution:** `capabilities` + `fallback` negotiation and `SchemaUpcaster` allow new features without breaking existing Sources.

## Current Status & Roadmap

Development branch status (not a promise about the currently downloadable installer):

1. **Stages 1–3 implemented:** standalone core, removal of the legacy retro-catalog engine, and Fusion Source install/update/rollback, Easy Setup and save restore.
2. **Stages 4–5 implemented:** unified CLI and [three reference recipes](examples/reference-sources/README.md) with test-only placeholders, not playable packages.
3. **Stage 6 preview:** desktop authoring screens over the shared core; see the [author quickstart](docs/authoring-quickstart.md).
4. **Public beta gate:** independently verify the installer, signed updater and an actual hosted author-to-player workflow before promotion.

## Legal & Content Model

Fusion is content-neutral open infrastructure. The Fusion project, repository, and official releases **does not host**, curate, or distribute **commercial ROMs**, games, **BIOS** files, **firmware**, **keys**, or third-party payloads (`public/demo-content/fusion-launcher-smoke.nes` is a first-party smoke-test image covered in `public/demo-content/LICENSE.txt`).

- **Users are responsible** for the Sources they connect and the local files they supply.
- By protocol invariant, `Bios`, `Firmware`, and `Keys` layers must always remain `user_provided` and can never be distributed as remote source payloads.
- Fusion is not affiliated with game publishers, console manufacturers, or third-party runtime projects.

## Documentation & Authoring

- [Fusion Source Standard v1.0](docs/fusion-source-standard-v1.md) — wire contracts, BLAKE3 CAS invariants, capability negotiation, persistence, and process supervision.
- [Author quickstart](docs/authoring-quickstart.md) and [unified `fusion` CLI](docs/fusion-cli.md).
- [Fusion Packer CLI](docs/fusion-packer.md) — authoring, inspecting, building, and Ed25519-signing Sources (`fusion-packer`).
- [Fusion Local Host](docs/fusion-local.md) — running offline/local Fusion Sources (`fusion-local`).
- [MVP Windows install checklist](docs/mvp-windows-install.md) & [Release checklist](docs/release-checklist.md) — installation and release verification notes.

Legacy v3 source-library documents are historical and do not describe current authoring.

## Development

Prerequisites:

- Node.js 22
- Rust stable
- Windows build tools for Tauri desktop builds

Install dependencies:

```powershell
npm ci
```

Run checks and build:

```powershell
npm run check
npm run qa
npm run dev
npm run tauri:build
```

Build standalone Fusion Source CLI tools:

```powershell
cargo build --locked -p fusion-launcher --bin fusion --bin fusion-packer --bin fusion-local
```

## Release

The Windows release workflow runs on tags matching `vX.Y.Z` and builds the NSIS installer, updater zip/signature, and `latest.json`. Release builds require `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if encrypted).

Run the local Windows release smoke gate:

```powershell
npm run mvp:release:windows
```

## License

Fusion source code is licensed under the GNU General Public License v3.0 or later. See [LICENSE](LICENSE).

First-party demo smoke-test content is covered separately in `public/demo-content/LICENSE.txt`.
