import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { openSample, openScene } from '../helpers/ui';

test.describe('Batch 5: Series Universe & Inline Furigana', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test('inserts, edits, and removes furigana in never mode, and manages Series Codex + Timeline', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');

    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type('\n\n');

    await page.getByTestId('format-menu-open').click();
    await page.getByRole('menuitem', { name: /Ruby \/ Furigana/i }).click();
    const pop = page.getByTestId('furigana-popover');
    await expect(pop).toBeVisible();
    await page.getByTestId('furigana-base-input').fill('漢字');
    await page.getByTestId('furigana-reading-input').fill('かんじ');
    await page.getByTestId('furigana-apply').click();
    await expect(pop).toBeHidden();

    const rt = u.editor.locator('ruby.cm-ruby rt.cm-ruby-rt').first();
    await expect(rt).toBeVisible();
    await expect(rt).toHaveText('かんじ');

    await rt.click();
    await expect(pop).toBeVisible();
    await page.getByTestId('furigana-reading-input').fill('カンジ');
    await page.getByTestId('furigana-apply').click();
    await expect(pop).toBeHidden();
    await expect(u.editor.locator('ruby.cm-ruby rt.cm-ruby-rt').first()).toHaveText('カンジ');

    await u.editor.locator('ruby.cm-ruby rt.cm-ruby-rt').first().click();
    await expect(pop).toBeVisible();
    await page.getByTestId('furigana-remove').click();
    await expect(pop).toBeHidden();
    await expect(u.editor.locator('ruby.cm-ruby')).toHaveCount(0);

    await page.getByTestId('project-menu-open').click();
    await page.getByTestId('project-series').click();
    const modal = page.getByTestId('series-modal');
    await expect(modal).toBeVisible();
    await page.getByTestId('series-create-input').fill('Harbour Cycle');
    await page.getByTestId('series-create-submit').click();
    await expect(page.getByTestId('series-overview-title')).toHaveText('Harbour Cycle');

    await page.getByTestId('series-link-current').click();
    await expect(page.getByTestId('series-book-row')).toHaveCount(1);
    expect(await axe(page, '[data-testid="series-modal"]')).toEqual([]);

    await page.getByTestId('series-modal-close').click();
    await expect(modal).toBeHidden();

    await page.getByTestId('spine-codex').click();
    await page.getByTestId('codex-tab-series').click();
    await expect(page.getByTestId('series-codex-view')).toBeVisible();
    await expect(page.getByTestId('series-codex-row').first()).toBeVisible();
    expect(await axe(page, '[data-testid="series-codex-view"]')).toEqual([]);

    await page.getByTestId('series-sub-timeline').click();
    await expect(page.getByTestId('series-timeline')).toBeVisible();
    expect(await axe(page, '[data-testid="series-timeline"]')).toEqual([]);
  });
});
