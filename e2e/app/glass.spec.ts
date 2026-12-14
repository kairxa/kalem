import type { CDPSession, Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axeOnGlass, contrastScan, solidGround } from '../helpers/axe';
import { engineOf, frostedProblems, pageOpaqueProblems, solidProblems } from '../helpers/glass';
import { mock } from '../helpers/ipc';
import { t } from '../helpers/i18n';
import {
  alpha,
  builtinTheme,
  chooseTheme,
  glassNote,
  htmlTheme,
  noRunningTransitions,
  openAppearance,
  themeCard,
} from '../helpers/themes';
import { openCompile, openNames, openRowMenu, openSample, openScene, selectByDrag, showView, ui } from '../helpers/ui';

const html = (page: Page) => page.locator('html');
const GLASS_BG = () => builtinTheme('glass').tokens.bg;

async function emulateTransparency(page: Page, cdp: CDPSession, value: 'reduce' | 'no-preference'): Promise<void> {
  const send = (v: string) => cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-transparency', value: v }] });
  for (let attempt = 0; attempt < 5; attempt++) {
    if (attempt > 0) await send(value === 'reduce' ? 'no-preference' : 'reduce');
    await page.evaluate((want) => {
      const w = window as unknown as { __kalemSeen?: boolean; __kalemMql?: MediaQueryList };
      w.__kalemSeen = false;
      w.__kalemMql = matchMedia('(prefers-reduced-transparency: reduce)');
      w.__kalemMql.addEventListener('change', (e) => {
        if (e.matches === want) w.__kalemSeen = true;
      });
    }, value === 'reduce');
    await send(value);
    const seen = await page.waitForFunction(() => (window as unknown as { __kalemSeen?: boolean }).__kalemSeen === true, undefined, { timeout: 1000 }).then(() => true, () => false);
    if (seen) return;
  }
  throw new Error(`no media change event for prefers-reduced-transparency: ${value} in 5 tries`);
}

async function glassOn(page: Page) {
  await openSample(page);
  await openAppearance(page);
  await chooseTheme(page, 'glass');
}

const CHROME_REGIONS = ['[data-testid=titlebar]', '[data-chrome=spine]', '[data-testid=contents]', '[data-testid=settings-sheet]'];

const closeSettings = async (page: Page) => {
  await page.keyboard.press('Escape');
  await expect(ui(page).settingsSheet).toBeHidden();
};

