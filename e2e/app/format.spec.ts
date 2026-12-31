import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { startProbe, stopProbe } from '../helpers/frameStrip';
import { appCalls, callsSince, diffLines, diskFile, ipcMark, mock, timers } from '../helpers/ipc';
import {
  bubbleBox,
  caretX,
  cmDoc,
  cmSelection,
  countDispatches,
  createScene,
  dispatches,
  frames,
  lineShown,
  openNames,
  openSample,
  openScene,
  openSettings,
  openWriting,
  pointOfText,
  sceneWith,
  selectByDrag,
  selectByShiftArrows,
  selectionRects,
  setCaret,
  setFormattingMarks,
  settled,
  showView,
  ui,
} from '../helpers/ui';

const RAIN = 'Rain drummed on the roof.';
const TITLE = 'Fmt';
const PRESS = { delay: 15 };

test.use({ mockConfig: { settings: { hintsSeen: ['bubble'] } } });

async function open(page: Page, body = RAIN, title = TITLE) {
  await openSample(page);
  return sceneWith(page, title, body);
}

async function onDisk(page: Page, body: string, title = TITLE) {
  await expect.poll(() => mock.body(page, title), { timeout: 6_000, message: `the body of ${title} on disk` }).toBe(body);
}

async function selectDrummed(page: Page) {
  await setCaret(page, 5);
  await selectByShiftArrows(page, 7);
  expect((await cmSelection(page)).text).toBe('drummed');
}

async function armShowTimer(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as { __show: { last: number; shown: number } };
    w.__show = { last: 0, shown: 0 };
    for (const ev of ['keydown', 'pointerup']) {
      window.addEventListener(ev, () => ((w.__show.last = performance.now()), (w.__show.shown = 0)), true);
    }
    const tick = () => {
      const b = document.querySelector('[data-testid="format-bubble"]') as HTMLElement | null;
      if (b?.checkVisibility() && !w.__show.shown) w.__show.shown = performance.now();
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
}

async function showDelay(page: Page): Promise<number> {
  return page.evaluate(() => {
    const w = window as unknown as { __show: { last: number; shown: number } };
    return w.__show.shown - w.__show.last;
  });
}

async function settledBubble(page: Page) {
  let last = '';
  let same = 0;
  for (let i = 0; i < 40 && same < 3; i++) {
    await frames(page, 1);
    const b = await bubbleBox(page);
    const key = JSON.stringify(b);
    same = b && key === last ? same + 1 : 0;
    last = key;
  }
  const box = await bubbleBox(page);
  if (!box) throw new Error('the bubble is not drawn');
  return box;
}

const KEYS: { name: string; keys: string[]; on: string; caret: boolean }[] = [
  { name: 'bold', keys: ['Control+b'], on: 'Rain **drummed** on the roof.', caret: true },
  { name: 'italic', keys: ['Control+i'], on: 'Rain *drummed* on the roof.', caret: true },
  { name: 'strikethrough', keys: ['Control+Shift+x'], on: 'Rain ~~drummed~~ on the roof.', caret: true },
  { name: 'heading 1', keys: ['Control+Alt+1'], on: '# Rain drummed on the roof.', caret: false },
  { name: 'heading 2', keys: ['Control+Alt+2'], on: '## Rain drummed on the roof.', caret: false },
  { name: 'heading 3', keys: ['Control+Alt+3'], on: '### Rain drummed on the roof.', caret: false },
  { name: 'quote (Ctrl+Shift+Period)', keys: ['Control+Shift+Period'], on: '> Rain drummed on the roof.', caret: false },
  { name: 'quote (Ctrl+Shift+>)', keys: ['Control+Shift+>'], on: '> Rain drummed on the roof.', caret: false },
];

test.describe('shortcuts (#2)', () => {
  for (const k of KEYS) {
    test(`${k.name} on a selection: exact bytes, again gives the original back`, async ({ page }) => {
      await open(page);
      await selectDrummed(page);
      await page.keyboard.press(k.keys[0]);
      expect(await cmDoc(page)).toBe(k.on);
      await onDisk(page, k.on);
      await page.keyboard.press(k.keys[0]);
      expect(await cmDoc(page)).toBe(RAIN);
      await onDisk(page, RAIN);
    });

    test(`${k.name}: one Ctrl+Z gives the exact bytes back`, async ({ page }) => {
      await open(page);
      await selectDrummed(page);
      await page.keyboard.press(k.keys[0]);
      expect(await cmDoc(page)).toBe(k.on);
      await page.keyboard.press('Control+z');
      expect(await cmDoc(page)).toBe(RAIN);
      await onDisk(page, RAIN);
    });

    if (k.caret) {
      test(`${k.name} with the caret inside a word formats that word`, async ({ page }) => {
        await open(page);
        await setCaret(page, 8);
        await page.keyboard.press(k.keys[0]);
        expect(await cmDoc(page)).toBe(k.on);
        await onDisk(page, k.on);
        await page.keyboard.press(k.keys[0]);
        expect(await cmDoc(page)).toBe(RAIN);
        await onDisk(page, RAIN);
      });
    }
  }

  test('Ctrl+K opens the link field on the selection; a URL typed key by key + Enter writes the link', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    await page.keyboard.press('Control+k');
    await expect(u.format.linkPopover).toBeVisible();
    await expect(u.format.linkUrl).toBeFocused();
    await page.keyboard.type('example.com', PRESS);
    await page.keyboard.press('Enter');
    await expect(u.format.linkPopover).toBeHidden();
    await expect(u.editor).toBeFocused();
    expect(await cmDoc(page)).toBe('Rain [drummed](https://example.com) on the roof.');
    await onDisk(page, 'Rain [drummed](https://example.com) on the roof.');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(RAIN);
  });

  test('Ctrl+Alt+1 never switches views; Ctrl+1 from a board still does', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    await page.keyboard.press('Control+Alt+1');
    await expect(u.app).toHaveAttribute('data-view', 'write');
    expect(await cmDoc(page)).toBe('# Rain drummed on the roof.');
    await showView(page, 'corkboard');
    await expect(u.app).toHaveAttribute('data-view', 'corkboard');
    await page.keyboard.press('Control+1');
    await expect(u.app).toHaveAttribute('data-view', 'write');
  });

  test('NEG: two separate transactions need two Ctrl+Z, so the one-undo checks above can see a split command', async ({ page }) => {
    await open(page);
    await setCaret(page, 5, 12);
    await page.evaluate(() => {
      const el = document.querySelector('[data-testid="editor-host"] .cm-content') as HTMLElement & { cmTile?: { root?: { view?: { dispatch(s: unknown): void } } } };
      const view = el.cmTile!.root!.view!;
      view.dispatch({ changes: { from: 12, insert: '**' }, userEvent: 'input.type' });
      view.dispatch({ changes: { from: 5, insert: '**' }, userEvent: 'input.type' });
    });
    expect(await cmDoc(page)).toBe('Rain **drummed** on the roof.');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).not.toBe(RAIN);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(RAIN);
  });

  test('empty doc: Ctrl+B writes nothing until a letter is typed; typing gives **hi**', async ({ page }) => {
    const u = await openSample(page);
    await createScene(page, 'Empty one');
    await expect(u.sceneTitle).toHaveText('Empty one');
    await u.editor.click();
    await expect(u.editor).toBeFocused();
    await page.keyboard.press('Control+b');
    expect(await cmDoc(page)).toBe('');
    await page.keyboard.type('hi', PRESS);
    expect(await cmDoc(page)).toBe('**hi**');
    await onDisk(page, '**hi**', 'Empty one');
  });

  test('CRLF: every line break stays \\r\\n and exactly one line changes', async ({ page }) => {
    const body = 'One two three\r\n\r\nFour five\r\n';
    await open(page, body, 'Crlf');
    const before = (await diskFile(page, '/Crlf.md'))!;
    await setCaret(page, 4, 7);
    expect((await cmSelection(page)).text).toBe('two');
    await page.keyboard.press('Control+b');
    await onDisk(page, 'One **two** three\r\n\r\nFour five\r\n', 'Crlf');
    const after = (await diskFile(page, '/Crlf.md'))!;
    expect(diffLines(before, after)).toEqual({ removed: ['One two three\r'], added: ['One **two** three\r'] });
  });

  test('Ctrl+B then Ctrl+Z before the autosave: the file ends byte-identical', async ({ page }) => {
    await open(page);
    await selectDrummed(page);
    await timers.hold(page, 'editor.autosave');
    const mark = await ipcMark(page);
    await page.keyboard.press('Control+b');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(RAIN);
    await timers.flush(page, 'editor.autosave');
    await expect(ui(page).saveState).toHaveAttribute('data-state', 'saved');
    expect(await timers.pending(page, 'editor.autosave')).toBe(0);
    expect(await mock.body(page, TITLE)).toBe(RAIN);
    for (const w of await callsSince(page, 'doc_write', mark)) expect((w.args as { body: string }).body).toBe(RAIN);
  });

  test.skip('IME: Ctrl+B during a composition does nothing', async () => {
  });
});

