'use client';

import { listen } from '@tauri-apps/api/event';
import { open, save } from '@tauri-apps/plugin-dialog';
import { Check, Copy, Loader2 } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useI18n } from '@/components/I18nProvider';
import { ScreenHeader } from '@/components/dashboard/shared';
import { StudioWizard } from '@/components/studio/StudioWizard';
import { StudioProgressBar } from '@/components/studio/StudioProgressBar';
import { isTauriRuntime } from '@/lib/runtime';
import { studioApi } from '@/lib/studioApi';
import { studioStepProgressPercent } from '@/lib/studioProgress';
import { formatElapsedSeconds, useElapsedSeconds } from '@/lib/useElapsedSeconds';
import {
  buildInitCliCommand,
  buildInspectCliCommand,
  buildKeygenCliCommand,
  buildPackCliCommand,
  buildPublishCliCommand,
  buildTestCliCommand,
  parseKeyValueLines
} from '@/lib/studioCliCommand';
import type {
  StudioArchiveFormat,
  StudioCriticalFileRole,
  StudioInitReport,
  StudioInspectReport,
  StudioKeygenReport,
  StudioPackReport,
  StudioProgressEvent,
  StudioPublishReport,
  StudioTemplate,
  StudioTestReport
} from '@/types/fusionStudio';

type StudioMode = 'wizard' | 'advanced';
type AdvancedStep = 'init' | 'keygen' | 'inspect' | 'pack-test' | 'publish';
const ADVANCED_STEPS: readonly AdvancedStep[] = ['init', 'keygen', 'inspect', 'pack-test', 'publish'];

const inputClass = 'rh-focusable h-9 w-full min-w-0 rounded-md border border-fusion-line bg-fusion-raised px-3 text-sm text-[var(--rh-text)]';
const textareaClass = 'rh-focusable min-h-[68px] w-full min-w-0 rounded-md border border-fusion-line bg-fusion-raised px-3 py-2 font-mono text-xs text-[var(--rh-text)]';
const chipClass = 'rh-filter-chip rh-focusable disabled:opacity-40';
const primaryButtonClass = 'rh-filter-chip rh-focusable border-[var(--rh-accent)] text-[var(--rh-text)] disabled:opacity-40';

interface StudioErrorState {
  code: string;
  message: string;
}

