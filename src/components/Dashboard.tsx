'use client';

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { I18nProvider } from '@/components/I18nProvider';
import { DeepLinkConfirmModal, type PendingDeepLinkRequest } from '@/components/DeepLinkConfirmModal';
import { FusionGameDetailsModal } from '@/components/FusionGameDetailsModal';
import { SettingsModal } from '@/components/SettingsModal';
import { DownloadsScreen } from '@/components/dashboard/DownloadsScreen';
import { HomeScreen } from '@/components/dashboard/HomeScreen';
import { LibraryScreen } from '@/components/dashboard/LibraryScreen';
import { TopChrome } from '@/components/dashboard/TopChrome';
import type { BusyAction, UpdatePanelState } from '@/components/dashboard/types';
import { composeHomeRails, cssEscape, normalizeUpdateCheckError, safeDecodeURIComponent } from '@/components/dashboard/utils';
import { AppShell } from '@/components/shell/AppShell';
import { StudioScreen } from '@/components/studio/StudioScreen';
import { collectionTargetForId, type CollectionTarget } from '@/components/shell/CockpitPanels';
import { useGamepad } from '@/hooks/useGamepad';
import { api } from '@/lib/api';
import { fusionPreviewApi } from '@/lib/fusionPreviewData';
import { getUiText } from '@/lib/i18n';
import { isTauriRuntime } from '@/lib/runtime';
import { saveSettings, type AppSettings } from '@/lib/settings';
import {
  buildUnifiedLibraryItems,
  countUnifiedLibraryItems,
  selectUnifiedLibraryItems,
  type LibraryFilter,
  type LibrarySort
} from '@/lib/unifiedLibrary';
import { useFusionSourceStore, isFusionOperationTerminal } from '@/stores/fusionSourceStore';
import { useLauncherStore, type LauncherView } from '@/stores/launcherStore';
import type { DeepLinkAction, HealthReport } from '@/types/app';
import { fusionGameKey, type FusionCatalogEntry, type FusionOperationProgress } from '@/types/fusionSource';

interface DashboardProps {
  initialSettings: AppSettings;
  initialHydrated?: boolean;
  message: string | null;
  onRefresh: () => Promise<void>;
}

