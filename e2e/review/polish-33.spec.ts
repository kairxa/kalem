import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t, ts } from '../helpers/i18n';
import { ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openMobileSample, openMobileScene } from '../helpers/mobile';
import { gotoWelcome, openHistory, openSample, openScene, openSearch, settled, showView } from '../helpers/ui';
import { reviewOutput } from './shot';

const PD = 'Platform at Dusk';
const LW = 'Lanterns on the Water';
const ROOFTOP = 'Before the rooftop rewrite';
const FIRST = 'First draft done';

async function capture(page: Page, name: string, opts: { keepMouse?: boolean } = {}) {
  const dir = reviewOutput();
  await mkdir(dir, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  await settled(page);
  if (!opts.keepMouse) await page.mouse.move(0, 0);
  await page.waitForTimeout(150);
  await page.screenshot({ path: join(dir, `${name}.png`), animations: 'disabled' });
}

async function auditTouchTargets(page: Page, rootSelector: string, controlSelector: string) {
  return page.evaluate(
    ([rootSel, ctrlSel]) => {
      const root = document.querySelector(rootSel);
      if (!root) return { tooSmall: [{ label: `missing ${rootSel}`, w: 0, h: 0 }], overlaps: [] };
      const describe = (el: Element) =>
        el.getAttribute('data-testid') || el.getAttribute('aria-label') || el.textContent?.trim().slice(0, 32) || el.tagName;
      const hitRect = (el: Element) => {
        const r = el.getBoundingClientRect();
        const cs = getComputedStyle(el);
        const padLeft = r.left + (parseFloat(cs.borderLeftWidth) || 0);
        const padTop = r.top + (parseFloat(cs.borderTopWidth) || 0);
        const padRight = r.right - (parseFloat(cs.borderRightWidth) || 0);
        const padBottom = r.bottom - (parseFloat(cs.borderBottomWidth) || 0);
        let top = r.top;
        let bottom = r.bottom;
        let left = r.left;
        let right = r.right;
        for (const pseudo of ['::before', '::after'] as const) {
          const ps = getComputedStyle(el, pseudo);
          if (ps.content === 'none' || ps.position !== 'absolute' || ps.pointerEvents === 'none') continue;
          const pTopOff = parseFloat(ps.top);
          const pBottomOff = parseFloat(ps.bottom);
          const pLeftOff = parseFloat(ps.left);
          const pRightOff = parseFloat(ps.right);
          const pW = parseFloat(ps.width);
          const pH = parseFloat(ps.height);
          const pTop = Number.isFinite(pTopOff) ? padTop + pTopOff : padBottom - (Number.isFinite(pBottomOff) ? pBottomOff : 0) - (Number.isFinite(pH) ? pH : 0);
          const pLeft = Number.isFinite(pLeftOff) ? padLeft + pLeftOff : padRight - (Number.isFinite(pRightOff) ? pRightOff : 0) - (Number.isFinite(pW) ? pW : 0);
          const pBottom = Number.isFinite(pH) && pH > 0 ? pTop + pH : padBottom - (Number.isFinite(pBottomOff) ? pBottomOff : 0);
          const pRight = Number.isFinite(pW) && pW > 0 ? pLeft + pW : padRight - (Number.isFinite(pRightOff) ? pRightOff : 0);
          top = Math.min(top, pTop);
          bottom = Math.max(bottom, pBottom);
          left = Math.min(left, pLeft);
          right = Math.max(right, pRight);
        }
        return { top, bottom, left, right, width: right - left, height: bottom - top };
      };
      const tooSmall: { label: string; w: number; h: number }[] = [];
      const boxes: { label: string; rect: ReturnType<typeof hitRect> }[] = [];
      for (const el of root.querySelectorAll(ctrlSel)) {
        const raw = el.getBoundingClientRect();
        if (raw.width === 0 || raw.height === 0) continue;
        const rect = hitRect(el);
        const label = describe(el);
        if (rect.height < 43.5 || rect.width < 43.5) {
          tooSmall.push({ label, w: Math.round(rect.width * 10) / 10, h: Math.round(rect.height * 10) / 10 });
        }
        boxes.push({ label, rect });
      }
      const overlaps: { a: string; b: string }[] = [];
      for (let i = 0; i < boxes.length; i++) {
        for (let j = i + 1; j < boxes.length; j++) {
          const a = boxes[i].rect;
          const b = boxes[j].rect;
          const sep = a.right <= b.left + 1 || b.right <= a.left + 1 || a.bottom <= b.top + 1 || b.bottom <= a.top + 1;
          if (!sep) overlaps.push({ a: boxes[i].label, b: boxes[j].label });
        }
      }
      return { tooSmall, overlaps };
    },
    [rootSelector, controlSelector] as const,
  );
}

test.describe('Issue #33: History, Stats & Snapshot Sheet (Dark)', () => {
  test.use({
    mockConfig: {
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', sessionMode: 'midnight' },
    },
  });

  test('history versions, inline & side-by-side compare, project scope, restore ask, stats & snapshot sheet', async ({ page }) => {
    const u = await openHistory(page, PD);
    await u.versionDayToggle.nth(1).click();
    await expect(u.versionsOf('checkpoint')).toHaveCount(3);
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
    await expect(u.compareView).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-33-history-versions-dark');
    expect(await axe(page, '[data-testid="history-view"]'), 'history versions dark axe').toEqual([]);

    await u.versionsOf('snapshot').filter({ hasText: FIRST }).click();
    await u.compareLayout.click();
    await expect(u.compareView).toHaveAttribute('data-layout', 'side');
    await u.compareGranularityOpt('char').click();
    await expect(u.compareView).toHaveAttribute('data-granularity', 'char');
    await u.restoreVersion.click();
    await expect(u.restoreConfirm).toBeVisible();
    await capture(page, 'polish-33-history-side-dark');
    expect(await axe(page, '[data-testid="history-view"]'), 'history side-by-side dark axe').toEqual([]);
    await page.keyboard.press('Escape');

    await u.compareLayout.click();
    await u.compareGranularityOpt('word').click();
    await u.historyScope('project').check();
    await u.versionsOf('snapshot').filter({ hasText: FIRST }).click();
    await expect(u.versionChanges).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-33-history-project-dark');
    expect(await axe(page, '[data-testid="history-view"]'), 'history project dark axe').toEqual([]);

    await u.historyTab('writing').click();
    await expect(u.statsBars).toHaveCount(30);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-33-history-stats-dark');
    expect(await axe(page, '[data-testid="history-view"]'), 'history stats dark axe').toEqual([]);

    await u.snapshotTake.click();
    await expect(u.snapshotSheet).toBeVisible();
    await capture(page, 'polish-33-snapshot-sheet-dark');
    expect(await axe(page, '[data-testid="snapshot-sheet"]'), 'snapshot sheet dark axe').toEqual([]);
    await page.keyboard.press('Escape');

    const pdId = (await mock.findId(page, PD))!;
    const trimmed =
      'Rain drummed on the platform roof. Mara checked the timetable again.\n\n' +
      'The last ferry was a lantern on the water, small and patient. Behind her the kiosk shutters came down one by one.\n\n' +
      'She had written Kai\'s name on the back of her ticket.\n\n' +
      '"He isn\'t coming," said the clerk.\n\n' +
      '"I know," Mara said, and walked back down the steps.\n';
    await mock.externalEdit(page, pdId, trimmed);
    await u.historyTab('versions').click();
    await u.historyScope('scene').check();
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
    await expect(u.compareDel.first()).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-33-history-diff-delete-dark');
    expect(await axe(page, '[data-testid="history-view"]'), 'history diff delete dark axe').toEqual([]);
  });

  test('history versions & writing stats empty states (fresh book)', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.welcomeTitle.fill('Quiet Harbour');
    await mock.dialog(page, '/mock/books');
    await u.welcomeCreate.click();
    await expect(u.tree).toBeVisible();
    await showView(page, 'history');
    await expect(page.getByTestId('history-empty')).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-33-history-empty-dark');
    expect(await axe(page, '[data-testid="history-view"]'), 'history empty dark axe').toEqual([]);

    await u.historyTab('writing').click();
    await expect(u.statsChart).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-33-history-stats-empty-dark');
    expect(await axe(page, '[data-testid="history-view"]'), 'history stats empty dark axe').toEqual([]);
  });
});

