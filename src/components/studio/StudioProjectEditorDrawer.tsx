'use client';

import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import {
  ArrowDown,
  ArrowUp,
  Check,
  DownloadCloud,
  FolderOpen,
  Loader2,
  Lock,
  Package,
  Plus,
  Save,
  Search,
  ShieldAlert,
  Sparkles,
  Trash2,
  UploadCloud,
  X
} from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useI18n } from '@/components/I18nProvider';
import { StudioProgressBar } from '@/components/studio/StudioProgressBar';
import { api } from '@/lib/api';
import { studioApi } from '@/lib/studioApi';
import {
  bumpSemver,
  formatCompactBytes,
  reorderEditableLayers,
  summarizeReleaseImpact
} from '@/lib/studioRecipeEditor';
import { studioStepProgressPercent } from '@/lib/studioProgress';
import { formatElapsedSeconds, useElapsedSeconds } from '@/lib/useElapsedSeconds';
import type { SteamSearchHit } from '@/types/fusionSource';
import type {
  StudioEditableLayer,
  StudioLayerSourceInspection,
  StudioProgressEvent,
  StudioProjectRecipeState,
  StudioProjectSummary
} from '@/types/fusionStudio';

const inputClass =
  'rh-focusable h-9 w-full min-w-0 rounded-md border border-fusion-line bg-fusion-raised px-3 text-sm text-[var(--rh-text)]';
const textareaClass =
  'rh-focusable min-h-[60px] w-full min-w-0 rounded-md border border-fusion-line bg-fusion-raised px-3 py-2 font-mono text-[11px] text-[var(--rh-text)]';
const chipClass = 'rh-filter-chip rh-focusable disabled:opacity-40';
const primaryButtonClass =
  'rh-filter-chip rh-focusable border-[var(--rh-accent)] text-[var(--rh-text)] disabled:opacity-40';

interface EditorErrorState {
  code: string;
  message: string;
}

function normalizeError(error: unknown): EditorErrorState {
  if (typeof error === 'object' && error !== null) {
    const rec = error as { code?: unknown; message?: unknown };
    if (typeof rec.code === 'string' && typeof rec.message === 'string') {
      return { code: rec.code, message: rec.message };
    }
  }
  if (error instanceof Error) {
    return { code: 'studio_error', message: error.message };
  }
  return { code: 'studio_error', message: String(error) };
}

function parseListInput(raw: string): string[] {
  return raw
    .split(/[\r\n,]+/)
    .map((item) => item.trim())
    .filter(Boolean);
}

function nextUniqueLayerId(desired: string, layers: StudioEditableLayer[]): string {
  const base = desired.trim() || 'mod-layer';
  const taken = new Set(layers.map((item) => item.id.toLowerCase()));
  if (!taken.has(base.toLowerCase())) return base;
  for (let suffix = 2; suffix < 100; suffix += 1) {
    const candidate = `${base}-${suffix}`;
    if (!taken.has(candidate.toLowerCase())) return candidate;
  }
  return `${base}-${Date.now()}`;
}

