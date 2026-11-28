'use client';

import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import {
  Check,
  Copy,
  ExternalLink,
  Globe,
  KeyRound,
  Loader2,
  LogIn,
  LogOut,
  Search,
  ShieldCheck,
  UploadCloud,
  X
} from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useI18n } from '@/components/I18nProvider';
import { StudioProgressBar } from '@/components/studio/StudioProgressBar';
import { api } from '@/lib/api';
import { studioApi } from '@/lib/studioApi';
import { formatCompactBytes, summarizeReleaseImpact } from '@/lib/studioRecipeEditor';
import { publishDrawerProgressPercent } from '@/lib/studioProgress';
import { formatElapsedSeconds, useElapsedSeconds } from '@/lib/useElapsedSeconds';
import type { SteamSearchHit } from '@/types/fusionSource';
import type {
  StudioDeployGithubPagesReport,
  StudioGithubDeviceStartReport,
  StudioGithubStatus,
  StudioProgressEvent,
  StudioProjectRecipeState,
  StudioProjectSummary,
  StudioPublishProjectReport
} from '@/types/fusionStudio';

const inputClass =
  'rh-focusable h-9 w-full min-w-0 rounded-md border border-fusion-line bg-fusion-raised px-3 text-sm text-[var(--rh-text)]';
const chipClass = 'rh-filter-chip rh-focusable disabled:opacity-40';
const primaryButtonClass =
  'rh-filter-chip rh-focusable border-[var(--rh-accent)] text-[var(--rh-text)] disabled:opacity-40';

interface DrawerErrorState {
  code: string;
  message: string;
}

