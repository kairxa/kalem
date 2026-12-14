import { expect, test } from '../fixtures';
import { callsSince, ipcMark, mock, timers } from '../helpers/ipc';
import { openDetails, openNames, openRowMenu, openSample, openScene, openSettings, showView } from '../helpers/ui';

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

  test('Batch 4 hardening: context-menu folder confirm, Ctrl+6 Codex, room-aware crumb, collapsible Pacing margin, alert errors & unsaved retry', async ({ page, guard }) => {
    guard.allow(/doc_write rejected|node_create rejected|boom from disk/);
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');

    await openRowMenu(page, 'Chapter 1: The Last Ferry');
    await page.getByTestId('binder-menu-trash').click();
    await expect(u.confirm.sheet).toBeVisible();
    await u.confirm.cancel.click();
    await expect(u.confirm.sheet).toBeHidden();
    await expect(u.node('Chapter 1: The Last Ferry')).toBeVisible();
    await expect(u.node('Chapter 1: The Last Ferry')).toBeFocused();

    await page.keyboard.press('Control+6');
    await expect(page.getByTestId('codex-view')).toBeVisible();
    await expect(page.getByTestId('crumb-scene')).toHaveText('Cast & world');

    await showView(page, 'corkboard');
    await expect(page.getByTestId('crumb-scene')).toHaveText('Part One: Low Tide');
    await expect(u.saveState).toHaveCount(0);

    await u.spineRoom('plot').click();
    await expect(page.getByTestId('crumb-scene')).toHaveText('Plot');
    await page.getByTestId('plot-structure').click();
    await page.getByRole('option', { name: 'Three-Act' }).click();
    const pacing = page.getByTestId('plot-margin');
    await expect(pacing).toHaveAttribute('data-mode', 'ledger');
    await page.getByTestId('plot-overview-close').click();
    await expect(pacing).toHaveCount(0);
    await expect(page.getByTestId('plot-overview-toggle')).toBeFocused();
    await page.getByTestId('plot-overview-toggle').click();
    await expect(pacing).toBeVisible();

    await showView(page, 'write');
    await expect(page.getByTestId('crumb-scene')).toHaveText('Platform at Dusk');
    await timers.hold(page, 'editor.saveRetry');
    await mock.failNext(page, 'doc_write', 'io', 'busy');
    await u.editor.click();
    await page.keyboard.type(' retry test');
    const unsaved = u.saveState;
    await expect(unsaved).toHaveAttribute('data-state', 'unsaved', { timeout: 6000 });
    expect(await unsaved.evaluate((el) => el.tagName)).toBe('BUTTON');
    const retryMark = await ipcMark(page);
    await unsaved.click();
    await expect(unsaved).toHaveAttribute('data-state', 'saved', { timeout: 6000 });
    expect((await callsSince(page, 'doc_write', retryMark)).length).toBeGreaterThan(0);
    await timers.release(page, 'editor.saveRetry');

    await mock.failNext(page, 'node_create', 'io', 'boom from disk');
    await page.getByTestId('new-scene').click();
    const errToast = page.locator('[data-testid="toast"][data-kind="error"]').last();
    await expect(errToast).toBeVisible();
    await expect(errToast).toHaveAttribute('role', 'alert');

    await page.setViewportSize({ width: 820, height: 800 });
    await u.contentsToggle.click();
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
    await page.keyboard.press('Control+6');
    await expect(page.getByTestId('codex-view')).toBeVisible();
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
  });

  test('Batch 5 critique fixes: Inspector meter clearance, Codex rename semantics, Outliner open button, sticky Conflict Merge, Comic Compile & Plan h1', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');

    await page.getByTestId('margin-details-toggle').click();
    await page.getByTestId('inspector-advanced-toggle').click();
    const docType = page.getByTestId('inspector-doc-type');
    await expect(docType).toBeVisible();
    await expect.poll(async () => {
      return await docType.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const m = document.querySelector<HTMLElement>('[data-testid="write-view"] [data-testid="target-meter"]')?.getBoundingClientRect();
        const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return (!m || r.bottom <= m.top) && !!hit && (hit === el || el.contains(hit));
      });
    }).toBe(true);

    await page.keyboard.press('Control+6');
    await expect(page.getByTestId('codex-view')).toBeVisible();
    await page.getByTestId('cast-row-menu').first().click();
    await page.getByTestId('cast-entry-menu').getByRole('menuitem', { name: 'Rename' }).click();
    const renameInput = page.getByTestId('cast-rename-input');
    await expect(renameInput).toBeVisible();
    expect(await renameInput.evaluate((el) => el.closest('button') !== null)).toBe(false);
    await page.keyboard.press('Escape');

    await showView(page, 'outliner');
    const row = page.locator('[data-testid="outliner-row"]', { hasText: 'Cap Pos' });
    await row.hover();
    await row.getByTestId('outliner-open-scene').click();
    await expect(page.getByTestId('write-view')).toBeVisible();
    await expect(page.getByTestId('crumb-scene')).toHaveText('Cap Pos');

    await u.spineRoom('plot').click();
    await page.getByTestId('plot-plan').click();
    await expect(page.locator('[data-testid="plan-panel-title"]')).toHaveJSProperty('tagName', 'H1');

    const longBody = Array.from({ length: 40 }, (_, i) => `Paragraph ${i + 1} on the harbour road.`).join('\n\n');
    await mock.dropConflictOf(page, 'Cap Pos', 'syncthing', `${longBody}\n\nTheir ending.\n`);
    await u.spineRoom('history').click();
    await page.getByTestId('history-tab-conflicts').click();
    await page.getByTestId('conflict-row').first().click();
    await page.getByTestId('conflict-merge').click();
    await expect(page.getByTestId('conflict-merge-save')).toBeInViewport();
    await expect(page.getByTestId('conflict-merge-cancel')).toBeInViewport();
    await page.getByTestId('conflict-merge-cancel').click();
    await page.getByTestId('conflict-take-theirs').click();
    await expect(page.getByTestId('conflict-take-theirs-confirm')).toBeVisible();

    const pdId = (await mock.findId(page, 'Platform at Dusk'))!;
    await mock.externalMetaEdit(page, pdId, { type: 'comic', compile: false });
    await page.setViewportSize({ width: 850, height: 800 });
    await u.contentsToggle.click();
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
    await page.getByTestId('compile-open').click();
    await expect(page.getByTestId('compile-comic-section')).toBeVisible();
    await page.getByTestId('compile-comic-pdf').click();
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await expect(page.locator('main.desk')).not.toHaveAttribute('inert');
    await expect(page.getByTestId('comic-pdf-dialog')).toBeVisible();
  });
});
