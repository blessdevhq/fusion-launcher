import { motion } from 'framer-motion';
import { useI18n } from '@/components/I18nProvider';
import { ScreenHeader } from './shared';
import { formatBytes, summarizeOperations } from './utils';
import { FusionOperationRows } from './FusionOperationRows';
import type { FusionCatalogEntry, FusionOperationProgress } from '@/types/fusionSource';

export function DownloadsScreen({
  fusionOperations = {},
  fusionGames = [],
  onOpenFusion,
  onFocus
}: {
  fusionOperations?: Record<string, FusionOperationProgress>;
  fusionGames?: FusionCatalogEntry[];
  onOpenFusion: (game: FusionCatalogEntry) => void;
  onFocus: (focusId: string) => void;
}) {
  const { t } = useI18n();
  const operationsCount = Object.keys(fusionOperations).length;
  const summary = summarizeOperations(fusionOperations);
  const description = summary.active > 0
    ? t.dashboard.downloads.activeDescription(operationsCount)
    : t.dashboard.downloads.idleDescription(operationsCount);

  return (
    <motion.section initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} className="rh-screen rh-panel">
      <div className="rh-downloads-center" data-testid="downloads-center">
        <ScreenHeader eyebrow={t.dashboard.downloads.eyebrow} title={t.dashboard.downloads.title} description={description} />
        <div className="rh-download-summary">
          <DownloadMetric label={t.dashboard.downloads.active} value={String(summary.active)} tone="active" />
          <DownloadMetric label={t.dashboard.downloads.paused} value={String(summary.paused)} tone="paused" />
          <DownloadMetric label={t.dashboard.downloads.errors} value={String(summary.errors)} tone="error" />
          <DownloadMetric label={t.dashboard.downloads.downloaded} value={formatBytes(summary.downloadedBytes)} tone="ready" />
        </div>
        <div className="rh-download-list">
          {operationsCount === 0 ? (
            <div className="rh-empty-compact" data-testid="downloads-empty">{t.dashboard.downloads.empty}</div>
          ) : (
            <FusionOperationRows
              operations={fusionOperations}
              games={fusionGames}
              onOpen={onOpenFusion}
              onFocus={onFocus}
            />
          )}
        </div>
      </div>
    </motion.section>
  );
}

function DownloadMetric({
  label,
  value,
  tone
}: {
  label: string;
  value: string;
  tone: 'active' | 'paused' | 'error' | 'ready';
}) {
  return (
    <div className={`rh-download-metric rh-download-metric-${tone}`}>
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}
