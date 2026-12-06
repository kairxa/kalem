import type { Page } from '@playwright/test';

import { LANTERNS_BODY } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { appCalls, diffLines, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { cmDoc, cmSelection, createScene, openSample, openScene, openWriting, setCaret, setFormattingMarks, setParagraphStyle, ui } from '../helpers/ui';

const CH1 = 'Chapter 1: The Last Ferry';

async function newScene(page: Page, title: string) {
  const u = await openSample(page);
  await createScene(page, title);
  await expect(u.sceneTitle).toHaveText(title);
  await u.editor.click();
  await expect(u.editor).toBeFocused();
  return u;
}

async function onDisk(page: Page, title: string, body: string) {
  await expect.poll(() => mock.body(page, title), { timeout: 6_000, message: `the body of ${title} on disk` }).toBe(body);
}

async function sceneWith(page: Page, title: string, body: string) {
  const u = await openSample(page);
  await mock.externalAdd(page, CH1, title, body);
  await expect(u.node(title)).toBeVisible();
  await openScene(page, title);
  return u;
}

const PRESS = { delay: 15 };

test.describe('Enter and Shift+Enter (P1 #1)', () => {
  test('Enter writes the blank line itself; mid-paragraph and at the end of the doc', async ({ page }) => {
    await newScene(page, 'Paragraphs');
    await page.keyboard.type('First paragraph', PRESS);
    await page.keyboard.press('Enter');
    expect(await cmDoc(page)).toBe('First paragraph\n\n');
    await page.keyboard.type('Second paragraph', PRESS);
    await onDisk(page, 'Paragraphs', 'First paragraph\n\nSecond paragraph');
    await setCaret(page, 'First paragraph\n\nSecond'.length);
    await page.keyboard.press('Enter');
    expect(await cmDoc(page)).toBe('First paragraph\n\nSecond\n\n paragraph');
    expect((await cmSelection(page)).from).toBe('First paragraph\n\nSecond\n\n'.length);
    await onDisk(page, 'Paragraphs', 'First paragraph\n\nSecond\n\n paragraph');
  });

  test('each Enter is one undo step that gives back the exact bytes', async ({ page }) => {
    await newScene(page, 'Undo Enter');
    await page.keyboard.type('One two', PRESS);
    await page.waitForTimeout(600);
    await setCaret(page, 3);
    await page.keyboard.press('Enter');
    expect(await cmDoc(page)).toBe('One\n\n two');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe('One two');
    await page.keyboard.press('Shift+Enter');
    expect(await cmDoc(page)).toBe('One\\\n two');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe('One two');
    await onDisk(page, 'Undo Enter', 'One two');
  });

  test('Shift+Enter writes a backslash hard break', async ({ page }) => {
    await newScene(page, 'Hard Break');
    await page.keyboard.type('line one', PRESS);
    await page.keyboard.press('Shift+Enter');
    await page.keyboard.type('line two', PRESS);
    expect(await cmDoc(page)).toBe('line one\\\nline two');
    await onDisk(page, 'Hard Break', 'line one\\\nline two');
  });

  test('Markdown keeps its own Enter: lists continue and end, quotes continue, headings start a paragraph, code gets \\n', async ({ page }) => {
    await newScene(page, 'Markdown Enter');
    await page.keyboard.type('# Title', PRESS);
    await page.keyboard.press('Enter');
    expect(await cmDoc(page)).toBe('# Title\n\n');
    await page.keyboard.type('- a', PRESS);
    await page.keyboard.press('Enter');
    expect(await cmDoc(page)).toBe('# Title\n\n- a\n- ');
    await page.keyboard.type('b', PRESS);
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    expect(await cmDoc(page)).toBe('# Title\n\n- a\n- b\n');
    await page.keyboard.press('Enter');
    await page.keyboard.type('1. x', PRESS);
    await page.keyboard.press('Enter');
    expect(await cmDoc(page)).toBe('# Title\n\n- a\n- b\n\n1. x\n2. ');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await page.keyboard.type('> q', PRESS);
    await page.keyboard.press('Enter');
    expect((await cmDoc(page)).endsWith('> q\n> ')).toBe(true);
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await page.keyboard.type('```', PRESS);
    await page.keyboard.press('Shift+Enter');
    await page.keyboard.type('  code', PRESS);
    await page.keyboard.press('Enter');
    const doc = await cmDoc(page);
    expect(doc.endsWith('```\n  code\n  ')).toBe(true);
    await onDisk(page, 'Markdown Enter', doc);
  });

  test('a CRLF doc gets \\r\\n\\r\\n and \\\\\\r\\n', async ({ page }) => {
    const body = 'Crlf one\r\n\r\nCrlf two\r\n';
    const u = await sceneWith(page, 'Crlf Scene', body);
    await u.line('Crlf one').click();
    await setCaret(page, 'Crlf one'.length);
    await page.keyboard.press('Enter');
    await page.keyboard.type('mid', PRESS);
    await page.keyboard.press('Shift+Enter');
    await page.keyboard.type('next', PRESS);
    const want = 'Crlf one\r\n\r\nmid\\\r\nnext\r\n\r\nCrlf two\r\n';
    expect(await cmDoc(page)).toBe(want);
    await onDisk(page, 'Crlf Scene', want);
  });

  test('pasted text goes in as it is', async ({ page }) => {
    await newScene(page, 'Pasted');
    await page.keyboard.type('x', PRESS);
    await page.evaluate(() => {
      const dt = new DataTransfer();
      dt.setData('text/plain', 'a\nb\n\n\nc');
      document.querySelector('[data-testid="editor-host"] .cm-content')!.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
    });
    expect(await cmDoc(page)).toBe('xa\nb\n\n\nc');
    await onDisk(page, 'Pasted', 'xa\nb\n\n\nc');
  });
});

async function caretBox(page: Page) {
  return page.evaluate(
    () =>
      new Promise<{ top: number; left: number; height: number }>((done) =>
        requestAnimationFrame(() =>
          requestAnimationFrame(() => {
            const r = document.querySelector('[data-testid="editor-host"] .cm-cursor-primary')!.getBoundingClientRect();
            done({ top: r.top, left: r.left, height: r.height });
          }),
        ),
      ),
  );
}

const lineTop = async (page: Page, text: string) => (await ui(page).line(text).boundingBox())!.y;

test.describe('moving around a separator (P1 #2)', () => {
  const BODY = 'Alpha paragraph here.\n\nBeta paragraph there.\n';
  const A_END = 'Alpha paragraph here.'.length;
  const B_START = A_END + 2;

  test('ArrowRight/Left and ArrowDown/Up cross it in one press; Shift+arrows extend across it', async ({ page }) => {
    await sceneWith(page, 'Arrows', BODY);
    await setCaret(page, A_END);
    await page.keyboard.press('ArrowRight');
    expect((await cmSelection(page)).from).toBe(B_START);
    await page.keyboard.press('ArrowLeft');
    expect((await cmSelection(page)).from).toBe(A_END);
    await setCaret(page, 5);
    await page.keyboard.press('ArrowDown');
    let at = (await cmSelection(page)).from;
    expect(at).toBeGreaterThanOrEqual(B_START);
    expect(at).toBeLessThanOrEqual(BODY.length - 1);
    await page.keyboard.press('ArrowUp');
    at = (await cmSelection(page)).from;
    expect(at).toBeLessThanOrEqual(A_END);
    await setCaret(page, A_END);
    await page.keyboard.press('Shift+ArrowRight');
    expect(await cmSelection(page)).toEqual({ from: A_END, to: B_START, text: '\n\n' });
    await setCaret(page, B_START);
    await page.keyboard.press('Shift+ArrowLeft');
    expect(await cmSelection(page)).toEqual({ from: A_END, to: B_START, text: '\n\n' });
  });

  test('a click in the gap goes to the nearer paragraph edge', async ({ page }) => {
    const u = await sceneWith(page, 'Gap Click', BODY);
    await setCaret(page, 0);
    await setParagraphStyle(page, 'spaced');
    const gap = (await u.paraGaps.first().boundingBox())!;
    expect(gap.height).toBeGreaterThan(4);
    await page.mouse.click(gap.x + 40, gap.y + 1);
    expect((await cmSelection(page)).from).toBe(A_END);
    await setCaret(page, 0);
    const again = (await u.paraGaps.first().boundingBox())!;
    await page.mouse.click(again.x + 40, again.y + again.height - 1);
    expect((await cmSelection(page)).from).toBe(B_START);
  });

  test('book: the empty paragraph at the end keeps its place and indent while the caret is away', async ({ page }) => {
    const u = await newScene(page, 'Trailing Paragraph');
    await setParagraphStyle(page, 'book');
    await u.editor.click();
    await page.keyboard.type('One sentence here.', PRESS);
    await page.keyboard.press('Enter');
    const empty = await caretBox(page);
    const end = 'One sentence here.\n\n'.length;
    expect((await cmSelection(page)).from).toBe(end);
    await u.line('One sentence').dblclick({ position: { x: 20, y: 8 } });
    expect((await cmSelection(page)).to).toBeGreaterThan((await cmSelection(page)).from);
    await u.line('One sentence').click({ button: 'right', position: { x: 20, y: 8 } });
    const menu = (await page.getByTestId('editor-menu').boundingBox())!;
    const x = menu.x + menu.width + 40;
    expect(x).toBeLessThan((await u.editor.boundingBox())!.x + (await u.editor.boundingBox())!.width);
    await page.mouse.click(x, empty.top + empty.height / 2);
    await expect(page.getByTestId('editor-menu')).toBeHidden();
    expect(await cmDoc(page)).toBe('One sentence here.\n\n');
    expect((await cmSelection(page)).from).toBe(end);
    const back = await caretBox(page);
    expect(Math.abs(back.left - empty.left)).toBeLessThanOrEqual(1);
    expect(Math.abs(back.top - empty.top)).toBeLessThanOrEqual(1);
  });

  for (const style of ['book', 'spaced'] as const) {
    test(`${style}: Enter at a paragraph start opens a visible empty line above, caret in it; Backspace gives the bytes back`, async ({ page }) => {
      await sceneWith(page, `Open Above ${style}`, BODY);
      await setParagraphStyle(page, style);
      await setCaret(page, B_START);
      const top = await lineTop(page, 'Beta paragraph');
      const caret = await caretBox(page);
      await page.keyboard.press('Enter');
      expect(await cmDoc(page)).toBe('Alpha paragraph here.\n\n\n\nBeta paragraph there.\n');
      expect((await cmSelection(page)).from).toBe(B_START);
      const lh = parseFloat(await page.locator('[data-testid="editor-host"] .cm-content').evaluate((e) => getComputedStyle(e).lineHeight));
      expect(await lineTop(page, 'Beta paragraph')).toBeGreaterThan(top + 0.9 * lh);
      const now = await caretBox(page);
      expect(now.top).toBeGreaterThan(caret.top - 1);
      expect(now.top).toBeLessThan(top + 2 * lh);
      await page.keyboard.press('Backspace');
      expect(await cmDoc(page)).toBe(BODY);
      await onDisk(page, `Open Above ${style}`, BODY);
    });

    test(`${style}: from Enter to the first letter the caret line moves neither up nor sideways`, async ({ page }) => {
      await sceneWith(page, `Steady ${style}`, BODY);
      await setParagraphStyle(page, style);
      for (const at of [BODY.length - 1, A_END]) {
        await setCaret(page, at);
        await page.keyboard.press('Enter');
        const empty = await caretBox(page);
        await page.keyboard.type('N', PRESS);
        const typed = await caretBox(page);
        expect(Math.abs(typed.top - empty.top), `top after Enter at ${at}`).toBeLessThanOrEqual(1);
        expect(typed.left - empty.left, `left after Enter at ${at}`).toBeGreaterThan(4);
        expect(typed.left - empty.left, `left after Enter at ${at}`).toBeLessThan(20);
        await page.keyboard.press('Control+z');
        await page.keyboard.press('Control+z');
        expect(await cmDoc(page)).toBe(BODY);
      }
    });
  }

  test('Backspace next to a run of blank lines trims it to one, then joins', async ({ page }) => {
    const RUN = 'Alpha paragraph here.\n\n\n\nBeta paragraph there.\n';
    await sceneWith(page, 'Trim Run', RUN);
    await setCaret(page, RUN.indexOf('Beta'));
    await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe(BODY);
    await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe('Alpha paragraph here.Beta paragraph there.\n');
  });

  test('Backspace at a paragraph start / Delete at its end removes the whole separator, one undo step', async ({ page }) => {
    await sceneWith(page, 'Join', BODY);
    await setCaret(page, B_START);
    await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe('Alpha paragraph here.Beta paragraph there.\n');
    expect((await cmSelection(page)).from).toBe(A_END);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(BODY);
    await setCaret(page, A_END);
    await page.keyboard.press('Delete');
    expect(await cmDoc(page)).toBe('Alpha paragraph here.Beta paragraph there.\n');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(BODY);
  });
});

async function display(page: Page) {
  return page.evaluate(() => {
    const host = document.querySelector('[data-testid="editor-host"]')!;
    const lines = [...host.querySelectorAll<HTMLElement>('.cm-line')];
    const content = host.querySelector<HTMLElement>('.cm-content')!;
    const cs = getComputedStyle(content);
    const fontSize = parseFloat(cs.fontSize);
    const lineHeight = parseFloat(cs.lineHeight);
    return {
      fontSize,
      lineHeight,
      gaps: lines.filter((l) => l.classList.contains('cm-para-gap')).map((l) => l.getBoundingClientRect().height),
      lines: lines.map((l) => ({
        text: l.textContent ?? '',
        gap: l.classList.contains('cm-para-gap'),
        block: l.dataset.gap === 'block',
        indent: l.classList.contains('cm-para-indent'),
        textIndent: parseFloat(getComputedStyle(l).textIndent) || 0,
        height: l.getBoundingClientRect().height,
      })),
    };
  });
}

test.describe('display (P1 #3)', () => {
  test.use({ viewport: { width: 1280, height: 820 } });

  test('spaced: gaps 0.25–0.75 of a line, no indents', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await setParagraphStyle(page, 'spaced');
    await setCaret(page, 0);
    await expect(ui(page).cmEditor).toHaveAttribute('data-paragraphs', 'spaced');
    const d = await display(page);
    expect(d.gaps.length).toBe(LANTERNS_BODY.split('\n\n').length - 1);
    for (const h of d.gaps) {
      expect(h).toBeGreaterThanOrEqual(0.25 * d.lineHeight);
      expect(h).toBeLessThanOrEqual(0.75 * d.lineHeight);
    }
    expect(d.lines.filter((l) => l.indent || l.textIndent > 0)).toEqual([]);
  });

  test.describe('at the widest line spacing', () => {
    test.use({ mockConfig: { settings: { editorLeading: 2.1, paragraphStyle: 'spaced' } } });
    test('spaced gaps stay 0.25–0.75 of a line at 2.10', async ({ page }) => {
      await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await setCaret(page, 0);
      await expect(ui(page).cmEditor).toHaveAttribute('data-paragraphs', 'spaced');
      const d = await display(page);
      expect(d.lineHeight / d.fontSize).toBeCloseTo(2.1, 2);
      expect(d.gaps.length).toBeGreaterThan(0);
      for (const h of d.gaps) {
        expect(h).toBeGreaterThanOrEqual(0.25 * d.lineHeight);
        expect(h).toBeLessThanOrEqual(0.75 * d.lineHeight);
      }
    });
  });

  test('book: gaps ≤ 2 px between paragraphs, 1.6em first-line indent only on a paragraph after a paragraph', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await setParagraphStyle(page, 'spaced');
    await setParagraphStyle(page, 'book');
    await setCaret(page, 0);
    const d = await display(page);
    const gapLines = d.lines.filter((l) => l.gap);
    expect(gapLines.length).toBeGreaterThan(4);
    const flush = gapLines.filter((l) => !l.block);
    expect(flush).toHaveLength(1);
    for (const l of flush) expect(l.height).toBeLessThanOrEqual(2);
    for (const l of gapLines.filter((x) => x.block)) {
      expect(l.height).toBeGreaterThanOrEqual(0.25 * d.lineHeight);
      expect(l.height).toBeLessThanOrEqual(0.75 * d.lineHeight);
    }
    const indented = d.lines.filter((l) => l.indent);
    expect(indented.map((l) => l.text.slice(0, 20))).toEqual(['Mara counted the lan']);
    expect(indented[0].textIndent).toBeCloseTo(1.6 * d.fontSize, 0);
    for (const l of d.lines.filter((x) => !x.indent)) expect(l.textIndent).toBe(0);
    await openScene(page, 'Platform at Dusk');
    await setCaret(page, 0);
    const p = await display(page);
    const firstText = p.lines.find((l) => !l.gap)!;
    expect(firstText.text.startsWith('Rain drummed')).toBe(true);
    expect(firstText.indent).toBe(false);
    expect(p.lines.find((l) => l.text.startsWith('The last ferry'))!.indent).toBe(true);
  });

  test('a separator holding the caret is a normal line; the hard break\'s \\ hides unless the caret is at it', async ({ page }) => {
    const u = await sceneWith(page, 'Breaks', 'First line\\\nsecond line\n\nNext paragraph.\n');
    await setFormattingMarks(page, 'active-line');
    await setCaret(page, 'First line\\\nsecond line\n\nNext'.length);
    await expect(u.line('First line')).not.toContainText('\\');
    await setCaret(page, 3);
    await expect(u.line('First line')).not.toContainText('\\');
    await setCaret(page, 'First line\\'.length);
    await expect(u.line('First line').locator('.cm-md-mark')).toHaveText('\\');
    await setCaret(page, 'First line\\\nsecond line'.length);
    await page.keyboard.press('Enter');
    const d = await display(page);
    const active = d.lines.find((l) => l.text === '' && !l.gap);
    expect(active).toBeTruthy();
    expect(active!.height).toBeGreaterThanOrEqual(d.lineHeight - 1);
  });

  test('switching the style in Settings is live in every open scene, with no IPC', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await openScene(page, 'Platform at Dusk');
    await expect(u.cmEditor).toHaveAttribute('data-paragraphs', 'book');
    await openWriting(page);
    await waitForIpc(page, 'fonts_list');
    const mark = await ipcMark(page);
    await u.paragraphStyle('spaced').check();
    await expect(u.cmEditor).toHaveAttribute('data-paragraphs', 'spaced');
    await page.keyboard.press('Escape');
    expect((await appCalls(page, mark)).map((e) => e.cmd)).toEqual([]);
    expect((await mock.store(page)).paragraphStyle).toBe('spaced');
    await openScene(page, 'Lanterns on the Water');
    await expect(u.cmEditor).toHaveAttribute('data-paragraphs', 'spaced');
    expect((await display(page)).lines.some((l) => l.indent)).toBe(false);
  });
});

