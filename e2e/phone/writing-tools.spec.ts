import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { openMobileSample, openMobileScene } from '../helpers/mobile';
import { settled } from '../helpers/ui';

interface MobileWindow extends Window {
  __kalemOnImeInset?: (imePx: number, nativeResized?: boolean, fullHeightDp?: number) => void;
  __kalemAndroidBack?: { press: () => boolean; isRegistered: () => boolean };
}

async function selectWord(page: Page, word: string) {
  await page.evaluate((target) => {
    const content = document.querySelector('[data-testid="editor-host"] .cm-content');
    if (!content) throw new Error('missing editor');
    const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
    let node: Node | null;
    while ((node = walker.nextNode())) {
      const idx = (node.textContent ?? '').indexOf(target);
      if (idx >= 0) {
        const range = document.createRange();
        range.setStart(node, idx);
        range.setEnd(node, idx + target.length);
        const sel = window.getSelection();
        sel?.removeAllRanges();
        sel?.addRange(range);
        return;
      }
    }
    throw new Error(`word not found: ${target}`);
  }, word);
}

async function replaceSceneText(page: Page, text: string) {
  const editor = page.locator('[data-testid="editor-host"] .cm-content');
  const placeholder = editor.locator('.cm-placeholder');
  await expect(editor).toContainText(/\S/);
  await settled(page);
  await editor.click();
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Backspace');
  await expect(placeholder).toBeVisible();
  await page.keyboard.insertText(text);
  await expect(placeholder).toHaveCount(0);
  await expect(editor).toHaveText(text);
}