function normalizeError(error: unknown): StudioErrorState {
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

function joinChildPath(base: string, child: string): string {
  const trimmed = base.trim().replace(/[\\/]+$/, '');
  if (!trimmed) return child;
  const sep = trimmed.includes('\\') && !trimmed.includes('/') ? '\\' : '/';
  return `${trimmed}${sep}${child}`;
}

export function StudioScreen({
  onRegisterBuiltSource,
  onConnectBuiltSource,
  onFocus
}: {
  onRegisterBuiltSource?: (distDir: string, sourceId: string) => Promise<void>;
  onConnectBuiltSource?: (distDir: string, sourceId: string, packageId: string) => Promise<void>;
  onFocus: (id: string) => void;
}) {
  const { t } = useI18n();
  const text = t.studio;
  const desktop = isTauriRuntime();
  const busyLock = useRef(false);

  const [mode, setMode] = useState<StudioMode>('wizard');
  const [step, setStep] = useState<AdvancedStep>('init');
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [progressEvent, setProgressEvent] = useState<StudioProgressEvent | null>(null);
  const [copiedCli, setCopiedCli] = useState(false);
  const [error, setError] = useState<StudioErrorState | null>(null);
  const elapsedSeconds = useElapsedSeconds(mode === 'advanced' && busyAction !== null);
  const elapsedText = formatElapsedSeconds(elapsedSeconds);

  useEffect(() => {
    if (!desktop || mode !== 'advanced') return;
    let active = true;
    const registration = listen<StudioProgressEvent>('fusion-studio:progress', (event) => {
      if (!active) return;
      setProgressEvent(event.payload);
    });
    return () => {
      active = false;
      void registration.then((unlisten) => unlisten());
    };
  }, [desktop, mode]);

  // Step 1: Init
  const [initDir, setInitDir] = useState('./my-source');
  const [initId, setInitId] = useState('my-package');
  const [initTitle, setInitTitle] = useState('My Package');
  const [initTemplate, setInitTemplate] = useState<StudioTemplate>('portable-tool');
  const [initForce, setInitForce] = useState(false);
  const [initReport, setInitReport] = useState<StudioInitReport | null>(null);

  // Step 2: Keygen
  const [keygenOut, setKeygenOut] = useState('../keys/my-package.pem');
  const [keygenReport, setKeygenReport] = useState<StudioKeygenReport | null>(null);

  // Step 3: Inspect
  const [inspectFile, setInspectFile] = useState('./payload/tool.exe');
  const [inspectArchive, setInspectArchive] = useState<'auto' | StudioArchiveFormat>('auto');
  const [inspectRawPath, setInspectRawPath] = useState('');
  const [inspectCriticalPath, setInspectCriticalPath] = useState('');
  const [inspectCriticalRole, setInspectCriticalRole] = useState<StudioCriticalFileRole>('main_executable');
  const [inspectAutoMain, setInspectAutoMain] = useState(false);
  const [inspectReport, setInspectReport] = useState<StudioInspectReport | null>(null);

  // Step 4: Pack & Test
  const [packRecipe, setPackRecipe] = useState('./my-source/fusion.recipe.json');
  const [packOut, setPackOut] = useState('./my-source/dist');
  const [packSigningKey, setPackSigningKey] = useState('../keys/my-package.pem');
  const [packFetchExternal, setPackFetchExternal] = useState(false);
  const [packExternalCache, setPackExternalCache] = useState('');
  const [packReport, setPackReport] = useState<StudioPackReport | null>(null);

  const [testSourceDir, setTestSourceDir] = useState('./my-source/dist');
  const [testPackageId, setTestPackageId] = useState('');
  const [testBuildProfile, setTestBuildProfile] = useState('');
  const [testControlsProfile, setTestControlsProfile] = useState('');
  const [testLocalBasesRaw, setTestLocalBasesRaw] = useState('');
  const [testUserFilesRaw, setTestUserFilesRaw] = useState('');
  const [testRawPathsRaw, setTestRawPathsRaw] = useState('');
  const [testAllowNetwork, setTestAllowNetwork] = useState(false);
  const [testApproveEnvRaw, setTestApproveEnvRaw] = useState('');
  const [testReport, setTestReport] = useState<StudioTestReport | null>(null);

  // Step 5: Publish
  const [publishSourceDir, setPublishSourceDir] = useState('./my-source/dist');
  const [publishOut, setPublishOut] = useState('./my-source/site');
  const [publishUrl, setPublishUrl] = useState('https://owner.github.io/my-package/');
  const [publishTitle, setPublishTitle] = useState('');
  const [publishReport, setPublishReport] = useState<StudioPublishReport | null>(null);

  const initRequest = useMemo(() => ({
    dir: initDir,
    id: initId,
    title: initTitle.trim() ? initTitle : null,
    template: initTemplate,
    force: initForce
  }), [initDir, initId, initTitle, initTemplate, initForce]);

  const keygenRequest = useMemo(() => ({ out: keygenOut }), [keygenOut]);

  const inspectRequest = useMemo(() => ({
    file: inspectFile,
    archive: inspectArchive === 'auto' ? null : inspectArchive,
    rawPath: inspectArchive === 'raw' ? inspectRawPath.trim() || null : null,
    criticalFiles: inspectCriticalPath.trim()
      ? [{ path: inspectCriticalPath.trim(), role: inspectCriticalRole }]
      : [],
    autoMainExecutable: inspectAutoMain
  }), [inspectFile, inspectArchive, inspectRawPath, inspectCriticalPath, inspectCriticalRole, inspectAutoMain]);

  const packRequest = useMemo(() => ({
    recipe: packRecipe,
    out: packOut,
    signingKey: packSigningKey.trim() ? packSigningKey : null,
    fetchExternal: packFetchExternal,
    externalCache: packExternalCache.trim() ? packExternalCache : null
  }), [packRecipe, packOut, packSigningKey, packFetchExternal, packExternalCache]);

  const testRequest = useMemo(() => ({
    sourceDir: testSourceDir,
    packageId: testPackageId.trim() ? testPackageId : null,
    buildProfile: testBuildProfile.trim() ? testBuildProfile : null,
    controlsProfile: testControlsProfile.trim() ? testControlsProfile : null,
    externalCache: packExternalCache.trim() ? packExternalCache : null,
    allowNetwork: testAllowNetwork,
    approveEnv: testApproveEnvRaw.split(',').map((item) => item.trim()).filter(Boolean),
    localBases: parseKeyValueLines(testLocalBasesRaw),
    userFiles: parseKeyValueLines(testUserFilesRaw),
    rawPaths: parseKeyValueLines(testRawPathsRaw)
  }), [
    testSourceDir,
    testPackageId,
    testBuildProfile,
    testControlsProfile,
    packExternalCache,
    testAllowNetwork,
    testApproveEnvRaw,
    testLocalBasesRaw,
    testUserFilesRaw,
    testRawPathsRaw
  ]);

  const publishRequest = useMemo(() => ({
    sourceDir: publishSourceDir,
    out: publishOut,
    publicUrl: publishUrl,
    title: publishTitle.trim() ? publishTitle : null
  }), [publishSourceDir, publishOut, publishUrl, publishTitle]);

  const activeCliPreview = useMemo(() => {
    if (mode !== 'advanced') return '';
    switch (step) {
      case 'init':
        return buildInitCliCommand(initRequest);
      case 'keygen':
        return buildKeygenCliCommand(keygenRequest);
      case 'inspect':
        return buildInspectCliCommand(inspectRequest);
      case 'pack-test':
        return `${buildPackCliCommand(packRequest)}\n${buildTestCliCommand(testRequest)}`;
      case 'publish':
        return buildPublishCliCommand(publishRequest);
    }
  }, [mode, step, initRequest, keygenRequest, inspectRequest, packRequest, testRequest, publishRequest]);

  async function pickDirectory(apply: (value: string) => void) {
    if (!desktop || busyLock.current) return;
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected === 'string') apply(selected);
  }

  async function pickFile(apply: (value: string) => void) {
    if (!desktop || busyLock.current) return;
    const selected = await open({ directory: false, multiple: false });
    if (typeof selected === 'string') apply(selected);
  }

  async function pickSavePem(apply: (value: string) => void) {
    if (!desktop || busyLock.current) return;
    await runAction('pick-key', async () => {
      const selected = await save({ defaultPath: keygenOut, filters: [{ name: 'Ed25519 Private Key PEM', extensions: ['pem'] }] });
      if (typeof selected === 'string') apply(selected);
    });
  }

  async function runAction(label: string, work: () => Promise<void>) {
    if (busyLock.current) return;
    busyLock.current = true;
    setBusyAction(label);
    setProgressEvent(null);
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

  async function copyCliCommand() {
    try {
      await navigator.clipboard.writeText(activeCliPreview);
      setCopiedCli(true);
      setTimeout(() => setCopiedCli(false), 1800);
    } catch {
      setCopiedCli(false);
    }
  }

  return (
    <section
      className="rh-screen rh-panel rh-screen-scroll"
      data-testid="studio-screen"
      onFocusCapture={(event) => {
        const id = (event.target as HTMLElement).dataset.focusId;
        if (id) onFocus(id);
      }}
    >
      <ScreenHeader eyebrow={text.eyebrow} title={text.title} description={text.description} />

      {!desktop && (
        <div
          data-testid="studio-desktop-notice"
          data-state="unavailable"
          role="status"
          className="mb-4 border-l-2 border-[var(--rh-warning)] pl-3 text-sm text-[var(--rh-muted)]"
        >
          {text.desktopNotice}
        </div>
      )}

      <nav aria-label={text.title} className="mb-4 flex shrink-0 flex-wrap gap-2">
        <button
          type="button"
          data-testid="studio-mode-wizard"
          data-focus-id="studio:mode-wizard"
          data-focus-zone="studio-modes"
          aria-pressed={mode === 'wizard'}
          onClick={() => {
            setMode('wizard');
            setError(null);
          }}
          className={`rh-filter-chip rh-focusable ${mode === 'wizard' ? 'rh-filter-chip-active' : ''}`}
        >
          {text.modes.wizard}
        </button>
        <button
          type="button"
          data-testid="studio-mode-advanced"
          data-focus-id="studio:mode-advanced"
          data-focus-zone="studio-modes"
          aria-pressed={mode === 'advanced'}
          onClick={() => {
            setMode('advanced');
            setError(null);
          }}
          className={`rh-filter-chip rh-focusable ${mode === 'advanced' ? 'rh-filter-chip-active' : ''}`}
        >
          {text.modes.advanced}
        </button>
      </nav>

      {mode === 'wizard' && (
        <StudioWizard
          desktop={desktop}
          onRegisterBuiltSource={onRegisterBuiltSource}
          onConnectBuiltSource={onConnectBuiltSource}
        />
      )}

      {mode === 'advanced' && (
        <nav aria-label={text.modes.advanced} className="mb-5 flex shrink-0 flex-wrap gap-2">
          {ADVANCED_STEPS.map((item, index) => (
            <button
              key={item}
              type="button"
              data-testid={`studio-step-${item}`}
              data-focus-id={`studio:step-${item}`}
              data-focus-zone="studio-steps"
              aria-current={step === item ? 'step' : undefined}
              onClick={() => {
                setStep(item);
                setError(null);
              }}
              className={`rh-filter-chip rh-focusable ${step === item ? 'rh-filter-chip-active' : ''}`}
            >
              <span aria-hidden="true">{index + 1}</span>
              <span>{text.steps[item]}</span>
            </button>
          ))}
        </nav>
      )}

      {mode === 'advanced' && step === 'init' && (
        <form
          className="grid gap-4 border-t border-fusion-line py-4"
          data-testid="studio-panel-init"
          onSubmit={(event) => {
            event.preventDefault();
            void runAction('init', async () => {
              const report = await studioApi.init(initRequest);
              setInitReport(report);
              const distPath = joinChildPath(report.dir, 'dist');
              const sitePath = joinChildPath(report.dir, 'site');
              setPackRecipe(report.recipePath);
              setPackOut(distPath);
              setTestSourceDir(distPath);
              setPublishSourceDir(distPath);
              setPublishOut(sitePath);
            });
          }}
        >
          <div className="grid gap-3 md:grid-cols-2">
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.init.dir}</span>
              <div className="flex gap-2">
                <input
                  data-testid="studio-init-dir"
                  data-focus-id="studio:init-dir"
                  value={initDir}
                  onChange={(event) => setInitDir(event.target.value)}
                  className={inputClass}
                />
                {desktop && (
                  <button type="button" className={chipClass} onClick={() => void pickDirectory(setInitDir)}>
                    {text.browse}
                  </button>
                )}
              </div>
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.init.template}</span>
              <select
                data-testid="studio-init-template"
                data-focus-id="studio:init-template"
                value={initTemplate}
                onChange={(event) => setInitTemplate(event.target.value as StudioTemplate)}
                className={inputClass}
              >
                <option value="portable-tool">{text.templates['portable-tool']}</option>
                <option value="external-github">{text.templates['external-github']}</option>
                <option value="managed-portable">{text.templates['managed-portable']}</option>
                <option value="steam-layer">{text.templates['steam-layer']}</option>
              </select>
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.init.id}</span>
              <input
                data-testid="studio-init-id"
                data-focus-id="studio:init-id"
                value={initId}
                onChange={(event) => setInitId(event.target.value)}
                className={inputClass}
              />
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.init.packageTitle}</span>
              <input
                data-testid="studio-init-title"
                data-focus-id="studio:init-title"
                value={initTitle}
                onChange={(event) => setInitTitle(event.target.value)}
                className={inputClass}
              />
            </label>
          </div>
          <label className="inline-flex items-center gap-2 text-xs text-[var(--rh-muted)]">
            <input
              type="checkbox"
              checked={initForce}
              onChange={(event) => setInitForce(event.target.checked)}
              className="accent-fusion-accent"
            />
            <span>{text.init.force}</span>
          </label>
          <div className="flex flex-wrap gap-2">
            <button type="submit" data-testid="studio-init-submit" data-focus-id="studio:init-submit" disabled={busyAction !== null} className={primaryButtonClass}>
              {busyAction === 'init' && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              <span>{busyAction === 'init' ? text.running : text.init.action}</span>
            </button>
          </div>
          {initReport && (
            <div data-testid="studio-init-result" className="select-text border-t border-fusion-line pt-3 text-xs text-[var(--rh-muted)]">
              <p className="font-semibold text-[var(--rh-accent)]">{text.init.success}</p>
              <p className="mt-1 break-all font-mono">{initReport.recipePath}</p>
              <p className="mt-1 break-all font-mono">{initReport.workflowPath}</p>
            </div>
          )}
        </form>
      )}

      {mode === 'advanced' && step === 'keygen' && (
        <form
          className="grid gap-4 border-t border-fusion-line py-4"
          data-testid="studio-panel-keygen"
          onSubmit={(event) => {
            event.preventDefault();
            void runAction('keygen', async () => {
              const report = await studioApi.keygen(keygenRequest);
              setKeygenReport(report);
              setPackSigningKey(report.privateKeyPath);
            });
          }}
        >
          <div
            data-testid="studio-keygen-guidance"
            className="border-l-2 border-[var(--rh-warning)] pl-3 text-xs text-[var(--rh-muted)]"
          >
            <p className="font-semibold text-[var(--rh-text)]">{text.keygen.guidanceTitle}</p>
            <p className="mt-1">{text.keygen.guidanceBody}</p>
          </div>

          <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
            <span>{text.keygen.out}</span>
            <div className="flex gap-2">
              <input
                data-testid="studio-keygen-out"
                data-focus-id="studio:keygen-out"
                value={keygenOut}
                onChange={(event) => setKeygenOut(event.target.value)}
                className={inputClass}
              />
              {desktop && (
                <button type="button" className={chipClass} onClick={() => void pickSavePem(setKeygenOut)}>
                  {text.browse}
                </button>
              )}
            </div>
          </label>
          <div className="flex flex-wrap gap-2">
            <button type="submit" data-testid="studio-keygen-submit" data-focus-id="studio:keygen-submit" disabled={busyAction !== null} className={primaryButtonClass}>
              {busyAction === 'keygen' && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              <span>{busyAction === 'keygen' ? text.running : text.keygen.action}</span>
            </button>
          </div>
          {keygenReport && (
            <div data-testid="studio-keygen-result" className="select-text border-t border-fusion-line pt-3 text-xs text-[var(--rh-muted)]">
              <p className="font-semibold text-[var(--rh-accent)]">{text.keygen.success}</p>
              <p className="mt-1 break-all font-mono">{keygenReport.privateKeyPath}</p>
              <p className="mt-1 break-all font-mono">{keygenReport.publicKey}</p>
              <p className="mt-1">{keygenReport.backupGuidance.ciSecretName} · {keygenReport.backupGuidance.permissions}</p>
            </div>
          )}
        </form>
      )}

      {mode === 'advanced' && step === 'inspect' && (
        <form
          className="grid gap-4 border-t border-fusion-line py-4"
          data-testid="studio-panel-inspect"
          onSubmit={(event) => {
            event.preventDefault();
            void runAction('inspect', async () => {
              const report = await studioApi.inspect(inspectRequest);
              setInspectReport(report);
            });
          }}
        >
          <div className="grid gap-3 md:grid-cols-2">
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.inspect.file}</span>
              <div className="flex gap-2">
                <input
                  data-testid="studio-inspect-file"
                  data-focus-id="studio:inspect-file"
                  value={inspectFile}
                  onChange={(event) => setInspectFile(event.target.value)}
                  className={inputClass}
                />
                {desktop && (
                  <button type="button" className={chipClass} onClick={() => void pickFile(setInspectFile)}>
                    {text.browse}
                  </button>
                )}
              </div>
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.inspect.archive}</span>
              <select
                data-testid="studio-inspect-archive"
                value={inspectArchive}
                onChange={(event) => setInspectArchive(event.target.value as 'auto' | StudioArchiveFormat)}
                className={inputClass}
              >
                <option value="auto">{text.inspect.auto}</option>
                <option value="raw">raw</option>
                <option value="zip">zip</option>
                <option value="seven_zip">seven_zip</option>
              </select>
            </label>
            {inspectArchive === 'raw' && (
              <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
                <span>{text.inspect.rawPath}</span>
                <input data-testid="studio-inspect-raw-path" value={inspectRawPath} onChange={(event) => setInspectRawPath(event.target.value)} className={inputClass} />
              </label>
            )}
            <div className="grid grid-cols-2 gap-2">
              <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
                <span>{text.inspect.criticalPath}</span>
                <input value={inspectCriticalPath} onChange={(event) => setInspectCriticalPath(event.target.value)} className={inputClass} />
              </label>
              <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
                <span>{text.inspect.criticalRole}</span>
                <select
                  value={inspectCriticalRole}
                  onChange={(event) => setInspectCriticalRole(event.target.value as StudioCriticalFileRole)}
                  className={inputClass}
                >
                  <option value="main_executable">main_executable</option>
                  <option value="injector_dll">injector_dll</option>
                  <option value="core_library">core_library</option>
                  <option value="data">data</option>
                </select>
              </label>
            </div>
          </div>
          <label className="inline-flex items-center gap-2 text-xs text-[var(--rh-muted)]">
            <input type="checkbox" checked={inspectAutoMain} onChange={(event) => setInspectAutoMain(event.target.checked)} className="accent-fusion-accent" />
            <span>{text.inspect.autoMain}</span>
          </label>
          <div className="flex flex-wrap gap-2">
            <button type="submit" data-testid="studio-inspect-submit" data-focus-id="studio:inspect-submit" disabled={busyAction !== null} className={primaryButtonClass}>
              {busyAction === 'inspect' && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              <span>{busyAction === 'inspect' ? text.running : text.inspect.action}</span>
            </button>
          </div>
          {inspectReport && (
            <div data-testid="studio-inspect-result" className="select-text border-t border-fusion-line pt-3 text-xs text-[var(--rh-muted)]">
              <p className="font-semibold text-[var(--rh-accent)]">{inspectReport.archive} · {inspectReport.size_bytes} bytes</p>
              <p className="mt-1 break-all font-mono">CAS: {inspectReport.cas_digest}</p>
              <p className="mt-1 break-all font-mono">Transport ({inspectReport.transport_digest.algorithm}): {inspectReport.transport_digest.value}</p>
            </div>
          )}
        </form>
      )}

      {mode === 'advanced' && step === 'pack-test' && (
        <div className="grid gap-5 border-t border-fusion-line py-4" data-testid="studio-panel-pack-test">
          <div className="grid gap-3 md:grid-cols-2">
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.recipe}</span>
              <div className="flex gap-2">
                <input
                  data-testid="studio-pack-recipe"
                  data-focus-id="studio:pack-recipe"
                  value={packRecipe}
                  onChange={(event) => setPackRecipe(event.target.value)}
                  className={inputClass}
                />
                {desktop && (
                  <button type="button" className={chipClass} onClick={() => void pickFile(setPackRecipe)}>
                    {text.browse}
                  </button>
                )}
              </div>
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.distOut}</span>
              <div className="flex gap-2">
                <input
                  data-testid="studio-pack-out"
                  data-focus-id="studio:pack-out"
                  value={packOut}
                  onChange={(event) => {
                    setPackOut(event.target.value);
                    setTestSourceDir(event.target.value);
                    setPublishSourceDir(event.target.value);
                  }}
                  className={inputClass}
                />
                {desktop && (
                  <button
                    type="button"
                    className={chipClass}
                    onClick={() => void pickDirectory((value) => {
                      setPackOut(value);
                      setTestSourceDir(value);
                      setPublishSourceDir(value);
                    })}
                  >
                    {text.browse}
                  </button>
                )}
              </div>
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.signingKey}</span>
              <div className="flex gap-2">
                <input
                  data-testid="studio-pack-key"
                  value={packSigningKey}
                  onChange={(event) => setPackSigningKey(event.target.value)}
                  className={inputClass}
                />
                {desktop && (
                  <button type="button" className={chipClass} onClick={() => void pickFile(setPackSigningKey)}>
                    {text.browse}
                  </button>
                )}
              </div>
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.externalCache}</span>
              <input value={packExternalCache} onChange={(event) => setPackExternalCache(event.target.value)} className={inputClass} />
            </label>
          </div>

          <div className="flex flex-wrap items-center gap-4 text-xs text-[var(--rh-muted)]">
            <label className="inline-flex items-center gap-2">
              <input type="checkbox" checked={packFetchExternal} onChange={(event) => setPackFetchExternal(event.target.checked)} className="accent-fusion-accent" />
              <span>{text.packTest.fetchExternal}</span>
            </label>
            <label className="inline-flex items-center gap-2">
              <input type="checkbox" checked={testAllowNetwork} onChange={(event) => setTestAllowNetwork(event.target.checked)} className="accent-fusion-accent" />
              <span>{text.packTest.allowNetwork}</span>
            </label>
          </div>

          <div className="grid gap-3 border-t border-fusion-line pt-4 md:grid-cols-3">
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.packageFilter}</span>
              <input value={testPackageId} onChange={(event) => setTestPackageId(event.target.value)} className={inputClass} />
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.buildProfile}</span>
              <input value={testBuildProfile} onChange={(event) => setTestBuildProfile(event.target.value)} className={inputClass} />
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.controlsProfile}</span>
              <input value={testControlsProfile} onChange={(event) => setTestControlsProfile(event.target.value)} className={inputClass} />
            </label>
          </div>

          <div className="grid gap-3 md:grid-cols-3">
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.localBases}</span>
              <textarea
                placeholder="base-game=./test-local-base"
                value={testLocalBasesRaw}
                onChange={(event) => setTestLocalBasesRaw(event.target.value)}
                className={textareaClass}
              />
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.userFiles}</span>
              <textarea
                placeholder="user-owned-rom=./sample.z64"
                value={testUserFilesRaw}
                onChange={(event) => setTestUserFilesRaw(event.target.value)}
                className={textareaClass}
              />
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.packTest.rawPaths}</span>
              <textarea
                placeholder="user-owned-rom=game.z64"
                value={testRawPathsRaw}
                onChange={(event) => setTestRawPathsRaw(event.target.value)}
                className={textareaClass}
              />
            </label>
          </div>

          <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
            <span>{text.packTest.approveEnv}</span>
            <input placeholder="DATA_DIR, SAVE_DIR" value={testApproveEnvRaw} onChange={(event) => setTestApproveEnvRaw(event.target.value)} className={inputClass} />
          </label>

          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              data-testid="studio-pack-submit"
              data-focus-id="studio:pack-submit"
              disabled={busyAction !== null}
              className={primaryButtonClass}
              onClick={() => {
                void runAction('pack', async () => {
                  const report = await studioApi.pack(packRequest);
                  setPackReport(report);
                  setTestSourceDir(packOut);
                  setPublishSourceDir(packOut);
                });
              }}
            >
              {busyAction === 'pack' && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              <span>{busyAction === 'pack' ? text.running : text.packTest.packAction}</span>
            </button>
            <button
              type="button"
              data-testid="studio-test-submit"
              data-focus-id="studio:test-submit"
              disabled={busyAction !== null}
              className={primaryButtonClass}
              onClick={() => {
                void runAction('test', async () => {
                  const report = await studioApi.test(testRequest);
                  setTestReport(report);
                });
              }}
            >
              {busyAction === 'test' && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              <span>{busyAction === 'test' ? text.running : text.packTest.testAction}</span>
            </button>
          </div>

          {packReport && (
            <div data-testid="studio-pack-result" className="select-text border-t border-fusion-line pt-3 text-xs text-[var(--rh-muted)]">
              <p className="font-semibold text-[var(--rh-accent)]">{text.packTest.packSuccess}: {packReport.artifacts.length} artifacts</p>
              <p className="mt-1 break-all font-mono">{packReport.source_index}</p>
            </div>
          )}
          {testReport && (
            <div data-testid="studio-test-result" className="select-text border-t border-fusion-line pt-3 text-xs text-[var(--rh-muted)]">
              <p className="font-semibold text-[var(--rh-accent)]">
                {testReport.sourceId} · {testReport.packagesTested} pkg · {testReport.profilesTested} profiles · sig={String(testReport.signatureVerified)}
              </p>
              <ul className="mt-1 space-y-1 font-mono">
                {testReport.results.map((item) => (
                  <li key={`${item.gameId}:${item.buildProfileId ?? 'default'}:${item.controlsProfileId ?? 'default'}`} className="break-all">
                    {item.gameId} [{item.buildProfileId ?? 'default'} / {item.controlsProfileId ?? 'native'}] → {item.snapshotId}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}

      {mode === 'advanced' && step === 'publish' && (
        <form
          className="grid gap-4 border-t border-fusion-line py-4"
          data-testid="studio-panel-publish"
          onSubmit={(event) => {
            event.preventDefault();
            void runAction('publish', async () => {
              const report = await studioApi.publish(publishRequest);
              setPublishReport(report);
            });
          }}
        >
          <div className="grid gap-3 md:grid-cols-2">
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.publish.sourceDir}</span>
              <div className="flex gap-2">
                <input
                  data-testid="studio-publish-source"
                  data-focus-id="studio:publish-source"
                  value={publishSourceDir}
                  onChange={(event) => setPublishSourceDir(event.target.value)}
                  className={inputClass}
                />
                {desktop && (
                  <button type="button" className={chipClass} onClick={() => void pickDirectory(setPublishSourceDir)}>
                    {text.browse}
                  </button>
                )}
              </div>
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.publish.siteOut}</span>
              <div className="flex gap-2">
                <input
                  data-testid="studio-publish-out"
                  data-focus-id="studio:publish-out"
                  value={publishOut}
                  onChange={(event) => setPublishOut(event.target.value)}
                  className={inputClass}
                />
                {desktop && (
                  <button type="button" className={chipClass} onClick={() => void pickDirectory(setPublishOut)}>
                    {text.browse}
                  </button>
                )}
              </div>
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.publish.publicUrl}</span>
              <input
                data-testid="studio-publish-url"
                data-focus-id="studio:publish-url"
                value={publishUrl}
                onChange={(event) => setPublishUrl(event.target.value)}
                className={inputClass}
              />
            </label>
            <label className="grid gap-1 text-xs text-[var(--rh-muted)]">
              <span>{text.publish.siteTitle}</span>
              <input value={publishTitle} onChange={(event) => setPublishTitle(event.target.value)} className={inputClass} />
            </label>
          </div>
          <div className="flex flex-wrap gap-2">
            <button type="submit" data-testid="studio-publish-submit" data-focus-id="studio:publish-submit" disabled={busyAction !== null} className={primaryButtonClass}>
              {busyAction === 'publish' && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
              <span>{busyAction === 'publish' ? text.running : text.publish.action}</span>
            </button>
          </div>
          {publishReport && (
            <div data-testid="studio-publish-result" className="select-text border-t border-fusion-line pt-3 text-xs text-[var(--rh-muted)]">
              <p className="font-semibold text-[var(--rh-accent)]">{publishReport.packagesPublished} pkg · {publishReport.filesWritten.length} files</p>
              <p className="mt-1 break-all font-mono">{publishReport.deepLinkUrl}</p>
              {Object.entries(publishReport.presetLinks).map(([pkgId, link]) => (
                <p key={pkgId} className="mt-1 break-all font-mono">{pkgId}: {link}</p>
              ))}
            </div>
          )}
        </form>
      )}


      {mode === 'advanced' && busyAction !== null && (
        <div
          data-testid="studio-advanced-progress"
          role="status"
          aria-live="polite"
          className="mb-3 grid gap-2 rounded-md border border-[var(--rh-accent)]/50 bg-fusion-raised p-3 text-xs text-[var(--rh-text)]"
        >
          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex min-w-0 items-center gap-2 font-medium">
              <Loader2 className="h-4 w-4 shrink-0 animate-spin text-[var(--rh-accent)]" />
              <span className="truncate">
                {progressEvent ? text.progress[progressEvent.stage] : text.progress.working}
              </span>
            </span>
            <span className="shrink-0 font-mono text-[var(--rh-muted)]">{elapsedText}</span>
          </div>
          <StudioProgressBar
            label={text.progress.working}
            value={
              progressEvent
                ? studioStepProgressPercent(progressEvent.stepIndex, progressEvent.totalSteps, progressEvent.stage)
                : null
            }
            max={100}
            className="h-1.5 w-full"
          />
        </div>
      )}

      {error && mode === 'advanced' && (
        <div
          data-testid="studio-error"
          role="alert"
          className="select-text border-t border-[var(--rh-danger)] py-3 text-xs text-[var(--rh-danger)]"
        >
          <span className="font-mono font-semibold">{error.code}</span> · {error.message}
        </div>
      )}

      {mode === 'advanced' && (
        <section className="border-t border-fusion-line py-4" aria-labelledby="studio-cli-title">
          <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
            <h2 id="studio-cli-title" className="text-sm font-semibold">{text.cliTitle}</h2>
            <button
              type="button"
              data-testid="studio-cli-copy"
              data-focus-id="studio:cli-copy"
              className={chipClass}
              onClick={() => void copyCliCommand()}
            >
              {copiedCli ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
              <span>{copiedCli ? text.copied : text.copyCli}</span>
            </button>
          </div>
          <pre
            data-testid="studio-cli-preview"
            className="select-text overflow-x-auto rounded-md border border-fusion-line bg-fusion-raised p-3 font-mono text-xs text-[var(--rh-text)] whitespace-pre-wrap break-all"
          >
            {activeCliPreview}
          </pre>
        </section>
      )}
    </section>
  );
}
