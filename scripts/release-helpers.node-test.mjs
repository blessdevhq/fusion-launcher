import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';

import { extractChangelogSection } from './extract-changelog-section.mjs';
import { verifyUpdaterBundle } from './verify-updater-signature.mjs';

function buildEphemeralMinisignFixture(artifactBytes, trustedComment = 'timestamp:1700000000\tfile:app.nsis.zip') {
  const { publicKey, privateKey } = crypto.generateKeyPairSync('ed25519');
  const spkiDer = publicKey.export({ format: 'der', type: 'spki' });
  const rawPubBytes = spkiDer.subarray(spkiDer.length - 32);
  const keyId = Buffer.from('0123456789abcdef', 'hex');

  const pubPayload = Buffer.concat([Buffer.from('Ed'), keyId, rawPubBytes]);
  const pubText = [
    `untrusted comment: minisign public key: ${keyId.toString('hex').toUpperCase()}`,
    pubPayload.toString('base64'),
  ].join('\n');
  const pubBase64 = Buffer.from(pubText, 'utf8').toString('base64');

  const prehash = crypto.createHash('blake2b512').update(artifactBytes).digest();
  const payloadSig = crypto.sign(null, prehash, privateKey);
  const sigPayload = Buffer.concat([Buffer.from('ED'), keyId, payloadSig]);
  const globalSig = crypto.sign(
    null,
    Buffer.concat([payloadSig, Buffer.from(trustedComment, 'utf8')]),
    privateKey
  );

  const sigRawText = [
    'untrusted comment: signature from tauri secret key',
    sigPayload.toString('base64'),
    `trusted comment: ${trustedComment}`,
    globalSig.toString('base64'),
  ].join('\n');
  const sigBase64 = Buffer.from(sigRawText, 'utf8').toString('base64');

  return { pubBase64, pubText, sigRawText, sigBase64 };
}

test('extractChangelogSection returns only the requested version section', () => {
  const md = [
    '# Changelog',
    '',
    '## v0.5.0-beta.2',
    '',
    '- Preview release line 1.',
    '- Preview release line 2.',
    '',
    '## v0.4.0',
    '',
    '- Legacy RetroHydra notes that must not leak.',
    '',
  ].join('\n');

  const section = extractChangelogSection(md, 'v0.5.0-beta.2');
  assert.equal(section, '- Preview release line 1.\n- Preview release line 2.');
  assert.ok(!section.includes('Legacy RetroHydra'));
  assert.throws(() => extractChangelogSection(md, 'v0.5.0-beta.1'), /not found/);
});

test('verifyUpdaterBundle validates base64 & raw minisign signatures and rejects tampering', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'fusion-sig-test-'));
  try {
    const artifactPath = path.join(dir, 'FusionLauncher_0.5.0-beta.2_x64-setup.nsis.zip');
    const bytes = Buffer.from('synthetic-nsis-zip-payload-for-signature-test');
    await writeFile(artifactPath, bytes);

    const fixture = buildEphemeralMinisignFixture(bytes);
    const latestJson = JSON.stringify({
      version: 'v0.5.0-beta.2',
      notes: '- Preview release',
      pub_date: '2026-12-01T00:00:00Z',
      platforms: {
        'windows-x86_64': {
          signature: fixture.sigBase64,
          url: 'https://github.com/blessdevhq/fusion-launcher/releases/download/v0.5.0-beta.2/FusionLauncher_0.5.0-beta.2_x64-setup.nsis.zip',
        },
      },
    });

    const verified = await verifyUpdaterBundle({
      pubkey: fixture.pubBase64,
      artifactPath,
      sigText: fixture.sigBase64,
      latestJson,
      expectedTag: 'v0.5.0-beta.2',
    });
    assert.equal(verified.alg, 'ED');

    // Also supports raw 4-line minisign text
    await verifyUpdaterBundle({
      pubkey: fixture.pubText,
      artifactPath,
      sigText: fixture.sigRawText,
    });

    // Reject wrong pubkey
    const other = buildEphemeralMinisignFixture(bytes);
    await assert.rejects(
      () =>
        verifyUpdaterBundle({
          pubkey: other.pubBase64,
          artifactPath,
          sigText: fixture.sigBase64,
        }),
      /key ID mismatch|verification failed/i
    );

    // Reject tampered trusted comment
    const tamperedSigText = fixture.sigRawText.replace('app.nsis.zip', 'evil.nsis.zip');
    await assert.rejects(
      () =>
        verifyUpdaterBundle({
          pubkey: fixture.pubBase64,
          artifactPath,
          sigText: Buffer.from(tamperedSigText, 'utf8').toString('base64'),
        }),
      /global signature verification failed/i
    );

    // Reject mismatched latest.json signature
    await assert.rejects(
      () =>
        verifyUpdaterBundle({
          pubkey: fixture.pubBase64,
          artifactPath,
          sigText: fixture.sigBase64,
          latestJson: latestJson.replace(fixture.sigBase64, 'tampered'),
          expectedTag: 'v0.5.0-beta.2',
        }),
      /signature does not match/i
    );

    // Reject 1-byte tampered artifact
    const tamperedBytes = Buffer.from(bytes);
    tamperedBytes[5] ^= 0xff;
    await writeFile(artifactPath, tamperedBytes);
    await assert.rejects(
      () =>
        verifyUpdaterBundle({
          pubkey: fixture.pubBase64,
          artifactPath,
          sigText: fixture.sigBase64,
        }),
      /payload signature verification failed/i
    );
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});
