import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { buildUnifiedLibraryItems, countUnifiedLibraryItems, libraryPlatformLabel, selectHomeShowcase, selectUnifiedLibraryItems } from './unifiedLibrary.ts';
import { fusionGameKey, type FusionCatalogEntry, type FusionOperationProgress } from '../types/fusionSource.ts';

function fusion(gameId: string, overrides: Partial<FusionCatalogEntry> = {}): FusionCatalogEntry {
  return {
    kind: 'fusion_source', sourceId: 'source', sourceName: 'Fusion Source', gameId,
    title: gameId, version: '1.0.0', installed: false, activeVersion: null,
    updateAvailable: false, platform: 'pc', coverUrl: null, activeSnapshotId: null, readyToPlay: false,
    ...overrides
  };
}

describe('Fusion library browsing', () => {
  it('uses the same predicates for collection counts and filtering', () => {
    const installing = fusion('Installing');
    const operations = { [fusionGameKey(installing)]: {
      operationId: 'op', sourceId: 'source', gameId: installing.gameId, layerId: 'runtime',
      phase: 'fetch', status: 'cancelling', sequence: 3, error: null,
      transfer: { downloadedBytes: 25, totalBytes: 100, speedBytesPerSecond: 10 }
    } satisfies FusionOperationProgress };
    const items = buildUnifiedLibraryItems([
      fusion('Ready Fusion', { installed: true, activeSnapshotId: 'snapshot', activeVersion: '1.0.0', readyToPlay: true }),
      fusion('Not installed', { platform: 'Switch' }),
      fusion('Needs trust', { installed: true, activeSnapshotId: 'untrusted', activeVersion: '1.0.0' }),
      installing
    ], operations);
    const counts = countUnifiedLibraryItems(items);
    assert.equal(counts.all, 4);
    assert.equal(counts.ready, 1);
    assert.equal(counts.downloading, 1);
    assert.equal(counts.missing, 1);
    for (const [filter, count] of [['all', counts.all], ['ready', counts.ready], ['downloading', counts.downloading], ['missing', counts.missing]] as const) {
      assert.equal(selectUnifiedLibraryItems(items, filter, '', 'title').length, count);
    }
    assert.equal(selectUnifiedLibraryItems(items, 'installed', '', 'title').length, 2);
    assert.deepEqual(selectUnifiedLibraryItems(items, 'all', '', 'status').slice(0, 2).map((item) => item.title), ['Ready Fusion', 'Installing']);
    for (const { platform, count } of counts.platforms) {
      assert.equal(selectUnifiedLibraryItems(items, 'all', '', 'title', platform).length, count);
    }
    assert.equal(items.find((item) => item.title === 'Installing')?.progressPercent, 25);
    assert.equal(selectUnifiedLibraryItems(items, 'missing', 'Not installed', 'title').length, 0);
  });

  it('keeps source-qualified Fusion identity distinct', () => {
    const first = fusion('same', { title: 'A' });
    const second = fusion('same', { sourceId: 'other', title: 'B' });
    const items = buildUnifiedLibraryItems([first, second]);
    assert.equal(new Set(items.map((item) => item.key)).size, 2);
    assert.equal(new Set(items.map((item) => item.focusId)).size, 2);
    assert.equal(items[0].focusId, 'fusion-game:source%3A%3Asame');
    assert.equal(items[1].focusId, 'fusion-game:other%3A%3Asame');
  });

  it('sorts and searches source and normalized platform metadata', () => {
    const items = buildUnifiedLibraryItems([
      fusion('a', { title: 'Alpha', platform: 'PC' }),
      fusion('b', { title: 'Beta', sourceName: 'Another source', platform: 'Nintendo Switch' }),
      fusion('unknown', { title: 'Unknown platform', platform: null })
    ]);
    assert.deepEqual(selectUnifiedLibraryItems(items, 'all', '', 'title').map((item) => item.title), ['Alpha', 'Beta', 'Unknown platform']);
    assert.deepEqual(selectUnifiedLibraryItems(items, 'all', '', 'platform').map((item) => item.title), ['Unknown platform', 'Alpha', 'Beta']);
    assert.deepEqual(selectUnifiedLibraryItems(items, 'all', '', 'source').map((item) => item.title), ['Beta', 'Alpha', 'Unknown platform']);
    assert.deepEqual(selectUnifiedLibraryItems(items, 'all', 'PC fusion', 'title').map((item) => item.title), ['Alpha']);
    assert.deepEqual(selectUnifiedLibraryItems(items, 'all', 'switch', 'title', 'Switch').map((item) => item.title), ['Beta']);
    assert.equal(countUnifiedLibraryItems(items).platforms.length, 2);
    assert.equal(libraryPlatformLabel('PC'), 'PC');
    assert.equal(libraryPlatformLabel('Switch'), 'Nintendo Switch');
  });

  it('preserves Cyrillic and accent-folded queries across titles', () => {
    const items = buildUnifiedLibraryItems([
      fusion('acc', { title: 'Pokémon Blue', platform: 'pc' }),
      fusion('cyr1', { title: 'Йоши' }),
      fusion('cyr2', { title: 'Иоши' })
    ]);

    assert.deepEqual(selectUnifiedLibraryItems(items, 'all', 'pokemon', 'title').map((item) => item.title), ['Pokémon Blue']);
    assert.deepEqual(selectUnifiedLibraryItems(items, 'all', 'йоши', 'title').map((item) => item.title), ['Йоши']);
    assert.deepEqual(selectUnifiedLibraryItems(items, 'all', 'иоши', 'title').map((item) => item.title), ['Иоши']);
  });

  it('downgrades known blocked snapshots without disabling a ready installation after a failed update', () => {
    const game = fusion('ready', { installed: true, readyToPlay: true, activeSnapshotId: 'snapshot', updateAvailable: true });
    const failed = { [fusionGameKey(game)]: { operationId: 'op', sourceId: 'source', gameId: 'ready', layerId: null, phase: 'fetch', status: 'failed', sequence: 9, error: null } };
    const ready = buildUnifiedLibraryItems([game], failed);
    assert.equal(selectUnifiedLibraryItems(ready, 'ready', '', 'status').length, 1);
    assert.equal(ready[0].statusLabel, 'Update Available');
    const blocked = buildUnifiedLibraryItems([game], failed, new Set([fusionGameKey(game)]));
    assert.equal(selectUnifiedLibraryItems(blocked, 'ready', '', 'status').length, 0);
    assert.equal(selectUnifiedLibraryItems(blocked, 'missing', '', 'status').length, 1);
  });

  it('builds home showcase with key deduplication', () => {
    const downloadingFusion = fusion('dl-fusion', { title: 'Downloading Fusion' });
    const items = buildUnifiedLibraryItems([
      fusion('not-installed', { title: 'Uninstalled' }),
      fusion('f1', { title: 'Fusion Ready', installed: true, readyToPlay: true, activeSnapshotId: 'snap-f1' }),
      fusion('needs-trust', { title: 'Needs Trust', installed: true, readyToPlay: false, activeSnapshotId: 'snap-f2' }),
      downloadingFusion
    ], {
      [fusionGameKey(downloadingFusion)]: {
        operationId: 'op-1', sourceId: 'source', gameId: 'dl-fusion', layerId: null,
        phase: 'fetch', status: 'running', sequence: 1, error: null
      }
    });
    const showcase = selectHomeShowcase(items, 12);
    assert.equal(showcase.heroItem?.key, 'fusion_source:source::f1');
    assert.equal(showcase.explore[0]?.key, 'fusion_source:source::not-installed');
    assert.equal(new Set(showcase.explore.map((item) => item.key)).size, showcase.explore.length);
    assert.deepEqual(showcase.downloads.map((item) => item.key), ['fusion_source:source::dl-fusion']);
    assert.deepEqual(showcase.needsSetup.map((item) => item.key), ['fusion_source:source::needs-trust']);
    assert.equal(showcase.recent.length, 4);
  });
});
