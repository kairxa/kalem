import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, openSettings, settled } from '../helpers/ui';

const SYNC_SEED = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

test.describe('sync pill', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

      test('L4 thinning wait counts down only for the affected book', async ({ page }) => {
        const now = Date.UTC(2027, 0, 15, 8);
        const root = '/home/writer/kalem-projects/Second';
        const title = 'Second Book';
        await page.clock.setFixedTime(now);
        await openSample(page);
        await page.evaluate(async ({ root, title }) => {
          const { project } = window.__kalemMock!.app;
          const first = project.info!.root;
          await project.create(root, title);
          await project.open(first);
        }, { root, title });
        await timers.hold(page, 'sync.thinningCountdown');
        await timers.hold(page, 'sync.backoffCountdown');
        await mock.syncPush(page, 'synced', { book: { thinning_until: now + 40_000 } });
        const pill = page.getByTestId('sync-state');
        const wait = (seconds: number) => ts(lang, 'sync.history.thinningWait', {
          time: lang === 'en' ? `${seconds} seconds` : `${seconds} detik`,
        });
        await expect(pill).toHaveAttribute('data-kind', 'thinning');
        await expect(pill).toHaveAttribute('data-tone', 'warn');
        await expect(pill).toHaveAccessibleDescription(wait(40));
        expect(await axe(page, '[data-testid="sync-state"]')).toEqual([]);

        await openSettings(page, 'sync');
        const status = page.getByTestId('sync-status');
        await expect(status).toHaveText(wait(40));
        await expect(page.getByTestId('sync-row')).toHaveCount(0);
        await expect(page.getByTestId('sync-stops').locator('section')).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-status"]')).toEqual([]);

        await page.clock.setFixedTime(now + 20_000);
        expect(await timers.flush(page, 'sync.thinningCountdown')).toBe(1);
        expect(await timers.flush(page, 'sync.backoffCountdown')).toBe(1);
        await expect(pill).toHaveAttribute('title', wait(20));
        await expect(status).toHaveText(wait(20));

        await page.evaluate((root) => window.__kalemMock!.app.project.open(root), root);
        await expect(page.getByTestId('sync-book-open')).toContainText(title);
        await expect(pill).toHaveAttribute('data-kind', 'synced');
        await expect(status).toHaveText(ts(lang, 'sync.pill.syncedSentence'));
      });

      test('Synced holds its line while sync-ago is held, then ticks when flushed', async ({ page }) => {
        await openSample(page);
        const pill = page.getByTestId('sync-state');
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 59_000 });
        await expect(pill).toHaveText(ts(lang, 'sync.pill.syncedAgo', { ago: ts(lang, 'sync.ago.justNow') }));
        expect(await timers.pending(page, 'sync.ago')).toBe(1);
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 61_000 });
        const minute = lang === 'en' ? '1 minute ago' : '1 menit yang lalu';
        await expect(pill).toHaveText(ts(lang, 'sync.pill.syncedAgo', { ago: minute }));
        expect(await timers.flush(page, 'sync.ago')).toBe(1);
        await expect(pill).toHaveText(ts(lang, 'sync.pill.syncedAgo', { ago: minute }));
        await expect.poll(() => timers.pending(page, 'sync.ago')).toBe(1);
      });

      test('Syncing shows past the delay, bare for an ordinary round, and announces nothing', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const pill = page.getByTestId('sync-state');
        const status = page.getByTestId('sync-status');
        const announce = page.getByTestId('sync-announce');
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await expect(pill).toContainText(lang === 'en' ? 'Synced' : 'Tersinkron');
        await expect(status).toHaveText(ts(lang, 'sync.pill.syncedSentence'));
        await mock.syncPush(page, 'synced', { backgroundRound: true });
        await expect(pill).toContainText(lang === 'en' ? 'Synced' : 'Tersinkron');
        await expect(status).toHaveText(ts(lang, 'sync.pill.syncedSentence'));
        expect(await timers.pending(page, 'sync.syncingDelay')).toBe(1);
        expect(await timers.flush(page, 'sync.syncingDelay')).toBe(1);
        await expect(pill).toHaveText(ts(lang, 'sync.pill.syncing'));
        await expect(status).toHaveText(ts(lang, 'sync.pill.syncing'));
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await expect(pill).toContainText(lang === 'en' ? 'Synced' : 'Tersinkron');
        await expect(status).toHaveText(ts(lang, 'sync.pill.syncedSentence'));
        await expect(announce).toHaveText('');
      });

      test('every pill render after Saved stays pending until confirmation', async ({ page }) => {
        const u = await openSample(page);
        await openScene(page, 'Platform at Dusk');
        const pill = page.getByTestId('sync-state');
        await expect(pill).toHaveAttribute('data-kind', 'synced');
        const mark = await ipcMark(page);
        await page.clock.install();
        await page.keyboard.press('End');
        await page.keyboard.type(' Saved locally.');
        await expect(u.saveState).toHaveAttribute('data-state', 'dirty');
        await page.evaluate(() => {
          const transitions: { kind: string | undefined; description: string | null }[] = [];
          const observer = new MutationObserver(() => {
            const save = document.querySelector<HTMLElement>('[data-testid="save-state"]');
            const pill = document.querySelector<HTMLElement>('[data-testid="sync-state"]');
            if (save?.dataset.state !== 'saved' || !pill) return;
            const description = document.getElementById(pill.getAttribute('aria-describedby') ?? '')?.textContent ?? null;
            const transition = { kind: pill.dataset.kind, description };
            const last = transitions.at(-1);
            if (last?.kind !== transition.kind || last?.description !== description) transitions.push(transition);
          });
          observer.observe(document.body, { subtree: true, attributes: true, childList: true, characterData: true });
          Object.assign(window, { readPillTransitions: () => transitions });
        });
        await page.clock.fastForward(1_100);
        const write = await waitForIpc(page, 'doc_write', { since: mark });
        const { sync_save } = write.result as { sync_save: { generation: number } };
        await expect(u.saveState).toHaveAttribute('data-state', 'saved');
        await mock.syncPush(page, 'synced', { observedGeneration: sync_save.generation - 1 });
        await expect(pill).toHaveAttribute('data-kind', 'syncing');
        await mock.syncPush(page, 'offline');
        await expect(pill).toHaveAttribute('data-kind', 'offline');
        await mock.syncPush(page, 'synced', { observedGeneration: sync_save.generation });
        await expect(pill).toHaveAttribute('data-kind', 'synced');
        const transitions = await page.evaluate(() =>
          (window as unknown as { readPillTransitions: () => { kind: string; description: string }[] }).readPillTransitions());
        expect(transitions).toEqual([
          { kind: 'syncing', description: ts(lang, 'sync.pill.syncing') },
          { kind: 'offline', description: ts(lang, 'sync.pill.offlineSentence') },
          { kind: 'synced', description: ts(lang, 'sync.pill.syncedSentence') },
        ]);
      });

      test('held files count beside Synced; the sentence flips at 1, never naming a file', async ({ page }) => {
        await openSample(page);
        const pill = page.getByTestId('sync-state');
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await mock.syncNotice(page, 'broken_local', 'Platform at Dusk');
        await expect(pill).toHaveText(
          `${ts(lang, 'sync.pill.syncedAgo', { ago: ts(lang, 'sync.ago.justNow') })} · ${ts(lang, 'sync.rows.countOne')}`,
        );
        await expect(pill).toHaveAccessibleDescription(ts(lang, 'sync.pill.syncedExceptOne'));
        await mock.syncNotice(page, 'locked_path', 'Cap Pos');
        await expect(pill).toHaveText(
          `${ts(lang, 'sync.pill.syncedAgo', { ago: ts(lang, 'sync.ago.justNow') })} · ${ts(lang, 'sync.rows.countN', { n: 2 })}`,
        );
        await expect(pill).toHaveAccessibleDescription(ts(lang, 'sync.pill.syncedExcept', { n: 2 }));
        const text = await pill.textContent();
        expect(text).not.toContain('Platform at Dusk');
        expect(text).not.toContain('Cap Pos');
      });

      test('Offline, keys waiting, and Sync off read their lines and tones', async ({ page }) => {
        await openSample(page);
        const pill = page.getByTestId('sync-state');
        await mock.syncPush(page, 'offline');
        await expect(pill).toHaveText(ts(lang, 'sync.pill.offline'));
        await expect(pill).toHaveAccessibleDescription(ts(lang, 'sync.pill.offlineSentence'));
        await expect(pill).toHaveAttribute('data-tone', 'warn');
        await mock.syncPush(page, 'keys-signed_out');
        await expect(pill).toHaveText(ts(lang, 'sync.keys.signedOut'));
        await expect(pill).toHaveAttribute('data-tone', 'neutral');
        await mock.syncPush(page, 'keys-other_account');
        await expect(pill).toHaveText(ts(lang, 'sync.keys.otherAccount'));
        await expect(pill).toHaveAttribute('data-tone', 'bad');
        await mock.syncPush(page, 'keys-store');
        await expect(pill).toHaveText(ts(lang, 'sync.keys.store'));
        await expect(pill).toHaveAttribute('data-tone', 'bad');
        await mock.syncPush(page, 'window-off');
        await expect(pill).toHaveText(ts(lang, 'sync.pill.off'));
        await expect(pill).toHaveAccessibleDescription(ts(lang, 'sync.off.otherWindow'));
        await expect(pill).toHaveAttribute('data-tone', 'neutral');
      });

      test('a deliberate sign-out reads plain and announces nothing', async ({ page }) => {
        await openSample(page);
        const pill = page.getByTestId('sync-state');
        const announce = page.getByTestId('sync-announce');
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await expect(pill).toContainText(lang === 'en' ? 'Synced' : 'Tersinkron');
        await expect(announce).toHaveText('');
        await mock.syncPush(page, 'keys-signed_out');
        await expect(pill).toHaveText(ts(lang, 'sync.keys.signedOut'));
        await expect(pill).toHaveAttribute('data-tone', 'neutral');
        await expect(announce).toHaveText('');
        await openSettings(page, 'sync');
        const signedOut = page.getByTestId('sync-signedout');
        await expect(signedOut).toContainText(ts(lang, 'sync.signedOut.line1'));
        await expect(signedOut.locator('p.hint')).toHaveCount(0);
      });

      test('Sync off in another window reads its one line, never doubled', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'window-off');
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-off')).toContainText(ts(lang, 'sync.off.otherWindow'));
        await expect(page.getByTestId('sync-status')).toHaveCount(0);
      });

      test('a standing ask reads its line with one assertive announcement (Settings closed)', async ({ page }) => {
        await openSample(page);
        const pill = page.getByTestId('sync-state');
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await expect(pill).toContainText(lang === 'en' ? 'Synced' : 'Tersinkron');
        await mock.syncPush(page, 'ask-bulk');
        await expect(pill).toHaveText(ts(lang, 'sync.pill.ask'));
        await expect(pill).not.toContainText('6');
        await expect(page.getByTestId('sync-ask-announce')).toHaveText(ts(lang, 'sync.pill.ask'));
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await expect(page.getByTestId('sync-ask-announce')).toHaveText('');
        await expect(page.getByTestId('sync-announce')).toHaveText(ts(lang, 'sync.pill.syncedSentence'));
      });

      test('problems announce into and out of, never within', async ({ page }) => {
        await openSample(page);
        const pill = page.getByTestId('sync-state');
        const announce = page.getByTestId('sync-announce');
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await expect(announce).toHaveText('');
        await mock.syncPush(page, 'offline');
        await expect(announce).toHaveText(ts(lang, 'sync.pill.offlineSentence'));
        await mock.syncPush(page, 'limits-quota');
        await expect(pill).toHaveText(ts(lang, 'sync.pill.quota'));
        await expect(announce).toHaveText(ts(lang, 'sync.pill.offlineSentence'));
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await expect(announce).toHaveText(ts(lang, 'sync.pill.syncedSentence'));
      });

      test('click opens Settings › Sync; under a modal the pill goes inert and never toggles', async ({ page }) => {
        const u = await openSample(page);
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        const pill = page.getByTestId('sync-state');
        await pill.click();
        await expect(u.settingsSheet).toBeVisible();
        await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'sync');
        await page.keyboard.press('Escape');
        await expect(u.settingsSheet).toBeHidden();
        await openSettings(page, 'general');
        await expect(pill).toHaveAttribute('inert', '');
        await pill.click({ force: true });
        await expect(u.settingsSheet).toBeVisible();
        await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'general');
      });

      test('accessible name is the visible text, sentence in the description', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'offline');
        const pill = page.getByRole('button', { name: ts(lang, 'sync.pill.offline') });
        await expect(pill).toHaveAccessibleDescription(ts(lang, 'sync.pill.offlineSentence'));
        await expect(pill).toHaveAttribute('title', ts(lang, 'sync.pill.offlineSentence'));
      });

      test('the breath runs only while syncing, on the app breathe', async ({ page }) => {
        await openSample(page);
        const pill = page.getByTestId('sync-state');
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await expect(pill).not.toHaveClass(/breath/);
        await mock.syncPush(page, 'synced', { backgroundRound: true });
        await expect(pill).toContainText(lang === 'en' ? 'Synced' : 'Tersinkron');
        await expect(pill).not.toHaveClass(/breath/);
        await timers.flush(page, 'sync.syncingDelay');
        await expect(pill).toHaveText(ts(lang, 'sync.pill.syncing'));
        await expect(pill).toHaveClass(/breath/);
        const dot = pill.locator('i');
        expect(await dot.evaluate((el) => getComputedStyle(el).animationName)).toBe('breathe');
      });

      test('axe is green on the title bar, synced and stopped', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'notice-broken-local');
        await expect(page.getByTestId('sync-state')).toBeVisible();
        expect(await axe(page, '[data-testid="titlebar"]')).toEqual([]);
        await mock.syncPush(page, 'stop-402');
        await expect(page.getByTestId('sync-state')).toBeVisible();
        expect(await axe(page, '[data-testid="titlebar"]')).toEqual([]);
      });

      test.describe(`light ${lang}`, () => {
        test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang, theme: 'light' } } });

        test('axe over the title bar, synced and stopped', async ({ page }) => {
          await openSample(page);
          await mock.syncPush(page, 'notice-broken-local');
          await expect(page.getByTestId('sync-state')).toBeVisible();
          expect(await axe(page, '[data-testid="titlebar"]')).toEqual([]);
          await mock.syncPush(page, 'stop-402');
          await expect(page.getByTestId('sync-state')).toBeVisible();
          expect(await axe(page, '[data-testid="titlebar"]')).toEqual([]);
        });
      });
    });
  }

  for (const lang of ['en', 'id'] as const) {
    test.describe(`widths ${lang}`, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

      for (const width of [1600, 1280, 1181, 1024, 820]) {
        test(`at ${width} px the longest line fits the crumb`, async ({ page }) => {
          const longest = longestPillLine(lang);
          expect(longest.key, longest.line).toBe('synced+count');
          await page.setViewportSize({ width, height: 800 });
          await openSample(page);
          await openScene(page, 'Toko Alat Tulis Kisaragi');
          await mock.syncPush(page, 'synced', { lastSettledMsAgo: 59 * 60_000 + 30_000 });
          for (let i = 0; i < 12; i++) await mock.syncNotice(page, 'broken_local', `Width file ${i}`);
          const pill = page.getByTestId('sync-state');
          await expect(pill).toHaveText(longest.line);
          await settled(page);
          const pillBox = await pill.boundingBox();
          const toolsBox = await page.locator('[data-testid="titlebar"] .tools').boundingBox();
          const sceneBox = await page.getByTestId('crumb-scene').boundingBox();
          expect(pillBox).not.toBeNull();
          expect(toolsBox).not.toBeNull();
          expect(sceneBox).not.toBeNull();
          expect(await pill.evaluate((el) => getComputedStyle(el.querySelector('.txt')!).textOverflow)).toBe('ellipsis');
          const txt = pill.locator('.txt');
          expect(await txt.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
          expect(await pill.evaluate((el) => getComputedStyle(el).maxWidth)).toBe('280px');
          expect(pillBox!.x + pillBox!.width).toBeLessThanOrEqual(toolsBox!.x + 1);
          expect(sceneBox!.width).toBeGreaterThanOrEqual(40);
          expect(pillBox!.height).toBeGreaterThanOrEqual(24);
        });
      }
    });
  }
});

