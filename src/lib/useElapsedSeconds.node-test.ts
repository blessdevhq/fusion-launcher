import assert from 'node:assert/strict';
import { test } from 'node:test';
import { formatElapsedSeconds } from './useElapsedSeconds.ts';

test('formatElapsedSeconds formats MM:SS cleanly and clamps non-positive values', () => {
  assert.equal(formatElapsedSeconds(0), '00:00');
  assert.equal(formatElapsedSeconds(5), '00:05');
  assert.equal(formatElapsedSeconds(65), '01:05');
  assert.equal(formatElapsedSeconds(3661), '61:01');
  assert.equal(formatElapsedSeconds(-12), '00:00');
  assert.equal(formatElapsedSeconds(Number.NaN), '00:00');
});