test.describe('formatting marks setting (#3)', () => {
  test('Never show marks by default (#20); Show marks where I’m editing applies at once to the mounted editor and cached states, persists, and needs no IPC', async ({ page }) => {
    const u = await open(page);
    await expect(u.format.editor).toHaveAttribute('data-marks', 'never');
    await openWriting(page);
    await expect(u.format.marksRadio('never')).toBeChecked();
    await expect(u.format.marksRadio('active-line')).not.toBeChecked();
    const mark = await ipcMark(page);
    await u.format.marksRadio('active-line').check();
    await expect(u.format.editor).toHaveAttribute('data-marks', 'active-line');
    expect(await appCalls(page, mark)).toEqual([]);
    await expect.poll(async () => (await mock.store(page)).formattingMarks).toBe('active-line');
    await page.keyboard.press('Escape');
    await openScene(page, 'Cap Pos');
    await expect(u.format.editor).toHaveAttribute('data-marks', 'active-line');
    await openScene(page, TITLE);
    await expect(u.format.editor).toHaveAttribute('data-marks', 'active-line');
    await page.reload();
    await u.recent('Kapal Lentera').click();
    await openScene(page, 'Cap Pos');
    await expect(u.format.editor).toHaveAttribute('data-marks', 'active-line');
    await openWriting(page);
    await expect(u.format.marksRadio('active-line')).toBeChecked();
    await u.format.marksRadio('never').check();
    await expect(u.format.editor).toHaveAttribute('data-marks', 'never');
    await expect.poll(async () => (await mock.store(page)).formattingMarks).toBe('never');
  });

  test('the caret line hides its markup in never mode and shows it in active-line mode', async ({ page }) => {
    await open(page, 'A line with **strong** text.');
    await setFormattingMarks(page, 'active-line');
    await setCaret(page, 15);
    const line = async () => (await lineShown(page)).find((l) => l.doc.includes('strong'))!;
    expect((await line()).shown).toContain('**strong**');
    await setFormattingMarks(page, 'never');
    await setCaret(page, 15);
    const never = await line();
    expect(never.shown).not.toContain('*');
    expect(never.shown).toBe('A line with strong text.');
    expect(never.doc).toBe('A line with **strong** text.');
  });
});

test.describe('never mode: arrows step over marks (#5)', () => {
  const BOLD = 'x **bold** y';

  test('ArrowRight stops at 0,1,2,5,6,7,8,11,12 and ArrowLeft back; the caret moves on every press', async ({ page }) => {
    await open(page, BOLD);
    await setFormattingMarks(page, 'never');
    await setCaret(page, 0);
    const drawnX = async () => {
      await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
      return caretX(page);
    };
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    let start = await drawnX();
    for (let tries = 0; tries < 20; tries++) {
      const again = await drawnX();
      if (again === start) break;
      start = again;
    }
    const froms = [(await cmSelection(page)).from];
    const xs = [start];
    for (let i = 0; i < 8; i++) {
      await page.keyboard.press('ArrowRight');
      froms.push((await cmSelection(page)).from);
      xs.push(await drawnX());
    }
    expect(froms).toEqual([0, 1, 2, 5, 6, 7, 8, 11, 12]);
    for (let i = 1; i < xs.length; i++) expect(xs[i], `ArrowRight #${i} moved the caret on screen`).toBeGreaterThan(xs[i - 1]);
    const back = [];
    const backX = [xs[xs.length - 1]];
    for (let i = 0; i < 8; i++) {
      await page.keyboard.press('ArrowLeft');
      back.push((await cmSelection(page)).from);
      backX.push(await drawnX());
    }
    expect(back).toEqual([11, 10, 7, 6, 5, 4, 1, 0]);
    for (let i = 1; i < backX.length; i++) expect(backX[i], `ArrowLeft #${i} moved the caret on screen`).toBeLessThan(backX[i - 1]);
  });

  test('NEG: in active-line mode the same presses stop at every offset, so the test measures the never-mode stepping', async ({ page }) => {
    await open(page, BOLD);
    await setFormattingMarks(page, 'active-line');
    await setCaret(page, 0);
    const froms = [];
    for (let i = 0; i < 8; i++) {
      await page.keyboard.press('ArrowRight');
      froms.push((await cmSelection(page)).from);
    }
    expect(froms).toEqual([1, 2, 3, 4, 5, 6, 7, 8]);
  });

  test('typing at a stop outside the marks is plain text, inside them formatted text; each is one undo', async ({ page }) => {
    await open(page, BOLD);
    await setFormattingMarks(page, 'never');
    await setCaret(page, 0);
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowRight');
    await page.keyboard.type('Z', PRESS);
    expect(await cmDoc(page)).toBe('x Z**bold** y');
    await onDisk(page, 'x Z**bold** y');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(BOLD);
    await setCaret(page, 0);
    for (let i = 0; i < 6; i++) await page.keyboard.press('ArrowRight');
    expect((await cmSelection(page)).from).toBe(8);
    await page.keyboard.type('Z', PRESS);
    expect(await cmDoc(page)).toBe('x **boldZ** y');
    await onDisk(page, 'x **boldZ** y');
  });

  test('a heading prefix is never right of the caret: Home stops after it, typing writes into the heading, Backspace removes the prefix in one press', async ({ page }) => {
    await open(page, '# Title');
    await setFormattingMarks(page, 'never');
    await setCaret(page, 7);
    await page.keyboard.press('Home');
    expect((await cmSelection(page)).from).toBe(2);
    await page.keyboard.type('A', PRESS);
    expect(await cmDoc(page)).toBe('# ATitle');
    await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe('# Title');
    await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe('Title');
    await onDisk(page, 'Title');
  });

  const ENDS: { body: string; end: string; home?: string }[] = [
    { body: 'x **bold**', end: 'x **bold**Q' },
    { body: 'x *it*', end: 'x *it*Q' },
    { body: 'x ~~gone~~', end: 'x ~~gone~~Q' },
    { body: 'x {++ins++}', end: 'x {++ins++}Q' },
    { body: 'x {==plain==}', end: 'x {==plain==}Q' },
    { body: '**bold** y', end: '**bold** yQ', home: 'Q**bold** y' },
    { body: '# **Title** y', end: '# **Title** yQ', home: '# Q**Title** y' },
    { body: '{++ins++} y', end: '{++ins++} yQ', home: 'Q{++ins++} y' },
  ];
  test('End past hidden closing marks and Home before hidden opening marks: what is typed is plain text, nothing shows', async ({ page }) => {
    await open(page, ENDS[0].body);
    await setFormattingMarks(page, 'never');
    for (const c of ENDS) {
      await page.evaluate((body) => {
        const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: { state: { doc: { length: number } }; dispatch(s: unknown): void } } } }) | null;
        const view = el!.cmTile!.root!.view!;
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: body } });
      }, c.body);
      const mid = c.body.search(/[a-z]{2}/) + 1;
      await setCaret(page, mid);
      await page.keyboard.press('End');
      expect((await cmSelection(page)).from, `${c.body}: End`).toBe(c.body.length);
      await page.keyboard.type('Q', PRESS);
      expect(await cmDoc(page), `${c.body}: typed after End`).toBe(c.end);
      const line = (await lineShown(page)).find((l) => l.doc === c.end)!;
      expect(line.shown, `${c.body}: no mark shows`).not.toMatch(/\*|~~|\{|\}|#/);
      await page.keyboard.press('Control+z');
      expect(await cmDoc(page)).toBe(c.body);
      if (!c.home) continue;
      await setCaret(page, mid);
      await page.keyboard.press('Home');
      await page.keyboard.type('Q', PRESS);
      expect(await cmDoc(page), `${c.body}: typed after Home`).toBe(c.home);
      await page.keyboard.press('Control+z');
    }
  });

  test('Shift+Right from before the marks selects the visible letter with its marks, never a lone *', async ({ page }) => {
    await open(page, BOLD);
    await setFormattingMarks(page, 'never');
    await setCaret(page, 2);
    await page.keyboard.press('Shift+ArrowRight');
    const sel = await cmSelection(page);
    expect(['**b', 'b']).toContain(sel.text);
    expect(sel.text).not.toMatch(/^\*$|^\*\*?$/);
  });
});