export function Dashboard({
  initialSettings,
  initialHydrated = false,
  message,
  onRefresh
}: DashboardProps) {
  const fusionSources = useFusionSourceStore((state) => state.sources);
  const fusionCatalog = useFusionSourceStore((state) => state.catalog);
  const fusionOperations = useFusionSourceStore((state) => state.operations);
  const fusionReadinessBlockers = useFusionSourceStore((state) => state.readinessBlockers);
  const setFusionSourcesAndCatalog = useFusionSourceStore((state) => state.setSourcesAndCatalog);
  const mergeFusionOperation = useFusionSourceStore((state) => state.mergeOperation);

  const settings = useLauncherStore((state) => state.settings);
  const activeView = useLauncherStore((state) => state.activeView);
  const focusedItemId = useLauncherStore((state) => state.focusedItemId);
  const activityEvents = useLauncherStore((state) => state.activityEvents);
  const setSettings = useLauncherStore((state) => state.setSettings);
  const setActiveView = useLauncherStore((state) => state.setActiveView);
  const setFocusedItemId = useLauncherStore((state) => state.setFocusedItemId);
  const addActivityEvent = useLauncherStore((state) => state.addActivityEvent);

  const [libraryFilter, setLibraryFilter] = useState<LibraryFilter>('all');
  const [libraryPlatform, setLibraryPlatform] = useState<string | null>(null);
  const [librarySearch, setLibrarySearch] = useState('');
  const [librarySort, setLibrarySort] = useState<LibrarySort>('title');
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [notificationsOpen, setNotificationsOpen] = useState(false);
  const [seenNotificationKey, setSeenNotificationKey] = useState('');
  const [selectedFusionKey, setSelectedFusionKey] = useState<string | null>(null);
  const [busyAction, setBusyAction] = useState<BusyAction>(null);
  const [launcherMessage, setLauncherMessage] = useState<string | null>(null);
  const [healthReport, setHealthReport] = useState<HealthReport | null>(null);
  const [dataReady, setDataReady] = useState(initialHydrated);
  const [pendingDeepLink, setPendingDeepLink] = useState<PendingDeepLinkRequest | null>(null);
  const [updatePanel, setUpdatePanel] = useState<UpdatePanelState>({
    phase: 'idle',
    report: null,
    error: null
  });

  const lastFocusedElementRef = useRef<HTMLElement | null>(null);
  const initialHydratedRef = useRef(initialHydrated);
  const pendingDeepLinkRef = useRef<PendingDeepLinkRequest | null>(pendingDeepLink);
  pendingDeepLinkRef.current = pendingDeepLink;

  const locale = settings.language;
  const t = useMemo(() => getUiText(locale), [locale]);

  useEffect(() => {
    setSettings(initialSettings);
  }, [initialSettings, setSettings]);

  const refreshLauncherData = useCallback(async () => {
    try {
      const [nextFusionSources, nextFusionCatalog] = await Promise.all([
        api.fusionSourceList(),
        api.fusionSourceListCatalog()
      ]);
      setFusionSourcesAndCatalog(nextFusionSources, nextFusionCatalog);
      setLauncherMessage(null);
    } catch (error) {
      setLauncherMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setDataReady(true);
    }
  }, [setFusionSourcesAndCatalog]);

  useEffect(() => {
    let active = true;
    const receive = (event: FusionOperationProgress) => {
      if (!active) return;
      mergeFusionOperation(event);
      if (isFusionOperationTerminal(event)) void refreshLauncherData();
    };
    if (!isTauriRuntime()) return fusionPreviewApi.subscribe(receive);
    const registration = listen<FusionOperationProgress>('fusion-source:operation-progress', (event) => receive(event.payload));
    return () => { active = false; void registration.then((unlisten) => unlisten()); };
  }, [mergeFusionOperation, refreshLauncherData]);

  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  useEffect(() => {
    if (initialHydratedRef.current) return;
    void refreshLauncherData();
  }, [refreshLauncherData]);

  useEffect(() => {
    if (!isTauriRuntime()) return;

    let active = true;
    const unlistenPromise = listen<DeepLinkAction>('fusion:deep-link', async (event) => {
      if (!active) return;
      const payload = event.payload;
      if (pendingDeepLinkRef.current) return;

      if (payload.action === 'addSource') {
        const { url } = payload.params;
        let host = 'Unknown';
        try {
          host = new URL(url).host;
        } catch {
          return;
        }

        const requestId = typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : `dl-${Date.now()}-${Math.random()}`;
        setPendingDeepLink({
          id: requestId,
          type: 'addSource',
          url,
          host,
          onConfirmSource: async () => {
            const added = await api.fusionSourceAdd(url);
            await refreshLauncherData();
            addActivityEvent({
              title: t.dashboard.messages.sourceConnected,
              detail: added.name,
              tone: 'success'
            });
          }
        });
      } else if (payload.action === 'play') {
        const gameId = payload.params.gameId;
        const entry = fusionCatalog.find((g) => g.gameId === gameId || fusionGameKey(g) === gameId);
        if (entry) {
          setActiveView('library');
          setSelectedFusionKey(fusionGameKey(entry));
        }
      }
    });

    return () => {
      active = false;
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, [addActivityEvent, fusionCatalog, refreshLauncherData, setActiveView, t.dashboard.messages.sourceConnected]);

  const selectedFusionGame = selectedFusionKey
    ? fusionCatalog.find((game) => fusionGameKey(game) === selectedFusionKey) ?? null
    : null;

  const unifiedLibraryItems = useMemo(() => {
    const blockedKeys = new Set(
      fusionCatalog.filter((game) => {
        const blocked = fusionReadinessBlockers[fusionGameKey(game)];
        return blocked && blocked.activeSnapshotId === game.activeSnapshotId;
      }).map(fusionGameKey)
    );
    return buildUnifiedLibraryItems(fusionCatalog, fusionOperations, blockedKeys);
  }, [fusionCatalog, fusionOperations, fusionReadinessBlockers]);

  const visibleLibraryItems = useMemo(
    () => selectUnifiedLibraryItems(unifiedLibraryItems, libraryFilter, librarySearch, librarySort, libraryPlatform),
    [unifiedLibraryItems, libraryFilter, librarySearch, librarySort, libraryPlatform]
  );

  const homeRails = useMemo(() => composeHomeRails(unifiedLibraryItems, t), [unifiedLibraryItems, t]);
  const unifiedCounts = useMemo(() => countUnifiedLibraryItems(unifiedLibraryItems), [unifiedLibraryItems]);

  const activeOperationsCount = useMemo(
    () => Object.values(fusionOperations).filter((op) => !isFusionOperationTerminal(op)).length,
    [fusionOperations]
  );

  const notificationAlertKey = useMemo(() => {
    const updateKey = updatePanel.phase === 'available'
      ? `update:${updatePanel.report?.version ?? 'available'}`
      : '';
    const eventKey = activityEvents[0]?.id ? `event:${activityEvents[0].id}` : '';
    return [updateKey, eventKey].filter(Boolean).join('|');
  }, [activityEvents, updatePanel.phase, updatePanel.report?.version]);
  const hasNotificationAlert = Boolean(notificationAlertKey && notificationAlertKey !== seenNotificationKey);

  useEffect(() => {
    if (notificationsOpen) setSeenNotificationKey(notificationAlertKey);
  }, [notificationAlertKey, notificationsOpen]);

  const persistSettings = async (nextSettings: AppSettings) => {
    const savedSettings = await saveSettings(nextSettings);
    setSettings(savedSettings);
    await refreshLauncherData();
    return savedSettings;
  };

  const runAction = useCallback(async (label: string, action: () => Promise<unknown>) => {
    setBusyAction(label);
    setLauncherMessage(null);
    try {
      await action();
      await refreshLauncherData();
    } catch (error) {
      setLauncherMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusyAction(null);
    }
  }, [refreshLauncherData]);

  const refreshAll = useCallback(async () => {
    await runAction('refresh', async () => {
      await onRefresh();
      await refreshLauncherData();
    });
  }, [onRefresh, refreshLauncherData, runAction]);

  const runHealthCheck = async () => {
    await runAction('health', async () => {
      setHealthReport(await api.runHealthCheck());
    });
  };

  const copyDiagnostics = async () => {
    await runAction('diagnostics', async () => {
      const bundle = await api.getDiagnosticsBundle();
      await navigator.clipboard.writeText(JSON.stringify(bundle, null, 2));
      setHealthReport(bundle.health);
      addActivityEvent({
        title: t.dashboard.messages.diagnosticsCopied,
        detail: bundle.logPath,
        tone: 'success'
      });
    });
  };

  const openLogs = async () => {
    await runAction('logs', () => api.openLogsFolder());
  };

  const checkAppUpdate = useCallback(async () => {
    setUpdatePanel((current) => ({ ...current, phase: 'checking', error: null }));
    try {
      const report = await api.checkAppUpdate();
      setUpdatePanel({
        phase: report.available ? 'available' : 'up-to-date',
        report,
        error: null
      });
    } catch (error) {
      setUpdatePanel({
        phase: 'error',
        report: null,
        error: normalizeUpdateCheckError(error)
      });
    }
  }, []);

  const installAppUpdate = useCallback(async () => {
    setUpdatePanel((current) => ({ ...current, phase: 'installing', error: null }));
    try {
      await api.installAppUpdate();
      setUpdatePanel((current) => ({
        phase: 'up-to-date',
        report: current.report,
        error: null
      }));
    } catch (error) {
      setUpdatePanel((current) => ({
        phase: 'error',
        report: current.report,
        error: normalizeUpdateCheckError(error)
      }));
    }
  }, []);

  const launchFusionItem = useCallback(async (game: FusionCatalogEntry) => {
    const gameKey = fusionGameKey(game);
    setBusyAction(`play-fusion:${gameKey}`);
    setLauncherMessage(null);
    try {
      await api.fusionGameLaunch(game.sourceId, game.gameId);
      addActivityEvent({
        title: t.dashboard.messages.launchSent,
        detail: game.title,
        tone: 'success'
      });
      await refreshLauncherData();
    } catch (error) {
      setLauncherMessage(error instanceof Error ? error.message : String(error));
      setSelectedFusionKey(gameKey);
    } finally {
      setBusyAction(null);
    }
  }, [addActivityEvent, refreshLauncherData, t.dashboard.messages.launchSent]);

  const openLibraryCollection = useCallback((target: CollectionTarget) => {
    setLibraryFilter(target.filter);
    setLibraryPlatform(target.platform ?? null);
    setLibrarySearch(target.query);
    setLibrarySort(target.sort);
    setActiveView('library');
  }, [setActiveView]);

  const focusActivate = useCallback((focusId: string) => {
    const [kind, ...rest] = focusId.split(':');
    const value = rest.join(':');

    if (kind === 'nav') {
      setActiveView(value as LauncherView);
      return;
    }
    if (kind === 'fusion-game') {
      const key = safeDecodeURIComponent(rest[rest.length - 1] ?? '');
      if (rest[0] === 'hero') {
        const entry = fusionCatalog.find((game) => fusionGameKey(game) === key);
        if (entry?.installed && entry.readyToPlay) {
          void launchFusionItem(entry);
          return;
        }
      }
      setSelectedFusionKey(key);
      return;
    }
    if (kind === 'fusion-library') {
      setActiveView('library');
      setLibraryFilter('all');
      setLibraryPlatform(null);
      setLibrarySearch('');
      return;
    }
    if (kind === 'top') {
      if (value === 'refresh') void refreshAll();
      if (value === 'notifications') setNotificationsOpen((open) => !open);
      if (value === 'update-check') {
        setNotificationsOpen(true);
        void checkAppUpdate();
      }
      if (value === 'update-install') {
        setNotificationsOpen(true);
        void installAppUpdate();
      }
      if (value.startsWith('activity-event:')) {
        const gameKey = safeDecodeURIComponent(rest.slice(1).join(':'));
        const entry = fusionCatalog.find((game) => fusionGameKey(game) === gameKey || game.gameId === gameKey);
        if (entry) {
          setSelectedFusionKey(fusionGameKey(entry));
          setNotificationsOpen(false);
        }
      }
      if (value === 'settings') {
        setNotificationsOpen(false);
        setSettingsOpen(true);
      }
      return;
    }
    if (kind === 'filter') {
      setLibraryFilter(value as LibraryFilter);
      return;
    }
    if (kind === 'collection') {
      openLibraryCollection(collectionTargetForId(value));
      return;
    }
    if (focusId === 'settings:open' || focusId === 'home:settings') {
      setNotificationsOpen(false);
      setSettingsOpen(true);
      return;
    }
    if ((kind === 'downloads' && rest[0] === 'open') || focusId === 'downloads:open') {
      setActiveView('downloads');
      return;
    }
    if ((kind === 'library' && rest[0] === 'open') || focusId === 'library:open') {
      setActiveView('library');
      return;
    }

    const fallbackElement = document.querySelector<HTMLElement>(`[data-focus-id="${cssEscape(focusId)}"]`);
    if (fallbackElement && !fallbackElement.hasAttribute('disabled')) {
      fallbackElement.click();
    }
  }, [checkAppUpdate, fusionCatalog, installAppUpdate, launchFusionItem, openLibraryCollection, refreshAll, setActiveView]);

  useEffect(() => {
    if (lastFocusedElementRef.current && lastFocusedElementRef.current.isConnected) {
      lastFocusedElementRef.current.removeAttribute('data-focus-active');
    }
    lastFocusedElementRef.current = null;

    if (!focusedItemId) return;
    const element = document.querySelector<HTMLElement>(`[data-focus-id="${cssEscape(focusedItemId)}"]`);
    if (element) {
      element.setAttribute('data-focus-active', 'true');
      lastFocusedElementRef.current = element;
    }
  }, [activeView, focusedItemId, fusionCatalog.length, notificationsOpen, selectedFusionKey, settingsOpen, pendingDeepLink]);

  useGamepad({
    focusedItemId,
    setFocusedItemId,
    onActivate: focusActivate,
    onBack: () => {
      if (pendingDeepLink) setPendingDeepLink(null);
      else if (selectedFusionKey) setSelectedFusionKey(null);
      else if (notificationsOpen) setNotificationsOpen(false);
      else if (settingsOpen) setSettingsOpen(false);
      else setActiveView('home');
    },
    onMenu: (focusId) => {
      if (focusId?.startsWith('fusion-game:')) {
        const key = safeDecodeURIComponent(focusId.split(':').at(-1) ?? '');
        if (key) setSelectedFusionKey(key);
        return;
      }
      if (activeView === 'library') {
        document.querySelector<HTMLInputElement>('[data-testid="library-search"]')?.focus();
      }
    }
  });

  const bannerMessage = message || launcherMessage;

  const registerBuiltSource = async (distDir: string, sourceId: string) => {
    const sources = await api.fusionSourceList();
    const existing = sources.find((source) => source.sourceId.toLowerCase() === sourceId.toLowerCase());
    if (existing) {
      if (existing.sourceId === sourceId && existing.localDirectory === distDir) return;
      throw new Error(t.studio.wizard.sourceBindingConflict);
    }
    await api.fusionSourceAddLocal(distDir, sourceId, false, true);
    await refreshLauncherData();
  };

  return (
    <I18nProvider locale={locale}>
      <AppShell
        activeView={activeView}
        sourcesCount={fusionSources.length}
        activeOperationsCount={activeOperationsCount}
        onNavigate={setActiveView}
        onOpenSettings={() => {
          setNotificationsOpen(false);
          setSettingsOpen(true);
        }}
        onFocus={setFocusedItemId}
      >
        <TopChrome
          onRefresh={() => void refreshAll()}
          onOpenSettings={() => {
            setNotificationsOpen(false);
            setSettingsOpen(true);
          }}
          onFocus={setFocusedItemId}
          refreshing={busyAction === 'refresh'}
          notificationsOpen={notificationsOpen}
          hasNotificationAlert={hasNotificationAlert}
          updatePanel={updatePanel}
          activityEvents={activityEvents}
          onNotificationsOpenChange={setNotificationsOpen}
          onCheckAppUpdate={checkAppUpdate}
          onInstallAppUpdate={installAppUpdate}
          onOpenActivityEvent={(event) => {
            if (event.gameId) {
              setSelectedFusionKey(event.gameId);
              setNotificationsOpen(false);
            }
          }}
          games={unifiedLibraryItems}
          onSelectFusionGame={(game) => setSelectedFusionKey(fusionGameKey(game))}
          onNavigateToLibrary={(query) => {
            if (query !== undefined) {
              setLibrarySearch(query);
              setLibraryFilter('all');
              setLibraryPlatform(null);
            }
            setActiveView('library');
          }}
        />

        {bannerMessage && <div className="rh-banner select-text break-words">{bannerMessage}</div>}

        {activeView === 'studio' && (
          <StudioScreen
            onFocus={setFocusedItemId}
            onRegisterBuiltSource={registerBuiltSource}
            onConnectBuiltSource={async (distDir, sourceId, packageId) => {
              await registerBuiltSource(distDir, sourceId);
              setLibraryFilter('all');
              setLibraryPlatform(null);
              setLibrarySearch('');
              setActiveView('library');
              setSelectedFusionKey(fusionGameKey({ sourceId, gameId: packageId }));
            }}
          />
        )}

        {activeView === 'home' && (
          <HomeScreen
            loading={!dataReady}
            heroItem={homeRails.heroItem}
            rails={homeRails.rails}
            collectionCounts={unifiedCounts}
            busyAction={busyAction}
            onOpenFusion={(game) => setSelectedFusionKey(fusionGameKey(game))}
            onLaunchFusion={(game) => void launchFusionItem(game)}
            onOpenCollection={openLibraryCollection}
            onOpenSettings={() => setSettingsOpen(true)}
            onFocus={setFocusedItemId}
            fusionCount={fusionCatalog.length}
            onOpenFusionLibrary={() => {
              setActiveView('library');
              setLibraryFilter('all');
              setLibraryPlatform(null);
              setLibrarySearch('');
            }}
          />
        )}

        {activeView === 'library' && (
          <LibraryScreen
            items={visibleLibraryItems}
            allItems={unifiedLibraryItems}
            filter={libraryFilter}
            platform={libraryPlatform}
            query={librarySearch}
            sort={librarySort}
            onQueryChange={setLibrarySearch}
            onSortChange={setLibrarySort}
            onOpenCollection={openLibraryCollection}
            onOpenFusion={(game) => setSelectedFusionKey(fusionGameKey(game))}
            onFocus={setFocusedItemId}
          />
        )}

        {activeView === 'downloads' && (
          <DownloadsScreen
            fusionOperations={fusionOperations}
            fusionGames={fusionCatalog}
            onOpenFusion={(game) => setSelectedFusionKey(fusionGameKey(game))}
            onFocus={setFocusedItemId}
          />
        )}

        {selectedFusionGame && (
          <FusionGameDetailsModal
            game={selectedFusionGame}
            onClose={() => setSelectedFusionKey(null)}
            onRefresh={refreshLauncherData}
          />
        )}

        {settingsOpen && (
          <SettingsModal
            settings={settings}
            busyAction={busyAction}
            healthReport={healthReport}
            updatePanel={updatePanel}
            onClose={() => setSettingsOpen(false)}
            onSave={persistSettings}
            onSourcesChanged={refreshLauncherData}
            onRunHealth={runHealthCheck}
            onCopyDiagnostics={copyDiagnostics}
            onOpenLogs={openLogs}
            onCheckAppUpdate={checkAppUpdate}
            onInstallAppUpdate={installAppUpdate}
          />
        )}

        {pendingDeepLink && (
          <DeepLinkConfirmModal
            request={pendingDeepLink}
            onClose={() => setPendingDeepLink(null)}
          />
        )}
      </AppShell>
    </I18nProvider>
  );
}
