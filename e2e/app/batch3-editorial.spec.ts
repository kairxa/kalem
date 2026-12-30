import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { MOCK_DOCX_SOURCE } from '../../src/dev/mock-import';
import { mock } from '../helpers/ipc';
import { gotoWelcome, openSample, openScene } from '../helpers/ui';

test.describe('Batch 3: Editorial & Publishing Core (Desktop)', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test('imports a Word (.docx) document from Welcome', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await expect(u.import.sheet).toBeVisible();

    await u.import.kindRadio('docx').check();
    await mock.dialog(page, MOCK_DOCX_SOURCE);
    await u.import.choose.click();
    await expect(u.import.sourcePath).toHaveText(MOCK_DOCX_SOURCE);

    await mock.dialog(page, '/mock/projects');
    await u.import.run.click();
    await expect(u.import.report).toBeVisible();
    expect(await axe(page)).toEqual([]);
    await u.import.done.click();
    await expect(u.import.sheet).toBeHidden();
  });

  test('edits Author Notes, uses Copy for Web, reviews an editor Word file, and opens Book Interior Studio', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');

    await page.getByTestId('margin-details-toggle').click();
    await page.getByTestId('author-notes-toggle').click();
    const beforeNote = page.getByTestId('author-note-before');
    await expect(beforeNote).toBeVisible();
    await beforeNote.fill('Written on a rainy evening.');
    await beforeNote.blur();

    await page.getByTestId('project-menu-open').click();
    await page.getByTestId('project-web-copy').click();
    const webModal = page.getByTestId('web-copy-modal');
    await expect(webModal).toBeVisible();
    await expect(page.getByTestId('web-copy-note-before-btn')).toBeVisible();
    await page.getByTestId('web-copy-include-notes').check();
    await expect(page.getByTestId('web-copy-preview')).toContainText('Written on a rainy evening.');
    await page.getByTestId('web-copy-mode-html').click();
    await expect(page.getByTestId('web-copy-preview')).toContainText('<p>');
    expect(await axe(page)).toEqual([]);
    await page.getByTestId('web-copy-close').click();
    await expect(webModal).toBeHidden();

    await page.getByTestId('project-menu-open').click();
    await page.getByTestId('project-docx-review').click();
    const reviewSheet = page.getByTestId('docx-review-sheet');
    await expect(reviewSheet).toBeVisible();
    await mock.dialog(page, '/mock/sources/Edited.docx');
    await page.getByTestId('docx-review-pick').click();
    await expect(page.getByTestId('docx-review-scene')).toHaveCount(1);
    expect(await axe(page)).toEqual([]);
    await page.getByTestId('docx-review-apply').click();
    await expect(page.getByTestId('docx-review-result')).toContainText('Updated 1 scene');
    await page.getByTestId('docx-review-done').click();
    await expect(reviewSheet).toBeHidden();
    await expect(page.locator('.cm-content')).toContainText('(edited)');

    await page.getByTestId('compile-open').click();
    await expect(page.getByTestId('compile-sheet')).toBeVisible();
    await page.locator('[data-testid="compile-format"] input[data-format="pdf"]').check();
    await page.getByTestId('compile-book-studio-open').click();
    const studioModal = page.getByTestId('book-studio-modal');
    await expect(studioModal).toBeVisible();
    await expect(page.getByTestId('book-studio-stage')).toBeVisible();
    await expect(page.getByTestId('book-studio-page-counter')).toContainText('Page 1 of');
    await expect.poll(async () => {
      return page.evaluate(() => {
        const right = document.querySelector<HTMLCanvasElement>('[data-testid="book-studio-canvas-right"]');
        return right ? right.width : 0;
      });
    }).toBeGreaterThan(0);
    await page.getByTestId('book-studio-single').click();
    await page.getByTestId('book-studio-spread').click();
    await expect.poll(async () => {
      return page.evaluate(() => {
        const right = document.querySelector<HTMLCanvasElement>('[data-testid="book-studio-canvas-right"]');
        return right ? right.width : 0;
      });
    }).toBeGreaterThan(0);
    expect(await axe(page)).toEqual([]);
    await page.getByTestId('book-studio-done').click();
    await expect(studioModal).toBeHidden();
    await expect(page.getByTestId('compile-studio-summary')).toBeVisible();
  });
});
