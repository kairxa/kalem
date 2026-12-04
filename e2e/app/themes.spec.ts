import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe, axeOnGlass } from '../helpers/axe';
import { addSlot, chooseCandidate } from '../helpers/family';
import { openPlan, toStep } from '../helpers/plan';
import { expectSameColour, parseColour } from '../helpers/colour';
import { t } from '../helpers/i18n';
import { ipcCalls, mock } from '../helpers/ipc';
import { optionsOf, pickOption, selectedValue } from '../helpers/select';
import {
  BUILTIN_IDS,
  builtinTheme,
  caretOnLanternsMention,
  chooseTheme,
  collectRequests,
  computedColor,
  firstFrameRecorder,
  followBox,
  glassNote,
  htmlTheme,
  isSubsequence,
  noRunningTransitions,
  normalisedColour,
  openAppearance,
  pageLine,
  readFirstFrame,
  ringOf,
  removeTheme,
  requestsOutsideApp,
  setFollow,
  swatchColours,
  themeCard,
  themeCards,
  themeGrid,
  themeSection,
  themeCell,
  themeTid,
  type BuiltinId,
} from '../helpers/themes';
import { openBoard, openSample, openScene, settled, showView, ui } from '../helpers/ui';

const FIXTURES = join(dirname(fileURLToPath(import.meta.url)), '../fixtures/themes');
const fixture = (name: string) => readFileSync(join(FIXTURES, name), 'utf8');
const duskWindows = () => '﻿' + fixture('dusk.json').replace(/\n/g, '\r\n');

const html = (page: Page) => page.locator('html');
const themeOf = (page: Page) => page.evaluate(() => document.documentElement.getAttribute('data-theme-id'));
const storeTheme = async (page: Page) => (await mock.store(page)).theme;

