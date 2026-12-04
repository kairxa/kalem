import type { Page } from '@playwright/test';

import { ANNOTATED_BODY } from '../../src/dev/mock-annotated';
import { expect, test } from '../fixtures';
import { expectSameColour, parseColour, resolveColour } from '../helpers/colour';
import { mock } from '../helpers/ipc';
import {
  caretStops,
  caretX,
  cmDoc,
  cmSelection,
  frames,
  lineShown,
  openAnnotated,
  openSample,
  pointOfText,
  sceneWith,
  setCaret,
  ui,
} from '../helpers/ui';

const MARKS = ['{++', '++}', '{--', '--}', '{~~', '~>', '~~}', '{==', '==}', '{>>', '<<}', '[^1]', '[^1]:'];

test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

const MODES = ['active-line', 'never'] as const;

for (const mode of MODES) {
  test.describe(`no mark characters visible (${mode})`, () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], formattingMarks: mode } } });

    test('off the caret line none of the dialect\'s marks is in any line, and the text is untouched', async ({ page }) => {
      await openAnnotated(page);
      await setCaret(page, 0);
      await frames(page, 2);
      const shown = await lineShown(page);
      expect(shown.filter((l) => /[{}~=]|\[\^/.test(l.doc)).length, 'annotated lines rendered').toBeGreaterThanOrEqual(5);
      for (const l of shown) {
        for (const m of MARKS) expect(l.shown, `"${l.doc.slice(0, 40)}…" shows ${m}`).not.toContain(m);
      }
      const text = shown.map((l) => l.shown).join('\n');
      expect(text).toContain('dozens');
      expect(text).toContain('a colour that was not quite orange');
      expect(await cmDoc(page)).toBe(ANNOTATED_BODY);
      await expect(ui(page).review.footnoteRef).toHaveText('1');
      await expect(ui(page).review.criticMarks).toHaveCount(0);
    });

    test('at a suggestion: its marks show in active-line mode (only its own, U10), never in `never` mode', async ({ page }) => {
      const u = await openAnnotated(page);
      const at = ANNOTATED_BODY.indexOf('hundreds') + 2;
      await setCaret(page, at);
      await frames(page, 2);
      const line = u.line('Paper lanterns').first();
      if (mode === 'active-line') {
        await expect(line).toContainText('{~~hundreds~>dozens~~}');
        expect(await line.locator('.cm-critic-mark').count()).toBe(3);
        await expect(line).not.toContainText('{--');
      } else {
        for (const m of MARKS) await expect(line).not.toContainText(m);
        await expect(line.locator('.cm-critic-mark')).toHaveCount(0);
      }
      expect(await cmDoc(page)).toBe(ANNOTATED_BODY);
    });

    test('the footnote reference is the superscript unless the caret is at it, then source in active-line mode only', async ({ page }) => {
      const u = await openAnnotated(page);
      await setCaret(page, ANNOTATED_BODY.indexOf('[^1]') - 1);
      await frames(page, 2);
      const line = u.line('Tokio says the last ferry').first();
      if (mode === 'active-line') {
        await expect(line).toContainText('eighty-nine[^1],');
        await expect(line.locator('sup.cm-footnote-ref')).toHaveCount(0);
      } else {
        await expect(line.locator('sup.cm-footnote-ref')).toHaveText('1');
        await expect(line).not.toContainText('[^1]');
      }
    });
  });
}

