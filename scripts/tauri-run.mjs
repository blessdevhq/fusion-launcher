import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const CMAKE_SUFFIX = path.win32.join(
  'Common7',
  'IDE',
  'CommonExtensions',
  'Microsoft',
  'CMake',
  'CMake',
  'bin'
);

function findPathKey(env) {
  return Object.keys(env).find((key) => key.toLowerCase() === 'path') ?? 'PATH';
}

function hasCmakeInPath(pathValue, existsSync) {
  if (!pathValue) return false;
  for (const dir of pathValue.split(';')) {
    const trimmed = dir.trim();
    if (!trimmed) continue;
    if (existsSync(path.win32.join(trimmed, 'cmake.exe'))) {
      return true;
    }
  }
  return false;
}

export function findVisualStudioCmakeDir({
  platform = process.platform,
  env = process.env,
  existsSync = fs.existsSync,
  runExecFileSync = execFileSync
} = {}) {
  if (platform !== 'win32') return null;

  const pf86 = env['ProgramFiles(x86)'] || 'C:\\Program Files (x86)';
  const pf = env.ProgramFiles || 'C:\\Program Files';
  const candidates = [];

  const vswhere = path.win32.join(
    pf86,
    'Microsoft Visual Studio',
    'Installer',
    'vswhere.exe'
  );
  if (existsSync(vswhere)) {
    try {
      const output = runExecFileSync(
        vswhere,
        ['-products', '*', '-latest', '-property', 'installationPath'],
        { encoding: 'utf8', windowsHide: true }
      );
      for (const line of String(output).split(/\r?\n/)) {
        const trimmed = line.trim();
        if (trimmed) candidates.push(trimmed);
      }
    } catch {
      // Fall through to standard Visual Studio installation locations.
    }
  }

  for (const base of [pf86, pf]) {
    for (const year of ['2022', '2019']) {
      for (const edition of ['BuildTools', 'Community', 'Professional', 'Enterprise']) {
        candidates.push(path.win32.join(base, 'Microsoft Visual Studio', year, edition));
      }
    }
  }

  for (const installDir of candidates) {
    const binDir = path.win32.join(installDir, CMAKE_SUFFIX);
    if (existsSync(path.win32.join(binDir, 'cmake.exe'))) {
      return binDir;
    }
  }
  return null;
}

export function prepareTauriEnv({
  platform = process.platform,
  env = process.env,
  existsSync = fs.existsSync,
  runExecFileSync = execFileSync
} = {}) {
  const nextEnv = { ...env };
  if (platform !== 'win32') return nextEnv;

  const pathKey = findPathKey(nextEnv);
  const currentPath = nextEnv[pathKey] ?? '';
  const cmakeEnvOk = Boolean(nextEnv.CMAKE && existsSync(nextEnv.CMAKE));
  if (cmakeEnvOk && hasCmakeInPath(currentPath, existsSync)) {
    return nextEnv;
  }

  const cmakeDir = findVisualStudioCmakeDir({
    platform,
    env: nextEnv,
    existsSync,
    runExecFileSync
  });
  if (!cmakeDir) return nextEnv;

  if (!hasCmakeInPath(currentPath, existsSync)) {
    nextEnv[pathKey] = currentPath ? `${cmakeDir};${currentPath}` : cmakeDir;
  }
  if (!cmakeEnvOk) {
    nextEnv.CMAKE = path.win32.join(cmakeDir, 'cmake.exe');
  }
  return nextEnv;
}

function runMain() {
  const args = process.argv.slice(2);
  const env = prepareTauriEnv();
  const localBinDir = path.resolve('node_modules', '.bin');
  const pathKey = findPathKey(env);
  env[pathKey] = env[pathKey] ? `${localBinDir}${path.delimiter}${env[pathKey]}` : localBinDir;

  const tauriJs = path.resolve('node_modules', '@tauri-apps', 'cli', 'tauri.js');
  const child = fs.existsSync(tauriJs)
    ? spawn(process.execPath, [tauriJs, ...args], { env, stdio: 'inherit' })
    : spawn('tauri', args, { env, stdio: 'inherit', shell: process.platform === 'win32' });
  child.on('exit', (code, signal) => {
    if (signal) {
      process.kill(process.pid, signal);
      return;
    }
    process.exit(code ?? 1);
  });
  child.on('error', (error) => {
    console.error(error instanceof Error ? error.message : String(error));
    process.exit(1);
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  runMain();
}