test.describe('Issue #33: Revision Mode & Compare Sheet (Dark, Light, Narrow, ID)', () => {
  test.describe('Dark', () => {
    test.use({
      mockConfig: {
        seed: 'revised',
        settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
      },
    });

    test('revision desk, menu, and compare sheet dark', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, LW);
      await expect(u.revision.mark(2)).toHaveCount(1);
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-revision-desk-dark');
      expect(await axe(page, '[data-testid="write-view"]'), 'revision desk dark axe').toEqual([]);

      await u.revision.pill.click();
      await expect(u.revision.menu).toBeVisible();
      await capture(page, 'polish-33-revision-menu-dark', { keepMouse: true });
      expect(await axe(page), 'revision menu dark axe').toEqual([]);

      await page.keyboard.press('Escape');
      const lwId = (await mock.findId(page, LW))!;
      const lwBody = (await mock.body(page, LW))!;
      await mock.externalEdit(page, lwId, lwBody.replace('harbour', 'harbor').replace('filling with light.', 'filling with lights.'));
      await expect(u.editor).toContainText('harbor');
      await u.revision.pill.click();
      await u.revision.compare.click();
      await expect(u.revision.compareView).toBeVisible();
      await capture(page, 'polish-33-revision-compare-dark');
      expect(await axe(page, '[data-testid="revision-compare-sheet"]'), 'revision compare dark axe').toEqual([]);

      await u.revision.compareSheet.getByTestId('compare-granularity-char').click();
      await expect(u.revision.compareView).toHaveAttribute('data-granularity', 'char');
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-revision-compare-chars-dark');
      expect(await axe(page, '[data-testid="revision-compare-sheet"]'), 'revision compare chars dark axe').toEqual([]);
    });
  });

  test.describe('Light', () => {
    test.use({
      colorScheme: 'light',
      mockConfig: {
        seed: 'revised',
        settings: { theme: 'utsuwa-light', themeDark: 'utsuwa-light', themeLight: 'utsuwa-light', hintsSeen: ['bubble'] },
      },
    });

    test('revision desk and compare sheet light', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, LW);
      await expect(u.revision.mark(2)).toHaveCount(1);
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-revision-desk-light');
      expect(await axe(page, '[data-testid="write-view"]'), 'revision desk light axe').toEqual([]);

      await u.revision.pill.click();
      await u.revision.compare.click();
      await expect(u.revision.compareView).toBeVisible();
      await capture(page, 'polish-33-revision-compare-light');
      expect(await axe(page, '[data-testid="revision-compare-sheet"]'), 'revision compare light axe').toEqual([]);
    });
  });

  test.describe('Narrow desktop (1000x700)', () => {
    test.use({
      viewport: { width: 1000, height: 700 },
      mockConfig: {
        seed: 'revised',
        settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
      },
    });

    test('revision compare sheet and titlebar pill at 1000x700', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, LW);
      await expect(u.revision.titlebarPill).toBeVisible();
      await u.revision.titlebarPill.click();
      await u.revision.compare.click();
      await expect(u.revision.compareView).toBeVisible();
      await u.revision.compareSheet.getByTestId('compare-layout').click();
      await expect(u.revision.compareView).toHaveAttribute('data-layout', 'side');
      await capture(page, 'polish-33-revision-compare-narrow');
      expect(await axe(page, '[data-testid="revision-compare-sheet"]'), 'revision compare narrow axe').toEqual([]);
    });
  });

  test.describe('Indonesian (id-ID)', () => {
    test.use({
      locale: 'id-ID',
      mockConfig: {
        seed: 'revised',
        settings: { locale: 'id', theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
      },
    });

    test('revision compare sheet in Bahasa Indonesia', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, LW);
      await expect(u.revision.pill).toHaveText(t('id', 'revision.pill', { n: 2 }));
      await u.revision.pill.click();
      await u.revision.compare.click();
      await expect(u.revision.compareView).toBeVisible();
      await capture(page, 'polish-33-revision-compare-id');
      expect(await axe(page, '[data-testid="revision-compare-sheet"]'), 'revision compare id axe').toEqual([]);
    });
  });
});

