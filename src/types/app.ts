export type DeepLinkAction =
  | { action: 'addSource'; params: { url: string } }
  | { action: 'install'; params: { manifest: string } }
  | { action: 'play'; params: { gameId: string } }
  | { action: 'preset'; params: { source: string; gameId: string; buildProfileId?: string; controlsProfileId?: string; enabledAddons?: string[]; runtimeChannel?: 'pinned' | 'dynamic' } };

export interface HealthCheckItem {
  id: string;
  label: string;
  status: string;
  message: string | null;
  action: string | null;
  path: string | null;
}

export interface HealthReport {
  generatedAt: string;
  libraryRoot: string;
  sources: HealthCheckItem[];
  installations: HealthCheckItem[];
  storage: HealthCheckItem[];
}

export interface DiagnosticsPaths {
  dataDir: string;
  logPath: string;
}

export interface DiagnosticsBundle {
  generatedAt: string;
  appVersion: string;
  os: string;
  dataDir: string;
  libraryRoot: string;
  logPath: string;
  health: HealthReport;
  logs: string[];
}

export type UpdateCheckError =
  | { kind: 'endpointUnreachable' }
  | { kind: 'signatureInvalid' }
  | { kind: 'parseError'; message: string };

export interface UpdateCheckReport {
  available: boolean;
  currentVersion: string;
  version: string | null;
  date: string | null;
  body: string | null;
}
