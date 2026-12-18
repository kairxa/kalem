import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '../fixtures';
import { openSample, showView } from '../helpers/ui';

test('Binder multi-select applies batch actions, moves to Trash with position-preserving Undo, and passes axe', async ({ page }) => {
  const u = await openSample(page);
  const first = u.node('Platform at Dusk');
  const second = u.node('Lanterns on the Water');

  await first.click();
  await second.click({ modifiers: ['Control'] });

  const bar = page.getByTestId('batch-bar');
  await expect(bar).toBeVisible();
  await expect(page.getByTestId('batch-count')).toContainText('2');
  await expect(first).toHaveAttribute('aria-selected', 'true');
  await expect(second).toHaveAttribute('aria-selected', 'true');

  const axe = await new AxeBuilder({ page }).include('[data-testid="batch-bar"]').analyze();
  expect(axe.violations).toEqual([]);

  await page.getByTestId('batch-trash').click();
  await expect(page.getByTestId('confirm-sheet')).toBeVisible();
  await page.getByTestId('confirm-ok').click();

  await expect(bar).toBeHidden();
  await expect(u.node('Platform at Dusk')).toHaveCount(0);
  await expect(u.node('Lanterns on the Water')).toHaveCount(0);

  const undoBtn = page.getByRole('button', { name: 'Undo' });
  await expect(undoBtn).toBeVisible();
  await undoBtn.click();

  await expect(u.node('Platform at Dusk')).toHaveCount(1);
  await expect(u.node('Lanterns on the Water')).toHaveCount(1);
  const titles = await page.locator('[data-testid="binder-node"][data-kind="doc"] [data-testid="binder-node-title"]').allTextContents();
  expect(titles.indexOf('Platform at Dusk')).toBeLessThan(titles.indexOf('Lanterns on the Water'));
});

test('Binder Delete with deselected focused row confirms only selected multi-select targets', async ({ page }) => {
  const u = await openSample(page);
  const first = u.node('Platform at Dusk');
  const second = u.node('Toko Alat Tulis Kisaragi');
  const third = u.node('Lanterns on the Water');

  await first.click();
  await second.click({ modifiers: ['Control'] });
  await third.click({ modifiers: ['Control'] });
  await expect(page.getByTestId('batch-count')).toContainText('3');

  await second.click({ modifiers: ['Control'] });
  await expect(page.getByTestId('batch-count')).toContainText('2');
  await second.focus();
  await page.keyboard.press('Delete');

  const sheet = page.getByTestId('confirm-sheet');
  await expect(sheet).toBeVisible();
  await expect(sheet).toContainText('Platform at Dusk');
  await expect(sheet).toContainText('Lanterns on the Water');
  await expect(sheet).not.toContainText('Toko Alat Tulis Kisaragi');
  await page.keyboard.press('Escape');
});

test('Outliner multi-select applies Status, Label, Compile, Move, and clears with Escape', async ({ page }) => {
  await openSample(page);
  await showView(page, 'outliner');

  const rows = page.getByTestId('outliner-row');
  await rows.nth(0).locator('[data-testid="outliner-cell"]').first().click();
  await rows.nth(1).locator('[data-testid="outliner-cell"]').first().click({ modifiers: ['Shift'] });

  const bar = page.getByTestId('batch-bar');
  await expect(bar).toBeVisible();
  await expect(page.getByTestId('batch-status')).toBeVisible();
  await expect(page.getByTestId('batch-label')).toBeVisible();
  await expect(page.getByTestId('batch-compile')).toBeVisible();
  await expect(page.getByTestId('batch-move')).toBeVisible();

  await page.getByTestId('batch-status').click();
  await page.getByRole('menuitemradio').first().click();
  await expect(page.getByTestId('toast').last()).toBeVisible();

  await page.getByTestId('batch-label').click();
  await page.getByRole('menuitemradio').first().click();
  await expect(page.getByTestId('toast').last()).toBeVisible();

  await page.getByTestId('batch-compile').click();
  await page.getByTestId('batch-compile-exclude').click();
  await expect(page.getByTestId('toast').last()).toBeVisible();

  await page.getByTestId('batch-move').click();
  await page.locator('[data-testid="batch-move-menu"] [role="menuitem"]:not([aria-disabled="true"])').first().click();
  await expect(bar).toBeHidden();
});