test.describe('picker (#7)', () => {
  test('follow the system is on by default: no grid, a light and a dark picker showing the Utsuwa pair', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await expect(followBox(page)).toBeChecked();
    await expect(themeGrid(page)).toBeHidden();
    await expect(page.getByTestId(themeTid.forLight)).toBeVisible();
    await expect(page.getByTestId(themeTid.forDark)).toBeVisible();
    await expect(page.getByTestId(themeTid.forLight)).toHaveAttribute('data-value', 'utsuwa-light');
    await expect(page.getByTestId(themeTid.forDark)).toHaveAttribute('data-value', 'utsuwa-dark');
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-dark');
  });

  test('unticking Follow shows the five built-ins in order, each swatch painted in its own theme', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await setFollow(page, false);
    await expect(themeGrid(page)).toBeVisible();
    expect(await themeCards(page).evaluateAll((els) => els.map((e) => e.getAttribute('data-theme-id')))).toEqual([...BUILTIN_IDS]);
    await expect(themeCards(page)).toHaveCount(BUILTIN_IDS.length);
    for (const id of BUILTIN_IDS) {
      const theme = builtinTheme(id);
      const card = themeCard(page, id);
      await expect(card, id).toHaveAttribute('data-source', 'builtin');
      await expect(card, id).toHaveAttribute('data-base', theme.base);
      await expect(card, id).toHaveAttribute('data-state', 'ok');
      const sw = await swatchColours(page, card);
      expect(sw.ground, `${id}: the swatch ground is the theme's bg`).toBe(await computedColor(page, theme.tokens.bg));
      const lines = [theme.tokens.ink, theme.tokens['ink-2'], theme.tokens['ink-3']];
      const wanted = await Promise.all(lines.map((c) => computedColor(page, c)));
      expect(isSubsequence(sw.colours, wanted), `${id}: the swatch draws ink, ink-2, ink-3 in that order (${sw.colours.join(' | ')})`).toBe(true);
    }
  });

  test('the swatches do not depend on the page theme: the same colours under Utsuwa Light', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await setFollow(page, false);
    const dark = await swatchColours(page, themeCard(page, 'paper'));
    await themeCard(page, 'utsuwa-light').click();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-light');
    expect(await swatchColours(page, themeCard(page, 'paper'))).toEqual(dark);
  });

  test('a click on Paper repaints the open scene within one frame: no reload, no fade, saved', { tag: '@motion' }, async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openAppearance(page);
    await setFollow(page, false);
    const paper = builtinTheme('paper');
    const want = {
      bg: await computedColor(page, paper.tokens.bg),
      rail: await computedColor(page, paper.tokens['bg-rail']),
      ink: await computedColor(page, paper.tokens.ink),
    };
    const darkBg = await computedColor(page, builtinTheme('utsuwa-dark').tokens.bg);
    expect(want.bg).not.toBe(darkBg);
    await page.evaluate(() => ((window as unknown as { __marker: number }).__marker = 1));
    const url = page.url();
    const got = await page.evaluate(async () => {
      (document.querySelector('[data-testid="theme-card"][data-theme-id="paper"]') as HTMLElement).click();
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      const css = (sel: string, prop: 'backgroundColor' | 'color') => getComputedStyle(document.querySelector(sel)!)[prop];
      const h = document.documentElement;
      return {
        id: h.getAttribute('data-theme-id'),
        base: h.getAttribute('data-theme'),
        body: css('body', 'backgroundColor'),
        titlebar: css('[data-testid="titlebar"]', 'backgroundColor'),
        text: css('[data-testid="editor-host"] .cm-content', 'color'),
        running: document.getAnimations().filter((a) => a.playState === 'running' && a instanceof CSSTransition).length,
        marker: (window as unknown as { __marker?: number }).__marker,
      };
    });
    expect(got).toEqual({ id: 'paper', base: 'light', body: want.bg, titlebar: want.rail, text: want.ink, running: 0, marker: 1 });
    expect(page.url()).toBe(url);
    expect(await noRunningTransitions(page)).toBe(true);
    await expect(themeCard(page, 'paper')).toHaveAttribute('aria-checked', 'true');
    await expect.poll(() => storeTheme(page)).toBe('paper');
  });

  test('on the corkboard the cards take Paper\'s raised ground in the same frame', { tag: '@motion' }, async ({ page }) => {
    await openBoard(page, 'corkboard', 'Chapter 1: The Last Ferry');
    await expect(ui(page).cards.first()).toBeVisible();
    await openAppearance(page);
    await setFollow(page, false);
    const paper = builtinTheme('paper');
    const raise = await computedColor(page, paper.tokens['bg-raise']);
    const before = await page.evaluate(() => getComputedStyle(document.querySelector('[data-testid="card"]')!).backgroundColor);
    expect(before).not.toBe(raise);
    const got = await page.evaluate(async () => {
      (document.querySelector('[data-testid="theme-card"][data-theme-id="paper"]') as HTMLElement).click();
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      return getComputedStyle(document.querySelector('[data-testid="card"]')!).backgroundColor;
    });
    expect(got).toBe(raise);
  });

  test('the choice survives a reload', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await chooseTheme(page, 'paper');
    await expect.poll(() => storeTheme(page)).toBe('paper');
    await page.reload();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'paper');
    await openSample(page);
    await openAppearance(page);
    await expect(themeCard(page, 'paper')).toHaveAttribute('aria-checked', 'true');
    expect((await htmlTheme(page)).bodyBg).toBe(await computedColor(page, builtinTheme('paper').tokens.bg));
  });

  test('keyboard: arrows move and apply, Home and End jump, Tab leaves the grid, the focus ring is drawn', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await setFollow(page, false);
    const checked = page.locator('[data-testid="theme-card"][aria-checked="true"]');
    await expect(checked).toHaveCount(1);
    await expect(checked).toHaveAttribute('data-theme-id', 'utsuwa-dark');
    await checked.focus();
    await expect(checked).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await expect(themeCard(page, 'utsuwa-light')).toBeFocused();
    await expect(themeCard(page, 'utsuwa-light')).toHaveAttribute('aria-checked', 'true');
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-light');
    await page.keyboard.press('ArrowLeft');
    await expect(themeCard(page, 'utsuwa-dark')).toHaveAttribute('aria-checked', 'true');
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-dark');
    await page.keyboard.press('End');
    await expect(themeCard(page, 'glass')).toBeFocused();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'glass');
    await page.keyboard.press('Home');
    await expect(themeCard(page, 'utsuwa-dark')).toBeFocused();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-dark');
    expect(await themeCards(page).evaluateAll((els) => els.map((e) => [e.getAttribute('data-theme-id'), e.getAttribute('tabindex')]))).toEqual(
      BUILTIN_IDS.map((id) => [id, id === 'utsuwa-dark' ? '0' : '-1']),
    );
    expect(await themeCard(page, 'utsuwa-dark').evaluate((el) => getComputedStyle(el).outlineStyle), ':focus-visible outline').not.toBe('none');
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => document.activeElement?.getAttribute('data-testid'))).not.toBe('theme-card');
    await page.keyboard.press('Shift+Tab');
    await expect(themeCard(page, 'utsuwa-dark')).toBeFocused();
  });

  test('follow the system: writes "auto", picks a theme per system mode and switches live when the system flips', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await setFollow(page, false);
    await themeCard(page, 'paper').click();
    await expect.poll(() => storeTheme(page)).toBe('paper');
    await setFollow(page, true);
    await expect.poll(() => storeTheme(page)).toBe('auto');
    const forDark = page.getByTestId(themeTid.forDark);
    const forLight = page.getByTestId(themeTid.forLight);
    expect((await optionsOf(page, forDark)).map((o) => o.value)).toEqual([...BUILTIN_IDS]);
    expect((await optionsOf(page, forLight)).map((o) => o.value)).toEqual([...BUILTIN_IDS]);
    await page.evaluate(() => ((window as unknown as { __marker: number }).__marker = 1));
    await pickOption(page, forDark, 'high-contrast');
    await expect.poll(() => selectedValue(page, forDark)).toBe('high-contrast');
    await page.emulateMedia({ colorScheme: 'dark' });
    await expect(html(page)).toHaveAttribute('data-theme-id', 'high-contrast');
    await page.emulateMedia({ colorScheme: 'light' });
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-light');
    await expect(html(page)).toHaveAttribute('data-theme', 'light');
    await expect(forDark).toHaveAttribute('data-value', 'high-contrast');
    expect(await page.evaluate(() => (window as unknown as { __marker?: number }).__marker)).toBe(1);
  });

  test('a system flip while Settings is open updates the page, not the choice', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await expect(followBox(page)).toBeChecked();
    await page.emulateMedia({ colorScheme: 'light' });
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-light');
    await expect(followBox(page)).toBeChecked();
    expect(await storeTheme(page)).not.toBe('utsuwa-light');
    await page.emulateMedia({ colorScheme: 'dark' });
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-dark');
  });

  test('Glass with no window material (mock: none) shows the quiet note and a solid page', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await chooseTheme(page, 'glass');
    await expect(glassNote(page)).toBeVisible();
    await expect(glassNote(page)).toHaveAttribute('data-reason', 'unsupported');
    await expect(glassNote(page)).toHaveText(t('en', 'glass.unsupported'));
    await expect(html(page)).toHaveAttribute('data-glass', 'off');
    await themeCard(page, 'utsuwa-dark').click();
    await expect(glassNote(page)).toBeHidden();
    await expect(html(page)).not.toHaveAttribute('data-glass', /.*/);
  });
});

test.describe('picker with the margin notes on screen', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });

  test('a theme switch with an open Codex card and the synopsis note repaints at once, with no fade', { tag: '@motion' }, async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await caretOnLanternsMention(page);
    await openAppearance(page);
    await setFollow(page, false);
    const got = await page.evaluate(async () => {
      (document.querySelector('[data-testid="theme-card"][data-theme-id="high-contrast"]') as HTMLElement).click();
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      return {
        id: document.documentElement.getAttribute('data-theme-id'),
        running: document.getAnimations().filter((a) => a.playState === 'running' && a instanceof CSSTransition).length,
        body: getComputedStyle(document.body).backgroundColor,
      };
    });
    expect(got.id).toBe('high-contrast');
    expect(got.running).toBe(0);
    expect(got.body).toBe(await computedColor(page, builtinTheme('high-contrast').tokens.bg));
    await page.keyboard.press('Escape');
    await expect(ui(page).codexCard).toBeVisible();
  });
});

