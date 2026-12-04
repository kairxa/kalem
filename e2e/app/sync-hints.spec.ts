import { expect, test } from '../fixtures';
import { callsSince, ipcMark, mock } from '../helpers/ipc';
import { openSample, openScene } from '../helpers/ui';

const SYNC_SEED = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

for (const lang of ['en', 'id'] as const) {
  test.describe(`sync hints ${lang}`, () => {
    test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

    test('a scene switch sends one scene_switch with its id; none without a synced book', async ({ page }) => {
      await openSample(page);
      const mark = await ipcMark(page);
      await openScene(page, 'Platform at Dusk');
      const id = await mock.findId(page, 'Platform at Dusk');
      const switches = await callsSince(page, 'sync_hint', mark);
      expect(switches).toHaveLength(1);
      expect(switches[0].args).toEqual({ hint: { kind: 'scene_switch', node_id: id } });
      await openScene(page, 'Cap Pos');
      const id2 = await mock.findId(page, 'Cap Pos');
      const switches2 = await callsSince(page, 'sync_hint', mark);
      expect(switches2).toHaveLength(2);
      expect(switches2[1].args).toEqual({ hint: { kind: 'scene_switch', node_id: id2 } });
      await mock.syncPush(page, 'window-off');
      const mark2 = await ipcMark(page);
      await openScene(page, 'Kai Returns');
      expect(await callsSince(page, 'sync_hint', mark2)).toHaveLength(0);
    });

    test('hide and wake send hidden and open, each once', async ({ page }) => {
      await openSample(page);
      const mark = await ipcMark(page);
      await page.evaluate(() => {
        Object.defineProperty(document, 'hidden', { value: true, configurable: true });
        document.dispatchEvent(new Event('visibilitychange'));
      });
      await page.evaluate(() => {
        Object.defineProperty(document, 'hidden', { value: false, configurable: true });
        document.dispatchEvent(new Event('visibilitychange'));
      });
      const hints = await callsSince(page, 'sync_hint', mark);
      expect(hints.map((h) => h.args)).toEqual([{ hint: { kind: 'hidden' } }, { hint: { kind: 'open' } }]);
    });

    test('focus sends sync_focus, once per focus', async ({ page }) => {
      await openSample(page);
      const mark = await ipcMark(page);
      await page.evaluate(() => window.dispatchEvent(new Event('focus')));
      await page.evaluate(() => window.dispatchEvent(new Event('focus')));
      expect(await callsSince(page, 'sync_focus', mark)).toHaveLength(2);
    });

    test('close sends one close per page', async ({ page }) => {
      await openSample(page);
      const mark = await ipcMark(page);
      await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
      await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
      const hints = await callsSince(page, 'sync_hint', mark);
      expect(hints.map((h) => h.args)).toEqual([{ hint: { kind: 'close' } }]);
    });

    test('online reaches Sync while hidden without sending focus', async ({ page }) => {
      await openSample(page);
      const mark = await ipcMark(page);
      await page.evaluate(() => {
        Object.defineProperty(document, 'hidden', { value: true, configurable: true });
        window.dispatchEvent(new Event('online'));
      });
      expect((await callsSince(page, 'sync_hint', mark)).map((h) => h.args)).toEqual([{ hint: { kind: 'online' } }]);
      expect(await callsSince(page, 'sync_focus', mark)).toHaveLength(0);
    });

    test('window events send with no synced book (scene switches do not)', async ({ page }) => {
      await openSample(page);
      await mock.syncPush(page, 'window-off');
      const mark = await ipcMark(page);
      await page.evaluate(() => {
        Object.defineProperty(document, 'hidden', { value: true, configurable: true });
        document.dispatchEvent(new Event('visibilitychange'));
        window.dispatchEvent(new Event('focus'));
        window.dispatchEvent(new Event('pagehide'));
      });
      const hints = await callsSince(page, 'sync_hint', mark);
      expect(hints.map((h) => h.args)).toEqual([{ hint: { kind: 'hidden' } }, { hint: { kind: 'close' } }]);
      expect(await callsSince(page, 'sync_focus', mark)).toHaveLength(1);
    });
  });
}