test.describe('files are never normalised (P1 #4)', () => {
  const ODD = 'Line one of a paragraph\r\nline two of it\r\n\r\n\r\n\r\nAfter three blanks.  \r\ntrailing-space break\r\n\r\n# Heading\r\nText under it.\r\n';

  test('opening, moving around and closing leave every byte; one typed character changes one line', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalAdd(page, CH1, 'Odd Paragraphs', ODD);
    await expect(u.node('Odd Paragraphs')).toBeVisible();
    const before = await mock.disk(page);
    const path = Object.keys(before).find((p) => p.endsWith('/Odd Paragraphs.md'))!;
    expect(before[path].endsWith(ODD)).toBe(true);
    const mark = await ipcMark(page);
    await openScene(page, 'Odd Paragraphs');
    expect(await cmDoc(page)).toBe(ODD);
    expect(await mock.disk(page)).toEqual(before);
    await u.editor.click();
    for (const k of ['Control+Home', 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowRight', 'End', 'ArrowDown', 'ArrowLeft']) await page.keyboard.press(k);
    for (const style of ['spaced', 'book'] as const) await setParagraphStyle(page, style);
    await openScene(page, 'Platform at Dusk');
    await openScene(page, 'Odd Paragraphs');
    await page.waitForTimeout(1500);
    expect((await mock.disk(page))[path]).toBe(before[path]);
    expect((await appCalls(page, mark)).filter((e) => e.cmd === 'doc_write')).toEqual([]);
    await u.line('After three blanks').click();
    await setCaret(page, ODD.replace(/\r\n/g, '\n').indexOf('After') + 5);
    await page.keyboard.type('!', PRESS);
    await waitForIpc(page, 'doc_write', { since: mark });
    const after = (await mock.disk(page))[path];
    const d = diffLines(before[path], after);
    expect(d.removed).toEqual(['After three blanks.  \r']);
    expect(d.added).toEqual(['After! three blanks.  \r']);
  });
});