test.describe('picker in Indonesian (#7, #17)', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });

  test('Appearance speaks Indonesian: the checkbox, the pickers, the card names, the note, the folder line', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await expect(followBox(page).locator('xpath=ancestor::label[1]')).toHaveText(t('id', 'settings.themeFollow'));
    await expect(themeSection(page)).toContainText(t('id', 'settings.themeForLight'));
    await expect(themeSection(page)).toContainText(t('id', 'settings.themeForDark'));
    await expect(themeSection(page)).toContainText(t('id', 'settings.themeAdd'));
    await expect(page.getByTestId(themeTid.folder)).toHaveText(t('id', 'settings.themeFolder', { dir: '/mock/config/themes' }));
    await setFollow(page, false);
    for (const id of BUILTIN_IDS) await expect(themeCard(page, id), id).toContainText(builtinTheme(id).name.id);
    await themeCard(page, 'glass').click();
    await expect(glassNote(page)).toHaveText(t('id', 'glass.unsupported'));
  });
});

test.describe('no flash (#8)', () => {
  test('after choosing Paper a reload paints Paper on the first frame, not Utsuwa Dark', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await chooseTheme(page, 'paper');
    await expect.poll(() => storeTheme(page)).toBe('paper');
    const paperBg = await computedColor(page, builtinTheme('paper').tokens.bg);
    const darkBg = await computedColor(page, builtinTheme('utsuwa-dark').tokens.bg);
    await firstFrameRecorder(page);
    await page.reload();
    const first = await readFirstFrame(page);
    expect(first).toEqual({ id: 'paper', base: 'light', bg: paperBg });
    expect(first.bg).not.toBe(darkBg);
  });

  test('follow + High contrast for a dark system: the first frame is High contrast', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await setFollow(page, true);
    await pickOption(page, page.getByTestId(themeTid.forDark), 'high-contrast');
    await expect(html(page)).toHaveAttribute('data-theme-id', 'high-contrast');
    await expect.poll(async () => (await mock.store(page)).themeDark).toBe('high-contrast');
    const hcBg = await computedColor(page, builtinTheme('high-contrast').tokens.bg);
    await firstFrameRecorder(page);
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.reload();
    const first = await readFirstFrame(page);
    expect(first).toEqual({ id: 'high-contrast', base: 'dark', bg: hcBg });
  });

  const flashProblems = (first: { id: string | null; bg: string }, want: { id: string; bg: string }) => {
    const out: string[] = [];
    if (first.id !== want.id) out.push(`first frame theme ${first.id}, wanted ${want.id}`);
    if (first.bg !== want.bg) out.push(`first frame background ${first.bg}, wanted ${want.bg}`);
    return out;
  };

  test('control: with the boot script routed empty the first frame is Utsuwa Dark, and the check reports it', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await chooseTheme(page, 'paper');
    await expect.poll(() => storeTheme(page)).toBe('paper');
    const paperBg = await computedColor(page, builtinTheme('paper').tokens.bg);
    await page.route('**/theme-boot.js', (route) => route.fulfill({ status: 200, contentType: 'text/javascript', body: '' }));
    await page.route(/\/(src\/main\.ts|assets\/index-[\w-]+\.js)(\?.*)?$/, async (route) => {
      await page.waitForFunction(() => (window as unknown as { __firstFrame?: unknown }).__firstFrame, null, { timeout: 5_000 }).catch(() => {});
      await route.continue();
    });
    await firstFrameRecorder(page);
    await page.reload();
    const first = await readFirstFrame(page);
    expect(first.id, 'no boot script, no theme before the app starts').toBeNull();
    expect(first.bg).not.toBe(paperBg);
    expect(flashProblems(first, { id: 'paper', bg: paperBg })).not.toEqual([]);
  });

  test('a corrupt cache does not stop the app: it boots, with no page error', async ({ page }) => {
    await openSample(page);
    await page.evaluate(() => localStorage.setItem('kalem.theme.v1', '{oops'));
    await page.reload();
    await expect(ui(page).welcome).toBeVisible();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-dark');
  });

  test('a hostile cache value is never set on the page', async ({ page }) => {
    await openSample(page);
    const evil = { v: 1, follow: false, fixed: { id: 'paper', base: 'light', bg: 'url(https://example.invalid/a.png)', tokens: [['bg', 'url(https://example.invalid/a.png)'], ['ink', 'expression(alert(1))']], glass: null }, light: null, dark: null };
    await page.evaluate((v) => localStorage.setItem('kalem.theme.v1', JSON.stringify(v)), evil);
    const requests = collectRequests(page);
    await firstFrameRecorder(page);
    await page.reload();
    await expect(ui(page).welcome).toBeVisible();
    const first = await readFirstFrame(page);
    expect(first.bg).not.toMatch(/url|expression/);
    const style = (await htmlTheme(page)).styleText;
    expect(style).not.toMatch(/url\(|expression/);
    expect(requests.outside()).toEqual([]);
  });
});

