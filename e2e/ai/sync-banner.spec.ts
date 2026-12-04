import { expect, test } from '../fixtures';
import { openHome, openSceneWithModel } from '../helpers/aiTasks';
import { ts } from '../helpers/i18n';

for (const lang of ['en', 'id'] as const) {
  test.describe(`Sync banner beside AI ${lang}`, () => {
    test.use({
      mockConfig: {
        seed: 'ai-memory',
        capabilities: { sync: true },
        settings: { locale: lang },
        sync: { account: 'trial', notices: [{ id: 'urgent-ai', severity: 'urgent', effective_on: 1, has_link: true }] },
      },
    });

    test('Hide for now stays clickable with the AI panel docked', async ({ page }) => {
      await page.clock.setFixedTime(1_800_000_000_000);
      await openSceneWithModel(page, 'Platform at Dusk');
      const banner = page.getByRole('region', { name: ts(lang, 'sync.notices.region') });
      const hide = banner.getByRole('button', { name: ts(lang, 'sync.notices.hide') });
      await expect(hide).toBeVisible();
      const panel = await openHome(page);
      const hideBox = (await hide.boundingBox())!;
      const panelBox = (await panel.boundingBox())!;
      expect(hideBox.x + hideBox.width).toBeLessThanOrEqual(panelBox.x);
      await hide.click();
      await expect(banner).toHaveCount(0);
      await expect(panel).toBeVisible();
    });
  });
}
