import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { en, getUiText, normalizeLocale, ru } from './i18n.ts';

describe('i18n dictionaries', () => {
  it('normalizes invalid locales to English', () => {
    assert.equal(normalizeLocale('ru'), 'ru');
    assert.equal(normalizeLocale('fr'), 'en');
    assert.equal(normalizeLocale(undefined), 'en');
  });

  it('keeps English and Russian dictionary keys aligned', () => {
    assert.deepEqual(flattenKeys(ru), flattenKeys(en));
  });

  it('renders key status and action labels in both languages', () => {
    assert.equal(getUiText('en').statusLabels['Ready to Play'], 'Ready to play');
    assert.equal(getUiText('ru').statusLabels['Ready to Play'], 'Готово к запуску');
    assert.equal(getUiText('en').actions.Install, 'Install');
    assert.equal(getUiText('ru').actions.Install, 'Установить');
  });

  it('renders Fusion settings and Windows beta onboarding chrome in both languages', () => {
    assert.equal(getUiText('en').settings.sections.sources, 'Sources');
    assert.equal(getUiText('ru').settings.sections.sources, 'Источники');
    assert.equal(getUiText('en').settings.messages.saveSuccess, 'Settings saved.');
    assert.equal(getUiText('ru').settings.messages.saveSuccess, 'Настройки сохранены.');
    assert.match(getUiText('en').brand.tagline, /Windows/);
    assert.match(getUiText('ru').brand.tagline, /Windows/);
    assert.equal(getUiText('en').onboarding.steps.source, 'Source');
    assert.equal(getUiText('ru').onboarding.steps.source, 'Источник');
  });
});

function flattenKeys(value: unknown, prefix = ''): string[] {
  if (!value || typeof value !== 'object') return [];

  return Object.entries(value).flatMap(([key, child]) => {
    const nextPrefix = prefix ? `${prefix}.${key}` : key;
    if (typeof child === 'function') return [nextPrefix];
    if (child && typeof child === 'object') return flattenKeys(child, nextPrefix);
    return [nextPrefix];
  }).sort();
}