test.describe('never mode: deleting never breaks a mark (#6)', () => {
  const BOLD = 'x **bold** y';
  const pairs = (body: string) => body.split(/\n\n/).every((p) => (p.match(/\*\*/g) ?? []).length % 2 === 0);

  async function never(page: Page, body: string, at: number | [number, number]) {
    await open(page, body);
    await setFormattingMarks(page, 'never');
    await (Array.isArray(at) ? setCaret(page, at[0], at[1]) : setCaret(page, at));
  }

  test('Backspace after a bold word deletes its last letter; the empty pair goes with the last one', async ({ page }) => {
    await never(page, BOLD, 10);
    await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe('x **bol** y');
    await onDisk(page, 'x **bol** y');
    for (let i = 0; i < 3; i++) await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe('x  y');
    await onDisk(page, 'x  y');
  });

  test('Delete mirrors it from before the word', async ({ page }) => {
    await never(page, BOLD, 2);
    await page.keyboard.press('Delete');
    expect(await cmDoc(page)).toBe('x **old** y');
    await onDisk(page, 'x **old** y');
  });

  test('Ctrl+Backspace deletes the visible word with its pair', async ({ page }) => {
    await never(page, BOLD, 10);
    await page.keyboard.press('Control+Backspace');
    expect(await cmDoc(page)).toBe('x  y');
    await onDisk(page, 'x  y');
  });

  test('a heading moved by cut and paste stays a heading, and no empty heading stays behind', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await never(page, '## A heading\n\nNext line.', 5);
    await page.keyboard.press('Control+Home');
    await page.keyboard.press('Shift+End');
    expect((await cmSelection(page)).text).toBe('A heading');
    await page.keyboard.press('Control+x');
    expect(await cmDoc(page)).toBe('\n\nNext line.');
    await page.keyboard.press('Control+End');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Control+v');
    await onDisk(page, '\n\nNext line.\n\n## A heading');
  });

  test('Backspace at the start of the line after a hard break (Shift+Enter) leaves no backslash', async ({ page }) => {
    await never(page, 'x', 1);
    await page.keyboard.type('one', PRESS);
    await page.keyboard.press('Shift+Enter');
    await page.keyboard.type('two', PRESS);
    await onDisk(page, 'xone\\\ntwo');
    await page.keyboard.press('Home');
    await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe('xonetwo');
    await onDisk(page, 'xonetwo');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe('xone\\\ntwo');
  });

  test('NEG: in active-line mode Backspace after the closing marks deletes a *', async ({ page }) => {
    await open(page, BOLD);
    await setFormattingMarks(page, 'active-line');
    await setCaret(page, 10);
    await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe('x **bold* y');
  });

  const CASES: { name: string; body: string; sel: [number, number]; type?: string; paste?: string; expected?: string; visible?: string }[] = [
    { name: 'inside a span', body: BOLD, sel: [5, 7], type: 'Q', expected: 'x **bQd** y' },
    { name: 'a whole span (the pair goes with the text)', body: BOLD, sel: [2, 10], type: 'Q', expected: 'x Q y' },
    { name: 'pasted over a selection inside a span', body: BOLD, sel: [5, 7], paste: 'P', expected: 'x **bPd** y' },
    { name: 'deleted inside a span', body: BOLD, sel: [5, 7], type: 'Backspace', expected: 'x **bd** y' },
    { name: 'a link text partly selected keeps ](url)', body: 'a [text](https://a.b) z', sel: [4, 6], type: 'Q', expected: 'a [tQt](https://a.b) z' },
    { name: 'from a heading line start keeps "# "', body: '# Title', sel: [0, 4], type: 'Q', expected: '# Qtle' },
    { name: 'from a quote line start keeps "> "', body: '> quoted text', sel: [0, 5], type: 'Q', expected: '> Qted text' },
    { name: 'inside-out (ends past the closing marks)', body: BOLD, sel: [6, 11], type: 'Q', visible: 'x boQy' },
    { name: 'outside-in (starts before the opening marks)', body: BOLD, sel: [1, 6], type: 'Q', visible: 'xQld y' },
    { name: 'across two spans', body: 'a **b** c *d* e', sel: [4, 12], type: 'Q', visible: 'a Q e' },
    { name: 'across two paragraphs', body: 'one **two**\n\n**three** four', sel: [8, 17], type: 'Q', visible: 'one twQree four' },
  ];
  for (const c of CASES) {
    test(`over a selection: ${c.name}`, async ({ page, context }) => {
      await never(page, c.body, c.sel);
      if (c.paste) {
        await context.grantPermissions(['clipboard-read', 'clipboard-write']);
        await page.evaluate((t) => navigator.clipboard.writeText(t), c.paste);
        await setCaret(page, c.sel[0], c.sel[1]);
      }
      if (c.paste) await page.keyboard.press('Control+v');
      else if (c.type === 'Backspace') await page.keyboard.press('Backspace');
      else await page.keyboard.type(c.type!, PRESS);
      const doc = await cmDoc(page);
      if (c.expected !== undefined) expect(doc).toBe(c.expected);
      await onDisk(page, doc);
      expect(pairs(doc), `the ** in "${doc}" still pair up`).toBe(true);
      if (c.visible !== undefined) {
        expect(doc.replace(/\*+/g, ''), 'the visible text').toBe(c.visible);
      }
      await page.keyboard.press('Control+z');
      expect(await cmDoc(page)).toBe(c.body);
    });
  }
});

