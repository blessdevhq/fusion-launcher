import assert from 'node:assert/strict';
import { chromium, expect } from '@playwright/test';

const url = process.env.FUSION_LAUNCHER_VISUAL_URL;
assert(url, 'Set FUSION_LAUNCHER_VISUAL_URL to a running frontend');
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  page.on('pageerror', (error) => console.error('Frontend error:', error.message));
  await page.addInitScript(() => {
    const callbacks = new Map();
    const listeners = new Map();
    let id = 0;
    const reply = (name) => ({ sourceId: name, name, url: `https://example.test/${name}.json`, gameCount: 1 });
    const queue = [];
    let sources = [];
    const calls = [];
    const push = (name) => queue.push({ action: 'addSource', params: { url: reply(name).url } });
    push('cold');
    window.__TEST_DEEP_LINK__ = {
      calls,
      trace: [],
      push(name) {
        push(name);
        for (const [eventId, listener] of listeners) {
          if (listener.event === 'fusion:deep-link') callbacks.get(listener.handler)?.({ event: listener.event, id: eventId });
        }
      }
    };
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
      transformCallback(fn) { callbacks.set(++id, fn); return id; },
      async invoke(command, args) {
        window.__TEST_DEEP_LINK__.trace.push(command);
        switch (command) {
          case 'plugin:event|listen': listeners.set(++id, args); return id;
          case 'plugin:event|unlisten': listeners.delete(args.eventId); return;
          case 'plugin:store|load': return 1;
          case 'plugin:store|get': return ['en', true];
          case 'fusion_source_list': return sources;
          case 'fusion_source_list_catalog': return [];
          case 'take_pending_deep_links': return queue.splice(0, args.limit);
          case 'fusion_source_preview': calls.push(['preview', args.url]); return reply(new URL(args.url).pathname.slice(1, -5));
          case 'fusion_source_add': {
            calls.push(['add', args.url]);
            const source = reply(new URL(args.url).pathname.slice(1, -5));
            sources = [...sources, source];
            return source;
          }
          default: throw new Error(`Unexpected IPC: ${command}`);
        }
      }
    };
  });
  await page.goto(url);
  const modal = page.getByRole('dialog');
  await expect(modal.getByText('https://example.test/cold.json', { exact: true })).toBeVisible({ timeout: 8000 }).catch(async (error) => {
    console.error('IPC trace:', await page.evaluate(() => window.__TEST_DEEP_LINK__.trace));
    throw error;
  });
  assert.deepEqual(await page.evaluate(() => window.__TEST_DEEP_LINK__.calls), []);
  await page.evaluate(() => { window.__TEST_DEEP_LINK__.push('second'); window.__TEST_DEEP_LINK__.push('third'); });
  await modal.getByTestId('deep-link-inspect').click();
  await expect(modal.getByText('cold', { exact: true }).first()).toBeVisible();
  assert.deepEqual(await page.evaluate(() => window.__TEST_DEEP_LINK__.calls), [['preview', 'https://example.test/cold.json']]);
  await modal.getByTestId('deep-link-connect').click();
  await expect(modal.getByText('https://example.test/second.json', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(modal.getByText('https://example.test/third.json', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(modal).toHaveCount(0);
  await expect(page.getByTestId('app-shell')).toBeVisible();
  await page.evaluate(() => window.__TEST_DEEP_LINK__.push('warm'));
  await expect(modal.getByText('https://example.test/warm.json', { exact: true })).toBeVisible();
  assert.deepEqual(await page.evaluate(() => window.__TEST_DEEP_LINK__.calls), [
    ['preview', 'https://example.test/cold.json'], ['add', 'https://example.test/cold.json']
  ]);
  console.log('PASS deep-link frontend: cold onboarding, preview/confirmation, FIFO, cancellation and warm link (mocked Tauri IPC)');
} finally {
  await browser.close();
}
