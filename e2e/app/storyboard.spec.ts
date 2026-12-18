import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { MOCK_IMAGES } from '../helpers/images';
import { ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, ui } from '../helpers/ui';

async function openComicChapter(page: Page, title = 'Chapter 1') {
  const u = ui(page);
  await u.node(title).click();
  await expect(page.getByTestId('storyboard-bar')).toBeVisible();
  return u;
}

async function createComicProject(page: Page, title = 'Night Ink') {
  await page.goto('/');
  const u = ui(page);
  await expect(u.welcome).toBeVisible();
  await page.getByTestId('welcome-template-comic').click();
  await u.welcomeTitle.fill(title);
  await mock.dialog(page, '/home/writer/kalem-projects');
  await u.welcomeCreate.click();
  await expect(u.write).toBeVisible();
  await openComicChapter(page, 'Chapter 1');
  await expect(page.getByTestId('storyboard-board')).toBeVisible();
  return u;
}

async function advanceMockClock(page: Page, ms: number): Promise<void> {
  await page.evaluate((delta) => {
    window.__kalemMock!.backend.advanceClock(delta);
  }, ms);
}

async function readMockHostFile(page: Page, path: string): Promise<string | null> {
  return page.evaluate((p) => window.__kalemMock!.backend.hostFileText(p), path);
}

async function firstDocId(page: Page): Promise<string> {
  return page.evaluate(() => {
    const id = window.__kalemMock!.backend.findId('Chapter 1');
    if (!id) throw new Error('Chapter 1 not found');
    return id;
  });
}

async function openRefreshDialog(page: Page): Promise<void> {
  await page.getByTestId('storyboard-more-btn').click();
  await page.getByTestId('storyboard-refresh-btn').click();
}

async function openExportItem(page: Page, testid: string): Promise<void> {
  await page.getByTestId('storyboard-export-btn').click();
  await page.getByTestId(testid).click();
}

async function openFullScript(page: Page): Promise<void> {
  await page.getByTestId('studio-full-script').click();
  await expect(page.getByTestId('storyboard-board')).toHaveCount(0);
}

async function openInspectorMenu(page: Page, testid: string): Promise<void> {
  await page.getByTestId('inspector-more-btn').click();
  await page.getByTestId(testid).click();
}

