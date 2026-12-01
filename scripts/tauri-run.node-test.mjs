import assert from 'node:assert/strict';
import { test } from 'node:test';
import { findVisualStudioCmakeDir, prepareTauriEnv } from './tauri-run.mjs';

test('prepareTauriEnv preserves existing CMAKE and PATH when both are present', () => {
  const existingPath = 'C:\\Tools\\CMake\\bin;C:\\Windows\\System32';
  const env = {
    Path: existingPath,
    CMAKE: 'C:\\Tools\\CMake\\bin\\cmake.exe'
  };
  const next = prepareTauriEnv({
    platform: 'win32',
    env,
    existsSync: (target) => target.startsWith('C:\\Tools\\CMake\\bin\\cmake.exe')
  });
  assert.equal(next.Path, existingPath);
  assert.equal(next.CMAKE, 'C:\\Tools\\CMake\\bin\\cmake.exe');
});

test('prepareTauriEnv discovers VS BuildTools CMake and updates mixed-case Path and CMAKE', () => {
  const vsCmakeExe =
    'C:\\Program Files (x86)\\Microsoft Visual Studio\\2022\\BuildTools\\Common7\\IDE\\CommonExtensions\\Microsoft\\CMake\\CMake\\bin\\cmake.exe';
  const env = {
    Path: 'C:\\Windows\\System32',
    'ProgramFiles(x86)': 'C:\\Program Files (x86)'
  };
  const foundDir = findVisualStudioCmakeDir({
    platform: 'win32',
    env,
    existsSync: (target) => target === vsCmakeExe,
    runExecFileSync: () => ''
  });
  assert.equal(
    foundDir,
    'C:\\Program Files (x86)\\Microsoft Visual Studio\\2022\\BuildTools\\Common7\\IDE\\CommonExtensions\\Microsoft\\CMake\\CMake\\bin'
  );

  const next = prepareTauriEnv({
    platform: 'win32',
    env,
    existsSync: (target) => target === vsCmakeExe,
    runExecFileSync: () => ''
  });
  assert.equal(next.CMAKE, vsCmakeExe);
  assert.ok(next.Path.startsWith(`${foundDir};`));
  assert.equal(next.PATH, undefined);
});
