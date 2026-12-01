export type StudioTemplate = 'portable-tool' | 'external-github' | 'managed-portable' | 'steam-layer';
export type StudioArchiveFormat = 'raw' | 'zip' | 'seven_zip';
export type StudioCriticalFileRole = 'main_executable' | 'injector_dll' | 'core_library' | 'data';

export interface StudioInitRequest {
  dir: string;
  id: string;
  title: string | null;
  template: StudioTemplate;
  force: boolean;
}

export interface StudioInitReport {
  dir: string;
  template: StudioTemplate;
  recipePath: string;
  workflowPath: string;
  filesWritten: string[];
}

export interface StudioKeygenRequest {
  out: string;
}

export interface StudioKeygenGuidance {
  keyPath: string;
  permissions: string;
  summary: string;
  ciSecretName: string;
}

export interface StudioKeygenReport {
  privateKeyPath: string;
  publicKey: string;
  backupGuidance: StudioKeygenGuidance;
}

export interface StudioCriticalFileInput {
  path: string;
  role: StudioCriticalFileRole;
}

export interface StudioInspectRequest {
  file: string;
  archive: StudioArchiveFormat | null;
  rawPath: string | null;
  criticalFiles: StudioCriticalFileInput[];
  autoMainExecutable: boolean;
}

export interface StudioDigestSpec {
  algorithm: string;
  value: string;
}

export interface StudioCriticalFileSpec {
  path: string;
  blake3: string;
  role: StudioCriticalFileRole;
}

export interface StudioInspectReport {
  archive: StudioArchiveFormat;
  raw_path: string | null;
  transport_digest: StudioDigestSpec;
  size_bytes: number;
  critical_files: StudioCriticalFileSpec[];
  cas_digest: string;
  attestation: unknown | null;
}

export interface StudioPackRequest {
  recipe: string;
  out: string;
  signingKey: string | null;
  fetchExternal: boolean;
  externalCache: string | null;
}

export interface StudioBuiltArtifact {
  game_id: string;
  layer_id: string;
  path: string;
  raw_path: string | null;
  transport_digest: StudioDigestSpec;
  size_bytes: number;
  cas_digest: string;
}

export interface StudioPackReport {
  source_index: string;
  manifests: Record<string, string>;
  artifacts: StudioBuiltArtifact[];
  attestations: string[];
  locator_files: Record<string, Array<{ path: string; blake3: string; size: number }>>;
}

export interface StudioTestRequest {
  sourceDir: string;
  packageId: string | null;
  buildProfile: string | null;
  controlsProfile: string | null;
  externalCache: string | null;
  allowNetwork: boolean;
  approveEnv: string[];
  localBases: Record<string, string>;
  userFiles: Record<string, string>;
  rawPaths: Record<string, string>;
}

export interface StudioCleanVerifyReport {
  sourceId: string;
  gameId: string;
  buildProfileId: string | null;
  controlsProfileId: string | null;
  signatureVerified: boolean;
  manifestsVerified: number;
  artifactsVerified: number;
  cleanInstallPassed: boolean;
  snapshotId: string;
  manifestBlake3: string;
  renderedConfigs: string[];
}

export interface StudioTestReport {
  sourceId: string;
  signatureVerified: boolean;
  manifestsVerified: number;
  artifactsVerified: number;
  packagesTested: number;
  profilesTested: number;
  allPassed: boolean;
  results: StudioCleanVerifyReport[];
}

export interface StudioPublishRequest {
  sourceDir: string;
  out: string;
  publicUrl: string;
  title: string | null;
}

export interface StudioPublishReport {
  sourceId: string;
  siteDir: string;
  publicIndexUrl: string;
  deepLinkUrl: string;
  gamesPublished: number;
  packagesPublished: number;
  presetLinks: Record<string, string>;
  signatureVerified: boolean;
  filesWritten: string[];
}

export type StudioQuickBuildMode = 'game-modpack' | 'portable-app' | 'pc-port';
export type StudioLocalStore = 'manual' | 'steam' | 'gog' | 'epic';

export interface StudioInspectFolderRequest {
  dir: string;
}

export interface StudioExecutableCandidate {
  relativePath: string;
  fileName: string;
  recommended: boolean;
}

export interface StudioFolderScan {
  dir: string;
  folderName: string;
  suggestedId: string;
  suggestedTitle: string;
  executables: StudioExecutableCandidate[];
  recommendedExecutable: string | null;
  detectedSteamAppId: string | null;
  volumeRoot: string | null;
  libraryRoot: string;
  sameVolumeAsLibrary: boolean;
  suggestedLibraryRoot: string | null;
  defaultProjectDir: string;
  defaultKeyPath: string;
}

export interface StudioQuickBuildRequest {
  mode: StudioQuickBuildMode;
  projectDir: string;
  packageId: string;
  title: string;
  version: string | null;
  summary: string | null;
  maintainer: string | null;
  sourceFolder: string;
  executable: string;
  modFolder: string | null;
  userFilePrompt: string | null;
  signingKeyPath: string;
  publicUrl: string | null;
  store?: StudioLocalStore | null;
  appId?: string | null;
  coverUrl?: string | null;
  runCleanTest: boolean;
}

export interface StudioQuickBuildReport {
  sourceId: string;
  packageId: string;
  title: string;
  version: string;
  mode: StudioQuickBuildMode;
  projectDir: string;
  recipePath: string;
  distDir: string;
  siteDir: string | null;
  signingKeyPath: string;
  keyCreated: boolean;
  publicKey: string;
  backupGuidance: StudioKeygenGuidance;
  localInstallReady: boolean;
  artifactsCount: number;
  manifestsCount: number;
  testReport: StudioTestReport | null;
  publishReport: StudioPublishReport | null;
  cliCommands: string[];
}