test.describe('community themes (#9)', () => {
  const FILES = () => [
    { file: 'moss.json', text: fixture('moss.json') },
    { file: 'dusk.json', text: duskWindows() },
    { file: 'broken.json', text: fixture('broken.json') },
    { file: 'big.json', error: 'too_large' as const, bytes: 70_000 },
    { file: 'clash.json', text: fixture('clash.json') },
    { file: 'twin.json', text: fixture('twin.json') },
  ];

  test.use({ mockConfig: { themeFiles: FILES() } });

  let requests: ReturnType<typeof collectRequests>;
  test.beforeEach(async ({ page }) => {
    requests = collectRequests(page);
    await openSample(page);
    await openAppearance(page);
    await setFollow(page, false);
  });
  test.afterEach(async ({ page }) => {
    expect(requestsOutsideApp(requests.urls, new URL(page.url()).origin), 'requests outside the app').toEqual([]);
  });

  test('lists them: moss and dusk usable (dusk with notes), the broken, huge, clashing and twin files marked unusable', async ({ page }) => {
    const state = async (id: string) => themeCard(page, id).getAttribute('data-state');
    await expect(themeCard(page, 'moss')).toHaveAttribute('data-source', 'community');
    expect(await state('moss')).toBe('ok');
    expect(await state('dusk')).toBe('notes');
    const unusable = themeCards(page).and(page.locator('[data-state="unusable"]'));
    await expect(unusable).toHaveCount(4);
    for (const card of await unusable.all()) await expect(card).toHaveAttribute('aria-disabled', 'true');
    const ids = await themeCards(page).evaluateAll((els) => els.map((e) => e.getAttribute('data-theme-id')));
    expect(ids.slice(0, 5)).toEqual([...BUILTIN_IDS]);
    expect(ids.slice(5, 7)).toEqual(['dusk', 'moss']);
    await expect(page.getByTestId(themeTid.folder)).toHaveText(t('en', 'settings.themeFolder', { dir: '/mock/config/themes' }));
  });

  test('dusk shows three notes in plain words: two unknown keys and one unusable value', async ({ page }) => {
    const card = themeCell(page, 'dusk');
    const toggle = card.getByTestId('theme-card-notes');
    await expect(toggle).toHaveText(t('en', 'settings.themeNotes', { n: 3 }));
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    const notes = card.getByTestId('theme-notes').getByTestId('theme-note');
    await expect(notes).toHaveCount(3);
    const got = await notes.evaluateAll((els) => els.map((e) => ({ code: e.getAttribute('data-code'), key: e.getAttribute('data-key'), text: e.textContent!.trim() })));
    expect(got.map((n) => n.code).sort()).toEqual(['bad_value', 'unknown_key', 'unknown_key']);
    expect(got.filter((n) => n.code === 'unknown_key').map((n) => n.key).sort()).toEqual(['css', 'sparkle']);
    expect(got.find((n) => n.code === 'bad_value')!.key).toBe('shu');
    for (const n of got) {
      const want = t('en', `theme.problem.${n.code}`, { key: n.key ?? '' });
      expect(n.text).toContain(want);
    }
  });

  test('an unusable file says why, can\'t be chosen and changes nothing; no error toast', async ({ page }) => {
    const before = await themeOf(page);
    const cards = themeCards(page).and(page.locator('[data-state="unusable"]'));
    const n = await cards.count();
    expect(n).toBe(4);
    const reasons = await cards.evaluateAll((els) => els.map((e) => e.textContent!.replace(/\s+/g, ' ').trim()));
    for (const r of reasons) expect(r).toContain(t('en', 'settings.themeUnusable'));
    for (const card of await cards.all()) {
      await card.click({ force: true });
      expect(await themeOf(page)).toBe(before);
      await expect(card).not.toHaveAttribute('aria-checked', 'true');
    }
    await expect(page.locator('[data-testid="toast"][data-kind="error"]')).toHaveCount(0);
  });

  test('choosing dusk applies its valid values only: no url(), no --shu of its own', async ({ page }) => {
    await themeCard(page, 'dusk').click();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'dusk');
    await expect(html(page)).toHaveAttribute('data-theme', 'light');
    const h = await htmlTheme(page);
    const duskBg = await computedColor(page, '#f4efe4');
    expect(h.bodyBg).toBe(duskBg);
    expect(h.styleText).toContain('--bg');
    expect(h.styleText, 'the hostile shu is never written').not.toMatch(/--shu\s*:/);
    expect(h.styleText).not.toContain('url(');
    expect(h.styleText).not.toContain('sparkle');
    const shu = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--shu').trim());
    expectSameColour(await computedColor(page, shu), await computedColor(page, builtinTheme('utsuwa-light').tokens.shu), 'shu keeps the light Utsuwa value');
  });

  test('moss is a dark theme with its own ground and the picker marks it checked', async ({ page }) => {
    await themeCard(page, 'moss').click();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'moss');
    await expect(html(page)).toHaveAttribute('data-theme', 'dark');
    await expect(themeCard(page, 'moss')).toHaveAttribute('aria-checked', 'true');
    expect((await htmlTheme(page)).bodyBg).toBe(await computedColor(page, '#12170f'));
    await expect.poll(() => storeTheme(page)).toBe('moss');
  });

  test('Add theme: the JSON file dialog, theme_import, a new card and an info toast', async ({ page }) => {
    const path = '/home/writer/Downloads/Sea Glass.json';
    await mock.hostThemeFile(page, path, fixture('sea-glass.json'));
    await mock.dialog(page, path);
    await page.getByTestId(themeTid.add).click();
    const dialog = (await ipcCalls(page, 'plugin:dialog|open')).at(-1)!;
    const opts = (dialog.args as { options: { filters?: { extensions: string[] }[] } }).options;
    expect(opts.filters?.flatMap((f) => f.extensions)).toContain('json');
    await expect.poll(async () => (await ipcCalls(page, 'theme_import')).length).toBe(1);
    expect((await ipcCalls(page, 'theme_import'))[0].args).toEqual({ path, replace: false });
    await expect(themeCard(page, 'sea-glass')).toBeVisible();
    await expect(themeCard(page, 'sea-glass'), 'the new card takes the focus').toBeFocused();
    await expect(themeCard(page, 'sea-glass')).toHaveAttribute('data-source', 'community');
    const toast = page.locator('[data-testid="toast"][data-kind="info"]');
    await expect(toast).toHaveText(t('en', 'toast.themeAdded', { name: 'Sea Glass' }));
    expect((await mock.themeDir(page)).map((f) => f.file)).toContain('sea-glass.json');
  });

  test('a refused file shows one translated toast and adds no card', async ({ page, guard }) => {
    guard.allow(/theme_import rejected/);
    guard.allow(/Couldn.t add this theme/);
    const path = '/home/writer/Downloads/notes.txt';
    await mock.hostThemeFile(page, path, 'not a theme');
    await mock.dialog(page, path);
    const cardsBefore = await themeCards(page).count();
    await page.getByTestId(themeTid.add).click();
    const toast = page.locator('[data-testid="toast"]');
    await expect(toast).toHaveCount(1);
    await expect(toast).toHaveText(t('en', 'toast.themeAddFailed', { reason: t('en', 'theme.why.not_json_ext') }));
    await expect(themeCards(page)).toHaveCount(cardsBefore);
  });

  test('a cancelled dialog does nothing', async ({ page }) => {
    await mock.dialog(page, null);
    await page.getByTestId(themeTid.add).click();
    await expect.poll(async () => (await ipcCalls(page, 'plugin:dialog|open')).length).toBe(1);
    expect(await ipcCalls(page, 'theme_import')).toEqual([]);
  });

  test('Remove: theme_remove with the file name, and the card goes', async ({ page }) => {
    const path = '/home/writer/Downloads/Sea Glass.json';
    await mock.hostThemeFile(page, path, fixture('sea-glass.json'));
    await mock.dialog(page, path);
    await page.getByTestId(themeTid.add).click();
    await expect(themeCard(page, 'sea-glass')).toBeVisible();
    await themeCell(page, 'sea-glass').getByTestId('theme-card-remove').click();
    const sheet = page.getByTestId('confirm-sheet');
    await expect(sheet).toBeVisible();
    await expect(page.getByTestId('confirm-title')).toHaveText(t('en', 'confirm.themeRemoveTitle', { name: 'Sea Glass' }));
    await expect(page.getByTestId('confirm-note')).toHaveText(t('en', 'confirm.themeRemoveNote', { file: 'sea-glass.json' }));
    await page.getByTestId('confirm-cancel').click();
    await expect(sheet).toBeHidden();
    expect(await ipcCalls(page, 'theme_remove')).toEqual([]);
    await expect(themeCell(page, 'sea-glass').getByTestId('theme-card-remove')).toBeFocused();
    await expect(ui(page).settingsSheet, 'Settings stays open').toBeVisible();

    await removeTheme(page, 'sea-glass');
    expect((await ipcCalls(page, 'theme_remove'))[0].args).toEqual({ file: 'sea-glass.json' });
    await expect(themeCard(page, 'sea-glass')).toHaveCount(0);
    expect((await mock.themeDir(page)).map((f) => f.file)).not.toContain('sea-glass.json');
    expect(await page.evaluate(() => document.activeElement?.getAttribute('data-testid'))).toBe('theme-card');
  });

  test('Add theme over a different file of the same name asks first; Replace swaps it and the old one waits in removed/', async ({ page, guard }) => {
    guard.allow(/theme_import rejected|already exists/);
    const a = '/home/writer/A/theme.json';
    const b = '/home/writer/B/theme.json';
    await mock.hostThemeFile(page, a, fixture('sea-glass.json'));
    await mock.hostThemeFile(page, b, fixture('moss.json').replace('"moss"', '"moss-two"').replace('"Moss"', '"Moss Two"'));
    await mock.dialog(page, a);
    await page.getByTestId(themeTid.add).click();
    await expect(themeCard(page, 'sea-glass')).toBeVisible();
    await mock.dialog(page, b);
    await page.getByTestId(themeTid.add).click();
    await expect(page.getByTestId('confirm-sheet')).toBeVisible();
    await expect(page.getByTestId('confirm-title')).toHaveText(t('en', 'confirm.themeReplaceTitle', { file: 'theme.json' }));
    await expect(page.getByTestId('confirm-item')).toContainText('Sea Glass');
    await expect(page.locator('[data-testid="toast"][data-kind="error"]')).toHaveCount(0);
    await expect(page.locator('[data-testid="toast"]').filter({ hasText: 'Moss Two' })).toHaveCount(0);
    await page.getByTestId('confirm-cancel').click();
    await expect(themeCard(page, 'sea-glass')).toBeVisible();
    expect((await mock.themeDir(page)).find((f) => f.file === 'theme.json')!.text).toContain('sea-glass');
    await mock.dialog(page, b);
    await page.getByTestId(themeTid.add).click();
    await page.getByTestId('confirm-ok').click();
    await expect(themeCard(page, 'moss-two')).toBeVisible();
    await expect(themeCard(page, 'sea-glass')).toHaveCount(0);
    expect((await ipcCalls(page, 'theme_import')).map((c) => c.args)).toEqual([
      { path: a, replace: false },
      { path: b, replace: false },
      { path: b, replace: false },
      { path: b, replace: true },
    ]);
    expect(await mock.themesRemoved(page)).toEqual(['theme.json']);
  });

  test('an added file that can\'t be used: a warning toast with the reason, its card shown and focused', async ({ page }) => {
    const path = '/home/writer/Downloads/mytheme.json';
    await mock.hostThemeFile(page, path, JSON.stringify({ kalem_theme: 1, id: 'Bad Id', name: 'Mine', base: 'dark' }));
    await mock.dialog(page, path);
    await page.getByTestId(themeTid.add).click();
    const toast = page.locator('[data-testid="toast"]');
    await expect(toast).toHaveCount(1);
    await expect(toast).toHaveAttribute('data-kind', 'warn');
    await expect(toast).toContainText(t('en', 'toast.themeAddedUnusable', { file: 'mytheme.json', reason: '' }).trim());
    const card = page.locator('[data-testid="theme-card"][data-file="mytheme.json"]');
    await expect(card).toHaveAttribute('data-state', 'unusable');
    await expect(card).toBeFocused();
  });

  test('following the system: the files are still listed with notes, reasons and Remove', async ({ page }) => {
    await setFollow(page, true);
    await expect(themeGrid(page)).toHaveCount(0);
    const files = page.getByTestId('theme-files');
    await expect(files).toBeVisible();
    await expect(files.getByTestId('theme-card')).toHaveCount(FILES().length);
    await expect(files.locator('[data-testid="theme-card"][role="radio"]')).toHaveCount(0);
    await expect(files.locator('[data-state="unusable"]').first()).toContainText(t('en', 'settings.themeUnusable'));
    await themeCell(page, 'dusk').getByTestId('theme-card-notes').click();
    await expect(themeCell(page, 'dusk').getByTestId('theme-note')).toHaveCount(3);
    expect(await axe(page, '[data-testid=settings-theme]')).toEqual([]);
    await removeTheme(page, 'dusk');
    await expect(themeCard(page, 'dusk')).toHaveCount(0);
    await expect(followBox(page)).toBeChecked();
  });

  test('removing the theme in use falls back to the system\'s Utsuwa and says so', async ({ page }) => {
    await page.keyboard.press('Escape');
    await expect(ui(page).settingsSheet).toBeHidden();
    await mock.themeFiles(page, FILES().filter((f) => f.file !== 'twin.json'));
    await openAppearance(page);
    await themeCard(page, 'moss').click();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'moss');
    await removeTheme(page, 'moss');
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-dark');
    await expect(page.getByTestId(themeTid.missing)).toBeVisible();
    await expect(page.getByTestId(themeTid.missing)).toHaveText(t('en', 'settings.themeMissing', { id: 'moss', name: 'Utsuwa Dark' }));
  });

  test('a file edited by hand into CRLF + BOM still lists and applies (dusk is saved that way here)', async ({ page }) => {
    const listed = (await mock.themeDir(page)).find((f) => f.file === 'dusk.json')!;
    expect(listed.text!.startsWith('﻿') && listed.text!.includes('\r\n'), 'the fixture is BOM + CRLF').toBe(true);
    await expect(themeCard(page, 'dusk')).toHaveAttribute('data-state', 'notes');
  });

  test('the folder survives a reload; a theme chosen before it is chosen again', async ({ page }) => {
    await themeCard(page, 'moss').click();
    await expect.poll(() => storeTheme(page)).toBe('moss');
    await page.reload();
    await expect(html(page)).toHaveAttribute('data-theme-id', 'moss');
    await openSample(page);
    await openAppearance(page);
    await expect(themeCard(page, 'moss')).toHaveAttribute('aria-checked', 'true');
    expect((await mock.themeDir(page)).map((f) => f.file)).toEqual(FILES().map((f) => f.file));
  });

  test('a file that appears in the folder shows when Settings opens again', async ({ page }) => {
    await page.keyboard.press('Escape');
    await expect(ui(page).settingsSheet).toBeHidden();
    await mock.themeFiles(page, [...FILES(), { file: 'sea-glass.json', text: fixture('sea-glass.json') }]);
    await openAppearance(page);
    await expect(themeCard(page, 'sea-glass')).toBeVisible();
  });

  test('axe is clean on Appearance with community cards, their notes open (no control nested in a radio)', async ({ page }) => {
    await themeCell(page, 'dusk').getByTestId('theme-card-notes').click();
    await expect(themeCell(page, 'dusk').getByTestId('theme-note')).toHaveCount(3);
    expect(await themeCards(page).locator('button').count()).toBe(0);
    expect(await axe(page, '[data-testid=settings-theme]')).toEqual([]);
  });

  test('control: a page that fetches an outside URL is caught by the request collector', async ({ page, guard }) => {
    guard.allow(/example\.invalid/);
    await page.route('https://example.invalid/**', (route) => route.abort());
    const probe = collectRequests(page);
    await page.evaluate(() => fetch('https://example.invalid/theme.png').catch(() => null));
    expect(probe.outside()).toEqual(['https://example.invalid/theme.png']);
    requests.urls.length = 0;
  });
});

