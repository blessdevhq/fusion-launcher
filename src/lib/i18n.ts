import type { UpdateCheckError } from '@/types/app';
import { enStudioText, ruStudioText } from './studioText.ts';

export const LOCALES = ['en', 'ru'] as const;
export type Locale = (typeof LOCALES)[number];

export const DEFAULT_LOCALE: Locale = 'en';

export function isLocale(value: unknown): value is Locale {
  return value === 'en' || value === 'ru';
}

export function normalizeLocale(value: unknown): Locale {
  return isLocale(value) ? value : DEFAULT_LOCALE;
}

export const en = {
  studio: enStudioText,
  language: {
    label: 'Language',
    description: 'Choose the interface language. Source catalog text stays as the publisher provides it.',
    options: {
      en: 'English',
      ru: 'Русский'
    }
  },
  common: {
    close: 'Close',
    save: 'Save',
    loading: 'Loading',
    unknown: 'unknown',
    yes: 'Yes',
    no: 'No',
    notRun: 'Not run',
    details: 'Details',
    retry: 'Retry',
    check: 'Check',
    connect: 'Connect',
    remove: 'Remove',
    refresh: 'Refresh',
    import: 'Import',
    download: 'Download',
    install: 'Install',
    ready: 'Ready',
    missing: 'Missing',
    browse: 'Browse',
    select: 'Select',
    version: 'Version',
    hash: 'Hash',
    team: 'Publisher',
    license: 'License',
    packages: 'Packages',
    sources: 'Sources',
    updated: 'Updated',
    published: 'Published'
  },
  brand: {
    tagline: 'Layered builds, modpacks & ports. One open Windows launcher.',
    demoCopy: 'Connect open Fusion Sources to install layered packages and run verified builds locally.'
  },
  actions: {
    Play: 'Play',
    Launch: 'Launch',
    Retry: 'Retry',
    Resume: 'Resume',
    Details: 'Details',
    Install: 'Install'
  },
  statusLabels: {
    'Ready to Play': 'Ready to play',
    'Update Available': 'Update available',
    'Missing Requirements': 'Needs setup',
    'Download Error': 'Operation error',
    Interrupted: 'Interrupted',
    Paused: 'Paused',
    Cancelling: 'Cancelling',
    Downloading: 'Installing',
    Installing: 'Installing',
    Installed: 'Installed',
    Cancelled: 'Cancelled',
    'Not Installed': 'Not installed',
    TrustRequired: 'Trust required',
    Ready: 'Ready'
  },
  shortStatusLabels: {
    'Missing Requirements': 'Set up',
    'Ready to Play': 'Ready',
    'Not Installed': 'New',
    TrustRequired: 'Trust',
    Ready: 'Ready'
  },
  settings: {
    title: 'Settings',
    description: 'Sources, CAS storage, diagnostics, and Windows updates.',
    unsaved: 'Unsaved',
    unsavedBadge: 'Unsaved',
    footerDirty: 'Changes are local until you save.',
    footerClean: 'No unsaved changes.',
    closeTitle: 'Close settings',
    sections: {
      general: 'General',
      sources: 'Sources',
      storage: 'Storage',
      diagnostics: 'Diagnostics',
      updates: 'Updates'
    },
    readiness: {
      title: 'Overview',
      sources: 'Sources',
      packages: 'Packages',
      unsaved: 'Unsaved'
    },
    statusChip: {
      ready: 'Ready',
      missing: 'Not set',
      notSet: 'Not set',
      unsaved: 'Unsaved',
      saved: 'Saved',
      invalid: 'Invalid'
    },
    messages: {
      loadDetailsError: (error: unknown) => `Failed to load settings details: ${error}`,
      saveSuccess: 'Settings saved.',
      saveError: (error: unknown) => `Failed to save settings: ${error}`
    },
    general: {
      sources: 'Sources',
      packages: 'Packages',
      downloads: 'Operations',
      health: 'Health',
      update: 'Update',
      launcherSetup: 'Launcher setup',
      copy: 'Manage Fusion Source endpoints, CAS library paths, runtime health diagnostics, and Windows updates in one window.',
      dirty: 'There are unsaved changes. Save them to apply storage or language updates.',
      synced: (mode: string) => `Settings are synced. Mode: ${mode}.`
    },
    sourcesPanel: {
      title: 'Fusion Sources (v1.0)',
      copy: 'Connect an HTTPS Fusion Source index URL or add a local release directory. Ed25519 signatures and BLAKE3 digests are verified locally.',
      addTitle: 'Add a Fusion Source',
      addCopy: 'Paste a Fusion Source HTTPS URL or choose a local release folder. Nothing heavy installs until you open a package and provide required base files.',
      placeholder: 'https://example.com/index.json',
      addButton: 'Add source',
      adding: 'Adding source...',
      added: 'Source connected. Packages are now in your library.',
      connected: 'Connected sources',
      empty: 'No Fusion Sources connected yet.'
    },
    storage: {
      title: 'CAS & Workspace Storage',
      copy: 'Choose the root library folder for the immutable BLAKE3 Content-Addressed Store, isolated workspaces, and persistent save snapshots.',
      libraryFolder: 'Library folder',
      casObjects: 'CAS objects (.fusion-source/cas)',
      workspaces: 'Workspaces (.fusion-source/workspaces)',
      persistence: 'Saves & user data (.fusion-source/persistence)',
      browse: 'Browse',
      appData: 'App data',
      logs: 'Logs'
    },
    diagnostics: {
      title: 'Diagnostics',
      copy: 'Check connected Fusion Sources, installed package workspaces, and CAS storage health.',
      run: 'Run',
      copyReport: 'Copy report',
      openLogs: 'Open logs',
      notRun: 'Run diagnostics to inspect connected sources, installed workspaces, and CAS storage.',
      groups: {
        sources: 'Sources',
        installations: 'Installed packages',
        storage: 'CAS & Storage'
      }
    },
    updates: {
      title: 'Updates',
      copy: 'Check updates for Fusion Launcher on Windows through GitHub Releases.',
      panelTitle: 'Update check',
      panelCopy: 'Signed Windows public beta updates through GitHub Releases.',
      checkIdle: 'Check for updates when convenient.',
      checking: 'Checking GitHub Releases...',
      installing: 'Downloading and installing the update...',
      upToDate: (version?: string | null) => `Fusion Launcher is up to date${version ? ` (${version})` : ''}.`,
      available: (version?: string | null) => `Version ${version ?? 'unknown'} is available`,
      installNow: 'Update now',
      retry: 'Retry',
      check: 'Check'
    },
    updatePhase: {
      idle: 'Idle',
      checking: 'Checking',
      installing: 'Installing',
      'up-to-date': 'Up to date',
      available: 'Available',
      error: 'Error'
    },
    updateErrors: {
      endpointUnreachable: 'Could not reach the update server.',
      signatureInvalid: 'Could not verify the update signature.',
      parseError: (message?: string) => message ? `Update metadata is invalid: ${message}` : 'Update metadata is invalid.',
      fallback: 'Could not check for updates.'
    },
    healthStatus: {
      ready: 'ready',
      missing: 'missing',
      error: 'error',
      corrupt: 'corrupt'
    },
    emptyHealth: 'No records yet.'
  },
  dashboard: {
    filters: {
      all: 'All packages',
      ready: 'Ready to launch',
      installed: 'Installed',
      downloading: 'Active ops',
      missing: 'Needs setup'
    },
    sorts: {
      title: 'By title',
      status: 'By status',
      platform: 'By target',
      source: 'By source'
    },
    topbar: {
      searchAria: 'Search builds, modpacks, and packages',
      searchPlaceholder: 'Search builds, mods, packages...',
      clearSearch: 'Clear search',
      searchResults: 'Search results',
      searchNoResults: 'No packages found',
      searchViewAll: (count: number) => `View all ${count} results in library`,
      refreshTitle: 'Refresh',
      settingsTitle: 'Open settings',
      notificationsTitle: 'Open activity center',
      notifications: {
        title: 'Activity center',
        subtitle: 'Launcher updates and recent activity',
        updateTitle: 'Launcher update',
        activityTitle: 'Recent activity',
        empty: 'No activity yet.',
        unread: 'Unread activity',
        availableBadge: 'Update ready',
        releaseNotes: 'Release notes',
        updateIdle: 'Open this panel to check for launcher updates.'
      }
    },
    messages: {
      sourceChecked: 'Source checked',
      sourceConnected: 'Source connected',
      diagnosticsCopied: 'Diagnostics copied',
      downloadCompleted: 'Install completed',
      launchSent: 'Launch started'
    },
    rails: {
      exploreLibrary: 'Explore library',
      downloads: 'Operations',
      needsSetup: 'Needs setup',
      recentlyAdded: 'Recently added'
    },
    library: {
      eyebrow: 'Library',
      title: 'All packages',
      description: (visible: number, total: number) => `${visible} visible / ${total} total`,
      searchPlaceholder: 'Search library',
      clearSearch: 'Clear search',
      sortAria: 'Library sort',
      empty: 'No packages match the selected filters.'
    },
    downloads: {
      eyebrow: 'Operations',
      title: 'Operations center',
      activeDescription: (count: number) => `Active install or restore / ${count} operations`,
      idleDescription: (count: number) => `Queue ready / ${count} operations`,
      active: 'Active',
      paused: 'Cancelled',
      errors: 'Errors',
      downloaded: 'Processed',
      empty: 'No active or recent operations. Open any package in Library to install or restore saves.'
    }
  },
  shell: {
    nav: {
      home: 'Home',
      library: 'Library',
      downloads: 'Operations',
      studio: 'Studio',
      settings: 'Settings'
    },
    stats: {
      sources: 'Sources',
      activeDownloads: 'Active operations'
    },
    hints: {
      select: 'Select',
      back: 'Back',
      details: 'Details',
      open: 'Open',
      home: 'Home',
      filters: 'Filters',
      action: 'Action',
      retry: 'Retry'
    },
    hero: {
      emptyTitle: 'Library is empty',
      emptyCopy: 'Open Settings to connect a Fusion Source URL or local release folder.',
      openSettings: 'Open settings',
      status: 'Status',
      source: 'Source',
      progress: 'Progress',
      detailsTitle: 'Details'
    },
    collections: {
      title: 'Collections',
      all: 'All packages',
      ready: 'Ready to launch',
      downloads: 'Operations',
      missing: 'Needs setup',
      count: (count: number) => `${count} ${count === 1 ? 'package' : 'packages'}`
    }
  },
  onboarding: {
    firstRun: 'First run',
    title: 'Connect your first Fusion Source',
    copy: 'Fusion Launcher manages layered builds, modpacks, and ports via the open Fusion Source v1.0 standard. No commercial assets are bundled.',
    stepperLabel: 'First run setup steps',
    continue: 'Continue',
    steps: {
      welcome: 'Welcome',
      source: 'Source',
      ready: 'Ready'
    },
    stepDetails: {
      welcome: 'Language and architecture overview',
      source: 'Connect an HTTPS URL or local release',
      ready: 'Verify catalog and enter launcher'
    },
    welcome: {
      title: 'Non-destructive layered installs on Windows',
      copy: 'Choose your language first. Next, connect a Fusion Source URL or local folder — your existing base files stay untouched while CAS workspaces and saves stay isolated.'
    },
    sourceStep: {
      title: 'Connect a Fusion Source',
      copy: 'Paste a Fusion Source HTTPS URL or browse to a local release directory containing an index.json.',
      connected: (count: number) => `Source connected · ${count} packages found`,
      notConnected: 'Connect a Fusion Source before continuing.'
    },
    readyStep: {
      title: 'Launcher is ready',
      copy: 'Your first Fusion Source is connected. CAS storage, diagnostics, updates, and additional sources remain available in Settings.',
      catalog: 'Catalog',
      sourceReady: 'Fusion Source index is connected.',
      catalogReady: 'Catalog packages are ready to browse.',
      catalogMissing: 'The connected source currently lists zero packages.',
      fixSource: 'Back to Source',
      openLauncher: 'Open launcher'
    },
    setup: {
      source: 'Source'
    }
  },
  deepLinkModal: {
    connectSourceTitle: 'Connect External Fusion Source',
    stepIndicator: (step: number, total: number) => `Step ${step}/${total}`,
    connectSourceDesc: 'An external link requested adding a Fusion Source. Verify the target host before inspecting its index.',
    targetHost: 'Target Host',
    fullResource: 'Full HTTPS Resource',
    cancel: 'Cancel',
    back: 'Back',
    inspectManifest: 'Inspect Source',
    inspectCooldown: 'Inspect in 1.5s...',
    fetching: 'Fetching...',
    confirmProceed: 'Confirm & Connect',
    confirmCooldown: 'Confirming in 1.5s...',
    processing: 'Connecting...'
  }
} as const;