export function StudioProjectEditorDrawer({
  project,
  desktop,
  onSaved,
  onSaveAndPublish,
  onClose
}: {
  project: StudioProjectSummary;
  desktop: boolean;
  onSaved: () => Promise<void>;
  onSaveAndPublish: () => Promise<void>;
  onClose: () => void;
}) {
  const { locale, t } = useI18n();
  const studio = t.studio;
  const copy = studio.wizard.editorDrawer;
  const busyLock = useRef(false);

  const [loading, setLoading] = useState(true);
  const [recipeState, setRecipeState] = useState<StudioProjectRecipeState | null>(null);
  const [sourceName, setSourceName] = useState('');
  const [maintainer, setMaintainer] = useState('');
  const [title, setTitle] = useState(project.title);
  const [version, setVersion] = useState(project.version);
  const [summary, setSummary] = useState('');
  const [homepageUrl, setHomepageUrl] = useState('');
  const [tagsText, setTagsText] = useState('');
  const [coverUrl, setCoverUrl] = useState('');
  const [steamAppId, setSteamAppId] = useState('');
  const [steamHits, setSteamHits] = useState<SteamSearchHit[]>([]);
  const [searchingSteam, setSearchingSteam] = useState(false);
  const [fetchingSteam, setFetchingSteam] = useState(false);
  const [steamNotice, setSteamNotice] = useState<string | null>(null);
  const [layers, setLayers] = useState<StudioEditableLayer[]>([]);

  const [addMode, setAddMode] = useState<'https' | 'local'>('https');
  const [addUrl, setAddUrl] = useState('');
  const [addLocalPath, setAddLocalPath] = useState('');
  const [inspecting, setInspecting] = useState(false);
  const [progressEvent, setProgressEvent] = useState<StudioProgressEvent | null>(null);
  const [inspection, setInspection] = useState<StudioLayerSourceInspection | null>(null);
  const [newLayerId, setNewLayerId] = useState('');
  const [newLayerTitle, setNewLayerTitle] = useState('');
  const [newLayerMountPath, setNewLayerMountPath] = useState('');
  const [newLayerOptional, setNewLayerOptional] = useState(false);
  const [newLayerDefaultEnabled, setNewLayerDefaultEnabled] = useState(true);

  const [saving, setSaving] = useState(false);
  const [savedNotice, setSavedNotice] = useState(false);
  const [error, setError] = useState<EditorErrorState | null>(null);

  const elapsedSeconds = useElapsedSeconds(inspecting);
  const elapsedText = formatElapsedSeconds(elapsedSeconds);

  const applyLoadedState = useCallback((loaded: StudioProjectRecipeState) => {
    setRecipeState(loaded);
    setSourceName(loaded.sourceName);
    setMaintainer(loaded.maintainer);
    setTitle(loaded.title);
    setVersion(loaded.version);
    setSummary(loaded.summary);
    setHomepageUrl(loaded.homepageUrl);
    setTagsText(loaded.tags.join(', '));
    setCoverUrl(loaded.coverUrl);
    setSteamAppId(loaded.steamAppId);
    setSteamHits([]);
    setSteamNotice(null);
    setLayers(loaded.layers);
  }, []);

  useEffect(() => {
    if (!desktop) {
      setLoading(false);
      return;
    }
    let active = true;
    setLoading(true);
    setError(null);
    void studioApi
      .loadProjectRecipe({ projectDir: project.projectDir })
      .then((loaded) => {
        if (!active) return;
        applyLoadedState(loaded);
      })
      .catch((caught) => {
        if (!active) return;
        setError(normalizeError(caught));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [desktop, project.projectDir, applyLoadedState]);

  useEffect(() => {
    if (!desktop || !inspecting) return;
    let active = true;
    const registration = listen<StudioProgressEvent>('fusion-studio:progress', (event) => {
      if (!active || event.payload.operation !== 'inspect_layer') return;
      setProgressEvent(event.payload);
    });
    return () => {
      active = false;
      void registration.then((unlisten) => unlisten());
    };
  }, [desktop, inspecting]);

  function updateUnlockedLayer(index: number, patch: Partial<StudioEditableLayer>) {
    setSavedNotice(false);
    setLayers((current) =>
      current.map((item, idx) => (idx === index && !item.locked ? { ...item, ...patch } : item))
    );
  }

  function removeUnlockedLayer(index: number) {
    setSavedNotice(false);
    setLayers((current) => current.filter((item, idx) => idx !== index || item.locked));
  }

  async function pickLocalFolderOrZip(pickDirectory: boolean) {
    if (!desktop || busyLock.current) return;
    const selected = await open({
      directory: pickDirectory,
      multiple: false,
      filters: pickDirectory ? undefined : [{ name: 'ZIP archives', extensions: ['zip'] }]
    });
    if (typeof selected === 'string') {
      setAddLocalPath(selected);
    }
  }

  async function handleInspectSource() {
    if (!desktop || busyLock.current) return;
    if (addMode === 'https' && !addUrl.trim()) return;
    if (addMode === 'local' && !addLocalPath.trim()) return;

    busyLock.current = true;
    setInspecting(true);
    setProgressEvent(null);
    setError(null);
    setInspection(null);
    try {
      const report = await studioApi.inspectLayerSource({
        projectDir: project.projectDir,
        url: addMode === 'https' ? addUrl.trim() : null,
        localPath: addMode === 'local' ? addLocalPath.trim() : null,
        suggestedMountPath: recipeState?.defaultModMountPath ?? ''
      });
      setInspection(report);
      setNewLayerId(nextUniqueLayerId(report.suggestedId, layers));
      setNewLayerTitle(report.suggestedTitle);
      setNewLayerMountPath(report.suggestedMountPath);
      setNewLayerOptional(false);
      setNewLayerDefaultEnabled(true);
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      busyLock.current = false;
      setInspecting(false);
    }
  }

  function handleAppendInspectedLayer() {
    if (!inspection) return;
    const baseId = layers.find((item) => item.locked && item.kind === 'base')?.id ?? null;
    const cleanId = nextUniqueLayerId(newLayerId, layers);
    const created: StudioEditableLayer = {
      id: cleanId,
      title: newLayerTitle.trim() || inspection.suggestedTitle,
      description: '',
      kind: newLayerOptional ? 'addon' : 'mod',
      originKind: inspection.originKind,
      locked: false,
      localPath: inspection.localPath,
      mirrorUrl: inspection.mirrorUrl,
      mountPath: newLayerMountPath.trim(),
      optional: newLayerOptional,
      defaultEnabled: newLayerOptional && newLayerDefaultEnabled,
      dependsOn: baseId ? [baseId] : [],
      criticalFiles: inspection.criticalFiles,
      writableCopyPaths: inspection.writableCopyPaths,
      cachedBytes: inspection.sizeBytes,
      cachedPresent: true
    };
    setLayers((current) => [...current, created]);
    setInspection(null);
    setAddUrl('');
    setAddLocalPath('');
    setSavedNotice(false);
  }

  async function handleFetchSteamInfo(targetAppId?: string) {
    const id = (targetAppId ?? steamAppId).trim();
    if (!desktop || !id || busyLock.current) return;
    setFetchingSteam(true);
    setError(null);
    setSteamNotice(null);
    try {
      const meta = await api.fusionSteamAppDetails(id, locale);
      setSteamAppId(meta.appId);
      setCoverUrl(meta.coverUrl);
      if (!summary.trim() && meta.shortDescription) {
        setSummary(meta.shortDescription);
      }
      setSteamNotice(copy.steamInfoApplied);
      setSavedNotice(false);
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      setFetchingSteam(false);
    }
  }

  async function handleFindSteam() {
    const query = title.trim();
    if (!desktop || !query || busyLock.current) return;
    setSearchingSteam(true);
    setError(null);
    setSteamNotice(null);
    setSteamHits([]);
    try {
      const hits = await api.fusionSteamSearch(query, locale);
      if (hits.length === 0) {
        setSteamNotice(copy.noSteamMatches);
        return;
      }
      if (hits.length === 1) {
        setSteamAppId(hits[0].appId);
        setSavedNotice(false);
        await handleFetchSteamInfo(hits[0].appId);
        return;
      }
      setSteamHits(hits);
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      setSearchingSteam(false);
    }
  }

  async function persistRecipe(afterSave: 'stay' | 'publish') {
    if (!desktop || busyLock.current || !recipeState) return;
    busyLock.current = true;
    setSaving(true);
    setError(null);
    setSavedNotice(false);
    try {
      const unlocked = layers
        .filter((item) => !item.locked)
        .map((item) => ({
          id: item.id.trim(),
          title: item.title.trim(),
          description: item.description.trim(),
          kind: item.kind,
          localPath: item.localPath,
          mirrorUrl: item.mirrorUrl,
          mountPath: item.mountPath.trim(),
          optional: item.optional,
          defaultEnabled: item.optional && item.defaultEnabled,
          dependsOn: item.dependsOn,
          criticalFiles: item.criticalFiles,
          writableCopyPaths: item.writableCopyPaths
        }));

      const saved = await studioApi.saveProjectRecipe({
        projectDir: project.projectDir,
        sourceName: sourceName.trim(),
        maintainer: maintainer.trim(),
        title: title.trim(),
        version: version.trim(),
        summary: summary.trim(),
        homepageUrl: homepageUrl.trim(),
        tags: parseListInput(tagsText),
        coverUrl: coverUrl.trim(),
        steamAppId: recipeState.hasLocalLocator ? steamAppId.trim() : null,
        layers: unlocked
      });
      applyLoadedState(saved);
      setSavedNotice(true);
      if (afterSave === 'publish') {
        await onSaveAndPublish();
      } else {
        await onSaved();
      }
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      busyLock.current = false;
      setSaving(false);
    }
  }

  const impact = summarizeReleaseImpact(layers);
  const progressPercent = progressEvent
    ? studioStepProgressPercent(progressEvent.stepIndex, progressEvent.totalSteps, progressEvent.stage)
    : 18;
  const inspectHeadline = progressEvent
    ? `${studio.progress.stepOf(progressEvent.stepIndex, progressEvent.totalSteps)} · ${studio.progress[progressEvent.stage]}`
    : copy.inspectingProgress;

  return (
    <div
      data-testid="studio-editor-drawer"
      className="mt-3 grid w-full gap-3 rounded-md border border-fusion-line bg-fusion-surface p-3.5 text-xs text-[var(--rh-muted)]"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-fusion-line pb-2">
        <div className="flex items-center gap-2">
          <Package className="h-4 w-4 text-[var(--rh-accent)]" />
          <span className="text-sm font-semibold text-[var(--rh-text)]">{copy.title}</span>
        </div>
        <button
          type="button"
          className={chipClass}
          disabled={saving || inspecting}
          onClick={onClose}
        >
          <X className="h-3.5 w-3.5" />
          <span>{studio.wizard.closeEditAction}</span>
        </button>
      </div>

      {loading ? (
        <div className="flex items-center gap-2 py-2 text-[var(--rh-muted)]">
          <Loader2 className="h-4 w-4 animate-spin text-[var(--rh-accent)]" />
          <span>{copy.loading}</span>
        </div>
      ) : recipeState && (
        <>
          <div className="grid gap-3 md:grid-cols-2">
            <label className="grid gap-1">
              <span className="text-[var(--rh-text)]">{copy.packageTitleLabel}</span>
              <input
                value={title}
                disabled={saving}
                onChange={(event) => {
                  setTitle(event.target.value);
                  setSavedNotice(false);
                }}
                className={inputClass}
              />
            </label>

            <div className="grid gap-1">
              <span className="text-[var(--rh-text)]">{copy.versionLabel}</span>
              <div className="flex flex-wrap items-center gap-2">
                <input
                  value={version}
                  disabled={saving}
                  onChange={(event) => {
                    setVersion(event.target.value);
                    setSavedNotice(false);
                  }}
                  className={`${inputClass} w-28 flex-1 font-mono`}
                />
                <button
                  type="button"
                  data-testid="studio-editor-bump-patch"
                  disabled={saving}
                  className={chipClass}
                  onClick={() => {
                    setVersion((prev) => bumpSemver(prev, 'patch'));
                    setSavedNotice(false);
                  }}
                >
                  +0.0.1
                </button>
                <button
                  type="button"
                  data-testid="studio-editor-bump-minor"
                  disabled={saving}
                  className={chipClass}
                  onClick={() => {
                    setVersion((prev) => bumpSemver(prev, 'minor'));
                    setSavedNotice(false);
                  }}
                >
                  +0.1.0
                </button>
              </div>
            </div>

            <label className="grid gap-1">
              <span className="text-[var(--rh-text)]">{copy.summaryLabel}</span>
              <input
                value={summary}
                disabled={saving}
                placeholder={copy.summaryPlaceholder}
                onChange={(event) => {
                  setSummary(event.target.value);
                  setSavedNotice(false);
                }}
                className={inputClass}
              />
            </label>

            <label className="grid gap-1">
              <span className="text-[var(--rh-text)]">{copy.tagsLabel}</span>
              <input
                value={tagsText}
                disabled={saving}
                placeholder="modpack, graphics, fusionfix"
                onChange={(event) => {
                  setTagsText(event.target.value);
                  setSavedNotice(false);
                }}
                className={inputClass}
              />
            </label>

            {recipeState.hasLocalLocator && (
              <div className="grid gap-1.5 md:col-span-2">
                <span className="text-[var(--rh-text)]">{copy.steamAppIdLabel}</span>
                <div className="flex flex-wrap items-center gap-2">
                  <input
                    data-testid="studio-editor-steam-appid"
                    value={steamAppId}
                    disabled={saving || searchingSteam || fetchingSteam}
                    placeholder={copy.steamAppIdPlaceholder}
                    onChange={(event) => {
                      setSteamAppId(event.target.value);
                      setSavedNotice(false);
                      setSteamNotice(null);
                    }}
                    className={`${inputClass} w-32 font-mono`}
                  />
                  {desktop && (
                    <button
                      type="button"
                      data-testid="studio-editor-find-steam"
                      disabled={saving || searchingSteam || fetchingSteam || !title.trim()}
                      className={chipClass}
                      onClick={() => void handleFindSteam()}
                    >
                      {searchingSteam ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Search className="h-3.5 w-3.5" />}
                      <span>{searchingSteam ? copy.searchingSteam : copy.findOnSteamAction}</span>
                    </button>
                  )}
                  {desktop && (
                    <button
                      type="button"
                      data-testid="studio-editor-fetch-steam"
                      disabled={saving || searchingSteam || fetchingSteam || !steamAppId.trim()}
                      className={chipClass}
                      onClick={() => void handleFetchSteamInfo()}
                    >
                      {fetchingSteam ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Sparkles className="h-3.5 w-3.5" />}
                      <span>{fetchingSteam ? copy.fetchingSteamInfo : copy.fetchSteamInfoAction}</span>
                    </button>
                  )}
                  {steamNotice && (
                    <span className="text-[11px] text-[var(--rh-accent)]">{steamNotice}</span>
                  )}
                </div>
                {steamHits.length > 0 && (
                  <div className="flex flex-wrap gap-1.5">
                    {steamHits.slice(0, 5).map((hit) => (
                      <button
                        key={hit.appId}
                        type="button"
                        disabled={saving || fetchingSteam}
                        className={chipClass}
                        onClick={() => {
                          setSteamHits([]);
                          setSteamAppId(hit.appId);
                          void handleFetchSteamInfo(hit.appId);
                        }}
                      >
                        <span className="font-mono text-[10px] text-[var(--rh-accent)]">#{hit.appId}</span>
                        <span>{hit.name}</span>
                      </button>
                    ))}
                  </div>
                )}
              </div>
            )}

            <div className="flex items-center gap-3 md:col-span-2">
              {coverUrl.trim().startsWith('https://') && (
                <img
                  src={coverUrl.trim()}
                  alt=""
                  className="h-16 w-12 shrink-0 rounded border border-fusion-line object-cover"
                />
              )}
              <label className="grid min-w-0 flex-1 gap-1">
                <span className="text-[var(--rh-text)]">{copy.coverUrlLabel}</span>
                <input
                  data-testid="studio-editor-cover-url"
                  value={coverUrl}
                  disabled={saving}
                  placeholder={copy.coverUrlPlaceholder}
                  onChange={(event) => {
                    setCoverUrl(event.target.value);
                    setSavedNotice(false);
                  }}
                  className={`${inputClass} font-mono text-xs`}
                />
              </label>
            </div>
          </div>

          <section data-testid="studio-editor-layers" className="grid gap-2">
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <span className="font-semibold text-[var(--rh-text)]">{copy.layersTitle}</span>
              <span className="text-[11px] text-[var(--rh-muted)]">
                {copy.defaultMountHint(recipeState.defaultModMountPath)}
              </span>
            </div>

            <ul className="grid gap-2">
              {layers.map((layer, index) => {
                const isExternal = layer.originKind === 'external_https' || Boolean(layer.mirrorUrl);
                const prevUnlocked = index > 0 && !layers[index - 1]?.locked;
                const nextUnlocked = index + 1 < layers.length && !layers[index + 1]?.locked;

                if (layer.locked) {
                  return (
                    <li
                      key={layer.id}
                      className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-fusion-line bg-fusion-raised/30 px-3 py-2"
                    >
                      <div className="flex flex-wrap items-center gap-2">
                        <Lock className="h-3.5 w-3.5 text-[var(--rh-muted)]" />
                        <span className="font-semibold text-[var(--rh-text)]">{layer.title}</span>
                        <span className="font-mono text-[11px]">{layer.id}</span>
                      </div>
                      <span className="rounded-sm bg-fusion-raised px-1.5 py-0.5 text-[11px]">
                        {copy.baseLockedBadge}
                      </span>
                    </li>
                  );
                }

                return (
                  <li
                    key={layer.id}
                    className="grid gap-2 rounded-md border border-fusion-line bg-fusion-raised/40 p-2.5"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
                        <input
                          aria-label={copy.layerTitleLabel}
                          value={layer.title}
                          disabled={saving}
                          onChange={(event) => updateUnlockedLayer(index, { title: event.target.value })}
                          className={`${inputClass} h-8 max-w-[280px] text-xs font-semibold`}
                        />
                        <span className="font-mono text-[11px] text-[var(--rh-muted)]">{layer.id}</span>
                        <span
                          className={`rounded-sm px-1.5 py-0.5 text-[11px] ${
                            isExternal
                              ? 'bg-[var(--rh-accent)]/15 text-[var(--rh-accent)]'
                              : 'bg-fusion-raised text-[var(--rh-muted)]'
                          }`}
                        >
                          {isExternal
                            ? copy.externalBadge(formatCompactBytes(layer.cachedBytes))
                            : copy.hostedBadge(formatCompactBytes(layer.cachedBytes))}
                        </span>
                        {!layer.cachedPresent && (
                          <span className="text-[11px] text-[var(--rh-warning)]">{copy.missingCacheBadge}</span>
                        )}
                      </div>

                      <div className="flex items-center gap-1">
                        <button
                          type="button"
                          aria-label={copy.moveUpLabel}
                          title={copy.moveUpLabel}
                          disabled={saving || !prevUnlocked}
                          className={chipClass}
                          onClick={() => {
                            setLayers((curr) => reorderEditableLayers(curr, index, 'up'));
                            setSavedNotice(false);
                          }}
                        >
                          <ArrowUp className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          aria-label={copy.moveDownLabel}
                          title={copy.moveDownLabel}
                          disabled={saving || !nextUnlocked}
                          className={chipClass}
                          onClick={() => {
                            setLayers((curr) => reorderEditableLayers(curr, index, 'down'));
                            setSavedNotice(false);
                          }}
                        >
                          <ArrowDown className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          aria-label={copy.removeLayerLabel}
                          title={copy.removeLayerLabel}
                          disabled={saving}
                          className="rh-filter-chip rh-focusable text-[var(--rh-muted)] hover:border-[var(--rh-danger)] hover:text-[var(--rh-danger)] disabled:opacity-40"
                          onClick={() => removeUnlockedLayer(index)}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-3">
                      <label className="flex items-center gap-2">
                        <span>{copy.mountPathLabel}</span>
                        <input
                          value={layer.mountPath}
                          disabled={saving}
                          placeholder="(root)"
                          onChange={(event) => updateUnlockedLayer(index, { mountPath: event.target.value })}
                          className={`${inputClass} h-7 w-28 font-mono text-[11px]`}
                        />
                      </label>
                      <label className="inline-flex items-center gap-1.5 text-[var(--rh-text)]">
                        <input
                          type="checkbox"
                          checked={layer.optional}
                          disabled={saving}
                          onChange={(event) =>
                            updateUnlockedLayer(index, {
                              optional: event.target.checked,
                              defaultEnabled: event.target.checked ? layer.defaultEnabled : false
                            })
                          }
                          className="accent-fusion-accent"
                        />
                        <span>{copy.optionalAddonLabel}</span>
                      </label>
                      {layer.optional && (
                        <label className="inline-flex items-center gap-1.5 text-[var(--rh-text)]">
                          <input
                            type="checkbox"
                            checked={layer.defaultEnabled}
                            disabled={saving}
                            onChange={(event) =>
                              updateUnlockedLayer(index, { defaultEnabled: event.target.checked })
                            }
                            className="accent-fusion-accent"
                          />
                          <span>{copy.defaultEnabledLabel}</span>
                        </label>
                      )}
                    </div>

                    {layer.mirrorUrl && (
                      <p className="truncate font-mono text-[11px] text-[var(--rh-muted)]" title={layer.mirrorUrl}>
                        {layer.mirrorUrl}
                      </p>
                    )}

                    <details className="text-[11px]">
                      <summary className="cursor-pointer select-none text-[var(--rh-muted)] hover:text-[var(--rh-text)]">
                        {copy.advancedDetailsToggle(layer.criticalFiles.length, layer.writableCopyPaths.length)}
                      </summary>
                      <div className="mt-2 grid gap-2 border-t border-fusion-line pt-2">
                        <div className="grid gap-1">
                          <span className="text-[var(--rh-text)]">{copy.criticalFilesLabel}</span>
                          {layer.criticalFiles.length === 0 ? (
                            <span>{copy.noCriticalFiles}</span>
                          ) : (
                            <ul className="grid gap-1">
                              {layer.criticalFiles.map((cf, cfIndex) => (
                                <li
                                  key={`${cf.path}-${cfIndex}`}
                                  className="flex flex-wrap items-center justify-between gap-2 rounded border border-fusion-line bg-fusion-surface px-2 py-1 font-mono"
                                >
                                  <span className="truncate text-[var(--rh-text)]">{cf.path}</span>
                                  <div className="flex items-center gap-2">
                                    <span>{cf.role}</span>
                                    <button
                                      type="button"
                                      className="text-[var(--rh-muted)] hover:text-[var(--rh-danger)]"
                                      onClick={() =>
                                        updateUnlockedLayer(index, {
                                          criticalFiles: layer.criticalFiles.filter((_, idx) => idx !== cfIndex)
                                        })
                                      }
                                    >
                                      <X className="h-3 w-3" />
                                    </button>
                                  </div>
                                </li>
                              ))}
                            </ul>
                          )}
                        </div>
                        <label className="grid gap-1">
                          <span className="text-[var(--rh-text)]">{copy.writableConfigsLabel}</span>
                          <textarea
                            value={layer.writableCopyPaths.join('\n')}
                            disabled={saving}
                            onChange={(event) =>
                              updateUnlockedLayer(index, {
                                writableCopyPaths: parseListInput(event.target.value)
                              })
                            }
                            className={textareaClass}
                          />
                        </label>
                      </div>
                    </details>
                  </li>
                );
              })}
            </ul>
          </section>

          <section
            data-testid="studio-editor-add-layer"
            className="grid gap-2.5 rounded-md border border-fusion-line bg-fusion-raised/40 p-3"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-semibold text-[var(--rh-text)]">{copy.addLayerTitle}</span>
              <div className="flex flex-wrap gap-1.5">
                <button
                  type="button"
                  disabled={inspecting || saving}
                  className={addMode === 'https' ? primaryButtonClass : chipClass}
                  onClick={() => {
                    setAddMode('https');
                    setInspection(null);
                  }}
                >
                  <DownloadCloud className="h-3.5 w-3.5" />
                  <span>{copy.addModeHttps}</span>
                </button>
                <button
                  type="button"
                  disabled={inspecting || saving}
                  className={addMode === 'local' ? primaryButtonClass : chipClass}
                  onClick={() => {
                    setAddMode('local');
                    setInspection(null);
                  }}
                >
                  <FolderOpen className="h-3.5 w-3.5" />
                  <span>{copy.addModeLocal}</span>
                </button>
              </div>
            </div>

            {addMode === 'https' ? (
              <div className="grid gap-1.5">
                <div className="flex flex-wrap gap-2">
                  <input
                    value={addUrl}
                    disabled={inspecting || saving}
                    placeholder={copy.httpsUrlPlaceholder}
                    onChange={(event) => setAddUrl(event.target.value)}
                    className={`${inputClass} flex-1 font-mono text-xs`}
                  />
                  <button
                    type="button"
                    disabled={inspecting || saving || !addUrl.trim()}
                    className={primaryButtonClass}
                    onClick={() => void handleInspectSource()}
                  >
                    {inspecting ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <DownloadCloud className="h-3.5 w-3.5" />}
                    <span>{copy.inspectDownloadAction}</span>
                  </button>
                </div>
                <span className="text-[11px] text-[var(--rh-muted)]">{copy.httpsUrlHint}</span>
              </div>
            ) : (
              <div className="flex flex-wrap gap-2">
                <input
                  value={addLocalPath}
                  disabled={inspecting || saving}
                  placeholder={copy.localPathPlaceholder}
                  onChange={(event) => setAddLocalPath(event.target.value)}
                  className={`${inputClass} flex-1 font-mono text-xs`}
                />
                {desktop && (
                  <>
                    <button
                      type="button"
                      disabled={inspecting || saving}
                      className={chipClass}
                      onClick={() => void pickLocalFolderOrZip(true)}
                    >
                      {copy.pickFolderAction}
                    </button>
                    <button
                      type="button"
                      disabled={inspecting || saving}
                      className={chipClass}
                      onClick={() => void pickLocalFolderOrZip(false)}
                    >
                      {copy.pickZipAction}
                    </button>
                  </>
                )}
                <button
                  type="button"
                  disabled={inspecting || saving || !addLocalPath.trim()}
                  className={primaryButtonClass}
                  onClick={() => void handleInspectSource()}
                >
                  {inspecting ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Plus className="h-3.5 w-3.5" />}
                  <span>{copy.inspectLocalAction}</span>
                </button>
              </div>
            )}

            {inspecting && (
              <div className="grid gap-1.5 rounded border border-[var(--rh-accent)]/50 bg-fusion-surface p-2.5 text-xs">
                <div className="flex items-center justify-between gap-2 text-[var(--rh-text)]">
                  <span className="inline-flex min-w-0 items-center gap-2">
                    <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--rh-accent)]" />
                    <span className="truncate">{inspectHeadline}</span>
                  </span>
                  <span className="shrink-0 font-mono text-[var(--rh-muted)]">
                    {progressPercent}% · {elapsedText}
                  </span>
                </div>
                <StudioProgressBar label={inspectHeadline} value={progressPercent} />
              </div>
            )}

            {inspection && (
              <div className="grid gap-2.5 rounded-md border border-[var(--rh-accent)]/60 bg-fusion-surface p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-semibold text-[var(--rh-accent)]">{copy.previewTitle}</span>
                  <span className="font-mono text-[11px] text-[var(--rh-text)]">
                    {copy.previewFilesCount(inspection.fileCount, formatCompactBytes(inspection.sizeBytes))}
                  </span>
                </div>
                <p className="text-[11px] text-[var(--rh-muted)]">
                  {copy.previewMountDetected(inspection.suggestedMountPath)} · {copy.previewTopEntries}:{' '}
                  <span className="font-mono text-[var(--rh-text)]">
                    {inspection.topLevelEntries.slice(0, 6).join(', ')}
                  </span>
                </p>
                <p className="text-[11px]">
                  {copy.advancedDetailsToggle(inspection.criticalFiles.length, inspection.writableCopyPaths.length)}
                </p>
                {inspection.warnings.map((warning, idx) => (
                  <p key={idx} className="flex items-start gap-1.5 text-[11px] text-[var(--rh-warning)]">
                    <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span>{warning}</span>
                  </p>
                ))}
                <div className="grid gap-2 md:grid-cols-3">
                  <label className="grid gap-1">
                    <span>{copy.layerIdLabel}</span>
                    <input
                      value={newLayerId}
                      onChange={(event) => setNewLayerId(event.target.value)}
                      className={`${inputClass} h-8 font-mono text-xs`}
                    />
                  </label>
                  <label className="grid gap-1">
                    <span>{copy.layerTitleLabel}</span>
                    <input
                      value={newLayerTitle}
                      onChange={(event) => setNewLayerTitle(event.target.value)}
                      className={`${inputClass} h-8 text-xs`}
                    />
                  </label>
                  <label className="grid gap-1">
                    <span>{copy.mountPathLabel}</span>
                    <input
                      value={newLayerMountPath}
                      onChange={(event) => setNewLayerMountPath(event.target.value)}
                      placeholder="(root)"
                      className={`${inputClass} h-8 font-mono text-xs`}
                    />
                  </label>
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-3 text-[var(--rh-text)]">
                    <label className="inline-flex items-center gap-1.5">
                      <input
                        type="checkbox"
                        checked={newLayerOptional}
                        onChange={(event) => setNewLayerOptional(event.target.checked)}
                        className="accent-fusion-accent"
                      />
                      <span>{copy.optionalAddonLabel}</span>
                    </label>
                    {newLayerOptional && (
                      <label className="inline-flex items-center gap-1.5">
                        <input
                          type="checkbox"
                          checked={newLayerDefaultEnabled}
                          onChange={(event) => setNewLayerDefaultEnabled(event.target.checked)}
                          className="accent-fusion-accent"
                        />
                        <span>{copy.defaultEnabledLabel}</span>
                      </label>
                    )}
                  </div>
                  <button
                    type="button"
                    className={primaryButtonClass}
                    onClick={handleAppendInspectedLayer}
                  >
                    <Plus className="h-3.5 w-3.5" />
                    <span>{copy.addToBuildAction}</span>
                  </button>
                </div>
              </div>
            )}
          </section>

          {error && (
            <div
              role="alert"
              className="select-text border-l-2 border-[var(--rh-danger)] pl-3 text-xs text-[var(--rh-danger)]"
            >
              <span className="font-mono font-semibold">{error.code}</span> · {error.message}
            </div>
          )}

          {savedNotice && (
            <div className="flex items-center gap-1.5 text-xs text-[var(--rh-accent)]">
              <Check className="h-3.5 w-3.5" />
              <span>{copy.savedNotice}</span>
            </div>
          )}

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-fusion-line pt-2.5">
            <span className="text-[11px] text-[var(--rh-muted)]">
              {copy.releaseImpact(
                impact.externalCount,
                formatCompactBytes(impact.externalBytes),
                impact.hostedCount,
                impact.criticalCount
              )}
            </span>
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                data-testid="studio-editor-save"
                disabled={saving || inspecting || !title.trim() || !version.trim()}
                className={chipClass}
                onClick={() => void persistRecipe('stay')}
              >
                {saving ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Save className="h-3.5 w-3.5" />}
                <span>{copy.saveAction}</span>
              </button>
              <button
                type="button"
                data-testid="studio-editor-save-publish"
                disabled={saving || inspecting || !title.trim() || !version.trim()}
                className={primaryButtonClass}
                onClick={() => void persistRecipe('publish')}
              >
                <UploadCloud className="h-3.5 w-3.5" />
                <span>{copy.saveAndPublishAction}</span>
              </button>
            </div>
          </div>
        </>
      )}
    </div>
  );
}
