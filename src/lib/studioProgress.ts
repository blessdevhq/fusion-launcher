export interface StudioStepProgressLike {
  operation: string;
  stage: string;
  stepIndex: number;
  totalSteps: number;
}

export function studioStepProgressPercent(
  stepIndex: number,
  totalSteps: number,
  stage?: string
): number {
  if (stage === 'completed') return 100;
  if (!Number.isFinite(stepIndex) || !Number.isFinite(totalSteps) || totalSteps <= 0) {
    return 12;
  }
  const safeStep = Math.max(1, Math.min(totalSteps, stepIndex));
  const raw = Math.round(((safeStep - 0.35) / totalSteps) * 100);
  return Math.max(8, Math.min(96, raw));
}

export function publishDrawerProgressPercent(
  mode: 'build' | 'deploy',
  event: StudioStepProgressLike | null
): number {
  if (!event) {
    return mode === 'deploy' ? 6 : 10;
  }
  const stepPct = studioStepProgressPercent(event.stepIndex, event.totalSteps, event.stage);
  if (mode === 'build') {
    return stepPct;
  }
  if (event.operation === 'publish_project') {
    return Math.round((stepPct / 100) * 55);
  }
  if (event.operation === 'deploy_github_pages') {
    return Math.min(100, Math.round(55 + (stepPct / 100) * 45));
  }
  return stepPct;
}
