import { useState } from 'react';
import { AlertTriangle, FolderOpen, Loader2, PackagePlus, ShieldAlert } from 'lucide-react';
import { open } from '@tauri-apps/plugin-dialog';
import { isTauriRuntime } from '@/lib/runtime';
import { useI18n } from '@/components/I18nProvider';
import { api } from '@/lib/api';
import { fusionErrorMessage, type SourcePreview } from '@/types/fusionSource';
import { fusionText } from '@/lib/fusionText';

export function AddSourceCard({ onAdded }: { onAdded: () => Promise<void> }) {
  const { locale, t } = useI18n();
  const fusion = fusionText(locale);
  const strings = t.settings.sourcesPanel;
  const [input, setInput] = useState('');
  const [checking, setChecking] = useState(false);
  const [adding, setAdding] = useState(false);
  const [preview, setPreview] = useState<SourcePreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [localDirectory, setLocalDirectory] = useState<string | null>(null);
  const [prepareEden, setPrepareEden] = useState(false);

  const trimmed = input.trim();
  const busy = checking || adding;

  const check = async () => {
    if (!trimmed) return;
    setChecking(true);
    setError(null);
    setNotice(null);
    setPreview(null);
    try {
      setPreview(localDirectory
        ? { kind: 'fusion_source', source: await api.fusionSourcePreviewLocal(localDirectory) }
        : await api.previewAnySource(trimmed));
    } catch (caught) {
      setError(fusionErrorMessage(caught));
    } finally {
      setChecking(false);
    }
  };

  const chooseLocal = async () => {
    setChecking(true); setError(null); setNotice(null);
    try {
      const selected = isTauriRuntime()
        ? await open({ directory: true, multiple: false, title: fusion.localFolder })
        : 'preview://Sources/local-release';
      if (typeof selected !== 'string') return;
      setInput(selected); setLocalDirectory(selected); setPreview(null); setPrepareEden(false);
      const source = await api.fusionSourcePreviewLocal(selected);
      setPreview({ kind: 'fusion_source', source });
    } catch (caught) { setError(fusionErrorMessage(caught)); }
    finally { setChecking(false); }
  };

  const add = async () => {
    if (!trimmed) return;
    setAdding(true);
    setError(null);
    setNotice(null);
    try {
      if (localDirectory && preview) {
        await api.fusionSourceAddLocal(localDirectory, preview.source.sourceId, prepareEden);
      } else {
        await api.addAnySource(trimmed);
      }
      await onAdded();
      setNotice(strings.added);
      setInput('');
      setPreview(null);
      setLocalDirectory(null); setPrepareEden(false);
    } catch (caught) {
      setError(fusionErrorMessage(caught));
    } finally {
      setAdding(false);
    }
  };

  return (
    <div className="rounded-sm border border-white/10 bg-black/[0.34] p-4" data-testid="add-source">
      <div className="flex items-center gap-2 text-sm font-semibold text-fusion-accent">
        <PackagePlus className="h-4 w-4" />
        {strings.addTitle}
      </div>
      <p className="mt-2 max-w-2xl text-sm leading-6 text-white/[0.52]">{strings.addCopy}</p>

      <div className="mt-3 grid gap-2 lg:grid-cols-[minmax(0,1fr)_auto_auto]">
        <textarea
          value={input}
          disabled={busy}
          onChange={(event) => { setInput(event.target.value); setPreview(null); setLocalDirectory(null); setPrepareEden(false); }}
          onKeyDown={(event) => {
            if ((event.ctrlKey || event.metaKey) && event.key === 'Enter' && !busy && trimmed) void check();
          }}
          className="min-h-20 min-w-0 resize-y rounded-sm border border-white/10 bg-black/40 px-3 py-2 text-sm text-white/80 outline-none transition placeholder:text-white/25 focus:border-white/60"
          placeholder={strings.placeholder}
          data-testid="add-source-input"
        />
        <button
          type="button"
          onClick={check}
          disabled={busy || !trimmed}
          className="rh-mini-action h-11 justify-center"
          data-testid="add-source-check"
        >
          {checking ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <ShieldAlert className="h-3.5 w-3.5" />}
          {t.common.check}
        </button>
        <button
          type="button"
          onClick={add}
          disabled={busy || !trimmed || Boolean(localDirectory && !preview)}
          className="rh-primary-action h-11 justify-center"
          data-testid="add-source-add"
        >
          {adding ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <PackagePlus className="h-3.5 w-3.5" />}
          {adding ? strings.adding : strings.addButton}
        </button>
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-3">
        <button type="button" disabled={busy} onClick={() => void chooseLocal()} className="rh-mini-action rh-focusable" data-testid="add-source-local">
          <FolderOpen className="h-4 w-4" />
          {fusion.localFolder}
        </button>
        <p className="text-xs text-[var(--rh-muted)]">{fusion.localSourceNote}</p>
      </div>

      {localDirectory && (
        <div className="mt-3 text-sm">
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={prepareEden} disabled={busy} onChange={(event) => setPrepareEden(event.target.checked)} data-testid="add-source-prepare-eden" className="accent-[var(--rh-accent)]" />
            {fusion.prepareEden}
          </label>
          <p className="mt-1 text-xs text-[var(--rh-muted)]">{fusion.prepareEdenNote}</p>
        </div>
      )}

      {error && (
        <div role="alert" className="mt-3 flex items-center gap-2 rounded-sm border border-red-300/[0.2] bg-red-300/10 px-3 py-2 text-xs font-semibold text-red-100/90">
          <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
          <span className="min-w-0 break-words select-text whitespace-pre-line">{error}</span>
        </div>
      )}

      {notice && (
        <div className="mt-3 flex items-center gap-2 rounded-sm border border-emerald-200/[0.22] bg-emerald-300/10 px-3 py-2 text-xs font-semibold text-emerald-100/90">
          <PackagePlus className="h-3.5 w-3.5 shrink-0" />
          <span className="min-w-0 break-words">{notice}</span>
        </div>
      )}

      {preview && (
        <div className="mt-4 border-t border-fusion-line pt-4 text-sm" data-testid="add-source-preview">
          <div className="font-semibold">{preview.source.name}</div>
          <div className="mt-1 break-all text-white/50">{preview.source.localDirectory ?? preview.source.url}</div>
          <div className="mt-2 text-white/70">Fusion Source v1.0 · {preview.source.gameCount} {t.common.packages}</div>
          <p className="mt-2 break-all text-white/50">{fusion.publicKey}: {preview.source.publicKey ?? fusion.noKey}</p>
          <p className="mt-2 text-white/50">{fusion.signatureNote}</p>
          <p className="mt-2 text-white/50">{fusion.indexNote}</p>
        </div>
      )}
    </div>
  );
}