test.describe('Android phone writing tools', () => {
  test.use({
    viewport: { width: 360, height: 800 },
    mockConfig: {
      packs: { installed: ['en-thesaurus', 'en-grammar'] },
      settings: { grammarEnabled: true },
    },
  });

  test('opens thesaurus from mobile format overflow above bottom spine and dismisses on Back', async ({ page }) => {
    await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await openMobileScene(page, 'Platform at Dusk');

    await replaceSceneText(page, 'Quiet lanterns glowed beside an lantern near teh pier.');
    await selectWord(page, 'Quiet');
    await expect(page.getByTestId('mobile-format-bar')).toBeVisible();
    await page.getByTestId('mobile-fmt-more').tap();
    await page.getByTestId('mobile-fmt-thesaurus').tap();

    const pop = page.getByTestId('thesaurus-popover');
    await expect(pop).toBeVisible();
    const editorFocused = await page.evaluate(() => !!document.activeElement?.closest('.cm-content'));
    expect(editorFocused).toBe(true);
    const box = await pop.boundingBox();
    const bottomBar = await page.locator('[data-testid="mobile-spine"], [data-testid="mobile-format-bar"]').first().boundingBox();
    expect(box).not.toBeNull();
    expect(bottomBar).not.toBeNull();
    expect(box!.x).toBeGreaterThanOrEqual(8);
    expect(box!.x + box!.width).toBeLessThanOrEqual(352);
    expect(box!.y + box!.height).toBeLessThanOrEqual(bottomBar!.y);

    if (process.env.KALEM_REVIEW_DIR) {
      await mkdir(process.env.KALEM_REVIEW_DIR, { recursive: true });
      await page.screenshot({ path: join(process.env.KALEM_REVIEW_DIR, '14-phone-thesaurus-dark.png'), animations: 'disabled' });
    }

    const handled = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(handled).toBe(true);
    await expect(pop).toHaveCount(0);

    const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
    await expect(marks).toHaveCount(2, { timeout: 10000 });
    await marks.filter({ hasText: 'teh' }).click();
    const gpop = page.getByTestId('grammar-popover');
    await expect(gpop).toBeVisible();
    const gbox = await gpop.boundingBox();
    expect(gbox).not.toBeNull();
    expect(gbox!.x).toBeGreaterThanOrEqual(8);
    expect(gbox!.x + gbox!.width).toBeLessThanOrEqual(352);
    expect(gbox!.y + gbox!.height).toBeLessThanOrEqual(bottomBar!.y);

    if (process.env.KALEM_REVIEW_DIR) {
      await page.screenshot({ path: join(process.env.KALEM_REVIEW_DIR, '15-phone-grammar-dark.png'), animations: 'disabled' });
    }

    const handledG = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(handledG).toBe(true);
    await expect(gpop).toHaveCount(0);
  });

  test('a grammar popover on its own arms Android Back, and Back dismisses it instead of leaving the app', async ({ page }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');
    await replaceSceneText(page, 'The lantern glowed near teh pier.');
    await page.keyboard.press('End');
    const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
    await expect(marks).toHaveCount(1, { timeout: 10000 });
    const armed = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.isRegistered() ?? false);
    await expect.poll(armed).toBe(false);

    await marks.first().click();
    const gpop = page.getByTestId('grammar-popover');
    await expect(gpop).toBeVisible();
    await expect.poll(armed).toBe(true);

    const handled = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(handled).toBe(true);
    await expect(gpop).toHaveCount(0);
    await expect.poll(armed).toBe(false);
  });

  test('keeps popovers open and above soft keyboard in portrait, native IME resize, and phone landscape', async ({ page }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');
    await replaceSceneText(page, 'Quiet lanterns glowed beside an lantern near teh pier.');

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(310, false));
    await expect(page.locator('html')).toHaveAttribute('data-kb', 'open');

    await selectWord(page, 'Quiet');
    await expect(page.getByTestId('mobile-format-bar')).toBeVisible();
    await page.getByTestId('mobile-fmt-more').tap();
    await page.getByTestId('mobile-fmt-thesaurus').tap();

    const pop = page.getByTestId('thesaurus-popover');
    await expect(pop).toBeVisible();
    const kbBar = await page.locator('[data-testid="mobile-spine"], [data-testid="mobile-format-bar"]').first().boundingBox();
    const kbBox = await pop.boundingBox();
    expect(kbBar).not.toBeNull();
    expect(kbBox).not.toBeNull();
    expect(kbBox!.y).toBeGreaterThanOrEqual(12);
    expect(kbBox!.y + kbBox!.height).toBeLessThanOrEqual(kbBar!.y);

    if (process.env.KALEM_REVIEW_DIR) {
      await mkdir(process.env.KALEM_REVIEW_DIR, { recursive: true });
      await page.screenshot({ path: join(process.env.KALEM_REVIEW_DIR, '22-phone-thesaurus-kb-dark.png'), animations: 'disabled' });
    }

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(350, true, 800));
    await page.setViewportSize({ width: 360, height: 450 });
    await expect(pop).toBeVisible();
    const resizedBar = await page.locator('[data-testid="mobile-spine"], [data-testid="mobile-format-bar"]').first().boundingBox();
    const resizedBox = await pop.boundingBox();
    expect(resizedBar).not.toBeNull();
    expect(resizedBox).not.toBeNull();
    expect(resizedBox!.y + resizedBox!.height).toBeLessThanOrEqual(resizedBar!.y);

    if (process.env.KALEM_REVIEW_DIR) {
      await page.screenshot({ path: join(process.env.KALEM_REVIEW_DIR, '25-phone-thesaurus-resized-dark.png'), animations: 'disabled' });
    }

    await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press());
    await expect(pop).toHaveCount(0);

    await page.setViewportSize({ width: 360, height: 800 });
    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(310, false));
    await expect(page.locator('html')).toHaveAttribute('data-kb', 'open');
    const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
    await expect(marks).toHaveCount(2, { timeout: 10000 });
    await marks.filter({ hasText: 'teh' }).click();
    const gpop = page.getByTestId('grammar-popover');
    await expect(gpop).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('data-kb', 'open');
    const gkbBar = await page.locator('[data-testid="mobile-spine"], [data-testid="mobile-format-bar"]').first().boundingBox();
    const gkbBox = await gpop.boundingBox();
    expect(gkbBar).not.toBeNull();
    expect(gkbBox).not.toBeNull();
    expect(gkbBar!.y).toBeLessThanOrEqual(450);
    expect(gkbBox!.y + gkbBox!.height).toBeLessThanOrEqual(gkbBar!.y);

    if (process.env.KALEM_REVIEW_DIR) {
      await page.screenshot({ path: join(process.env.KALEM_REVIEW_DIR, '23-phone-grammar-kb-dark.png'), animations: 'disabled' });
    }

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(350, true, 800));
    await page.setViewportSize({ width: 360, height: 450 });
    await expect(gpop).toBeVisible();
    const gResizedBar = await page.locator('[data-testid="mobile-spine"], [data-testid="mobile-format-bar"]').first().boundingBox();
    const gResizedBox = await gpop.boundingBox();
    expect(gResizedBar).not.toBeNull();
    expect(gResizedBox).not.toBeNull();
    expect(gResizedBox!.y + gResizedBox!.height).toBeLessThanOrEqual(gResizedBar!.y);

    await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press());
    await expect(gpop).toHaveCount(0);

    await page.setViewportSize({ width: 1067, height: 493 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'phone-land');
    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(240, false));
    await expect(page.locator('html')).toHaveAttribute('data-kb', 'open');
    await selectWord(page, 'Quiet');
    await page.getByTestId('mobile-fmt-more').tap();
    await expect(page.getByTestId('mobile-fmt-thesaurus')).toBeVisible();
    await page.getByTestId('mobile-fmt-thesaurus').tap();
    await expect(pop).toBeVisible();
    const landBox = await pop.boundingBox();
    const wordBox = await page.locator('[data-testid="editor-host"] .cm-writing-target').boundingBox();
    expect(landBox).not.toBeNull();
    expect(wordBox).not.toBeNull();
    expect(landBox!.x).toBeGreaterThanOrEqual(80);
    expect(landBox!.x + landBox!.width).toBeLessThanOrEqual(1067 - 176);
    expect(landBox!.x >= wordBox!.x + wordBox!.width || landBox!.x + landBox!.width <= wordBox!.x).toBe(true);
    expect(landBox!.y).toBeGreaterThanOrEqual(12);
    expect(landBox!.y + landBox!.height).toBeLessThanOrEqual(253);

    if (process.env.KALEM_REVIEW_DIR) {
      await page.screenshot({ path: join(process.env.KALEM_REVIEW_DIR, '24-phone-land-thesaurus-kb-dark.png'), animations: 'disabled' });
    }

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(0, false));
  });
});

