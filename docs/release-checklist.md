# Windows public beta release gate

A successful local smoke does **not** approve a public release. Record the commit, toolchain, artifact SHA-256, and individual gate results. Do not reuse evidence from a different source tree.

### Local evidence — 2026-11-29

This run covered the Studio/deep-link working snapshot saved at `backup/studio-working-2026-11-29` (`7a4cec2`), not a signed release commit. `cargo check --locked --workspace --all-targets`, `npm run qa`, `npm run mvp:smoke` (5 checks), `npm run mvp:visual`, and the Studio browser preview (EN/RU, four viewports) exited 0. `cargo tree` found no Tauri dependency in the core. Marketing audit exited 0 with a warning for local research docs excluded from the release. No baseline was approved.

The live `latest.json` returned HTTP 200 for `v0.4.0`; the published Windows ZIP matched its embedded signature and the configured updater public key in a streaming verification. This does not approve a new signed artifact. No updater private key was available in the build environment.

CLI `init` → `keygen` → `pack` → `test` → `publish` staged a signed first-party fixture; the local-game template also passed a clean install. Both sites contained only the intended mod ZIP, not base files, extra local data, or keys. No GitHub repository was modified.

**Candidate update:** Studio builds a signed `site/` for manual upload and leaves direct GitHub deployment disabled. Packer rejects the configured key in staged payloads, including equivalent PKCS#8 PEM encodings. The frontend drains cold and warm link actions; native OS activation remains a separate gate. The [candidate installer run](https://github.com/blessdevhq/fusion-release-lab/actions/runs/46297374419) is isolated from the owner's profile, the main repository and signing secrets. Do not treat a queued or running job as evidence of successful installation.

## Local candidate

- [ ] `npm ci` on the release commit, using Node.js 22 and the Rust/MSVC toolchain described in the [build and install runbook](mvp-windows-install.md).
- [ ] `cargo check --locked --workspace --all-targets` and `cargo tree --locked -p fusion-source-core | Select-String tauri` (no matches).
- [ ] `npm run qa` (includes Rust tests, formatting and Clippy `-D warnings`), `npm run mvp:smoke`, `npm run mvp:visual`, `npm run marketing:audit`, `git diff --check`.
- [ ] Inspect browser screenshots in `.tmp/mvp-visual` and `.tmp/studio-visual`; only the owner approves baseline changes. These are not WebView2 or installer acceptance.
- [ ] `npm run mvp:release:windows` rebuilds the libtorrent sidecar, includes the Microsoft VC++ redistributable and builds an NSIS installer before the isolated package harness. With no updater key, the local helper disables creation of updater artifacts for that build only. Use the fresh installer, not an existing file of the same version.

## Signed draft release

- [ ] Choose a new version; verify `package.json`, lockfiles as applicable, Tauri config, Rust packages, release notes and future tag agree. Do not overwrite a released tag.
- [ ] Set `TAURI_SIGNING_PRIVATE_KEY` and, if applicable, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in Actions. Verify the private key matches `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. Configure Windows Authenticode separately and verify the installed EXE and installer. Do not copy secrets into this repo.
- [ ] On an authorized tag (`vX.Y.Z` or `vX.Y.Z-beta.N`), `.github/workflows/release-windows.yml` runs QA, MVP smoke, visual checks, updater signing, packaged smoke and disposable-runner installer smoke before uploading to a draft. Beta drafts are prereleases and cannot replace the stable `latest` channel. Do not claim CI success from local output.
- [ ] Confirm the draft contains the expected installer, updater NSIS ZIP and `.sig`, and `latest.json`. Verify the ZIP signature against the configured public key and check the URLs resolve to the intended immutable assets. `latest.json` carries the detached signature of the ZIP; the JSON itself is not signed.
- [ ] Confirm the correct release channel. The configured `releases/latest/download/latest.json` endpoint targets a public latest release, not a draft or a standard GitHub prerelease. Test a signed update from the previous version in an isolated profile on an authorized endpoint, including rejection of a wrong key or modified artifact. A valid signature on the existing public release is not a live update test for the candidate.

## Installed application and published Source

In a disposable VM/profile, run the [manual acceptance](mvp-windows-install.md#manual-acceptance). Record individual results:

- [ ] Install, run from Start menu, inspect logs/diagnostics and uninstall. Validate protocol registration and cleanup, and confirm uninstall does not delete unrelated data.
- [ ] Cold `fusion://source/add`, warm link forwards to the same instance, preview is correct and the user confirms before connecting. Rejection/close does not connect. Verify concurrent launches and links opened during setup.
- [ ] An author signs, clean-tests and publishes a first-party Source through CLI and Studio using the same semantics. Audit official artifacts and hosted payloads for secrets or unauthorized content; reference fixtures are not launchable games.
- [ ] A second isolated profile connects the deployed Source; supplies its own base files via the guided UI; checks the BLAKE3 values and explicitly approves changed binaries before launch. Verify update, rollback, manual backup and restore without modifying the original game directory or destroying live saves.
- [ ] Upgrade an isolated previous-version library with representative data. Keep originals untouched and verify old manifests, snapshots, trust records and saved data still work.

See the [owner launch checklist](launch-checklist.md) before announcing the beta.
