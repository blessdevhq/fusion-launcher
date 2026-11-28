import assert from 'node:assert/strict';
import { test } from 'node:test';
import { publishDrawerProgressPercent, studioStepProgressPercent } from './studioProgress.ts';

test('studioStepProgressPercent progresses monotonically across steps and finishes at 100', () => {
  const s1 = studioStepProgressPercent(1, 4, 'preparing');
  const s2 = studioStepProgressPercent(2, 4, 'packing');
  const s3 = studioStepProgressPercent(3, 4, 'verifying');
  const s4 = studioStepProgressPercent(4, 4, 'publishing');
  const done = studioStepProgressPercent(4, 4, 'completed');

  assert.ok(s1 >= 8 && s1 < s2);
  assert.ok(s2 < s3);
  assert.ok(s3 < s4 && s4 <= 96);
  assert.equal(done, 100);
});

test('publishDrawerProgressPercent transitions monotonically across publish and deploy phases', () => {
  const initial = publishDrawerProgressPercent('deploy', null);
  const pack = publishDrawerProgressPercent('deploy', {
    operation: 'publish_project',
    stage: 'packing',
    stepIndex: 2,
    totalSteps: 4
  });
  const pubDone = publishDrawerProgressPercent('deploy', {
    operation: 'publish_project',
    stage: 'completed',
    stepIndex: 4,
    totalSteps: 4
  });
  const push = publishDrawerProgressPercent('deploy', {
    operation: 'deploy_github_pages',
    stage: 'pushing',
    stepIndex: 3,
    totalSteps: 4
  });
  const final = publishDrawerProgressPercent('deploy', {
    operation: 'deploy_github_pages',
    stage: 'completed',
    stepIndex: 4,
    totalSteps: 4
  });

  assert.ok(initial < pack && pack < pubDone);
  assert.equal(pubDone, 55);
  assert.ok(pubDone < push && push < final);
  assert.equal(final, 100);
});
