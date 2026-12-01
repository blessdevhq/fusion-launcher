import { Clipboard, FolderOpen, HeartPulse, Loader2 } from 'lucide-react';
import { useI18n } from '@/components/I18nProvider';
import type { HealthReport } from '@/types/app';
import { HealthGroup } from './shared';
import type { BusyAction } from './types';

export function DiagnosticsSection({
  health,
  busyAction,
  onRunHealth,
  onCopyDiagnostics,
  onOpenLogs
}: {
  health: HealthReport | null;
  busyAction: BusyAction;
  onRunHealth: () => Promise<void>;
  onCopyDiagnostics: () => Promise<void>;
  onOpenLogs: () => Promise<void>;
}) {
  const { t } = useI18n();

  return (
    <section className="grid gap-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <div className="text-sm font-semibold text-fusion-accent">{t.settings.diagnostics.title}</div>
          <p className="mt-2 max-w-2xl text-sm leading-6 text-white/[0.52]">
            {t.settings.diagnostics.copy}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <button type="button" onClick={onRunHealth} disabled={busyAction === 'health'} className="rh-mini-action">
            {busyAction === 'health' ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <HeartPulse className="h-3.5 w-3.5" />}
            {t.settings.diagnostics.run}
          </button>
          <button type="button" onClick={onCopyDiagnostics} disabled={busyAction === 'diagnostics'} className="rh-mini-action">
            {busyAction === 'diagnostics' ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Clipboard className="h-3.5 w-3.5" />}
            {t.settings.diagnostics.copyReport}
          </button>
          <button type="button" onClick={onOpenLogs} disabled={busyAction === 'logs'} className="rh-mini-action">
            {busyAction === 'logs' ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <FolderOpen className="h-3.5 w-3.5" />}
            {t.settings.diagnostics.openLogs}
          </button>
        </div>
      </div>

      {!health ? (
        <div className="rounded-sm border border-white/10 bg-black/[0.34] p-4 text-sm text-white/[0.46]">
          {t.settings.diagnostics.notRun}
        </div>
      ) : (
        <div className="grid gap-3 lg:grid-cols-2">
          <HealthGroup title={t.settings.diagnostics.groups.sources} items={health.sources} />
          <HealthGroup title={t.settings.diagnostics.groups.installations} items={health.installations} />
          <HealthGroup title={t.settings.diagnostics.groups.storage} items={health.storage} />
        </div>
      )}
    </section>
  );
}