test.describe('community themes: the empty folder and the long list', () => {
  test('an empty folder shows no community heading and no card but the built-ins', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await setFollow(page, false);
    await expect(themeCards(page)).toHaveCount(BUILTIN_IDS.length);
    await expect(themeSection(page).getByText(t('en', 'settings.themeCommunity'))).toHaveCount(0);
    await expect(page.getByTestId(themeTid.add)).toBeVisible();
  });

  test.describe('thirty files', () => {
    test.use({
      mockConfig: {
        themeFiles: Array.from({ length: 30 }, (_, i) => {
          const n = String(i).padStart(2, '0');
          const base = JSON.parse(fixture('moss.json')) as { id: string; name: unknown };
          return { file: `gen-${n}.json`, text: JSON.stringify({ ...base, id: `gen-${n}`, name: { en: `Generated ${n}`, id: `Hasil ${n}` } }) };
        }),
      },
    });

    test('all of them are listed and the last one can be reached by scrolling Settings', async ({ page }) => {
      await openSample(page);
      await openAppearance(page);
      await setFollow(page, false);
      await expect(themeCards(page)).toHaveCount(BUILTIN_IDS.length + 30);
      const last = themeCard(page, 'gen-29');
      await last.scrollIntoViewIfNeeded();
      await expect(last).toBeVisible();
      const inside = await last.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const sheet = el.closest('[data-testid="settings-sheet"]')!.getBoundingClientRect();
        return r.bottom <= sheet.bottom + 1 && r.top >= sheet.top - 1;
      });
      expect(inside, 'the last card sits inside the sheet after scrolling').toBe(true);
      await last.click();
      await expect(html(page)).toHaveAttribute('data-theme-id', 'gen-29');
    });
  });
});