function normalizeError(error: unknown): DrawerErrorState {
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

function initialRepoName(project: StudioProjectSummary): string {
  if (project.publicUrl) {
    try {
      const parsed = new URL(project.publicUrl);
      const segment = parsed.pathname.split('/').filter(Boolean)[0];
      if (segment) return segment;
    } catch {
      // Fall back to deterministic package slug below.
    }
  }
  return `fusion-${project.packageId}`;
}

export function StudioPublishDrawer({
  project,
  desktop,
  onPublished,
  onClose
}: {
  project: StudioProjectSummary;
  desktop: boolean;
  onPublished?: () => Promise<void>;
  onClose: () => void;
}) {
  const { locale, t } = useI18n();
  const studio = t.studio;
  const drawerCopy = studio.wizard.publishDrawer;
  const busyLock = useRef(false);

  const [repoName, setRepoName] = useState(() => initialRepoName(project));
  const [manualPublicUrl, setManualPublicUrl] = useState(
    () => project.publicUrl ?? `https://username.github.io/${initialRepoName(project)}/`
  );
  const [steamAppId, setSteamAppId] = useState(() => project.detectedAppId ?? '');
  const [searchingSteam, setSearchingSteam] = useState(false);
  const [steamHits, setSteamHits] = useState<SteamSearchHit[]>([]);
  const [steamSearchEmpty, setSteamSearchEmpty] = useState(false);
  const [signingKeyPath, setSigningKeyPath] = useState(() => project.defaultKeyPath);
  const [runCleanTest, setRunCleanTest] = useState(true);

  const [githubStatus, setGithubStatus] = useState<StudioGithubStatus | null>(null);
  const [checkingGithub, setCheckingGithub] = useState(desktop);
  const [showOAuthLogin, setShowOAuthLogin] = useState(false);
  const [clientIdInput, setClientIdInput] = useState('');
  const [startingLogin, setStartingLogin] = useState(false);
  const [deviceSession, setDeviceSession] = useState<StudioGithubDeviceStartReport | null>(null);
  const [pollIntervalSec, setPollIntervalSec] = useState(5);

  const [busyAction, setBusyAction] = useState<'build' | 'deploy' | null>(null);
  const [progressEvent, setProgressEvent] = useState<StudioProgressEvent | null>(null);
  const [recipePreview, setRecipePreview] = useState<StudioProjectRecipeState | null>(null);
  const [error, setError] = useState<DrawerErrorState | null>(null);
  const [publishResult, setPublishResult] = useState<StudioPublishProjectReport | null>(null);
  const [deployResult, setDeployResult] = useState<StudioDeployGithubPagesReport | null>(null);
  const [copiedField, setCopiedField] = useState<'page' | 'url' | 'deeplink' | 'code' | null>(null);

  const elapsedSeconds = useElapsedSeconds(busyAction !== null);
  const elapsedText = formatElapsedSeconds(elapsedSeconds);

  const refreshGithubStatus = useCallback(async () => {
    if (!desktop) {
      setCheckingGithub(false);
      return;
    }
    setCheckingGithub(true);
    try {
      const status = await studioApi.githubStatus();
      setGithubStatus(status);
      if (status.oauthClientId) {
        setClientIdInput((prev) => prev || status.oauthClientId || '');
      }
      if (status.authSource === 'oauth') {
        setShowOAuthLogin(false);
      }
    } catch {
      setGithubStatus({
        ghAvailable: false,
        gitAvailable: false,
        authenticated: false,
        login: null,
        authSource: 'none',
        oauthClientId: null,
        detail: null
      });
    } finally {
      setCheckingGithub(false);
    }
  }, [desktop]);

  useEffect(() => {
    void refreshGithubStatus();
  }, [refreshGithubStatus]);

  useEffect(() => {
    setSteamAppId(project.detectedAppId ?? '');
  }, [project.projectDir, project.detectedAppId]);

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    void studioApi
      .loadProjectRecipe({ projectDir: project.projectDir })
      .then((loaded) => {
        if (active) setRecipePreview(loaded);
      })
      .catch(() => {
        if (active) setRecipePreview(null);
      });
    return () => {
      active = false;
    };
  }, [desktop, project.projectDir, project.version]);

  useEffect(() => {
    if (!desktop || !deviceSession) return;
    let cancelled = false;
    const delayMs = Math.max(1, pollIntervalSec) * 1000;
    const timer = window.setTimeout(async () => {
      try {
        const result = await studioApi.githubDevicePoll({
          clientId: deviceSession.clientId,
          deviceCode: deviceSession.deviceCode
        });
        if (cancelled) return;
        if (result.status === 'authorized') {
          setDeviceSession(null);
          setShowOAuthLogin(false);
          setError(null);
          await refreshGithubStatus();
          return;
        }
        if (result.status === 'slow_down') {
          setPollIntervalSec(result.interval ?? pollIntervalSec + 5);
          return;
        }
        if (result.status === 'expired') {
          setDeviceSession(null);
          setError({ code: 'oauth_expired', message: drawerCopy.loginExpired });
          return;
        }
        if (result.status === 'denied') {
          setDeviceSession(null);
          setError({ code: 'oauth_denied', message: drawerCopy.loginDenied });
          return;
        }
        // Pending: reschedule via state nudge when interval unchanged.
        setPollIntervalSec((prev) => (result.interval && result.interval > prev ? result.interval : prev));
        if (!cancelled) {
          setDeviceSession((prev) => (prev ? { ...prev } : null));
        }
      } catch (caught) {
        if (!cancelled) {
          setDeviceSession(null);
          setError(normalizeError(caught));
        }
      }
    }, delayMs);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [desktop, deviceSession, pollIntervalSec, refreshGithubStatus, drawerCopy.loginExpired, drawerCopy.loginDenied]);

  useEffect(() => {
    if (!desktop || busyAction === null) return;
    let active = true;
    const registration = listen<StudioProgressEvent>('fusion-studio:progress', (event) => {
      if (!active) return;
      if (event.payload.operation !== 'publish_project' && event.payload.operation !== 'deploy_github_pages') {
        return;
      }
      setProgressEvent(event.payload);
    });
    return () => {
      active = false;
      void registration.then((unlisten) => unlisten());
    };
  }, [desktop, busyAction]);

  const ghReady = Boolean(githubStatus?.authenticated && githubStatus.login);
  const cleanRepo = repoName.trim();
  const effectivePublicUrl = ghReady && githubStatus?.login && cleanRepo
    ? `https://${githubStatus.login.toLowerCase()}.github.io/${cleanRepo}/`
    : manualPublicUrl.trim();

  async function pickSigningKey() {
    if (!desktop || busyLock.current) return;
    const selected = await open({
      directory: false,
      multiple: false,
      filters: [{ name: 'Ed25519 Private Key PEM', extensions: ['pem'] }]
    });
    if (typeof selected === 'string') setSigningKeyPath(selected);
  }

  async function handleStartDeviceLogin() {
    if (!desktop || busyLock.current || startingLogin) return;
    setError(null);
    setStartingLogin(true);
    try {
      const report = await studioApi.githubDeviceStart({
        clientId: clientIdInput.trim() || githubStatus?.oauthClientId || null,
        openBrowser: true
      });
      setPollIntervalSec(Math.max(1, report.interval));
      setDeviceSession(report);
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      setStartingLogin(false);
    }
  }

  async function handleLogoutGithub() {
    if (!desktop || busyLock.current) return;
    setError(null);
    setDeviceSession(null);
    try {
      await studioApi.githubLogout();
      await refreshGithubStatus();
    } catch (caught) {
      setError(normalizeError(caught));
    }
  }

  async function handleFindSteamAppId() {
    if (!desktop || searchingSteam || busyAction !== null) return;
    const rawQuery = (project.title || project.packageId).replace(/[:_-]/g, ' ').trim();
    if (!rawQuery) return;
    setSearchingSteam(true);
    setSteamHits([]);
    setSteamSearchEmpty(false);
    setError(null);
    try {
      const hits = await api.fusionSteamSearch(rawQuery, locale);
      if (hits.length === 0) {
        setSteamSearchEmpty(true);
      } else if (hits.length === 1) {
        setSteamAppId(hits[0].appId);
      } else {
        setSteamHits(hits);
      }
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      setSearchingSteam(false);
    }
  }

  async function handleBuildSiteOnly() {
    if (!desktop || busyLock.current) return;
    busyLock.current = true;
    setBusyAction('build');
    setProgressEvent(null);
    setError(null);
    setDeployResult(null);
    try {
      const trimmedAppId = steamAppId.trim();
      const report = await studioApi.publishProject({
        projectDir: project.projectDir,
        publicUrl: effectivePublicUrl,
        signingKeyPath: signingKeyPath.trim() || project.defaultKeyPath,
        store: trimmedAppId ? 'steam' : 'manual',
        appId: trimmedAppId || null,
        runCleanTest
      });
      setPublishResult(report);
      await onPublished?.();
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      busyLock.current = false;
      setBusyAction(null);
    }
  }

  async function handleDeployGithubPages() {
    if (!desktop || !ghReady || !githubStatus?.login || !cleanRepo || busyLock.current) return;
    busyLock.current = true;
    setBusyAction('deploy');
    setProgressEvent(null);
    setError(null);
    try {
      const trimmedAppId = steamAppId.trim();
      const siteReport = await studioApi.publishProject({
        projectDir: project.projectDir,
        publicUrl: effectivePublicUrl,
        signingKeyPath: signingKeyPath.trim() || project.defaultKeyPath,
        store: trimmedAppId ? 'steam' : 'manual',
        appId: trimmedAppId || null,
        runCleanTest
      });
      setPublishResult(siteReport);

      const deployReport = await studioApi.deployGithubPages({
        siteDir: siteReport.siteDir,
        owner: githubStatus.login,
        repo: cleanRepo,
        description: `${project.title} — Fusion Source v1.0`,
        createRepo: true
      });
      setDeployResult(deployReport);
      await onPublished?.();
    } catch (caught) {
      setError(normalizeError(caught));
    } finally {
      busyLock.current = false;
      setBusyAction(null);
    }
  }

  async function handleOpenSiteFolder(pathToOpen: string) {
    try {
      await studioApi.openFolder({ path: pathToOpen });
    } catch (caught) {
      setError(normalizeError(caught));
    }
  }

  async function copyValue(field: 'page' | 'url' | 'deeplink' | 'code', value: string) {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedField(field);
      setTimeout(() => setCopiedField(null), 1800);
    } catch {
      setCopiedField(null);
    }
  }

  const liveHeadline = (() => {
    if (!busyAction) return '';
    if (progressEvent) {
      return `${studio.progress.stepOf(progressEvent.stepIndex, progressEvent.totalSteps)} · ${studio.progress[progressEvent.stage]}`;
    }
    return busyAction === 'deploy' ? drawerCopy.deployingStage : drawerCopy.buildingStage;
  })();

  const progressPercent = busyAction
    ? publishDrawerProgressPercent(busyAction, progressEvent)
    : 0;

  const displayedSourceUrl = deployResult?.sourceIndexUrl ?? publishResult?.publishReport.publicIndexUrl ?? '';
  const displayedPagesUrl = deployResult?.pagesUrl
    ?? (displayedSourceUrl.endsWith('/source-index.json')
      ? displayedSourceUrl.slice(0, -'source-index.json'.length)
      : '');
  const displayedDeepLink = deployResult?.deepLinkUrl ?? publishResult?.publishReport.deepLinkUrl ?? '';
  const displayedSiteDir = publishResult?.siteDir ?? (project.hasSite ? project.siteDir : null);
  const needsClientIdInput = !githubStatus?.oauthClientId;

  return (
    <div
      data-testid="studio-publish-drawer"
      className="mt-3 grid w-full gap-3 rounded-md border border-fusion-line bg-fusion-surface p-3.5 text-xs text-[var(--rh-muted)]"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-fusion-line pb-2">
        <div className="flex items-center gap-2">
          <Globe className="h-4 w-4 text-[var(--rh-accent)]" />
          <span className="text-sm font-semibold text-[var(--rh-text)]">{drawerCopy.title}</span>
        </div>
        <button
          type="button"
          className={chipClass}
          disabled={busyAction !== null}
          onClick={onClose}
        >
          <X className="h-3.5 w-3.5" />
          <span>{studio.wizard.closePublishAction}</span>
        </button>
      </div>

      {recipePreview && (() => {
        const impact = summarizeReleaseImpact(recipePreview.layers);
        return (
          <p
            data-testid="studio-publish-release-preview"
            className="rounded border border-fusion-line bg-fusion-raised/40 px-2.5 py-1.5 font-mono text-[11px] text-[var(--rh-text)]"
          >
            {drawerCopy.releaseSummary(
              recipePreview.version,
              impact.externalCount,
              formatCompactBytes(impact.externalBytes),
              impact.hostedCount,
              impact.criticalCount
            )}
          </p>
        );
      })()}

      <div className="grid gap-2 rounded-md border border-fusion-line bg-fusion-raised/40 p-2.5 text-xs">
        <div className="flex flex-wrap items-center justify-between gap-2">
          {checkingGithub ? (
            <span className="inline-flex items-center gap-1.5 text-[var(--rh-muted)]">
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
              <span>{drawerCopy.checkingGithub}</span>
            </span>
          ) : ghReady && githubStatus?.login ? (
            <span className="inline-flex items-center gap-1.5 text-[var(--rh-accent)]">
              <ShieldCheck className="h-3.5 w-3.5 shrink-0" />
              <span>
                {githubStatus.authSource === 'oauth'
                  ? drawerCopy.githubOAuthReady(githubStatus.login)
                  : drawerCopy.githubGhReady(githubStatus.login)}
              </span>
            </span>
          ) : (
            <span className="text-[var(--rh-muted)]">{drawerCopy.githubNotSignedIn}</span>
          )}

          {!checkingGithub && (
            <div className="flex flex-wrap items-center gap-2">
              {githubStatus?.authSource === 'oauth' && (
                <button
                  type="button"
                  data-testid="studio-github-logout"
                  disabled={busyAction !== null}
                  className={chipClass}
                  onClick={() => void handleLogoutGithub()}
                >
                  <LogOut className="h-3.5 w-3.5" />
                  <span>{drawerCopy.signOutGithub}</span>
                </button>
              )}
              {githubStatus?.authSource === 'gh_cli' && !showOAuthLogin && (
                <button
                  type="button"
                  disabled={busyAction !== null}
                  className={chipClass}
                  onClick={() => setShowOAuthLogin(true)}
                >
                  <LogIn className="h-3.5 w-3.5" />
                  <span>{drawerCopy.useFusionOAuth}</span>
                </button>
              )}
            </div>
          )}
        </div>

        {!checkingGithub && (githubStatus?.authSource === 'none' || showOAuthLogin) && (
          <div className="grid gap-2 border-t border-fusion-line pt-2">
            {needsClientIdInput && !deviceSession && (
              <label className="grid gap-1">
                <span className="text-[var(--rh-text)]">{drawerCopy.clientIdLabel}</span>
                <input
                  data-testid="studio-github-client-id"
                  value={clientIdInput}
                  onChange={(event) => setClientIdInput(event.target.value)}
                  placeholder={drawerCopy.clientIdPlaceholder}
                  disabled={startingLogin}
                  className={`${inputClass} font-mono text-xs`}
                />
                <span className="text-[11px] text-[var(--rh-muted)]">{drawerCopy.clientIdHint}</span>
              </label>
            )}

            {!deviceSession ? (
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  data-testid="studio-github-login"
                  disabled={startingLogin || busyAction !== null || (needsClientIdInput && !clientIdInput.trim())}
                  className={primaryButtonClass}
                  onClick={() => void handleStartDeviceLogin()}
                >
                  {startingLogin ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <LogIn className="h-3.5 w-3.5" />}
                  <span>{startingLogin ? drawerCopy.startingLogin : drawerCopy.signInGithub}</span>
                </button>
              </div>
            ) : (
              <div className="grid gap-2 rounded-md border border-[var(--rh-accent)]/50 bg-fusion-raised p-2.5">
                <p className="text-[var(--rh-text)]">{drawerCopy.deviceCodePrompt}</p>
                <div className="flex flex-wrap items-center gap-2">
                  <code
                    data-testid="studio-github-user-code"
                    className="select-all rounded border border-fusion-line bg-fusion-surface px-3 py-1 font-mono text-base font-bold tracking-[0.18em] text-[var(--rh-accent)]"
                  >
                    {deviceSession.userCode}
                  </code>
                  <button
                    type="button"
                    className={chipClass}
                    onClick={() => void copyValue('code', deviceSession.userCode)}
                  >
                    {copiedField === 'code' ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                    <span>{copiedField === 'code' ? studio.copied : drawerCopy.copyCode}</span>
                  </button>
                  <a
                    href={deviceSession.verificationUri}
                    target="_blank"
                    rel="noreferrer"
                    className={chipClass}
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    <span>{drawerCopy.openGithubDevice}</span>
                  </a>
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
                  <span className="inline-flex items-center gap-1.5 text-[var(--rh-muted)]">
                    <Loader2 className="h-3.5 w-3.5 animate-spin text-[var(--rh-accent)]" />
                    <span>{drawerCopy.waitingApproval}</span>
                  </span>
                  <button
                    type="button"
                    className={chipClass}
                    onClick={() => setDeviceSession(null)}
                  >
                    {drawerCopy.cancelLogin}
                  </button>
                </div>
              </div>
            )}
          </div>
        )}
      </div>

      <div className="grid gap-3 md:grid-cols-2">
        <label className="grid gap-1">
          <span className="text-[var(--rh-text)]">{drawerCopy.repoLabel}</span>
          <input
            data-testid="studio-publish-repo"
            value={repoName}
            onChange={(event) => setRepoName(event.target.value)}
            placeholder={drawerCopy.repoPlaceholder}
            disabled={busyAction !== null}
            className={inputClass}
          />
        </label>

        {ghReady ? (
          <div className="grid gap-1">
            <span>{drawerCopy.pagesPreviewLabel}</span>
            <p className="flex h-9 items-center truncate rounded-md border border-fusion-line bg-fusion-raised/60 px-3 font-mono text-[11px] text-[var(--rh-text)]">
              {effectivePublicUrl || '—'}
            </p>
          </div>
        ) : (
          <label className="grid gap-1">
            <span className="text-[var(--rh-text)]">{drawerCopy.publicUrlFallbackLabel}</span>
            <input
              value={manualPublicUrl}
              onChange={(event) => setManualPublicUrl(event.target.value)}
              placeholder="https://username.github.io/fusion-gta4-source/"
              disabled={busyAction !== null}
              className={inputClass}
            />
          </label>
        )}

        {project.hasLocalLocator && (
          <div className="grid gap-1 md:col-span-2">
            <label htmlFor={`publish-appid-${project.packageId}`} className="text-[var(--rh-text)]">
              {drawerCopy.steamAppIdLabel}
            </label>
            <div className="flex flex-wrap gap-2">
              <input
                id={`publish-appid-${project.packageId}`}
                data-testid="studio-publish-appid"
                value={steamAppId}
                onChange={(event) => {
                  setSteamAppId(event.target.value);
                  setSteamSearchEmpty(false);
                }}
                placeholder="12210"
                disabled={busyAction !== null}
                className={`${inputClass} flex-1 font-mono`}
              />
              {desktop && (
                <button
                  type="button"
                  data-testid="studio-publish-find-steam"
                  disabled={busyAction !== null || searchingSteam}
                  className={chipClass}
                  onClick={() => void handleFindSteamAppId()}
                >
                  {searchingSteam ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Search className="h-3.5 w-3.5" />}
                  <span>{searchingSteam ? drawerCopy.searchingSteam : drawerCopy.findOnSteamAction}</span>
                </button>
              )}
            </div>
            {steamHits.length > 0 && (
              <div className="flex flex-wrap gap-1.5 pt-0.5">
                {steamHits.slice(0, 5).map((hit) => (
                  <button
                    key={hit.appId}
                    type="button"
                    disabled={busyAction !== null}
                    className={chipClass}
                    onClick={() => {
                      setSteamAppId(hit.appId);
                      setSteamHits([]);
                    }}
                  >
                    <span className="font-mono text-[10px] text-[var(--rh-accent)]">#{hit.appId}</span>
                    <span>{hit.name}</span>
                  </button>
                ))}
              </div>
            )}
            {steamSearchEmpty && (
              <span className="text-[11px] text-[var(--rh-warning)]">{drawerCopy.noSteamMatches}</span>
            )}
            <span className="text-[11px] text-[var(--rh-muted)]">{drawerCopy.steamAppIdHint}</span>
          </div>
        )}

        <div className="grid gap-1 md:col-span-2">
          <label htmlFor={`publish-key-${project.packageId}`} className="flex flex-wrap items-center gap-2 text-[var(--rh-text)]">
            <KeyRound className="h-3.5 w-3.5 text-[var(--rh-accent)]" />
            <span>{drawerCopy.signingKeyLabel}</span>
            <span className="text-[11px] text-[var(--rh-muted)]">
              ({project.keyExists ? drawerCopy.keyFoundNote : drawerCopy.keyCreateNote})
            </span>
          </label>
          <div className="flex gap-2">
            <input
              id={`publish-key-${project.packageId}`}
              value={signingKeyPath}
              onChange={(event) => setSigningKeyPath(event.target.value)}
              disabled={busyAction !== null}
              className={`${inputClass} flex-1 font-mono text-xs`}
            />
            {desktop && (
              <button type="button" disabled={busyAction !== null} className={chipClass} onClick={() => void pickSigningKey()}>
                {studio.browse}
              </button>
            )}
          </div>
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
        <label className="inline-flex items-center gap-2 text-[var(--rh-text)]">
          <input
            type="checkbox"
            checked={runCleanTest}
            disabled={busyAction !== null}
            onChange={(event) => setRunCleanTest(event.target.checked)}
            className="accent-fusion-accent"
          />
          <span>{studio.wizard.runCleanTestLabel}</span>
        </label>
        <span className="text-[var(--rh-accent)]">{drawerCopy.pemSafetyBadge}</span>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        {ghReady && (
          <button
            type="button"
            data-testid="studio-publish-deploy-github"
            disabled={busyAction !== null || !cleanRepo}
            className={primaryButtonClass}
            onClick={() => void handleDeployGithubPages()}
          >
            {busyAction === 'deploy' ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <UploadCloud className="h-3.5 w-3.5" />}
            <span>{drawerCopy.deployGithubAction}</span>
          </button>
        )}
        <button
          type="button"
          data-testid="studio-publish-build-site"
          disabled={busyAction !== null || !effectivePublicUrl}
          className={ghReady ? chipClass : primaryButtonClass}
          onClick={() => void handleBuildSiteOnly()}
        >
          {busyAction === 'build' ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Globe className="h-3.5 w-3.5" />}
          <span>{drawerCopy.buildSiteOnlyAction}</span>
        </button>
        {desktop && displayedSiteDir && (
          <button
            type="button"
            disabled={busyAction !== null}
            className={chipClass}
            onClick={() => void handleOpenSiteFolder(displayedSiteDir)}
          >
            <ExternalLink className="h-3.5 w-3.5" />
            <span>{studio.wizard.openSiteFolderAction}</span>
          </button>
        )}
      </div>

      {busyAction !== null && (
        <div
          role="status"
          aria-live="polite"
          className="grid gap-2 rounded-md border border-[var(--rh-accent)]/50 bg-fusion-raised p-3 text-xs text-[var(--rh-text)]"
        >
          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex min-w-0 items-center gap-2 font-medium">
              <Loader2 className="h-4 w-4 shrink-0 animate-spin text-[var(--rh-accent)]" />
              <span className="truncate">{liveHeadline}</span>
            </span>
            <span className="shrink-0 font-mono text-[var(--rh-muted)]">
              {progressPercent}% · {studio.progress.elapsed(elapsedText)}
            </span>
          </div>
          <StudioProgressBar label={liveHeadline} value={progressPercent} />
        </div>
      )}

      {error && (
        <div
          data-testid="studio-publish-error"
          role="alert"
          className="select-text border-l-2 border-[var(--rh-danger)] pl-3 text-xs text-[var(--rh-danger)]"
        >
          <span className="font-mono font-semibold">{error.code}</span> · {error.message}
        </div>
      )}

      {(deployResult || publishResult) && (
        <div
          data-testid="studio-publish-result"
          className="grid gap-2 rounded-md border border-[var(--rh-accent)]/60 bg-fusion-raised p-3 text-xs text-[var(--rh-muted)]"
        >
          <p className="font-semibold text-[var(--rh-accent)]">
            {deployResult ? drawerCopy.deployedTitle : drawerCopy.builtSiteTitle}
          </p>
          {deployResult && (
            <>
              <p className="select-text break-all font-mono text-[11px] text-[var(--rh-text)]">
                {drawerCopy.repoLinkLabel}: {deployResult.repoUrl}
              </p>
              <p className="select-text break-all font-mono text-[11px] text-[var(--rh-text)]">
                {drawerCopy.pagesLinkLabel}: {deployResult.pagesUrl}
              </p>
              <p className="text-[11px] text-[var(--rh-muted)]">{drawerCopy.pagesPropagationNote}</p>
            </>
          )}
          {displayedSourceUrl && (
            <p className="select-text break-all font-mono text-[11px]">{displayedSourceUrl}</p>
          )}
          {displayedDeepLink && (
            <p className="select-text break-all font-mono text-[11px]">{displayedDeepLink}</p>
          )}
          <div className="flex flex-wrap gap-2">
            {displayedPagesUrl && (
              <button
                type="button"
                data-testid="studio-copy-install-page"
                className={primaryButtonClass}
                onClick={() => void copyValue('page', displayedPagesUrl)}
              >
                {copiedField === 'page' ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                <span>{copiedField === 'page' ? studio.copied : studio.wizard.copyInstallPage}</span>
              </button>
            )}
            {displayedPagesUrl && (
              <a
                href={displayedPagesUrl}
                target="_blank"
                rel="noreferrer"
                className={chipClass}
              >
                <ExternalLink className="h-3.5 w-3.5" />
                <span>{studio.wizard.openInstallPage}</span>
              </a>
            )}
            {displayedSourceUrl && (
              <button type="button" className={chipClass} onClick={() => void copyValue('url', displayedSourceUrl)}>
                {copiedField === 'url' ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                <span>{copiedField === 'url' ? studio.copied : studio.wizard.copySourceUrl}</span>
              </button>
            )}
            {displayedDeepLink && (
              <button type="button" className={chipClass} onClick={() => void copyValue('deeplink', displayedDeepLink)}>
                {copiedField === 'deeplink' ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                <span>{copiedField === 'deeplink' ? studio.copied : studio.wizard.copyDeepLink}</span>
              </button>
            )}
          </div>
          <p className="text-[11px] text-[var(--rh-muted)]">{studio.wizard.shareLinksHint}</p>
          {!deployResult && (
            <div className="mt-1 grid gap-1 text-[11px]">
              <p className="font-semibold text-[var(--rh-text)]">{studio.wizard.publishStepsTitle}</p>
              {studio.wizard.publishSteps.map((stepLine, index) => (
                <p key={index}>{stepLine}</p>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
