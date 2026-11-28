'use client';

import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { Check, Copy, ExternalLink, FolderOpen, Globe, KeyRound, Loader2, Pencil, Play, ShieldAlert, ShieldCheck, Trash2, Wrench, X } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useI18n } from '@/components/I18nProvider';
import { StudioProjectEditorDrawer } from '@/components/studio/StudioProjectEditorDrawer';
import { StudioPublishDrawer } from '@/components/studio/StudioPublishDrawer';
import { StudioProgressBar } from '@/components/studio/StudioProgressBar';
import { api } from '@/lib/api';
import { studioApi } from '@/lib/studioApi';
import { studioStepProgressPercent } from '@/lib/studioProgress';
import { formatElapsedSeconds, useElapsedSeconds } from '@/lib/useElapsedSeconds';
import { useFusionSourceStore } from '@/stores/fusionSourceStore';
import type {
  StudioFolderScan,
  StudioProgressEvent,
  StudioProjectSummary,
  StudioQuickBuildMode,
  StudioQuickBuildReport
} from '@/types/fusionStudio';

const SCENARIO_MODES: readonly StudioQuickBuildMode[] = ['game-modpack', 'portable-app', 'pc-port'];

const inputClass =
  'rh-focusable h-9 w-full min-w-0 rounded-md border border-fusion-line bg-fusion-raised px-3 text-sm text-[var(--rh-text)]';
const chipClass = 'rh-filter-chip rh-focusable disabled:opacity-40';
const primaryButtonClass =
  'rh-filter-chip rh-focusable border-[var(--rh-accent)] text-[var(--rh-text)] disabled:opacity-40';

interface WizardErrorState {
  code: string;
  message: string;
}