test.describe('community themes in Indonesian: problem notes', () => {
  test.use({ mockConfig: { settings: { locale: 'id' }, themeFiles: [{ file: 'dusk.json', text: fixture('dusk.json') }, { file: 'broken.json', text: '{' }] } });

  test('the notes, the unusable line and the card name are in Indonesian', async ({ page }) => {
    await openSample(page);
    await openAppearance(page);
    await setFollow(page, false);
    const dusk = themeCell(page, 'dusk');
    await expect(themeCard(page, 'dusk')).toContainText('Senja');
    await dusk.getByTestId('theme-card-notes').click();
    const notes = dusk.getByTestId('theme-note');
    await expect(notes).toHaveCount(3);
    const texts = await notes.evaluateAll((els) => els.map((e) => e.textContent!.trim()));
    expect(texts).toContain(t('id', 'theme.problem.bad_value', { key: 'shu' }));
    expect(texts).toContain(t('id', 'theme.problem.unknown_key', { key: 'sparkle' }));
    await expect(themeCards(page).and(page.locator('[data-state="unusable"]'))).toContainText(t('id', 'settings.themeUnusable'));
  });
});

test.describe('a theme that is gone at start', () => {
  test.use({ mockConfig: { settings: { theme: 'gone' } } });

  test('the page uses the system\'s Utsuwa and Settings says what happened', async ({ page }) => {
    await openSample(page);
    await expect(html(page)).toHaveAttribute('data-theme-id', 'utsuwa-dark');
    await openAppearance(page);
    await expect(page.getByTestId(themeTid.missing)).toHaveText(t('en', 'settings.themeMissing', { id: 'gone', name: 'Utsuwa Dark' }));
  });
});

