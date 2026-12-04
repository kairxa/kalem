import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import type { Locator, Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { mock } from '../helpers/ipc';
import { translate } from '../../src/dev/mock-sample-lang';
import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { openMobileSample } from '../helpers/mobile';
import { card, diskText, kalemYaml, openPlot, tid } from '../helpers/plot';
import { pickOption } from '../helpers/select';
import { gotoWelcome, openSample, settled, ui } from '../helpers/ui';
import { reviewOutput } from './shot';

const DARK = { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'], contentsOpen: false };
const LIGHT = { theme: 'utsuwa-light', themeDark: 'utsuwa-light', themeLight: 'utsuwa-light', hintsSeen: ['bubble'], contentsOpen: false };
const TABLET_UA = 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36';
const TOKO = 'Toko Alat Tulis Kisaragi';
const LANTERNS = 'Lanterns on the Water';

async function capture(page: Page, name: string, opts: { keepMouse?: boolean } = {}) {
  const dir = reviewOutput();
  await mkdir(dir, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  await settled(page);
  if (!opts.keepMouse) await page.mouse.move(0, 0);
  await page.waitForTimeout(220);
  await page.screenshot({ path: join(dir, `${name}.png`), animations: 'disabled' });
}

async function plotView(page: Page) {
  await openSample(page);
  await openPlot(page);
  await expect(tid(page, 'plot-grid')).toBeVisible();
}

const ledgerRow = (page: Page, beat: string): Locator => page.locator(`[data-testid="plot-beat"][data-beat="${beat}"] [data-testid="plot-beat-row"]`);

async function touchAudit(page: Page, rootSelector: string, controlSelector: string) {
  return page.evaluate(
    ([rootSel, ctrlSel]) => {
      const root = document.querySelector(rootSel);
      if (!root) return { tooSmall: [{ label: `missing ${rootSel}`, w: 0, h: 0 }], overlaps: [] as { a: string; b: string }[] };
      const describe = (el: Element) => el.getAttribute('data-testid') || el.getAttribute('aria-label') || el.textContent?.trim().slice(0, 32) || el.tagName;
      const hitRect = (el: Element) => {
        const r = el.getBoundingClientRect();
        let { top, bottom, left, right } = r;
        for (const pseudo of ['::before', '::after'] as const) {
          const ps = getComputedStyle(el, pseudo);
          if (ps.content === 'none' || ps.position !== 'absolute' || ps.pointerEvents === 'none') continue;
          const inset = (v: string) => (Number.isFinite(parseFloat(v)) ? parseFloat(v) : 0);
          top = Math.min(top, r.top + inset(ps.top));
          left = Math.min(left, r.left + inset(ps.left));
          bottom = Math.max(bottom, r.bottom - inset(ps.bottom));
          right = Math.max(right, r.right - inset(ps.right));
        }
        return { top, bottom, left, right, width: right - left, height: bottom - top };
      };
      const tooSmall: { label: string; w: number; h: number }[] = [];
      const boxes: { label: string; rect: ReturnType<typeof hitRect> }[] = [];
      for (const el of root.querySelectorAll(ctrlSel)) {
        const raw = el.getBoundingClientRect();
        if (raw.width === 0 || raw.height === 0 || !(el as HTMLElement).checkVisibility()) continue;
        const rect = hitRect(el);
        const label = describe(el);
        if (rect.height < 43.5 || rect.width < 43.5) tooSmall.push({ label, w: Math.round(rect.width * 10) / 10, h: Math.round(rect.height * 10) / 10 });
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

test.describe('Issue #49: the Plot grid, dark', () => {
  test.use({ mockConfig: { seed: 'plot', settings: DARK } });

  test('resting grid: two-row ruler, woven threads, echo slips and the beat ledger', async ({ page }) => {
    await plotView(page);
    await expect(tid(page, 'plot-beats')).toBeVisible();
    await expect(page.locator('[data-testid="plot-beat-target"]')).toHaveCount(15);
    await expect(page.locator('[data-testid="plot-beat-actual"]')).toHaveCount(4);
    await expect(card(page, TOKO, 'harbour')).toHaveAttribute('data-echo', 'true');
    await expect(card(page, TOKO, 'main')).not.toHaveAttribute('data-echo', 'true');
    await expect(tid(page, 'plot-margin')).toHaveAttribute('data-mode', 'ledger');
    await expect(page.locator('[data-testid="plot-view"] [title]')).toHaveCount(0);
    await capture(page, 'plot-49-desktop-dark');
    expect(await axe(page, '[data-testid="plot-view"]'), 'resting grid axe').toEqual([]);

    const cluster = page.locator('[data-testid="plot-ruler-cluster"]').first();
    await expect(cluster).toBeVisible();
    await cluster.click();
    await expect(tid(page, 'plot-ruler-pop')).toBeVisible();
    await expect(page.locator('[data-testid="plot-ruler-pop-beat"]')).toHaveCount(2);
    await capture(page, 'plot-49-ruler-cluster-dark', { keepMouse: true });
    expect(await axe(page, '[data-testid="plot-view"]'), 'cluster popover axe').toEqual([]);
    await page.keyboard.press('Escape');
    await expect(tid(page, 'plot-ruler-pop')).toHaveCount(0);
  });

  test('synopses expand and the inspector edits a scene: make primary, open in Write', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await plotView(page);
    await page.locator('body').press('s');
    await expect(tid(page, 'plot-synopses')).toHaveAttribute('aria-pressed', 'true');
    await expect(page.locator('[data-grid-sheet]')).toHaveClass(/show-syn/);
    await expect.poll(async () => (await mock.store(page)).plotSynopses).toBe(true);
    await card(page, TOKO, 'main').click();
    const ins = tid(page, 'plot-inspector');
    await expect(ins).toBeVisible();
    await expect(tid(page, 'plot-inspector-title')).toHaveText(TOKO);
    await expect(ins.locator('[data-testid="plot-inspector-plotline"][data-plotline="harbour"] [data-testid="plot-make-primary"]')).toBeVisible();
    await capture(page, 'plot-49-synopses-inspector-dark');
    expect(await axe(page, '[data-testid="plot-view"]'), 'inspector axe').toEqual([]);

    await ins.locator('[data-testid="plot-inspector-plotline"][data-plotline="harbour"] [data-testid="plot-make-primary"]').click();
    await expect.poll(async () => (await diskText(page, `${TOKO}.md`)).match(/plotlines:\s*\[([^\]]*)\]/)?.[1].replace(/\s/g, '')).toBe('harbour,main');
    await expect(card(page, TOKO, 'harbour')).not.toHaveAttribute('data-echo', 'true');
    await expect(card(page, TOKO, 'main')).toHaveAttribute('data-echo', 'true');
    await page.keyboard.press('Escape');
    await expect(tid(page, 'plot-margin')).toHaveAttribute('data-mode', 'ledger');
    await page.keyboard.press('Control+z');
    await expect.poll(async () => (await diskText(page, `${TOKO}.md`)).match(/plotlines:\s*\[([^\]]*)\]/)?.[1].replace(/\s/g, '')).toBe('main,harbour');

    await card(page, LANTERNS).click();
    await tid(page, 'plot-inspector-open').click();
    await expect(ui(page).app).toHaveAttribute('data-view', 'write');
    await expect(ui(page).sceneTitle).toHaveText(LANTERNS);
  });

  test('a beat armed from the ledger previews its drift on a card; the dye popover is open', async ({ page }) => {
    await plotView(page);
    await ledgerRow(page, 'debate').click();
    await expect(tid(page, 'plot-arm')).toBeVisible();
    await expect(page.locator('[data-testid="plot-ruler-range"][data-beat="debate"]')).toHaveAttribute('data-lit', 'true');
    const dot = page.locator('[data-testid="plot-row"][data-plotline="kai-letters"] [data-testid="plot-row-dye"]');
    await dot.focus();
    await page.keyboard.press('Enter');
    await expect(tid(page, 'plot-dye-menu')).toBeVisible();
    await card(page, 'Cap Pos').hover();
    await expect(tid(page, 'plot-tip-delta')).toContainText(/Would land at \d+% against 10–20%: \+\d+ points late · replaces Midpoint/);
    await expect(tid(page, 'plot-arm-preview')).toContainText('replaces Midpoint');
    await expect(tid(page, 'plot-ruler-ghost')).toBeVisible();
    await capture(page, 'plot-49-dye-popover-drift-dark', { keepMouse: true });
  });

  test('story order: Open in Timeline, the pacing note and no + Chapter', async ({ page }) => {
    await plotView(page);
    await page.locator('body').press('m');
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'story');
    await expect(tid(page, 'plot-add-column')).toHaveCount(0);
    await expect(tid(page, 'plot-open-timeline')).toBeVisible();
    await expect(tid(page, 'plot-ruler-story')).toBeVisible();
    await expect(tid(page, 'plot-pacing-note')).not.toContainText(t('en', 'plot.rulerStory'));
    await expect(tid(page, 'plot-story-note')).not.toContainText(t('en', 'plot.rulerStory'));
    await capture(page, 'plot-49-story-order-dark');
    expect(await axe(page, '[data-testid="plot-view"]'), 'story order axe').toEqual([]);
    await tid(page, 'plot-open-timeline').click();
  });

  test('Structure: None hides the ruler and shows the book overview', async ({ page }) => {
    await plotView(page);
    await pickOption(page, 'plot-structure', 'none');
    await expect(tid(page, 'plot-beats')).toHaveCount(0);
    await expect(tid(page, 'plot-margin')).toHaveAttribute('data-mode', 'overview');
    await expect(tid(page, 'plot-overview-plotlines')).toContainText('Main plot');
    await capture(page, 'plot-49-no-structure-dark');
    expect(await axe(page, '[data-testid="plot-view"]'), 'overview axe').toEqual([]);
  });

  test('the ? guide names the seven loom marks and the keys', async ({ page }) => {
    await plotView(page);
    await page.locator('body').press('?');
    await expect(tid(page, 'plot-guide')).toBeVisible();
    await expect(page.locator('[data-testid="plot-guide-symbol"]')).toHaveCount(8);
    await expect(page.locator('[data-testid="plot-guide-key"]')).toHaveCount(8);
    await capture(page, 'plot-49-guide-dark');
    expect(await axe(page, '[data-testid="plot-guide"]'), 'guide axe').toEqual([]);
    await page.keyboard.press('Escape');
    await expect(tid(page, 'plot-guide')).toHaveCount(0);
  });

  test('narrow widths stack the margin under the grid with a two-column ledger', async ({ page }) => {
    await page.setViewportSize({ width: 900, height: 760 });
    await plotView(page);
    const grid = (await tid(page, 'plot-scroll').boundingBox())!;
    const margin = (await tid(page, 'plot-margin').boundingBox())!;
    expect(margin.y).toBeGreaterThan(grid.y + grid.height - 2);
    await capture(page, 'plot-49-narrow-dark');
    await page.setViewportSize({ width: 728, height: 900 });
    await expect.poll(async () => page.locator('[data-testid="plot-ledger"]').count()).toBe(2);
    const halves = await page.locator('[data-testid="plot-ledger"]').evaluateAll((els) => els.map((e) => Math.round(e.getBoundingClientRect().x)));
    expect(halves[1]).toBeGreaterThan(halves[0] + 100);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await capture(page, 'plot-49-728-dark');
    expect(await axe(page, '[data-testid="plot-view"]'), '728 axe').toEqual([]);
    await tid(page, 'plot-margin').scrollIntoViewIfNeeded();
    await capture(page, 'plot-49-728-ledger-dark');

    await page.setViewportSize({ width: 640, height: 900 });
    await expect(tid(page, 'plot-scroll')).toHaveAttribute('data-overflow', 'true');
    await tid(page, 'plot-scroll').evaluate((el) => el.closest('.body')?.scrollTo({ top: 0 }));
    await capture(page, 'plot-49-640-fade-dark');
    await tid(page, 'plot-scroll').evaluate((el) => el.scrollTo({ left: el.scrollWidth }));
    await expect(tid(page, 'plot-scroll')).not.toHaveAttribute('data-overflow', 'true');
  });
});

test.describe('Issue #49: the Plot grid, light', () => {
  test.use({ colorScheme: 'light', mockConfig: { seed: 'plot', settings: LIGHT } });

  test('resting grid in Light Washi', async ({ page }) => {
    await plotView(page);
    await capture(page, 'plot-49-desktop-light');
    expect(await axe(page, '[data-testid="plot-view"]'), 'light axe').toEqual([]);
  });

  test('the Plan steps 6 and 7 in Light Washi', async ({ page }) => {
    await plotView(page);
    await tid(page, 'plot-plan').click();
    await expect(tid(page, 'plan-view')).toBeVisible();
    await tid(page, 'plan-step').nth(5).click();
    await expect(tid(page, 'plan-planned-group')).toBeVisible();
    await capture(page, 'plot-49-plan-light');
  });
});

test.describe('Issue #49: the Plan, dark', () => {
  test.use({ mockConfig: { seed: 'plot', settings: DARK } });

  test('Plan step 6 shows ink dots, beats and dates; + Add a scene opens the grid stub in that chapter', async ({ page }) => {
    await plotView(page);
    await page.locator('body').press('p');
    await expect(tid(page, 'plan-view')).toBeVisible();
    await tid(page, 'plan-step').nth(5).click();
    await expect(page.locator('[data-testid="plan-scene-beat"]').first()).toBeVisible();
    await expect(page.locator('[data-testid="plan-scene-when"]').first()).toBeVisible();
    await capture(page, 'plot-49-plan-dark');
    expect(await axe(page, '[data-testid="plan-view"]'), 'plan step 6 axe').toEqual([]);
    await tid(page, 'plan-planned-add').click();
    await expect(tid(page, 'plot-view')).toBeVisible();
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'manuscript');
    const input = tid(page, 'plot-cell-input');
    await expect(input).toBeFocused();
    await expect(input.locator('xpath=ancestor::*[@data-testid="plot-cell"][1]')).toHaveAttribute('data-column', 'ph:ph3chapr');
  });
});

test.describe('Issue #49: Indonesian', () => {
  test.use({ mockConfig: { seed: 'plot', sampleLang: 'id', settings: { ...DARK, locale: 'id' } } });

  test('the grid in Indonesian', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.recent(translate(SAMPLE_TITLE, 'id')).click();
    await settled(page);
    await openPlot(page);
    await expect(tid(page, 'plot-synopses')).toHaveText(/Sinopsis/);
    await capture(page, 'plot-49-desktop-id');
  });
});

for (const look of [
  { name: 'dark', viewport: { width: 800, height: 1200 }, scheme: 'dark' as const, settings: DARK },
  { name: 'light', viewport: { width: 825, height: 1318 }, scheme: 'light' as const, settings: LIGHT },
]) {
  test.describe(`Issue #49: Android tablet portrait, ${look.name}`, () => {
    test.use({ viewport: look.viewport, colorScheme: look.scheme, userAgent: TABLET_UA, hasTouch: true, isMobile: true, mockConfig: { seed: 'plot', settings: look.settings } });

    test(`the grid on a tablet with 44 px targets (${look.name})`, async ({ page }) => {
      await openMobileSample(page);
      await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
      await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
      await page.getByTestId('view-tab-plot').tap();
      await expect(tid(page, 'plot-grid')).toBeVisible();
      await expect(page.getByTestId('mobile-spine')).toBeVisible();
      await expect(page.locator('[data-testid="titlebar"] .win, [data-testid="window-controls"]')).toHaveCount(0);
      const spine = (await page.getByTestId('mobile-spine').boundingBox())!;
      expect(Math.round(spine.height)).toBe(64);
      const head = await touchAudit(page, '[data-testid="plot-view"] header', 'button, [role="radio"], [role="combobox"]');
      expect(head.tooSmall, 'tablet header controls >= 44px').toEqual([]);
      expect(head.overlaps, 'tablet header controls do not overlap').toEqual([]);
      const margin = await touchAudit(page, '[data-testid="plot-margin"]', 'button');
      expect(margin.tooSmall, 'tablet margin controls >= 44px').toEqual([]);
      expect(margin.overlaps, 'tablet margin controls do not overlap').toEqual([]);
      await capture(page, `plot-49-tablet-${look.name}`);
      expect(await axe(page, '[data-testid="plot-view"]'), `tablet ${look.name} axe`).toEqual([]);

      const browse = tid(page, 'plot-ruler-browse');
      expect(Math.round((await browse.boundingBox())!.height)).toBeGreaterThanOrEqual(44);
      await browse.tap();
      await expect(tid(page, 'plot-ruler-pop')).toBeVisible();
      for (const h of await page.locator('[data-testid="plot-ruler-pop"] button').evaluateAll((els) => els.map((e) => e.getBoundingClientRect().height))) expect(h).toBeGreaterThanOrEqual(43.5);
      await capture(page, `plot-49-tablet-browse-${look.name}`);
      await browse.tap();
      await expect(tid(page, 'plot-ruler-pop')).toHaveCount(0);

      const last = page.locator('[data-testid="plot-beat"]').last();
      await last.scrollIntoViewIfNeeded();
      await tid(page, 'plot-view').locator('.body').evaluate((el) => el.scrollTo({ top: el.scrollHeight }));
      const lastBox = (await last.boundingBox())!;
      const spineTop = (await page.getByTestId('mobile-spine').boundingBox())!.y;
      expect(lastBox.y + lastBox.height, 'the last ledger row clears the spine').toBeLessThanOrEqual(spineTop);
      const align = await page.evaluate(() => {
        const head = document.querySelector('[data-testid="plot-margin"] .lkey .cols span')!.getBoundingClientRect();
        const fig = document.querySelector('[data-testid="plot-beat-row"] .figs span')!.getBoundingClientRect();
        return Math.abs(head.right - fig.right);
      });
      expect(align, 'EXP header sits over its figures').toBeLessThanOrEqual(1);
      await capture(page, `plot-49-tablet-ledger-${look.name}`);
    });
  });
}

test.describe('Issue #49: interactions', () => {
  test.use({ mockConfig: { seed: 'plot', settings: DARK } });

  test('a plotline ink is chosen from the seven dyes and kept in kalem.yaml; Ctrl+Z puts it back', async ({ page }) => {
    await plotView(page);
    const row = page.locator('[data-testid="plot-row"][data-plotline="kai-letters"]');
    await row.getByTestId('plot-row-dye').click();
    const menu = tid(page, 'plot-dye-menu');
    await expect(menu.getByRole('menuitemradio')).toHaveCount(7);
    await menu.getByTestId('plot-dye-koke').click();
    await expect(row.getByTestId('plot-row-header')).toHaveAttribute('data-dye', 'koke');
    await expect.poll(() => kalemYaml(page)).toMatch(/- \{ id: kai-letters, name: "Kai's letters", color: koke \}/);
    await page.locator('body').press('Control+z');
    await expect.poll(() => kalemYaml(page)).not.toMatch(/color: koke/);
    await expect(row.getByTestId('plot-row-header')).toHaveAttribute('data-dye', 'fuji');
  });

  test('a click on a plotline name renames it', async ({ page }) => {
    await plotView(page);
    const row = page.locator('[data-testid="plot-row"][data-plotline="harbour"]');
    await row.getByTestId('plot-row-title').click();
    const input = tid(page, 'plot-row-rename');
    await input.fill('The tide');
    await input.press('Enter');
    await expect(row.getByTestId('plot-row-title')).toHaveText('The tide');
    await expect.poll(() => kalemYaml(page)).toContain('{ id: harbour, name: The tide }');
  });

  test('a + knot opens the stub creator; Enter adds the stub and Ctrl+Z takes it back', async ({ page }) => {
    await plotView(page);
    const empty = page.locator('[data-testid="plot-cell"][data-plotline="kai-letters"][data-empty="true"]').first();
    await empty.click();
    const input = tid(page, 'plot-cell-input');
    await expect(input).toBeFocused();
    await input.fill('Salt on the letters');
    await input.press('Enter');
    await expect(card(page, 'Salt on the letters')).toHaveAttribute('data-stub', 'true');
    await page.locator('body').click({ position: { x: 5, y: 300 } });
    await page.keyboard.press('Control+z');
    await expect(card(page, 'Salt on the letters')).toHaveCount(0);
    await expect(tid(page, 'plot-announce')).toContainText('Undone');
  });

  test('click-to-arm places a beat with Undo; drag and drop places another', async ({ page }) => {
    await plotView(page);
    await ledgerRow(page, 'theme-stated').click();
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-armed', 'theme-stated');
    await card(page, TOKO, 'main').click();
    await expect(page.locator('[data-testid="plot-beat"][data-beat="theme-stated"]')).toHaveAttribute('data-placed', 'true');
    await expect.poll(() => diskText(page, `${TOKO}.md`)).toMatch(/beat: theme-stated/);
    await expect(tid(page, 'plot-announce')).toContainText('Theme Stated');
    await page.keyboard.press('Control+z');
    await expect.poll(() => diskText(page, `${TOKO}.md`)).not.toMatch(/beat: theme-stated/);

    await ledgerRow(page, 'b-story').dragTo(card(page, 'Kai Returns'));
    await expect.poll(() => diskText(page, 'Kai Returns.md')).toMatch(/beat: b-story/);
    await expect(page.locator('[data-testid="plot-beat"][data-beat="b-story"]')).toHaveAttribute('data-placed', 'true');
    await expect(page.locator('[data-testid="plot-beat"][data-beat="break-into-three"]')).toHaveAttribute('data-placed', 'false');
  });

  test('keyboard: arrows move, Enter inspects then writes, Esc peels the layers', async ({ page }) => {
    await plotView(page);
    const first = card(page, 'Platform at Dusk');
    await first.focus();
    await page.keyboard.press('ArrowDown');
    await expect(card(page, TOKO, 'main')).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(tid(page, 'plot-inspector-title')).toHaveText(TOKO);
    await card(page, TOKO, 'main').focus();
    await page.keyboard.press('Escape');
    await expect(tid(page, 'plot-margin')).toHaveAttribute('data-mode', 'ledger');
    await ledgerRow(page, 'debate').click();
    await card(page, TOKO, 'main').focus();
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-armed', 'debate');
    await page.keyboard.press('Escape');
    await expect(tid(page, 'plot-view')).not.toHaveAttribute('data-armed', /.+/);
    await card(page, TOKO, 'main').focus();
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await expect(ui(page).app).toHaveAttribute('data-view', 'write');
    await expect(ui(page).sceneTitle).toHaveText(TOKO);
  });
});
