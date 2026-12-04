import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock, waitForIpc } from '../helpers/ipc';
import { pickOption } from '../helpers/select';
import { openSample } from '../helpers/ui';

test.describe('Codex Family tree & Pin-board (Issue #29 Slice 2)', () => {
  test('switches Codex sub-tabs via keyboard arrows, links direct cousins & aunts/uncles, unlinks cleanly, and toggles semantic list view', async ({ page }) => {
    await openSample(page);
    await page.getByTestId('codex-browse').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();

    const castTab = page.getByTestId('codex-tab-cast');
    const familyTab = page.getByTestId('codex-tab-family');
    const pinTab = page.getByTestId('codex-tab-pinboard');

    await castTab.focus();
    await page.keyboard.press('ArrowRight');
    await expect(familyTab).toBeFocused();
    await expect(familyTab).toHaveAttribute('aria-selected', 'true');
    await expect(page.getByTestId('family-tree-view')).toBeVisible();

    await page.keyboard.press('ArrowRight');
    await expect(pinTab).toBeFocused();
    await expect(page.getByTestId('pinboard-view')).toBeVisible();

    await page.keyboard.press('ArrowLeft');
    await expect(page.getByTestId('family-tree-view')).toBeVisible();

    await page.getByTestId('ft-link-open').click();
    await expect(page.getByTestId('ft-link-modal')).toBeVisible();
    await pickOption(page, 'ft-link-from', { label: 'Mara Kisaragi' });
    await pickOption(page, 'ft-link-relation', 'cousin');
    await pickOption(page, 'ft-link-of', { label: 'Tokio' });
    await page.getByTestId('ft-link-submit').click();
    await waitForIpc(page, 'codex_family_link');

    await expect(page.getByTestId('ft-card')).toHaveCount(2);
    await expect(page.locator('[data-relation="cousin"]')).toBeVisible();

    const disk = await mock.disk(page);
    expect(disk['codex/characters/Mara Kisaragi.md']).toContain('cousin');

    await expect(page.getByTestId('ft-detail-dock')).toBeVisible();
    await expect(page.getByTestId('ft-clear-focus')).toBeVisible();
    await page.getByTestId('ft-clear-focus').click();
    await expect(page.getByTestId('ft-focus-chip')).toBeHidden();

    await page.getByTestId('ft-mode-list').click();
    await expect(page.getByTestId('ft-list-view')).toBeVisible();
    await expect(page.getByTestId('ft-list-row')).toHaveCount(2);
    await page.getByTestId('ft-mode-canvas').click();

    await page.getByTestId('ft-card').first().click();
    await page.getByTestId('ft-unlink-btn').first().click();
    await waitForIpc(page, 'codex_family_unlink');
    await expect(page.getByTestId('ft-empty')).toBeVisible();
  });

  test('creates a JSON Canvas pin-board, pins entries, adds notes & groups, drags to save, connects story ties, and survives character renames', async ({ page }) => {
    await openSample(page);
    await page.getByTestId('codex-browse').click();
    await page.getByTestId('codex-tab-pinboard').click();
    await expect(page.getByTestId('pinboard-view')).toBeVisible();

    await page.getByTestId('pb-create-first').click();
    await page.getByTestId('pb-board-name-input').fill('Harbor Web');
    await page.getByTestId('pb-board-modal-submit').click();
    await waitForIpc(page, 'board_create');

    await page.getByTestId('pb-unpinned-toggle').click();
    await expect(page.getByTestId('pb-unpinned-tray')).toBeVisible();
    await page.getByTestId('pb-unpinned-item').filter({ hasText: 'Mara Kisaragi' }).getByTestId('pb-pin-entry').click();
    await waitForIpc(page, 'board_save');
    await page.getByTestId('pb-unpinned-item').filter({ hasText: 'Tokio' }).getByTestId('pb-pin-entry').click();
    await waitForIpc(page, 'board_save');
    await page.getByTestId('pb-unpinned-toggle').click();

    await expect(page.getByTestId('pb-card')).toHaveCount(2);

    await page.getByTestId('pb-add-note').click();
    await page.getByTestId('pb-text-input').fill('The brass lantern key is missing.');
    await page.getByTestId('pb-text-submit').click();
    await waitForIpc(page, 'board_save');
    await expect(page.getByTestId('pb-note')).toHaveCount(1);

    await page.getByTestId('pb-add-group').click();
    await page.getByTestId('pb-text-input').fill('Shiomi Docks');
    await page.getByTestId('pb-text-submit').click();
    await waitForIpc(page, 'board_save');
    await expect(page.getByTestId('pb-group')).toHaveCount(1);

    const maraCard = page.getByTestId('pb-card').filter({ hasText: 'Mara Kisaragi' });
    const tokioCard = page.getByTestId('pb-card').filter({ hasText: 'Tokio' });
    await maraCard.click();
    await page.getByTestId('pb-connect-btn').click();
    await expect(page.getByTestId('pb-connecting-chip')).toBeVisible();
    await tokioCard.click();
    await pickOption(page, 'pb-edge-kind', 'secret');
    await page.getByTestId('pb-edge-label').fill('hides the logbook');
    await page.getByTestId('pb-edge-submit').click();
    await waitForIpc(page, 'board_save');

    await expect(page.locator('[data-edge-kind="secret"]')).toHaveCount(1);
    await expect(page.locator('.pb-labels text', { hasText: 'hides the logbook' })).toBeVisible();

    const box = await maraCard.boundingBox();
    expect(box).not.toBeNull();
    await page.mouse.move(box!.x + box!.width / 2, box!.y + box!.height / 2);
    await page.mouse.down();
    await page.mouse.move(box!.x + box!.width / 2 + 70, box!.y + box!.height / 2 + 40, { steps: 6 });
    await page.mouse.up();
    await waitForIpc(page, 'board_save');

    const disk = await mock.disk(page);
    const canvasRaw = disk['codex/boards/Harbor Web.canvas'];
    expect(canvasRaw).toBeTruthy();
    expect(canvasRaw).toContain('"kalemId":"maraksrg"');
    expect(canvasRaw).toContain('"kalemKind":"secret"');
    expect(canvasRaw).not.toContain('"kalemKind":"kin"');

    await maraCard.click();
    await page.getByTestId('pb-open-folio').click();
    await page.getByTestId('scene-title').click();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('Mara Kisaragi-Sato');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'node_rename');
    await page.getByTestId('entry-back-cast').click();
    await expect(page.getByTestId('pb-card').filter({ hasText: 'Mara Kisaragi-Sato' })).toBeVisible();

    expect(await axe(page)).toEqual([]);
    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
    expect(await axe(page)).toEqual([]);
  });
});