export type StudioProgressStage =
  | 'preparing'
  | 'keygen'
  | 'packing'
  | 'verifying'
  | 'publishing'
  | 'creating_repo'
  | 'pushing'
  | 'enabling_pages'
  | 'downloading'
  | 'inspecting'
  | 'completed'
  | 'failed';

export interface StudioProgressEvent {
  operation: string;
  stage: StudioProgressStage;
  stepIndex: number;
  totalSteps: number;
  detail: string | null;
}

export interface StudioProjectSummary {
  projectDir: string;
  distDir: string;
  siteDir: string;
  recipePath: string;
  sourceId: string;
  packageId: string;
  title: string;
  version: string;
  packageCount?: number;
  packageTitles?: string[];
  hasDist: boolean;
  hasSite: boolean;
  localInstallReady: boolean;
  defaultKeyPath: string;
  keyExists: boolean;
  hasLocalLocator: boolean;
  detectedAppId: string | null;
  publicUrl: string | null;
  updatedAtMs: number;
}

export interface StudioPublishProjectRequest {
  projectDir: string;
  publicUrl: string;
  signingKeyPath: string;
  store?: StudioLocalStore | null;
  appId?: string | null;
  coverUrl?: string | null;
  runCleanTest: boolean;
}

export interface StudioPublishProjectReport {
  sourceId: string;
  packageId: string;
  title: string;
  projectDir: string;
  distPublicDir: string;
  siteDir: string;
  signingKeyPath: string;
  keyCreated: boolean;
  testReport: StudioTestReport | null;
  publishReport: StudioPublishReport;
  cliCommands: string[];
}

export type StudioGithubAuthSource = 'oauth' | 'gh_cli' | 'none';

export interface StudioGithubStatus {
  ghAvailable: boolean;
  gitAvailable: boolean;
  authenticated: boolean;
  login: string | null;
  authSource: StudioGithubAuthSource;
  oauthClientId: string | null;
  detail: string | null;
}

export interface StudioGithubDeviceStartRequest {
  clientId?: string | null;
  openBrowser: boolean;
}

export interface StudioGithubDeviceStartReport {
  clientId: string;
  deviceCode: string;
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
}

export interface StudioGithubDevicePollRequest {
  clientId?: string | null;
  deviceCode: string;
}

export interface StudioGithubDevicePollReport {
  status: 'pending' | 'slow_down' | 'authorized' | 'expired' | 'denied';
  login: string | null;
  interval: number | null;
  detail: string | null;
}

export interface StudioDeployGithubPagesRequest {
  siteDir: string;
  owner: string;
  repo: string;
  description?: string | null;
  createRepo: boolean;
}

export interface StudioDeployGithubPagesReport {
  repoUrl: string;
  pagesUrl: string;
  sourceIndexUrl: string;
  deepLinkUrl: string;
  branch: string;
  createdRepo: boolean;
}

export interface StudioOpenFolderRequest {
  path: string;
}

export interface StudioDeleteProjectRequest {
  projectDir: string;
}

export type StudioLayerOriginKind =
  | 'local_locator'
  | 'external_https'
  | 'local_folder'
  | 'local_archive'
  | 'user_provided';

export interface StudioLoadProjectRecipeRequest {
  projectDir: string;
}

export interface StudioEditableLayer {
  id: string;
  title: string;
  description: string;
  kind: string;
  originKind: StudioLayerOriginKind | string;
  locked: boolean;
  localPath: string | null;
  mirrorUrl: string | null;
  mountPath: string;
  optional: boolean;
  defaultEnabled: boolean;
  dependsOn: string[];
  criticalFiles: StudioCriticalFileInput[];
  writableCopyPaths: string[];
  cachedBytes: number | null;
  cachedPresent: boolean;
}

export interface StudioProjectRecipeState {
  projectDir: string;
  recipePath: string;
  sourceId: string;
  sourceName: string;
  maintainer: string;
  packageId: string;
  title: string;
  version: string;
  summary: string;
  homepageUrl: string;
  tags: string[];
  coverUrl: string;
  hasLocalLocator: boolean;
  localStore: StudioLocalStore | null;
  steamAppId: string;
  launchExecutable: string;
  defaultModMountPath: string;
  layers: StudioEditableLayer[];
}

export interface StudioInspectLayerSourceRequest {
  projectDir: string;
  url?: string | null;
  localPath?: string | null;
  suggestedMountPath?: string | null;
}

export interface StudioLayerSourceInspection {
  originKind: 'external_https' | 'local_folder' | 'local_archive' | string;
  suggestedId: string;
  suggestedTitle: string;
  localPath: string;
  mirrorUrl: string | null;
  suggestedMountPath: string;
  sizeBytes: number;
  blake3: string | null;
  fileCount: number;
  topLevelEntries: string[];
  criticalFiles: StudioCriticalFileInput[];
  writableCopyPaths: string[];
  warnings: string[];
}

export interface StudioSaveLayerInput {
  id: string;
  title: string;
  description: string;
  kind: string;
  localPath: string | null;
  mirrorUrl: string | null;
  mountPath: string;
  optional: boolean;
  defaultEnabled: boolean;
  dependsOn: string[];
  criticalFiles: StudioCriticalFileInput[];
  writableCopyPaths: string[];
}

export interface StudioSaveProjectRecipeRequest {
  projectDir: string;
  sourceName: string;
  maintainer: string;
  title: string;
  version: string;
  summary: string;
  homepageUrl: string;
  tags: string[];
  coverUrl?: string | null;
  steamAppId?: string | null;
  layers: StudioSaveLayerInput[];
}
