import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  bumpSemver,
  formatCompactBytes,
  reorderEditableLayers,
  summarizeReleaseImpact
} from './studioRecipeEditor.ts';
import type { StudioEditableLayer } from '../types/fusionStudio.ts';

function sampleLayer(partial: Partial<StudioEditableLayer> & { id: string }): StudioEditableLayer {
  return {
    id: partial.id,
    title: partial.title ?? partial.id,
    description: partial.description ?? '',
    kind: partial.kind ?? 'mod',
    originKind: partial.originKind ?? 'local_folder',
    locked: partial.locked ?? false,
    localPath: partial.localPath ?? './layers/mod',
    mirrorUrl: partial.mirrorUrl ?? null,
    mountPath: partial.mountPath ?? 'GTAIV',
    optional: partial.optional ?? false,
    defaultEnabled: partial.defaultEnabled ?? false,
    dependsOn: partial.dependsOn ?? ['base-game'],
    criticalFiles: partial.criticalFiles ?? [],
    writableCopyPaths: partial.writableCopyPaths ?? [],
    cachedBytes: partial.cachedBytes ?? 1024,
    cachedPresent: partial.cachedPresent ?? true
  };
}

test('bumpSemver increments patch, minor, major cleanly', () => {
  assert.equal(bumpSemver('1.0.0', 'patch'), '1.0.1');
  assert.equal(bumpSemver('1.0.4', 'minor'), '1.1.0');
  assert.equal(bumpSemver('1.2.9', 'major'), '2.0.0');
  assert.equal(bumpSemver('custom', 'minor'), '1.1.0');
});

test('formatCompactBytes formats bytes through GB consistently', () => {
  assert.equal(formatCompactBytes(null), '—');
  assert.equal(formatCompactBytes(512), '512 B');
  assert.equal(formatCompactBytes(1133), '1.1 KB');
  assert.equal(formatCompactBytes(213_539_085), '204 MB');
});

test('reorderEditableLayers never moves locked base layers or swaps past them', () => {
  const base = sampleLayer({ id: 'base-game', kind: 'base', originKind: 'local_locator', locked: true });
  const a = sampleLayer({ id: 'fusionfix', originKind: 'external_https', mirrorUrl: 'https://github.com/a/b.zip' });
  const b = sampleLayer({ id: 'project2dfx', kind: 'addon', optional: true, defaultEnabled: true });
  const list = [base, a, b];

  assert.deepEqual(reorderEditableLayers(list, 0, 'down').map((l) => l.id), ['base-game', 'fusionfix', 'project2dfx']);
  assert.deepEqual(reorderEditableLayers(list, 1, 'up').map((l) => l.id), ['base-game', 'fusionfix', 'project2dfx']);
  assert.deepEqual(reorderEditableLayers(list, 2, 'up').map((l) => l.id), ['base-game', 'project2dfx', 'fusionfix']);
  assert.deepEqual(reorderEditableLayers(list, 1, 'down').map((l) => l.id), ['base-game', 'project2dfx', 'fusionfix']);
});

test('summarizeReleaseImpact separates external HTTPS mods from site-hosted layers', () => {
  const layers: StudioEditableLayer[] = [
    sampleLayer({ id: 'base-game', locked: true, originKind: 'local_locator' }),
    sampleLayer({
      id: 'fusionfix',
      originKind: 'external_https',
      mirrorUrl: 'https://github.com/ThirteenAG/GTAIV.EFLC.FusionFix/releases/download/v5.1.2/GTAIV.EFLC.FusionFix.zip',
      cachedBytes: 213_539_085,
      criticalFiles: [
        { path: 'dinput8.dll', role: 'injector_dll' },
        { path: 'd3d9.dll', role: 'core_library' }
      ]
    }),
    sampleLayer({
      id: 'project2dfx',
      kind: 'addon',
      optional: true,
      originKind: 'external_https',
      mirrorUrl: 'https://github.com/ThirteenAG/III.VC.SA.IV.Project2DFX/releases/download/gtaiv/IV.Project2DFX.zip',
      cachedBytes: 3_082_636,
      criticalFiles: [{ path: 'IVLodLights.asi', role: 'injector_dll' }]
    }),
    sampleLayer({
      id: 'fusion-config',
      originKind: 'local_folder',
      cachedBytes: 1133
    })
  ];

  assert.deepEqual(summarizeReleaseImpact(layers), {
    externalCount: 2,
    externalBytes: 216_621_721,
    hostedCount: 1,
    optionalCount: 1,
    criticalCount: 3
  });
});
