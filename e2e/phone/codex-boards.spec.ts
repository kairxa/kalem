import { expect, test } from '../fixtures';
import { waitForIpc } from '../helpers/ipc';
import { openMobileContents, openMobileSample } from '../helpers/mobile';
import { pickOption } from '../helpers/select';

test.describe('Phone Family tree & Pin-board', () => {
  test('renders Family tree & Pin-board cleanly above bottom spine with 44px touch targets and bottom-sheet trays', async ({ page }) => {
    await openMobileSample(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();

    const familyTab = page.getByTestId('codex-tab-family');
    const tabBox = await familyTab.boundingBox();
    expect(tabBox!.height).toBeGreaterThanOrEqual(44);

    await familyTab.click();
    await expect(page.getByTestId('family-tree-view')).toBeVisible();

    const viewBox = await page.getByTestId('codex-view').boundingBox();
    const spineBox = await page.getByTestId('mobile-spine').boundingBox();
    expect(viewBox!.y + viewBox!.height).toBeLessThanOrEqual(spineBox!.y + 1);

    await page.getByTestId('ft-empty-link').click();
    await pickOption(page, 'ft-link-relation', 'cousin');
    await page.getByTestId('ft-link-submit').click();
    await waitForIpc(page, 'codex_family_link');
    await expect(page.getByTestId('ft-card')).toHaveCount(2);

    await page.getByTestId('codex-tab-pinboard').click();
    await expect(page.getByTestId('pinboard-view')).toBeVisible();
    await page.getByTestId('pb-create-first').click();
    await page.getByTestId('pb-board-name-input').fill('Phone Web');
    await page.getByTestId('pb-board-modal-submit').click();
    await waitForIpc(page, 'board_create');

    const moreBtn = page.getByTestId('pb-more-menu-btn');
    const moreBox = await moreBtn.boundingBox();
    expect(moreBox!.height).toBeGreaterThanOrEqual(44);
    expect(moreBox!.width).toBeGreaterThanOrEqual(44);
    await moreBtn.click();

    const unpinnedBtn = page.getByTestId('pb-unpinned-toggle');
    const btnBox = await unpinnedBtn.boundingBox();
    expect(btnBox!.height).toBeGreaterThanOrEqual(44);
    await unpinnedBtn.click();
    await expect(page.getByTestId('pb-unpinned-tray')).toBeVisible();
  });
});
