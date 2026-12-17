import type { Page } from '@playwright/test';
import { expect, test } from '../fixtures';
import { openSample, openScene } from '../helpers/ui';

const IPHONE_UA =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 27_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Mobile/15E148 Safari/604.1';
const IPAD_UA =
  'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0 Safari/605.15';

interface SafeInsets {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

async function initApple(
  page: Page,
  opts: {
    os: 'mac' | 'ios';
    safe?: SafeInsets;
    touchPoints?: number;
    mockConfig?: Record<string, unknown>;
  },
): Promise<void> {
  await page.addInitScript(
    ({ os, safe, touchPoints, mockConfig }) => {
      (window as unknown as { __KALEM_OS?: string }).__KALEM_OS = os;
      if (mockConfig) {
        (window as unknown as { __kalemMockConfig?: Record<string, unknown> }).__kalemMockConfig = mockConfig;
      }
      if (touchPoints !== undefined) {
        Object.defineProperty(navigator, 'maxTouchPoints', { configurable: true, get: () => touchPoints });
      }
      if (safe) {
        const apply = () => {
          const r = document.documentElement;
          if (!r) return;
          r.style.setProperty('--safe-top', `${safe.top}px`);
          r.style.setProperty('--safe-right', `${safe.right}px`);
          r.style.setProperty('--safe-bottom', `${safe.bottom}px`);
          r.style.setProperty('--safe-left', `${safe.left}px`);
        };
        const install = () => {
          apply();
          if (document.documentElement) {
            new MutationObserver(apply).observe(document.documentElement, { attributes: true, attributeFilter: ['data-platform'] });
          }
        };
        if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', install, { once: true });
        else install();
      }
    },
    opts,
  );
}

async function openMobileScene(page: Page, title: string): Promise<void> {
  await page.goto('/?seed=sample');
  await page.getByText('The Lantern Ferry').first().click();
  await expect(page.getByTestId('welcome')).toBeHidden();
  const form = await page.locator('html').getAttribute('data-mobile-form');
  if (form !== 'tablet-land') {
    await page.getByTestId('contents-toggle').click();
  }
  await page.getByRole('treeitem', { name: new RegExp(title) }).click();
  await expect(page.locator('.cm-content')).toBeVisible();
}

async function selectFirstWord(page: Page): Promise<void> {
  await page.evaluate(() => {
    const cm = document.querySelector('.cm-content');
    if (!cm) return;
    const walker = document.createTreeWalker(cm, NodeFilter.SHOW_TEXT);
    const node = walker.nextNode();
    if (!node || !node.textContent || node.textContent.length < 12) return;
    const range = document.createRange();
    range.setStart(node, 5);
    range.setEnd(node, 12);
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
    document.dispatchEvent(new Event('selectionchange'));
  });
}

test.describe('Apple macOS desktop titlebar clearance', () => {
  for (const width of [1440, 1350]) {
    test(`macOS ${width}px clears traffic lights without overlapping breadcrumbs or tabs`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await initApple(page, { os: 'mac' });
      await openSample(page);
      await openScene(page, 'Platform at Dusk');

      const metrics = await page.evaluate(() => {
        const tb = document.querySelector('[data-testid="titlebar"]');
        const lead = tb?.querySelector('.lead');
        const crumb = tb?.querySelector('[data-testid="crumb"]')?.getBoundingClientRect();
        const scene = tb?.querySelector('[data-testid="crumb"] .scene');
        const tools = tb?.querySelector('.tools')?.getBoundingClientRect();
        return {
          leadPadLeft: lead ? parseFloat(getComputedStyle(lead).paddingLeft) : 0,
          crumbOverlapTools: crumb && tools ? Math.max(0, crumb.right - tools.left) : 0,
          sceneTruncated: scene ? scene.scrollWidth > scene.clientWidth + 1 : true,
        };
      });
      expect(metrics.leadPadLeft).toBeGreaterThanOrEqual(72);
      expect(metrics.crumbOverlapTools).toBeLessThanOrEqual(1);
      expect(metrics.sceneTruncated).toBe(false);
    });
  }
});