const AXE_CASES: { name: string; theme: BuiltinId; vibrancy: 'mica' | 'none' }[] = [
  { name: 'utsuwa-dark', theme: 'utsuwa-dark', vibrancy: 'none' },
  { name: 'utsuwa-light', theme: 'utsuwa-light', vibrancy: 'none' },
  { name: 'paper', theme: 'paper', vibrancy: 'none' },
  { name: 'high-contrast', theme: 'high-contrast', vibrancy: 'none' },
  { name: 'glass (mica)', theme: 'glass', vibrancy: 'mica' },
  { name: 'glass (solid fallback)', theme: 'glass', vibrancy: 'none' },
];

test.describe('axe per theme (#18)', () => {
  for (const c of AXE_CASES) {
    test.describe(c.name, () => {
      test.use({ mockConfig: { seed: 'mockup', vibrancy: c.vibrancy, settings: { theme: c.theme, themeLight: c.theme, themeDark: c.theme, hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 1000 } });
      const check = (page: Page, sel: string) => (c.vibrancy === 'mica' ? axeOnGlass(page, sel) : axe(page, sel));

      test(`${c.name}: Write with the synopsis note and a Codex card, Contents with the Trash, the corkboard`, async ({ page }) => {
        if (c.vibrancy === 'mica') test.slow();
        await openSample(page);
        await expect(html(page)).toHaveAttribute('data-theme-id', c.theme);
        await openScene(page, 'Lanterns on the Water');
        await caretOnLanternsMention(page);
        await expect(ui(page).codexCard).toBeVisible();
        await expect(ui(page).synopsisNote).toBeVisible();
        expect(await check(page, '[data-testid=write-view]'), 'Write').toEqual([]);
        await expect(ui(page).contents).toBeVisible();
        await ui(page).spineTile('trash').click();
        await expect(ui(page).trashNode('Old Opening')).toBeVisible();
        expect(await check(page, '[data-testid=contents]'), 'Contents').toEqual([]);
        await showView(page, 'corkboard');
        expect(await check(page, '[data-testid=corkboard]'), 'Corkboard').toEqual([]);
      });

      test(`${c.name}: the Compile sheet, Settings › Appearance and an open Select`, async ({ page }) => {
        if (c.vibrancy === 'mica') test.slow();
        await openSample(page);
        await expect(html(page)).toHaveAttribute('data-theme-id', c.theme);
        await ui(page).compile.open.click();
        await expect(ui(page).compile.sheet).toBeVisible();
        expect(await check(page, '[data-testid=compile-sheet]'), 'Compile').toEqual([]);
        await page.getByTestId('compile-scope').click();
        await expect(page.getByTestId('compile-scope')).toHaveAttribute('aria-expanded', 'true');
        expect(await check(page, '[data-testid=compile-sheet]'), 'Compile with the Select open').toEqual([]);
        await page.keyboard.press('Escape');
        await page.keyboard.press('Escape');
        await expect(ui(page).compile.sheet).toBeHidden();
        await openAppearance(page);
        await setFollow(page, false);
        expect(await check(page, '[data-testid=settings-sheet]'), 'Settings › Appearance').toEqual([]);
        await setFollow(page, true);
        await expect(html(page)).toHaveAttribute('data-theme-id', c.theme);
        if (c.vibrancy === 'mica') await expect(html(page)).toHaveAttribute('data-glass', 'on');
        await page.getByTestId(themeTid.forDark).click();
        await expect(page.getByTestId(themeTid.forDark)).toHaveAttribute('aria-expanded', 'true');
        await expect(html(page)).toHaveAttribute('data-theme-id', c.theme);
        expect(await check(page, '[data-testid=settings-sheet]'), 'Settings with a theme Select open').toEqual([]);
        expect(await check(page, '[data-testid=theme-for-dark-listbox]'), 'the theme Select\'s listbox').toEqual([]);
      });
    });
  }
});

test.describe('swatch rings (M6a #22)', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });

  for (const id of BUILTIN_IDS) {
    test(`${id}: every theme card's swatch has a 1 px ring in the page's --line`, async ({ page }) => {
      await openSample(page);
      await openAppearance(page);
      await chooseTheme(page, id);
      const line = await pageLine(page);
      const swatches = page.getByTestId(themeTid.swatch);
      const n = await swatches.count();
      expect(n, 'a swatch per built-in theme').toBeGreaterThanOrEqual(BUILTIN_IDS.length);
      for (let i = 0; i < n; i++) {
        const ring = await ringOf(swatches.nth(i));
        expect(ring.colour, `swatch ${i} under ${id}: a ring`).not.toBeNull();
        expect(ring.colour, `swatch ${i} under ${id}: the page's --line (not its own theme's)`).toBe(line);
        expect(ring.width, `swatch ${i} ring width`).toBe(1);
      }
    });
  }

  for (const id of ['high-contrast', 'glass'] as const) {
    test(`${id}: the Utsuwa Dark card shows an edge (its ring differs from the sheet it sits on)`, async ({ page }) => {
      await openSample(page);
      await openAppearance(page);
      await chooseTheme(page, id);
      const ring = (await ringOf(themeCard(page, 'utsuwa-dark').getByTestId(themeTid.swatch))).colour!;
      const sheetBg = await page.getByTestId('settings-sheet').evaluate((el) => getComputedStyle(el).backgroundColor);
      const a = parseColour(ring);
      const b = parseColour(sheetBg);
      const distance = Math.max(...[0, 1, 2].map((i) => Math.abs(a[i] - b[i])));
      expect(ring, 'the ring is not the sheet\'s ground').not.toBe(sheetBg);
      expect(distance, `ring ${ring} vs sheet ${sheetBg}`).toBeGreaterThan(20);
    });
  }

  for (const id of BUILTIN_IDS) {
    test(`${id}: the follow-the-system Select's swatch dots (trigger and options) carry the page's --line`, async ({ page }) => {
      await openSample(page);
      await openAppearance(page);
      await chooseTheme(page, id);
      await setFollow(page, true);
      const trigger = page.getByTestId(themeTid.forDark);
      await trigger.click();
      await expect(trigger).toHaveAttribute('aria-expanded', 'true');
      const line = await pageLine(page);
      const dots = page.locator('[data-testid="select-swatch"] i');
      const n = await dots.count();
      expect(n, 'swatch dots in the trigger and the open list').toBeGreaterThanOrEqual(BUILTIN_IDS.length);
      for (let i = 0; i < n; i++) {
        const ring = await ringOf(dots.nth(i));
        expect(ring.colour, `dot ${i} under ${id}: a ring in the page's --line`).toBe(line);
      }
      if (id === 'utsuwa-dark' || id === 'high-contrast') {
        const bg = await trigger.evaluate((el) => getComputedStyle(el).backgroundColor);
        expect(await normalisedColour(page, bg), 'trigger ground differs from the ring').not.toBe(line);
      }
    });
  }
});

