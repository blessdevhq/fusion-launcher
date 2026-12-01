import type { UpdateCheckError, UpdateCheckReport } from '@/types/app';

export type BusyAction = string | null;
export type UpdatePanelPhase = 'idle' | 'checking' | 'up-to-date' | 'available' | 'installing' | 'error';

export interface UpdatePanelState {
  phase: UpdatePanelPhase;
  report: UpdateCheckReport | null;
  error: UpdateCheckError | null;
}

export type BusyState = string | null;
export type SettingsSection = 'general' | 'sources' | 'storage' | 'diagnostics' | 'updates';
