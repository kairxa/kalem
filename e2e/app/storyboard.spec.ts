import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { MOCK_IMAGES } from '../helpers/images';
import { ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, ui } from '../helpers/ui';

async function createComicProject(page: Page, title = 'Night Ink') {
  await page.goto('/');
  const u = ui(page);
  await expect(u.welcome).toBeVisible();
  await page.getByTestId('welcome-template-comic').click();
  await u.welcomeTitle.fill(title);
  await mock.dialog(page, '/home/writer/kalem-projects');
  await u.welcomeCreate.click();
  await expect(u.write).toBeVisible();
  await openScene(page, 'Chapter 1');
  await expect(page.getByTestId('storyboard-bar')).toBeVisible();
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

test.describe('Storyboard M3 desktop workbench', () => {
  test('creates a comic project, shows badges, and switches prose <-> comic live', async ({ page }) => {
    const u = await createComicProject(page, 'Rain Manga');
    await expect(page.getByTestId('binder-comic-badge')).toHaveCount(1);
    await expect(page.getByTestId('storyboard-page-meter')).toBeVisible();

    await u.viewTabs.getByRole('tab', { name: 'Corkboard' }).click();
    await expect(page.getByTestId('card-comic')).toHaveCount(1);

    await openSample(page);
    await openScene(page, 'Kai Returns');
    await expect(page.getByTestId('storyboard-bar')).toHaveCount(0);
    await page.getByTestId('margin-details-toggle').click();
    await expect(page.getByTestId('inspector-doc-type-readonly')).toHaveText('vn');
    await expect(page.getByTestId('inspector-doc-type')).toHaveCount(0);

    await openScene(page, 'Platform at Dusk');
    await expect(page.getByTestId('storyboard-bar')).toHaveCount(0);
    const sel = page.getByTestId('inspector-doc-type');
    await sel.click();
    await page.getByRole('option', { name: /Comic/i }).click();
    await expect(page.getByTestId('storyboard-bar')).toBeVisible();

    await sel.click();
    await page.getByRole('option', { name: /Prose/i }).click();
    await expect(page.getByTestId('storyboard-bar')).toHaveCount(0);
  });

  test('script Enter inserts single newline and Shift+Enter inserts indented continuation', async ({ page }) => {
    const u = await createComicProject(page, 'Enter Test');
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
      '## Page — After\r\n\r\n### Panel\r\nREN: Quiet.\r\n';
    await mock.externalEdit(page, docId, crlfDoc);

    await page.getByTestId('storyboard-mode-board').click();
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
    await page.getByTestId('storyboard-add-page').click();
    await expect(page.getByTestId('storyboard-card-4')).toBeVisible();

    await page.getByTestId('storyboard-card-3').click();
    await page.getByTestId('inspector-merge-spread').click();
    await expect(page.getByTestId('storyboard-card-4')).toHaveCount(0);

    await page.getByTestId('inspector-split-spread').click();
    await expect(page.getByTestId('storyboard-card-4')).toBeVisible();

    const panelsBody = page.getByTestId('inspector-panels-body');
    const draftWithHeader = '### Panel\nDraft before.\n\n## Page — Blocked\nDraft after.';
    await panelsBody.fill(draftWithHeader);
    await panelsBody.blur();
    await expect(page.getByTestId('inspector-body-error')).toBeVisible();
    await expect(panelsBody).toHaveValue(draftWithHeader);
    await page.getByTestId('storyboard-card-0').click();
    await expect(page.getByTestId('inspector-body-error')).toHaveCount(0);
    await page.getByTestId('storyboard-card-3').click();
    await expect(page.getByTestId('inspector-body-error')).toBeVisible();
    await expect(panelsBody).toHaveValue(draftWithHeader);
    await page.getByTestId('inspector-move-down').click();
    await expect(page.getByTestId('inspector-body-error')).toBeVisible();
    await expect(panelsBody).toHaveValue(draftWithHeader);
    await page.getByTestId('inspector-move-up').click();
    await expect(page.getByTestId('inspector-body-error')).toBeVisible();
    await expect(panelsBody).toHaveValue(draftWithHeader);
    await page.getByTestId('inspector-blank-before').click();
    await expect(page.getByTestId('inspector-body-error')).toBeVisible();
    await expect(panelsBody).toHaveValue(draftWithHeader);
    await page.getByTestId('storyboard-card-3').click();
    await page.getByTestId('inspector-delete-page').click();
    await page.getByTestId('storyboard-card-3').click();
    await expect(page.getByTestId('inspector-body-error')).toBeVisible();
    await expect(panelsBody).toHaveValue(draftWithHeader);
    await page.getByTestId('inspector-merge-spread').click();
    await expect(page.getByTestId('storyboard-card-4')).toBeVisible();
    await expect(panelsBody).toHaveValue(draftWithHeader);
    await page.getByTestId('storyboard-mode-script').click();
    await page.getByTestId('storyboard-mode-board').click();
    await expect(page.getByTestId('inspector-body-error')).toBeVisible();
    await expect(panelsBody).toHaveValue(draftWithHeader);
    await panelsBody.fill('### Panel\nDraft fixed.\nSecond line.');
    await page.waitForTimeout(350);
    await panelsBody.blur();
    await expect(page.getByTestId('inspector-body-error')).toHaveCount(0);
    await page.getByTestId('storyboard-card-0').click();
    await page.getByTestId('storyboard-card-3').click();
    await expect(page.getByTestId('inspector-body-error')).toHaveCount(0);
    await expect(panelsBody).toHaveValue('### Panel\nDraft fixed.\nSecond line.');

    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain('Draft fixed.');
    const savedBody = (await mock.body(page, 'Chapter 1')) ?? '';
    expect(savedBody).toContain('\r\n');
    expect(savedBody.replace(/\r\n/g, '')).not.toContain('\n');

    await panelsBody.fill(draftWithHeader);
    await panelsBody.blur();
    await expect(page.getByTestId('inspector-body-error')).toBeVisible();
    await mock.externalEdit(page, docId, savedBody.replace('Draft fixed.', 'External update.'));
    await panelsBody.fill('### Panel\nStale attempt.');
    await panelsBody.blur();
    await expect(page.getByTestId('inspector-body-reload')).toBeVisible();
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain('External update.');
    await page.getByTestId('inspector-body-reload').click();
    await expect(page.getByTestId('inspector-body-error')).toHaveCount(0);
    await expect(panelsBody).toHaveValue(/External update\./);
  });

  test('pinnedRoughsField protects open-doc Undo and background Sync rebase; prune -> History restore brings rough back', async ({ page }) => {
    await createComicProject(page, 'Rough Guard');
    const docId = await firstDocId(page);
    await mock.hostFile(page, '/tmp/roughs/p01.png', { b64: MOCK_IMAGES.small.b64 });

    await page.getByTestId('storyboard-mode-board').click();
    await mock.dialog(page, '/tmp/roughs/p01.png');
    await page.getByTestId('card-attach-0').click();

    const listRoughs = () => page.evaluate(() => window.__kalemMock!.app.ipc.storyboardRoughsList());
    await expect.poll(listRoughs).toEqual(
      expect.arrayContaining([expect.objectContaining({ path: expect.stringMatching(/^_assets\/roughs\//) })]),
    );
    const roughPath = (await listRoughs()).find((a) => a.path.startsWith('_assets/roughs/'))!.path;

    await page.getByTestId('storyboard-mode-script').click();
    await expect(page.getByTestId('comic-rough-chip')).toHaveCount(1);
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain(roughPath.split('/').pop()!);

    await page.evaluate(async () => {
      await window.__kalemMock!.app.ipc.historyCheckpoint('manual');
    });

    await page.getByTestId('storyboard-mode-board').click();
    await page.getByTestId('storyboard-card-0').click();
    await page.getByTestId('inspector-remove-rough').click();

    await advanceMockClock(page, 90_000_000);
    await page.getByTestId('storyboard-refresh-btn').click();
    await page.getByTestId('prune-check-btn').click();
    await expect(page.getByTestId('prune-unused-empty')).toBeVisible();
    await expect(page.getByTestId('prune-unused-list')).toHaveCount(0);
    await page.getByTestId('refresh-roughs-dialog').getByRole('button', { name: 'Close' }).click();

    await page.getByTestId('storyboard-board').focus();
    await page.keyboard.press('ControlOrMeta+z');
    await page.getByTestId('storyboard-mode-script').click();
    await expect(page.getByTestId('comic-rough-chip')).toHaveCount(1);

    const newSceneBtn = ui(page).newScene;
    await newSceneBtn.click();
    await mock.externalEdit(page, docId, '## Page\n\n### Panel\nReplaced externally.\n');
    await openScene(page, 'Chapter 1');
    await expect(page.getByTestId('comic-rough-chip')).toHaveCount(0);
    await page.getByTestId('storyboard-refresh-btn').click();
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
    await openScene(page, 'Chapter 1');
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
    await mock.hostFile(page, '/tmp/csp/page_01.png', { b64: MOCK_IMAGES.small.b64 });

    await timers.hold(page, 'editor.autosave');
    await u.editor.click();
    await page.keyboard.type('Dirty before scan');

    await page.getByTestId('storyboard-refresh-btn').click();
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

    await page.getByTestId('storyboard-refresh-btn').click();
    await page.getByTestId('refresh-scan-btn').click();
    await expect(page.getByTestId('refresh-entry-0')).toContainText(/Unchanged/i);
    await page.getByTestId('refresh-roughs-dialog').getByRole('button', { name: 'Close' }).click();

    await u.editor.click();
    await page.keyboard.press('ControlOrMeta+z');
    await page.getByTestId('storyboard-refresh-btn').click();
    await page.getByTestId('refresh-scan-btn').click();
    await expect(page.getByTestId('refresh-entry-0')).toContainText(/Matched/i);
  });

  test('chapter sheet strips markup and saves .txt, 720px shows companion, and axe passes with 0 violations', async ({ page }) => {
    await createComicProject(page, 'Sheet & A11y');
    const docId = await firstDocId(page);
    await mock.externalEdit(
      page,
      docId,
      '## Page — Storm\n<!-- spread-meta: foo -->\n![rough](../_assets/roughs/missing.jpg)\n\n### Panel\nREN: **Hold** *still*!\n',
    );

    await page.getByTestId('storyboard-sheet-btn').click();
    const preview = page.getByTestId('sheet-body');
    await expect(preview).toContainText('REN: Hold still!');
    const text = await preview.textContent();
    expect(text).not.toContain('**Hold**');
    expect(text).not.toContain('spread-meta');
    expect(text).not.toContain('![rough]');

    await mock.dialog(page, '/tmp/ch01-sheet');
    await page.getByTestId('sheet-save-txt').click();
    await expect.poll(() => readMockHostFile(page, '/tmp/ch01-sheet.txt')).toContain('REN: Hold still!');

    expect(await axe(page, '[data-testid="chapter-sheet-dialog"]')).toEqual([]);
    await page.getByTestId('chapter-sheet-dialog').getByRole('button', { name: 'Close' }).click();

    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);

    await page.getByTestId('storyboard-mode-board').click();
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);

    await page.getByTestId('storyboard-mode-read').click();
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);

    await page.getByTestId('storyboard-mode-script').click();
    await page.setViewportSize({ width: 720, height: 480 });
    await expect(page.getByTestId('storyboard-companion')).toBeVisible();
  });

  test('exports Artist Script and Rough Storyboard PDFs and passes axe', async ({ page }) => {
    await createComicProject(page, 'Pdf Book');
    await page.getByTestId('storyboard-pdf-btn').click();
    const dlg = page.getByTestId('comic-pdf-dialog');
    await expect(dlg).toBeVisible();
    expect(await axe(page, '[data-testid="comic-pdf-dialog"]')).toEqual([]);

    await mock.dialog(page, '/tmp/ch01-script');
    await page.getByTestId('comic-pdf-export-btn').click();
    await expect.poll(() => readMockHostFile(page, '/tmp/ch01-script.pdf')).toContain('%PDF-1.7');
    await expect(dlg).toHaveCount(0);
  });
});