test.describe('axe per theme: the annotated Write view (M6a #24)', () => {
  for (const c of AXE_CASES) {
    test.describe(c.name, () => {
      test.use({ mockConfig: { seed: 'annotated', vibrancy: c.vibrancy, settings: { theme: c.theme, themeLight: c.theme, themeDark: c.theme, hintsSeen: ['bubble'] } } });
      const check = (page: Page, sel: string) => (c.vibrancy === 'mica' ? axeOnGlass(page, sel) : axe(page, sel));

      test(`${c.name}: Write with a comment note, a footnote note and suggestions`, async ({ page }) => {
        if (c.vibrancy === 'mica') test.slow();
        await openSample(page);
        await expect(html(page)).toHaveAttribute('data-theme-id', c.theme);
        await openScene(page, 'Lanterns on the Water');
        const u = ui(page);
        await expect(u.review.highlight.first()).toBeVisible();
        await expect(u.review.ins.first()).toBeVisible();
        await expect(u.review.del.first()).toBeVisible();
        await expect(u.review.commentNote).toBeVisible();
        await expect(u.review.footnoteNote).toBeVisible();
        expect(await check(page, '[data-testid=write-view]'), 'Write (annotated)').toEqual([]);
      });
    });
  }
});

test.describe('axe per theme: the revised Write view (M6b #23)', () => {
  for (const c of AXE_CASES) {
    test.describe(c.name, () => {
      test.use({ mockConfig: { seed: 'revised', vibrancy: c.vibrancy, settings: { theme: c.theme, themeLight: c.theme, themeDark: c.theme, hintsSeen: ['bubble'] } } });
      const check = (page: Page, sel: string) => (c.vibrancy === 'mica' ? axeOnGlass(page, sel) : axe(page, sel));

      test(`${c.name}: Write with the margin header and revision marks (menu closed and open)`, async ({ page }) => {
        if (c.vibrancy === 'mica') test.slow();
        await openSample(page);
        await expect(html(page)).toHaveAttribute('data-theme-id', c.theme);
        await openScene(page, 'Lanterns on the Water');
        const u = ui(page);
        await expect(u.revision.mark(2)).toHaveCount(1);
        await expect(u.revision.mark(1).first()).toBeVisible();
        await expect(u.revision.pill).toBeVisible();
        expect(await check(page, '[data-testid=write-view]'), 'Write (revised)').toEqual([]);
        await u.revision.pill.click();
        await expect(u.revision.menu).toBeVisible();
        expect(await check(page, '[data-testid=write-view]'), 'Write (revised, menu open)').toEqual([]);
      });
    });
  }
});

test.describe('axe per theme: the Plot view (M7a #21)', () => {
  for (const c of AXE_CASES) {
    test.describe(c.name, () => {
      test.use({ mockConfig: { seed: 'plot', vibrancy: c.vibrancy, settings: { theme: c.theme, themeLight: c.theme, themeDark: c.theme, hintsSeen: ['bubble'] } } });
      const check = (page: Page, sel: string) => (c.vibrancy === 'mica' ? axeOnGlass(page, sel) : axe(page, sel));

      test(`${c.name}: the grid with a stub card, the beats row and a placeholder column`, async ({ page }) => {
        if (c.vibrancy === 'mica') test.slow();
        await openSample(page);
        await expect(html(page)).toHaveAttribute('data-theme-id', c.theme);
        await page.keyboard.press('Control+5');
        await expect(page.getByTestId('plot-grid')).toBeVisible();
        await expect(page.locator('[data-testid="plot-card"][data-stub="true"]')).toHaveCount(1);
        await expect(page.getByTestId('plot-beats')).toBeVisible();
        expect(await check(page, '[data-testid=plot-view]'), 'Plot').toEqual([]);
      });
    });
  }
});

test.describe('axe per theme: the Plan view and the family panel (M7b #25)', () => {
  for (const c of AXE_CASES) {
    test.describe(c.name, () => {
      test.use({ mockConfig: { seed: 'plan', vibrancy: c.vibrancy, settings: { theme: c.theme, themeLight: c.theme, themeDark: c.theme, hintsSeen: ['bubble'] } } });
      const check = (page: Page, sel: string) => (c.vibrancy === 'mica' ? axeOnGlass(page, sel) : axe(page, sel));

      test(`${c.name}: Plan step 1`, async ({ page }) => {
        if (c.vibrancy === 'mica') test.slow();
        await openPlan(page);
        await toStep(page, 1);
        await expect(html(page)).toHaveAttribute('data-theme-id', c.theme);
        expect(await check(page, '[data-testid=plan-view]'), 'Plan step 1').toEqual([]);
      });

      test(`${c.name}: the family panel with a chosen father and a slot choosing`, async ({ page }) => {
        if (c.vibrancy === 'mica') test.slow();
        await openPlan(page);
        await toStep(page, 3);
        await page.locator('[data-testid="plan-character"][data-entry-id="maraksrg"]').getByTestId('plan-character-family').click();
        await expect(page.getByTestId('family-panel')).toBeVisible();
        await chooseCandidate(await addSlot(page, 'father'), 0);
        await addSlot(page, 'mother');
        await settled(page);
        expect(await check(page, '[data-testid=family-panel]'), 'family panel').toEqual([]);
      });
    });
  }
});
