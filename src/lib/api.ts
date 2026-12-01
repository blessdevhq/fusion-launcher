import { invoke } from '@tauri-apps/api/core';
import { fusionPreviewApi } from './fusionPreviewData.ts';
import type { FusionCatalogEntry, FusionSourcePreview, FusionSourceSummary, FusionGameState, FusionGameOptions, FusionInstallInput, FusionOperationProgress, FusionCrashReport, FusionSaveSnapshotInventory, SourcePreview, SourceSummary } from '../types/fusionSource.ts';
import type { DeepLinkAction, DiagnosticsBundle, DiagnosticsPaths, HealthReport, UpdateCheckReport } from '../types/app.ts';
import type { SteamAppMetadata, SteamSearchHit } from '../types/fusionSource.ts';
import { isPreviewRuntime, isTauriRuntime, requireDesktopBridge } from './runtime.ts';

type PreviewHandler = (args: Record<string, unknown>) => Promise<unknown>;
type FusionGameIdentity = { sourceId: string; gameId: string };

const previewHandlers: Record<string, PreviewHandler> = {
  fusion_source_preview_local: ({ directory }) => fusionPreviewApi.previewLocal(String(directory)),
  fusion_source_add_local: ({ directory, expectedSourceId, prepareEden }) => fusionPreviewApi.addLocal(String(directory), String(expectedSourceId), Boolean(prepareEden)),
  fusion_source_preview: ({ url }) => fusionPreviewApi.preview(String(url ?? '')),
  fusion_source_add: ({ url }) => fusionPreviewApi.add(String(url ?? '')),
  fusion_source_list: () => fusionPreviewApi.list(),
  fusion_source_refresh: ({ sourceId }) => fusionPreviewApi.refresh(String(sourceId)),
  fusion_source_remove: ({ sourceId }) => fusionPreviewApi.remove(String(sourceId)),
  fusion_source_list_catalog: () => fusionPreviewApi.catalog(),
  fusion_game_get_state: ({ game }) => fusionPreviewApi.state((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId),
  fusion_game_list_save_snapshots: ({ game }) => fusionPreviewApi.listSaveSnapshots((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId),
  fusion_game_create_save_snapshot: ({ game }) => fusionPreviewApi.createSaveSnapshot((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId),
  fusion_game_restore_save_snapshot: ({ game, saveSnapshotId }) => fusionPreviewApi.restoreSaveSnapshot((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId, saveSnapshotId as string),
  fusion_game_set_options: ({ game, options }) => fusionPreviewApi.setOptions((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId, options as FusionGameOptions),
  fusion_game_install: ({ game, request }) => fusionPreviewApi.install((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId, request as FusionInstallInput),
  fusion_game_update: ({ game, request }) => fusionPreviewApi.install((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId, request as FusionInstallInput),
  fusion_game_cancel: ({ game }) => fusionPreviewApi.cancel((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId),
  fusion_game_rollback: ({ game }) => fusionPreviewApi.rollback((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId),
  fusion_game_launch: ({ game }) => fusionPreviewApi.launch((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId),
  fusion_game_remove: ({ game }) => fusionPreviewApi.removeGame((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId),
  fusion_game_trust_executable: ({ game, path, blake3 }) => fusionPreviewApi.trust((game as FusionGameIdentity).sourceId, (game as FusionGameIdentity).gameId, String(path), String(blake3)),
  fusion_crash_preview: ({ reportId }) => fusionPreviewApi.crash(String(reportId)),
  fusion_crash_send: ({ reportId, expectedEndpoint }) => fusionPreviewApi.sendCrash(String(reportId), String(expectedEndpoint)),
  fusion_crash_discard: ({ reportId }) => fusionPreviewApi.discardCrash(String(reportId)),
  get_library_root: () => fusionPreviewApi.getLibraryRoot(),
  set_library_root: ({ path }) => fusionPreviewApi.setLibraryRoot(String(path ?? '')),
  open_logs_folder: () => fusionPreviewApi.openLogsFolder(),
  run_health_check: () => fusionPreviewApi.runHealthCheck(),
  get_diagnostics_paths: () => fusionPreviewApi.getDiagnosticsPaths(),
  get_diagnostics_bundle: () => fusionPreviewApi.getDiagnosticsBundle(),
  check_app_update: () => fusionPreviewApi.checkAppUpdate(),
  install_app_update: () => fusionPreviewApi.installAppUpdate(),
  parse_deep_link: ({ uri }) => fusionPreviewApi.parseDeepLink(String(uri ?? '')),
  register_deep_link_protocol: () => fusionPreviewApi.registerDeepLinkProtocol()
};

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    if (isPreviewRuntime()) {
      const handler = previewHandlers[command];
      if (!handler) throw new Error(`No browser preview handler is available for ${command}.`);
      return handler(args ?? {}) as Promise<T>;
    }

    return requireDesktopBridge('Fusion Launcher API');
  }

  return invoke<T>(command, args);
}

export const api = {
  fusionSourcePreviewLocal(directory: string) {
    return call<FusionSourcePreview>('fusion_source_preview_local', { directory });
  },
  fusionSourceAddLocal(directory: string, expectedSourceId: string, prepareEden = false, createOnly = false) {
    return call<FusionSourceSummary>('fusion_source_add_local', {
      directory, expectedSourceId, prepareEden, ...(createOnly ? { createOnly } : {})
    });
  },
  fusionSourcePreview(input: string) {
    return call<FusionSourcePreview>('fusion_source_preview', { url: input });
  },
  fusionSourceAdd(input: string) {
    return call<FusionSourceSummary>('fusion_source_add', { url: input });
  },
  fusionSourceList() { return call<FusionSourceSummary[]>('fusion_source_list'); },
  fusionSourceRefresh(sourceId: string) { return call<FusionSourceSummary>('fusion_source_refresh', { sourceId }); },
  fusionSourceRemove(sourceId: string) { return call<void>('fusion_source_remove', { sourceId }); },
  fusionSourceListCatalog() { return call<FusionCatalogEntry[]>('fusion_source_list_catalog'); },
  fusionGameGetState(sourceId: string, gameId: string) { return call<FusionGameState>('fusion_game_get_state', { game: { sourceId, gameId } }); },
  fusionGameListSaveSnapshots(sourceId: string, gameId: string) {
    return call<FusionSaveSnapshotInventory>('fusion_game_list_save_snapshots', { game: { sourceId, gameId } });
  },
  fusionGameCreateSaveSnapshot(sourceId: string, gameId: string) {
    return call<FusionOperationProgress>('fusion_game_create_save_snapshot', { game: { sourceId, gameId } });
  },
  fusionGameRestoreSaveSnapshot(sourceId: string, gameId: string, saveSnapshotId: string) {
    return call<FusionOperationProgress>('fusion_game_restore_save_snapshot', { game: { sourceId, gameId }, saveSnapshotId });
  },
  fusionGameSetOptions(sourceId: string, gameId: string, options: FusionGameOptions) {
    return call<FusionGameState>('fusion_game_set_options', { game: { sourceId, gameId }, options });
  },
  fusionGameInstall(sourceId: string, gameId: string, input: FusionInstallInput) {
    return call<FusionOperationProgress>('fusion_game_install', { game: { sourceId, gameId }, request: input });
  },
  fusionGameUpdate(sourceId: string, gameId: string, input: FusionInstallInput) {
    return call<FusionOperationProgress>('fusion_game_update', { game: { sourceId, gameId }, request: input });
  },
  fusionGameCancel(sourceId: string, gameId: string) { return call<void>('fusion_game_cancel', { game: { sourceId, gameId } }); },
  fusionGameRollback(sourceId: string, gameId: string) { return call<FusionOperationProgress>('fusion_game_rollback', { game: { sourceId, gameId } }); },
  fusionGameLaunch(sourceId: string, gameId: string) { return call<FusionOperationProgress>('fusion_game_launch', { game: { sourceId, gameId } }); },
  fusionGameRemove(sourceId: string, gameId: string) { return call<FusionOperationProgress>('fusion_game_remove', { game: { sourceId, gameId } }); },
  fusionGameTrustExecutable(sourceId: string, gameId: string, path: string, blake3: string) {
    return call<void>('fusion_game_trust_executable', { game: { sourceId, gameId }, path, blake3 });
  },
  fusionCrashPreview(reportId: string) { return call<FusionCrashReport>('fusion_crash_preview', { reportId }); },
  fusionCrashSend(reportId: string, expectedEndpoint: string) { return call<void>('fusion_crash_send', { reportId, expectedEndpoint }); },
  fusionCrashDiscard(reportId: string) { return call<void>('fusion_crash_discard', { reportId }); },
  async previewAnySource(input: string): Promise<SourcePreview> {
    if (input.trim().startsWith('{')) {
      throw new Error('Host source-index.json at an HTTPS URL (or use Choose local folder), then paste that URL here.');
    }
    return { kind: 'fusion_source', source: await api.fusionSourcePreview(input) };
  },
  async addAnySource(input: string, preview?: SourcePreview): Promise<SourceSummary> {
    if (!preview) await api.previewAnySource(input);
    return { kind: 'fusion_source', source: await api.fusionSourceAdd(input) };
  },
  getLibraryRoot() {
    return call<string>('get_library_root');
  },
  setLibraryRoot(path: string) {
    return call<string>('set_library_root', { path });
  },
  openLogsFolder() {
    return call<void>('open_logs_folder');
  },
  runHealthCheck() {
    return call<HealthReport>('run_health_check');
  },
  getDiagnosticsPaths() {
    return call<DiagnosticsPaths>('get_diagnostics_paths');
  },
  getDiagnosticsBundle() {
    return call<DiagnosticsBundle>('get_diagnostics_bundle');
  },
  checkAppUpdate() {
    return call<UpdateCheckReport>('check_app_update');
  },
  installAppUpdate() {
    return call<void>('install_app_update');
  },
  parseDeepLink(uri: string) {
    return call<DeepLinkAction>('parse_deep_link', { uri });
  },
  takePendingDeepLinks(limit: number) {
    return call<DeepLinkAction[]>('take_pending_deep_links', { limit });
  },
  fusionSteamSearch(query: string, locale?: string) {
    return call<SteamSearchHit[]>('fusion_steam_search', { query, locale: locale ?? null });
  },
  fusionSteamAppDetails(appId: string, locale?: string) {
    return call<SteamAppMetadata>('fusion_steam_app_details', { appId, locale: locale ?? null });
  },
  registerDeepLinkProtocol() {
    return call<void>('register_deep_link_protocol');
  }
};
