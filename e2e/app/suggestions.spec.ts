import type { CDPSession, Page } from '@playwright/test';

import { ANNOTATED_BODY, paragraph } from '../../src/dev/mock-annotated';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock } from '../helpers/ipc';
import {
  cmDoc,
  cmSelection,
  frames,
  openAnnotated,
  openSample,
  pointOfText,
  sceneWith,
  selectByDrag,
  setCaret,
} from '../helpers/ui';

const SCENE = 'Lanterns on the Water';
const ACCEPT_ALL = ANNOTATED_BODY.replace('{~~hundreds~>dozens~~}', 'dozens').replace('{--loose --}', '').replace('{++, most of them wrong++}', ', most of them wrong');
const REJECT_ALL = ANNOTATED_BODY.replace('{~~hundreds~>dozens~~}', 'hundreds').replace('{--loose --}', 'loose ').replace('{++, most of them wrong++}', '');

test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

const onDisk = (page: Page, body: string, title = SCENE) =>
  expect.poll(() => mock.body(page, title), { timeout: 6_000, message: `the body of ${title} on disk` }).toBe(body);
const activeIs = (page: Page, selector: string) => page.evaluate((s) => document.activeElement?.matches(s) ?? false, selector);

interface Box {
  left: number;
  right: number;
  top: number;
  bottom: number;
  centreX: number;
}

async function settledBar(page: Page): Promise<Box> {
  let last = '';
  let same = 0;
  for (let i = 0; i < 40 && same < 3; i++) {
    await frames(page, 1);
    const b = await barBox(page);
    const key = JSON.stringify(b);
    same = b && key === last ? same + 1 : 0;
    last = key;
  }
  const box = await barBox(page);
  if (!box) throw new Error('the suggestion bar is not drawn');
  return box;
}

const barBox = (page: Page): Promise<Box | null> =>
  page.evaluate(() => {
    const el = document.querySelector('[data-testid="suggestion-bar"]') as HTMLElement | null;
    if (!el || !el.checkVisibility()) return null;
    const r = el.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, centreX: (r.left + r.right) / 2 };
  });

async function spanBox(page: Page, from: number, to: number): Promise<{ centreX: number; top: number }> {
  return page.evaluate(
    ([a, b]) => {
      type Coords = { top: number; left: number; right: number };
      type View = {
        coordsAtPos(p: number, s?: number): Coords | null;
        state: { selection: { constructor: { cursor(p: number, assoc: number): unknown } } };
        moveToLineBoundary(r: unknown, forward: boolean, visual: boolean): { head: number };
      };
      const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: View } } }) | null;
      const view = el?.cmTile?.root?.view;
      if (!view) throw new Error('no editor view');
      const s = view.coordsAtPos(a, 1);
      let e = view.coordsAtPos(b, -1);
      if (!s || !e) throw new Error('span not drawn');
      if (e.top - s.top > 2) {
        const end = view.moveToLineBoundary(view.state.selection.constructor.cursor(a, 1), true, true).head;
        e = view.coordsAtPos(end, -1) ?? s;
      }
      return { centreX: (s.left + e.right) / 2, top: s.top };
    },
    [from, to] as const,
  );
}

async function armShowTimer(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as { __bar: { last: number; shown: number } };
    w.__bar = { last: 0, shown: 0 };
    for (const ev of ['keydown', 'pointerup']) window.addEventListener(ev, () => ((w.__bar.last = performance.now()), (w.__bar.shown = 0)), true);
    const tick = () => {
      const b = document.querySelector('[data-testid="suggestion-bar"]') as HTMLElement | null;
      if (b?.checkVisibility() && !w.__bar.shown) w.__bar.shown = performance.now();
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
}
const showDelay = (page: Page) =>
  page.evaluate(() => {
    const w = window as unknown as { __bar: { last: number; shown: number } };
    return w.__bar.shown - w.__bar.last;
  });

async function clickIn(page: Page, text: string) {
  const p = await pointOfText(page, text);
  await page.mouse.click(p.x, p.y);
}

for (const mode of ['active-line', 'never'] as const) {
  test.describe(`the bar (${mode})`, () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], formattingMarks: mode } } });

    test('a click into "dozens": the bar shows within 300 ms, centred over the span, 6–12 px above its line; Accept keeps the editor focused', async ({ page }) => {
      const u = await openAnnotated(page);
      await armShowTimer(page);
      await clickIn(page, 'dozens');
      await expect(u.review.suggestionBar).toBeVisible({ timeout: 2_000 });
      expect(await showDelay(page), 'ms from the click to the bar').toBeLessThanOrEqual(300);
      await expect(u.review.suggestionBar).toHaveAttribute('data-kind', 'substitute');
      await expect(u.review.suggestionBar).toHaveAttribute('role', 'toolbar');
      const bar = await settledBar(page);
      const from = ANNOTATED_BODY.indexOf('{~~');
      const span = await spanBox(page, from, ANNOTATED_BODY.indexOf('~~}') + 3);
      expect(Math.abs(bar.centreX - span.centreX), 'bar centre vs span centre').toBeLessThanOrEqual(16);
      expect(bar.bottom, 'bar bottom ≥ 12 px above the line').toBeLessThanOrEqual(span.top - 6);
      expect(bar.bottom).toBeGreaterThanOrEqual(span.top - 12);

      await u.review.suggestionAccept.click();
      await expect(u.editor).toBeFocused();
      expect(await activeIs(page, '.cm-content')).toBe(true);
      await expect(u.review.suggestionBar).toBeHidden();
      await onDisk(page, ANNOTATED_BODY.replace('{~~hundreds~>dozens~~}', 'dozens'));
      expect(paragraph(2, (await mock.body(page, SCENE)) ?? undefined)).toContain('Paper lanterns, dozens of them, drifted out from the shrine steps in {--loose --}constellations');
    });

    test('a click into "loose": a deletion; Reject keeps the words and drops the marks', async ({ page }) => {
      const u = await openAnnotated(page);
      await clickIn(page, 'loose');
      await expect(u.review.suggestionBar).toBeVisible();
      await expect(u.review.suggestionBar).toHaveAttribute('data-kind', 'delete');
      await u.review.suggestionReject.click();
      await expect(u.editor).toBeFocused();
      await onDisk(page, ANNOTATED_BODY.replace('{--loose --}', 'loose '));
      expect(paragraph(2, (await mock.body(page, SCENE)) ?? undefined)).toContain('in loose constellations');
    });
  });
}