test.describe('Apple iPhone layouts (402px portrait & landscape)', () => {
  test.use({ userAgent: IPHONE_UA, hasTouch: true, isMobile: true });

  test('402px iPhone Format bar keeps every visible target >= 44x44 inside viewport and room switcher shows all 5 unified rooms with 44px items', async ({ page }) => {
    const safe = { top: 62, right: 0, bottom: 34, left: 0 };
    await page.setViewportSize({ width: 402, height: 874 });
    await initApple(page, { os: 'ios', safe, touchPoints: 5 });
    await openMobileScene(page, 'Platform at Dusk');

    await page.getByTestId('mobile-room-toggle').click();
    await expect(page.getByTestId('mobile-room-menu')).toBeVisible();
    const rooms = await page.evaluate(() => {
      const menu = document.querySelector('[data-testid="mobile-room-menu"]');
      const items = Array.from(menu?.querySelectorAll('[data-testid^="view-tab-"]') ?? []).map((c) => c.getBoundingClientRect());
      return {
        count: items.length,
        minW: Math.min(...items.map((r) => r.width)),
        minH: Math.min(...items.map((r) => r.height)),
      };
    });
    expect(rooms.count).toBe(5);
    expect(rooms.minW).toBeGreaterThanOrEqual(44);
    expect(rooms.minH).toBeGreaterThanOrEqual(44);
    await page.getByTestId('mobile-room-close').click();

    await selectFirstWord(page);
    await expect(page.getByTestId('mobile-format-bar')).toBeVisible();
    const fmt = await page.evaluate(() => {
      const btns = Array.from(document.querySelectorAll('[data-testid="mobile-format-bar"] button')).map((b) => b.getBoundingClientRect());
      return {
        count: btns.length,
        minW: Math.min(...btns.map((r) => r.width)),
        minH: Math.min(...btns.map((r) => r.height)),
        minLeft: Math.min(...btns.map((r) => r.left)),
        maxRight: Math.max(...btns.map((r) => r.right)),
      };
    });
    expect(fmt.count).toBeGreaterThanOrEqual(6);
    expect(fmt.minW).toBeGreaterThanOrEqual(44);
    expect(fmt.minH).toBeGreaterThanOrEqual(44);
    expect(fmt.minLeft).toBeGreaterThanOrEqual(0);
    expect(fmt.maxRight).toBeLessThanOrEqual(402);
  });

  test('402px iPhone Sync spine stays clear of Focus, editor, session count, and bottom safe area in Indonesian', async ({ page }) => {
    const safe = { top: 62, right: 0, bottom: 34, left: 0 };
    await page.setViewportSize({ width: 402, height: 874 });
    await initApple(page, {
      os: 'ios',
      safe,
      touchPoints: 5,
      mockConfig: {
        settings: { theme: 'utsuwa-light', locale: 'id' },
        capabilities: { sync: true },
        sync: { book: 'synced', account: 'trial' },
      },
    });
    await openMobileScene(page, 'Platform at Dusk');
    await expect(page.getByTestId('sync-state')).toBeVisible();

    const probes = await page.evaluate(() => {
      const spine = document.querySelector('[data-testid="mobile-spine"]')!;
      const sr = spine.getBoundingClientRect();
      const sync = spine.querySelector('[data-testid="sync-state"]')!;
      const syr = sync.getBoundingClientRect();
      const focus = spine.querySelector('[data-testid="focus-toggle"]')!;
      const fbr = focus.getBoundingClientRect();
      const sess = spine.querySelector('[data-testid="mobile-session-count"]')!;
      const sessr = sess.getBoundingClientRect();
      const txt = sync.querySelector('.txt')!;
      const tagOf = (el: Element | null) => el?.closest?.('[data-testid]')?.getAttribute('data-testid') ?? el?.tagName?.toLowerCase() ?? null;
      return {
        syncW: Math.round(syr.width),
        syncH: Math.round(syr.height),
        slopAbove: Math.max(0, Math.round(sr.top - syr.top)),
        hitAbove: tagOf(document.elementFromPoint(Math.round((syr.left + syr.right) / 2), Math.round(sr.top - 2))),
        hitCenter: tagOf(document.elementFromPoint(Math.round((syr.left + syr.right) / 2), Math.round((syr.top + syr.bottom) / 2))),
        focusLeftHit: tagOf(document.elementFromPoint(Math.round(fbr.left + 1), Math.round((fbr.top + fbr.bottom) / 2))),
        sessCenterHit: tagOf(document.elementFromPoint(Math.round((sessr.left + sessr.right) / 2), Math.round((sessr.top + sessr.bottom) / 2))),
        focusBottom: Math.round(fbr.bottom * 10) / 10,
        textTruncated: txt.scrollWidth > txt.clientWidth + 1,
      };
    });
    expect(probes.syncW).toBeGreaterThanOrEqual(44);
    expect(probes.syncH).toBeGreaterThanOrEqual(44);
    expect(probes.slopAbove).toBe(0);
    expect(probes.hitAbove).not.toBe('sync-state');
    expect(probes.hitCenter).toBe('sync-state');
    expect(probes.focusLeftHit).toBe('focus-toggle');
    expect(probes.sessCenterHit).not.toBe('sync-state');
    expect(probes.focusBottom).toBeLessThanOrEqual(840.2);
    expect(probes.textTruncated).toBe(false);
  });

  test('874x402 iPhone landscape keyboard keeps all 4 rail controls 44px unclipped and aligns Sync dot', async ({ page }) => {
    const safe = { top: 0, right: 62, bottom: 21, left: 62 };
    await page.setViewportSize({ width: 874, height: 402 });
    await initApple(page, {
      os: 'ios',
      safe,
      touchPoints: 5,
      mockConfig: {
        capabilities: { sync: true },
        sync: { book: 'synced', account: 'trial' },
      },
    });
    await openMobileScene(page, 'Platform at Dusk');

    await page.evaluate(() => {
      (window as unknown as { __kalemOnImeInset?: (px: number, force: boolean) => void }).__kalemOnImeInset?.(215, false);
    });
    await expect(page.locator('html')).toHaveAttribute('data-kb', 'open');

    const m215 = await page.evaluate(() => {
      const rail = document.querySelector('[data-testid="mobile-spine"]')!;
      const rr = rail.getBoundingClientRect();
      const btns = Array.from(rail.querySelectorAll('button')).map((b) => {
        const r = b.getBoundingClientRect();
        return {
          top: Math.round(r.top),
          visH: Math.round(Math.max(0, Math.min(r.bottom, rr.bottom) - Math.max(r.top, rr.top))),
        };
      });
      const pill = document.querySelector('[data-testid="sync-state"]')!;
      const dot = pill.querySelector('i')!.getBoundingClientRect();
      const txt = pill.querySelector('.txt')!.getBoundingClientRect();
      return {
        minTop: Math.min(...btns.map((b) => b.top)),
        minVisH: Math.min(...btns.map((b) => b.visH)),
        dotDiff: Math.abs((dot.top + dot.bottom) / 2 - (txt.top + txt.bottom) / 2),
      };
    });
    expect(m215.minTop).toBeGreaterThanOrEqual(0);
    expect(m215.minVisH).toBeGreaterThanOrEqual(44);
    expect(m215.dotDiff).toBeLessThanOrEqual(1.5);

    await page.evaluate(() => {
      (window as unknown as { __kalemOnImeInset?: (px: number, force: boolean) => void }).__kalemOnImeInset?.(230, false);
    });
    const m230 = await page.evaluate(() => {
      const rail = document.querySelector('[data-testid="mobile-spine"]')!;
      const rr = rail.getBoundingClientRect();
      const firstTop = rail.querySelector('[data-testid="contents-toggle"]')!.getBoundingClientRect().top;
      rail.scrollTop = rail.scrollHeight;
      const last = rail.querySelector('[data-testid="focus-toggle"]')!.getBoundingClientRect();
      return {
        firstTop: Math.round(firstTop),
        focusVisH: Math.round(Math.min(last.bottom, rr.bottom) - Math.max(last.top, rr.top)),
      };
    });
    expect(m230.firstTop).toBeGreaterThanOrEqual(0);
    expect(m230.focusVisH).toBeGreaterThanOrEqual(44);
  });
});