function longestPillLine(lang: 'en' | 'id'): { key: string; line: string } {
  const dir = join(dirname(fileURLToPath(import.meta.url)), '../../src/lib/sync/i18n');
  const j = JSON.parse(readFileSync(join(dir, `${lang}.json`), 'utf8')) as Record<string, string>;
  const ago = lang === 'en' ? '59 minutes ago' : '59 menit yang lalu';
  const out = { key: '', line: '' };
  const consider = (key: string, line: string) => {
    if (line.length > out.line.length) {
      out.key = key;
      out.line = line;
    }
  };
  for (const [k, v] of Object.entries(j)) {
    if (/^sync\.stop\.[a-zA-Z0-9]*Pill$/.test(k) || /^sync\.keys\.(signedOut|otherAccount|store)$/.test(k)) consider(k, v);
  }
  for (const k of ['sync.pill.offline', 'sync.pill.ask', 'sync.pill.off', 'sync.pill.syncing', 'sync.pill.syncingOne'] as const)
    consider(k, j[k]);
  consider('sync.pill.syncingN', j['sync.pill.syncingN'].replace('{n}', '12'));
  consider('synced+count', `${j['sync.pill.syncedAgo'].replace('{ago}', ago)} · ${j['sync.rows.countN'].replace('{n}', '12')}`);
  return out;
}
