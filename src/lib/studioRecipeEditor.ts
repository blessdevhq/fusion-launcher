import type { StudioEditableLayer } from '../types/fusionStudio.ts';

export function bumpSemver(version: string, part: 'patch' | 'minor' | 'major'): string {
  const match = version.trim().match(/^(\d+)\.(\d+)\.(\d+)(.*)$/);
  if (!match) {
    return part === 'major' ? '2.0.0' : part === 'minor' ? '1.1.0' : '1.0.1';
  }
  const major = Number.parseInt(match[1], 10);
  const minor = Number.parseInt(match[2], 10);
  const patch = Number.parseInt(match[3], 10);
  const suffix = match[4] ?? '';
  if (part === 'major') return `${major + 1}.0.0${suffix}`;
  if (part === 'minor') return `${major}.${minor + 1}.0${suffix}`;
  return `${major}.${minor}.${patch + 1}${suffix}`;
}

export function formatCompactBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) return '—';
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb < 100 ? mb.toFixed(1) : Math.round(mb)} MB`;
  const gb = mb / 1024;
  return `${gb.toFixed(2)} GB`;
}

export function reorderEditableLayers(
  layers: StudioEditableLayer[],
  index: number,
  direction: 'up' | 'down'
): StudioEditableLayer[] {
  if (index < 0 || index >= layers.length) return layers;
  const current = layers[index];
  if (!current || current.locked) return layers;
  const targetIndex = direction === 'up' ? index - 1 : index + 1;
  if (targetIndex < 0 || targetIndex >= layers.length) return layers;
  const neighbor = layers[targetIndex];
  if (!neighbor || neighbor.locked) return layers;
  const next = [...layers];
  next[index] = neighbor;
  next[targetIndex] = current;
  return next;
}

export interface ReleaseImpactSummary {
  externalCount: number;
  externalBytes: number;
  hostedCount: number;
  optionalCount: number;
  criticalCount: number;
}

export function summarizeReleaseImpact(layers: StudioEditableLayer[]): ReleaseImpactSummary {
  let externalCount = 0;
  let externalBytes = 0;
  let hostedCount = 0;
  let optionalCount = 0;
  let criticalCount = 0;

  for (const layer of layers) {
    if (layer.locked) continue;
    criticalCount += layer.criticalFiles.length;
    if (layer.optional) optionalCount += 1;
    if (layer.originKind === 'external_https' || Boolean(layer.mirrorUrl)) {
      externalCount += 1;
      externalBytes += layer.cachedBytes ?? 0;
    } else {
      hostedCount += 1;
    }
  }

  return {
    externalCount,
    externalBytes,
    hostedCount,
    optionalCount,
    criticalCount
  };
}