test.describe("Android phone Indonesian Writer's Pack", () => {
  test.use({
    viewport: { width: 412, height: 839 },
    mockConfig: {
      packs: { installed: ['id-thesaurus', 'id-grammar'] },
      settings: { locale: 'id', grammarEnabled: true },
    },
  });

  test('opens Indonesian curated thesaurus and EYD V grammar above bottom spine on phone', async ({ page }) => {
    await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await openMobileScene(page, 'Platform at Dusk');

    await replaceSceneText(
      page,
      'Rani menatap lampu dermaga yang redup. Ia berdiri dirumah tua sambil memikirkan resiko besar.',
    );
    await selectWord(page, 'menatap');
    await expect(page.getByTestId('mobile-format-bar')).toBeVisible();
    await page.getByTestId('mobile-fmt-more').tap();
    await page.getByTestId('mobile-fmt-thesaurus').tap();

    const pop = page.getByTestId('thesaurus-popover');
    await expect(pop).toBeVisible();
    await expect(page.getByTestId('thesaurus-register').first()).toBeVisible();
    const bottomBar = await page.locator('[data-testid="mobile-spine"], [data-testid="mobile-format-bar"]').first().boundingBox();
    const box = await pop.boundingBox();
    expect(box).not.toBeNull();
    expect(bottomBar).not.toBeNull();
    expect(box!.x).toBeGreaterThanOrEqual(8);
    expect(box!.x + box!.width).toBeLessThanOrEqual(412 - 8);
    expect(box!.y + box!.height).toBeLessThanOrEqual(bottomBar!.y - 8);

    if (process.env.KALEM_REVIEW_DIR) {
      await mkdir(process.env.KALEM_REVIEW_DIR, { recursive: true });
      await page.screenshot({ path: join(process.env.KALEM_REVIEW_DIR, '28-id-thesaurus-phone-dark.png'), animations: 'disabled' });
    }

    const handled = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(handled).toBe(true);
    await expect(pop).toHaveCount(0);

    const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
    await expect(marks).toHaveCount(2, { timeout: 10000 });
    await marks.filter({ hasText: 'dirumah' }).click();
    const gpop = page.getByTestId('grammar-popover');
    await expect(gpop).toBeVisible();
    const gbox = await gpop.boundingBox();
    expect(gbox).not.toBeNull();
    expect(gbox!.y + gbox!.height).toBeLessThanOrEqual(bottomBar!.y - 8);

    if (process.env.KALEM_REVIEW_DIR) {
      await page.screenshot({ path: join(process.env.KALEM_REVIEW_DIR, '29-id-grammar-phone-dark.png'), animations: 'disabled' });
    }

    await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press());
    await expect(gpop).toHaveCount(0);
  });
});