test.describe('glass on a Mica window', () => {
  test.use({ mockConfig: { seed: 'mockup', vibrancy: 'mica', settings: { hintsSeen: ['bubble'] } } });

  test('choosing Glass asks for Mica once (dark), turns html and body transparent and marks the engine', async ({ page }) => {
    await glassOn(page);
    await expect(html(page)).toHaveAttribute('data-glass', 'on');
    await expect(html(page)).toHaveAttribute('data-engine', 'chromium');
    const asked = (await mock.vibrancyCalls(page)).filter((c) => c.effect !== 'none');
    expect(asked.map(({ effect, dark }) => ({ effect, dark }))).toEqual([{ effect: 'mica', dark: true }]);
    expect(asked[0].result).toEqual({ applied: 'mica', reason: null });
    const h = await htmlTheme(page);
    expect(alpha(h.htmlBg), 'html background').toBe(0);
    expect(alpha(h.bodyBg), 'body background').toBe(0);
    await expect(glassNote(page)).toHaveCount(0);
  });

  const VIEWS: { name: string; open: (page: Page) => Promise<unknown> }[] = [
    { name: 'Write', open: (page) => showView(page, 'write') },
    { name: 'corkboard', open: (page) => showView(page, 'corkboard') },
    { name: 'outliner', open: (page) => showView(page, 'outliner') },
    { name: 'History', open: (page) => showView(page, 'history') },
    { name: 'Names', open: (page) => openNames(page) },
  ];
  for (const view of VIEWS) {
    test(`the page stays solid in ${view.name}: main[data-page] is opaque and the theme's own ground`, async ({ page }) => {
      await glassOn(page);
      await closeSettings(page);
      await view.open(page);
      await expect(html(page)).toHaveAttribute('data-glass', 'on');
      expect(await pageOpaqueProblems(page, GLASS_BG())).toEqual([]);
    });
  }

  test('the title bar, the spine and the Contents sheet are frosted', async ({ page }) => {
    await glassOn(page);
    await closeSettings(page);
    const engine = (await engineOf(page)) as 'chromium';
    expect(engine).toBe('chromium');
    await expect(ui(page).contents).toBeVisible();
    for (const kind of ['bar', 'spine', 'contents']) {
      expect(await frostedProblems(kind, page.locator(`[data-chrome="${kind}"]:visible`), engine)).toEqual([]);
    }
  });

  test('an open row menu is frosted', async ({ page }) => {
    await glassOn(page);
    await closeSettings(page);
    await openRowMenu(page, 'Platform at Dusk');
    expect(await frostedProblems('menu', page.locator('[data-chrome="menu"]:visible'), 'chromium')).toEqual([]);
  });

  test('the format bubble is frosted', async ({ page }) => {
    await glassOn(page);
    await closeSettings(page);
    await openScene(page, 'Lanterns on the Water');
    await selectByDrag(page, 'Paper lanterns', 0);
    await expect(ui(page).format.bubble).toBeVisible();
    expect(await frostedProblems('popover', ui(page).format.bubble, 'chromium')).toEqual([]);
  });

  test('the Settings sheet and the Compile sheet are frosted', async ({ page }) => {
    await glassOn(page);
    expect(await frostedProblems('settings sheet', ui(page).settingsSheet, 'chromium')).toEqual([]);
    await closeSettings(page);
    await openCompile(page);
    expect(await frostedProblems('compile sheet', ui(page).compile.sheet, 'chromium')).toEqual([]);
    const foot = await ui(page).compile.sheet.locator('footer').evaluate((el) => {
      const cs = getComputedStyle(el);
      return { bg: cs.backgroundColor, blur: cs.backdropFilter };
    });
    expect(foot.bg, 'the footer paints no ground of its own').toBe('rgba(0, 0, 0, 0)');
    expect(foot.blur, 'what scrolls under the footer is blurred').toContain('blur(');
  });

  test('a toast is frosted', async ({ page }) => {
    await glassOn(page);
    await closeSettings(page);
    await openCompile(page);
    await ui(page).compile.run.click();
    await expect(ui(page).toasts.first()).toBeVisible();
    expect(await frostedProblems('toast', ui(page).toasts.first(), 'chromium')).toEqual([]);
  });

  test('axe is clean on the title bar, the spine, Contents and Settings, every text node measured over black and white grounds', async ({ page }) => {
    test.slow();
    await glassOn(page);
    await expect(html(page)).toHaveAttribute('data-glass', 'on');
    await expect(page.locator('#mock-desktop')).toBeVisible();
    await expect.poll(() => noRunningTransitions(page)).toBe(true);
    expect(await axeOnGlass(page, '[data-testid=settings-sheet]'), '[data-testid=settings-sheet]').toEqual([]);
    await closeSettings(page);
    await expect.poll(() => noRunningTransitions(page)).toBe(true);
    for (const sel of CHROME_REGIONS.filter((s) => s !== '[data-testid=settings-sheet]')) {
      expect(await axeOnGlass(page, sel), sel).toEqual([]);
    }
  });

  test('control: over the gradient wallpaper axe measures nothing on the chrome; over a solid ground dim text fails', async ({ page }) => {
    await glassOn(page);
    await expect(html(page)).toHaveAttribute('data-glass', 'on');
    await closeSettings(page);
    await expect.poll(() => noRunningTransitions(page)).toBe(true);
    const blind = await contrastScan(page, '[data-testid=contents]');
    expect(blind.passes + blind.violations.length, 'measured over the gradient').toBe(0);
    expect(blind.incomplete.length).toBeGreaterThan(0);
    await page.addStyleTag({ content: `[data-testid=titlebar] *,[data-testid=contents] *{color:#333!important}` });
    const undo = await solidGround(page, '#000000');
    const caught = await contrastScan(page, '[data-testid=contents]');
    await undo();
    expect(caught.violations.length, 'dim text on dark glass').toBeGreaterThan(0);
    expect((await axeOnGlass(page, '[data-testid=titlebar]')).some((p) => p.includes('color-contrast'))).toBe(true);
  });

  test('the wallpaper is only there while Glass is live', async ({ page }) => {
    await openSample(page);
    await expect(page.locator('#mock-desktop')).toBeHidden();
    await openAppearance(page);
    await chooseTheme(page, 'glass');
    await expect(page.locator('#mock-desktop')).toBeVisible();
    await themeCard(page, 'utsuwa-dark').click();
    await expect(page.locator('#mock-desktop')).toBeHidden();
  });

  test('leaving Glass asks for no material once more, drops data-glass and makes the body solid again', async ({ page }) => {
    await glassOn(page);
    await expect(html(page)).toHaveAttribute('data-glass', 'on');
    const before = (await mock.vibrancyCalls(page)).length;
    await themeCard(page, 'utsuwa-dark').click();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-dark');
    await expect(html(page)).not.toHaveAttribute('data-glass', /.*/);
    const calls = await mock.vibrancyCalls(page);
    expect(calls).toHaveLength(before + 1);
    expect(calls.at(-1)).toMatchObject({ effect: 'none', result: { applied: 'none', reason: null } });
    const h = await htmlTheme(page);
    expect(alpha(h.bodyBg)).toBe(1);
    await expect.poll(() => solidProblems('bar', page.locator('[data-chrome="bar"]'))).toEqual([]);
  });

  test('prefers-reduced-transparency makes Glass solid live, with a note and no extra call; clearing brings it back', async ({ page }) => {
    await glassOn(page);
    await expect(html(page)).toHaveAttribute('data-glass', 'on');
    const calls = (await mock.vibrancyCalls(page)).length;
    const cdp: CDPSession = await page.context().newCDPSession(page);
    await emulateTransparency(page, cdp, 'reduce');
    expect(await page.evaluate(() => matchMedia('(prefers-reduced-transparency: reduce)').matches), 'the browser takes the emulated feature').toBe(true);
    await expect(html(page)).toHaveAttribute('data-glass', 'off');
    await expect(glassNote(page)).toHaveAttribute('data-reason', 'reduced');
    await expect(glassNote(page)).toHaveText(t('en', 'glass.reduced'));
    await expect.poll(() => solidProblems('bar', page.locator('[data-chrome="bar"]'))).toEqual([]);
    expect((await mock.vibrancyCalls(page)).length, 'no extra window call').toBe(calls);
    await emulateTransparency(page, cdp, 'no-preference');
    await expect(html(page)).toHaveAttribute('data-glass', 'on');
    await expect(glassNote(page)).toHaveCount(0);
    await cdp.detach();
  });

  test('control: a page that is transparent is reported by the opaque-page check', async ({ page }) => {
    await glassOn(page);
    await closeSettings(page);
    expect(await pageOpaqueProblems(page, GLASS_BG())).toEqual([]);
    await page.addStyleTag({ content: 'main[data-page]{background:transparent!important}' });
    expect((await pageOpaqueProblems(page, GLASS_BG())).join('\n')).toContain('see-through');
  });

  test('control: a chrome surface without the blur is reported by the frost check', async ({ page }) => {
    await glassOn(page);
    await closeSettings(page);
    expect(await frostedProblems('bar', page.locator('[data-chrome="bar"]'), 'chromium')).toEqual([]);
    await page.addStyleTag({ content: '[data-chrome="bar"]{backdrop-filter:none!important;-webkit-backdrop-filter:none!important}' });
    expect((await frostedProblems('bar', page.locator('[data-chrome="bar"]'), 'chromium')).join('\n')).toContain('no blur(');
  });
});