test.describe('when the bar stays away or follows', () => {
  test('a non-empty selection shows the bubble, never the bar', async ({ page }) => {
    const u = await openAnnotated(page);
    await selectByDrag(page, 'Tokio says');
    await expect(u.format.bubble).toBeVisible();
    await expect(u.review.suggestionBar).toBeHidden();
  });

  test('a selection that grows from inside a suggestion hides the bar and shows the bubble', async ({ page }) => {
    const u = await openAnnotated(page);
    await clickIn(page, 'dozens');
    await expect(u.review.suggestionBar).toBeVisible();
    await page.keyboard.press('Shift+ArrowRight');
    await expect(u.format.bubble).toBeVisible();
    await expect(u.review.suggestionBar).toBeHidden();
  });

  test('Esc hides the bar and leaves the caret where it was', async ({ page }) => {
    const u = await openAnnotated(page);
    await clickIn(page, 'dozens');
    await expect(u.review.suggestionBar).toBeVisible();
    const before = await cmSelection(page);
    await page.keyboard.press('Escape');
    await expect(u.review.suggestionBar).toBeHidden();
    expect(await cmSelection(page)).toEqual(before);
    expect(await cmDoc(page)).toBe(ANNOTATED_BODY);
  });

  const LONG = `Rain drummed on the roof.\n\n${Array.from({ length: 40 }, (_, i) => (i === 11 ? 'Paragraph 12 of a {++scene++} long enough to scroll.' : `Paragraph ${i + 1} of a scene long enough to scroll.`)).join('\n\n')}`;

  test('it follows the span when the desk scrolls (within 2 px)', async ({ page }) => {
    await openSample(page);
    const u = await sceneWith(page, 'Long', LONG);
    await page.evaluate(() => {
      const scroller = document.querySelector('[data-testid="write-view"] .scroller') as HTMLElement;
      const line = [...document.querySelectorAll('[data-testid="editor-host"] .cm-line')].find((l) => l.textContent?.includes('Paragraph 12 '))!;
      scroller.scrollTop += line.getBoundingClientRect().top - 450;
    });
    await frames(page, 3);
    const at = await pointOfText(page, 'scene', 11);
    await page.mouse.click(at.x, at.y);
    await expect(u.review.suggestionBar).toBeVisible();
    const from = LONG.indexOf('{++');
    const to = LONG.indexOf('++}') + 3;
    const b0 = await settledBar(page);
    const s0 = await spanBox(page, from, to);
    await page.evaluate(() => {
      (document.querySelector('[data-testid="write-view"] .scroller') as HTMLElement).scrollTop += 100;
    });
    await frames(page, 4);
    const b1 = await settledBar(page);
    const s1 = await spanBox(page, from, to);
    expect(Math.abs(s0.top - s1.top), 'the desk moved').toBeGreaterThan(50);
    expect(Math.abs(b1.top - b0.top - (s1.top - s0.top)), 'bar delta vs span delta').toBeLessThanOrEqual(2);
  });

  test('never during a composition', async ({ page }) => {
    const u = await openAnnotated(page);
    await clickIn(page, 'dozens');
    await expect(u.review.suggestionBar).toBeVisible();
    const cdp: CDPSession = await page.context().newCDPSession(page);
    await cdp.send('Input.imeSetComposition', { text: 'あ', selectionStart: 1, selectionEnd: 1 });
    await frames(page, 4);
    await expect(u.review.suggestionBar).toBeHidden();
    await cdp.send('Input.imeSetComposition', { text: '', selectionStart: 0, selectionEnd: 0 });
  });
});

