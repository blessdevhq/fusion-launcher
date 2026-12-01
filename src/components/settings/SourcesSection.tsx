import { useState } from 'react';
import { Ban, FolderOpen, Loader2, RefreshCcw } from 'lucide-react';
import { useI18n } from '@/components/I18nProvider';
import { AddSourceCard } from './AddSourceCard';
import { useFusionSourceStore } from '@/stores/fusionSourceStore';
import { fusionErrorMessage, type FusionSourceSummary } from '@/types/fusionSource';
import { fusionText } from '@/lib/fusionText';
import { api } from '@/lib/api';
import { open } from '@tauri-apps/plugin-dialog';
import { isTauriRuntime } from '@/lib/runtime';

export function SourcesSection({
  onSourcesChanged
}: {
  onSourcesChanged: () => Promise<void>;
}) {
  const { t } = useI18n();
  const fusionSources = useFusionSourceStore((state) => state.sources);

  return (
    <section className="grid gap-4" data-testid="settings-modal-sources-panel">
      <div>
        <div className="text-sm font-semibold text-fusion-accent">{t.settings.sourcesPanel.title}</div>
        <p className="mt-2 max-w-2xl text-sm leading-6 text-white/[0.52]">
          {t.settings.sourcesPanel.copy}
        </p>
      </div>

      <AddSourceCard onAdded={onSourcesChanged} />

      <div className="rounded-sm border border-white/10 bg-black/[0.28] p-4">
        <div className="mb-3 flex items-center justify-between gap-3">
          <div className="text-sm font-semibold text-white/[0.62]">{t.settings.sourcesPanel.connected}</div>
        </div>
        <div className="grid gap-3 lg:grid-cols-2">
          {fusionSources.length === 0 ? (
            <div className="rh-empty-compact lg:col-span-2">{t.settings.sourcesPanel.empty}</div>
          ) : (
            fusionSources.map((source) => (
              <FusionSourceCard key={source.sourceId} source={source} onRefresh={onSourcesChanged} />
            ))
          )}
        </div>
      </div>
    </section>
  );
}

function FusionSourceCard({ source, onRefresh }: { source: FusionSourceSummary; onRefresh: () => Promise<void> }) {
  const { locale, t } = useI18n();
  const text = fusionText(locale);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = async (action: () => Promise<unknown>) => {
    setBusy(true); setError(null);
    try { await action(); await onRefresh(); }
    catch (caught) { setError(fusionErrorMessage(caught)); }
    finally { setBusy(false); }
  };

  const replaceDirectory = () => run(async () => {
    const selected = isTauriRuntime()
      ? await open({ directory: true, multiple: false, title: text.replaceFolder })
      : 'preview://Sources/local-release-v2';
    if (typeof selected === 'string') await api.fusionSourceAddLocal(selected, source.sourceId, source.prepareEden ?? false);
  });

  return (
    <div className="min-w-0 rounded-sm border border-fusion-line bg-fusion-raised p-4" data-testid="fusion-source-card">
      <div className="truncate text-sm font-bold">{source.name}</div>
      <div className="mt-1 break-all select-text text-xs text-white/40" data-testid="fusion-source-location">{source.localDirectory ?? source.url}</div>
      {source.localDirectory && <p className="mt-2 text-xs text-[var(--rh-muted)]">{text.localSource}{source.prepareEden ? ` · ${text.prepareEden}` : ''}</p>}
      <p className="mt-2 text-xs text-white/60">Fusion Source v1.0 · {source.gameCount} {t.common.packages}</p>
      <p className="mt-2 break-all text-xs text-white/40">{text.publicKey}: {source.publicKey ?? text.noKey}</p>
      <p className="mt-2 text-xs text-white/40">{text.signatureNote}</p>
      <div className="mt-4 flex flex-wrap gap-2">
        <button type="button" disabled={busy} className="rh-mini-action rh-focusable" onClick={() => void run(() => api.fusionSourceRefresh(source.sourceId))} data-testid="fusion-source-refresh">
          {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <RefreshCcw className="h-4 w-4" />}
          {text.refresh}
        </button>
        {source.localDirectory && (
          <button type="button" disabled={busy} className="rh-mini-action rh-focusable" onClick={() => void replaceDirectory()} data-testid="fusion-source-replace-folder">
            <FolderOpen className="h-4 w-4" />
            {text.replaceFolder}
          </button>
        )}
        <button
          type="button"
          disabled={busy}
          className="rh-mini-action rh-focusable"
          onClick={() => { if (window.confirm(text.removeSourceConfirm)) void run(() => api.fusionSourceRemove(source.sourceId)); }}
          data-testid="fusion-source-remove"
        >
          <Ban className="h-4 w-4" />
          {text.disconnect}
        </button>
      </div>
      {error && <p role="alert" className="mt-3 select-text break-words text-xs text-[var(--rh-warning)]">{error}</p>}
    </div>
  );
}
