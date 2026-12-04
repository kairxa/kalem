import { expect, test } from '../fixtures';
import { axe, axeOnGlass } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { callsSince, ipcCalls, ipcMark, mock } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

const marker = 'private-sync-marker-782';
const title = 'private-book-marker-593';
for (const lang of ['en', 'id'] as const) {
  for (const theme of ['dark', 'light', 'glass'] as const) {
    test.describe(`Sync report ${lang} ${theme}`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, vibrancy: 'mica', sync: { book: 'synced', account: 'trial', notices: [] }, settings: { locale: lang, theme } } });
      if (theme === 'dark') {
        test('a cleared offer returns focus to the Sync heading', async ({ page }) => {
          await openSample(page);
          await mock.syncPush(page, 'stop-410');
          await openSettings(page, 'sync');
          const offer = page.getByTestId('sync-stop-410').getByTestId('sync-report-offer');
          await offer.click();
          const report = page.getByTestId('report-sheet');
          await expect(report.getByTestId('report-story')).toBeFocused();
          await mock.syncPush(page, 'synced');
          await report.getByTestId('report-close').click();
          await expect(page.locator('#sync-settings-heading')).toBeFocused();
          await expect(offer).toHaveCount(0);
        });
      }
      for (const home of theme === 'glass' ? ['410'] : ['410', 'day', 'failed_apply', 'unopenable']) {
        test(`the ${home} offer opens Report and gets focus back`, async ({ page }) => {
          await openSample(page);
          await page.evaluate((value) => {
            const mock = window.__kalemMock!;
            mock.backend.open!.info.title = value;
            mock.app.project.info = { ...mock.app.project.info!, title: value };
          }, title);
          await expect(page.getByTestId('crumb')).toContainText(title);
          const isStop = home === '410' || home === 'day';
          if (isStop) await mock.syncPush(page, home === 'day' ? 'limits-day' : 'stop-410');
          await mock.syncNotice(page, isStop ? 'unopenable' : home, marker);
          if (home === 'unopenable') await mock.syncNotice(page, 'failed_apply', 'Platform at Dusk');
          await openSettings(page, 'sync');
          const row = page.locator('[data-testid="sync-row"]').filter({ hasText: marker });
          await expect(row).toBeVisible();
          const section = isStop ? page.getByTestId(`sync-stop-${home}`) : row;
          const offer = section.getByTestId('sync-report-offer');
          await expect(offer).toHaveAccessibleName(t(lang, 'report.open'));
          const siblingAction = isStop
            ? section.getByTestId('sync-retry')
            : page.getByTestId('sync-attention').getByTestId('sync-row-retry');
          const style = (el: Element) => {
            const css = getComputedStyle(el);
            return [css.color, css.fontSize, css.borderRadius, css.paddingInlineStart];
          };
          await expect(siblingAction).toBeVisible();
          expect(await offer.evaluate(style)).toEqual(await siblingAction.evaluate(style));
          await offer.click();
          const report = page.getByTestId('report-sheet');
          await expect(report).toBeVisible();
          await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
          const story = report.getByTestId('report-story');
          await expect(story).toBeFocused();
          await report.getByTestId('report-details').locator('summary').click();
          await expect(report.getByTestId('report-sync-states')).toContainText('run:running');
          await expect(report.getByTestId('report-details')).not.toContainText(marker);
          await expect(report.getByTestId('report-details')).not.toContainText(title);
          expect(await ipcCalls(page, 'sync_report_context')).toHaveLength(0);
          if (home === '410') {
            const scan = theme === 'glass' ? axeOnGlass : axe;
            expect(await scan(page, '[data-testid="report-sheet"]')).toEqual([]);
            await story.fill('The problem returns when I reopen the app.');
            const mark = await ipcMark(page);
            await report.getByTestId('report-send').click();
            await expect(report.getByTestId('report-sent').getByRole('button')).toBeFocused();
            const [call] = await callsSince(page, 'report_send', mark);
            expect(call?.args).toBeDefined();
            const sentReport = (call.args as { report: { sync_states?: string[] } }).report;
            expect(sentReport.sync_states).toContain('pause:reconcile_410');
            expect(JSON.stringify(call.args)).not.toContain(marker);
            expect(JSON.stringify(call.args)).not.toContain(title);
            expect(JSON.stringify(call.args)).not.toContain('"context"');
          }
          await page.keyboard.press('Escape');
          await expect(report).toHaveCount(0);
          await expect(offer).toBeFocused();
        });
      }
    });
  }
}
