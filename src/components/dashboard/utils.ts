import type { HomeRail } from '@/components/shell/CockpitPanels';
import { updateErrorText, type UiText } from '@/lib/i18n';
import { selectHomeShowcase, type UnifiedLibraryItem } from '@/lib/unifiedLibrary';
import type { UpdateCheckError } from '@/types/app';
import type { FusionOperationProgress } from '@/types/fusionSource';
import type { UpdatePanelState } from './types';

export function updateNotificationText(state: UpdatePanelState, t: UiText, locale: string) {
  if (state.phase === 'idle') return t.dashboard.topbar.notifications.updateIdle;
  if (state.phase === 'checking') return t.settings.updates.checking;
  if (state.phase === 'installing') return t.settings.updates.installing;
  if (state.phase === 'up-to-date') return t.settings.updates.upToDate(state.report?.currentVersion);
  if (state.phase === 'available') return t.settings.updates.available(state.report?.version);
  return updateErrorText(state.error, locale);
}

export function composeHomeRails(
  items: UnifiedLibraryItem[],
  t: UiText
): { heroItem: UnifiedLibraryItem | null; rails: HomeRail[] } {
  const showcase = selectHomeShowcase(items, 12);

  const rails: HomeRail[] = [
    {
      title: t.dashboard.rails.exploreLibrary,
      testId: 'home-rail-library',
      zone: 'library',
      items: showcase.explore
    },
    {
      title: t.dashboard.rails.downloads,
      testId: 'home-rail-downloads',
      zone: 'downloads',
      items: showcase.downloads
    },
    {
      title: t.dashboard.rails.needsSetup,
      testId: 'home-rail-setup',
      zone: 'setup',
      items: showcase.needsSetup
    },
    {
      title: t.dashboard.rails.recentlyAdded,
      testId: 'home-rail-recent',
      zone: 'recent',
      items: showcase.recent
    }
  ];

  return { heroItem: showcase.heroItem, rails };
}

export function displayActivityTitle(title: string, t: UiText) {
  if (title === 'Download completed') return t.dashboard.messages.downloadCompleted;
  return title;
}

export function normalizeUpdateCheckError(error: unknown): UpdateCheckError {
  if (isUpdateCheckError(error)) return error;
  if (typeof error === 'object' && error !== null && 'kind' in error) {
    const kind = String((error as { kind?: unknown }).kind);
    if (kind === 'endpointUnreachable' || kind === 'parseError' || kind === 'signatureInvalid') {
      const message = 'message' in error ? String((error as { message?: unknown }).message ?? '') : '';
      return kind === 'parseError' ? { kind, message } : { kind };
    }
  }

  const message = error instanceof Error ? error.message : String(error);
  return { kind: 'parseError', message };
}

function isUpdateCheckError(error: unknown): error is UpdateCheckError {
  return Boolean(
    error &&
    typeof error === 'object' &&
    'kind' in error &&
    ['endpointUnreachable', 'parseError', 'signatureInvalid'].includes(String((error as { kind?: unknown }).kind))
  );
}

export function formatEventTime(timestamp: string, locale: string) {
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' });
}

export function formatBytes(bytes: number) {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 MB';
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 / 1024 / 1024).toFixed(1)} GB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

export function summarizeOperations(operations: Record<string, FusionOperationProgress>) {
  return Object.values(operations).reduce((summary, op) => {
    if (op.status === 'running' || op.status === 'queued') summary.active += 1;
    else if (op.status === 'cancelled') summary.paused += 1;
    else if (op.status === 'failed') summary.errors += 1;
    summary.downloadedBytes += op.transfer?.downloadedBytes ?? 0;
    return summary;
  }, {
    active: 0,
    paused: 0,
    errors: 0,
    downloadedBytes: 0
  });
}

export function safeDecodeURIComponent(value: string) {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

export function cssEscape(value: string) {
  if (typeof CSS !== 'undefined' && CSS.escape) {
    return CSS.escape(value);
  }

  return value.replace(/"/g, '\\"');
}