test.describe('selection bubble: when it shows (#8)', () => {
  const LONG = `${RAIN} Mara checked the timetable again.\n\n${Array.from({ length: 40 }, (_, i) => `Paragraph ${i + 1} of a scene long enough to scroll.`).join('\n\n')}`;

  test('never while the mouse button is down; visible within 300 ms of the release, centred over the first line', async ({ page }) => {
    const u = await open(page);
    await startProbe(page, `!!document.querySelector('[data-testid=format-bubble]')?.checkVisibility()`);
    await selectByDrag(page, 'drummed on the', 0, { release: false });
    await frames(page, 6);
    await expect(u.format.bubble).toBeHidden();
    const during = await stopProbe<boolean>(page);
    expect(during.length, 'frames sampled while the button was down').toBeGreaterThanOrEqual(3);
    expect(during.every((v) => v === false)).toBe(true);
    await armShowTimer(page);
    await page.mouse.up();
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    expect(await showDelay(page), 'ms from the release to the bubble').toBeLessThanOrEqual(300);
    await expect(u.format.bubble).toHaveAttribute('role', 'toolbar');
    const bubble = await settledBubble(page);
    const sel = await selectionRects(page);
    expect(Math.abs(bubble.centreX - sel.centreX)).toBeLessThanOrEqual(16);
    expect(bubble.bottom).toBeGreaterThanOrEqual(sel.first.top - 12);
    expect(bubble.bottom).toBeLessThanOrEqual(sel.first.top - 6);
    const width = await page.evaluate(() => innerWidth);
    expect(bubble.left).toBeGreaterThanOrEqual(8);
    expect(bubble.right).toBeLessThanOrEqual(width - 8);
  });

  test('a real double-click and Shift+arrows show it too', async ({ page }) => {
    const u = await open(page);
    const at = await pointOfText(page, 'drummed');
    await armShowTimer(page);
    await page.mouse.dblclick(at.x, at.y);
    expect((await cmSelection(page)).text).toBe('drummed');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    expect(await showDelay(page), 'ms from the double-click to the bubble').toBeLessThanOrEqual(300);
    await page.mouse.click(at.x + 200, at.y + 80);
    await expect(u.format.bubble).toBeHidden();
    await setCaret(page, 5);
    await armShowTimer(page);
    await selectByShiftArrows(page, 5);
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    expect(await showDelay(page), 'ms from the last Shift+Arrow to the bubble').toBeLessThanOrEqual(300);
  });

  test('with no room above (under the title bar) it sits 6–12 px below the last selected line', async ({ page }) => {
    const u = await open(page, LONG);
    await page.evaluate(() => {
      const scroller = document.querySelector('[data-testid="write-view"] .scroller') as HTMLElement;
      const line = document.querySelector('[data-testid="editor-host"] .cm-line') as HTMLElement;
      scroller.scrollTop += line.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 2;
    });
    await selectByDrag(page, 'drummed on the');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    const bubble = await settledBubble(page);
    const sel = await selectionRects(page);
    expect(bubble.top).toBeGreaterThanOrEqual(sel.last.bottom + 6);
    expect(bubble.top).toBeLessThanOrEqual(sel.last.bottom + 12);
  });

  test('it follows the selection when the desk scrolls (within 2 px)', async ({ page }) => {
    const u = await open(page, LONG);
    await page.evaluate(() => {
      const scroller = document.querySelector('[data-testid="write-view"] .scroller') as HTMLElement;
      const line = [...document.querySelectorAll('[data-testid="editor-host"] .cm-line')].find((l) => l.textContent?.startsWith('Paragraph 12 '))!;
      scroller.scrollTop += line.getBoundingClientRect().top - 450;
    });
    await frames(page, 3);
    await selectByDrag(page, 'Paragraph 12 of a scene');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    const b0 = await settledBubble(page);
    const s0 = await selectionRects(page);
    await page.evaluate(() => {
      (document.querySelector('[data-testid="write-view"] .scroller') as HTMLElement).scrollTop += 120;
    });
    await frames(page, 4);
    const b1 = await settledBubble(page);
    const s1 = await selectionRects(page);
    const moved = s1.first.top - s0.first.top;
    expect(moved).toBeLessThan(-100);
    expect(Math.abs(b1.top - b0.top - moved)).toBeLessThanOrEqual(2);
  });

  const HIDES: { name: string; act: (page: Page) => Promise<void> }[] = [
    { name: 'a click elsewhere', act: async (page) => {
        const [x, y] = await clickAway(page);
        await page.mouse.click(x, y);
      } },
    { name: 'an arrow key', act: async (page) => page.keyboard.press('ArrowRight') },
    { name: 'typing (the selection is replaced)', act: async (page) => page.keyboard.type('x', PRESS) },
    { name: 'Ctrl+2 (a view switch)', act: async (page) => page.keyboard.press('Control+2') },
    { name: 'a scene switch', act: async (page) => ui(page).node('Cap Pos').click() },
    { name: 'the editor losing focus to the synopsis', act: async (page) => ui(page).inspectorSynopsis.click() },
  ];
  for (const h of HIDES) {
    test(`it hides on ${h.name}`, async ({ page }) => {
      const u = await open(page);
      await selectByDrag(page, 'drummed on the');
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      await h.act(page);
      await expect(u.format.bubble).toBeHidden();
    });
  }

  test('Esc only hides it in focus mode: focus mode and the selection stay', async ({ page }) => {
    const u = await open(page);
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await settled(page);
    await frames(page, 4);
    await selectByDrag(page, 'drummed on the');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    const before = await cmSelection(page);
    await page.keyboard.press('Escape');
    await expect(u.format.bubble).toBeHidden();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    expect(await cmSelection(page)).toEqual(before);
  });

  test('it never shows for a selection in the synopsis (the editor keeps a selection meanwhile)', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await u.inspectorSynopsis.click();
    await expect(u.inspectorSynopsis).toBeFocused();
    await expect(u.format.bubble).toBeHidden();
    expect((await cmSelection(page)).text, 'the editor still holds its selection').toBe('drummed');
    await page.keyboard.type('A short synopsis', PRESS);
    await page.keyboard.press('Control+a');
    await startProbe(page, `!!document.querySelector('[data-testid=format-bubble]')?.checkVisibility()`);
    await page.waitForTimeout(450);
    const seen = await stopProbe<boolean>(page);
    expect(seen.length).toBeGreaterThanOrEqual(10);
    expect(seen.every((v) => v === false)).toBe(true);
  });

  test('it hides while its selection is scrolled out of the desk, and comes back when it scrolls back', async ({ page }) => {
    const u = await open(page, LONG);
    const at = await pointOfText(page, 'drummed');
    await page.mouse.dblclick(at.x, at.y);
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    const scroll = (by: number) =>
      page.evaluate((d) => {
        (document.querySelector('[data-testid="write-view"] .scroller') as HTMLElement).scrollTop += d;
      }, by);
    await scroll(500);
    await frames(page, 4);
    expect((await selectionRects(page)).last.bottom, 'the selection is above the desk').toBeLessThan(40);
    await expect(u.format.bubble).toBeHidden();
    expect((await cmSelection(page)).text).toBe('drummed');
    await scroll(-500);
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    const bubble = await settledBubble(page);
    const sel = await selectionRects(page);
    expect(Math.abs(bubble.centreX - sel.centreX)).toBeLessThanOrEqual(16);
  });

  test('showing it and following a scroll read layout at most once per frame, in the editor\'s measure phase', async ({ page }) => {
    const u = await open(page, LONG);
    await page.evaluate(() => {
      const scroller = document.querySelector('[data-testid="write-view"] .scroller') as HTMLElement;
      const line = [...document.querySelectorAll('[data-testid="editor-host"] .cm-line')].find((l) => l.textContent?.startsWith('Paragraph 12 '))!;
      scroller.scrollTop += line.getBoundingClientRect().top - 450;
    });
    await frames(page, 3);
    await page.evaluate(() => {
      type V = { coordsAtPos: (...a: unknown[]) => unknown; updateState: number };
      const el = document.querySelector('[data-testid="editor-host"] .cm-content') as HTMLElement & { cmTile?: { root?: { view?: V } } };
      const view = el.cmTile!.root!.view!;
      const w = window as unknown as { __reads: { frame: number; what: string; inMeasure: boolean }[] };
      w.__reads = [];
      const fromBubble = () => /FormatBubble/.test(new Error().stack ?? '');
      const orig = view.coordsAtPos.bind(view);
      view.coordsAtPos = (...a: unknown[]) => {
        if (fromBubble()) w.__reads.push({ frame: Number(document.timeline.currentTime), what: 'coords', inMeasure: view.updateState === 1 });
        return orig(...a);
      };
      const gbcr = Element.prototype.getBoundingClientRect;
      Element.prototype.getBoundingClientRect = function (this: Element) {
        if (fromBubble()) w.__reads.push({ frame: Number(document.timeline.currentTime), what: 'rect', inMeasure: view.updateState === 1 });
        return gbcr.call(this);
      };
    });
    await selectByDrag(page, 'Paragraph 12 of a scene');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    for (let i = 0; i < 10; i++) {
      await page.evaluate(() => {
        (document.querySelector('[data-testid="write-view"] .scroller') as HTMLElement).scrollTop += 8;
      });
      await frames(page, 1);
    }
    const reads = await page.evaluate(() => (window as unknown as { __reads: { frame: number; what: string; inMeasure: boolean }[] }).__reads);
    expect(reads.length, 'the probe sees the bubble\'s reads').toBeGreaterThan(0);
    expect(reads.filter((r) => !r.inMeasure), 'reads outside the measure phase').toEqual([]);
    const perFrame = new Map<number, number>();
    for (const r of reads) if (r.what === 'rect') perFrame.set(r.frame, (perFrame.get(r.frame) ?? 0) + 1);
    expect(perFrame.size, 'it followed the scroll').toBeGreaterThan(1);
    expect(Math.max(...perFrame.values())).toBe(1);
  });

  test('showing it makes no IPC and dispatches nothing to the editor but the selection itself; a bubble click is exactly one dispatch', async ({ page }) => {
    const u = await open(page);
    await countDispatches(page);
    const mark = await ipcMark(page);
    await selectByDrag(page, 'drummed on the');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await settledBubble(page);
    const shown = await dispatches(page);
    expect(shown.length).toBeGreaterThan(0);
    expect(shown.filter((d) => d.changes)).toEqual([]);
    expect(await appCalls(page, mark)).toEqual([]);
    await countDispatches(page);
    await u.format.btn('bold').click();
    await expect(u.format.btn('bold')).toHaveAttribute('aria-pressed', 'true');
    const clicked = await dispatches(page);
    expect(clicked.filter((d) => d.changes)).toHaveLength(1);
    expect(clicked).toHaveLength(1);
  });
});

async function clickAway(page: Page): Promise<[number, number]> {
  const p = await pointOfText(page, 'roof');
  return [p.x + 150, p.y + 90];
}