test.describe('Issue #33: Conflicts & Arrival Notices (Dark, Light, ID)', () => {
  test.describe('Scene conflicts & Merge by hand (Dark)', () => {
    test.use({
      mockConfig: {
        settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark' },
      },
    });

    test('scene conflict side-by-side and merge by hand with error', async ({ page, guard }) => {
      guard.allow(/conflict_resolve rejected: .*"kind":"invalid"/);
      const u = await openSample(page);
      await mock.dropConflictOf(page, PD, 'syncthing');
      await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
      await u.spineHistory.click();
      await expect(u.historyTab('conflicts')).toHaveAttribute('aria-selected', 'true');
      await u.conflictRow('syncthing').click();
      await expect(u.conflictView).toBeVisible();
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-conflicts-scene-dark');
      expect(await axe(page, '[data-testid="history-view"]'), 'conflicts scene dark axe').toEqual([]);

      const yaml = (await mock.disk(page))['kalem.yaml'];
      await mock.dropConflict(page, 'kalem.sync-conflict-20261022-101500-ABCDEFG.yaml', yaml.replace(/^title: .*$/m, 'title: "Kapal Lentera (laptop)"'));
      await u.conflictRow('syncthing').last().click();
      await u.conflictMerge.click();
      await u.conflictMergeText.fill('title: [unclosed\n');
      const mark = await ipcMark(page);
      await u.conflictMergeSave.click();
      await waitForIpc(page, 'conflict_resolve', { since: mark, allowError: true });
      await expect(page.getByTestId('conflict-merge-error')).toBeVisible();
      await capture(page, 'polish-33-conflicts-merge-dark');
      expect(await axe(page, '[data-testid="history-view"]'), 'conflicts merge dark axe').toEqual([]);
    });
  });

  test.describe('Folder conflict & arrival toast (Dark)', () => {
    test.use({
      mockConfig: {
        capabilities: { sync: true },
        settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark' },
        sync: { account: 'trial', conflict: 'sync-folder-orders', conflictArrival: 'initial' },
      },
    });

    test('folder conflict order compare and arrival toast dark', async ({ page }) => {
      const u = await openSample(page);
      await expect(u.toasts.filter({ hasText: ts('en', 'sync.conflict.clash', { title: 'Chapter 1: The Last Ferry' }) })).toBeVisible();
      await u.spineHistory.click();
      await expect(page.getByTestId('conflict-source-filter')).toBeVisible();
      await u.conflictRow('kalem-sync').click();
      await expect(page.getByTestId('conflict-order-compare')).toBeVisible();
      await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
      await expect(u.toasts.filter({ hasText: ts('en', 'sync.conflict.saved', { title: 'Cap Pos' }) })).toBeVisible();
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-conflicts-folder-dark');
      expect(await axe(page, '[data-testid="history-view"]'), 'conflicts folder dark axe').toEqual([]);
    });
  });

  test.describe('Conflicts Light (Washi)', () => {
    test.use({
      colorScheme: 'light',
      mockConfig: {
        capabilities: { sync: true },
        settings: { theme: 'utsuwa-light', themeDark: 'utsuwa-light', themeLight: 'utsuwa-light' },
        sync: { account: 'trial', conflict: 'sync-folder-orders', conflictArrival: 'initial' },
      },
    });

    test('scene conflict and folder conflict light', async ({ page }) => {
      const u = await openSample(page);
      await mock.dropConflictOf(page, PD, 'syncthing');
      await u.spineHistory.click();
      await u.conflictRow('syncthing').click();
      await expect(u.conflictView).toBeVisible();
      const dismissBtns = u.toasts.getByTestId('toast-dismiss');
      while ((await dismissBtns.count()) > 0) await dismissBtns.first().click();
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-conflicts-scene-light');
      expect(await axe(page, '[data-testid="history-view"]'), 'conflicts scene light axe').toEqual([]);

      await u.conflictRow('kalem-sync').click();
      await expect(page.getByTestId('conflict-order-compare')).toBeVisible();
      await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
      await expect(u.toasts.first()).toBeVisible();
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-conflicts-folder-light');
      expect(await axe(page, '[data-testid="history-view"]'), 'conflicts folder light axe').toEqual([]);
    });
  });

  test.describe('Conflicts Indonesian (id-ID)', () => {
    test.use({
      locale: 'id-ID',
      mockConfig: {
        capabilities: { sync: true },
        settings: { locale: 'id', theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark' },
        sync: { account: 'trial', conflict: 'sync-copy-history-fallback', conflictArrival: 'fresh' },
      },
    });

    test('scene conflict and arrival toast in Bahasa Indonesia', async ({ page }) => {
      const u = await openSample(page);
      await expect(u.toasts.first()).toBeVisible();
      await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      await expect(u.conflictView).toBeVisible();
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-conflicts-scene-id');
      expect(await axe(page, '[data-testid="history-view"]'), 'conflicts id axe').toEqual([]);
    });
  });
});

test.describe('Issue #33: Search & Replace Panel (Dark, Light, HC, ID, Narrow)', () => {
  test.describe('Dark', () => {
    test.use({
      mockConfig: {
        settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
      },
    });

    test('search results with replacement preview, editor marks, toggles & regex error', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, LW);
      await openSearch(page);
      const mark1 = await ipcMark(page);
      await u.search.input.fill('ferry');
      await waitForIpc(page, 'search', { since: mark1 });
      await u.search.title.check();
      await u.search.synopsis.check();
      const mark2 = await ipcMark(page);
      await u.search.replace.click();
      await u.search.replace.fill('boat');
      await waitForIpc(page, 'replace_preview', { since: mark2 });
      await u.search.hits.nth(1).click();
      await expect(page.locator('.cm-content .cm-search-current')).toHaveCount(1);
      await capture(page, 'polish-33-search-results-dark');
      expect(await axe(page, '[data-testid="search-panel"]'), 'search results dark axe').toEqual([]);

      await u.search.regex.click();
      await u.search.case.click();
      await u.search.word.click();
      const markErr = await ipcMark(page);
      await u.search.input.fill('(ferry');
      await waitForIpc(page, 'regex_check', { since: markErr });
      await expect(u.search.error).toBeVisible();
      await u.search.scope.click();
      await expect(page.getByRole('listbox')).toBeVisible();
      await capture(page, 'polish-33-search-error-dark', { keepMouse: true });
      await page.keyboard.press('Escape');
      expect(await axe(page, '[data-testid="search-panel"]'), 'search error dark axe').toEqual([]);
    });
  });

  test.describe('Light (Washi)', () => {
    test.use({
      colorScheme: 'light',
      mockConfig: {
        settings: { theme: 'utsuwa-light', themeDark: 'utsuwa-light', themeLight: 'utsuwa-light', sessionMode: 'midnight', hintsSeen: ['bubble'] },
      },
    });

    test('history, stats, snapshot sheet, and search in Utsuwa Light', async ({ page }) => {
      const u = await openHistory(page, PD);
      await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
      await expect(u.compareView).toBeVisible();
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-history-versions-light');
      expect(await axe(page, '[data-testid="history-view"]'), 'history light axe').toEqual([]);

      await u.historyTab('writing').click();
      await expect(u.statsBars).toHaveCount(30);
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-history-stats-light');
      expect(await axe(page, '[data-testid="history-view"]'), 'stats light axe').toEqual([]);

      await u.snapshotTake.click();
      await expect(u.snapshotSheet).toBeVisible();
      await capture(page, 'polish-33-snapshot-sheet-light');
      expect(await axe(page, '[data-testid="snapshot-sheet"]'), 'snapshot sheet light axe').toEqual([]);
      await page.keyboard.press('Escape');

      await showView(page, 'write');
      await openScene(page, LW);
      await openSearch(page);
      const mark1 = await ipcMark(page);
      await u.search.input.fill('ferry');
      await waitForIpc(page, 'search', { since: mark1 });
      const mark2 = await ipcMark(page);
      await u.search.replace.click();
      await u.search.replace.fill('boat');
      await waitForIpc(page, 'replace_preview', { since: mark2 });
      await u.search.hits.nth(1).click();
      await expect(page.locator('.cm-content .cm-search-current')).toHaveCount(1);
      await capture(page, 'polish-33-search-results-light');
      expect(await axe(page, '[data-testid="search-panel"]'), 'search light axe').toEqual([]);
    });
  });

  test.describe('High Contrast', () => {
    test.use({
      mockConfig: {
        settings: { theme: 'high-contrast', themeDark: 'high-contrast', themeLight: 'high-contrast', hintsSeen: ['bubble'] },
      },
    });

    test('history versions and search panel in High Contrast', async ({ page }) => {
      const u = await openHistory(page, PD);
      await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
      await expect(u.compareView).toBeVisible();
      await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).focus();
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('ArrowUp');
      await expect(u.versionsOf('snapshot').filter({ hasText: ROOFTOP })).toBeFocused();
      await capture(page, 'polish-33-history-versions-hc', { keepMouse: true });
      expect(await axe(page, '[data-testid="history-view"]'), 'history hc axe').toEqual([]);

      await showView(page, 'write');
      await openScene(page, LW);
      await openSearch(page);
      const mark = await ipcMark(page);
      await u.search.input.fill('ferry');
      await waitForIpc(page, 'search', { since: mark });
      await u.search.hits.nth(1).click();
      await u.search.input.focus();
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('ArrowDown');
      await expect(u.search.hits.nth(1)).toBeFocused();
      await capture(page, 'polish-33-search-results-hc', { keepMouse: true });
      expect(await axe(page, '[data-testid="search-panel"]'), 'search hc axe').toEqual([]);
    });
  });

  test.describe('Indonesian (id-ID)', () => {
    test.use({
      locale: 'id-ID',
      mockConfig: {
        settings: { locale: 'id', theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
      },
    });

    test('history versions and search panel in Bahasa Indonesia', async ({ page }) => {
      const u = await openHistory(page, PD);
      await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
      await expect(u.compareView).toBeVisible();
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-history-versions-id');
      expect(await axe(page, '[data-testid="history-view"]'), 'history id axe').toEqual([]);

      await showView(page, 'write');
      await openScene(page, LW);
      await openSearch(page);
      const mark1 = await ipcMark(page);
      await u.search.input.fill('ferry');
      await waitForIpc(page, 'search', { since: mark1 });
      const mark2 = await ipcMark(page);
      await u.search.replace.click();
      await u.search.replace.fill('kapal');
      await waitForIpc(page, 'replace_preview', { since: mark2 });
      await u.search.hits.nth(1).click();
      await capture(page, 'polish-33-search-results-id');
      expect(await axe(page, '[data-testid="search-panel"]'), 'search id axe').toEqual([]);
    });
  });

  test.describe('Narrow desktop (1000x700)', () => {
    test.use({
      viewport: { width: 1000, height: 700 },
      mockConfig: {
        settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', sessionMode: 'midnight', hintsSeen: ['bubble'] },
      },
    });

    test('history, stats, and search at 1000x700', async ({ page }) => {
      const u = await openHistory(page, PD);
      await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
      await expect(u.compareView).toBeVisible();
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-history-versions-narrow');
      expect(await axe(page, '[data-testid="history-view"]'), 'history narrow axe').toEqual([]);

      await u.historyTab('writing').click();
      await expect(u.statsBars).toHaveCount(30);
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await capture(page, 'polish-33-history-stats-narrow');
      expect(await axe(page, '[data-testid="history-view"]'), 'stats narrow axe').toEqual([]);

      await showView(page, 'write');
      await openScene(page, LW);
      await openSearch(page);
      const mark = await ipcMark(page);
      await u.search.input.fill('ferry');
      await waitForIpc(page, 'search', { since: mark });
      await u.search.hits.nth(1).click();
      await capture(page, 'polish-33-search-results-narrow');
      expect(await axe(page, '[data-testid="search-panel"]'), 'search narrow axe').toEqual([]);
    });
  });
});

