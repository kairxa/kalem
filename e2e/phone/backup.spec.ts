import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '../fixtures';
import { openMobileContents, openMobileSample } from '../helpers/mobile';
import { ui } from '../helpers/ui';

test.describe('Android .zip project backup export & restore', () => {
  test('phone Contents Save backup & Welcome Restore backup cover pre-picker disclosure, saved, cancelled, and axe', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');

    const restoreBtn = page.getByTestId('welcome-backup-restore');
    await expect(restoreBtn).toBeVisible();

    await page.evaluate(() => {
      (window as unknown as Record<string, unknown>).__kalemMockBackupImport = () => ({ kind: 'cancelled' });
    });
    await restoreBtn.click();
    await expect(ui(page).welcome).toBeVisible();

    await page.evaluate(() => {
      delete (window as unknown as Record<string, unknown>).__kalemMockBackupImport;
    });
    await restoreBtn.click();
    await expect(page.getByTestId('toast').last()).toContainText('Restored Backup');

    await openMobileSample(page);
    await openMobileContents(page);
    const saveBtn = page.getByTestId('mobile-backup-save');
    await expect(saveBtn).toBeVisible();

    const axe = await new AxeBuilder({ page }).include('[data-testid="mobile-backup-save"]').analyze();
    expect(axe.violations).toEqual([]);

    await saveBtn.click();
    await expect(page.getByTestId('confirm-sheet')).toBeVisible();
    await expect(page.getByTestId('confirm-note')).toContainText('unencrypted .zip');
    await page.getByTestId('confirm-ok').click();
    await expect(page.getByTestId('toast').last()).toContainText('not encrypted');
  });

  test('tablet-landscape Titlebar Save backup, BackupTooLarge error, and warning toast', async ({ page, guard }) => {
    guard.allow(/project_import_backup rejected/);
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');

    const restoreBtn = page.getByTestId('welcome-backup-restore');
    await page.evaluate(() => {
      (window as unknown as Record<string, unknown>).__kalemMockBackupImport = () => {
        throw { kind: 'backup_too_large', message: 'Backup archive exceeds 100 MiB' };
      };
    });
    await restoreBtn.click();
    await expect(page.getByTestId('toast').last()).toContainText('100 MB');

    await page.evaluate(() => {
      (window as unknown as Record<string, unknown>).__kalemMockBackupImport = (
        create: (title?: string) => unknown,
      ) => ({
        kind: 'restored',
        snapshot: create('Synced Novel'),
        warning: 'recent_not_saved',
      });
    });
    await restoreBtn.click();
    await expect(page.getByTestId('toast').filter({ hasText: 'recent list' })).toBeVisible();

    await page.getByTestId('project-menu-open').click();
    const menuSave = page.getByTestId('project-backup-save');
    await expect(menuSave).toBeVisible();
    await menuSave.click();
    await expect(page.getByTestId('confirm-sheet')).toBeVisible();
    await expect(page.getByTestId('confirm-note')).toContainText('unencrypted .zip');
    await page.getByTestId('confirm-ok').click();
    await expect(page.getByTestId('toast').last()).toContainText('not encrypted');
  });

  test.describe('Indonesian UI', () => {
    test.use({ mockConfig: { settings: { locale: 'id' } } });

    test('Indonesian pre-picker disclosure, export toast, and restore flow work', async ({ page }) => {
      await page.goto('/');
      const restoreBtn = page.getByTestId('welcome-backup-restore');
      await expect(restoreBtn).toContainText('Pulihkan cadangan');
      await restoreBtn.click();
      const restoredToast = page.getByTestId('toast').last();
      await expect(restoredToast).toContainText('Restored Backup');
      await expect(restoredToast).toContainText('dipulihkan sebagai salinan baru');

      await openMobileSample(page);
      await openMobileContents(page);
      await page.getByTestId('mobile-backup-save').click();
      await expect(page.getByTestId('confirm-sheet')).toBeVisible();
      await expect(page.getByTestId('confirm-note')).toContainText('tidak terenkripsi');
      await page.getByTestId('confirm-ok').click();
      await expect(page.getByTestId('toast').last()).toContainText('tidak terenkripsi');
    });
  });

  test('pinned Contents book bar exposes All books and Android Welcome deletes local book with confirmation', async ({ page }) => {
    await openMobileSample(page);
    await openMobileContents(page);
    await expect(page.getByTestId('mobile-book-bar')).toBeVisible();
    await expect(page.getByTestId('mobile-contents-book-title')).toContainText('The Lantern Ferry');
    await page.getByTestId('project-close').click();
    await expect(page.getByTestId('welcome')).toBeVisible();
    await expect(page.getByTestId('recent-delete')).toHaveCount(1);
    await page.getByTestId('recent-delete').first().click();
    await expect(page.getByTestId('confirm-sheet')).toBeVisible();
    await expect(page.getByTestId('confirm-note')).toContainText('Local History');
    await page.getByTestId('confirm-ok').click();
    await expect(page.getByTestId('recent-row')).toHaveCount(0);
  });
});
