'use client';

import { useCallback, useEffect, useState } from 'react';
import { Dashboard } from '@/components/Dashboard';
import { I18nProvider } from '@/components/I18nProvider';
import { OnboardingWizard } from '@/components/OnboardingWizard';
import { api } from '@/lib/api';
import { useFusionSourceStore } from '@/stores/fusionSourceStore';
import { useLauncherStore } from '@/stores/launcherStore';
import { DEFAULT_SETTINGS, loadSettings, type AppSettings } from '@/lib/settings';

export default function HomePage() {
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [loading, setLoading] = useState(true);
  const [message, setMessage] = useState<string | null>(null);
  const [inOnboarding, setInOnboarding] = useState(false);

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

  if (inOnboarding) {
    return (
      <I18nProvider locale={settings.language}>
        <OnboardingWizard
          sourcesCount={fusionSources.length}
          catalogCount={fusionCatalog.length}
          settings={settings}
          initialMessage={message}
          onSettingsChange={setSettings}
          onSyncSources={async () => {
            await syncFusionData();
          }}
          onComplete={reload}
        />
      </I18nProvider>
    );
  }

  return (
    <Dashboard
      initialSettings={settings}
      initialHydrated={message === null}
      message={message}
      onRefresh={reload}
    />
  );
}