test.describe('the menus', () => {
  test('Accept / Reject are left out outside a suggestion (alpha.2 U7: no dead rows) and work inside one', async ({ page }) => {
    const u = await openAnnotated(page);
    await setCaret(page, ANNOTATED_BODY.indexOf('Kai Asano') + 2);
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    for (const id of ['accept', 'reject'] as const) await expect(u.review.editorMenuItem(id)).toHaveCount(0);
    for (const id of ['accept-all', 'reject-all'] as const) await expect(u.review.editorMenuItem(id)).not.toHaveAttribute('aria-disabled', 'true');
    await expect(u.format.editorMenu).not.toContainText('Put the caret in a suggestion');
    await page.keyboard.press('Escape');
    await expect(u.format.editorMenu).toBeHidden();

    await setCaret(page, ANNOTATED_BODY.indexOf('most of them wrong') + 3);
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    const accept = u.review.editorMenuItem('accept');
    await expect(accept).not.toHaveAttribute('aria-disabled', 'true');
    await accept.focus();
    await page.keyboard.press('Enter');
    await onDisk(page, ANNOTATED_BODY.replace('{++, most of them wrong++}', ', most of them wrong'));
    expect(paragraph(7, (await mock.body(page, SCENE)) ?? undefined)).toBe('“Tokio says a lot of things, most of them wrong.”');
  });

  test('Accept all is one step (one Ctrl+Z restores all three), Reject all gives the old texts, then both are gone', async ({ page }) => {
    const u = await openAnnotated(page);
    await u.format.menuOpen.click();
    await u.review.menuItem('accept-all').click();
    await onDisk(page, ACCEPT_ALL);
    expect(await cmDoc(page)).toBe(ACCEPT_ALL);
    await setCaret(page, 0);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page), 'one undo gives all three back').toBe(ANNOTATED_BODY);

    await u.format.menuOpen.click();
    await u.review.menuItem('reject-all').click();
    await onDisk(page, REJECT_ALL);
    expect(await cmDoc(page)).toBe(REJECT_ALL);
    await u.format.menuOpen.click();
    for (const id of ['accept', 'reject', 'accept-all', 'reject-all'] as const) await expect(u.review.menuItem(id)).toHaveCount(0);
    await expect(u.format.menu).not.toContainText('No suggestions in this scene');
    await page.keyboard.press('Escape');
    await setCaret(page, 0);
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    for (const id of ['accept', 'reject', 'accept-all', 'reject-all'] as const) await expect(u.review.editorMenuItem(id)).toHaveCount(0);
  });

  test('editor menu: Reject at the caret, then Reject all in one step (one Ctrl+Z restores the rest)', async ({ page }) => {
    const u = await openAnnotated(page);
    await setCaret(page, ANNOTATED_BODY.indexOf('{--loose') + 5);
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    const reject = u.review.editorMenuItem('reject');
    await expect(reject).not.toHaveAttribute('aria-disabled', 'true');
    await reject.focus();
    await page.keyboard.press('Enter');
    const one = ANNOTATED_BODY.replace('{--loose --}', 'loose ');
    await onDisk(page, one);
    expect(await cmDoc(page)).toBe(one);

    await setCaret(page, 0);
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    const all = u.review.editorMenuItem('reject-all');
    await expect(all).not.toHaveAttribute('aria-disabled', 'true');
    await all.focus();
    await page.keyboard.press('Enter');
    await onDisk(page, REJECT_ALL);
    expect(await cmDoc(page)).toBe(REJECT_ALL);
    await setCaret(page, 0);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page), 'one undo gives the two left back').toBe(one);
  });
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], locale: 'id' } } });

  test('the bar says Terima / Tolak and works', async ({ page }) => {
    const u = await openAnnotated(page);
    await clickIn(page, 'dozens');
    await expect(u.review.suggestionBar).toBeVisible();
    await expect(u.review.suggestionAccept).toHaveAccessibleName(/Terima/);
    await expect(u.review.suggestionReject).toHaveAccessibleName(/Tolak/);
    await u.review.suggestionAccept.click();
    await onDisk(page, ANNOTATED_BODY.replace('{~~hundreds~>dozens~~}', 'dozens'));
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe (${scheme})`, () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } }, colorScheme: scheme });

    test('the bar, the editor menu (review items only where they apply), the Format menu', async ({ page }) => {
      const u = await openAnnotated(page);
      await clickIn(page, 'dozens');
      await expect(u.review.suggestionBar).toBeVisible();
      await settledBar(page);
      expect(await axe(page), 'bar').toEqual([]);
      await setCaret(page, 0);
      await page.keyboard.press('Shift+F10');
      await expect(u.format.editorMenu).toBeVisible();
      await expect(u.review.editorMenuItem('accept')).toHaveCount(0);
      await expect(u.review.editorMenuItem('accept-all')).toBeVisible();
      expect(await axe(page), 'editor menu').toEqual([]);
      await page.keyboard.press('Escape');
      await u.format.menuOpen.click();
      await expect(u.format.menu).toBeVisible();
      expect(await axe(page), 'Format menu').toEqual([]);
    });
  });
}
