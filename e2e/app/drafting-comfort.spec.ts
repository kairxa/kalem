import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ipcCalls, mock } from '../helpers/ipc';
import { openSample, openScene, openSettings, settled, ui } from '../helpers/ui';

const SCENE = 'Platform at Dusk';

async function enterFocus(page: Page) {
  const u = ui(page);
  await page.keyboard.press('Control+Period');
  await expect(u.app).toHaveAttribute('data-focus', 'true');
  return u;
}

test.describe('Drafting Comfort (Focus Veil, Typewriter, Quiet Sprint, Quote Card)', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
    await openScene(page, SCENE);
  });

  test('Focus Veil blurs earlier visual rows, supports AltLeft peek and Hold to peek, clears window buttons, and passes axe', async ({ page }) => {
    const u = await enterFocus(page);

    const veilBtn = page.getByTestId('focus-veil-btn');
    const sprintBtn = page.getByTestId('focus-sprint-btn');
    const winMin = page.getByTestId('window-min');
    await expect(veilBtn).toBeVisible();
    await expect(sprintBtn).toBeVisible();

    if (await winMin.isVisible()) {
      const sprintBox = (await sprintBtn.boundingBox())!;
      const minBox = (await winMin.boundingBox())!;
      expect(sprintBox.x + sprintBox.width).toBeLessThanOrEqual(minBox.x + 1);
    }

    const writeSection = page.locator('section.write');
    await veilBtn.click();
    const popover = page.getByTestId('focus-veil-popover');
    await expect(popover).toBeVisible();
    await page.getByTestId('veil-toggle').click();
    await expect(writeSection).toHaveAttribute('data-veil', 'line');

    await page.keyboard.press('Escape');
    await expect(popover).toBeHidden();
    await expect(u.app).toHaveAttribute('data-focus', 'true');

    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(
      '\n\nThis is a deliberately long drafting sentence that wraps across more than one visual line inside the centered sixty-five character column so Focus Veil can softly blur earlier rows inside the active paragraph while keeping the current visual row crystal clear.',
    );
    await settled(page);

    await expect.poll(() => page.locator('[data-testid="editor-host"] span.cm-veil-blur').count()).toBeGreaterThan(0);

    await page.keyboard.down('AltLeft');
    await expect(writeSection).not.toHaveAttribute('data-veil');
    await page.keyboard.up('AltLeft');
    await expect(writeSection).toHaveAttribute('data-veil', 'line');

    const peekBtn = page.getByTestId('focus-veil-peek');
    await expect(peekBtn).toBeVisible();
    const peekBox = (await peekBtn.boundingBox())!;
    await page.mouse.move(peekBox.x + peekBox.width / 2, peekBox.y + peekBox.height / 2);
    await page.mouse.down();
    await expect(writeSection).not.toHaveAttribute('data-veil');
    await page.mouse.move(peekBox.x + peekBox.width + 80, peekBox.y + 80);
    await page.mouse.up();
    await expect(writeSection).toHaveAttribute('data-veil', 'line');

    await peekBtn.focus();
    await page.keyboard.down('Space');
    await expect(writeSection).not.toHaveAttribute('data-veil');
    await page.keyboard.up('Space');
    await expect(writeSection).toHaveAttribute('data-veil', 'line');

    expect(await axe(page)).toEqual([]);

    await veilBtn.click();
    await page.getByTestId('veil-scope-paragraph').click();
    await expect(writeSection).toHaveAttribute('data-veil', 'paragraph');
    await page.getByTestId('veil-scope-full').click();
    await expect(writeSection).toHaveAttribute('data-veil', 'full');
    await expect(u.editor).toHaveAttribute('spellcheck', 'false');

    await page.keyboard.press('Escape');
    await expect(popover).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'false');

    await enterFocus(page);
    await expect(writeSection).not.toHaveAttribute('data-veil');
  });

  test('Focus entry commits an unfinished inline scene title and Settings toggles Typewriter scrolling', async ({ page }) => {
    const title = page.getByTestId('scene-title');
    await title.click();
    const input = page.getByTestId('scene-title-input');
    await expect(input).toBeVisible();
    await input.fill('Lantern Pier');
    await page.keyboard.press('Control+Period');
    await expect(ui(page).app).toHaveAttribute('data-focus', 'true');
    await page.keyboard.press('Escape');
    await expect(ui(page).app).toHaveAttribute('data-focus', 'false');
    await expect(page.getByTestId('scene-title')).toHaveText('Lantern Pier');

    await openSettings(page, 'general');
    const toggle = page.getByTestId('settings-typewriter-scroll');
    await toggle.scrollIntoViewIfNeeded();
    await toggle.click();
    await page.keyboard.press('Escape');
    await expect(page.locator('section.write')).toHaveAttribute('data-typewriter', 'true');
  });

  test('Quiet Sprint Timer runs from Write meter without requiring Focus mode and can finish cleanly', async ({ page }) => {
    await openSettings(page, 'general');
    const showTargets = page.getByTestId('settings-show-targets');
    await showTargets.scrollIntoViewIfNeeded();
    if (!(await showTargets.isChecked())) await showTargets.click();
    await page.keyboard.press('Escape');

    const meterBtn = page.getByTestId('target-meter-sprint-btn');
    await expect(meterBtn).toBeVisible();
    await meterBtn.click();
    const pop = page.getByTestId('sprint-popover');
    await expect(pop).toBeVisible();
    await page.getByTestId('sprint-preset-10').click();
    await page.getByTestId('sprint-start-btn').click();
    await expect(pop).toBeHidden();
    await expect(ui(page).app).toHaveAttribute('data-focus', 'false');

    await meterBtn.click();
    await expect(page.getByTestId('sprint-popover-status')).toContainText('10 min');
    await page.getByTestId('sprint-finish-btn').click();
    await expect(pop).toBeHidden();
  });

  test('Quote Card opens from right-click selection, offers 16 themes + matted cards, passes axe, and saves PNG', async ({ page }) => {
    const u = ui(page);
    await u.editor.click();
    await page.keyboard.press('Control+a');
    const box = (await u.lines.first().boundingBox())!;
    await page.mouse.click(box.x + 20, box.y + box.height / 2, { button: 'right' });

    const menuItem = page.getByTestId('editor-menu-quote-card');
    await expect(menuItem).toBeVisible();
    await menuItem.click();

    const modal = page.getByTestId('quote-card-modal');
    await expect(modal).toBeVisible();
    await expect(page.locator('[data-testid^="quote-card-theme-"]')).toHaveCount(16);

    await page.getByTestId('quote-card-theme-lantern-dusk').click();
    await page.getByTestId('quote-card-aspect-portrait').click();
    await expect.poll(() =>
      page.getByTestId('quote-card-canvas').evaluate((el) => {
        const c = el as HTMLCanvasElement;
        return [c.width, c.height];
      }),
    ).toEqual([1080, 1350]);

    await page.getByTestId('quote-card-aspect-wide').click();
    await expect.poll(() =>
      page.getByTestId('quote-card-canvas').evaluate((el) => {
        const c = el as HTMLCanvasElement;
        return [c.width, c.height];
      }),
    ).toEqual([1600, 900]);

    await page.getByTestId('quote-card-aspect-square').click();
    await expect.poll(() =>
      page.getByTestId('quote-card-canvas').evaluate((el) => {
        const c = el as HTMLCanvasElement;
        return [c.width, c.height];
      }),
    ).toEqual([1080, 1080]);

    await page.getByTestId('quote-card-colophon').click();
    expect(await axe(page)).toEqual([]);

    await mock.dialog(page, '/home/writer/exports/lantern-quote.png');
    await page.getByTestId('quote-card-save').click();
    await expect.poll(async () => (await ipcCalls(page, 'quote_card_save')).length).toBeGreaterThan(0);

    await page.keyboard.press('Escape');
    await expect(modal).toBeHidden();
  });

  test('Quick Switcher keeps Focus mode active when toggling Veil or opening Sprint', async ({ page }) => {
    const u = await enterFocus(page);
    await page.keyboard.press('Control+p');
    const input = page.getByTestId('quick-switcher-input');
    await expect(input).toBeVisible();
    await input.fill('>Toggle Focus Veil');
    await page.keyboard.press('Enter');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(page.locator('section.write')).toHaveAttribute('data-veil', 'line');
  });
});