test.describe('selection bubble: what it does (#9)', () => {
  test('Bold: the editor keeps focus and the selection, aria-pressed follows, exact bytes both ways', async ({ page }) => {
    const u = await open(page);
    await selectByDrag(page, 'drummed');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await expect(u.format.btn('bold')).toHaveAttribute('aria-pressed', 'false');
    await u.format.btn('bold').click();
    await expect(u.editor).toBeFocused();
    expect((await cmSelection(page)).text).toBe('drummed');
    await expect(u.format.btn('bold')).toHaveAttribute('aria-pressed', 'true');
    await onDisk(page, 'Rain **drummed** on the roof.');
    await u.format.btn('bold').click();
    await expect(u.format.btn('bold')).toHaveAttribute('aria-pressed', 'false');
    expect((await cmSelection(page)).text).toBe('drummed');
    await onDisk(page, RAIN);
  });

  test('Italic, Heading (none → 2 → normal) and Quote', async ({ page }) => {
    const u = await open(page);
    await selectByDrag(page, 'drummed');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await u.format.btn('italic').click();
    await onDisk(page, 'Rain *drummed* on the roof.');
    await u.format.btn('italic').click();
    await onDisk(page, RAIN);
    await u.format.btn('heading').click();
    await onDisk(page, '## Rain drummed on the roof.');
    await u.format.btn('heading').click();
    await onDisk(page, RAIN);
    await u.format.btn('quote').click();
    await onDisk(page, '> Rain drummed on the roof.');
    await u.format.btn('quote').click();
    await onDisk(page, RAIN);
    await expect(u.editor).toBeFocused();
  });

  test('Link: the popover under the selection, a URL typed key by key + Enter; inside the link the field holds the URL and Remove unlinks; Esc cancels', async ({ page }) => {
    const u = await open(page);
    await selectByDrag(page, 'drummed');
    await u.format.btn('link').click();
    await expect(u.format.linkPopover).toBeVisible();
    await expect(u.format.linkUrl).toBeFocused();
    const pop = (await u.format.linkPopover.boundingBox())!;
    const sel = await selectionRects(page);
    expect(pop.y).toBeGreaterThanOrEqual(sel.first.bottom - 2);
    await expect(u.format.linkRemove).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(u.format.linkPopover).toBeHidden();
    await expect(u.editor).toBeFocused();
    expect((await cmSelection(page)).text).toBe('drummed');
    expect(await cmDoc(page)).toBe(RAIN);
    await u.format.btn('link').click();
    await expect(u.format.linkUrl).toBeFocused();
    await page.keyboard.type('https://example.com/a', PRESS);
    await page.keyboard.press('Enter');
    await onDisk(page, 'Rain [drummed](https://example.com/a) on the roof.');
    const at = await pointOfText(page, 'drummed');
    await page.mouse.dblclick(at.x, at.y);
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await u.format.btn('link').click();
    await expect(u.format.linkUrl).toHaveValue('https://example.com/a');
    await u.format.linkRemove.click();
    await onDisk(page, RAIN);
    await expect(u.editor).toBeFocused();
  });

  test('the link popover keeps Tab inside it; Esc then closes it; focus taken elsewhere closes it too', async ({ page }) => {
    const u = await open(page);
    await setCaret(page, 8);
    await page.keyboard.press('Control+k');
    await expect(u.format.linkUrl).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(u.format.linkApply).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(u.format.linkUrl, 'Tab wraps to the field').toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(u.format.linkApply).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(u.format.linkPopover).toHaveCount(0);
    await expect(u.editor).toBeFocused();
    await page.keyboard.press('Control+k');
    await expect(u.format.linkUrl).toBeFocused();
    await u.format.menuOpen.focus();
    await expect(u.format.linkPopover).toHaveCount(0);
    expect(await cmDoc(page)).toBe(RAIN);
  });

  test('Codex entry opens codex-create with the selection as its name; across lines it shows the error', async ({ page }) => {
    const u = await open(page, 'One two three.\n\nFour five six.');
    await selectByDrag(page, 'two three');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await u.format.btn('codex').click();
    await expect(u.codexCreate).toBeVisible();
    await expect(u.codexCreateName).toHaveValue('two three');
    await page.keyboard.press('Escape');
    await expect(u.codexCreate).toBeHidden();
    await setCaret(page, 4);
    await selectByShiftArrows(page, 14);
    expect((await cmSelection(page)).text).toContain('\n');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await u.format.btn('codex').click();
    await expect(u.codexCreateError).toBeVisible();
  });

  test('buttons carry their shortcuts and groups', async ({ page }) => {
    const u = await open(page);
    await selectByDrag(page, 'drummed');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    for (const id of ['bold', 'italic', 'heading', 'quote', 'link']) await expect(u.format.btn(id)).toHaveAttribute('data-group', 'format');
    await expect(u.format.btn('codex')).toHaveAttribute('data-group', 'insert');
    await expect(u.format.btn('bold')).toHaveAttribute('aria-keyshortcuts', /B/);
    await expect(u.format.btn('italic')).toHaveAttribute('aria-keyshortcuts', /I/);
  });

  test('a slow disk (latency 80 ms): aria-pressed never goes stale across quick clicks', async ({ page }) => {
    const u = await open(page);
    await selectByDrag(page, 'drummed');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await mock.latency(page, 80);
    await u.format.btn('bold').click();
    await expect(u.format.btn('bold')).toHaveAttribute('aria-pressed', 'true');
    await u.format.btn('bold').click();
    await expect(u.format.btn('bold')).toHaveAttribute('aria-pressed', 'false');
    await u.format.btn('italic').click();
    await expect(u.format.btn('italic')).toHaveAttribute('aria-pressed', 'true');
    await expect(u.format.btn('bold')).toHaveAttribute('aria-pressed', 'false');
    await mock.latency(page, 0);
    await onDisk(page, 'Rain *drummed* on the roof.');
  });

  test.describe('in Indonesian', () => {
    test.use({ mockConfig: { settings: { hintsSeen: ['bubble'], locale: 'id' } } });
    test('the buttons are named Tebal, Miring, Judul, Kutipan, Tautan', async ({ page }) => {
      const u = await open(page);
      await selectByDrag(page, 'drummed');
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      for (const name of ['Tebal', 'Miring', 'Judul', 'Kutipan', 'Link']) {
        await expect(u.format.bubble.getByRole('button', { name })).toHaveCount(1);
      }
    });
  });
});

const focusedIs = (page: Page) =>
  page.evaluate(() => {
    const a = document.activeElement as HTMLElement | null;
    if (!a) return null;
    if (a.closest('.cm-content')) return 'editor';
    const id = a.getAttribute('data-testid') ?? '';
    return id.startsWith('format-') ? id.slice('format-'.length) : id || a.tagName;
  });

