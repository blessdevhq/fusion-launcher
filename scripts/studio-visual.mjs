import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { chromium, expect } from '@playwright/test';

const baseUrl = process.env.FUSION_LAUNCHER_VISUAL_URL;
assert(baseUrl, 'Set FUSION_LAUNCHER_VISUAL_URL to a running frontend');
const screenshots = '.tmp/studio-visual';
const browser = await chromium.launch();

try {
  await mkdir(screenshots, { recursive: true });
  for (const [locale, navLabel] of [['en', 'Studio'], ['ru', 'Студия']]) {
    const page = await browser.newPage({ viewport: { width: 1280, height: 720 }, reducedMotion: 'reduce' });
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto(baseUrl);
    if (locale === 'ru') await page.getByTestId('onboarding-language').selectOption('ru');
    await page.getByTestId('onboarding-next').click();
    await page.getByTestId('add-source-input').fill('https://demo.fusion.invalid/index.json');
    await page.getByTestId('add-source-check').click();
    await page.getByTestId('add-source-add').click();
    await page.getByTestId('onboarding-next-source').click();
    await page.getByTestId('onboarding-open-launcher').click();
    await expect(page.getByTestId('home-screen')).toBeVisible();

    for (const [width, height] of [[1280, 720], [1365, 768], [1440, 900], [1920, 1080]]) {
      await page.setViewportSize({ width, height });
      const studioNav = page.locator('[data-focus-id="nav:studio"]');
      await expect(studioNav).toBeVisible();
      await expect(studioNav).toHaveAccessibleName(navLabel);
      await studioNav.focus();
      await expect(studioNav).toBeFocused();
      await page.keyboard.press('Enter');
      await expect(page.getByTestId('studio-wizard')).toBeVisible();
      await expect(page.getByTestId('studio-desktop-notice')).toBeVisible();
      await expect(page.getByTestId('studio-wizard-scan')).toBeDisabled();
      const panel = page.getByTestId('studio-screen');
      assert(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth + 1), 'Studio must fit its scroll panel');
      await page.screenshot({ path: `${screenshots}/wizard-${locale}-${width}.png` });

      await page.getByTestId('studio-mode-advanced').click();
      await expect(page.getByTestId('studio-panel-init')).toBeVisible();
      await page.getByTestId('studio-step-keygen').click();
      await expect(page.getByTestId('studio-keygen-guidance')).toBeVisible();
      await page.getByTestId('studio-step-inspect').click();
      const archive = page.getByTestId('studio-inspect-archive');
      const rawPath = page.getByTestId('studio-inspect-raw-path');
      const cli = page.getByTestId('studio-cli-preview');
      await expect(cli).not.toContainText('--critical');
      await archive.selectOption('raw');
      await rawPath.fill('app/custom.exe');
      await expect(cli).toContainText('--raw-path app/custom.exe');
      for (const format of ['zip', 'seven_zip', 'auto']) {
        await archive.selectOption(format);
        await expect(rawPath).toHaveCount(0);
        await expect(cli).not.toContainText('--raw-path');
      }
      await archive.selectOption('raw');
      await expect(rawPath).toHaveValue('app/custom.exe');
      await page.getByTestId('studio-step-publish').click();
      await expect(page.getByTestId('studio-panel-publish')).toBeVisible();
      await expect(page.getByTestId('studio-publish-submit')).toBeInViewport();
      assert(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth + 1), 'Advanced Studio must fit its scroll panel');
      await page.screenshot({ path: `${screenshots}/publish-${locale}-${width}.png` });
      await page.locator('[data-focus-id="nav:home"]').click();
      await expect(page.getByTestId('home-screen')).toBeVisible();
    }
    assert.deepEqual(errors, []);
    await page.close();
  }
  console.log('Studio browser preview passed: EN/RU navigation, wizard, advanced panels and desktop notice at four viewports');
} finally {
  await browser.close();
}
