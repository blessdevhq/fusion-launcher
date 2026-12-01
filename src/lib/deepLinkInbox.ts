import { listen } from '@tauri-apps/api/event';
import { create } from 'zustand';
import { api } from './api.ts';
import { isTauriRuntime } from './runtime.ts';
import type { DeepLinkAction } from '../types/app.ts';

type InboxEntry = { id: number; link: DeepLinkAction };
export const useDeepLinkInbox = create<{ queue: InboxEntry[]; error: string | null }>(() => ({ queue: [], error: null }));
let registration: Promise<unknown> | undefined;
let reads = Promise.resolve();
let sequence = 0;

export function dismissDeepLink(id: number) {
  useDeepLinkInbox.setState(({ queue }) => ({ queue: queue.filter((entry) => entry.id !== id) }));
  drain();
}

function report(error: unknown) {
  useDeepLinkInbox.setState({ error: error instanceof Error ? error.message : String(error) });
}

function drain() {
  reads = reads.then(async () => {
    const available = 32 - useDeepLinkInbox.getState().queue.length;
    if (available <= 0) return;
    const batch = await api.takePendingDeepLinks(available);
    const entries = batch.map((link) => ({ id: ++sequence, link }));
    useDeepLinkInbox.setState(({ queue }) => ({ queue: [...queue, ...entries], error: null }));
  }).catch(report);
}

export function startDeepLinkInbox() {
  if (!isTauriRuntime() || registration) return;
  // One listener for the webview lifetime, not one per React mount. Keep
  // already-drained links across hydration, onboarding and dashboard remounts.
  registration = listen('fusion:deep-link', drain).then(drain, (error) => {
    registration = undefined;
    report(error);
  });
}