test.describe('Apple folding Duo & iPad layouts', () => {
  test.use({ userAgent: IPHONE_UA, hasTouch: true, isMobile: true });

  test('951x669 unfolded Duo docked Margin keeps editor focus on real tap, bolds with Cmd+B, and allows Tab escape', async ({ page }) => {
    const safe = { top: 24, right: 16, bottom: 24, left: 16 };
    await page.setViewportSize({ width: 951, height: 669 });
    await initApple(page, { os: 'ios', safe, touchPoints: 5 });
    await openMobileScene(page, 'Platform at Dusk');

    await page.locator('.cm-line').first().click({ position: { x: 4, y: 10 } });
    await page.evaluate(() => {
      (window as unknown as { __kalemOnImeInset?: (px: number, force: boolean) => void }).__kalemOnImeInset?.(310, false);
    });
    await page.getByTestId('mobile-margin-toggle').tap();

    const sheet = page.getByTestId('mobile-margin-sheet');
    await expect(sheet).toBeVisible();
    await expect(sheet).toHaveAttribute('role', 'complementary');
    await expect(page.locator('.m-scrim')).toHaveCount(0);
    await expect(page.locator('main.desk')).not.toHaveAttribute('inert', '');

    const keptFocus = await page.evaluate(() => !!document.activeElement?.closest('.cm-content'));
    expect(keptFocus).toBe(true);

    const mod = await page.evaluate(() => (/Mac/.test(navigator.platform) ? 'Meta' : 'Control'));
    await page.keyboard.press(`${mod}+b`);
    await page.keyboard.type('dockedbold');
    const boldInserted = await page.evaluate(() => {
      const cm = document.querySelector('.cm-content');
      return Array.from(cm?.querySelectorAll('*') ?? []).some(
        (el) => el.textContent?.includes('dockedbold') && Number(getComputedStyle(el).fontWeight) >= 600,
      );
    });
    expect(boldInserted).toBe(true);

    await page.evaluate(() => {
      const el = document.querySelector<HTMLElement>('[data-testid="mobile-margin-sheet"] button:not([disabled])');
      el?.focus();
    });
    await page.keyboard.press('Shift+Tab');
    expect(await page.evaluate(() => !document.querySelector('[data-testid="mobile-margin-sheet"]')?.contains(document.activeElement))).toBe(true);

    await page.evaluate(() => {
      const all = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="mobile-margin-sheet"] button:not([disabled]), [data-testid="mobile-margin-sheet"] textarea:not([disabled])'));
      all[all.length - 1]?.focus();
    });
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => !document.querySelector('[data-testid="mobile-margin-sheet"]')?.contains(document.activeElement))).toBe(true);
  });

  test('834x1210 iPad Pro 11" portrait Sync spine isolates Sync from Focus and view tabs', async ({ page }) => {
    const safe = { top: 24, right: 0, bottom: 20, left: 0 };
    await page.setViewportSize({ width: 834, height: 1210 });
    await initApple(page, {
      os: 'ios',
      safe,
      touchPoints: 5,
      mockConfig: {
        settings: { theme: 'utsuwa-light', locale: 'id' },
        capabilities: { sync: true },
        sync: { book: 'synced', account: 'trial' },
      },
    });
    await openMobileScene(page, 'Platform at Dusk');
    await expect(page.getByTestId('sync-state')).toBeVisible();

    const probes = await page.evaluate(() => {
      const spine = document.querySelector('[data-testid="mobile-spine"]')!;
      const sr = spine.getBoundingClientRect();
      const sync = spine.querySelector('[data-testid="sync-state"]')!;
      const syr = sync.getBoundingClientRect();
      const views = spine.querySelector('[data-testid="tablet-spine-views"]')!;
      const vr = views.getBoundingClientRect();
      const tabs = Array.from(views.querySelectorAll('.m-vw')).map((el) => el.getBoundingClientRect());
      const focus = spine.querySelector('[data-testid="focus-toggle"]')!;
      const fbr = focus.getBoundingClientRect();
      const cx = Math.round((syr.left + syr.right) / 2);
      const tagOf = (el: Element | null) => el?.closest?.('[data-testid]')?.getAttribute('data-testid') ?? el?.tagName?.toLowerCase() ?? null;
      return {
        syncH: Math.round(syr.height),
        tabCount: tabs.length,
        minTabW: Math.min(...tabs.map((r) => r.width)),
        minTabH: Math.min(...tabs.map((r) => r.height)),
        hitAbove: tagOf(document.elementFromPoint(cx, Math.round(sr.top - 2))),
        hitCenter: tagOf(document.elementFromPoint(cx, Math.round((syr.top + syr.bottom) / 2))),
        hitBelow: tagOf(document.elementFromPoint(cx, Math.round(vr.top + 2))),
        focusLeftHit: tagOf(document.elementFromPoint(Math.round(fbr.left + 1), Math.round((fbr.top + fbr.bottom) / 2))),
      };
    });
    expect(probes.syncH).toBeGreaterThanOrEqual(44);
    expect(probes.tabCount).toBe(5);
    expect(probes.minTabW).toBeGreaterThanOrEqual(44);
    expect(probes.minTabH).toBeGreaterThanOrEqual(44);
    expect(probes.hitAbove).not.toBe('sync-state');
    expect(probes.hitCenter).toBe('sync-state');
    expect(probes.hitBelow).not.toBe('sync-state');
    expect(probes.focusLeftHit).toBe('focus-toggle');
  });

  test('466x678 folded Duo vertical rail docks Utsuwa spine below status occlusion, fits Contents tabs, and clears keyboard', async ({ page }) => {
    const safe = { top: 0, right: 84, bottom: 34, left: 0 };
    await page.setViewportSize({ width: 466, height: 678 });
    await initApple(page, {
      os: 'ios',
      safe,
      touchPoints: 5,
      mockConfig: {
        capabilities: { sync: true },
        sync: { book: 'synced', account: 'trial' },
      },
    });
    await openMobileScene(page, 'Platform at Dusk');

    await page.evaluate(() => {
      document.documentElement.dataset.duoRail = 'trailing';
      document.documentElement.style.setProperty('--duo-rail-w', '84px');
      document.documentElement.style.setProperty('--duo-rail-top', '174px');
    });

    const rest = await page.evaluate(() => {
      const spine = document.querySelector('[data-testid="mobile-spine"]')!;
      const sr = spine.getBoundingClientRect();
      const desk = document.querySelector('main.desk')!.getBoundingClientRect();
      const btns = Array.from(spine.querySelectorAll('button')).map((b) => {
        const r = b.getBoundingClientRect();
        return {
          left: Math.round(r.left),
          right: Math.round(r.right),
          top: Math.round(r.top),
          bottom: Math.round(r.bottom),
          w: Math.round(r.width),
          h: Math.round(r.height),
        };
      });
      return {
        railLeft: Math.round(sr.left),
        railTop: Math.round(sr.top),
        railRight: Math.round(sr.right),
        railBottom: Math.round(sr.bottom),
        maxBtnBottom: Math.max(...btns.map((b) => b.bottom)),
        deskRight: Math.round(desk.right),
        deskBottom: Math.round(desk.bottom),
        minW: Math.min(...btns.map((b) => b.w)),
        minH: Math.min(...btns.map((b) => b.h)),
        maxCenterDelta: Math.max(...btns.map((b) => Math.abs((b.left + b.right) / 2 - 418))),
        outOfBounds: btns.filter((b) => b.left < sr.left - 1 || b.right > sr.right + 1 || b.top < sr.top - 1 || b.bottom > sr.bottom + 1).length,
      };
    });
    expect(rest.railLeft).toBeGreaterThanOrEqual(381);
    expect(rest.railTop).toBeGreaterThanOrEqual(174);
    expect(rest.railRight).toBeLessThanOrEqual(466);
    expect(rest.railBottom).toBe(678);
    expect(rest.maxBtnBottom).toBeLessThanOrEqual(644);
    expect(rest.deskRight).toBeLessThanOrEqual(383);
    expect(rest.deskBottom).toBeGreaterThanOrEqual(640);
    expect(rest.minW).toBeGreaterThanOrEqual(44);
    expect(rest.minH).toBeGreaterThanOrEqual(44);
    expect(rest.maxCenterDelta).toBeLessThanOrEqual(1.5);
    expect(rest.outOfBounds).toBe(0);

    await page.getByTestId('contents-toggle').click();
    await expect(page.getByTestId('contents')).toBeVisible();
    const sheetMetrics = await page.evaluate(() => {
      const sheet = document.querySelector('[data-testid="contents"]')!.getBoundingClientRect();
      return {
        sheetRight: Math.round(sheet.right),
        sheetBottom: Math.round(sheet.bottom),
      };
    });
    expect(sheetMetrics.sheetRight).toBeLessThanOrEqual(383);
    expect(sheetMetrics.sheetBottom).toBe(678);
    await page.getByTestId('mobile-contents-close').click();
    await expect(page.getByTestId('contents')).toBeHidden();

    await page.getByTestId('mobile-room-toggle').click();
    await expect(page.getByTestId('mobile-room-menu')).toBeVisible();
    const roomMetrics = await page.evaluate(() => {
      const menu = document.querySelector('[data-testid="mobile-room-menu"]')!;
      const mr = menu.getBoundingClientRect();
      const items = Array.from(menu.querySelectorAll('[data-testid^="view-tab-"]')).map((el) => el.getBoundingClientRect());
      return {
        menuRight: Math.round(mr.right),
        itemCount: items.length,
        minItemW: Math.min(...items.map((r) => r.width)),
        minItemH: Math.min(...items.map((r) => r.height)),
      };
    });
    expect(roomMetrics.menuRight).toBeLessThanOrEqual(383);
    expect(roomMetrics.itemCount).toBe(5);
    expect(roomMetrics.minItemW).toBeGreaterThanOrEqual(44);
    expect(roomMetrics.minItemH).toBeGreaterThanOrEqual(44);
    await page.getByTestId('mobile-room-close').click();
    await expect(page.getByTestId('mobile-room-menu')).toBeHidden();

    await page.evaluate(() => {
      (window as unknown as { __kalemOnImeInset?: (px: number, force: boolean) => void }).__kalemOnImeInset?.(290, false);
    });
    const kbMetrics = await page.evaluate(() => {
      const spine = document.querySelector('[data-testid="mobile-spine"]')!;
      const sr = spine.getBoundingClientRect();
      const mid = document.querySelector('[data-testid="duo-kb-status"]') as HTMLElement;
      const mr = mid.getBoundingClientRect();
      const sync = mid.querySelector('[data-testid="sync-state"]')!.getBoundingClientRect();
      const save = mid.querySelector('[data-testid="save-state"]')!.getBoundingClientRect();
      const railBtns = Array.from(spine.querySelectorAll(':scope > .m-grp > button'))
        .filter((b) => getComputedStyle(b).display !== 'none')
        .map((b) => b.getBoundingClientRect());
      const contents = spine.querySelector('[data-testid="contents-toggle"]')!.getBoundingClientRect();
      const focus = spine.querySelector('[data-testid="focus-toggle"]')!.getBoundingClientRect();
      return {
        railTop: Math.round(sr.top),
        railBottom: Math.round(sr.bottom),
        railBtnCount: railBtns.length,
        minRailBtnH: Math.min(...railBtns.map((r) => Math.round(r.height))),
        maxRailBtnBottom: Math.max(...railBtns.map((r) => Math.round(r.bottom))),
        groupGap: Math.round(focus.top - contents.bottom),
        midTop: Math.round(mr.top),
        midBottom: Math.round(mr.bottom),
        midRight: Math.round(mr.right),
        saveVis: save.width > 0 && save.height > 0,
        syncH: Math.round(sync.height),
      };
    });
    expect(kbMetrics.railTop).toBeGreaterThanOrEqual(174);
    expect(kbMetrics.railBottom).toBeLessThanOrEqual(389);
    expect(kbMetrics.railBtnCount).toBe(3);
    expect(kbMetrics.minRailBtnH).toBeGreaterThanOrEqual(44);
    expect(kbMetrics.maxRailBtnBottom).toBeLessThanOrEqual(389);
    expect(kbMetrics.groupGap).toBeGreaterThanOrEqual(10);
    expect(kbMetrics.midBottom).toBeLessThanOrEqual(389);
    expect(kbMetrics.midRight).toBeLessThanOrEqual(383);
    expect(kbMetrics.saveVis).toBe(true);
    expect(kbMetrics.syncH).toBeGreaterThanOrEqual(44);

    await page.evaluate(() => {
      (window as unknown as { __kalemOnImeInset?: (px: number, force: boolean) => void }).__kalemOnImeInset?.(370, false);
    });
    const tightKb = await page.evaluate(() => {
      const spine = document.querySelector('[data-testid="mobile-spine"]')!;
      const bar = document.querySelector('[data-testid="duo-kb-status"]')!;
      const railBtns = Array.from(spine.querySelectorAll(':scope > .m-grp > button'))
        .filter((b) => getComputedStyle(b).display !== 'none')
        .map((b) => ({ id: b.getAttribute('data-testid'), r: b.getBoundingClientRect() }));
      const barBtns = Array.from(bar.querySelectorAll('button'))
        .filter((b) => getComputedStyle(b).display !== 'none')
        .map((b) => ({ id: b.getAttribute('data-testid'), r: b.getBoundingClientRect() }));
      const save = bar.querySelector('[data-testid="save-state"]')!.getBoundingClientRect();
      const sess = bar.querySelector('[data-testid="mobile-session-count"]')!.getBoundingClientRect();
      const margin = spine.querySelector('[data-testid="mobile-margin-toggle"]')!.getBoundingClientRect();
      const focus = bar.querySelector('[data-testid="duo-kb-focus-toggle"]')!.getBoundingClientRect();
      return {
        railIds: railBtns.map((b) => b.id),
        barIds: barBtns.map((b) => b.id),
        minW: Math.min(...[...railBtns, ...barBtns].map((b) => Math.round(b.r.width))),
        minH: Math.min(...[...railBtns, ...barBtns].map((b) => Math.round(b.r.height))),
        maxBottom: Math.max(...[...railBtns, ...barBtns].map((b) => Math.round(b.r.bottom))),
        saveVis: save.width > 0 && save.height > 0,
        sessVis: sess.width > 0 && sess.height > 0,
        marginBarAlign: Math.abs((margin.top + margin.bottom) / 2 - (focus.top + focus.bottom) / 2),
      };
    });
    expect(tightKb.railIds).toEqual(['contents-toggle', 'mobile-margin-toggle']);
    expect(tightKb.barIds).toContain('duo-kb-focus-toggle');
    expect(tightKb.barIds).not.toContain('duo-kb-codex-toggle');
    expect(tightKb.minW).toBeGreaterThanOrEqual(44);
    expect(tightKb.minH).toBeGreaterThanOrEqual(44);
    expect(tightKb.maxBottom).toBeLessThanOrEqual(309);
    expect(tightKb.saveVis).toBe(true);
    expect(tightKb.sessVis).toBe(true);
    expect(tightKb.marginBarAlign).toBeLessThanOrEqual(1);

    await page.evaluate(() => {
      (window as unknown as { __kalemOnImeInset?: (px: number, force: boolean) => void }).__kalemOnImeInset?.(0, false);
      const r = document.documentElement;
      r.dataset.duoRail = 'leading';
      r.style.setProperty('--safe-left', '84px');
      r.style.setProperty('--safe-right', '0px');
    });
    const leading = await page.evaluate(() => {
      const spine = document.querySelector('[data-testid="mobile-spine"]')!;
      const sr = spine.getBoundingClientRect();
      const desk = document.querySelector('main.desk')!.getBoundingClientRect();
      const btns = Array.from(spine.querySelectorAll('button')).map((b) => b.getBoundingClientRect());
      return {
        railLeft: Math.round(sr.left),
        railRight: Math.round(sr.right),
        deskLeft: Math.round(desk.left),
        deskWidth: Math.round(desk.width),
        maxCenterDelta: Math.max(...btns.map((b) => Math.abs((b.left + b.right) / 2 - 48))),
      };
    });
    expect(leading.railLeft).toBe(0);
    expect(leading.railRight).toBe(84);
    expect(leading.deskLeft).toBeGreaterThanOrEqual(83);
    expect(leading.deskWidth).toBeGreaterThanOrEqual(381);
    expect(leading.maxCenterDelta).toBeLessThanOrEqual(1.5);

    await page.getByTestId('mobile-room-toggle').click();
    await page.getByTestId('mobile-room-menu').getByTestId('view-tab-codex').click();
    await page.getByTestId('cast-names-open').click();
    await expect(page.getByTestId('names-view')).toBeVisible();
    const duoLeadingNames = await page.evaluate(() => {
      const view = document.querySelector<HTMLElement>('[data-testid="names-view"]')!.getBoundingClientRect();
      const desk = document.querySelector<HTMLElement>('main.desk')!.getBoundingClientRect();
      return {
        leftDelta: Math.abs(view.left - desk.left),
        rightDelta: Math.abs(view.right - desk.right),
        bottomDelta: Math.abs(view.bottom - desk.bottom),
      };
    });
    expect(duoLeadingNames.leftDelta).toBeLessThanOrEqual(1);
    expect(duoLeadingNames.rightDelta).toBeLessThanOrEqual(1);
    expect(duoLeadingNames.bottomDelta).toBeLessThanOrEqual(1);
  });
});

test.describe('Apple iPad Pro landscape desktop-class layout', () => {
  test.use({ userAgent: IPAD_UA, hasTouch: true, isMobile: false });

  test('iPad Pro 11" landscape keeps readable prose and untruncated Contents rows', async ({ page }) => {
    const safe = { top: 24, right: 0, bottom: 20, left: 0 };
    await page.setViewportSize({ width: 1210, height: 834 });
    await initApple(page, { os: 'ios', safe, touchPoints: 5 });
    await openMobileScene(page, 'Platform at Dusk');

    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    const metrics = await page.evaluate(() => {
      const textCol = document.querySelector('.write .textcol')?.getBoundingClientRect();
      const rows = Array.from(document.querySelectorAll('[data-testid="binder-node-title"]'));
      const truncated = rows.filter((el) => el.scrollWidth > el.clientWidth + 1).length;
      return {
        textW: textCol ? Math.round(textCol.width) : 0,
        rowCount: rows.length,
        truncated,
      };
    });
    expect(metrics.textW).toBeGreaterThanOrEqual(460);
    expect(metrics.rowCount).toBeGreaterThanOrEqual(6);
    expect(metrics.truncated).toBe(0);
  });
});
