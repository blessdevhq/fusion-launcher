import { spawn } from 'node:child_process';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';

const hasUpdaterSigningKey = Boolean(process.env.TAURI_SIGNING_PRIVATE_KEY);
const root = process.cwd();
const smokeConfigPath = '.tmp/tauri-package-smoke.conf.json';
const sidecarConfigPath = 'src-tauri/tauri.sidecar.conf.json';

if (!hasUpdaterSigningKey) {
  // Use one overlay for both the Cargo build and the installer bundler.
  const config = JSON.parse(await readFile(sidecarConfigPath, 'utf8'));
  config.bundle.createUpdaterArtifacts = false;
  await mkdir(path.dirname(smokeConfigPath), { recursive: true });
  await writeFile(
    smokeConfigPath,
    `${JSON.stringify(config, null, 2)}\n`
  );
}

const tauriCliPath = path.join(root, 'scripts', 'tauri-run.mjs');
const packageSmokePath = path.join(root, 'scripts', 'mvp-package-smoke.mjs');
const buildSidecarPath = path.join(root, 'scripts', 'build-sidecar.mjs');
const fetchVcredistPath = path.join(root, 'scripts', 'fetch-vcredist.mjs');
// The default engine is the libtorrent sidecar, so the bundle must include it.
const buildArgs = ['build', '--config', hasUpdaterSigningKey ? sidecarConfigPath : smokeConfigPath];

if (!hasUpdaterSigningKey) {
  console.log(
    'TAURI_SIGNING_PRIVATE_KEY is not set; building the Windows smoke package without updater artifacts.'
  );
}

// Build the torrent sidecar first; the externalBin overlay above expects it.
await run(process.execPath, [buildSidecarPath, '--release']);
// Fetch the VC++ redistributable bundled by the NSIS hook (the sidecar needs it).
await run(process.execPath, [fetchVcredistPath]);
await run(process.execPath, [tauriCliPath, ...buildArgs]);
await run(process.execPath, [packageSmokePath]);

function run(command, args) {
  return new Promise((resolve, reject) => {
    const child = spawn(command, args, {
      cwd: root,
      env: process.env,
      stdio: 'inherit'
    });

    child.on('error', reject);
    child.on('exit', (code) => {
      if (code === 0) {
        resolve();
        return;
      }

      reject(new Error(`${command} ${args.join(' ')} exited with ${code}`));
    });
  });
}
