import type {
  StudioInitRequest,
  StudioInspectRequest,
  StudioKeygenRequest,
  StudioPackRequest,
  StudioPublishRequest,
  StudioTestRequest
} from '../types/fusionStudio.ts';

function quoteArg(value: string): string {
  const trimmed = value.trim();
  if (/^[A-Za-z0-9_./:=+-]+$/.test(trimmed)) return trimmed;
  return `'${trimmed.replaceAll("'", `'"'"'`)}'`;
}

function pushOpt(args: string[], flag: string, value: string | null | undefined): void {
  const trimmed = value?.trim();
  if (trimmed) args.push(flag, quoteArg(trimmed));
}

export function parseKeyValueLines(raw: string): Record<string, string> {
  const result: Record<string, string> = {};
  for (const line of raw.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const eq = trimmed.indexOf('=');
    if (eq <= 0) continue;
    const key = trimmed.slice(0, eq).trim();
    const val = trimmed.slice(eq + 1).trim();
    if (key && val) result[key] = val;
  }
  return result;
}

export function buildInitCliCommand(req: StudioInitRequest): string {
  const args = ['fusion', 'init'];
  pushOpt(args, '--dir', req.dir || './my-source');
  pushOpt(args, '--id', req.id || 'my-package');
  pushOpt(args, '--title', req.title);
  args.push('--template', quoteArg(req.template));
  if (req.force) args.push('--force');
  return args.join(' ');
}

export function buildKeygenCliCommand(req: StudioKeygenRequest): string {
  const args = ['fusion', 'keygen'];
  pushOpt(args, '--out', req.out || '../keys/source.pem');
  return args.join(' ');
}

export function buildInspectCliCommand(req: StudioInspectRequest): string {
  const args = ['fusion', 'inspect'];
  pushOpt(args, '--file', req.file || './payload/app.exe');
  if (req.archive) args.push('--archive', quoteArg(req.archive));
  pushOpt(args, '--raw-path', req.rawPath);
  for (const entry of req.criticalFiles) {
    const path = entry.path.trim();
    if (path) args.push('--critical', quoteArg(`${path}:${entry.role}`));
  }
  if (req.autoMainExecutable) args.push('--auto-main-executable');
  return args.join(' ');
}

export function buildPackCliCommand(req: StudioPackRequest): string {
  const args = ['fusion', 'pack'];
  pushOpt(args, '--recipe', req.recipe || './fusion.recipe.json');
  pushOpt(args, '--out', req.out || './dist');
  pushOpt(args, '--signing-key', req.signingKey);
  if (req.fetchExternal) args.push('--fetch-external');
  pushOpt(args, '--external-cache', req.externalCache);
  return args.join(' ');
}

export function buildTestCliCommand(req: StudioTestRequest): string {
  const args = ['fusion', 'test'];
  pushOpt(args, '--source-dir', req.sourceDir || './dist');
  pushOpt(args, '--package', req.packageId);
  pushOpt(args, '--build-profile', req.buildProfile);
  pushOpt(args, '--controls-profile', req.controlsProfile);
  pushOpt(args, '--external-cache', req.externalCache);
  if (req.allowNetwork) args.push('--allow-network');
  for (const name of req.approveEnv) {
    const trimmed = name.trim();
    if (trimmed) args.push('--approve-env', quoteArg(trimmed));
  }
  for (const [layer, dir] of Object.entries(req.localBases)) {
    args.push('--local-base', quoteArg(`${layer}=${dir}`));
  }
  for (const [layer, filePath] of Object.entries(req.userFiles)) {
    args.push('--user-file', quoteArg(`${layer}=${filePath}`));
  }
  for (const [layer, rel] of Object.entries(req.rawPaths)) {
    args.push('--raw-path', quoteArg(`${layer}=${rel}`));
  }
  return args.join(' ');
}

export function buildPublishCliCommand(req: StudioPublishRequest): string {
  const args = ['fusion', 'publish'];
  pushOpt(args, '--source-dir', req.sourceDir || './dist');
  pushOpt(args, '--out', req.out || './site');
  pushOpt(args, '--public-url', req.publicUrl || 'https://owner.github.io/repo/');
  pushOpt(args, '--title', req.title);
  return args.join(' ');
}
