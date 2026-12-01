import { create } from 'zustand';
import { DEFAULT_SETTINGS, type AppSettings } from '../lib/settings.ts';

export type LauncherView = 'home' | 'library' | 'downloads' | 'studio';

export interface ActivityEvent {
  id: string;
  title: string;
  detail: string;
  timestamp: string;
  gameId?: string;
  tone: 'info' | 'success' | 'warning' | 'error';
}

interface LauncherState {
  settings: AppSettings;
  activeView: LauncherView;
  focusedItemId: string | null;
  activityEvents: ActivityEvent[];
  setSettings: (settings: AppSettings) => void;
  setActiveView: (view: LauncherView) => void;
  setFocusedItemId: (focusedItemId: string | null) => void;
  addActivityEvent: (event: Omit<ActivityEvent, 'id' | 'timestamp'> & { timestamp?: string }) => void;
}

export const useLauncherStore = create<LauncherState>((set) => ({
  settings: DEFAULT_SETTINGS,
  activeView: 'home',
  focusedItemId: null,
  activityEvents: [],
  setSettings: (settings) => set({ settings }),
  setActiveView: (activeView) => set({ activeView }),
  setFocusedItemId: (focusedItemId) => set({ focusedItemId }),
  addActivityEvent: (event) => set((state) => ({
    activityEvents: prependActivity(state.activityEvents, event)
  }))
}));

function prependActivity(
  events: ActivityEvent[],
  event: Omit<ActivityEvent, 'id' | 'timestamp'> & { timestamp?: string }
) {
  const timestamp = event.timestamp ?? new Date().toISOString();
  return [
    {
      ...event,
      id: `${timestamp}:${event.title}:${event.gameId ?? event.detail}`,
      timestamp
    },
    ...events
  ].slice(0, 12);
}
