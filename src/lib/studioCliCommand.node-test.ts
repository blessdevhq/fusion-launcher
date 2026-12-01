import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  buildInitCliCommand,
  buildInspectCliCommand,
  buildKeygenCliCommand,
  buildPackCliCommand,
  buildPublishCliCommand,
  buildTestCliCommand,
  parseKeyValueLines
} from './studioCliCommand.ts';

test('CLI preview keeps Windows paths and literal shell metacharacters in single Bash arguments', () => {
  assert.equal(
    buildInitCliCommand({ dir: 'C:\\Fusion Tools\\Project\\', id: 'demo', title: "Mira's $HOME", template: 'portable-tool', force: false }),
    "fusion init --dir 'C:\\Fusion Tools\\Project\\' --id demo --title 'Mira'\"'\"'s $HOME' --template portable-tool"
  );
});

test('buildInitCliCommand and buildKeygenCliCommand quote paths with spaces and preserve template flags', () => {
  const initCmd = buildInitCliCommand({
    dir: 'C:/Users/Author/My Source',
    id: 'whisper-studio',
    title: 'Local Whisper Studio',
    template: 'portable-tool',
    force: true
  });
  assert.equal(
    initCmd,
    "fusion init --dir 'C:/Users/Author/My Source' --id whisper-studio --title 'Local Whisper Studio' --template portable-tool --force"
  );

  const keygenCmd = buildKeygenCliCommand({ out: 'C:/Fusion Keys/tool key.pem' });
  assert.equal(keygenCmd, "fusion keygen --out 'C:/Fusion Keys/tool key.pem'");
});

test('buildInspectCliCommand, buildPackCliCommand, buildTestCliCommand and buildPublishCliCommand emit exact CLI flags', () => {
  assert.equal(
    buildInspectCliCommand({
      file: './payload/app.exe',
      archive: 'raw',
      rawPath: 'app.exe',
      criticalFiles: [{ path: 'app.exe', role: 'main_executable' }],
      autoMainExecutable: false
    }),
    'fusion inspect --file ./payload/app.exe --archive raw --raw-path app.exe --critical app.exe:main_executable'
  );

  assert.equal(
    buildPackCliCommand({
      recipe: './fusion.recipe.json',
      out: './dist',
      signingKey: '../keys/tool.pem',
      fetchExternal: true,
      externalCache: './.fusion-cache'
    }),
    'fusion pack --recipe ./fusion.recipe.json --out ./dist --signing-key ../keys/tool.pem --fetch-external --external-cache ./.fusion-cache'
  );

  const localBases = parseKeyValueLines('base-game = C:/Games/My Game\n#ignored-no-eq');
  const userFiles = parseKeyValueLines('user-owned-rom=C:/ROMs/demo.z64');
  const rawPaths = parseKeyValueLines('user-owned-rom=game.z64');
  assert.deepEqual(localBases, { 'base-game': 'C:/Games/My Game' });

  const testCmd = buildTestCliCommand({
    sourceDir: './dist',
    packageId: 'classic-rpg',
    buildProfile: null,
    controlsProfile: null,
    externalCache: null,
    allowNetwork: false,
    approveEnv: ['SAVE_DIR'],
    localBases,
    userFiles,
    rawPaths
  });
  assert.equal(
    testCmd,
    "fusion test --source-dir ./dist --package classic-rpg --approve-env SAVE_DIR --local-base 'base-game=C:/Games/My Game' --user-file user-owned-rom=C:/ROMs/demo.z64 --raw-path user-owned-rom=game.z64"
  );

  assert.equal(
    buildPublishCliCommand({
      sourceDir: './dist',
      out: './site',
      publicUrl: 'https://owner.github.io/repo/',
      title: 'My Source'
    }),
    "fusion publish --source-dir ./dist --out ./site --public-url https://owner.github.io/repo/ --title 'My Source'"
  );
});