test.describe('glass in a WebKit webview', () => {
  test.use({
    mockConfig: { seed: 'mockup', vibrancy: 'mica' },
    userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15',
  });

  test('the engine is webkit and the frost is the plain blur: no refraction url()', async ({ page }) => {
    await glassOn(page);
    await closeSettings(page);
    await expect(html(page)).toHaveAttribute('data-engine', 'webkit');
    await expect(html(page)).toHaveAttribute('data-glass', 'on');
    for (const kind of ['bar', 'spine', 'contents']) {
      expect(await frostedProblems(kind, page.locator(`[data-chrome="${kind}"]:visible`), 'webkit')).toEqual([]);
    }
  });
});

test.describe('glass falls back to solid', () => {
  test.use({ mockConfig: { seed: 'mockup', vibrancy: 'mica' } });

  const CASES = [
    { mode: 'none', reason: 'unsupported' },
    { mode: 'fail', reason: 'failed' },
    { mode: 'transparency_off', reason: 'transparency_off' },
  ] as const;
  for (const c of CASES) {
    test(`window material "${c.mode}": data-glass off, every chrome surface solid, the note says "${c.reason}"`, async ({ page }) => {
      await openSample(page);
      await openAppearance(page);
      await mock.vibrancy(page, c.mode);
      await chooseTheme(page, 'utsuwa-dark');
      await chooseTheme(page, 'glass');
      await expect(html(page)).toHaveAttribute('data-glass', 'off');
      await expect(glassNote(page)).toHaveAttribute('data-reason', c.reason);
      await expect(glassNote(page)).toHaveText(t('en', `glass.${c.reason}`));
      for (const kind of ['bar', 'spine', 'contents']) {
        await expect.poll(() => solidProblems(kind, page.locator(`[data-chrome="${kind}"]:visible`)), kind).toEqual([]);
      }
      await expect.poll(() => solidProblems('settings sheet', ui(page).settingsSheet)).toEqual([]);
      expect(alpha((await htmlTheme(page)).bodyBg)).toBe(1);
      await expect(page.locator('#mock-desktop')).toBeHidden();
    });
  }
});