test.describe('Storyboard M3 desktop workbench', () => {
  test('creates a comic project, auto-opens Chapter 1, creates comic chapter & prose scene symmetrically', async ({ page }) => {
    await page.goto('/');
    const u = ui(page);
    await expect(u.welcome).toBeVisible();
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Rain Manga');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await expect(u.write).toBeVisible();
    await expect(page.getByTestId('storyboard-bar')).toBeVisible();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.getByTestId('binder-comic-badge')).toHaveCount(1);
    await expect(page.getByTestId('storyboard-page-meter')).toBeVisible();

    await page.getByTestId('new-scene').click();
    await expect(page.getByTestId('binder-comic-badge')).toHaveCount(2);
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.getByTestId('binder-new-prose-scene').click();
    await expect(page.getByTestId('storyboard-bar')).toHaveCount(0);
    await expect(page.getByTestId('binder-comic-badge')).toHaveCount(2);

    await u.spineRoom('board').click();
    await expect(page.getByTestId('card-comic')).toHaveCount(2);

    await page.getByTestId('new-scene').click();
    await expect(u.write).toBeVisible();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.getByTestId('binder-comic-badge')).toHaveCount(3);

    await openSample(page);
    await mock.externalMetaEdit(page, (await mock.findId(page, 'Kai Returns'))!, { type: 'vn' });
    await openScene(page, 'Kai Returns');
    await expect(page.getByTestId('storyboard-bar')).toHaveCount(0);
    await page.getByTestId('margin-details-toggle').click();
    await page.getByTestId('inspector-advanced-toggle').click();
    await expect(page.getByTestId('inspector-doc-type-readonly')).toHaveText('vn');
    await expect(page.getByTestId('inspector-doc-type')).toHaveCount(0);

    await openScene(page, 'Platform at Dusk');
    await expect(page.getByTestId('storyboard-bar')).toHaveCount(0);
    await page.getByTestId('inspector-advanced-toggle').click();
    const sel = page.getByTestId('inspector-doc-type');
    await sel.click();
    await page.getByRole('option', { name: /Comic/i }).click();
    await expect(page.getByTestId('storyboard-bar')).toBeVisible();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.getByTestId('studio-chapter-notes').click();
    await expect(page.getByTestId('storyboard-board')).toHaveCount(0);
    await expect(page.getByTestId('margin-tab-notes')).toHaveAttribute('aria-selected', 'true');

    await page.getByTestId('storyboard-mode-board').click();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await openScene(page, 'Kai Returns');
    await expect(u.editor).toBeFocused();

    await openComicChapter(page, 'Platform at Dusk');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await openScene(page, 'Kai Returns');
    await page.keyboard.press('ControlOrMeta+Shift+f');
    await page.getByTestId('search-input').fill('ferry');
    await page.getByTestId('search-hit').first().click();
    await expect(page.getByTestId('storyboard-board')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-mode-board')).toBeVisible();
    await expect(u.editor).toBeFocused();

    await page.getByTestId('margin-tab-notes').click();
    const adv = page.getByTestId('inspector-advanced-toggle');
    if ((await adv.getAttribute('aria-expanded')) !== 'true') await adv.click();
    await sel.click();
    await page.getByRole('option', { name: /Prose/i }).click();
    await expect(page.getByTestId('storyboard-bar')).toHaveCount(0);
  });

  test('script Enter inserts single newline and Shift+Enter inserts indented continuation', async ({ page }) => {
    const u = await createComicProject(page, 'Enter Test');
    await openFullScript(page);
    const editor = u.editor;
    await editor.click();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('## Page');
    await page.keyboard.press('Enter');
    await page.keyboard.type('### Panel');
    await page.keyboard.press('Enter');
    await page.keyboard.type('REN: First line.');
    await page.keyboard.press('Shift+Enter');
    await page.keyboard.type('Second line.');

    await expect
      .poll(() => mock.body(page, 'Chapter 1'))
      .toContain('REN: First line.\n  Second line.');

    const body = await mock.body(page, 'Chapter 1');
    expect(body).toContain('## Page\n### Panel\nREN: First line.\n  Second line.');
    expect(body).not.toContain('## Page\n\n### Panel');
  });

  test('board reorder, merge, split, straddle fix, reveal badge, CRLF preservation, and single-step unfocused Undo', async ({ page }) => {
    await createComicProject(page, 'Board Flow');
    const docId = await firstDocId(page);

    const crlfDoc =
      '## Page — Intro\r\n\r\n### Panel\r\nWide shot.\r\n\r\n' +
      '## Page — Setup\r\n\r\n### Panel\r\nClose up.\r\n\r\n' +
      '## Spread — Reveal\r\n\r\n### Panel\r\n[reveal] Big impact.\r\n\r\n' +
      '## Page — After\r\n\r\n### Panel\r\nREN: Quiet.\r\n\r\n## Notes\r\n\r\nAuthor chapter note.\r\n\r\n[^1]: End footnote.\r\n';
    await mock.externalEdit(page, docId, crlfDoc);

    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.getByTestId('storyboard-straddle-banner')).toBeVisible();
    await expect(page.getByTestId('reveal-badge-warn')).toBeVisible();

    await page.getByTestId('straddle-fix-blank').click();
    await expect(page.getByTestId('storyboard-straddle-banner')).toHaveCount(0);
    await expect(page.getByTestId('reveal-badge-pass')).toBeVisible();

    await page.getByTestId('storyboard-board').focus();
    await page.keyboard.press('ControlOrMeta+z');
    await expect(page.getByTestId('storyboard-straddle-banner')).toBeVisible();

    await page.getByTestId('storyboard-card-3').click();
    await page.getByTestId('storyboard-add-page-ghost').click();
    await expect(page.getByTestId('storyboard-card-4')).toBeVisible();
    await page.getByTestId('storyboard-add-page-ghost').click();
    await expect(page.getByTestId('storyboard-card-5')).toBeVisible();

    await page.getByTestId('storyboard-card-5').click();
    await openInspectorMenu(page, 'inspector-merge-spread');
    await expect(page.getByTestId('storyboard-card-5')).toHaveCount(0);

    await openInspectorMenu(page, 'inspector-split-spread');
    await expect(page.getByTestId('storyboard-card-5')).toBeVisible();

    const labelInput = page.getByTestId('inspector-page-label');
    await page.getByTestId('storyboard-card-3').click();
    await labelInput.fill('Aftermath');
    await labelInput.blur();
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain('## Page — Aftermath');
    const savedBody = (await mock.body(page, 'Chapter 1')) ?? '';
    expect(savedBody).toContain('\r\n');
    expect(savedBody.replace(/\r\n/g, '')).not.toContain('\n');

    await expect(page.getByTestId('panel-notes-editor')).toBeVisible();
    await expect(page.getByTestId('panel-page-notes')).toHaveCount(0);
    const p0 = page.getByTestId('panel-textarea-0');
    await p0.click();
    await p0.fill('');
    await p0.pressSequentially('Wide shot of the ');
    await page.waitForTimeout(420);
    await p0.pressSequentially('rain.');
    await page.keyboard.press('Enter');
    await page.waitForTimeout(420);
    await p0.pressSequentially('REN: Quietly watching.');
    await expect(p0).toHaveValue('Wide shot of the rain.\nREN: Quietly watching.');
    await p0.blur();
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain('Wide shot of the rain.\r\nREN: Quietly watching.');

    await p0.click();
    await page.keyboard.press('ControlOrMeta+Enter');
    const p1 = page.getByTestId('panel-textarea-1');
    await expect(p1).toBeFocused();
    await p1.fill('SFX: KATA-KATA');
    await p1.blur();
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain('SFX: KATA-KATA');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.getByTestId('panel-delete-1').click();
    await expect(page.getByTestId('panel-card-1')).toHaveCount(0);
    await page.getByRole('button', { name: 'Undo' }).click();
    await expect(page.getByTestId('panel-card-1')).toBeVisible();
    await expect(page.getByTestId('panel-textarea-1')).toHaveValue('SFX: KATA-KATA');

    await page.getByTestId('storyboard-card-5').click();
    const lastP0 = page.getByTestId('panel-textarea-0');
    await lastP0.fill('Finale beat.');
    await lastP0.blur();
    await page.getByTestId('inspector-add-panel').click();
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain('Finale beat.');
    const tailBody = (await mock.body(page, 'Chapter 1')) ?? '';
    expect(tailBody).toContain('## Notes\r\n\r\nAuthor chapter note.');
    expect(tailBody).toContain('[^1]: End footnote.');
    expect(tailBody.replace(/\r\n/g, '')).not.toContain('\n');
    await page.getByTestId('storyboard-card-3').click();

    await page.getByTestId('studio-full-script').click();
    await expect(page.getByTestId('storyboard-board')).toHaveCount(0);
    await expect(page.getByTestId('comic-margin-panel')).toBeVisible();
    await expect(page.getByTestId('margin-chapter-rhythm')).toBeVisible();

    await page.getByTestId('margin-tab-notes').click();
    await expect(page.getByTestId('comic-margin-panel')).toHaveCount(0);
    await ui(page).editor.click();
    await page.keyboard.type(' Saved while Notes open.');
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain('Saved while Notes open.');
    await expect(page.getByTestId('margin-tab-notes')).toHaveAttribute('aria-selected', 'true');
    await expect(page.getByTestId('comic-margin-panel')).toHaveCount(0);

    await page.getByTestId('margin-tab-page').click();
    await expect(page.getByTestId('comic-margin-panel')).toBeVisible();
    await page.getByTestId('rhythm-cell-0').click();
    await expect(page.getByTestId('margin-page-heading')).toContainText('p. 1');

    await page.getByTestId('storyboard-mode-board').click();
    await page.getByTestId('storyboard-card-0').click();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);

    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('storyboard-bar')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-read')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.keyboard.press('ControlOrMeta+.');
    await expect(page.getByTestId('storyboard-board')).toHaveCount(0);
    await expect(page.getByTestId('focus-hint')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.keyboard.press('ControlOrMeta+Shift+f');
    const searchInput = page.getByTestId('search-input');
    await expect(searchInput).toBeVisible();
    await searchInput.fill('Wide shot');
    await page.getByTestId('search-hit').first().click();
    await expect(page.getByTestId('storyboard-board')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-mode-board')).toBeVisible();
    await expect(ui(page).editor).toBeFocused();
    await expect.poll(() => page.evaluate(() => window.getSelection()?.toString() ?? '')).toContain('Wide shot');
  });

  test('pinnedRoughsField protects open-doc Undo and background Sync rebase; prune -> History restore brings rough back', async ({ page }) => {
    await createComicProject(page, 'Rough Guard');
    const docId = await firstDocId(page);
    await mock.hostFile(page, '/tmp/roughs/p01.png', { b64: MOCK_IMAGES.small.b64 });

    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await mock.dialog(page, '/tmp/roughs/p01.png');
    await openInspectorMenu(page, 'inspector-attach-rough');

    const listRoughs = () => page.evaluate(() => window.__kalemMock!.app.ipc.storyboardRoughsList());
    await expect.poll(listRoughs).toEqual(
      expect.arrayContaining([expect.objectContaining({ path: expect.stringMatching(/^_assets\/roughs\//) })]),
    );
    const roughPath = (await listRoughs()).find((a) => a.path.startsWith('_assets/roughs/'))!.path;

    await openFullScript(page);
    await expect(page.getByTestId('comic-rough-chip')).toHaveCount(1);
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain(roughPath.split('/').pop()!);

    await page.evaluate(async () => {
      await window.__kalemMock!.app.ipc.historyCheckpoint('manual');
    });

    await page.getByTestId('storyboard-mode-board').click();
    await page.getByTestId('storyboard-card-0').click();
    await openInspectorMenu(page, 'inspector-remove-rough');

    await advanceMockClock(page, 90_000_000);
    await openRefreshDialog(page);
    await page.getByTestId('prune-check-btn').click();
    await expect(page.getByTestId('prune-unused-empty')).toBeVisible();
    await expect(page.getByTestId('prune-unused-list')).toHaveCount(0);
    await page.getByTestId('refresh-roughs-dialog').getByRole('button', { name: 'Close' }).click();

    await page.getByTestId('storyboard-board').focus();
    await page.keyboard.press('ControlOrMeta+z');
    await openFullScript(page);
    await expect(page.getByTestId('comic-rough-chip')).toHaveCount(1);

    const newSceneBtn = ui(page).newScene;
    await newSceneBtn.click();
    await mock.externalEdit(page, docId, '## Page\n\n### Panel\nReplaced externally.\n');
    await openComicChapter(page, 'Chapter 1');
    await openFullScript(page);
    await expect(page.getByTestId('comic-rough-chip')).toHaveCount(0);
    await openRefreshDialog(page);
    await page.getByTestId('prune-check-btn').click();
    await expect(page.getByTestId('prune-unused-empty')).toBeVisible();
    await expect(page.getByTestId('prune-unused-list')).toHaveCount(0);
    await page.getByTestId('refresh-roughs-dialog').getByRole('button', { name: 'Close' }).click();

    const historyVersion = await page.evaluate(async (id) => {
      const versions = await window.__kalemMock!.app.ipc.historyList(id);
      return versions.at(-1)?.id ?? versions[0].id;
    }, docId);
    await page.evaluate(async (path) => {
      await window.__kalemMock!.app.ipc.storyboardPruneUnusedRoughs([path], []);
    }, roughPath);
    await expect.poll(async () => (await listRoughs()).some((a) => a.path === roughPath)).toBe(false);

    await mock.externalEdit(page, docId, `## Page\n![rough](../${roughPath})\n\n### Panel\nMissing check.\n`);
    await openComicChapter(page, 'Chapter 1');
    await expect(page.getByTestId('comic-rough-chip-missing')).toHaveCount(1);
    await page.getByTestId('storyboard-mode-board').click();
    await expect(page.getByTestId('card-missing-rough-0')).toHaveCount(1);

    await page.evaluate(async ([id, ver]) => {
      await window.__kalemMock!.app.ipc.historyRestore(id, ver);
    }, [docId, historyVersion] as const);
    await expect.poll(async () => (await listRoughs()).some((a) => a.path === roughPath)).toBe(true);
    await expect(page.getByTestId('card-missing-rough-0')).toHaveCount(0);
  });

  test('linked folder refresh flushes dirty doc, skips commit on save failure, and re-offers after post-commit Undo', async ({ page, guard }) => {
    const u = await createComicProject(page, 'Refresh Flow');
    await openFullScript(page);
    await mock.hostFile(page, '/tmp/csp/page_01.png', { b64: MOCK_IMAGES.small.b64 });

    await timers.hold(page, 'editor.autosave');
    await u.editor.click();
    await page.keyboard.type('Dirty before scan');

    await openRefreshDialog(page);
    await mock.dialog(page, '/tmp/csp');
    await page.getByTestId('refresh-pick-folder').click();
    await expect(page.getByTestId('refresh-folder-path')).toContainText('/tmp/csp');

    const markBeforeScan = await ipcMark(page);
    await page.getByTestId('refresh-scan-btn').click();
    await waitForIpc(page, 'doc_write', { since: markBeforeScan });
    await waitForIpc(page, 'storyboard_scan_linked_folder', { since: markBeforeScan });
    await expect(page.getByTestId('refresh-entry-0')).toContainText('page_01.png');

    guard.allow(/doc_write|Couldn't save|could not be saved|busy/i);
    await mock.failNext(page, 'doc_write', 'busy', 'file locked');
    const markBeforeFail = await ipcMark(page);
    await page.getByTestId('refresh-apply-btn').click();
    await waitForIpc(page, 'storyboard_apply_refresh', { since: markBeforeFail });
    const commitsAfterFail = await page.evaluate(
      (since) => (window.__kalemIpcLog ?? []).slice(since).filter((e) => e.cmd === 'storyboard_commit_refresh').length,
      markBeforeFail,
    );
    expect(commitsAfterFail).toBe(0);

    await timers.release(page, 'editor.autosave');
    await page.getByTestId('refresh-scan-btn').click();
    const markBeforeOk = await ipcMark(page);
    await page.getByTestId('refresh-apply-btn').click();
    await waitForIpc(page, 'storyboard_commit_refresh', { since: markBeforeOk });
    await expect(page.getByTestId('refresh-roughs-dialog')).toHaveCount(0);

    await openRefreshDialog(page);
    await page.getByTestId('refresh-scan-btn').click();
    await expect(page.getByTestId('refresh-entry-0')).toContainText(/Unchanged/i);
    await page.getByTestId('refresh-roughs-dialog').getByRole('button', { name: 'Close' }).click();

    await u.editor.click();
    await page.keyboard.press('ControlOrMeta+z');
    await openRefreshDialog(page);
    await page.getByTestId('refresh-scan-btn').click();
    await expect(page.getByTestId('refresh-entry-0')).toContainText(/Matched/i);
  });

  test('chapter sheet strips markup and saves .txt, 720px shows companion, and axe passes with 0 violations', async ({ page }) => {
    await createComicProject(page, 'Sheet & A11y');
    const docId = await firstDocId(page);
    await mock.externalEdit(
      page,
      docId,
      '## Page — Storm\n<!-- spread-meta: foo -->\n![rough](../_assets/roughs/missing.jpg)\n\n### Panel\nSFX: CRACK\nREN: **Hold** *still*!\nCAPTION: Rain pours.\n',
    );

    await openExportItem(page, 'storyboard-sheet-btn');
    const preview = page.getByTestId('sheet-body');
    await expect(preview).toContainText('REN: Hold still!');
    const text = await preview.textContent();
    expect(text).not.toContain('**Hold**');
    expect(text).not.toContain('spread-meta');
    expect(text).not.toContain('![rough]');

    await page.getByTestId('sheet-mode-balloons').click();
    await page.getByTestId('sheet-show-text').click();
    const rawBox = page.getByTestId('sheet-raw-text');
    await expect(rawBox).toHaveValue('Hold still!\n\nRain pours.');
    await page.getByTestId('sheet-include-sfx').check();
    await expect(rawBox).toHaveValue('CRACK\n\nHold still!\n\nRain pours.');
    expect(await axe(page, '[data-testid="chapter-sheet-dialog"]')).toEqual([]);

    await mock.dialog(page, '/tmp/ch01-balloons');
    await page.getByTestId('sheet-save-txt').click();
    await expect.poll(() => readMockHostFile(page, '/tmp/ch01-balloons.txt')).toBe(
      'CRACK\n\nHold still!\n\nRain pours.',
    );

    await page.getByTestId('sheet-show-text').click();
    await page.getByTestId('sheet-mode-lettering').click();
    await mock.dialog(page, '/tmp/ch01-sheet');
    await page.getByTestId('sheet-save-txt').click();
    await expect.poll(() => readMockHostFile(page, '/tmp/ch01-sheet.txt')).toContain('REN: Hold still!');

    expect(await axe(page, '[data-testid="chapter-sheet-dialog"]')).toEqual([]);
    await page.getByTestId('chapter-sheet-dialog').getByRole('button', { name: 'Close' }).click();

    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);

    await page.getByTestId('storyboard-mode-read').click();
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);

    await page.getByTestId('read-close').click();
    await openFullScript(page);
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
    await page.setViewportSize({ width: 720, height: 480 });
    await expect(page.getByTestId('storyboard-companion')).toBeVisible();
  });

  test('exports Artist Script and Rough Storyboard PDFs and passes axe', async ({ page }) => {
    await createComicProject(page, 'Pdf Book');
    await openExportItem(page, 'storyboard-pdf-btn');
    const dlg = page.getByTestId('comic-pdf-dialog');
    await expect(dlg).toBeVisible();
    expect(await axe(page, '[data-testid="comic-pdf-dialog"]')).toEqual([]);

    await mock.dialog(page, '/tmp/ch01-script');
    await page.getByTestId('comic-pdf-export-btn').click();
    await expect.poll(() => readMockHostFile(page, '/tmp/ch01-script.pdf')).toContain('%PDF-1.7');
    await expect(dlg).toHaveCount(0);
  });
});