function normalizeError(error: unknown): WizardErrorState {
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

function formatPackageCount(count: number, locale: string): string {
  if (locale !== 'ru') {
    return count === 1 ? '1 package' : `${count} packages`;
  }
  const mod100 = count % 100;
  const mod10 = count % 10;
  if (mod100 >= 11 && mod100 <= 14) {
    return `${count} пакетов`;
  }
  if (mod10 === 1) {
    return `${count} пакет`;
  }
  if (mod10 >= 2 && mod10 <= 4) {
    return `${count} пакета`;
  }
  return `${count} пакетов`;
}

export function StudioWizard({
  desktop,
  onRegisterBuiltSource,
  onConnectBuiltSource
}: {
  desktop: boolean;
  onRegisterBuiltSource?: (distDir: string, sourceId: string) => Promise<void>;
  onConnectBuiltSource?: (distDir: string, sourceId: string, packageId: string) => Promise<void>;
}) {
  const { locale, t } = useI18n();
  const text = t.studio;
  const wizard = text.wizard;
  const fusionSources = useFusionSourceStore((state) => state.sources);
  const busyLock = useRef(false);

  const [myProjects, setMyProjects] = useState<StudioProjectSummary[]>([]);
  const [confirmDeleteDir, setConfirmDeleteDir] = useState<string | null>(null);
  const [deletingDir, setDeletingDir] = useState<string | null>(null);
  const [editingProjectDir, setEditingProjectDir] = useState<string | null>(null);
  const [publishingProjectDir, setPublishingProjectDir] = useState<string | null>(null);
  const [mode, setMode] = useState<StudioQuickBuildMode>('game-modpack');
  const [sourceFolder, setSourceFolder] = useState('');
  const [scan, setScan] = useState<StudioFolderScan | null>(null);
  const [executable, setExecutable] = useState('');
  const [modFolder, setModFolder] = useState('');
  const [userFilePrompt, setUserFilePrompt] = useState('');
  const [title, setTitle] = useState('');
  const [packageId, setPackageId] = useState('');
  const [version, setVersion] = useState('1.0.0');
  const [projectDir, setProjectDir] = useState('');
  const [signingKeyPath, setSigningKeyPath] = useState('');
  const [publishMode, setPublishMode] = useState<'local' | 'public'>('local');
  const [publicUrl, setPublicUrl] = useState('');
  const [steamAppId, setSteamAppId] = useState('');
  const [coverUrl, setCoverUrl] = useState('');
  const [runCleanTest, setRunCleanTest] = useState(true);
  const [autoConnect, setAutoConnect] = useState(false);

  const [busyAction, setBusyAction] = useState<'scan' | 'fix-volume' | 'build' | 'connect' | null>(null);
  const [progressEvent, setProgressEvent] = useState<StudioProgressEvent | null>(null);
  const [error, setError] = useState<WizardErrorState | null>(null);
  const [buildReport, setBuildReport] = useState<StudioQuickBuildReport | null>(null);
  const [autoConnected, setAutoConnected] = useState(false);
  const [copiedField, setCopiedField] = useState<'page' | 'url' | 'deeplink' | null>(null);
  const elapsedSeconds = useElapsedSeconds(busyAction !== null);
  const elapsedText = formatElapsedSeconds(elapsedSeconds);

  const reloadProjects = useCallback(async () => {
    if (!desktop) return;
    try {
      setMyProjects(await studioApi.listProjects());
    } catch {
      // Keep the wizard usable if initial project scan is unavailable.
    }
  }, [desktop]);

  useEffect(() => {
    void reloadProjects();
  }, [reloadProjects]);

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    const registration = listen<StudioProgressEvent>('fusion-studio:progress', (event) => {
      if (!active || event.payload.operation !== 'quick_build') return;
      setProgressEvent(event.payload);
    });
    return () => {
      active = false;
      void registration.then((unlisten) => unlisten());
    };
  }, [desktop]);

  async function runBusy(action: 'scan' | 'fix-volume' | 'build' | 'connect', work: () => Promise<void>) {
    if (busyLock.current) return;
    busyLock.current = true;
    setBusyAction(action);
    if (action === 'build') setProgressEvent(null);
    setError(null);
    try {
      await work();
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      busyLock.current = false;
      setBusyAction(null);
    }
  }

  async function performScan(targetDir: string, overwriteMeta: boolean) {
    const trimmed = targetDir.trim();
    if (!trimmed) return;
    const nextScan = await studioApi.inspectFolder({ dir: trimmed });
    setScan(nextScan);
    setSourceFolder(nextScan.dir);
    if (overwriteMeta || !executable.trim()) {
      setExecutable(nextScan.recommendedExecutable ?? '');
    }
    if (overwriteMeta || !title.trim()) {
      setTitle(nextScan.suggestedTitle);
    }
    if (overwriteMeta || !packageId.trim()) {
      setPackageId(nextScan.suggestedId);
    }
    if (overwriteMeta || !projectDir.trim()) {
      setProjectDir(nextScan.defaultProjectDir);
    }
    if (overwriteMeta || !signingKeyPath.trim()) {
      setSigningKeyPath(nextScan.defaultKeyPath);
    }
    if (nextScan.detectedSteamAppId && (overwriteMeta || !steamAppId.trim())) {
      setSteamAppId(nextScan.detectedSteamAppId);
      if (desktop) {
        void api
          .fusionSteamAppDetails(nextScan.detectedSteamAppId, locale)
          .then((meta) => {
            if (overwriteMeta || !coverUrl.trim()) {
              setCoverUrl(meta.coverUrl);
            }
          })
          .catch(() => {});
      }
    }
    setBuildReport(null);
  }

  async function pickSourceFolder() {
    if (!desktop || busyLock.current) return;
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected !== 'string') return;
    setSourceFolder(selected);
    await runBusy('scan', () => performScan(selected, true));
  }

  async function pickDirectory(apply: (value: string) => void) {
    if (!desktop || busyLock.current) return;
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected === 'string') apply(selected);
  }

  async function handleFixVolume() {
    const suggested = scan?.suggestedLibraryRoot;
    if (!suggested) return;
    await runBusy('fix-volume', async () => {
      await api.setLibraryRoot(suggested);
      await performScan(sourceFolder, false);
    });
  }

  async function handleBuild(event: React.FormEvent) {
    event.preventDefault();
    if (!canBuild) return;
    setAutoConnected(false);
    await runBusy('build', async () => {
      const effectiveUrl = publishMode === 'public' ? publicUrl.trim() : '';
      const trimmedAppId = mode === 'game-modpack' ? steamAppId.trim() : '';
      const report = await studioApi.quickBuild({
        mode,
        projectDir: projectDir.trim() || scan?.defaultProjectDir || './fusion-studio-project',
        packageId: packageId.trim() || scan?.suggestedId || 'my-package',
        title: title.trim() || scan?.suggestedTitle || 'My Package',
        version: version.trim() || '1.0.0',
        summary: null,
        maintainer: null,
        sourceFolder: sourceFolder.trim(),
        executable: executable.trim(),
        modFolder: mode === 'game-modpack' && modFolder.trim() ? modFolder.trim() : null,
        userFilePrompt: mode === 'pc-port' && userFilePrompt.trim() ? userFilePrompt.trim() : null,
        signingKeyPath: signingKeyPath.trim() || scan?.defaultKeyPath || '../keys/source.pem',
        publicUrl: effectiveUrl || null,
        store: trimmedAppId ? 'steam' : 'manual',
        appId: trimmedAppId || null,
        coverUrl: coverUrl.trim() || null,
        runCleanTest
      });
      setBuildReport(report);
      if (report.localInstallReady && autoConnect && onRegisterBuiltSource) {
        try {
          await onRegisterBuiltSource(report.distDir, report.sourceId);
          setAutoConnected(true);
        } catch {
          setAutoConnected(false);
        }
      }
      await reloadProjects();
    });
  }

  async function handleConnectBuiltSource() {
    if (!buildReport || !onConnectBuiltSource) return;
    await runBusy('connect', async () => {
      await onConnectBuiltSource(buildReport.distDir, buildReport.sourceId, buildReport.packageId);
    });
  }

  async function handleConnectProject(project: StudioProjectSummary) {
    if (!onConnectBuiltSource) return;
    await runBusy('connect', async () => {
      await onConnectBuiltSource(project.distDir, project.sourceId, project.packageId);
    });
  }

  async function handleOpenFolder(targetPath: string) {
    try {
      await studioApi.openFolder({ path: targetPath });
    } catch (caught) {
      setError(normalizeError(caught));
    }
  }

  async function handleDeleteProject(project: StudioProjectSummary) {
    setDeletingDir(project.projectDir);
    setError(null);
    try {
      await studioApi.deleteProject({ projectDir: project.projectDir });
      if (buildReport?.projectDir.toLowerCase() === project.projectDir.toLowerCase()) {
        setBuildReport(null);
      }
      setConfirmDeleteDir(null);
      await reloadProjects();
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      setDeletingDir(null);
    }
  }

  async function copyValue(field: 'page' | 'url' | 'deeplink', value: string) {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedField(field);
      setTimeout(() => setCopiedField(null), 1800);
    } catch {
      setCopiedField(null);
    }
  }

  const canBuild = Boolean(
    desktop && sourceFolder.trim()
      && executable.trim()
      && (publishMode === 'local' || publicUrl.trim())
      && busyAction === null
  );

  const liveStageHeadline = (() => {
    if (!busyAction) return '';
    if (busyAction === 'scan') return text.progress.scanning;
    if (busyAction === 'fix-volume') return text.progress.fixingVolume;
    if (busyAction === 'connect') return text.progress.connecting;
    if (progressEvent) {
      return `${text.progress.stepOf(progressEvent.stepIndex, progressEvent.totalSteps)} · ${text.progress[progressEvent.stage]}`;
    }
    return text.progress.preparing;
  })();

  const buildStepsChecklist = (() => {
    const stepIndex = progressEvent?.stepIndex ?? 1;
    const steps: Array<{ key: string; label: string; idx: number }> = [
      { key: 'prep', label: text.progress.stepPrepKey, idx: 1 },
      { key: 'pack', label: text.progress.stepPackSign, idx: 2 }
    ];
    if (runCleanTest) {
      steps.push({ key: 'verify', label: text.progress.stepVerify, idx: 3 });
    }
    if (publishMode === 'public' && publicUrl.trim()) {
      steps.push({ key: 'publish', label: text.progress.stepPublish, idx: runCleanTest ? 4 : 3 });
    }
    return steps.map((item) => ({
      ...item,
      done: stepIndex > item.idx || progressEvent?.stage === 'completed',
      active: busyAction === 'build' && progressEvent?.stage !== 'completed' && stepIndex === item.idx
    }));
  })();

  return (
    <div className="grid gap-5 border-t border-fusion-line py-4 pb-8" data-testid="studio-wizard">
      <p className="text-sm text-[var(--rh-muted)]">{wizard.intro}</p>

      {myProjects.length > 0 && (
        <section
          data-testid="studio-my-sources"
          aria-labelledby="studio-my-sources-title"
          className="grid gap-2.5 rounded-md border border-fusion-line bg-fusion-raised/40 p-3.5"
        >
          <div className="flex flex-wrap items-baseline justify-between gap-2">
            <h2 id="studio-my-sources-title" className="text-xs font-semibold uppercase tracking-[0.14em] text-[var(--rh-text)]">
              {wizard.mySourcesTitle}
            </h2>
            <span className="text-xs text-[var(--rh-muted)]">{wizard.mySourcesHint}</span>
          </div>
          <ul className="divide-y divide-fusion-line">
            {myProjects.map((item) => {
              const match = fusionSources.find((source) => source.sourceId.toLowerCase() === item.sourceId.toLowerCase());
              const connected = match?.sourceId === item.sourceId && match.localDirectory === item.distDir;
              const editOpen = editingProjectDir === item.projectDir;
              const publishOpen = publishingProjectDir === item.projectDir;
              return (
                <li
                  key={item.projectDir}
                  data-testid="studio-my-source-row"
                  className="grid gap-2 py-2.5 first:pt-1 last:pb-1 text-xs"
                >
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-sm font-semibold text-[var(--rh-text)]">{item.title}</span>
                        <span className="font-mono text-[11px] text-[var(--rh-muted)]">v{item.version}</span>
                        {(item.packageCount ?? 1) > 1 && (
                          <span
                            data-testid="studio-my-source-package-count"
                            className="rounded-sm border border-fusion-line bg-fusion-bg px-1.5 py-0.5 text-[11px] font-medium text-white/80"
                          >
                            {formatPackageCount(item.packageCount ?? 1, locale)}
                          </span>
                        )}
                        <span
                          className={`rounded-sm px-1.5 py-0.5 text-[11px] font-medium ${
                            connected
                              ? 'bg-[var(--rh-accent)]/15 text-[var(--rh-accent)]'
                              : 'bg-fusion-raised text-[var(--rh-muted)]'
                          }`}
                        >
                          {connected ? wizard.inLibraryBadge : match ? wizard.sourceBindingConflict : wizard.notConnectedBadge}
                        </span>
                      </div>
                      {(item.packageCount ?? 1) > 1 && (item.packageTitles?.length ?? 0) > 1 && (
                        <p className="mt-0.5 text-[11px] text-white/65">
                          {(item.packageTitles ?? []).join(' · ')}
                        </p>
                      )}
                      <p className="mt-0.5 select-text break-all font-mono text-[11px] text-[var(--rh-muted)]">
                        {item.projectDir}
                      </p>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                      <button
                        type="button"
                        data-testid="studio-my-source-edit"
                        aria-expanded={editOpen}
                        disabled={busyAction !== null || deletingDir !== null}
                        className={editOpen ? primaryButtonClass : chipClass}
                        onClick={() => {
                          setPublishingProjectDir(null);
                          setEditingProjectDir(editOpen ? null : item.projectDir);
                        }}
                      >
                        <Pencil className="h-3.5 w-3.5" />
                        <span>{editOpen ? wizard.closeEditAction : wizard.editProjectAction}</span>
                      </button>
                      <button
                        type="button"
                        data-testid="studio-my-source-publish"
                        aria-expanded={publishOpen}
                        disabled={busyAction !== null || deletingDir !== null}
                        className={publishOpen ? primaryButtonClass : chipClass}
                        onClick={() => {
                          setEditingProjectDir(null);
                          setPublishingProjectDir(publishOpen ? null : item.projectDir);
                        }}
                      >
                        <Globe className="h-3.5 w-3.5" />
                        <span>{publishOpen ? wizard.closePublishAction : wizard.publishProjectAction}</span>
                      </button>
                      <button
                        type="button"
                        className={chipClass}
                        onClick={() => void handleOpenFolder(item.projectDir)}
                      >
                        <ExternalLink className="h-3.5 w-3.5" />
                        <span>{wizard.openFolderAction}</span>
                      </button>
                      {item.hasDist && item.localInstallReady && onConnectBuiltSource && (
                        <button
                          type="button"
                          disabled={busyAction !== null || deletingDir !== null}
                          className={primaryButtonClass}
                          onClick={() => void handleConnectProject(item)}
                          title={match && !connected ? wizard.sourceBindingConflict : undefined}
                        >
                          <Play className="h-3.5 w-3.5" />
                          <span>{connected ? wizard.openInLibraryExisting : wizard.addToLibraryShort}</span>
                        </button>
                      )}
                      {confirmDeleteDir === item.projectDir ? (
                        <>
                          <button
                            type="button"
                            data-testid="studio-my-source-confirm-delete"
                            disabled={deletingDir !== null}
                            className="rh-filter-chip rh-focusable border-[var(--rh-danger)] text-[var(--rh-danger)] disabled:opacity-40"
                            onClick={() => void handleDeleteProject(item)}
                          >
                            {deletingDir === item.projectDir && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                            <span>{wizard.deleteProjectConfirm}</span>
                          </button>
                          <button
                            type="button"
                            aria-label={wizard.deleteProjectCancel}
                            disabled={deletingDir !== null}
                            className={chipClass}
                            onClick={() => setConfirmDeleteDir(null)}
                          >
                            <X className="h-3.5 w-3.5" />
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          data-testid="studio-my-source-delete"
                          aria-label={wizard.deleteProjectAction}
                          title={connected ? wizard.deleteProjectConnectedHint : wizard.deleteProjectNote}
                          disabled={Boolean(match) || busyAction !== null || deletingDir !== null}
                          className="rh-filter-chip rh-focusable text-[var(--rh-muted)] hover:border-[var(--rh-danger)] hover:text-[var(--rh-danger)] disabled:opacity-40"
                          onClick={() => setConfirmDeleteDir(item.projectDir)}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      )}
                    </div>
                  </div>

                  {editOpen && (
                    <StudioProjectEditorDrawer
                      project={item}
                      desktop={desktop}
                      onSaved={reloadProjects}
                      onSaveAndPublish={async () => {
                        await reloadProjects();
                        setEditingProjectDir(null);
                        setPublishingProjectDir(item.projectDir);
                      }}
                      onClose={() => setEditingProjectDir(null)}
                    />
                  )}

                  {publishOpen && (
                    <StudioPublishDrawer
                      project={item}
                      desktop={desktop}
                      onPublished={reloadProjects}
                      onClose={() => setPublishingProjectDir(null)}
                    />
                  )}
                </li>
              );
            })}
          </ul>
        </section>
      )}

      <form className="grid gap-5" data-testid="studio-quick-build-form" onSubmit={handleBuild}>
      <section className="grid gap-2.5" aria-labelledby="studio-wizard-step1">
        <h2 id="studio-wizard-step1" className="text-xs font-semibold uppercase tracking-[0.14em] text-[var(--rh-muted)]">
          {wizard.step1}
        </h2>
        <div className="grid gap-3 md:grid-cols-3">
          {SCENARIO_MODES.map((item) => {
            const active = mode === item;
            const copy = wizard.scenarios[item];
            return (
              <button
                key={item}
                type="button"
                data-testid={`studio-scenario-${item}`}
                data-focus-id={`studio:scenario-${item}`}
                aria-pressed={active}
                onClick={() => {
                  setMode(item);
                  setBuildReport(null);
                  setError(null);
                }}
                className={`rh-focusable grid content-start gap-1.5 rounded-md border p-3.5 text-left transition-colors ${
                  active
                    ? 'border-[var(--rh-accent)] bg-fusion-raised text-[var(--rh-text)]'
                    : 'border-fusion-line bg-fusion-raised/50 text-[var(--rh-muted)] hover:text-[var(--rh-text)]'
                }`}
              >
                <span className="text-sm font-semibold text-[var(--rh-text)]">{copy.title}</span>
                <span className="text-xs leading-relaxed text-[var(--rh-muted)]">{copy.description}</span>
              </button>
            );
          })}
        </div>
      </section>

      <section className="grid gap-4 border-t border-fusion-line pt-4" aria-labelledby="studio-wizard-step2">
        <h2 id="studio-wizard-step2" className="text-xs font-semibold uppercase tracking-[0.14em] text-[var(--rh-muted)]">
          {wizard.step2}
        </h2>

        <div className="grid gap-1.5">
          <label htmlFor="studio-wizard-source-input" className="text-xs text-[var(--rh-muted)]">
            {wizard.sourceFolderLabel[mode]}
          </label>
          <div className="flex flex-wrap gap-2">
            <input
              id="studio-wizard-source-input"
              data-testid="studio-wizard-source-folder"
              data-focus-id="studio:wizard-source-folder"
              value={sourceFolder}
              onChange={(event) => setSourceFolder(event.target.value)}
              placeholder={mode === 'game-modpack' ? 'F:\\Games\\Grand Theft Auto IV\\GTAIV' : 'F:\\Tools\\MyApp'}
              className={`${inputClass} flex-1`}
            />
            {desktop && (
              <button
                type="button"
                data-testid="studio-wizard-browse-source"
                data-focus-id="studio:wizard-browse-source"
                disabled={busyAction !== null}
                className={chipClass}
                onClick={() => void pickSourceFolder()}
              >
                <FolderOpen className="h-3.5 w-3.5" />
                <span>{text.browse}</span>
              </button>
            )}
            <button
              type="button"
              data-testid="studio-wizard-scan"
              data-focus-id="studio:wizard-scan"
              disabled={!desktop || !sourceFolder.trim() || busyAction !== null}
              className={chipClass}
              onClick={() => void runBusy('scan', () => performScan(sourceFolder, true))}
            >
              {busyAction === 'scan' && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              <span>{busyAction === 'scan' ? wizard.scanning : wizard.scanFolder}</span>
            </button>
          </div>
        </div>

        {scan && mode === 'game-modpack' && !scan.sameVolumeAsLibrary && scan.suggestedLibraryRoot && (
          <div
            data-testid="studio-wizard-volume-warning"
            role="status"
            className="flex flex-wrap items-center justify-between gap-3 border-l-2 border-[var(--rh-warning)] pl-3 text-xs text-[var(--rh-muted)]"
          >
            <div className="flex items-start gap-2">
              <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-[var(--rh-warning)]" />
              <p>{wizard.volumeMismatch(scan.volumeRoot ?? '', scan.libraryRoot, scan.suggestedLibraryRoot)}</p>
            </div>
            <button
              type="button"
              data-testid="studio-wizard-fix-volume"
              data-focus-id="studio:wizard-fix-volume"
              disabled={busyAction !== null}
              className={`${chipClass} border-[var(--rh-warning)] text-[var(--rh-text)]`}
              onClick={() => void handleFixVolume()}
            >
              {busyAction === 'fix-volume'
                ? <Loader2 className="h-3.5 w-3.5 animate-spin" />
                : <Wrench className="h-3.5 w-3.5" />}
              <span>
                {busyAction === 'fix-volume'
                  ? wizard.fixingVolume
                  : wizard.fixVolumeAction(scan.suggestedLibraryRoot)}
              </span>
            </button>
          </div>
        )}

        {scan && mode === 'game-modpack' && scan.sameVolumeAsLibrary && (
          <div data-testid="studio-wizard-volume-ok" className="flex items-center gap-2 text-xs text-[var(--rh-accent)]">
            <ShieldCheck className="h-4 w-4 shrink-0" />
            <span>{wizard.volumeOk(scan.volumeRoot ?? scan.libraryRoot)}</span>
          </div>
        )}

        <div className="grid gap-3 md:grid-cols-2">
          <div className="grid gap-1 text-xs text-[var(--rh-muted)]">
            <label htmlFor="studio-wizard-executable">{wizard.executableLabel}</label>
            {scan && scan.executables.length > 0 ? (
              <select
                id="studio-wizard-executable"
                data-testid="studio-wizard-executable"
                data-focus-id="studio:wizard-executable"
                value={executable}
                onChange={(event) => setExecutable(event.target.value)}
                className={inputClass}
              >
                {scan.executables.map((item) => (
                  <option key={item.relativePath} value={item.relativePath}>
                    {item.relativePath}
                  </option>
                ))}
              </select>
            ) : (
              <input
                id="studio-wizard-executable"
                data-testid="studio-wizard-executable"
                data-focus-id="studio:wizard-executable"
                value={executable}
                onChange={(event) => setExecutable(event.target.value)}
                placeholder={wizard.executablePlaceholder}
                className={inputClass}
              />
            )}
            {scan && scan.executables.length === 0 && (
              <span className="text-[11px] text-[var(--rh-warning)]">{wizard.noExeFound}</span>
            )}
          </div>

          <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
            <span>{wizard.packageTitleLabel}</span>
            <input
              data-testid="studio-wizard-title"
              data-focus-id="studio:wizard-title"
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              placeholder="Grand Theft Auto IV Modpack"
              className={inputClass}
            />
          </label>
        </div>

        {mode === 'game-modpack' && (
          <div className="grid gap-1 text-xs text-[var(--rh-muted)]">
            <label htmlFor="studio-wizard-mod-folder">{wizard.modFolderLabel}</label>
            <div className="flex flex-wrap gap-2">
              <input
                id="studio-wizard-mod-folder"
                data-testid="studio-wizard-mod-folder"
                data-focus-id="studio:wizard-mod-folder"
                value={modFolder}
                onChange={(event) => setModFolder(event.target.value)}
                placeholder="./layers/fusion-starter"
                className={`${inputClass} flex-1`}
              />
              {desktop && (
                <button
                  type="button"
                  disabled={busyAction !== null}
                  className={chipClass}
                  onClick={() => void pickDirectory(setModFolder)}
                >
                  {text.browse}
                </button>
              )}
            </div>
            <span className="text-[11px] text-[var(--rh-muted)]">{wizard.modFolderHint}</span>
          </div>
        )}

        {mode === 'pc-port' && (
          <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
            <span>{wizard.userFilePromptLabel}</span>
            <input
              data-testid="studio-wizard-user-prompt"
              value={userFilePrompt}
              onChange={(event) => setUserFilePrompt(event.target.value)}
              placeholder="Select your legally owned game data file"
              className={inputClass}
            />
          </label>
        )}

        <details className="rounded-md border border-fusion-line bg-fusion-raised/40 px-3 py-2 text-xs text-[var(--rh-muted)]">
          <summary className="rh-focusable cursor-pointer select-none font-medium text-[var(--rh-text)]">
            {wizard.advancedToggle}
          </summary>
          <div className="mt-3 grid gap-3 md:grid-cols-2">
            <label className="grid gap-1">
              <span>{wizard.packageIdLabel}</span>
              <input
                data-testid="studio-wizard-package-id"
                value={packageId}
                onChange={(event) => setPackageId(event.target.value)}
                placeholder="grand-theft-auto-iv"
                className={inputClass}
              />
            </label>
            <label className="grid gap-1">
              <span>{wizard.versionLabel}</span>
              <input
                value={version}
                onChange={(event) => setVersion(event.target.value)}
                placeholder="1.0.0"
                className={inputClass}
              />
            </label>
            <label className="grid gap-1">
              <span>{wizard.projectDirLabel}</span>
              <input
                value={projectDir}
                onChange={(event) => setProjectDir(event.target.value)}
                className={inputClass}
              />
            </label>
            <label className="grid gap-1">
              <span>{wizard.signingKeyLabel}</span>
              <input
                value={signingKeyPath}
                onChange={(event) => setSigningKeyPath(event.target.value)}
                className={inputClass}
              />
            </label>
            <label className="flex items-center gap-2 text-xs text-[var(--rh-text)] md:col-span-2">
              <input
                type="checkbox"
                checked={runCleanTest}
                onChange={(event) => setRunCleanTest(event.target.checked)}
              />
              <span>{wizard.runCleanTestLabel}</span>
            </label>
          </div>
        </details>
      </section>

      <section className="grid gap-3 border-t border-fusion-line pt-4" aria-labelledby="studio-wizard-step3">
        <h2 id="studio-wizard-step3" className="text-xs font-semibold uppercase tracking-[0.14em] text-[var(--rh-muted)]">
          {wizard.step3}
        </h2>

        <div className="grid gap-2">
          <span className="text-xs text-[var(--rh-muted)]">{wizard.targetLabel}</span>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              data-testid="studio-target-local"
              aria-pressed={publishMode === 'local'}
              onClick={() => setPublishMode('local')}
              className={`rh-filter-chip rh-focusable ${publishMode === 'local' ? 'rh-filter-chip-active' : ''}`}
            >
              {wizard.targetLocal}
            </button>
            <button
              type="button"
              data-testid="studio-target-public"
              aria-pressed={publishMode === 'public'}
              onClick={() => {
                setPublishMode('public');
                if (!publicUrl.trim()) {
                  const slug = (packageId.trim() || scan?.suggestedId || 'gta4-source').replace(/-source$/i, '');
                  setPublicUrl(`https://username.github.io/${slug}/`);
                }
              }}
              className={`rh-filter-chip rh-focusable ${publishMode === 'public' ? 'rh-filter-chip-active' : ''}`}
            >
              {wizard.targetPublic}
            </button>
          </div>
        </div>

        {publishMode === 'public' && (
          <div className="grid gap-3 rounded-md border border-fusion-line bg-fusion-raised/40 p-3 text-xs text-[var(--rh-muted)] md:grid-cols-2">
            <label className="grid gap-1 md:col-span-2">
              <span className="text-[var(--rh-text)]">{wizard.publicUrlRequired}</span>
              <input
                data-testid="studio-wizard-public-url"
                value={publicUrl}
                onChange={(event) => setPublicUrl(event.target.value)}
                placeholder="https://blessdevhq.github.io/fusion-gta4-source/"
                className={inputClass}
              />
            </label>
            {mode === 'game-modpack' && (
              <label className="grid gap-1 md:col-span-2">
                <span>{wizard.steamAppIdLabel}</span>
                <input
                  data-testid="studio-wizard-steam-appid"
                  value={steamAppId}
                  onChange={(event) => setSteamAppId(event.target.value)}
                  placeholder="12210"
                  className={inputClass}
                />
                {scan?.detectedSteamAppId && steamAppId.trim() === scan.detectedSteamAppId && (
                  <span className="text-[11px] text-[var(--rh-accent)]">
                    {wizard.steamAppIdDetected(scan.detectedSteamAppId)}
                  </span>
                )}
              </label>
            )}
            <p className="md:col-span-2 text-[11px] text-[var(--rh-accent)]">{wizard.publicPrivacyNote}</p>
          </div>
        )}

        <div className="flex flex-wrap items-center gap-3">
          <button
            type="submit"
            data-testid="studio-wizard-build"
            data-focus-id="studio:wizard-build"
            disabled={!canBuild}
            className={primaryButtonClass}
          >
            {busyAction === 'build' && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
            <span>{busyAction === 'build' ? wizard.building : wizard.buildAction}</span>
          </button>
          <span className="text-xs text-[var(--rh-muted)]">{wizard.largeFolderNote}</span>
        </div>

        {publishMode === 'local' && (
          <label className="inline-flex items-center gap-2 text-xs text-[var(--rh-text)]">
            <input
              type="checkbox"
              checked={autoConnect}
              onChange={(event) => setAutoConnect(event.target.checked)}
              className="accent-fusion-accent"
            />
            <span>{wizard.autoConnectLabel}</span>
          </label>
        )}

        {busyAction !== null && (
          <div
            data-testid="studio-wizard-progress"
            role="status"
            aria-live="polite"
            className="grid gap-2.5 rounded-md border border-[var(--rh-accent)]/50 bg-fusion-raised p-3.5 text-xs text-[var(--rh-text)]"
          >
            <div className="flex items-center justify-between gap-3">
              <div className="flex min-w-0 items-center gap-2 font-medium">
                <Loader2 className="h-4 w-4 shrink-0 animate-spin text-[var(--rh-accent)]" />
                <span className="truncate">{liveStageHeadline}</span>
              </div>
              <span data-testid="studio-wizard-elapsed" className="shrink-0 font-mono text-[var(--rh-muted)]">
                {busyAction === 'build' && progressEvent
                  ? `${studioStepProgressPercent(progressEvent.stepIndex, progressEvent.totalSteps, progressEvent.stage)}% · ${text.progress.elapsed(elapsedText)}`
                  : text.progress.elapsed(elapsedText)}
              </span>
            </div>
            <StudioProgressBar
              label={liveStageHeadline}
              value={
                busyAction === 'build'
                  ? studioStepProgressPercent(
                      progressEvent?.stepIndex ?? 1,
                      progressEvent?.totalSteps ?? (2 + Number(runCleanTest) + Number(publishMode === 'public' && Boolean(publicUrl.trim()))),
                      progressEvent?.stage
                    )
                  : null
              }
              max={100}
              className="h-1.5 w-full"
            />
            {busyAction === 'build' && (
              <ol className="flex flex-wrap gap-x-4 gap-y-1.5 text-[11px] text-[var(--rh-muted)]">
                {buildStepsChecklist.map((item) => (
                  <li
                    key={item.key}
                    className={`inline-flex items-center gap-1.5 ${
                      item.done
                        ? 'text-[var(--rh-accent)]'
                        : item.active
                          ? 'font-medium text-[var(--rh-text)]'
                          : ''
                    }`}
                  >
                    {item.done ? (
                      <Check className="h-3.5 w-3.5 shrink-0" />
                    ) : item.active ? (
                      <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-[var(--rh-accent)]" />
                    ) : (
                      <span className="inline-block h-1.5 w-1.5 rounded-full bg-fusion-line" aria-hidden="true" />
                    )}
                    <span>{item.idx}. {item.label}</span>
                  </li>
                ))}
              </ol>
            )}
            <p className="text-[11px] text-[var(--rh-muted)]">{text.progress.stayOpenNote}</p>
          </div>
        )}

        {error && (
          <div
            data-testid="studio-wizard-error"
            role="alert"
            className="select-text border-l-2 border-[var(--rh-danger)] pl-3 text-xs text-[var(--rh-danger)]"
          >
            <span className="font-mono font-semibold">{error.code}</span> · {error.message}
          </div>
        )}

        {buildReport && (
          <div
            data-testid="studio-wizard-result"
            className="grid gap-3 rounded-md border border-[var(--rh-accent)]/60 bg-fusion-raised p-4 text-xs text-[var(--rh-muted)]"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-sm font-semibold text-[var(--rh-accent)]">{wizard.resultTitle}</p>
              <span className="font-mono text-[11px] text-[var(--rh-text)]">
                {buildReport.sourceId} · {buildReport.artifactsCount} artifacts
              </span>
            </div>

            <div className="flex flex-wrap items-center gap-3 text-[var(--rh-text)]">
              <span className="inline-flex items-center gap-1.5">
                <ShieldCheck className="h-3.5 w-3.5 text-[var(--rh-accent)]" />
                {buildReport.testReport?.allPassed ? wizard.verifyPassed : wizard.verifySkipped}
              </span>
              <span className="inline-flex items-center gap-1.5">
                <KeyRound className="h-3.5 w-3.5 text-[var(--rh-accent)]" />
                {buildReport.keyCreated ? wizard.keyCreatedBadge : wizard.keyReusedBadge}
              </span>
            </div>

            <p className="select-text break-all font-mono">dist: {buildReport.distDir}</p>
            <p className="select-text break-all">
              <span className="font-mono">{buildReport.signingKeyPath}</span> — {buildReport.backupGuidance.summary}
            </p>

            {buildReport.publishReport && (
              <div className="grid gap-2 select-text border-t border-fusion-line pt-3">
                <p className="font-medium text-[var(--rh-text)]">{wizard.publishedSiteNote}</p>
                <p className="break-all font-mono text-[11px]">{buildReport.publishReport.publicIndexUrl}</p>
                <p className="break-all font-mono text-[11px]">{buildReport.publishReport.deepLinkUrl}</p>
                <div className="flex flex-wrap gap-2">
                  {desktop && buildReport.siteDir && (
                    <button
                      type="button"
                      className={primaryButtonClass}
                      onClick={() => {
                        setPublishingProjectDir(buildReport.projectDir);
                        document.getElementById('studio-my-sources-title')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
                      }}
                    >
                      <Globe className="h-3.5 w-3.5" />
                      <span>{wizard.publishDrawer.openDeployPanel}</span>
                    </button>
                  )}
                  {desktop && buildReport.siteDir && (
                    <button
                      type="button"
                      className={chipClass}
                      onClick={() => void handleOpenFolder(buildReport.siteDir!)}
                    >
                      <ExternalLink className="h-3.5 w-3.5" />
                      <span>{wizard.openSiteFolderAction}</span>
                    </button>
                  )}
                  <button
                    type="button"
                    className={chipClass}
                    onClick={() => {
                      const idxUrl = buildReport.publishReport!.publicIndexUrl;
                      const pageUrl = idxUrl.endsWith('/source-index.json')
                        ? idxUrl.slice(0, -'source-index.json'.length)
                        : idxUrl;
                      void copyValue('page', pageUrl);
                    }}
                  >
                    {copiedField === 'page' ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                    <span>{copiedField === 'page' ? text.copied : wizard.copyInstallPage}</span>
                  </button>
                  <button
                    type="button"
                    className={chipClass}
                    onClick={() => void copyValue('url', buildReport.publishReport!.publicIndexUrl)}
                  >
                    {copiedField === 'url' ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                    <span>{copiedField === 'url' ? text.copied : wizard.copySourceUrl}</span>
                  </button>
                  <button
                    type="button"
                    className={chipClass}
                    onClick={() => void copyValue('deeplink', buildReport.publishReport!.deepLinkUrl)}
                  >
                    {copiedField === 'deeplink' ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                    <span>{copiedField === 'deeplink' ? text.copied : wizard.copyDeepLink}</span>
                  </button>
                </div>
                <p className="text-[11px] text-[var(--rh-muted)]">{wizard.shareLinksHint}</p>
                <div className="mt-1 grid gap-1 text-[11px] text-[var(--rh-muted)]">
                  <p className="font-semibold text-[var(--rh-text)]">{wizard.publishStepsTitle}</p>
                  {wizard.publishSteps.map((stepLine, index) => (
                    <p key={index}>{stepLine}</p>
                  ))}
                </div>
              </div>
            )}

            {buildReport.localInstallReady && onConnectBuiltSource && (
              <div className="flex flex-wrap items-center gap-3 border-t border-fusion-line pt-3">
                <button
                  type="button"
                  data-testid="studio-wizard-open-library"
                  data-focus-id="studio:wizard-open-library"
                  disabled={busyAction !== null}
                  className={primaryButtonClass}
                  onClick={() => void handleConnectBuiltSource()}
                >
                  {busyAction === 'connect'
                    ? <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    : <Play className="h-3.5 w-3.5" />}
                  <span>
                    {busyAction === 'connect'
                      ? wizard.openingInLibrary
                      : autoConnected
                        ? wizard.openInLibraryExisting
                        : wizard.openInLibraryAction}
                  </span>
                </button>
                {desktop && (
                  <button
                    type="button"
                    className={chipClass}
                    onClick={() => void handleOpenFolder(buildReport.projectDir)}
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    <span>{wizard.openFolderAction}</span>
                  </button>
                )}
                <span className="text-xs text-[var(--rh-muted)]">
                  {autoConnected ? wizard.autoConnectedNotice : wizard.openInLibraryNote}
                </span>
              </div>
            )}


          </div>
        )}
      </section>
      </form>
    </div>
  );
}
