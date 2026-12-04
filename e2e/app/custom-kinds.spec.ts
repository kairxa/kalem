import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock, waitForIpc } from '../helpers/ipc';
import { openSample, openScene } from '../helpers/ui';

const group = (page: Page, key: string) => page.locator(`[data-testid="codex-group"][data-kind="${key}"]`);
const sheet = (page: Page) => page.getByTestId('codex-kind-sheet');

async function makeKind(page: Page, name: string, ink?: string) {
  await page.getByTestId('codex-new').click();
  await page.getByTestId('codex-new-custom').click();
  await expect(sheet(page)).toBeVisible();
  await expect(page.getByTestId('codex-kind-name')).toBeFocused();
  await page.getByTestId('codex-kind-name').fill(name);
  if (ink) await sheet(page).locator(`input[data-ink="${ink}"]`).check();
  await page.getByTestId('codex-kind-save').click();
  await expect(sheet(page)).toHaveCount(0);
}

test.describe('custom Codex kinds', () => {
  test('Custom… makes a kind with a name and a colour, then its first entry in its own group, in rename', async ({ page }) => {
    await openSample(page);
    await makeKind(page, 'Creatures', 'fuji');
    const made = await waitForIpc(page, 'codex_kind_create');
    expect(made.args).toEqual({ name: 'Creatures', color: 'fuji' });
    const entry = await waitForIpc(page, 'codex_create');
    expect(entry.args).toMatchObject({ kind: 'custom', customKind: 'creatures', title: 'New Creatures entry' });
    const g = group(page, 'custom:creatures');
    await expect(g.getByTestId('codex-filter')).toHaveText('Creatures');
    const box = page.getByTestId('codex-rename-input');
    await expect(box).toBeFocused();
    await page.keyboard.press('Control+A');
    await page.keyboard.type('Gryphon');
    await page.keyboard.press('Enter');
    const row = g.getByTestId('codex-row');
    await expect(row).toHaveText('Gryphon');
    await expect(row.locator('.tile, [class*="tile"]').first()).toHaveClass(/fuji/);
    await row.click();
    await expect(page.getByTestId('entry-kicker')).toContainText('Creatures');
    await expect(page.getByTestId('entry-kind').locator('input[data-kind="custom:creatures"]')).toBeChecked();
    await page.getByTestId('codex-new').click();
    const kinds = await page.locator('[data-testid="codex-new-kind"]').evaluateAll((els) => els.map((e) => e.textContent?.trim()));
    expect(kinds).toEqual(['Character', 'Place', 'Item', 'Lore', 'Creatures']);
    await page.keyboard.press('Escape');
  });

  test('a name is checked: blank, a built-in kind, or one taken; Esc closes and the keys go back to +', async ({ page }) => {
    await openSample(page);
    await makeKind(page, 'Factions');
    await page.getByTestId('codex-new').click();
    await page.getByTestId('codex-new-custom').click();
    const name = page.getByTestId('codex-kind-name');
    await page.getByTestId('codex-kind-save').click();
    await expect(page.getByTestId('codex-kind-name-error')).toHaveText('Give the kind a name.');
    await expect(name).toHaveAttribute('aria-invalid', 'true');
    for (const [typed, said] of [
      ['Characters', "There's already a kind called Characters."],
      ['factions', "There's already a kind called factions."],
      ['x'.repeat(41), 'Keep it to 40 characters or fewer.'],
    ]) {
      await name.fill(typed);
      await expect(page.getByTestId('codex-kind-name-error')).toHaveText(said);
    }
    expect(await axe(page, '[data-testid="codex-kind-sheet"]')).toEqual([]);
    await page.keyboard.press('Escape');
    await expect(sheet(page)).toHaveCount(0);
    await expect(page.getByTestId('codex-new')).toBeFocused();
  });

  test('an entry switches to a custom kind and back from its margin; the file moves, the id stays', async ({ page }) => {
    await openSample(page);
    await makeKind(page, 'Creatures', 'fuji');
    await page.keyboard.press('Escape');
    const kai = page.locator('[data-testid="codex-row"]', { hasText: 'Kai Asano' });
    const id = await kai.getAttribute('data-entry-id');
    await kai.click();
    const kindRow = page.getByTestId('entry-kind');
    await kindRow.locator('input[data-kind="custom:creatures"]').check();
    const set = await waitForIpc(page, 'codex_set', { match: (c) => (c.args as { patch: { kind?: string } }).patch.kind === 'custom' });
    expect(set.args).toEqual({ id, patch: { kind: 'custom', custom_kind: 'creatures' } });
    await expect(group(page, 'custom:creatures').locator(`[data-entry-id="${id}"]`)).toBeVisible();
    const disk = Object.keys(await mock.disk(page));
    expect(disk.some((p) => p.endsWith('codex/custom/creatures/Kai Asano.md'))).toBe(true);
    await kindRow.locator('input[data-kind="character"]').check();
    await expect(group(page, 'character').locator(`[data-entry-id="${id}"]`)).toBeVisible();
  });

  test('the kind menu: rename relabels everywhere, a colour recolours, delete moves its entries first', async ({ page }) => {
    await openSample(page);
    await makeKind(page, 'Creatures', 'fuji');
    await page.keyboard.press('Escape');
    const g = group(page, 'custom:creatures');
    await g.hover();
    await g.getByTestId('codex-group-menu').click();
    await page.getByTestId('codex-kind-rename').click();
    await expect(page.getByTestId('codex-kind-name')).toHaveValue('Creatures');
    await page.getByTestId('codex-kind-name').fill('Beasts');
    await page.getByTestId('codex-kind-save').click();
    const renamed = await waitForIpc(page, 'codex_kind_set');
    expect(renamed.args).toEqual({ id: 'creatures', patch: { name: 'Beasts', color: 'fuji' } });
    await expect(g.getByTestId('codex-filter')).toHaveText('Beasts');
    await g.hover();
    await g.getByTestId('codex-group-menu').click();
    await page.getByTestId('codex-kind-menu-colour').click();
    await page.getByTestId('codex-kind-menu-colour-shu').click();
    await waitForIpc(page, 'codex_kind_set', { match: (c) => (c.args as { patch: { color?: string } }).patch.color === 'shu' });
    await expect(g.getByTestId('codex-row').locator('[class*="tile"]').first()).toHaveClass(/shu/);
    await expect(g.getByTestId('codex-group-menu')).toBeFocused();
    await g.hover();
    await g.getByTestId('codex-group-menu').click();
    await page.getByTestId('codex-kind-delete').click();
    await expect(sheet(page)).toContainText('Beasts still has 1 entry. Move it to:');
    expect(await axe(page, '[data-testid="codex-kind-sheet"]')).toEqual([]);
    await page.getByTestId('codex-kind-delete-confirm').click();
    const del = await waitForIpc(page, 'codex_kind_delete');
    expect(del.args).toEqual({ id: 'creatures', moveTo: { kind: 'character', custom_kind: null } });
    await expect(group(page, 'custom:creatures')).toHaveCount(0);
    await expect(group(page, 'character')).toContainText('New Creatures entry');
  });

  test('an empty kind: its group shows with a line, and deleting asks once', async ({ page }) => {
    await openSample(page);
    await page.evaluate(async () => {
      const { project } = window.__kalemMock!.app;
      await project.createKind('Spells', 'akari');
    });
    const g = group(page, 'custom:spells');
    await expect(g.getByTestId('codex-filter')).toHaveText('Spells');
    await expect(g.getByTestId('codex-kind-empty')).toHaveText('No entries yet.');
    await g.hover();
    await g.getByTestId('codex-group-menu').click();
    await page.getByTestId('codex-kind-delete').click();
    await expect(sheet(page)).toContainText('Delete Spells? It has no entries.');
    await expect(page.getByTestId('codex-kind-delete-confirm')).toBeFocused();
    await page.keyboard.press('Enter');
    const del = await waitForIpc(page, 'codex_kind_delete');
    expect(del.args).toEqual({ id: 'spells', moveTo: null });
    await expect(g).toHaveCount(0);
  });

  test('Ctrl+Shift+E: Custom… in the create popover makes a kind and picks it', async ({ page }) => {
    await openSample(page);
    await page.getByTestId('codex-row').first().click();
    await page.locator('.cm-content').click();
    await page.keyboard.press('End');
    await page.keyboard.type(' a gryphon');
    await page.keyboard.press('Shift+Control+ArrowLeft');
    await page.keyboard.press('Control+Shift+E');
    const pop = page.getByTestId('codex-create');
    await expect(pop).toBeVisible();
    await page.getByTestId('codex-create-custom').click();
    await page.getByTestId('codex-kind-name').fill('Creatures');
    await page.getByTestId('codex-kind-save').click();
    await expect(pop.locator('input[data-kind="custom:creatures"]')).toBeChecked();
    await page.getByTestId('codex-create-save').click();
    const made = await waitForIpc(page, 'codex_create');
    expect(made.args).toMatchObject({ kind: 'custom', customKind: 'creatures', title: 'gryphon' });
  });
});

test('review fix: the editor marks of a custom kind\'s entry take its colour and follow a recolour', async ({ page }) => {
  await openSample(page);
  await page.evaluate(async () => {
    const { project } = window.__kalemMock!.app;
    await project.createKind('Creatures', 'fuji');
  });
  const kai = page.locator('[data-testid="codex-row"]', { hasText: 'Kai Asano' });
  const id = (await kai.getAttribute('data-entry-id'))!;
  await page.evaluate(async (x) => {
    const { codex } = window.__kalemMock!.app;
    await codex.set(x, { kind: 'custom', custom_kind: 'creatures' });
  }, id);
  await openScene(page, 'Platform at Dusk');
  const mark = page.locator(`.cm-codex-mention[data-entry-id="${id}"]`).first();
  await expect(mark).toHaveAttribute('style', /--cx: var\(--fuji\)/);
  await page.evaluate(async () => {
    const { project } = window.__kalemMock!.app;
    await project.setKind('creatures', { color: 'shu' });
  });
  await expect(mark).toHaveAttribute('style', /--cx: var\(--shu\)/);
});