for (const mode of ['active-line', 'never'] as const) {
  test.describe(`selection bubble from the keyboard (${mode})`, () => {
    test.use({ mockConfig: { settings: { hintsSeen: ['bubble'], formattingMarks: mode } } });

    test('Tab goes into the bubble; arrows, Home and End move (wrapping); Esc and Shift+Tab come back with the selection unchanged', async ({ page }) => {
      const u = await open(page);
      await selectDrummed(page);
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      await expect(u.format.bubble).toHaveAttribute('aria-orientation', 'horizontal');
      await expect(u.format.bubble.locator('.acc').first()).toBeHidden();
      await page.keyboard.press('Tab');
      await expect(u.format.btn('bold')).toBeFocused();
      await expect(u.format.btn('bold')).toHaveAttribute('tabindex', '0');
      await expect(u.format.btn('italic')).toHaveAttribute('tabindex', '-1');
      await expect(u.format.btn('bold').locator('.acc')).toBeVisible();
      await expect(u.format.btn('bold').locator('.acc')).toHaveText('B');
      expect((await cmSelection(page)).text).toBe('drummed');
      await page.keyboard.press('ArrowRight');
      expect(await focusedIs(page)).toBe('italic');
      await page.keyboard.press('End');
      expect(await focusedIs(page)).toBe('footnote');
      await page.keyboard.press('ArrowRight');
      expect(await focusedIs(page)).toBe('bold');
      await page.keyboard.press('ArrowLeft');
      expect(await focusedIs(page)).toBe('footnote');
      await page.keyboard.press('Home');
      expect(await focusedIs(page)).toBe('bold');
      await page.keyboard.press('Escape');
      await expect(u.editor).toBeFocused();
      expect(await cmSelection(page)).toEqual({ from: 5, to: 12, text: 'drummed' });
      await expect(u.format.bubble, 'Esc from the bubble only gives the focus back').toBeVisible();
      await page.keyboard.press('Alt+F10');
      await expect(u.format.btn('bold')).toBeFocused();
      await page.keyboard.press('Shift+Tab');
      await expect(u.editor).toBeFocused();
      expect(await cmSelection(page)).toEqual({ from: 5, to: 12, text: 'drummed' });
      expect(await cmDoc(page)).toBe(RAIN);
    });

    test('Enter, Space and the letters run an item: the editor gets the focus and the selection back, exact bytes', async ({ page }) => {
      const u = await open(page);
      await selectDrummed(page);
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      await page.keyboard.press('Tab');
      await page.keyboard.press('Enter');
      await expect(u.editor).toBeFocused();
      expect((await cmSelection(page)).text).toBe('drummed');
      expect(await cmDoc(page)).toBe('Rain **drummed** on the roof.');
      await expect(u.format.btn('bold')).toHaveAttribute('aria-pressed', 'true');
      await page.keyboard.press('Tab');
      await page.keyboard.press('ArrowRight');
      await page.keyboard.press('Space');
      await expect(u.editor).toBeFocused();
      expect(await cmDoc(page)).toBe('Rain ***drummed*** on the roof.');
      await page.keyboard.press('Tab');
      await page.keyboard.press('b');
      await expect(u.editor).toBeFocused();
      expect(await cmDoc(page)).toBe('Rain *drummed* on the roof.');
      await page.keyboard.press('Tab');
      await page.keyboard.press('I');
      expect(await cmDoc(page)).toBe(RAIN);
      expect((await cmSelection(page)).text).toBe('drummed');
      await page.keyboard.press('Tab');
      await page.keyboard.press('h');
      expect(await cmDoc(page)).toBe('## Rain drummed on the roof.');
      await page.keyboard.press('Tab');
      await page.keyboard.press('h');
      await page.keyboard.press('Tab');
      await page.keyboard.press('q');
      expect(await cmDoc(page)).toBe('> Rain drummed on the roof.');
      await page.keyboard.press('Tab');
      await page.keyboard.press('q');
      await onDisk(page, RAIN);
      await expect(u.editor).toBeFocused();
      expect((await cmSelection(page)).text).toBe('drummed');
      await page.keyboard.press('Tab');
      expect(await focusedIs(page)).toBe('quote');
      await page.keyboard.press('z');
      await page.keyboard.press('Control+b');
      expect(await focusedIs(page)).toBe('quote');
      expect(await cmDoc(page)).toBe(RAIN);
    });

    test('l opens the link popover with its field focused; e opens the Codex create popover', async ({ page }) => {
      const u = await open(page);
      await selectDrummed(page);
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      await page.keyboard.press('Tab');
      await page.keyboard.press('l');
      await expect(u.format.linkUrl).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(u.editor).toBeFocused();
      expect((await cmSelection(page)).text).toBe('drummed');
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      await page.keyboard.press('Tab');
      await page.keyboard.press('e');
      await expect(u.codexCreate).toBeVisible();
      await expect(u.codexCreateName).toHaveValue('drummed');
      await page.keyboard.press('Escape');
      expect(await cmDoc(page)).toBe(RAIN);
    });

    test('reopening the bubble after LinkPopover Escape still succeeds when the first measure lands in the same frame', async ({ page }) => {
      type TimelineHook = {
        freeze: () => void;
        unfreeze: () => void;
        counts: () => { frozen: number; afterUnfreeze: number };
        restore: () => void;
      };
      const u = await open(page);
      await page.evaluate(() => {
        const tl = document.timeline;
        const orig = Object.getOwnPropertyDescriptor(AnimationTimeline.prototype, 'currentTime')!;
        let lastReal = Number(orig.get!.call(tl) ?? 0);
        let frozen = false;
        let unfrozen = false;
        let frozenReads = 0;
        let afterUnfreezeReads = 0;
        Object.defineProperty(tl, 'currentTime', {
          configurable: true,
          get() {
            if (frozen) {
              frozenReads += 1;
              return lastReal;
            }
            if (unfrozen) afterUnfreezeReads += 1;
            const real = Number(orig.get!.call(this) ?? 0);
            lastReal = Math.max(real, lastReal + 16);
            return lastReal;
          },
        });
        (window as unknown as { __bubbleTimeline?: TimelineHook }).__bubbleTimeline = {
          freeze: () => {
            frozen = true;
          },
          unfreeze: () => {
            frozen = false;
            unfrozen = true;
          },
          counts: () => ({ frozen: frozenReads, afterUnfreeze: afterUnfreezeReads }),
          restore: () => {
            delete (tl as unknown as Record<string, unknown>).currentTime;
          },
        };
      });
      try {
        await selectDrummed(page);
        await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
        await page.keyboard.press('Tab');
        await page.keyboard.press('l');
        await expect(u.format.linkUrl).toBeFocused();
        await page.evaluate(() => (window as unknown as { __bubbleTimeline?: TimelineHook }).__bubbleTimeline?.freeze());
        await page.keyboard.press('Escape');
        await expect(u.editor).toBeFocused();
        await expect
          .poll(() =>
            page.evaluate(() => {
              const content = document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { hasFocus?: boolean } } } } | null;
              return !!content?.cmTile?.root?.view?.hasFocus;
            }),
          )
          .toBe(true);
        await expect
          .poll(async () => (await page.evaluate(() => (window as unknown as { __bubbleTimeline?: TimelineHook }).__bubbleTimeline?.counts().frozen ?? 0)))
          .toBeGreaterThanOrEqual(2);
        await page.evaluate(
          () => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => r())))),
        );
        await expect(u.format.bubble).toBeHidden();
        await page.evaluate(() => (window as unknown as { __bubbleTimeline?: TimelineHook }).__bubbleTimeline?.unfreeze());
        await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
        const counts = await page.evaluate(() => (window as unknown as { __bubbleTimeline?: TimelineHook }).__bubbleTimeline?.counts());
        expect(counts?.afterUnfreeze).toBeGreaterThanOrEqual(1);
      } finally {
        await page.evaluate(() => (window as unknown as { __bubbleTimeline?: TimelineHook }).__bubbleTimeline?.restore());
      }
    });

    test('in the editor the letters type over the selection, and Tab with no bubble keeps its old behaviour', async ({ page }) => {
      const u = await open(page);
      await selectDrummed(page);
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      await page.keyboard.press('b');
      expect(await cmDoc(page)).toBe('Rain b on the roof.');
      await expect(u.format.bubble).toBeHidden();
      await page.keyboard.press('Tab');
      expect(await focusedIs(page)).not.toBe('bold');
      expect(await cmDoc(page)).toBe('Rain b on the roof.');
    });

    test('NEG: during an IME composition neither Tab in the editor nor a letter in the bubble is taken', async ({ page }) => {
      const u = await open(page);
      await selectDrummed(page);
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      const prevented = await page.evaluate(() => {
        const el = document.querySelector('[data-testid="editor-host"] .cm-content')!;
        const e = new KeyboardEvent('keydown', { key: 'Tab', keyCode: 229, isComposing: true, bubbles: true, cancelable: true });
        el.dispatchEvent(e);
        return e.defaultPrevented;
      });
      expect(prevented).toBe(false);
      await expect(u.editor).toBeFocused();
      await page.keyboard.press('Tab');
      const applied = await page.evaluate(() => {
        const b = document.activeElement!;
        const e = new KeyboardEvent('keydown', { key: 'b', keyCode: 229, isComposing: true, bubbles: true, cancelable: true });
        b.dispatchEvent(e);
        return e.defaultPrevented;
      });
      expect(applied).toBe(false);
      expect(await cmDoc(page)).toBe(RAIN);
      expect(await focusedIs(page)).toBe('bold');
    });

    test('an item that cannot apply is reachable but inert: its letter and Enter do nothing', async ({ page }) => {
      const u = await open(page, 'One two three.\n\nFour five six.');
      await setCaret(page, 4);
      await selectByShiftArrows(page, 14);
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      await expect(u.format.btn('comment')).toHaveAttribute('aria-disabled', 'true');
      await page.keyboard.press('Tab');
      await page.keyboard.press('c');
      expect(await focusedIs(page)).toBe('bold');
      await page.keyboard.press('End');
      await page.keyboard.press('ArrowLeft');
      expect(await focusedIs(page)).toBe('comment');
      await page.keyboard.press('Enter');
      expect(await focusedIs(page)).toBe('comment');
      expect(await cmDoc(page)).toBe('One two three.\n\nFour five six.');
    });
  });
}

test('the bubble buttons name their letter in aria-keyshortcuts, after the shortcut', async ({ page }) => {
  const u = await open(page);
  await selectDrummed(page);
  await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
  const want: Record<string, string> = { bold: 'Control+B B', italic: 'Control+I I', heading: 'Control+Alt+2 H', quote: 'Control+Shift+> Q', link: 'Control+K L', codex: 'Control+Shift+E E', comment: 'Control+Alt+M C', footnote: 'Control+Alt+F F' };
  for (const [id, keys] of Object.entries(want)) await expect(u.format.btn(id)).toHaveAttribute('aria-keyshortcuts', keys);
  await expect(u.format.bubble).toHaveAttribute('aria-describedby', /.+/);
  const desc = await page.evaluate(() => {
    const ids = document.querySelector('[data-testid="format-bubble"]')!.getAttribute('aria-describedby')!.split(' ');
    return ids.map((id) => document.getElementById(id)?.textContent ?? '').join(' ');
  });
  expect(desc).toContain('Esc');
});