test.describe('#5 never mode: marks are units', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });
  const BODY = 'x {++ab++} y\n\na {==b==}{>>c<<} d\n\nz[^1] w\n\n[^1]: n\n';
  const L2 = BODY.indexOf('a {==');
  const L3 = BODY.indexOf('z[^1]');

  async function start(page: Page, body = BODY) {
    await openSample(page);
    await sceneWith(page, 'Marks', body);
    await expect(ui(page).review.criticMarks).toHaveCount(0);
  }

  async function walk(page: Page, from: number, dir: 'right' | 'left', heads: number[], base: number) {
    await setCaret(page, base + from);
    await frames(page, 2);
    let prev = await caretX(page);
    const got = await caretStops(page, dir, heads.length);
    expect(got.map((s) => s.head - base), `${dir} from ${from}`).toEqual(heads);
    for (const s of got) {
      expect(s.x, 'the caret is drawn').not.toBeNaN();
      expect(s.x, `caret x changes on every press (${dir})`).not.toBe(prev);
      prev = s.x;
    }
  }

  test('ArrowRight / ArrowLeft over an insertion stop at 0, 1, 2, 6, 7, 11, 12 and 12, 11, 10, 6, 5, 1, 0', async ({ page }) => {
    await start(page);
    await walk(page, 0, 'right', [1, 2, 6, 7, 11, 12], 0);
    await walk(page, 12, 'left', [11, 10, 6, 5, 1, 0], 0);
  });

  test('over a highlight with a comment: 0, 1, 2, 6, 17, 18 and 18, 17, 16, 5, 1, 0 (the closing mark and the hidden comment are one stop)', async ({ page }) => {
    await start(page);
    await walk(page, 0, 'right', [1, 2, 6, 17, 18], L2);
    await walk(page, 18, 'left', [17, 16, 5, 1, 0], L2);
  });

  test('a footnote reference is one stop', async ({ page }) => {
    await start(page);
    await setCaret(page, L3 + 1);
    await frames(page, 2);
    const x0 = await caretX(page);
    const [stop] = await caretStops(page, 'right', 1);
    expect(stop.head - L3).toBe(5);
    expect(stop.x).toBeGreaterThan(x0);
    const [back] = await caretStops(page, 'left', 1);
    expect(back.head - L3).toBe(1);
  });

  test('Backspace after the reference deletes it and its definition in one step; one Ctrl+Z restores both', async ({ page }) => {
    await start(page);
    await setCaret(page, L3 + 5);
    await page.keyboard.press('Backspace');
    const after = 'x {++ab++} y\n\na {==b==}{>>c<<} d\n\nz w\n';
    expect(await cmDoc(page)).toBe(after);
    await expect.poll(() => mock.body(page, 'Marks'), { timeout: 6_000 }).toBe(after);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(BODY);
  });

  test('Backspace at an insertion\'s end deletes its last letter; emptying it removes the marks', async ({ page }) => {
    await start(page);
    await setCaret(page, 7);
    await page.keyboard.press('Backspace');
    expect((await cmDoc(page)).startsWith('x {++a++} y\n')).toBe(true);
    await page.keyboard.press('Backspace');
    const doc = await cmDoc(page);
    expect(doc).toBe(BODY.replace('{++ab++}', ''));
    await expect.poll(() => mock.body(page, 'Marks'), { timeout: 6_000 }).toBe(doc);
  });

  test('Backspace after a hidden comment steps over it and deletes the highlighted letter; the comment stays', async ({ page }) => {
    await start(page);
    await setCaret(page, L2 + 16);
    await page.keyboard.press('Backspace');
    const doc = await cmDoc(page);
    expect(doc).toContain('a {>>c<<} d\n');
    expect(doc).not.toContain('{====}');
    await expect.poll(() => mock.body(page, 'Marks'), { timeout: 6_000 }).toBe(doc);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(BODY);
  });

  test('End then Space on a line ending in a suggestion, reference, point comment or comment: no mark shows, nothing breaks', async ({ page }) => {
    const ENDS = 'one {++ab++}\n\ntwo {--cd--}\n\nthree {~~o~>n~~}\n\nfour[^1]\n\nfive {>>p<<}\n\nsix {==hl==}{>>c<<}\n\nseven {==plain==}\n\n[^1]: n\n';
    await start(page, ENDS);
    const TOKENS = ['{++', '++}', '{--', '--}', '{~~', '~>', '~~}', '{==', '==}', '{>>', '<<}', '[^1]'];
    const count = (doc: string) => TOKENS.map((t) => doc.split(t).length - 1);
    for (const head of ['one', 'two', 'three', 'four', 'five', 'six', 'seven']) {
      const lineStart = ENDS.indexOf(`${head}`);
      const line = ENDS.slice(lineStart, ENDS.indexOf('\n', lineStart));
      await setCaret(page, lineStart + 1);
      await page.keyboard.press('End');
      await page.keyboard.press('Space');
      const doc = await cmDoc(page);
      const at = (await cmSelection(page)).from - 1;
      expect(doc.slice(at, at + 1), `${head}: a space typed`).toBe(' ');
      expect(doc.slice(0, at) + doc.slice(at + 1), `${head}: only the space was added`).toBe(ENDS);
      expect(count(doc), `${head}: every mark whole`).toEqual(count(ENDS));
      const shown = (await lineShown(page)).find((l) => l.doc.startsWith(head))!.shown;
      for (const m of MARKS) expect(shown, `${head}: shows ${m}`).not.toContain(m);
      if (head === 'six') {
        expect(doc.slice(lineStart, doc.indexOf('\n', lineStart)), 'after the comment').toBe(`${line} `);
        await expect.poll(() => mock.body(page, 'Marks'), { timeout: 6_000 }).toBe(doc);
      }
      expect(doc.slice(lineStart, doc.indexOf('\n', lineStart)), `${head}: at the line end`).toBe(`${line} `);
      await page.keyboard.press('Control+z');
      expect(await cmDoc(page)).toBe(ENDS);
    }
  });
});