test.describe('Issue #33: Tablet landscape (1318x825)', () => {
  test.use({
    viewport: { width: 1318, height: 825 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: false,
    mockConfig: {
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', sessionMode: 'midnight' },
    },
  });

  test('history, conflicts, and search on Android tablet landscape with touch-target audit', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await u.node(PD).tap();
    await expect(u.sceneTitle).toHaveText(PD);

    await page.keyboard.press('Control+4');
    await expect(u.historyView).toBeVisible();
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).tap();
    await expect(u.compareView).toBeVisible();
    await capture(page, 'polish-33-history-tablet-land');
    expect(await axe(page, '[data-testid="history-view"]'), 'tablet land history axe').toEqual([]);

    const histTouch = await auditTouchTargets(
      page,
      '[data-testid="history-view"]',
      'button, [role="tab"], label.opt',
    );
    expect(histTouch.tooSmall, 'tablet land History controls >= 44px').toEqual([]);
    expect(histTouch.overlaps, 'tablet land History controls do not overlap').toEqual([]);

    await mock.dropConflictOf(page, PD, 'syncthing');
    await u.historyTab('conflicts').tap();
    await u.conflictRow('syncthing').tap();
    await expect(u.conflictView).toBeVisible();
    await capture(page, 'polish-33-conflicts-tablet-land');
    expect(await axe(page, '[data-testid="history-view"]'), 'tablet land conflicts axe').toEqual([]);

    const confTouch = await auditTouchTargets(page, '[data-testid="conflict-view"]', 'button');
    expect(confTouch.tooSmall, 'tablet land Conflicts controls >= 44px').toEqual([]);
    expect(confTouch.overlaps, 'tablet land Conflicts controls do not overlap').toEqual([]);

    await page.keyboard.press('Control+1');
    await u.spineSearch.tap();
    await expect(u.search.panel).toBeVisible();
    const mark = await ipcMark(page);
    await u.search.input.fill('ferry');
    await waitForIpc(page, 'search', { since: mark });
    await capture(page, 'polish-33-search-tablet-land');
    expect(await axe(page, '[data-testid="search-panel"]'), 'tablet land search axe').toEqual([]);

    const searchTouch = await auditTouchTargets(
      page,
      '[data-testid="search-panel"]',
      'button, input[type="text"], label.check, [role="combobox"]',
    );
    expect(searchTouch.tooSmall, 'tablet land Search controls >= 44px').toEqual([]);
    expect(searchTouch.overlaps, 'tablet land Search controls do not overlap').toEqual([]);

    const markRep = await ipcMark(page);
    await u.search.replace.click();
    await u.search.replace.fill('boat');
    await waitForIpc(page, 'replace_preview', { since: markRep });
    await u.search.replaceAll.tap();
    await expect(page.getByTestId('search-replace-confirm')).toBeVisible();
    await page.evaluate(() => {
      const acts = document.querySelector<HTMLElement>('[data-testid="search-panel"] .acts');
      if (acts) acts.style.maxWidth = '180px';
    });
    const wrappedSearchTouch = await auditTouchTargets(
      page,
      '[data-testid="search-panel"] .acts',
      'button',
    );
    expect(wrappedSearchTouch.tooSmall, 'wrapped Search actions >= 44px').toEqual([]);
    expect(wrappedSearchTouch.overlaps, 'wrapped Search actions do not overlap').toEqual([]);
    await page.evaluate(() => {
      const acts = document.querySelector<HTMLElement>('[data-testid="search-panel"] .acts');
      if (acts) acts.style.maxWidth = '';
    });
  });
});

