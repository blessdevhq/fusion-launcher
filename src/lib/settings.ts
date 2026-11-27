import { Store } from '@tauri-apps/plugin-store';
import { DEFAULT_LOCALE, normalizeLocale, type Locale } from './i18n.ts';
import { isPreviewRuntime, isTauriRuntime, requireDesktopBridge } from './runtime.ts';

const SETTINGS_FILE = 'settings.json';
const LANGUAGE_KEY = 'language';
const PREVIEW_SETTINGS_KEY = 'fusion-launcher.preview.settings';

export interface AppSettings {
  language: Locale;
}

export const DEFAULT_SETTINGS: AppSettings = {
  language: DEFAULT_LOCALE
};

let settingsStore: Promise<Store> | null = null;
let previewSettings: AppSettings = DEFAULT_SETTINGS;

function getSettingsStore() {
  settingsStore ??= Store.load(SETTINGS_FILE, {
    defaults: {
      [LANGUAGE_KEY]: DEFAULT_SETTINGS.language
    },
    autoSave: true
  });

  return settingsStore;
}

export async function loadSettings(): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    if (isPreviewRuntime()) {
      return loadPreviewSettings();
    }
    return requireDesktopBridge('Loading settings');
  }

  const store = await getSettingsStore();
  return {
    language: normalizeLocale(await store.get<unknown>(LANGUAGE_KEY))
  };
}

export async function saveSettings(settings: AppSettings): Promise<AppSettings> {
  const normalizedSettings = normalizeSettings(settings);

  if (!isTauriRuntime()) {
    if (isPreviewRuntime()) {
      return savePreviewSettings(normalizedSettings);
    }
    return requireDesktopBridge('Saving settings');
  }

  const store = await getSettingsStore();
  await store.set(LANGUAGE_KEY, normalizedSettings.language);
  await store.save();
  return normalizedSettings;
}

export function normalizeSettings(settings: Partial<AppSettings>): AppSettings {
  return {
    language: normalizeLocale(settings.language)
  };
}

function loadPreviewSettings(): AppSettings {
  if (typeof window === 'undefined') return previewSettings;

  try {
    const raw = window.localStorage.getItem(PREVIEW_SETTINGS_KEY);
    if (!raw) return previewSettings;
    previewSettings = normalizeSettings(JSON.parse(raw) as Partial<AppSettings>);
  } catch {
    previewSettings = DEFAULT_SETTINGS;
  }

  return previewSettings;
}

function savePreviewSettings(settings: AppSettings): AppSettings {
  previewSettings = normalizeSettings(settings);
  if (typeof window !== 'undefined') {
    window.localStorage.setItem(PREVIEW_SETTINGS_KEY, JSON.stringify(previewSettings));
  }
  return previewSettings;
}
