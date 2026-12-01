# Fusion Launcher: Windows build and acceptance

## Reproduce the candidate build

Use a Windows x64 machine with Node.js 22, Rust stable with the `x86_64-pc-windows-msvc` target, Visual Studio C++ build tools/Windows SDK, WebView2, and CPython 3.12. From the release commit in a clean checkout:

```powershell
npm ci
if ($LASTEXITCODE -ne 0) { throw 'npm ci failed' }
npx playwright install chromium
if ($LASTEXITCODE -ne 0) { throw 'Chromium setup failed' }
npm run mvp:release
if ($LASTEXITCODE -ne 0) { throw 'Release test gate failed' }
py -3.12 -m venv .tmp/release-python
if ($LASTEXITCODE -ne 0) { throw 'venv creation failed' }
& .tmp/release-python/Scripts/python.exe -m pip install -r sidecar/requirements.txt
if ($LASTEXITCODE -ne 0) { throw 'Sidecar dependencies failed' }
$env:Path = (Resolve-Path .tmp/release-python/Scripts).Path + ';' + $env:Path
npm run mvp:release:windows
if ($LASTEXITCODE -ne 0) { throw 'Windows bundle/smoke failed' }
```

The local smoke build produces `target/release/bundle/nsis/*_x64-setup.exe` and runs the bundled-binary lifecycle fixture with `.tmp/package-smoke` data. This is **not** a Windows installer run. CI builds with an explicit target, producing artifacts under `target/x86_64-pc-windows-msvc/release/`. Confirm installer timestamp, version and SHA-256 (`Get-FileHash -Algorithm SHA256`) and check out the exact source commit on another machine before reproducing its gates. Toolchain and downloaded redistributable can differ between builds; this is a reproducible procedure, not a claim of byte-identical installers.

### Updater-signed build

In a secure shell or the tagged workflow, provide the matching `TAURI_SIGNING_PRIVATE_KEY` and optional password securely. Do not paste them into shell history or the repo. After preparing the venv above, the explicit equivalent build commands are:

```powershell
npm run sidecar:build
if ($LASTEXITCODE -ne 0) { throw 'Sidecar build failed' }
npm run redist:fetch
if ($LASTEXITCODE -ne 0) { throw 'Redistributable fetch failed' }
npm run tauri:build -- --target x86_64-pc-windows-msvc --config src-tauri/tauri.sidecar.conf.json
if ($LASTEXITCODE -ne 0) { throw 'Signed updater bundle failed' }
$env:FUSION_LAUNCHER_RELEASE_DIR = 'target/x86_64-pc-windows-msvc/release'
npm run mvp:package-smoke
if ($LASTEXITCODE -ne 0) { throw 'Package smoke failed' }
```

The bundled release requires the sidecar config. Plain `npm run tauri:build` does not bundle the sidecar and the base config requires an updater key. The updater signature is distinct from Authenticode; set up Windows code signing before distribution. Follow the [release checklist](release-checklist.md) to validate the hosted ZIP and `latest.json`.

## Manual acceptance

Do **not** install over the owner's app. Use a disposable Windows VM (or a separate test Windows account with a fresh data/library folder). A separate library alone is not enough: the app uses Windows app data and current-user protocol registration.

1. Install the fresh NSIS package, check signature/publisher, open from Start menu and record actual app version. Inspect Settings, storage, logs and diagnostics. Don't override Windows security prompts. Verify that the installer contains no commercial games, ROM, BIOS, firmware or keys.
2. Use a signed first-party fixture or an authorized hosted mod Source. From the OS, open the author's `fusion://source/add?url=...` with the app closed, then with it open. Verify both show the right preview, no implicit connect or execution, and only one instance remains. Check onboarding with no existing Sources. As a fallback, paste the same HTTPS index in Settings → Sources.
3. Select the package. Supply the local base directory and user-provided files in the UI. Check errors communicate which file/layer needs action. Confirm the original base is unmodified. Review the exact executable hashes and approve only a known test binary; confirm an unapproved/changed hash cannot launch.
4. Launch and write a test save. Back it up, install a second version, launch and write a second save, then roll back and verify the latest save stays intact. Restore the prior snapshot explicitly and confirm the safety backup preserves the overwritten state. Use a real launchable fixture; the small reference `.exe` files are not playable.
5. Test signed app update on the authorized channel from the preceding version. Verify version after restart; test a wrong signature or modified updater on an isolated test endpoint, not on the public release.
6. Uninstall, check the app and its protocol association are gone and no unrelated data changed. Keep fixture evidence, including logs and SHA-256, without paths/credentials from a real user profile.