test.describe('editor menu (#10)', () => {
  const ITEMS = ['bold', 'italic', 'strike', 'heading', 'quote', 'link', 'create-entry', 'comment', 'footnote', 'furigana', 'image', 'thesaurus', 'move-to-cuttings', 'copy-to-cuttings', 'split-scene', 'quote-card', 'read-aloud-from-here'];

  async function rightClickDrummed(page: Page) {
    const at = await pointOfText(page, 'drummed');
    await page.mouse.click(at.x, at.y, { button: 'right' });
    return at;
  }

  test('a right-click inside a selection opens it at the pointer with every item, its shortcut and its state', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    const at = await rightClickDrummed(page);
    await expect(u.format.editorMenu).toBeVisible();
    const box = (await u.format.editorMenu.boundingBox())!;
    expect(Math.abs(box.x - at.x)).toBeLessThanOrEqual(24);
    expect(Math.abs(box.y - at.y)).toBeLessThanOrEqual(24);
    const ids = await u.format.editorMenu.locator('[data-testid^="editor-menu-"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')!.replace('editor-menu-', '')).filter((id) => !/^heading-/.test(id)));
    expect(ids).toEqual(ITEMS);
    for (const id of ['bold', 'italic', 'strike']) {
      await expect(u.format.editorMenuItem(id)).toHaveAttribute('role', 'menuitemcheckbox');
      await expect(u.format.editorMenuItem(id)).toHaveAttribute('aria-checked', 'false');
    }
    await expect(u.format.editorMenuItem('bold')).toContainText(/Ctrl\s*\+?\s*B/i);
    await expect(u.format.editorMenuItem('italic')).toContainText(/Ctrl\s*\+?\s*I/i);
    await expect(u.format.editorMenuItem('link')).toContainText(/Ctrl\s*\+?\s*K/i);
  });

  test('Enter on Bold applies it; the editor gets its focus and selection back; the state is checked next time', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    await rightClickDrummed(page);
    await u.format.editorMenuItem('bold').focus();
    await page.keyboard.press('Enter');
    await expect(u.format.editorMenu).toBeHidden();
    await expect(u.editor).toBeFocused();
    expect((await cmSelection(page)).text).toBe('drummed');
    await onDisk(page, 'Rain **drummed** on the roof.');
    await rightClickDrummed(page);
    await expect(u.format.editorMenuItem('bold')).toHaveAttribute('aria-checked', 'true');
  });

  test('Esc closes it and gives focus back with the selection unchanged', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    await rightClickDrummed(page);
    await expect(u.format.editorMenu).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.format.editorMenu).toBeHidden();
    await expect(u.editor).toBeFocused();
    expect(await cmSelection(page)).toMatchObject({ text: 'drummed' });
    expect(await cmDoc(page)).toBe(RAIN);
  });

  test('Heading ▸ offers Heading 1/2/3/Normal text as radios; Heading 2 writes ##', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    await rightClickDrummed(page);
    await u.format.editorMenuItem('heading').click();
    for (const n of ['1', '2', '3', '0']) await expect(u.format.editorMenuItem(`heading-${n}`)).toHaveAttribute('role', 'menuitemradio');
    await expect(u.format.editorMenuItem('heading-0')).toHaveAttribute('aria-checked', 'true');
    await u.format.editorMenuItem('heading-2').click();
    await onDisk(page, '## Rain drummed on the roof.');
    await expect(u.editor).toBeFocused();
  });

  for (const key of ['Shift+F10', 'ContextMenu']) {
    test(`${key} with the caret in a word opens it under the caret and the item applies to that word`, async ({ page }) => {
      const u = await open(page);
      await setCaret(page, 8);
      await page.keyboard.press(key);
      await expect(u.format.editorMenu).toBeVisible();
      const box = (await u.format.editorMenu.boundingBox())!;
      const sel = await selectionRects(page);
      expect(Math.abs(box.x - sel.first.left)).toBeLessThanOrEqual(40);
      expect(box.y).toBeGreaterThanOrEqual(sel.first.bottom - 4);
      expect(box.y).toBeLessThanOrEqual(sel.first.bottom + 40);
      await expect(u.format.editorMenuItem('bold')).toBeFocused();
      await page.keyboard.press('ArrowDown');
      await expect(u.format.editorMenuItem('italic')).toBeFocused();
      await page.keyboard.press('Enter');
      await onDisk(page, 'Rain *drummed* on the roof.');
      await expect(u.editor).toBeFocused();
    });
  }

  test('by keys alone: arrows move and wrap, Home/End, Heading ▸ opens with ArrowRight and Heading 3 is chosen with Enter', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    await rightClickDrummed(page);
    await expect(u.format.editorMenuItem('bold')).toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect(u.format.editorMenuItem('read-aloud-from-here'), 'ArrowUp from the first wraps to the last').toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(u.format.editorMenuItem('bold')).toBeFocused();
    await page.keyboard.press('End');
    await expect(u.format.editorMenuItem('read-aloud-from-here')).toBeFocused();
    await page.keyboard.press('Home');
    for (const id of ['italic', 'strike', 'heading']) {
      await page.keyboard.press('ArrowDown');
      await expect(u.format.editorMenuItem(id)).toBeFocused();
    }
    await page.keyboard.press('ArrowRight');
    await expect(u.format.editorMenuItem('heading')).toHaveAttribute('aria-expanded', 'true');
    await expect(u.format.editorMenuItem('heading-0'), 'the checked choice (Normal text) gets the focus').toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect(u.format.editorMenuItem('heading-3')).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(u.format.editorMenu).toBeHidden();
    await onDisk(page, '### Rain drummed on the roof.');
    await expect(u.editor).toBeFocused();
  });

  test('near the window bottom it opens upwards and stays inside the window, also with Heading unfolded', async ({ page }) => {
    const LINES = Array.from({ length: 60 }, (_, i) => `Line ${i + 1} of a long scene, with a word to pick.`).join('\n\n');
    const u = await open(page, LINES);
    const height = await page.evaluate(() => innerHeight);
    await page.evaluate(async (h) => {
      const scroller = document.querySelector('[data-testid="write-view"] .scroller') as HTMLElement;
      const find = () => [...document.querySelectorAll('[data-testid="editor-host"] .cm-line')].find((l) => l.textContent?.startsWith('Line 30 '));
      for (let i = 0; i < 40 && !find(); i++) {
        scroller.scrollTop += 300;
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      }
      scroller.scrollTop += find()!.getBoundingClientRect().top - (h - 40);
    }, height);
    await frames(page, 3);
    const at = await pointOfText(page, 'pick', 29);
    expect(at.y).toBeGreaterThan(height - 80);
    await page.mouse.dblclick(at.x, at.y);
    expect((await cmSelection(page)).text).toBe('pick');
    await page.mouse.click(at.x, at.y, { button: 'right' });
    await expect(u.format.editorMenu).toBeVisible();
    const inside = async () => {
      await frames(page, 2);
      const box = (await u.format.editorMenu.boundingBox())!;
      const width = await page.evaluate(() => innerWidth);
      expect(box.y).toBeGreaterThanOrEqual(8);
      expect(box.y + box.height).toBeLessThanOrEqual(height - 8);
      expect(box.x + box.width).toBeLessThanOrEqual(width - 8);
      return box;
    };
    const box = await inside();
    expect(box.y + box.height, 'it ends at the pointer (flipped above it)').toBeLessThanOrEqual(at.y + 1);
    await u.format.editorMenuItem('heading').click();
    await expect(u.format.editorMenuItem('heading-3')).toBeVisible();
    await inside();
    await u.format.editorMenuItem('heading-3').click();
    await expect(u.format.editorMenu).toBeHidden();
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    const keyed = await inside();
    const sel = await selectionRects(page);
    expect(keyed.y + keyed.height).toBeLessThanOrEqual(sel.first.top);
  });

  test('a view or scene switch closes the editor menu and the link popover: nothing comes back on return', async ({ page }) => {
    const u = await open(page);
    await setCaret(page, 8);
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    await page.keyboard.press('Control+2');
    await expect(u.format.editorMenu).toHaveCount(0);
    await page.keyboard.press('Control+1');
    await expect(ui(page).spineRoom('write')).toHaveAttribute('aria-current', 'page');
    await frames(page, 4);
    await expect(u.format.editorMenu).toHaveCount(0);
    await setCaret(page, 8);
    await page.keyboard.press('Control+k');
    await expect(u.format.linkPopover).toBeVisible();
    await page.keyboard.press('Control+2');
    await expect(u.format.linkPopover).toHaveCount(0);
    await page.keyboard.press('Control+1');
    await frames(page, 4);
    await expect(u.format.linkPopover).toHaveCount(0);
    await setCaret(page, 8);
    await page.keyboard.press('Control+k');
    await expect(u.format.linkPopover).toBeVisible();
    await u.node('Cap Pos').click();
    await expect(u.format.linkPopover).toHaveCount(0);
  });

  test('a right-click with an empty selection keeps the webview menu: the event is not defaultPrevented, and there is no editor menu', async ({ page }) => {
    const u = await open(page);
    await page.evaluate(() => {
      window.addEventListener('contextmenu', (e) => ((window as unknown as { __ctxPrevented: boolean }).__ctxPrevented = e.defaultPrevented));
    });
    await setCaret(page, 8);
    const at = await pointOfText(page, 'drummed');
    await page.mouse.click(at.x, at.y, { button: 'right' });
    expect(await page.evaluate(() => (window as unknown as { __ctxPrevented: boolean }).__ctxPrevented)).toBe(false);
    await expect(u.format.editorMenu).toHaveCount(0);
    await page.keyboard.press('Escape');
    await selectDrummed(page);
    await page.mouse.click(at.x, at.y, { button: 'right' });
    await expect(u.format.editorMenu).toBeVisible();
    expect(await page.evaluate(() => (window as unknown as { __ctxPrevented: boolean }).__ctxPrevented)).toBe(true);
  });
});

test.describe('Format menu (#11)', () => {
  test('shows in Write with a scene; hidden on boards, History, Names, focus mode and the welcome screen; closes Settings on click', async ({ page }) => {
    const u = await open(page);
    await expect(u.format.menuOpen).toBeVisible();
    await showView(page, 'corkboard');
    await expect(u.format.menuOpen).toBeHidden();
    await showView(page, 'outliner');
    await expect(u.format.menuOpen).toBeHidden();
    await showView(page, 'history');
    await expect(u.format.menuOpen).toBeHidden();
    await showView(page, 'write');
    await expect(u.format.menuOpen).toBeVisible();
    await openNames(page);
    await expect(u.format.menuOpen).toBeHidden();
    await showView(page, 'write');
    await expect(u.format.menuOpen).toBeVisible();
    await openSettings(page);
    await expect(u.format.menuOpen).toHaveAttribute('tabindex', '-1');
    await u.format.menuOpen.click();
    await expect(u.settingsSheet).toBeHidden();
    await expect(u.format.menu).toBeVisible();
    await page.keyboard.press('Escape');
    await setCaret(page, 3);
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.format.menuOpen).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.app).not.toHaveAttribute('data-focus', 'true');
    await u.projectMenuOpen.click();
    await u.projectClose.click();
    await expect(u.welcome).toBeVisible();
    await expect(u.format.menuOpen).toBeHidden();
  });

  test('Tab reaches it, Enter opens it, arrows move; an item applies to the editor selection and gives the editor its focus back', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    await page.evaluate(() => {
      const open = document.querySelector('[data-testid="format-menu-open"]')!;
      const all = [...document.querySelectorAll<HTMLElement>('button, [href], input, select, textarea, [tabindex]')].filter(
        (el) => el.tabIndex >= 0 && !el.closest('[inert]') && el.checkVisibility() && !(el as HTMLButtonElement).disabled,
      );
      all[all.indexOf(open as HTMLElement) - 1].focus();
    });
    await page.keyboard.press('Tab');
    await expect(u.format.menuOpen).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(u.format.menu).toBeVisible();
    const ids = await u.format.menu.locator('[data-testid^="format-menu-"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')!.replace('format-menu-', '')).filter((id) => !/^heading-/.test(id)));
    expect(ids).toEqual(['bold', 'italic', 'strike', 'heading', 'quote', 'link', 'create-entry', 'comment', 'footnote', 'furigana', 'image', 'thesaurus', 'move-to-cuttings', 'copy-to-cuttings', 'split-scene']);
    await expect(u.format.menuItem('bold'), 'Enter puts focus on the first item').toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(u.format.menuItem('italic')).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(u.format.menuItem('strike')).toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect(u.format.menuItem('italic')).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(u.format.menu).toBeHidden();
    await onDisk(page, 'Rain *drummed* on the roof.');
    await expect(u.editor).toBeFocused();
    expect((await cmSelection(page)).text).toBe('drummed');
  });
});

