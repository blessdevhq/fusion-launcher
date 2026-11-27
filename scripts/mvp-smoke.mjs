import assert from 'node:assert/strict';

import { fusionPreviewApi, FUSION_PREVIEW_URL } from '../src/lib/fusionPreviewData.ts';

const checks = [];

async function check(label, action) {
  try {
    const detail = await action();
    checks.push({ label, ok: true, detail });
    console.log(`PASS ${label}${detail ? ` - ${detail}` : ''}`);
  } catch (error) {
    checks.push({ label, ok: false, error });
    console.error(`FAIL ${label}`);
    console.error(error instanceof Error ? error.message : String(error));
  }
}

await check('Fusion source preview, connect, and catalog listing', async () => {
  fusionPreviewApi.reset();
  const preview = await fusionPreviewApi.preview(FUSION_PREVIEW_URL);
  assert.equal(preview.url, FUSION_PREVIEW_URL);
  assert.ok(preview.gameCount > 0, 'preview must expose package count');

  const source = await fusionPreviewApi.add(FUSION_PREVIEW_URL);
  const sources = await fusionPreviewApi.list();
  assert.ok(sources.some((entry) => entry.sourceId === source.sourceId));

  const catalog = await fusionPreviewApi.catalog();
  assert.ok(catalog.some((entry) => entry.gameId === 'runtime-demo'));
  assert.ok(catalog.some((entry) => entry.gameId === 'coop-demo'));
  assert.ok(catalog.some((entry) => entry.gameId === 'overlay-demo'));

  return `${source.name}, ${catalog.length} packages`;
});

await check('isolated install, cancel, BLAKE3 trust, launch, rollback, and crash cleaning', async () => {
  fusionPreviewApi.reset();
  const source = await fusionPreviewApi.add(FUSION_PREVIEW_URL);
  const catalog = await fusionPreviewApi.catalog();
  const game = catalog.find((entry) => entry.gameId === 'coop-demo');
  assert.ok(game && !game.installed);

  const input = { userFiles: { base: 'preview://owned/game.bin' }, rawPaths: { base: 'game/owned.bin' }, externalWorkspaceRoot: null };
  const cancelled = fusionPreviewApi.install(source.sourceId, game.gameId, input);
  await fusionPreviewApi.cancel(source.sourceId, game.gameId);
  assert.equal((await cancelled).status, 'cancelled');
  assert.equal((await fusionPreviewApi.state(source.sourceId, game.gameId)).installed, false);

  assert.equal((await fusionPreviewApi.install(source.sourceId, game.gameId, input)).status, 'completed');
  const installed = await fusionPreviewApi.state(source.sourceId, game.gameId);
  assert.equal(installed.ready, false);

  const executable = installed.executables[0];
  await fusionPreviewApi.trust(source.sourceId, game.gameId, executable.path, executable.blake3);
  assert.equal((await fusionPreviewApi.state(source.sourceId, game.gameId)).ready, true);

  const launchOp = await fusionPreviewApi.launch(source.sourceId, game.gameId);
  assert.equal(launchOp.status, 'completed');

  await fusionPreviewApi.rollback(source.sourceId, game.gameId);
  assert.equal((await fusionPreviewApi.state(source.sourceId, game.gameId)).activeVersion, '1.0.0');

  const crash = await fusionPreviewApi.crash('preview-crash');
  assert.match(crash.report.cleanLogTail, /<WORKSPACE_ROOT>/);
  assert.equal(crash.canSend, false);
  await fusionPreviewApi.discardCrash('preview-crash');

  return `${catalog.length} entries, cancel -> install -> trust -> launch -> rollback`;
});

await check('save snapshot inventory, manual backup, and atomic save restore', async () => {
  const before = await fusionPreviewApi.listSaveSnapshots('fusion-preview', 'runtime-demo');
  assert.equal(before.snapshots.length, 2);

  const backup = await fusionPreviewApi.createSaveSnapshot('fusion-preview', 'runtime-demo');
  assert.equal(backup.status, 'completed');

  const afterBackup = await fusionPreviewApi.listSaveSnapshots('fusion-preview', 'runtime-demo');
  assert.equal(afterBackup.snapshots.length, 3);

  const restore = await fusionPreviewApi.restoreSaveSnapshot(
    'fusion-preview',
    'runtime-demo',
    afterBackup.snapshots[1].id,
  );
  assert.equal(restore.status, 'completed');

  const afterRestore = await fusionPreviewApi.listSaveSnapshots('fusion-preview', 'runtime-demo');
  assert.equal(afterRestore.snapshots.length, 4);

  return `${before.snapshots.length} -> ${afterRestore.snapshots.length} snapshots (safety backup preserved)`;
});

await check('local release folder source lifecycle and v2 update/rollback', async () => {
  const localPreview = await fusionPreviewApi.previewLocal('preview://Sources/local-release');
  const added = await fusionPreviewApi.addLocal('preview://Sources/local-release', localPreview.sourceId, true);
  assert.equal(added.prepareEden, true);

  await fusionPreviewApi.addLocal('preview://Sources/local-release-v2', localPreview.sourceId, true);
  const upgraded = await fusionPreviewApi.install(localPreview.sourceId, 'runtime-demo', {
    userFiles: {},
    rawPaths: {},
    externalWorkspaceRoot: null
  });
  assert.equal(upgraded.status, 'completed');
  assert.equal((await fusionPreviewApi.state(localPreview.sourceId, 'runtime-demo')).activeVersion, '1.2.0');

  await fusionPreviewApi.rollback(localPreview.sourceId, 'runtime-demo');
  assert.equal((await fusionPreviewApi.state(localPreview.sourceId, 'runtime-demo')).activeVersion, '1.0.0');

  return `${added.localDirectory} -> v1.2.0 -> v1.0.0 rollback`;
});

await check('desktop health check and diagnostics bundle coverage', async () => {
  const health = await fusionPreviewApi.runHealthCheck();
  assert.ok(health.sources.length > 0, 'health must include connected sources');
  assert.ok(health.installations.length > 0, 'health must include installed packages');
  assert.ok(health.storage.length > 0, 'health must include storage checks');

  const diagnostics = await fusionPreviewApi.getDiagnosticsBundle();
  assert.ok(diagnostics.dataDir, 'diagnostics must include dataDir');
  assert.ok(diagnostics.logPath, 'diagnostics must include logPath');
  assert.ok(diagnostics.logs.length > 0, 'diagnostics must include log excerpts');
  assert.equal(diagnostics.health.storage[0].id, health.storage[0].id);

  return `${health.sources.length} source, ${health.installations.length} install, ${diagnostics.logs.length} log entries`;
});

const failed = checks.filter((item) => !item.ok);
if (failed.length > 0) {
  console.error(`MVP smoke failed: ${failed.length}/${checks.length} checks failed.`);
  process.exit(1);
}

console.log(`MVP smoke passed: ${checks.length} checks.`);
