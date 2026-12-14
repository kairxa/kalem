import AxeBuilder from '@axe-core/playwright';
import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { ipcCalls, mock } from '../helpers/ipc';
import { caretAfter, openSample, openScene, settled, ui } from '../helpers/ui';

const SCENE = 'Platform at Dusk';

async function enter(page: Page, how: 'key' | 'button' = 'key') {
  const u = ui(page);
  if (how === 'key') await page.keyboard.press('Control+Period');
  else await u.focusToggle.click();
  await expect(u.app).toHaveAttribute('data-focus', 'true');
  return u;
}

const isInert = (page: Page, testid: string) =>
  page.getByTestId(testid).first().evaluate((el) => !!el.closest('[inert]'));

const dimMap = (page: Page) =>
  page.locator('[data-testid="editor-host"] .cm-line').evaluateAll((lines) =>
    lines.filter((l) => l.textContent!.trim()).map((l) => ({ text: l.textContent!.slice(0, 24), dim: l.classList.contains('cm-focus-dim') })),
  );

test.describe('focus mode', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
    await openScene(page, SCENE);
  });

  test('Ctrl+. enters: fullscreen, inert chrome, one centred 640 px column of 20 px prose', async ({ page }) => {
    const u = await enter(page);
    await expect.poll(() => mock.window(page)).toMatchObject({ fullscreen: true });
    const calls = await ipcCalls(page, 'plugin:window|set_fullscreen');
    expect(calls.map((c) => (c.args as { value: boolean }).value)).toEqual([true]);

    expect(await isInert(page, 'contents')).toBe(true);
    expect(await isInert(page, 'contents-toggle')).toBe(true);
    expect(await isInert(page, 'settings-open')).toBe(true);
    expect(await isInert(page, 'window-close')).toBe(false);
    expect(await isInert(page, 'editor-host')).toBe(false);

    await expect.poll(() => page.locator('.cm-content').evaluate((el) => getComputedStyle(el).fontSize)).toBe('20px');
    await settled(page);
    const b = (await u.lines.first().boundingBox())!;
    expect(Math.abs(b.x + b.width / 2 - 720), 'column centred').toBeLessThanOrEqual(4);
    expect(b.width, 'column ≤ 640 px').toBeLessThanOrEqual(640);
    expect(b.width).toBeGreaterThanOrEqual(560);
  });

  test('Esc leaves: fullscreen off, Contents state and caret come back', async ({ page }) => {
    const u = ui(page);
    await caretAfter(page, 'small and patient');
    await page.keyboard.type(' A');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
    await enter(page);
    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect.poll(() => mock.window(page)).toMatchObject({ fullscreen: false });
    expect((await ipcCalls(page, 'plugin:window|set_fullscreen')).map((c) => (c.args as { value: boolean }).value)).toEqual([true, false]);
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
    expect(await isInert(page, 'contents')).toBe(false);
    await page.keyboard.type('B');
    await expect(u.line('small and patient')).toContainText('small and patient AB');
  });

  test('a folded Contents stays folded after focus; the button and Ctrl+. toggle', async ({ page }) => {
    const u = ui(page);
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await enter(page, 'button');
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    expect(await mock.window(page)).toMatchObject({ fullscreen: false });
  });

  test('only the paragraph with the caret is lit, and it follows the caret', async ({ page }) => {
    await caretAfter(page, 'Rain drummed');
    await enter(page);
    const map = await dimMap(page);
    expect(map.filter((l) => !l.dim).map((l) => l.text)).toEqual(['Rain drummed on the plat']);
    expect(map.filter((l) => l.dim).length).toBeGreaterThanOrEqual(4);
    await page.keyboard.press('Control+End');
    await page.keyboard.press('ArrowUp');
    await expect
      .poll(async () => (await dimMap(page)).filter((l) => !l.dim).map((l) => l.text))
      .toEqual(['"I know," Mara said, and']);
    await page.keyboard.press('Escape');
    await expect(page.locator('.cm-focus-dim')).toHaveCount(0);
  });

  test('the focus progress whispers "N of 1,000" in --ink-3, 12 px, with a 1 px line', async ({ page }) => {
    const u = await enter(page);
    await expect(u.focusProgress).toBeVisible();
    await expect(u.focusProgress).toContainText(/^\s*\d[\d,]* of 1,000 this session\s*$/);
    const style = await u.focusProgress.evaluate((el) => {
      const s = getComputedStyle(el);
      const probe = document.createElement('span');
      probe.style.color = 'var(--ink-3)';
      el.appendChild(probe);
      const ink3 = getComputedStyle(probe).color;
      probe.remove();
      const bar = el.querySelector('.bar');
      return { size: s.fontSize, color: s.color, ink3, bar: bar ? getComputedStyle(bar).height : null };
    });
    expect(style).toEqual({ size: '12px', color: style.ink3, ink3: style.ink3, bar: '1px' });
  });

  test('typing at the end of a long scene keeps the caret line in the lit band (22–72 %)', async ({ page }) => {
    test.slow();
    const u = ui(page);
    await caretAfter(page, 'and stayed.');
    await page.keyboard.press('Control+End');
    await enter(page);
    for (let i = 0; i < 18; i++) {
      await page.keyboard.type('Another line of new prose, written in focus mode.');
      await page.keyboard.press('Enter');
      await page.keyboard.press('Enter');
    }
    await page.keyboard.type('The last words.');
    await expect(u.line('The last words.')).toBeVisible();
    const at = await page.evaluate(() => {
      const scroller = document.querySelector<HTMLElement>('[data-testid="write-view"] .scroller')!;
      const s = scroller.getBoundingClientRect();
      const caret = document.querySelector('.cm-cursor')!.getBoundingClientRect();
      const prog = document.querySelector('[data-testid="focus-progress"]')!.getBoundingClientRect();
      return { top: (caret.top - s.top) / s.height, bottom: (caret.bottom - s.top) / s.height, clear: caret.bottom < prog.top };
    });
    expect(at.top, JSON.stringify(at)).toBeGreaterThanOrEqual(0.2);
    expect(at.bottom, JSON.stringify(at)).toBeLessThanOrEqual(0.8);
    expect(at.clear).toBe(true);
    await expect(u.line('The last words.')).not.toHaveClass(/cm-focus-dim/);
  });

  test('Ctrl+. and Ctrl+\\ do nothing while Settings is open; Esc closes Settings wherever focus is', async ({ page }) => {
    const u = ui(page);
    await page.keyboard.press('Control+Comma');
    await expect(u.settingsSheet).toBeVisible();
    await page.keyboard.press('Control+Period');
    await page.keyboard.press('Control+Backslash');
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
    expect(await u.settingsSheet.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    for (const id of ['focus-toggle', 'project-menu-open', 'settings-open']) {
      await expect(page.getByTestId(id)).toHaveAttribute('tabindex', '-1');
      expect(await isInert(page, id)).toBe(false);
    }
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    expect(await isInert(page, 'focus-toggle')).toBe(false);
  });
});

