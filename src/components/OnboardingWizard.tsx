'use client';

import { useEffect, useState, type ReactNode } from 'react';
import { CheckCircle2, ChevronRight, Globe2, Link2, Loader2, Rocket } from 'lucide-react';
import { AddSourceCard } from '@/components/settings/AddSourceCard';
import { useI18n } from '@/components/I18nProvider';
import { LOCALES, type Locale } from '@/lib/i18n';
import { saveSettings, type AppSettings } from '@/lib/settings';

type WizardStep = 'welcome' | 'source' | 'ready';

interface OnboardingWizardProps {
  sourcesCount: number;
  catalogCount: number;
  settings: AppSettings;
  initialMessage: string | null;
  onSettingsChange: (settings: AppSettings) => void;
  onSyncSources: () => Promise<void>;
  onComplete: () => Promise<void>;
}

const STEP_ORDER: WizardStep[] = ['welcome', 'source', 'ready'];

export function OnboardingWizard({
  sourcesCount,
  catalogCount,
  settings,
  initialMessage,
  onSettingsChange,
  onSyncSources,
  onComplete
}: OnboardingWizardProps) {
  const { t } = useI18n();
  const [activeStep, setActiveStep] = useState<WizardStep>('welcome');
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(initialMessage);

  const sourceReady = sourcesCount > 0;
  const catalogReady = catalogCount > 0;
  const onboardingReady = sourceReady;

  useEffect(() => {
    setMessage(initialMessage);
  }, [initialMessage]);

  useEffect(() => {
    if (!sourceReady) {
      setActiveStep((current) => (current === 'ready' ? 'source' : current));
    }
  }, [sourceReady]);

  const changeLanguage = async (language: Locale) => {
    setBusy('language');
    setMessage(null);
    try {
      const nextSettings = await saveSettings({ ...settings, language });
      onSettingsChange(nextSettings);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(null);
    }
  };

  const openLauncher = async () => {
    setBusy('open-launcher');
    setMessage(null);
    try {
      await onComplete();
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(null);
    }
  };

  const nextStep = () => {
    if (activeStep === 'welcome') {
      setActiveStep(sourceReady ? 'ready' : 'source');
      return;
    }
    if (activeStep === 'source' && sourceReady) {
      setActiveStep('ready');
    }
  };

  return (
    <main className="rh-onboarding-screen bg-fusion-bg text-white" data-testid="onboarding-screen">
      <section className="rh-onboarding-shell" data-testid="onboarding-stepper">
        <aside className="rh-onboarding-sidebar">
          {/* eslint-disable-next-line @next/next/no-img-element */}
          <img src="/fusion/logo-lockup.png" alt="fusion" className="rh-onboarding-logo" />
          <div>
            <div className="rh-onboarding-eyebrow">{t.onboarding.firstRun}</div>
            <h1 className="rh-onboarding-title">{t.onboarding.title}</h1>
            <p className="rh-onboarding-copy">{t.onboarding.copy}</p>
          </div>
          <nav className="rh-onboarding-steps" aria-label={t.onboarding.stepperLabel}>
            {STEP_ORDER.map((step, index) => {
              const active = activeStep === step;
              const done = stepDone(step, sourceReady, catalogReady, onboardingReady);
              const disabled = stepDisabled(step, sourceReady);
              return (
                <button
                  key={step}
                  type="button"
                  onClick={() => setActiveStep(step)}
                  disabled={disabled}
                  className={`rh-onboarding-step ${active ? 'rh-onboarding-step-active' : ''}`}
                  data-testid={`onboarding-nav-${step}`}
                >
                  <span className={`rh-onboarding-step-index ${done ? 'rh-onboarding-step-done' : ''}`}>
                    {done ? <CheckCircle2 className="h-4 w-4" /> : index + 1}
                  </span>
                  <span>
                    <span className="rh-onboarding-step-title">{t.onboarding.steps[step]}</span>
                    <span className="rh-onboarding-step-detail">{stepDetail(step, sourceReady, catalogReady, t)}</span>
                  </span>
                </button>
              );
            })}
          </nav>
        </aside>

        <section className="rh-onboarding-panel" data-testid={`onboarding-step-${activeStep}`}>
          {activeStep === 'welcome' && (
            <WelcomeStep
              language={settings.language}
              busy={busy === 'language'}
              onLanguageChange={changeLanguage}
              onNext={nextStep}
            />
          )}

          {activeStep === 'source' && (
            <SourceStep
              sourceReady={sourceReady}
              catalogCount={catalogCount}
              onSourceAdded={onSyncSources}
              onNext={nextStep}
            />
          )}

          {activeStep === 'ready' && (
            <ReadyStep
              sourceReady={sourceReady}
              catalogReady={catalogReady}
              onboardingReady={onboardingReady}
              busy={busy}
              onOpenLauncher={openLauncher}
              onBackToSource={() => setActiveStep('source')}
            />
          )}

          {message && (
            <div className="rh-onboarding-message select-text">
              {message}
            </div>
          )}
        </section>
      </section>
    </main>
  );
}

