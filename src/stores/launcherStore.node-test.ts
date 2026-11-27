import assert from 'node:assert/strict';
import { beforeEach, describe, it } from 'node:test';
import { useLauncherStore } from './launcherStore.ts';

describe('launcher UI store', () => {
  beforeEach(() => {
    useLauncherStore.setState({ activeView: 'home', focusedItemId: null, activityEvents: [] });
  });

  it('tracks navigation view, focus, and bounded recent activity events', () => {
    const store = useLauncherStore.getState();
    store.setActiveView('library');
    store.setFocusedItemId('fusion-game:source%3A%3Ademo');
    for (let index = 0; index < 15; index += 1) {
      store.addActivityEvent({
        title: `Event ${index}`,
        detail: `detail-${index}`,
        tone: 'info',
        timestamp: `2026-11-27T10:00:${String(index).padStart(2, '0')}Z`
      });
    }

    const state = useLauncherStore.getState();
    assert.equal(state.activeView, 'library');
    assert.equal(state.focusedItemId, 'fusion-game:source%3A%3Ademo');
    assert.equal(state.activityEvents.length, 12);
    assert.equal(state.activityEvents[0].title, 'Event 14');
  });
});
