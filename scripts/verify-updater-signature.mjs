import crypto from 'node:crypto';
import { createReadStream } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

const ED25519_SPKI_PREFIX = Buffer.from('302a300506032b6570032100', 'hex');

function unwrapMinisignText(raw, label) {
  const trimmed = String(raw ?? '').trim();
  if (!trimmed) {
    throw new Error(`${label} is empty.`);
  }
  if (trimmed.includes('\n') || trimmed.startsWith('untrusted comment:')) {
    return trimmed;
  }
  const decoded = Buffer.from(trimmed, 'base64').toString('utf8').trim();
  if (!decoded.startsWith('untrusted comment:')) {
    throw new Error(`${label} does not decode to a valid minisign block.`);
  }
  return decoded;
}

export function parseMinisignPublicKey(rawPubkey) {
  const text = unwrapMinisignText(rawPubkey, 'Minisign public key');
  const lines = text.replace(/\r\n/g, '\n').split('\n').map((l) => l.trim()).filter(Boolean);
  if (lines.length < 2 || !lines[0].startsWith('untrusted comment:')) {
    throw new Error('Invalid minisign public key format.');
  }
  const payload = Buffer.from(lines[1], 'base64');
  // 2 bytes alg ("Ed") + 8 bytes keyId + 32 bytes Ed25519 public key = 42 bytes
  if (payload.length !== 42 || payload.subarray(0, 2).toString('ascii') !== 'Ed') {
    throw new Error('Unsupported or malformed minisign public key payload.');
  }
  const keyId = payload.subarray(2, 10);
  const keyBytes = payload.subarray(10, 42);
  const publicKey = crypto.createPublicKey({
    key: Buffer.concat([ED25519_SPKI_PREFIX, keyBytes]),
    format: 'der',
    type: 'spki',
  });
  return { keyId, keyBytes, publicKey };
}

export function parseMinisignSignature(rawSig) {
  const text = unwrapMinisignText(rawSig, 'Minisign signature');
  const lines = text.replace(/\r\n/g, '\n').split('\n').map((l) => l.trimEnd());
  if (
    lines.length < 4 ||
    !lines[0].startsWith('untrusted comment:') ||
    !lines[2].startsWith('trusted comment: ')
  ) {
    throw new Error('Invalid minisign signature format.');
  }
  const sigPayload = Buffer.from(lines[1].trim(), 'base64');
  if (sigPayload.length !== 74) {
    throw new Error(`Invalid minisign signature length: ${sigPayload.length}`);
  }
  const alg = sigPayload.subarray(0, 2).toString('ascii');
  if (alg !== 'ED' && alg !== 'Ed') {
    throw new Error(`Unsupported minisign signature algorithm: ${alg}`);
  }
  const keyId = sigPayload.subarray(2, 10);
  const signature = sigPayload.subarray(10, 74);
  const trustedComment = lines[2].slice('trusted comment: '.length);
  const globalSignature = Buffer.from(lines[3].trim(), 'base64');
  if (globalSignature.length !== 64) {
    throw new Error(`Invalid minisign global signature length: ${globalSignature.length}`);
  }
  return { alg, keyId, signature, trustedComment, globalSignature };
}

async function hashFileBlake2b512(filePath) {
  return new Promise((resolve, reject) => {
    const hash = crypto.createHash('blake2b512');
    const stream = createReadStream(filePath);
    stream.on('data', (chunk) => hash.update(chunk));
    stream.on('error', reject);
    stream.on('end', () => resolve(hash.digest()));
  });
}

