import { expect, test } from '../fixtures';
import { openDetails, openNames, openSample, openScene, openSettings, showView } from '../helpers/ui';

test.describe('Batch 3 UX safety, copy, restraint & polish', () => {
  test('F4: trash undo toast restores scenes, folders after confirmation, and Codex entries', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');

    await u.node('Platform at Dusk').focus();
    await page.keyboard.press('Delete');
    await expect(u.node('Platform at Dusk')).toHaveCount(0);
    const toast = u.toasts.filter({ hasText: 'Platform at Dusk' }).first();
    await expect(toast).toBeVisible();
    await toast.getByTestId('toast-action').click();
    await expect(u.node('Platform at Dusk')).toBeVisible();

    await u.node('Chapter 1: The Last Ferry').focus();
    await page.keyboard.press('Delete');
    await expect(u.confirm.sheet).toBeVisible();
    await u.confirm.ok.click();
    await expect(u.node('Chapter 1: The Last Ferry')).toHaveCount(0);
    const folderToast = u.toasts.filter({ hasText: 'Chapter 1: The Last Ferry' }).first();
    await expect(folderToast).toBeVisible();
    await folderToast.getByTestId('toast-action').click();
    await expect(u.node('Chapter 1: The Last Ferry')).toBeVisible();
    await expect(u.node('Platform at Dusk')).toBeVisible();

    await u.contentsJump('codex').click();
    const kai = u.codexRow('Kai Asano');
    await expect(kai).toBeVisible();
    await kai.focus();
    await page.keyboard.press('Delete');
    await expect(kai).toHaveCount(0);
    const codexToast = u.toasts.filter({ hasText: 'Kai Asano' }).first();
    await expect(codexToast).toBeVisible();
    await codexToast.getByTestId('toast-action').click();
    await expect(u.codexRow('Kai Asano')).toBeVisible();
  });

  test('F16: Names Filters popover stays within narrow viewport without horizontal overflow', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(u.names.view).toBeVisible();

    await u.names.filtersToggle.click();
    await expect(u.names.filtersPopover).toBeVisible();
    const box = (await u.names.filtersPopover.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(390.5);
  });

  test('F5 & F8: clickable Focus exit preserves editor focus; Enter and desk F2 rename scene title', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');

    await u.focusToggle.click();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    const hint = page.getByTestId('focus-hint');
    await expect(hint).toBeVisible();
    await hint.click();
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect(u.editor).toBeFocused();

    await u.sceneTitle.focus();
    await page.keyboard.press('Enter');
    await expect(u.sceneTitleInput).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.sceneTitleInput).toHaveCount(0);

    await u.sceneTitle.focus();
    await page.keyboard.press('F2');
    await expect(u.sceneTitleInput).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.sceneTitleInput).toHaveCount(0);

    await u.editor.click();
    await page.keyboard.press('F2');
    await expect(u.sceneTitleInput).toBeVisible();
    await u.sceneTitleInput.fill('Dusk at the Pier');
    await page.keyboard.press('Enter');
    await expect(u.sceneTitle).toHaveText('Dusk at the Pier');
  });

  test('F10, F15 & F22: plain Timeline copy, Themes folder disclosure, Advanced Inspector & Story order preview', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openDetails(page, { every: false });

    const advToggle = page.getByTestId('inspector-advanced-toggle');
    await expect(advToggle).toHaveAttribute('aria-expanded', 'false');
    await expect(page.getByTestId('inspector-doc-type')).toHaveCount(0);
    await advToggle.click();
    await expect(advToggle).toHaveAttribute('aria-expanded', 'true');
    await expect(page.getByTestId('inspector-doc-type')).toBeVisible();
    await expect(page.getByTestId('inspector-sort-preview')).toContainText('1989');

    await openSettings(page, 'general');
    const folderBox = page.getByTestId('theme-folder-box');
    await expect(folderBox).toBeVisible();
    expect(await folderBox.evaluate((el) => (el as HTMLDetailsElement).open)).toBe(false);
    await page.getByTestId('theme-folder-toggle').click();
    expect(await folderBox.evaluate((el) => (el as HTMLDetailsElement).open)).toBe(true);
    await expect(page.getByTestId('theme-folder-copy')).toBeVisible();
    await page.keyboard.press('Escape');

    await u.spineRoom('plot').click();
    await page.getByTestId('plot-timeline').click();
    await expect(page.getByTestId('timeline-view')).toBeVisible();
    const tally = page.getByTestId('timeline-tally');
    await expect(tally).toContainText('From scenes');
    await expect(tally).toContainText('Story events');
    await expect(tally).not.toContainText('frontmatter');
    await expect(tally).not.toContainText('timeline.yaml');

    const modeSelect = page.getByTestId('timeline-mode-select');
    await expect(modeSelect).toBeVisible();
    await modeSelect.click();
    await page.getByRole('option', { name: 'POV' }).click();
    await expect(modeSelect).toHaveAttribute('data-value', 'pov');
  });

  test('F14 & F18: Plot Book overview toggles cleanly; desktop History auto-selects initial version', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');

    await u.spineRoom('plot').click();
    await expect(page.getByTestId('plot-view')).toBeVisible();
    const overview = page.getByTestId('plot-margin');
    await expect(overview).toHaveAttribute('data-mode', 'overview');
    const toggle = page.getByTestId('plot-overview-toggle');
    await toggle.click();
    await expect(overview).toHaveCount(0);
    await toggle.click();
    await expect(overview).toBeVisible();

    await showView(page, 'history');
    await expect(page.getByTestId('history-view')).toBeVisible();
    await expect(page.getByTestId('compare-view')).toBeVisible();
  });
});
