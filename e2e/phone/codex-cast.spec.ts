import { expect, test } from '../fixtures';
import { openMobileContents, openMobileSample } from '../helpers/mobile';

type MobileWindow = Window & {
  __kalemAndroidBack?: { press: () => boolean };
};

test.describe('Phone Cast & World gallery', () => {
  test('opens from Contents, defaults to compact list, toggles grid, and returns on Back', async ({ page }) => {
    await openMobileSample(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();

    await expect(page.getByTestId('codex-view')).toBeVisible();
    await expect(page.getByTestId('contents')).toBeHidden();
    await expect(page.getByTestId('cast-list').first()).toBeVisible();
    await expect(page.getByTestId('cast-list-row')).toHaveCount(7);
    await expect(page.getByTestId('cast-names-open')).toHaveCount(0);

    await page.getByTestId('cast-layout-grid').click();
    await expect(page.getByTestId('cast-grid').first()).toBeVisible();
    await expect(page.getByTestId('cast-card')).toHaveCount(7);

    await page.getByTestId('cast-card').filter({ hasText: 'Mara Kisaragi' }).click();
    await expect(page.getByTestId('phone-folio-lead')).toBeVisible();
    await expect(page.getByTestId('editor-host')).toBeVisible();
    await expect(page.getByTestId('phone-entry-details')).not.toHaveAttribute('open');

    const backToCast = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(backToCast).toBe(true);
    await expect(page.getByTestId('codex-view')).toBeVisible();

    const handled = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(handled).toBe(true);
    await expect(page.getByTestId('codex-view')).toBeHidden();
  });

  test('new entry without summary keeps summary placeholder anchored in the folio lead and opens details on tap', async ({ page }) => {
    await openMobileSample(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();
    await page.getByTestId('cast-new').click();
    await page.getByTestId('cast-new-menu').getByRole('menuitem', { name: 'Character' }).click();

    const lead = page.getByTestId('phone-folio-lead');
    const summary = page.getByTestId('phone-folio-summary');
    await expect(lead).toBeVisible();
    await expect(summary).toBeVisible();

    const boxes = await Promise.all([lead.boundingBox(), summary.boundingBox()]);
    expect(boxes[0]).not.toBeNull();
    expect(boxes[1]).not.toBeNull();
    expect(boxes[1]!.y).toBeGreaterThanOrEqual(boxes[0]!.y - 1);
    expect(boxes[1]!.y + boxes[1]!.height).toBeLessThanOrEqual(boxes[0]!.y + boxes[0]!.height + 1);
    expect(boxes[1]!.height).toBeGreaterThanOrEqual(44);

    await summary.click();
    await expect(page.getByTestId('phone-entry-details')).toHaveAttribute('open', '');
    await expect(page.getByTestId('entry-summary')).toBeFocused();
  });
});
