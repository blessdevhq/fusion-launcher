/** IPC models stay separate from the snake_case publisher manifest. */
export interface SteamSearchHit {
  appId: string;
  name: string;
  tinyImage: string | null;
}

export interface SteamAppMetadata {
  appId: string;
  coverUrl: string;
  shortDescription: string;
}

export interface FusionError {
  code: string;
  message: string;
  details: Record<string, unknown>;
}

export interface FusionSourcePreview {
  /** Host-owned location, supplied only by the local-directory IPC flow. */
  localDirectory?: string | null;
  sourceId: string;
  name: string;
  url: string;
  gameCount: number;
  publicKey: string | null;
  signatureVerified: boolean;
}

export interface FusionSourceSummary extends Omit<FusionSourcePreview, 'signatureVerified'> {
  prepareEden?: boolean;
  refreshedAt: string;
}

export interface FusionCatalogEntry {
  sourceId: string;
  sourceName: string;
  gameId: string;
  title: string;
  version: string;
  kind: 'fusion_source';
  installed: boolean;
  activeVersion: string | null;
  updateAvailable: boolean;
  platform: string | null;
  coverUrl: string | null;
  activeSnapshotId: string | null;
  /** Configuration/trust readiness; launching still performs the full integrity guard. */
  readyToPlay: boolean;
}

export type SourcePreview = { kind: 'fusion_source'; source: FusionSourcePreview };
export type SourceSummary = { kind: 'fusion_source'; source: FusionSourceSummary };

export type FusionRuntimeChannel = 'pinned' | 'dynamic';
export interface FusionGameOptions {
  enabledAddons: string[] | null;
  runtimeChannel: FusionRuntimeChannel | null;
}

export interface FusionAddon {
  id: string;
  title: string | null;
  description: string | null;
  kind: string;
  enabled: boolean;
}

export interface FusionUserLayer {
  layerId: string;
  title?: string | null;
  optional?: boolean;
  instructions: string | null;
  archive: string;
  rawPathRequired: boolean;
}

export interface FusionLocalLayer {
  layerId: string;
  title?: string | null;
  store: 'steam' | 'gog' | 'epic' | 'manual';
  appId: string | null;
  localPlacement: 'require_same_volume' | 'workspace_on_base_volume' | 'cross_volume_fallback';
  currentPath: string | null;
  suggestedPaths: string[];
  autoDiscoverable: boolean;
}

export interface FusionExecutableTrust {
  path: string;
  blake3: string;
  role: 'main_executable' | 'injector_dll' | 'core_library';
  trusted: boolean;
}

export interface FusionGameState {
  sourceId: string;
  gameId: string;
  title: string;
  version: string;
  platform: string | null;
  installed: boolean;
  activeVersion: string | null;
  ready: boolean;
  updateAvailable: boolean;
  activeSnapshotId: string | null;
  rollbackAvailable: boolean;
  options: FusionGameOptions;
  appliedOptions: FusionGameOptions | null;
  defaultRuntimeChannel: FusionRuntimeChannel | null;
  externalWorkspaceRoot: string | null;
  addons: FusionAddon[];
  runtimeChannels: FusionRuntimeChannel[];
  userLayers: FusionUserLayer[];
  localLayers?: FusionLocalLayer[];
  suggestedWorkspaceRoots?: string[];
  executables: FusionExecutableTrust[];
  blockers: FusionError[];
  warnings: string[];
  operation: FusionOperationProgress | null;
  crashReportIds: string[];
  crashReports: FusionCrashSummary[];
}

export interface FusionSaveSnapshotInventory {
  snapshots: { id: string; createdAt: string; fileCount: number; totalBytes: number }[];
  skippedCount: number;
  hasMore: boolean;
}

export interface FusionCrashSummary {
  reportId: string;
  createdAt: string;
  exitCode: number | null;
  crashSignatureHash: string | null;
}

export interface FusionOperationProgress {
  operationId: string;
  sourceId: string;
  gameId: string;
  layerId: string | null;
  phase: string;
  sequence: number;
  status: string;
  error: FusionError | null;
  transfer?: {
    downloadedBytes: number;
    totalBytes: number;
    speedBytesPerSecond: number;
  } | null;
}

export interface FusionInstallInput {
  userFiles: Record<string, string>;
  localPaths?: Record<string, string>;
  rawPaths: Record<string, string>;
  externalWorkspaceRoot: string | null;
}

export interface FusionOperationReceipt {
  operationId: string;
  sourceId: string;
  gameId: string;
}

export interface FusionCrashReport {
  reportId: string;
  report: FusionSanitizedCrashReport;
  status: string;
  endpoint: string | null;
  canSend: boolean;
}

export interface FusionSanitizedCrashReport {
  schemaVersion: string;
  game: { sourceId: string; packageId?: string; gameId?: string };
  layerHashes: Record<string, string>;
  runtime: { channel: FusionRuntimeChannel; version: string; executableBlake3: string } | null;
  enabledAddons: string[];
  exitCode: number;
  cleanLogTail: string;
  crashSignatureHash: string;
}

export function fusionGameKey(game: Pick<FusionCatalogEntry, 'sourceId' | 'gameId'>) {
  return `${game.sourceId}::${game.gameId}`;
}

export function fusionErrorMessage(error: unknown): string {
  if (typeof error === 'object' && error !== null && 'message' in error && typeof error.message === 'string') {
    return error.message;
  }
  return String(error);
}