test.describe('focus progress with presets', () => {
  test.describe('midnight session', () => {
    test.use({ mockConfig: { settings: { sessionMode: 'midnight' } } });
    test('reads "216 of 1,000 today"', async ({ page }) => {
      await openSample(page);
      await openScene(page, SCENE);
      const u = await enter(page);
      await expect(u.focusProgress).toContainText('216 of 1,000 today');
    });
  });

  test.describe('targets hidden', () => {
    test.use({ mockConfig: { settings: { showTargets: false } } });
    test('is not in the DOM', async ({ page }) => {
      await openSample(page);
      await openScene(page, SCENE);
      const u = await enter(page);
      await expect(u.focusProgress).toHaveCount(0);
    });
  });

  test('shows the count alone with no session target', async ({ page }) => {
    await openSample(page);
    await openScene(page, SCENE);
    await mock.externalProjectChange(page, { targets: { project: 2000, session: null, unit: 'words' } });
    const u = await enter(page);
    await expect(u.focusProgress).toBeVisible();
    await expect(u.focusProgress).not.toContainText(/of/);
    await expect(u.focusProgress).toHaveText(/^\s*\d[\d,]* this session\s*$/);
    await expect(u.focusProgress.locator('.bar')).toHaveCount(0);
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`contrast (${scheme})`, () => {
    test.use({ colorScheme: scheme });
    test('dimmed text stays ≥ 4.5:1 (axe color-contrast in focus mode)', async ({ page }) => {
      test.slow();
      await openSample(page);
      await openScene(page, SCENE);
      await caretAfter(page, 'Rain drummed');
      await enter(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
      await expect(page.locator('.cm-focus-dim').first()).toBeVisible();
      await page.waitForTimeout(400);

      const measured = await page.evaluate(() => {
        const dim = getComputedStyle(document.querySelector('.cm-focus-dim')!).color;
        const root = getComputedStyle(document.documentElement);
        const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!;
        const paint = (...layers: string[]) => {
          ctx.clearRect(0, 0, 1, 1);
          for (const c of layers) {
            ctx.fillStyle = c;
            ctx.fillRect(0, 0, 1, 1);
          }
          return [...ctx.getImageData(0, 0, 1, 1).data.slice(0, 3)];
        };
        const lum = ([r, g, b]: number[]) => {
          const f = (v: number) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
          return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
        };
        const ratio = (a: number[], b: number[]) => {
          const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
          return (hi + 0.05) / (lo + 0.05);
        };
        const bg = root.getPropertyValue('--bg').trim();
        const glow = root.getPropertyValue('--glow-focus').trim();
        const ink = paint(bg, dim);
        return { plain: ratio(ink, paint(bg)), glow: ratio(ink, paint(bg, glow)) };
      });
      expect(measured.plain, JSON.stringify(measured)).toBeGreaterThanOrEqual(4.5);
      expect(measured.glow, JSON.stringify(measured)).toBeGreaterThanOrEqual(4.5);

      await page.addStyleTag({ content: '.write::before { display: none !important; }' });
      const res = await new AxeBuilder({ page }).withRules(['color-contrast']).analyze();
      expect(res.violations.flatMap((v) => v.nodes.map((n) => `${n.target.join(' ')}: ${n.failureSummary}`))).toEqual([]);
      const nodes = (list: typeof res.passes) => list.flatMap((r) => r.nodes.map((n) => n.html));
      expect(nodes(res.incomplete).filter((h) => h.includes('cm-focus-dim'))).toEqual([]);
      expect(nodes(res.passes).filter((h) => h.includes('cm-focus-dim')).length).toBeGreaterThanOrEqual(3);
      const full = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
      expect(full.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
    });
  });
}
