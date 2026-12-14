import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import type { Page } from '@playwright/test';

import { SAMPLE_TITLE, TIMELINE_BREAK_SCENE, TIMELINE_FLASHBACK } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock } from '../helpers/ipc';
import { openMobileSample } from '../helpers/mobile';
import { gotoWelcome, settled } from '../helpers/ui';
import { reviewOutput } from './shot';

const DARK = { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'], contentsOpen: false };
const LIGHT = { theme: 'utsuwa-light', themeDark: 'utsuwa-light', themeLight: 'utsuwa-light', hintsSeen: ['bubble'], contentsOpen: false };
const PHONE_UA = 'Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36';
const TABLET_UA = 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36';
const ROOM = '[data-testid="timeline-view"]';

async function capture(page: Page, name: string) {
  const dir = reviewOutput();
  await mkdir(dir, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  await settled(page);
  await page.mouse.move(0, 0);
  await page.waitForTimeout(150);
  await page.screenshot({ path: join(dir, `${name}.png`), animations: 'disabled' });
}

async function openTimeline(page: Page) {
  const u = await gotoWelcome(page);
  await u.recent(SAMPLE_TITLE).click();
  await expect(u.welcome).toBeHidden();
  await settled(page);
  await page.getByTestId('spine-plot').click();
  await page.getByTestId('plot-timeline').click();
  await expect(page.getByTestId('timeline-view')).toBeVisible();
  await expect(page.getByTestId('timeline-slip').first()).toBeVisible();
  await settled(page);
  return u;
}

const slip = (page: Page, title: string) => page.getByTestId('timeline-slip').filter({ hasText: title }).first();

async function gutterClear(page: Page) {
  const gutter = await page.locator('[data-testid="timeline-lane"] .row-lab').first().boundingBox();
  for (const s of await page.getByTestId('timeline-slip').all()) {
    const b = await s.boundingBox();
    if (b && b.x < gutter!.x + gutter!.width && b.x + b.width > gutter!.x + gutter!.width) expect.soft(b.x, `${await s.getAttribute('data-id')} opens half behind the gutter`).toBeGreaterThanOrEqual(gutter!.x + gutter!.width + 8);
  }
}

async function auditTouch(page: Page, root: string, controls: string) {
  return page.evaluate(
    ([rootSel, ctrlSel]) => {
      const host = document.querySelector(rootSel);
      if (!host) return [`missing ${rootSel}`];
      const out: string[] = [];
      for (const el of host.querySelectorAll(ctrlSel)) {
        const r = el.getBoundingClientRect();
        if (r.width === 0 || r.height === 0) continue;
        if (r.width < 43.5 || r.height < 43.5) {
          const name = el.getAttribute('data-testid') || el.getAttribute('aria-label') || el.textContent?.trim().slice(0, 32) || el.tagName;
          out.push(`${name} ${Math.round(r.width)}x${Math.round(r.height)}`);
        }
      }
      return out;
    },
    [root, controls] as const,
  );
}

test.describe('Issue #30: Timeline desktop (Dark)', () => {
  test.use({ mockConfig: { seed: 'timeline', settings: DARK } });

  test('whole story, folds, lifespans, keyboard, and axe', async ({ page }) => {
    await openTimeline(page);
    await expect(page.getByTestId('timeline-cal-trigger')).toContainText('Gregorian');
    await expect(page.getByTestId('timeline-dual-label')).toHaveCount(0);
    await expect(page.getByTestId('timeline-fold').first()).toBeVisible();
    await expect(page.getByTestId('timeline-life').first()).toBeVisible();
    await expect(page.locator('[data-testid="timeline-slip"][data-flashback="true"]').filter({ hasText: TIMELINE_FLASHBACK })).toHaveCount(1);
    await expect(page.locator('[data-testid="timeline-slip"][data-flagged="true"]')).toHaveCount(1);
    await expect(page.getByTestId('timeline-echo').first()).toBeAttached();
    await expect(page.getByTestId('timeline-plumb').first()).toBeAttached();
    await capture(page, 'timeline-30-desktop-dark');
    expect(await axe(page, ROOM), 'timeline desktop dark axe').toEqual([]);
    const firstLane = await page.getByTestId('timeline-lane').first().boundingBox();
    expect(firstLane!.y, 'first swimlane starts high on a 1440x900 window').toBeLessThanOrEqual(440);
    const ruler = await page.getByTestId('timeline-ruler').boundingBox();
    for (const s of await page.getByTestId('timeline-slip').all()) {
      const b = await s.boundingBox();
      if (b) expect(b.x + b.width, 'no slip runs past the ruler').toBeLessThanOrEqual(ruler!.x + ruler!.width + 0.5);
    }

    const lane = page.getByTestId('timeline-lane-toggle').nth(1);
    await lane.click();
    await expect(lane).toHaveAttribute('aria-expanded', 'false');
    await lane.click();
    await expect(lane).toHaveAttribute('aria-expanded', 'true');

    const fold = page.getByTestId('timeline-fold').first();
    await fold.click();
    await expect(page.getByTestId('timeline-fold').first()).toHaveAttribute('aria-expanded', 'true');
    await expect(page.getByTestId('timeline-orient')).toBeVisible();
    await page.getByTestId('timeline-fold-all').click();
    await expect(page.locator('[data-testid="timeline-fold"][aria-expanded="true"]')).toHaveCount(0);

    await page.locator('[data-timeline-room]').focus();
    await page.keyboard.press('ArrowRight');
    await expect(page.getByTestId('timeline-ledger-title')).toBeVisible();
    const first = await page.getByTestId('timeline-ledger-title').textContent();
    await page.keyboard.press('ArrowRight');
    await expect(page.getByTestId('timeline-ledger-title')).not.toHaveText(first ?? '');
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('timeline-tally')).toBeVisible();

    await page.getByTestId('timeline-lifespans').click();
    await expect(page.getByTestId('timeline-life')).toHaveCount(0);
    await page.getByTestId('timeline-lifespans').click();
    await expect(page.getByTestId('timeline-life').first()).toBeVisible();
  });

  test('custom calendar builder sheet', async ({ page }) => {
    await openTimeline(page);
    await page.getByTestId('timeline-cal-trigger').click();
    const sheet = page.getByTestId('timeline-calendar-sheet');
    await expect(sheet).toBeVisible();
    await page.getByTestId('timeline-cal-custom').click();
    await expect(page.getByTestId('timeline-builder')).toBeVisible();
    await page.getByTestId('timeline-preset').filter({ hasText: 'Reckoning of Aster' }).click();
    await expect(page.getByTestId('timeline-custom-name')).toHaveValue('Reckoning of Aster');
    await expect(page.getByTestId('timeline-cal-preview')).toContainText('AR');
    await expect(page.getByTestId('timeline-cal-close')).toBeVisible();
    await capture(page, 'timeline-30-calendar-sheet-dark');
    expect(await axe(page, '[data-testid="timeline-calendar-sheet"]'), 'calendar sheet axe').toEqual([]);
    await page.getByTestId('timeline-cal-save').click();
    await expect(sheet).toBeHidden();
    await expect(page.getByTestId('timeline-cal-trigger')).toContainText('Reckoning of Aster');
    await expect(slip(page, 'Platform at Dusk')).toContainText('AR');

    await slip(page, 'Platform at Dusk').click();
    await expect(page.getByTestId('timeline-ledger-when-form')).toBeVisible();
    const before = await page.getByTestId('timeline-ledger-iso').textContent();
    const day = page.getByTestId('timeline-ledger-day');
    const was = Number(await day.inputValue());
    await day.fill(String(was === 1 ? 2 : was - 1));
    await day.press('Enter');
    await expect(page.getByTestId('timeline-ledger-iso')).not.toHaveText(before ?? '');
    await expect(page.getByTestId('timeline-ledger-date')).toContainText('AR');
    await page.getByTestId('timeline-undo').click();
    await expect(page.getByTestId('timeline-ledger-iso')).toHaveText(before ?? '');
  });

  test('dual calendar ruler', async ({ page }) => {
    await openTimeline(page);
    await page.getByTestId('timeline-cal-trigger').click();
    await page.getByTestId('timeline-second-japanese').click();
    await page.getByTestId('timeline-cal-save').click();
    await expect(page.getByTestId('timeline-calendar-sheet')).toBeHidden();
    await expect(page.getByTestId('timeline-dual-label')).toBeVisible();
    await expect(page.getByTestId('timeline-dual-tick').first()).toBeAttached();
    await expect(page.getByTestId('timeline-cal-trigger')).toContainText('Japanese');
    await capture(page, 'timeline-30-dual-calendar-dark');
    expect(await axe(page, ROOM), 'dual calendar axe').toEqual([]);

    await slip(page, 'Platform at Dusk').click();
    await expect(page.getByTestId('timeline-second-line')).toBeVisible();
    await expect(page.getByTestId('timeline-second-line')).toContainText('Japanese');
    await capture(page, 'timeline-30-dual-selected-dark');
    expect(await axe(page, ROOM), 'dual selected axe').toEqual([]);
  });

  test('unscheduled tray, scheduling a scene, adding an event, and the guide', async ({ page }) => {
    await openTimeline(page);
    await page.getByTestId('timeline-unscheduled-toggle').click();
    const tray = page.getByTestId('timeline-tray');
    await expect(tray).toBeVisible();
    await expect(page.getByTestId('timeline-unscheduled')).toHaveCount(2);
    const row = page.getByTestId('timeline-unscheduled').filter({ hasText: 'Salt on the Sill' });
    await row.getByTestId('timeline-unscheduled-when').fill('16 Aug 1989');
    await expect(row.getByRole('status')).toContainText('1989');
    await page.getByTestId('timeline-guide-toggle').click();
    await expect(page.getByTestId('timeline-guide')).toBeVisible();
    await capture(page, 'timeline-30-unscheduled-guide-dark');
    expect(await axe(page, ROOM), 'tray axe').toEqual([]);
    expect(await axe(page, '[data-testid="timeline-guide"]'), 'guide axe').toEqual([]);
    await page.getByTestId('timeline-guide-close').click();
    await expect(page.getByTestId('timeline-guide')).toBeHidden();

    await row.getByTestId('timeline-unscheduled-place').click();
    await expect(slip(page, 'Salt on the Sill')).toBeVisible();
    await expect(page.getByTestId('timeline-unscheduled')).toHaveCount(1);
    await page.getByTestId('timeline-undo').click();
    await expect(page.getByTestId('timeline-unscheduled')).toHaveCount(2);

    await page.getByTestId('timeline-add-toggle').click();
    await page.getByTestId('timeline-add-title').fill('Harbour lights fail');
    await page.getByTestId('timeline-add-when').fill('3 Sep 1989');
    await expect(page.getByTestId('timeline-add-preview')).toContainText('1989');
    await page.getByTestId('timeline-add-save').click();
    await expect(page.getByTestId('timeline-add-drawer')).toBeHidden();
    await expect(slip(page, 'Harbour lights fail')).toBeVisible();

    await page.getByTestId('timeline-filter-toggle').click();
    await page.getByTestId('timeline-filter-text').fill('harbour lights');
    await expect(page.locator('[data-testid="timeline-slip"]:not([data-dim="true"])').filter({ hasText: 'Harbour lights fail' })).toHaveCount(1);
    await page.getByTestId('timeline-filter-clear').click();
  });
});

test.describe('Issue #30: Timeline selected slip (1280x800)', () => {
  test.use({ viewport: { width: 1280, height: 800 }, mockConfig: { seed: 'timeline', settings: DARK } });

  test('continuity query, mark as memory, undo, and the ledger', async ({ page }) => {
    await openTimeline(page);
    await page.getByTestId('timeline-proof-jump').click();
    const flagged = slip(page, TIMELINE_BREAK_SCENE);
    await expect(flagged).toHaveAttribute('data-flagged', 'true');
    await expect(page.getByTestId('timeline-ledger-title')).toHaveText(TIMELINE_BREAK_SCENE);
    await expect(page.getByTestId('timeline-qy')).toBeVisible();
    await expect(page.getByTestId('timeline-ring').first()).toBeVisible();
    await gutterClear(page);
    await page.getByTestId('timeline-ledger-when').focus();
    await page.getByTestId('timeline-ledger-when').blur();
    await expect(page.getByTestId('timeline-ledger-when-form')).toBeVisible();
    await capture(page, 'timeline-30-selected-dark');
    expect(await axe(page, ROOM), 'selected axe').toEqual([]);

    const time = page.getByTestId('timeline-ledger-time');
    const was = await time.inputValue();
    await time.fill('23:30');
    await time.press('Enter');
    await expect(page.getByTestId('timeline-ledger-date')).toContainText('23:30');
    await expect(flagged).toContainText('23:30');
    await page.getByTestId('timeline-undo').click();
    await expect(time).toHaveValue(was);

    await page.getByTestId('timeline-mark-memory').click();
    await expect(page.getByTestId('timeline-memory-note')).toBeVisible();
    await expect(page.locator('[data-testid="timeline-slip"][data-flagged="true"]')).toHaveCount(0);
    await page.getByTestId('timeline-qy-undo').click();
    await expect(page.getByTestId('timeline-qy')).toBeVisible();
    await expect(page.locator('[data-testid="timeline-slip"][data-flagged="true"]')).toHaveCount(1);
  });
});

test.describe('Issue #30: Timeline light (Washi)', () => {
  test.use({ colorScheme: 'light', mockConfig: { seed: 'timeline', settings: LIGHT } });

  test('desktop light', async ({ page }) => {
    await openTimeline(page);
    await capture(page, 'timeline-30-desktop-light');
    expect(await axe(page, ROOM), 'timeline light axe').toEqual([]);
  });
});

test.describe('Issue #30: Timeline empty (Dark)', () => {
  test.use({ mockConfig: { settings: DARK } });

  test('empty timeline in a new book', async ({ page }) => {
    const u = await gotoWelcome(page);
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeTitle.fill('Buku Baru');
    await u.welcomeCreate.click();
    await expect(u.welcome).toBeHidden();
    await settled(page);
    await page.getByTestId('spine-plot').click();
  await page.getByTestId('plot-timeline').click();
    await expect(page.getByTestId('timeline-empty')).toBeVisible();
    await capture(page, 'timeline-30-empty-dark');
    expect(await axe(page, ROOM), 'empty timeline axe').toEqual([]);
  });
});

test.describe('Issue #30: Timeline Indonesian', () => {
  test.use({ locale: 'id-ID', mockConfig: { seed: 'timeline', settings: DARK } });

  test('desktop id-ID', async ({ page }) => {
    await openTimeline(page);
    await expect(page.getByTestId('timeline-cal-trigger')).toContainText('Masehi');
    await expect(page.getByTestId('timeline-lifespans')).toContainText('Rentang hidup');
    await expect(page.getByTestId('timeline-view')).toContainText('Agu');
    await expect(page.getByTestId('timeline-map')).not.toContainText(/\b(Aug|May|Oct|Dec)\b/);
    await expect(page.getByTestId('timeline-fold').first()).toContainText('thn');
    await capture(page, 'timeline-30-desktop-id');
    expect(await axe(page, ROOM), 'timeline id axe').toEqual([]);
  });
});

test.describe('Issue #30: Timeline narrow (900x760)', () => {
  test.use({ viewport: { width: 900, height: 760 }, mockConfig: { seed: 'timeline', settings: DARK } });

  test('narrow desktop', async ({ page }) => {
    await openTimeline(page);
    await expect(page.getByTestId('timeline-margin-pane')).toHaveCount(0);
    await capture(page, 'timeline-30-narrow-dark');
    expect(await axe(page, ROOM), 'narrow axe').toEqual([]);

    await slip(page, 'Platform at Dusk').click();
    const pane = page.getByTestId('timeline-margin-pane');
    await expect(pane).toBeVisible();
    await expect(pane.getByTestId('timeline-ledger-title')).toHaveText('Platform at Dusk');
    await gutterClear(page);
    await capture(page, 'timeline-30-narrow-selected-dark');
    expect(await axe(page, ROOM), 'narrow drawer axe').toEqual([]);
    await page.keyboard.press('Escape');
    await expect(pane).toHaveCount(0);

    await page.getByTestId('timeline-margin-toggle').click();
    await expect(page.getByTestId('timeline-tally')).toBeVisible();
    await page.getByTestId('timeline-margin-close').click();
    await expect(page.getByTestId('timeline-margin-pane')).toHaveCount(0);
  });
});

test.describe('Issue #30: Timeline 728 wide', () => {
  test.use({ viewport: { width: 728, height: 900 }, mockConfig: { seed: 'timeline', settings: DARK } });

  test('728 wide window', async ({ page }) => {
    await openTimeline(page);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(overflow, 'no sideways page scroll').toBeLessThanOrEqual(0);
    await gutterClear(page);
    await expect(page.getByTestId('timeline-pan-cue')).toBeVisible();
    await capture(page, 'timeline-30-728-dark');
    expect(await axe(page, ROOM), '728 axe').toEqual([]);
  });
});

test.describe('Issue #30: Timeline Android tablet portrait (825x1318)', () => {
  test.use({
    viewport: { width: 825, height: 1318 },
    userAgent: TABLET_UA,
    hasTouch: true,
    isMobile: true,
    mockConfig: { seed: 'timeline', settings: DARK },
  });

  test('tablet timeline from the spine', async ({ page }) => {
    await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await page.getByTestId('view-tab-timeline').tap();
    await expect(page.getByTestId('timeline-view')).toBeVisible();
    await expect(page.getByTestId('timeline-slip').first()).toBeVisible();
    await expect(page.locator('.leg-note')).toContainText('Tap a slip');
    await capture(page, 'timeline-30-tablet-dark');
    expect(await axe(page, ROOM), 'tablet axe').toEqual([]);
    expect(await auditTouch(page, ROOM, '.room-head button, [data-testid="timeline-lane-toggle"]'), 'tablet controls >= 44px').toEqual([]);

    await page.getByTestId('timeline-proof-jump').tap();
    const pane = page.getByTestId('timeline-margin-pane');
    await expect(pane).toBeVisible();
    await expect(pane.getByTestId('timeline-qy')).toBeVisible();
    const box = await pane.boundingBox();
    const spine = await page.locator('nav').filter({ has: page.getByTestId('mobile-margin-toggle') }).boundingBox();
    if (spine) expect(box!.y + box!.height, 'the margin clears the bottom spine').toBeLessThanOrEqual(spine.y + 0.5);
    await capture(page, 'timeline-30-tablet-margin-dark');
    expect(await axe(page, ROOM), 'tablet margin axe').toEqual([]);
    expect(await auditTouch(page, '[data-testid="timeline-margin-pane"]', 'button'), 'tablet margin controls >= 44px').toEqual([]);
    await pane.getByTestId('timeline-margin-close').tap();
    await expect(pane).toHaveCount(0);
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`Issue #30: Timeline phone (${scheme})`, () => {
    test.use({
      viewport: { width: 390, height: 844 },
      userAgent: PHONE_UA,
      hasTouch: true,
      isMobile: true,
      colorScheme: scheme,
      mockConfig: { seed: 'timeline', settings: scheme === 'dark' ? DARK : LIGHT },
    });

    test(`phone rail and sheet (${scheme})`, async ({ page }) => {
      await openMobileSample(page);
      await page.getByTestId('mobile-timeline-toggle').tap();
      await expect(page.getByTestId('timeline-view')).toBeVisible();
      await expect(page.getByTestId('timeline-rail')).toBeVisible();
      await expect(page.getByTestId('timeline-rail-gap').first()).toBeVisible();
      const first = await page.getByTestId('timeline-rail-card').first().boundingBox();
      expect(first!.y, 'the first slip starts high on the phone').toBeLessThanOrEqual(310);
      await capture(page, `timeline-30-phone-${scheme}`);
      expect(await axe(page, ROOM), `phone ${scheme} axe`).toEqual([]);
      expect(await auditTouch(page, ROOM, 'button'), 'phone controls >= 44px').toEqual([]);
      if (scheme === 'light') return;

      await page.getByTestId('timeline-rail-card').filter({ hasText: TIMELINE_BREAK_SCENE }).tap();
      const sheet = page.getByTestId('timeline-phone-sheet');
      await expect(sheet).toBeVisible();
      await expect(sheet.getByTestId('timeline-qy')).toBeVisible();
      const sb = await sheet.boundingBox();
      expect(sb!.height, 'the sheet opens at half height').toBeLessThan(844 * 0.6);
      const card = await page.getByTestId('timeline-rail-card').filter({ hasText: TIMELINE_BREAK_SCENE }).boundingBox();
      expect(card!.y + card!.height, 'the picked slip shows above the sheet').toBeLessThanOrEqual(sb!.y);
      await capture(page, 'timeline-30-phone-sheet-dark');
      expect(await axe(page, '[data-testid="timeline-phone-sheet"]'), 'phone sheet axe').toEqual([]);
      expect(await auditTouch(page, '[data-testid="timeline-phone-sheet"]', 'button'), 'sheet controls >= 44px').toEqual([]);

      const grab = page.getByTestId('timeline-phone-grab');
      const box = (await grab.boundingBox())!;
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width / 2, box.y + 160, { steps: 6 });
      await page.mouse.up();
      await expect(sheet).toBeHidden();

      await page.getByTestId('timeline-rail-card').first().tap();
      await expect(sheet).toBeVisible();
      await page.getByTestId('timeline-phone-expand').tap();
      await expect(page.getByTestId('timeline-phone-expand')).toHaveAttribute('aria-pressed', 'true');
      await sheet.getByTestId('timeline-margin-close').tap();
      await expect(sheet).toBeHidden();
    });
  });
}