test.describe('hints (#12)', () => {
  test.use({ mockConfig: {} });

  test('the first bubble on a device shows the hint and records it; after a reload it is not shown again', async ({ page }) => {
    const u = await open(page);
    await selectByDrag(page, 'drummed');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await expect(u.format.hint).toBeVisible();
    await expect(u.format.hint).toHaveText('Format the selected text. Right-click or Shift+F10 for more.');
    await expect.poll(async () => (await mock.store(page)).hintsSeen).toEqual(['bubble']);
    await page.reload();
    await u.recent('Kapal Lentera').click();
    await openScene(page, TITLE);
    await selectByDrag(page, 'drummed');
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await expect(u.format.hint).toHaveCount(0);
  });

  test.describe('already seen', () => {
    test.use({ mockConfig: { settings: { hintsSeen: ['bubble'] } } });
    test('hintsSeen ["bubble"] never shows the hint', async ({ page }) => {
      const u = await open(page);
      await selectByDrag(page, 'drummed');
      await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
      await expect(u.format.hint).toHaveCount(0);
    });
  });

  test('an empty synopsis says "Add a synopsis" in --ink-3; clicking it puts the caret there', async ({ page }) => {
    const u = await openSample(page);
    await createScene(page, 'Blank synopsis');
    await expect(u.sceneTitle).toHaveText('Blank synopsis');
    await expect(u.inspectorSynopsis).toHaveAttribute('placeholder', 'Add a synopsis');
    const [placeholder, ink3] = await page.evaluate(() => {
      const el = document.querySelector('[data-testid="inspector-synopsis"]')!;
      const probe = document.createElement('span');
      probe.style.color = 'var(--ink-3)';
      document.body.append(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return [getComputedStyle(el, '::placeholder').color, c];
    });
    expect(placeholder).toBe(ink3);
    await u.inspectorSynopsis.click();
    await expect(u.inspectorSynopsis).toBeFocused();
  });

  test.describe('in Indonesian', () => {
    test.use({ mockConfig: { settings: { locale: 'id' } } });
    test('the placeholder is "Tambahkan sinopsis"', async ({ page }) => {
      const u = await openSample(page);
      await createScene(page, 'Sinopsis kosong');
      await expect(u.inspectorSynopsis).toHaveAttribute('placeholder', 'Tambah sinopsis');
    });
  });
});

async function selectionClientRects(page: Page): Promise<{ top: number; bottom: number }[]> {
  return page.evaluate(() => {
    const sel = getSelection();
    if (!sel || !sel.rangeCount) return [];
    return [...sel.getRangeAt(0).getClientRects()].map((r) => ({ top: r.top, bottom: r.bottom }));
  });
}

async function box(page: Page, id: string) {
  const b = await page.getByTestId(id).boundingBox();
  if (!b) throw new Error(`${id} is not drawn`);
  return { top: b.y, bottom: b.y + b.height, left: b.x, right: b.x + b.width };
}

test.describe('the hint and the bubble (M5b #24, #25)', () => {
  test.use({ mockConfig: {} });
  const MARKER = 'Marker';

  test('with room below, the hint sits under the selection, at least 6 px clear of its last line', async ({ page }) => {
    const u = await open(page, `Rain drummed on the roof.\n\nSecond paragraph here.\n`);
    const at = await pointOfText(page, 'drummed');
    await page.mouse.dblclick(at.x, at.y);
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await expect(u.format.hint).toBeVisible();
    expect((await cmSelection(page)).text).toBe('drummed');
    await settledBubble(page);
    const rects = await selectionClientRects(page);
    expect(rects.length).toBeGreaterThan(0);
    const bottom = Math.max(...rects.map((r) => r.bottom));
    const hint = await box(page, 'format-hint');
    expect(hint.top, `hint top ${hint.top} vs selection bottom ${bottom}`).toBeGreaterThanOrEqual(bottom + 6);
  });

  test('on a line within 60 px of the bottom there is no room: the hint sits above the bubble', async ({ page }) => {
    const filler = Array.from({ length: 50 }, (_, i) => `Filler line number ${i + 1}.`).join('\n\n');
    const u = await open(page, `${filler}\n\nA ${MARKER} sits here.\n\n${filler}\n`);
    const body = await cmDoc(page);
    await setCaret(page, body.indexOf(MARKER), body.indexOf(MARKER), { scrollIntoView: true });
    await frames(page, 3);
    await page.evaluate(
      ([needle]) => {
        const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: { scrollDOM: HTMLElement; state: { sliceDoc(): string }; coordsAtPos(p: number): { top: number; bottom: number } | null } } } }) | null;
        const view = el!.cmTile!.root!.view!;
        const at = view.state.sliceDoc().indexOf(needle);
        let sc: HTMLElement | null = el!;
        while (sc && !(sc.scrollHeight > sc.clientHeight + 1 && /(auto|scroll)/.test(getComputedStyle(sc).overflowY))) sc = sc.parentElement;
        (sc ?? view.scrollDOM).scrollTop += (view.coordsAtPos(at)?.top ?? 0) - ((sc ?? view.scrollDOM).getBoundingClientRect().bottom - 30);
      },
      [MARKER],
    );
    await frames(page, 3);
    const at = await pointOfText(page, MARKER);
    const deskBottom = await page.evaluate(() => {
      let sc: HTMLElement | null = document.querySelector('[data-testid="editor-host"] .cm-content');
      while (sc && !(sc.scrollHeight > sc.clientHeight + 1 && /(auto|scroll)/.test(getComputedStyle(sc).overflowY))) sc = sc.parentElement;
      return sc!.getBoundingClientRect().bottom;
    });
    expect(at.y, `line at ${at.y}, desk bottom ${deskBottom}`).toBeGreaterThan(deskBottom - 60);
    await page.mouse.dblclick(at.x, at.y);
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await expect(u.format.hint).toBeVisible();
    expect((await cmSelection(page)).text).toBe(MARKER);
    await settledBubble(page);
    const hint = await box(page, 'format-hint');
    const bubble = await box(page, 'format-bubble');
    expect(hint.bottom, `hint bottom ${hint.bottom} vs bubble top ${bubble.top}`).toBeLessThanOrEqual(bubble.top);
  });

  test('the bubble is fully opaque and has a 2 px ring', async ({ page }) => {
    const u = await open(page);
    await selectDrummed(page);
    await expect(u.format.bubble).toBeVisible({ timeout: 2_000 });
    await settledBubble(page);
    const css = await u.format.bubble.evaluate((el) => {
      const cs = getComputedStyle(el);
      return { bg: cs.backgroundColor, shadow: cs.boxShadow };
    });
    expect(alphaOf(css.bg), `background ${css.bg}`).toBe(1);
    expect(shadowSpreads(css.shadow), `box-shadow ${css.shadow}`).toContain(2);
  });
});

function alphaOf(color: string): number {
  const slash = /\/\s*([\d.]+)(%?)\s*\)\s*$/.exec(color);
  if (slash) return Number(slash[1]) / (slash[2] ? 100 : 1);
  const rgba = /^rgba\(\s*[^,]+,[^,]+,[^,]+,\s*([\d.]+)\s*\)$/.exec(color);
  if (rgba) return Number(rgba[1]);
  if (/^(rgb|color|oklch|oklab|hsl|lab|lch)\(/.test(color)) return 1;
  throw new Error(`cannot read the alpha of ${color}`);
}

function shadowSpreads(shadow: string): number[] {
  const layers: string[] = [];
  let depth = 0;
  let cur = '';
  for (const ch of shadow) {
    if (ch === '(') depth++;
    if (ch === ')') depth--;
    if (ch === ',' && depth === 0) {
      layers.push(cur);
      cur = '';
    } else cur += ch;
  }
  layers.push(cur);
  return layers
    .filter((l) => l.trim() && l.trim() !== 'none' && !/\binset\b/.test(l))
    .map((l) => [...l.replace(/(rgba?|color|oklch|oklab|hsl|lab|lch)\([^)]*\)/g, '').matchAll(/(-?[\d.]+)px/g)].map((m) => Number(m[1])))
    .map((nums) => nums[3] ?? 0);
}