export async function verifyMinisignFile({ pubkey, artifactPath, sigText }) {
  const parsedKey = parseMinisignPublicKey(pubkey);
  const parsedSig = parseMinisignSignature(sigText);

  if (!parsedKey.keyId.equals(parsedSig.keyId)) {
    throw new Error(
      `Minisign key ID mismatch: pubkey=${parsedKey.keyId.toString('hex')} sig=${parsedSig.keyId.toString('hex')}`
    );
  }

  let messageBytes;
  if (parsedSig.alg === 'ED') {
    messageBytes = await hashFileBlake2b512(artifactPath);
  } else {
    messageBytes = await readFile(artifactPath);
  }

  const payloadValid = crypto.verify(null, messageBytes, parsedKey.publicKey, parsedSig.signature);
  if (!payloadValid) {
    throw new Error('Minisign artifact payload signature verification failed.');
  }

  const globalInput = Buffer.concat([
    parsedSig.signature,
    Buffer.from(parsedSig.trustedComment, 'utf8'),
  ]);
  const globalValid = crypto.verify(null, globalInput, parsedKey.publicKey, parsedSig.globalSignature);
  if (!globalValid) {
    throw new Error('Minisign trusted-comment global signature verification failed.');
  }

  // Negative tamper self-check: flipping 1 bit must be rejected.
  const tampered = Buffer.from(messageBytes);
  tampered[0] ^= 0x01;
  if (crypto.verify(null, tampered, parsedKey.publicKey, parsedSig.signature)) {
    throw new Error('Negative tamper check unexpectedly verified.');
  }

  return {
    alg: parsedSig.alg,
    keyIdHex: parsedKey.keyId.toString('hex'),
    trustedComment: parsedSig.trustedComment,
  };
}

export async function verifyUpdaterBundle({
  pubkey,
  artifactPath,
  sigText,
  latestJson,
  expectedTag,
  platformKey = 'windows-x86_64',
}) {
  const sigResult = await verifyMinisignFile({ pubkey, artifactPath, sigText });

  if (latestJson !== undefined) {
    const parsedLatest = typeof latestJson === 'string' ? JSON.parse(latestJson) : latestJson;
    if (expectedTag && parsedLatest.version !== expectedTag) {
      throw new Error(`latest.json version mismatch: expected ${expectedTag}, got ${parsedLatest.version}`);
    }
    const platform = parsedLatest?.platforms?.[platformKey];
    if (!platform) {
      throw new Error(`latest.json missing platform entry: ${platformKey}`);
    }
    if (String(platform.signature ?? '').trim() !== String(sigText).trim()) {
      throw new Error('latest.json signature does not match .sig file.');
    }
    if (expectedTag) {
      const version = expectedTag.replace(/^v/, '');
      const expectedUrl = `https://github.com/blessdevhq/fusion-launcher/releases/download/${expectedTag}/FusionLauncher_${version}_x64-setup.nsis.zip`;
      if (platform.url !== expectedUrl) {
        throw new Error(`latest.json URL mismatch: expected ${expectedUrl}, got ${platform.url}`);
      }
    }
  }

  return sigResult;
}

function parseArgs(argv) {
  const args = {};
  const flags = new Set(['--pubkey', '--tauri-conf', '--artifact', '--sig', '--latest-json', '--expected-tag']);
  for (let i = 0; i < argv.length; i += 1) {
    const flag = argv[i];
    if (!flags.has(flag)) throw new Error(`Unknown argument: ${flag}`);
    const value = argv[i + 1];
    if (!value) throw new Error(`Missing value for ${flag}`);
    args[flag.slice(2)] = value;
    i += 1;
  }
  return args;
}

async function runCli() {
  const args = parseArgs(process.argv.slice(2));
  if (!args.artifact || !args.sig || (!args.pubkey && !args['tauri-conf'])) {
    throw new Error(
      'Usage: node scripts/verify-updater-signature.mjs (--pubkey <b64> | --tauri-conf <path>) --artifact <zip> --sig <sig> [--latest-json <path> --expected-tag <tag>]'
    );
  }

  let pubkey = args.pubkey;
  if (!pubkey) {
    const conf = JSON.parse(await readFile(args['tauri-conf'], 'utf8'));
    pubkey = conf?.plugins?.updater?.pubkey;
    if (!pubkey) {
      throw new Error(`plugins.updater.pubkey missing in ${args['tauri-conf']}`);
    }
  }

  const sigText = await readFile(args.sig, 'utf8');
  const latestJson = args['latest-json'] ? await readFile(args['latest-json'], 'utf8') : undefined;
  const result = await verifyUpdaterBundle({
    pubkey,
    artifactPath: args.artifact,
    sigText,
    latestJson,
    expectedTag: args['expected-tag'],
  });
  console.log(`PASS updater signature verified (alg=${result.alg}, keyId=${result.keyIdHex})`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await runCli();
}