test.describe('Issue #33: Tablet portrait (825x1318)', () => {
  test.use({
    viewport: { width: 825, height: 1318 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: true,
    mockConfig: {
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', sessionMode: 'midnight' },
    },
  });

  test('history versions and writing stats on Android tablet portrait', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await openMobileScene(page, PD);
    await page.getByTestId('view-tab-history').tap();
    await expect(u.historyView).toBeVisible();
    await expect(page.getByTestId('tablet-history-readonly')).toHaveCount(0);
    await expect(page.getByTestId('snapshot-take')).toBeVisible();
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).tap();
    await expect(u.compareView).toBeVisible();
    await capture(page, 'polish-33-history-tablet-port');
    expect(await axe(page, '[data-testid="history-view"]'), 'tablet port history axe').toEqual([]);

    const histTouch = await auditTouchTargets(
      page,
      '[data-testid="history-view"]',
      'button, [role="tab"], label.opt',
    );
    expect(histTouch.tooSmall, 'tablet port History controls >= 44px').toEqual([]);
    expect(histTouch.overlaps, 'tablet port History controls do not overlap').toEqual([]);

    await page.evaluate(() => {
      const sw = document.querySelector<HTMLElement>('[data-testid="compare-view"] .switches');
      if (sw) sw.style.maxWidth = '180px';
    });
    const wrappedSwitches = await auditTouchTargets(
      page,
      '[data-testid="compare-view"] .switches',
      'button',
    );
    expect(wrappedSwitches.tooSmall, 'wrapped Compare switches >= 44px').toEqual([]);
    expect(wrappedSwitches.overlaps, 'wrapped Compare switches do not overlap').toEqual([]);
    await page.evaluate(() => {
      const sw = document.querySelector<HTMLElement>('[data-testid="compare-view"] .switches');
      if (sw) sw.style.maxWidth = '';
    });

    await u.historyTab('writing').tap();
    await expect(u.statsBars).toHaveCount(30);
    await capture(page, 'polish-33-history-stats-tablet-port');
    expect(await axe(page, '[data-testid="history-view"]'), 'tablet port stats axe').toEqual([]);
  });
});