const styleOf = (page: Page, selector: string) =>
  page.evaluate((sel) => {
    const el = document.querySelector(sel)!;
    const cs = getComputedStyle(el);
    return {
      color: cs.color,
      backgroundColor: cs.backgroundColor,
      textDecorationLine: cs.textDecorationLine,
      textDecorationColor: cs.textDecorationColor,
      textDecorationThickness: cs.textDecorationThickness,
      borderBottomColor: cs.borderBottomColor,
      borderBottomWidth: cs.borderBottomWidth,
      boxShadow: cs.boxShadow,
      fontSize: cs.fontSize,
      verticalAlign: cs.verticalAlign,
    };
  }, selector);

const toRgba = parseColour;
const sameColour = expectSameColour;

test.describe('#6 the look in the page comes from the tokens', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });

  for (const scheme of ['dark', 'light'] as const) {
    test.describe(scheme, () => {
      test.use({ colorScheme: scheme });

      test('insertion: --ins-bg ground and a 1 px --ins-line underline; the new side of a substitution too', async ({ page }) => {
        await openAnnotated(page);
        await setCaret(page, 0);
        for (const sel of ['.cm-critic-ins', '.cm-critic-new']) {
          const s = await styleOf(page, `.cm-content ${sel}`);
          sameColour(toRgba(s.backgroundColor), await resolveColour(page, 'var(--ins-bg)'), `${sel} background`);
          const line = await resolveColour(page, 'var(--ins-line)');
          const decor = s.textDecorationLine.includes('underline') ? toRgba(s.textDecorationColor) : null;
          const border = s.borderBottomWidth === '1px' ? toRgba(s.borderBottomColor) : null;
          const edge = decor ?? border;
          expect(edge, `${sel} has a 1 px underline (text-decoration or border)`).not.toBeNull();
          sameColour(edge!, line, `${sel} underline`);
          if (decor) expect(s.textDecorationThickness, `${sel} underline thickness`).toMatch(/^(1px|auto|from-font)$/);
        }
      });

      test('deletion and the old side: --del-ink with a line through', async ({ page }) => {
        await openAnnotated(page);
        await setCaret(page, 0);
        for (const sel of ['.cm-critic-del', '.cm-critic-old']) {
          const s = await styleOf(page, `.cm-content ${sel}`);
          sameColour(toRgba(s.color), await resolveColour(page, 'var(--del-ink)'), `${sel} colour`);
          expect(s.textDecorationLine, `${sel} line`).toContain('line-through');
        }
      });

      test('highlight: shu at 12 % with a 75 % shu underline, 24 % when hovered', async ({ page }) => {
        await openAnnotated(page);
        await setCaret(page, 0);
        const hl = '.cm-content .cm-critic-highlight';
        const s = await styleOf(page, hl);
        sameColour(toRgba(s.backgroundColor), await resolveColour(page, 'color-mix(in srgb, var(--shu) 12%, transparent)'), 'highlight ground');
        const edge = s.textDecorationLine.includes('underline') ? toRgba(s.textDecorationColor) : toRgba(s.borderBottomColor);
        sameColour(edge, await resolveColour(page, 'color-mix(in srgb, var(--shu) 75%, transparent)'), 'highlight underline');
        const p = await pointOfText(page, 'not quite orange');
        await page.mouse.move(p.x, p.y);
        await expect(page.locator(`${hl}.hot`)).toBeVisible();
        const hot = await styleOf(page, `${hl}.hot`);
        sameColour(toRgba(hot.backgroundColor), await resolveColour(page, 'color-mix(in srgb, var(--shu) 24%, transparent)'), 'hot highlight ground');
      });

      test('footnote reference: --akari, 12 px sans, raised; 20 % akari ground when hot', async ({ page }) => {
        await openAnnotated(page);
        await setCaret(page, 0);
        const sel = '.cm-content sup.cm-footnote-ref';
        const s = await styleOf(page, sel);
        sameColour(toRgba(s.color), await resolveColour(page, 'var(--akari)'), 'reference colour');
        expect(s.fontSize).toBe('12px');
        expect(s.verticalAlign).not.toBe('baseline');
        await page.locator(sel).hover();
        await expect(page.locator(`${sel}.hot`)).toBeVisible();
        const hot = await styleOf(page, `${sel}.hot`);
        sameColour(toRgba(hot.backgroundColor), await resolveColour(page, 'color-mix(in srgb, var(--akari) 20%, transparent)'), 'hot reference ground');
      });
    });
  }

  test('clicking the word "colour" inside the highlight puts the caret in it', async ({ page }) => {
    await openAnnotated(page);
    const at = ANNOTATED_BODY.indexOf('colour');
    const p = await pointOfText(page, 'colour');
    await page.mouse.click(p.x, p.y);
    const sel = await cmSelection(page);
    expect(sel.from).toBe(sel.to);
    expect(sel.from).toBeGreaterThanOrEqual(at);
    expect(sel.from).toBeLessThanOrEqual(at + 'colour'.length);
  });

  test('focus mode: the marks recede with the page (.cm-focus-dim wins): every annotation in a dimmed line in --ink-dim, the grounds gone', async ({ page }) => {
    await openAnnotated(page);
    await setCaret(page, 0);
    await page.keyboard.press('Control+.');
    await expect(page.locator('.cm-focus-dim').first()).toBeVisible();
    await page.waitForTimeout(400);
    const dim = await resolveColour(page, 'var(--ink-dim)');
    const spans = await page.evaluate(() =>
      [...document.querySelectorAll('.cm-line.cm-focus-dim')].flatMap((l) =>
        [...l.querySelectorAll('.cm-critic-ins, .cm-critic-new, .cm-critic-del, .cm-critic-old, .cm-critic-highlight, sup.cm-footnote-ref, .cm-footnote-num')].map((s) => {
          const cs = getComputedStyle(s);
          return { cls: s.className, text: (s.textContent ?? '').slice(0, 20), color: cs.color, ground: cs.backgroundColor, line: cs.borderBottomColor };
        }),
      ),
    );
    const kinds = new Set(spans.map((s) => s.cls.match(/cm-critic-\w+|cm-footnote-\w+/)![0]));
    for (const k of ['cm-critic-ins', 'cm-critic-new', 'cm-critic-del', 'cm-critic-old', 'cm-critic-highlight', 'cm-footnote-ref', 'cm-footnote-num']) expect(kinds.has(k), `a dimmed ${k}`).toBe(true);
    for (const s of spans) {
      sameColour(toRgba(s.color), dim, `${s.cls} "${s.text}" ink`);
      if (/cm-critic-(ins|new|highlight)/.test(s.cls)) {
        expect(toRgba(s.ground)[3], `${s.cls} "${s.text}" ground`).toBe(0);
        if (/highlight/.test(s.cls)) expect(toRgba(s.line)[3], `${s.cls} "${s.text}" underline`).toBe(0);
      }
    }
  });
});