function WelcomeStep({
  language,
  busy,
  onLanguageChange,
  onNext
}: {
  language: Locale;
  busy: boolean;
  onLanguageChange: (language: Locale) => Promise<void>;
  onNext: () => void;
}) {
  const { t } = useI18n();

  return (
    <div className="rh-onboarding-content">
      <StepHeader icon={<Rocket className="h-5 w-5" />} title={t.onboarding.welcome.title} copy={t.onboarding.welcome.copy} />
      <div className="rh-onboarding-card">
        <div className="flex items-start gap-3">
          <Globe2 className="mt-1 h-5 w-5 text-fusion-accent" />
          <div className="min-w-0 flex-1">
            <div className="text-sm font-black text-white/90">{t.language.label}</div>
            <p className="mt-1 text-sm leading-6 text-white/52">{t.language.description}</p>
            <select
              value={language}
              onChange={(event) => void onLanguageChange(event.target.value as Locale)}
              disabled={busy}
              className="mt-4 h-11 w-full rounded-sm border border-white/10 bg-black/40 px-3 text-sm font-semibold text-white/80 outline-none transition focus:border-white/60"
              data-testid="onboarding-language"
            >
              {LOCALES.map((item) => (
                <option key={item} value={item}>{t.language.options[item]}</option>
              ))}
            </select>
          </div>
        </div>
      </div>
      <div className="rh-onboarding-actions">
        <button type="button" onClick={onNext} className="rh-primary-action" data-testid="onboarding-next">
          {t.onboarding.continue}
          <ChevronRight className="h-4 w-4" />
        </button>
      </div>
    </div>
  );
}

function SourceStep({
  sourceReady,
  catalogCount,
  onSourceAdded,
  onNext
}: {
  sourceReady: boolean;
  catalogCount: number;
  onSourceAdded: () => Promise<void>;
  onNext: () => void;
}) {
  const { t } = useI18n();

  return (
    <div className="rh-onboarding-content">
      <StepHeader icon={<Link2 className="h-5 w-5" />} title={t.onboarding.sourceStep.title} copy={t.onboarding.sourceStep.copy} />
      <AddSourceCard onAdded={onSourceAdded} />
      <div className="rh-onboarding-checkline">
        <SetupItem
          done={sourceReady}
          title={t.onboarding.setup.source}
          detail={sourceReady ? t.onboarding.sourceStep.connected(catalogCount) : t.onboarding.sourceStep.notConnected}
        />
      </div>
      <div className="rh-onboarding-actions">
        <button type="button" onClick={onNext} disabled={!sourceReady} className="rh-primary-action" data-testid="onboarding-next-source">
          {t.onboarding.continue}
          <ChevronRight className="h-4 w-4" />
        </button>
      </div>
    </div>
  );
}

function ReadyStep({
  sourceReady,
  catalogReady,
  onboardingReady,
  busy,
  onOpenLauncher,
  onBackToSource
}: {
  sourceReady: boolean;
  catalogReady: boolean;
  onboardingReady: boolean;
  busy: string | null;
  onOpenLauncher: () => Promise<void>;
  onBackToSource: () => void;
}) {
  const { t } = useI18n();

  return (
    <div className="rh-onboarding-content">
      <StepHeader icon={<CheckCircle2 className="h-5 w-5" />} title={t.onboarding.readyStep.title} copy={t.onboarding.readyStep.copy} />
      <div className="rh-onboarding-checkline">
        <SetupItem done={sourceReady} title={t.onboarding.setup.source} detail={sourceReady ? t.onboarding.readyStep.sourceReady : t.onboarding.sourceStep.notConnected} />
        <SetupItem done={catalogReady} title={t.onboarding.readyStep.catalog} detail={catalogReady ? t.onboarding.readyStep.catalogReady : t.onboarding.readyStep.catalogMissing} />
      </div>

      <div className="rh-onboarding-actions">
        {!sourceReady && (
          <button type="button" onClick={onBackToSource} className="rh-mini-action">{t.onboarding.readyStep.fixSource}</button>
        )}
        <button type="button" onClick={onOpenLauncher} disabled={!onboardingReady || busy !== null} className="rh-primary-action" data-testid="onboarding-open-launcher">
          {busy === 'open-launcher' ? <Loader2 className="h-4 w-4 animate-spin" /> : <Rocket className="h-4 w-4" />}
          {t.onboarding.readyStep.openLauncher}
        </button>
      </div>
    </div>
  );
}

function StepHeader({ icon, title, copy }: { icon: ReactNode; title: string; copy: string }) {
  return (
    <header className="rh-onboarding-step-header">
      <div className="rh-onboarding-step-icon">{icon}</div>
      <div>
        <h2>{title}</h2>
        <p>{copy}</p>
      </div>
    </header>
  );
}

function SetupItem({ done, title, detail }: { done: boolean; title: string; detail: string }) {
  return (
    <div className={`rounded-sm border p-4 ${done ? 'border-fusion-accent/24 bg-fusion-accent/10' : 'border-white/10 bg-black/18'}`}>
      <div className="flex items-center gap-2">
        <CheckCircle2 className={`h-4 w-4 ${done ? 'text-emerald-200' : 'text-white/22'}`} />
        <span className="font-black">{title}</span>
      </div>
      <div className="mt-2 truncate text-xs text-white/46">{detail}</div>
    </div>
  );
}

function stepDone(
  step: WizardStep,
  sourceReady: boolean,
  catalogReady: boolean,
  onboardingReady: boolean
) {
  if (step === 'welcome') return true;
  if (step === 'source') return sourceReady && catalogReady;
  return onboardingReady;
}

function stepDisabled(step: WizardStep, sourceReady: boolean) {
  if (step === 'ready') return !sourceReady;
  return false;
}

function stepDetail(
  step: WizardStep,
  sourceReady: boolean,
  catalogReady: boolean,
  t: ReturnType<typeof useI18n>['t']
) {
  if (step === 'welcome') return t.onboarding.stepDetails.welcome;
  if (step === 'source') return sourceReady && catalogReady ? t.common.ready : t.onboarding.stepDetails.source;
  return sourceReady ? t.common.ready : t.onboarding.stepDetails.ready;
}