type DeepWiden<T> =
  T extends (...args: infer Args) => infer Return
    ? (...args: Args) => Return
    : T extends string
      ? string
      : T extends object
        ? { [Key in keyof T]: DeepWiden<T[Key]> }
        : T;

export type UiText = DeepWiden<typeof en>;

export const ru: UiText = {
  studio: ruStudioText,
  language: {
    label: 'Язык',
    description: 'Выбери язык интерфейса. Названия и описания пакетов остаются такими, какими их отдаёт источник.',
    options: {
      en: 'English',
      ru: 'Русский'
    }
  },
  common: {
    close: 'Закрыть',
    save: 'Сохранить',
    loading: 'Загрузка',
    unknown: 'unknown',
    yes: 'Да',
    no: 'Нет',
    notRun: 'Не запускалась',
    details: 'Детали',
    retry: 'Повторить',
    check: 'Проверить',
    connect: 'Подключить',
    remove: 'Удалить',
    refresh: 'Обновить',
    import: 'Импорт',
    download: 'Скачать',
    install: 'Установить',
    ready: 'Готово',
    missing: 'Не задано',
    browse: 'Выбрать',
    select: 'Выбрать',
    version: 'Версия',
    hash: 'Хеш',
    team: 'Издатель',
    license: 'Лицензия',
    packages: 'Пакеты',
    sources: 'Источники',
    updated: 'Обновлено',
    published: 'Опубликовано'
  },
  brand: {
    tagline: 'Сборки, модпаки и ПК-порты. Один открытый лаунчер для Windows.',
    demoCopy: 'Подключай открытые источники Fusion, чтобы устанавливать слоёные сборки и запускать проверенные пакеты локально.'
  },
  actions: {
    Play: 'Играть',
    Launch: 'Запуск',
    Retry: 'Повторить',
    Resume: 'Продолжить',
    Details: 'Детали',
    Install: 'Установить'
  },
  statusLabels: {
    'Ready to Play': 'Готово к запуску',
    'Update Available': 'Доступно обновление',
    'Missing Requirements': 'Нужна настройка',
    'Download Error': 'Ошибка операции',
    Interrupted: 'Прервано',
    Paused: 'Пауза',
    Cancelling: 'Отмена',
    Downloading: 'Установка',
    Installing: 'Установка',
    Installed: 'Установлено',
    Cancelled: 'Отменено',
    'Not Installed': 'Не установлено',
    TrustRequired: 'Нужно доверие',
    Ready: 'Готово'
  },
  shortStatusLabels: {
    'Missing Requirements': 'Настроить',
    'Ready to Play': 'Готово',
    'Not Installed': 'Новое',
    TrustRequired: 'Доверие',
    Ready: 'Готово'
  },
  settings: {
    title: 'Настройки',
    description: 'Источники, CAS-хранилище, диагностика и обновления.',
    unsaved: 'Не сохранено',
    unsavedBadge: 'Не сохранено',
    footerDirty: 'Изменения локальные до сохранения.',
    footerClean: 'Нет несохраненных изменений.',
    closeTitle: 'Закрыть настройки',
    sections: {
      general: 'Основные',
      sources: 'Источники',
      storage: 'Хранилище',
      diagnostics: 'Диагностика',
      updates: 'Обновления'
    },
    readiness: {
      title: 'Сводка',
      sources: 'Источники',
      packages: 'Пакеты',
      unsaved: 'Не сохранено'
    },
    statusChip: {
      ready: 'Готово',
      missing: 'Не задано',
      notSet: 'Не задано',
      unsaved: 'Не сохранено',
      saved: 'Сохранено',
      invalid: 'Некорректно'
    },
    messages: {
      loadDetailsError: (error: unknown) => `Не удалось загрузить детали настроек: ${error}`,
      saveSuccess: 'Настройки сохранены.',
      saveError: (error: unknown) => `Не удалось сохранить настройки: ${error}`
    },
    general: {
      sources: 'Источники',
      packages: 'Пакеты',
      downloads: 'Операции',
      health: 'Проверка',
      update: 'Обновление',
      launcherSetup: 'Настройка лаунчера',
      copy: 'Все ключевые параметры в одном окне: адреса Fusion Source, пути CAS-хранилища, диагностика и обновления Windows.',
      dirty: 'Есть несохранённые изменения. Сохрани их, чтобы применить новый путь библиотеки или язык.',
      synced: (mode: string) => `Настройки синхронизированы. Режим: ${mode}.`
    },
    sourcesPanel: {
      title: 'Источники Fusion (v1.0)',
      copy: 'Подключи HTTPS-ссылку на Fusion Source или укажи локальную папку с релизом. Подписи Ed25519 и хеши BLAKE3 проверяются локально.',
      addTitle: 'Добавить источник Fusion',
      addCopy: 'Вставь HTTPS URL индекса или выбери локальную папку. Тяжёлые данные не качаются до тех пор, пока ты не откроешь пакет и не укажешь свои файлы.',
      placeholder: 'https://example.com/index.json',
      addButton: 'Добавить источник',
      adding: 'Подключаем источник...',
      added: 'Источник подключён. Пакеты появились в библиотеке.',
      connected: 'Подключённые источники',
      empty: 'Источники Fusion пока не подключены.'
    },
    storage: {
      title: 'CAS и рабочие папки',
      copy: 'Выбери корневую папку библиотеки для неизменяемого BLAKE3 CAS-хранилища, изолированных workspace-сборок и снимков сохранений.',
      libraryFolder: 'Папка библиотеки',
      casObjects: 'CAS-объекты (.fusion-source/cas)',
      workspaces: 'Рабочие сборки (.fusion-source/workspaces)',
      persistence: 'Сохранения и данные (.fusion-source/persistence)',
      browse: 'Обзор',
      appData: 'Данные приложения',
      logs: 'Логи'
    },
    diagnostics: {
      title: 'Диагностика',
      copy: 'Проверка подключённых источников Fusion, установленных сборок и состояния CAS-хранилища.',
      run: 'Запустить',
      copyReport: 'Копировать отчёт',
      openLogs: 'Открыть логи',
      notRun: 'Запусти диагностику, чтобы проверить источники, установленные пакеты и CAS-хранилище.',
      groups: {
        sources: 'Источники',
        installations: 'Установленные пакеты',
        storage: 'CAS и хранилище'
      }
    },
    updates: {
      title: 'Обновления',
      copy: 'Проверка обновлений Fusion Launcher для Windows через GitHub Releases.',
      panelTitle: 'Проверка обновлений',
      panelCopy: 'Подписанные обновления Windows-версии через GitHub Releases.',
      checkIdle: 'Проверь обновления, когда будет удобно.',
      checking: 'Проверяем GitHub Releases...',
      installing: 'Скачиваем и устанавливаем обновление...',
      upToDate: (version?: string | null) => `Fusion Launcher актуален${version ? ` (${version})` : ''}.`,
      available: (version?: string | null) => `Доступна версия ${version ?? 'unknown'}`,
      installNow: 'Обновить сейчас',
      retry: 'Повторить',
      check: 'Проверить'
    },
    updatePhase: {
      idle: 'Ожидание',
      checking: 'Проверка',
      installing: 'Установка',
      'up-to-date': 'Актуально',
      available: 'Доступно',
      error: 'Ошибка'
    },
    updateErrors: {
      endpointUnreachable: 'Не удалось связаться с сервером обновлений.',
      signatureInvalid: 'Не удалось проверить подпись обновления.',
      parseError: (message?: string) => message ? `Метаданные обновления некорректны: ${message}` : 'Метаданные обновления некорректны.',
      fallback: 'Не удалось проверить обновления.'
    },
    healthStatus: {
      ready: 'готово',
      missing: 'не найдено',
      error: 'ошибка',
      corrupt: 'повреждено'
    },
    emptyHealth: 'Записей пока нет.'
  },
  dashboard: {
    filters: {
      all: 'Все пакеты',
      ready: 'Готово к запуску',
      installed: 'Установленные',
      downloading: 'Активные операции',
      missing: 'Нужна настройка'
    },
    sorts: {
      title: 'По названию',
      status: 'По статусу',
      platform: 'По типу',
      source: 'По источнику'
    },
    topbar: {
      searchAria: 'Поиск сборок, модпаков и пакетов',
      searchPlaceholder: 'Поиск сборок, модов, пакетов...',
      clearSearch: 'Очистить поиск',
      searchResults: 'Результаты поиска',
      searchNoResults: 'Пакеты не найдены',
      searchViewAll: (count: number) => `Показать все (${count}) в библиотеке`,
      refreshTitle: 'Обновить',
      settingsTitle: 'Открыть настройки',
      notificationsTitle: 'Открыть центр активности',
      notifications: {
        title: 'Центр активности',
        subtitle: 'Обновления лаунчера и последние события',
        updateTitle: 'Обновление лаунчера',
        activityTitle: 'Последние события',
        empty: 'Событий пока нет.',
        unread: 'Новые события',
        availableBadge: 'Обновление готово',
        releaseNotes: 'Заметки релиза',
        updateIdle: 'Открой эту панель, чтобы проверить обновления лаунчера.'
      }
    },
    messages: {
      sourceChecked: 'Источник проверен',
      sourceConnected: 'Источник подключён',
      diagnosticsCopied: 'Диагностика скопирована',
      downloadCompleted: 'Установка завершена',
      launchSent: 'Запуск отправлен'
    },
    rails: {
      exploreLibrary: 'Обзор библиотеки',
      downloads: 'Операции',
      needsSetup: 'Нужна настройка',
      recentlyAdded: 'Недавно добавленные'
    },
    library: {
      eyebrow: 'Библиотека',
      title: 'Все пакеты',
      description: (visible: number, total: number) => `${visible} видно / ${total} всего`,
      searchPlaceholder: 'Поиск по библиотеке',
      clearSearch: 'Очистить поиск',
      sortAria: 'Сортировка библиотеки',
      empty: 'Нет пакетов под выбранные фильтры.'
    },
    downloads: {
      eyebrow: 'Операции',
      title: 'Центр операций',
      activeDescription: (count: number) => `Идёт установка или восстановление / операций: ${count}`,
      idleDescription: (count: number) => `Очередь готова / операций: ${count}`,
      active: 'Активно',
      paused: 'Отменено',
      errors: 'Ошибки',
      downloaded: 'Обработано',
      empty: 'Операций пока нет. Открой любой пакет в библиотеке, чтобы установить или восстановить сохранения.'
    }
  },
  shell: {
    nav: {
      home: 'Главная',
      library: 'Библиотека',
      downloads: 'Операции',
      studio: 'Студия',
      settings: 'Настройки'
    },
    stats: {
      sources: 'Источники',
      activeDownloads: 'Активные операции'
    },
    hints: {
      select: 'Выбрать',
      back: 'Назад',
      details: 'Детали',
      open: 'Открыть',
      home: 'Главная',
      filters: 'Фильтры',
      action: 'Действие',
      retry: 'Повтор'
    },
    hero: {
      emptyTitle: 'Библиотека пока пустая',
      emptyCopy: 'Открой настройки и подключи HTTPS-источник Fusion или локальную папку.',
      openSettings: 'Открыть настройки',
      status: 'Статус',
      source: 'Источник',
      progress: 'Прогресс',
      detailsTitle: 'Детали'
    },
    collections: {
      title: 'Коллекции',
      all: 'Все пакеты',
      ready: 'Готово к запуску',
      downloads: 'Операции',
      missing: 'Нужна настройка',
      count: (count: number) => `${count} ${count % 10 === 1 && count % 100 !== 11 ? 'пакет' : count % 10 >= 2 && count % 10 <= 4 && (count % 100 < 12 || count % 100 > 14) ? 'пакета' : 'пакетов'}`
    }
  },
  onboarding: {
    firstRun: 'Первый запуск',
    title: 'Подключи первый источник Fusion',
    copy: 'Fusion Launcher управляет сборками, модпаками и ПК-портами по открытому стандарту Fusion Source v1.0. Коммерческие файлы не входят в поставку.',
    stepperLabel: 'Шаги первого запуска',
    continue: 'Продолжить',
    steps: {
      welcome: 'Старт',
      source: 'Источник',
      ready: 'Готово'
    },
    stepDetails: {
      welcome: 'Язык и архитектура сборок',
      source: 'Подключение HTTPS URL или локальной папки',
      ready: 'Проверка каталога и вход в лаунчер'
    },
    welcome: {
      title: 'Неразрушающие слоёные сборки на Windows',
      copy: 'Выбери язык интерфейса. Далее подключи HTTPS-адрес источника Fusion или локальную папку — твои базовые файлы останутся нетронутыми, а сохранения будут изолированы.'
    },
    sourceStep: {
      title: 'Подключи источник Fusion',
      copy: 'Вставь HTTPS URL индекса Fusion Source или выбери локальную папку с релизом (`index.json`).',
      connected: (count: number) => `Источник подключён · пакетов: ${count}`,
      notConnected: 'Подключи источник Fusion перед продолжением.'
    },
    readyStep: {
      title: 'Лаунчер готов',
      copy: 'Первый источник Fusion подключён. Пути CAS-хранилища, диагностика, обновления и дополнительные источники доступны в Настройках.',
      catalog: 'Каталог',
      sourceReady: 'Индекс Fusion Source подключён.',
      catalogReady: 'Пакеты из каталога готовы к обзору.',
      catalogMissing: 'В подключённом источнике пока нет пакетов.',
      fixSource: 'К источнику',
      openLauncher: 'Открыть лаунчер'
    },
    setup: {
      source: 'Источник'
    }
  },
  deepLinkModal: {
    connectSourceTitle: 'Подключение внешнего источника Fusion',
    stepIndicator: (step: number, total: number) => `Шаг ${step}/${total}`,
    connectSourceDesc: 'Внешняя ссылка запросила подключение источника Fusion. Проверьте хост перед загрузкой индекса.',
    targetHost: 'Целевой хост',
    fullResource: 'Полный HTTPS-ресурс',
    cancel: 'Отмена',
    back: 'Назад',
    inspectManifest: 'Проверить источник',
    inspectCooldown: 'Проверка через 1.5с...',
    fetching: 'Загрузка...',
    confirmProceed: 'Подтвердить и подключить',
    confirmCooldown: 'Подтверждение через 1.5с...',
    processing: 'Подключение...'
  }
};

export const UI_TEXT: Record<Locale, UiText> = {
  en,
  ru
};

export function getUiText(locale: Locale | string | undefined | null): UiText {
  return UI_TEXT[normalizeLocale(locale)];
}

export function updateErrorText(error: UpdateCheckError | null, locale: Locale | string | undefined | null): string {
  const t = getUiText(locale).settings.updateErrors;
  if (error?.kind === 'endpointUnreachable') return t.endpointUnreachable;
  if (error?.kind === 'signatureInvalid') return t.signatureInvalid;
  if (error?.kind === 'parseError') return t.parseError(error.message);
  return t.fallback;
}
