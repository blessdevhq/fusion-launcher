'use client';

import { useCallback, useEffect, useState } from 'react';
import { Dashboard } from '@/components/Dashboard';
import { DeepLinkConfirmModal } from '@/components/DeepLinkConfirmModal';
import { I18nProvider } from '@/components/I18nProvider';
import { OnboardingWizard } from '@/components/OnboardingWizard';
import { api } from '@/lib/api';
import { useFusionSourceStore } from '@/stores/fusionSourceStore';
import { useLauncherStore } from '@/stores/launcherStore';
import { DEFAULT_SETTINGS, loadSettings, type AppSettings } from '@/lib/settings';
import { getUiText } from '@/lib/i18n';
import { dismissDeepLink, startDeepLinkInbox, useDeepLinkInbox } from '@/lib/deepLinkInbox';
import { fusionGameKey } from '@/types/fusionSource';

export default function HomePage() {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [loading, setLoading] = useState(true);
  const [message, setMessage] = useState<string | null>(null);
  const [inOnboarding, setInOnboarding] = useState(false);
  const [requestedGameKey, setRequestedGameKey] = useState<string | null>(null);
  const nextLink = useDeepLinkInbox((state) => state.queue[0]);
  const linkError = useDeepLinkInbox((state) => state.error);

  const fusionSources = useFusionSourceStore((state) => state.sources);
  const fusionCatalog = useFusionSourceStore((state) => state.catalog);

  const syncFusionData = useCallback(async () => {
    const [nextSettings, nextFusionSources, nextFusionCatalog] = await Promise.all([
      loadSettings().catch(() => DEFAULT_SETTINGS),
      api.fusionSourceList(),
      api.fusionSourceListCatalog()
    ]);
    setSettings(nextSettings);
    useLauncherStore.getState().setSettings(nextSettings);
    useFusionSourceStore.getState().setSourcesAndCatalog(nextFusionSources, nextFusionCatalog);
    return nextFusionSources;
  }, []);

  const reload = useCallback(async () => {
    setLoading(true);
    try {
      const nextFusionSources = await syncFusionData();
      setInOnboarding(nextFusionSources.length === 0);
      setMessage(null);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setLoading(false);
    }
  }, [syncFusionData]);

  useEffect(() => {
    reload();
  }, [reload]);

  useEffect(() => {
    document.documentElement.lang = settings.language;
  }, [settings.language]);

  useEffect(startDeepLinkInbox, []);

  const action = nextLink?.link;
  const clearRequestedGame = useCallback(() => setRequestedGameKey(null), []);
  useEffect(() => {
    if (loading || !nextLink || (nextLink.link.action !== 'play' && nextLink.link.action !== 'install')) return;
    if (nextLink.link.action === 'play') {
      const id = nextLink.link.params.gameId;
      const matches = fusionCatalog.filter((game) => game.gameId === id || fusionGameKey(game) === id);
      if (matches.length === 1) setRequestedGameKey(fusionGameKey(matches[0]));
    }
    dismissDeepLink(nextLink.id);
  }, [fusionCatalog, loading, nextLink]);

  if (loading) {
    return (
      <main className="grid min-h-screen place-items-center bg-fusion-bg text-white/60">
        <div className="rh-boot-loader">
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img src="/fusion/mascot-head.png" alt="" className="rh-boot-mascot" />
          <div className="rh-boot-spinner" />
        </div>
      </main>
    );
  }

  const sourceUrl = action?.action === 'addSource' ? action.params.url : action?.action === 'preset' ? action.params.source : null;
  return (
    <>
    {inOnboarding ? (
      <I18nProvider locale={settings.language}>
        <OnboardingWizard
          sourcesCount={fusionSources.length}
          catalogCount={fusionCatalog.length}
          settings={settings}
          initialMessage={message ?? linkError}
          onSettingsChange={setSettings}
          onSyncSources={async () => {
            await syncFusionData();
          }}
          onComplete={reload}
        />
      </I18nProvider>
    ) : (
    <Dashboard
      initialSettings={settings}
      initialHydrated={message === null}
      message={message ?? linkError}
      onRefresh={reload}
      requestedGameKey={requestedGameKey}
      onRequestedGameHandled={clearRequestedGame}
    />
    )}
    {nextLink && sourceUrl && (
      <DeepLinkConfirmModal key={nextLink.id} onClose={() => dismissDeepLink(nextLink.id)} request={{
        id: String(nextLink.id),
        type: 'addSource',
        url: sourceUrl,
        host: new URL(sourceUrl).host,
        onConfirmSource: async () => {
          const added = await api.fusionSourceAdd(sourceUrl);
          const text = getUiText(settings.language);
          useLauncherStore.getState().addActivityEvent({ title: text.dashboard.messages.sourceConnected, detail: added.name, tone: 'success' });
          try {
            const sources = await syncFusionData();
            setInOnboarding(sources.length === 0);
            setMessage(null);
            if (action?.action === 'preset') setRequestedGameKey(fusionGameKey({ sourceId: added.sourceId, gameId: action.params.gameId }));
          } catch (error) {
            setMessage(error instanceof Error ? error.message : String(error));
          }
        }
      }} />
    )}
    </>
  );
}
