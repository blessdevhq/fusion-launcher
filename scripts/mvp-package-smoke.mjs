import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { readFile, readdir, rm, stat } from 'node:fs/promises';
import path from 'node:path';

const root = process.cwd();
const smokeDir = path.join(root, '.tmp', 'package-smoke');
const releaseDir = resolveReleaseDir();
const expectedVersion = await readPackageVersion();
const binaryPath = await resolveBinaryPath(releaseDir);
const sidecarPath = await resolveSidecarPath(releaseDir);
const nsisDir = path.join(releaseDir, 'bundle', 'nsis');

async function main() {
  await assertFile(binaryPath, 'release binary');
  await assertFile(sidecarPath, 'torrent sidecar');
  const installers = await listNsisInstallers(expectedVersion);
  assert.ok(
    installers.length > 0,
    `Tauri NSIS installer artifact for ${expectedVersion} is missing. Run npm run tauri:build first.`
  );

  await runSidecarHelp();
  await rm(smokeDir, { recursive: true, force: true });
  const output = await runSmokeBinary();

  console.log(`PASS release binary: ${path.relative(root, binaryPath)}`);
  console.log(`PASS torrent sidecar: ${path.relative(root, sidecarPath)}`);
  console.log(`PASS NSIS artifact: ${path.relative(root, installers[0])}`);
  console.log(`PASS package smoke data: ${path.relative(root, smokeDir)}`);
  if (output.trim()) console.log(output.trim());
}

async function assertFile(filePath, label) {
  try {
    const info = await stat(filePath);
    assert.ok(info.isFile(), `${label} is not a file: ${filePath}`);
  } catch (error) {
    throw new Error(
      `${label} is missing: ${filePath}. Run npm run tauri:build first, or set FUSION_LAUNCHER_RELEASE_DIR to the Tauri release directory.\n${error.message}`
    );
  }
}

import { accessSync } from 'node:fs';

function resolveReleaseDir() {
  const configured = process.env.FUSION_LAUNCHER_RELEASE_DIR?.trim() || process.env.RETROHYDRA_RELEASE_DIR?.trim();
  if (configured) {
    return path.resolve(root, configured);
  }

  const cargoTargetDir = process.env.CARGO_TARGET_DIR?.trim();
  if (cargoTargetDir) {
    return path.join(path.resolve(root, cargoTargetDir), 'release');
  }

  const workspaceTarget = path.join(root, 'target', 'release');
  try {
    accessSync(workspaceTarget);
    return workspaceTarget;
  } catch {
    return path.join(root, 'src-tauri', 'target', 'release');
  }
}

async function resolveBinaryPath(releaseDir) {
  const candidates = process.platform === 'win32'
    ? ['fusion-launcher.exe', 'retrohydra.exe']
    : ['fusion-launcher', 'retrohydra'];
  for (const candidate of candidates) {
    const filePath = path.join(releaseDir, candidate);
    try {
      const info = await stat(filePath);
      if (info.isFile()) return filePath;
    } catch {
      // Try the next transition-period binary name.
    }
  }
  return path.join(releaseDir, candidates[0]);
}

async function resolveSidecarPath(releaseDir) {
  const exactName = process.platform === 'win32' ? 'fusion-torrent.exe' : 'fusion-torrent';
  const candidates = [exactName];
  try {
    const entries = await readdir(releaseDir);
    candidates.push(
      ...entries
        .filter(isSidecarCandidate)
        .sort((a, b) => a.localeCompare(b))
    );
  } catch {
    // assertFile prints the actionable missing-path error below.
  }

  for (const candidate of [...new Set(candidates)]) {
    const filePath = path.join(releaseDir, candidate);
    try {
      const info = await stat(filePath);
      if (info.isFile()) return filePath;
    } catch {
      // Try the next possible Tauri sidecar name.
    }
  }
  return path.join(releaseDir, exactName);
}

function isSidecarCandidate(entry) {
  const lower = entry.toLowerCase();
  if (process.platform === 'win32') {
    return lower === 'fusion-torrent.exe' || (lower.startsWith('fusion-torrent-') && lower.endsWith('.exe'));
  }
  return lower === 'fusion-torrent' || lower.startsWith('fusion-torrent-');
}
async function readPackageVersion() {
  const packageJson = JSON.parse(await readFile(path.join(root, 'package.json'), 'utf8'));
  assert.equal(typeof packageJson.version, 'string', 'package.json version must be a string');
  return packageJson.version;
}

async function listNsisInstallers(version) {
  try {
    const entries = await readdir(nsisDir);
    return entries
      .filter((entry) => entry.toLowerCase().endsWith('.exe') && entry.includes(`_${version}_`))
      .map((entry) => path.join(nsisDir, entry));
  } catch {
    return [];
  }
}

function runSidecarHelp() {
  return new Promise((resolve, reject) => {
    const child = spawn(sidecarPath, ['--help'], {
      cwd: root,
      stdio: ['ignore', 'pipe', 'pipe']
    });
    let stdout = '';
    let stderr = '';
    child.stdout.on('data', (chunk) => {
      stdout += chunk.toString();
    });
    child.stderr.on('data', (chunk) => {
      stderr += chunk.toString();
    });
    child.on('error', reject);
    child.on('exit', (code) => {
      if (code === 0) {
        resolve(stdout);
        return;
      }
      reject(new Error(`Torrent sidecar --help exited with ${code}.\n${stdout}\n${stderr}`));
    });
  });
}
function runSmokeBinary() {
  return new Promise((resolve, reject) => {
    const child = spawn(binaryPath, [], {
      cwd: root,
      env: {
        ...process.env,
        FUSION_LAUNCHER_PACKAGE_SMOKE: '1',
        FUSION_LAUNCHER_PACKAGE_SMOKE_DATA_DIR: smokeDir,
        RETROHYDRA_PACKAGE_SMOKE: process.env.RETROHYDRA_PACKAGE_SMOKE ?? '1',
        RETROHYDRA_PACKAGE_SMOKE_DATA_DIR: process.env.RETROHYDRA_PACKAGE_SMOKE_DATA_DIR ?? smokeDir
      },
      stdio: ['ignore', 'pipe', 'pipe']
    });
    let stdout = '';
    let stderr = '';
    child.stdout.on('data', (chunk) => {
      stdout += chunk.toString();
    });
    child.stderr.on('data', (chunk) => {
      stderr += chunk.toString();
    });
    child.on('error', reject);
    child.on('exit', (code) => {
      if (code === 0) {
        resolve(stdout);
        return;
      }
      reject(new Error(`Package smoke exited with ${code}.\n${stdout}\n${stderr}`));
    });
  });
}

await main();
