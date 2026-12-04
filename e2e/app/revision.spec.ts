import type { Locator, Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { expectSameColour, parseColour, resolveColour } from '../helpers/colour';
import { t } from '../helpers/i18n';
import { appCalls, ipcCalls, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { chooseCheckpoint, cmDoc, notesSettled, openEntry, openResearch, openSample, openScene, setCaret, showView, ui } from '../helpers/ui';

const SCENE = 'Lanterns on the Water';
const PHRASE = 'like it owed him money';
const SENTENCE = 'He smelled of diesel and the cheap mint gum they used to buy from the machine outside Kisaragi Stationery. ';
const END_OF_P2 = 'a summer someone hadn’t come back from.';
const NAME = { 1: 'ai', 2: 'fuji', 3: 'kuchiba', 4: 'kaki' } as const;

const SETTINGS = { hintsSeen: ['bubble'] };
test.use({ mockConfig: { seed: 'revised', settings: SETTINGS } });

async function openLanterns(page: Page) {
  const u = await openSample(page);
  await openScene(page, SCENE);
  await page.mouse.move(2, 2);
  return u;
}

async function endOfP2(page: Page): Promise<number> {
  const doc = await cmDoc(page);
  const at = doc.indexOf(END_OF_P2);
  expect(at).toBeGreaterThan(0);
  return at + END_OF_P2.length;
}

const markTexts = (page: Page, round?: number): Promise<string[]> =>
  page.locator(round ? `.cm-content .cm-rev[data-round="${round}"]` : '.cm-content .cm-rev').evaluateAll((els) => els.map((e) => e.textContent ?? ''));

const markedInLine = (page: Page, needle: string, round = 2): Promise<string> =>
  page.evaluate(
    ([n, r]) => {
      const line = [...document.querySelectorAll('[data-testid="editor-host"] .cm-line')].find((l) => l.textContent?.includes(n as string));
      return line ? [...line.querySelectorAll(`.cm-rev[data-round="${r}"]`)].map((e) => e.textContent).join('') : '<no line>';
    },
    [needle, round] as const,
  );

async function expectRevStyle(page: Page, mark: Locator, round: 1 | 2 | 3 | 4) {
  const slot = ((round - 1) % 4) + 1;
  const token = await resolveColour(page, `var(--rev-${slot})`);
  expectSameColour(token, await resolveColour(page, `var(--${NAME[slot as 1 | 2 | 3 | 4]})`), `--rev-${slot} is --${NAME[slot as 1 | 2 | 3 | 4]}`);
  const css = await mark.evaluate((el) => {
    const c = getComputedStyle(el);
    return { color: c.color, line: c.textDecorationLine, thickness: c.textDecorationThickness, lineColour: c.textDecorationColor, offset: c.textUnderlineOffset };
  });
  expectSameColour(css.color, token, `round ${round} text colour`);
  expect(css.line, 'underlined').toContain('underline');
  expect(css.thickness, '1 px').toBe('1px');
  expect(css.offset, 'offset 5 px').toBe('5px');
  const line = parseColour(css.lineColour);
  expect(Math.abs(line[3] - 0.45), `underline alpha ${line[3]}`).toBeLessThanOrEqual(0.03);
  for (let i = 0; i < 3; i++) expect(Math.abs(line[i] - token[i]), `underline channel ${i}: ${line} vs ${token}`).toBeLessThanOrEqual(2.5);
}

for (const mode of ['active-line', 'never'] as const) {
  test.describe(`revision marks in the page, formatting marks "${mode}" (#6)`, () => {
    test.use({ mockConfig: { seed: 'revised', settings: { ...SETTINGS, formattingMarks: mode } } });
    test.beforeEach(async ({ page }) => {
      await openLanterns(page);
      await expect(ui(page).revision.mark(2)).toHaveCount(1);
    });

    test('"like it owed him money" is one round-2 mark in the colour of --rev-2, a 1 px underline at 45 %', async ({ page }) => {
      const u = ui(page);
      await expect(u.revision.mark(2).first()).toHaveText(PHRASE);
      expect(await markTexts(page, 2)).toEqual([PHRASE]);
      await expectRevStyle(page, u.revision.mark(2).first(), 2);
      await expect(u.revision.mark(2).first()).toHaveClass(/cm-rev-2/);
    });

    test('the sentence only round 1 lacks is one round-1 mark in --rev-1', async ({ page }) => {
      const u = ui(page);
      const texts = await markTexts(page, 1);
      expect(texts.join('')).toBe(SENTENCE);
      await expectRevStyle(page, u.revision.mark(1).first(), 1);
      await expect(u.revision.mark(1).first()).toHaveClass(/cm-rev-1/);
    });

    test('the paragraph moved in from "Platform at Dusk" has no mark', async ({ page }) => {
      const u = ui(page);
      await expect(u.line('She didn’t turn.')).toHaveCount(1);
      expect(await u.line('She didn’t turn.').locator('.cm-rev').count()).toBe(0);
      expect((await markTexts(page, 1)).join('')).toBe(SENTENCE);
      expect(await markTexts(page, 2)).toEqual([PHRASE]);
    });

    test('hovering a mark shows "Added in revision 2"', async ({ page }) => {
      const u = ui(page);
      await expect(u.revision.mark(2).first()).toHaveAttribute('title', t('en', 'revision.markTitle', { n: 2 }));
      await expect(u.revision.mark(1).first()).toHaveAttribute('title', t('en', 'revision.markTitle', { n: 1 }));
      await u.revision.mark(2).first().hover();
      expect(await u.revision.mark(2).first().getAttribute('title')).toBe(t('en', 'revision.markTitle', { n: 2 }));
    });

    test('a typed alias inside new text keeps the colour and gets no second line: the mention’s dotted underline is the only one', async ({ page }) => {
      const u = ui(page);
      const at = await endOfP2(page);
      await setCaret(page, at);
      await expect(u.editor).toBeFocused();
      await page.keyboard.type(' Kai');
      const inner = page.locator('.cm-content .cm-codex-mention .cm-rev');
      await expect(inner.first()).toBeVisible({ timeout: 5_000 });
      const lines = await inner.evaluateAll((els) => els.map((e) => getComputedStyle(e).textDecorationLine));
      expect(lines, 'the revision mark inside a mention adds no line').toEqual(lines.map(() => 'none'));
      await expectSameColour(
        await inner.first().evaluate((e) => getComputedStyle(e).color),
        await resolveColour(page, 'var(--rev-2)'),
        'colour inside a mention',
      );
      const decoration = (loc: Locator) => loc.evaluate((e) => {
        const c = getComputedStyle(e);
        return `${c.textDecorationLine} ${c.textDecorationStyle} ${c.textDecorationThickness} ${c.textUnderlineOffset}`;
      });
      const revised = page.locator('.cm-content .cm-codex-mention').filter({ has: page.locator('.cm-rev') }).first();
      const plain = page.locator('.cm-content .cm-codex-mention').filter({ hasNot: page.locator('.cm-rev') }).first();
      await expect(plain).toBeVisible();
      expect(await decoration(revised)).toBe(await decoration(plain));
    });

    test('mark ranges never touch the text: sliceDoc is the file', async ({ page }) => {
      const body = await mock.body(page, SCENE);
      expect(await cmDoc(page)).toBe(body);
    });
  });
}

test.describe('local colouring (#6)', () => {
  test('text typed now is round 2 within a frame, before any answer; the answer keeps exactly that range; Ctrl+Z removes it and the bytes come back', async ({ page }) => {
    const u = await openLanterns(page);
    await expect(u.revision.mark(2)).toHaveCount(1);
    const before = await cmDoc(page);
    await mock.holdRevisionMarks(page);
    await setCaret(page, await endOfP2(page));
    await expect(u.editor).toBeFocused();
    await page.keyboard.type(' slowly');
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => r())));
    expect(await markedInLine(page, END_OF_P2)).toBe(' slowly');
    await expect.poll(async () => (await mock.revisionMarksCalls(page)).length, { message: 'a call went out and is held' }).toBeGreaterThanOrEqual(2);
    await mock.releaseRevisionMarks(page);
    await expect.poll(() => page.evaluate(() => (window.__kalemIpcLog ?? []).filter((e) => e.cmd === 'revision_marks' && e.result !== undefined).length)).toBeGreaterThanOrEqual(2);
    await page.waitForTimeout(200);
    expect(await markedInLine(page, END_OF_P2)).toBe(' slowly');
    expect(await markTexts(page, 2)).toEqual([' slowly', PHRASE]);
    await page.keyboard.press('Control+z');
    await expect.poll(() => markedInLine(page, END_OF_P2)).toBe('');
    expect(await cmDoc(page)).toBe(before);
  });

  test('an answer that lands after more typing is dropped, and a new call follows with the text as it is', async ({ page }) => {
    const u = await openLanterns(page);
    await expect(u.revision.mark(2)).toHaveCount(1);
    await setCaret(page, await endOfP2(page));
    await expect(u.editor).toBeFocused();
    const mark = await ipcMark(page);
    await mock.holdRevisionMarks(page);
    await page.keyboard.type(' first');
    await expect.poll(async () => (await mock.revisionMarksCalls(page)).length).toBe(2);
    await page.keyboard.type(' second');
    await expect.poll(async () => (await mock.revisionMarksCalls(page)).length, { timeout: 3_000 }).toBeGreaterThanOrEqual(3);
    expect(await mock.releaseOneRevisionMarks(page)).toBe(true);
    await waitForIpc(page, 'revision_marks', {
      since: mark,
      match: (e) => {
        const body = (e.args as { body: string }).body;
        return e.result !== undefined && body.includes(`${END_OF_P2} first`) && !body.includes(' second');
      },
    });
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    expect(await markedInLine(page, END_OF_P2), 'the stale answer was dropped').toBe(' first second');
    await mock.releaseRevisionMarks(page);
    await waitForIpc(page, 'revision_marks', { since: mark, match: (e) => (e.args as { body: string }).body.includes('second') });
    const calls = await mock.revisionMarksCalls(page);
    expect(calls.at(-1)!.body).toContain(' first second');
    await expect.poll(() => markedInLine(page, END_OF_P2)).toBe(' first second');
  });
});

test.describe('focus mode and the other desks (#6)', () => {
  test('in focus mode the marks recede with the page: --ink-dim on dimmed lines', async ({ page }) => {
    const u = await openLanterns(page);
    await expect(u.revision.mark(2)).toHaveCount(1);
    await setCaret(page, 0);
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.line(PHRASE).first()).toHaveClass(/cm-focus-dim/);
    await expect(u.revision.mark(2).first()).toBeVisible();
    const dim = await resolveColour(page, 'var(--ink-dim)');
    await expect.poll(async () => parseColour(await u.revision.mark(2).first().evaluate((e) => getComputedStyle(e).color)).map((v) => Math.round(v))).toEqual(dim.map((v, i) => (i === 3 ? v : Math.round(v))));
    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'false');
  });

  test('the Entry desk and a research note show no revision mark and ask for none', async ({ page }) => {
    const u = await openLanterns(page);
    await expect(u.revision.mark(2)).toHaveCount(1);
    const mark = await ipcMark(page);
    await openEntry(page, 'Mara Kisaragi');
    await expect(u.revision.marks).toHaveCount(0);
    await openResearch(page, 'Lantern festival notes');
    await expect(u.research.desk).toBeVisible();
    await expect(u.revision.marks).toHaveCount(0);
    await page.waitForTimeout(700);
    expect((await ipcCalls(page, 'revision_marks')).slice(0).filter((e) => (e.args as { id: string }).id === 'rnotelan')).toEqual([]);
    const after = (await appCalls(page, mark)).filter((c) => c.cmd === 'revision_marks');
    expect(after, 'no revision_marks for a Codex entry or a research note').toEqual([]);
  });

  test('a self-check: with --rev-2 swapped for --ai the colour assertion fails', async ({ page }) => {
    const u = await openLanterns(page);
    await expect(u.revision.mark(2)).toHaveCount(1);
    await expectRevStyle(page, u.revision.mark(2).first(), 2);
    await page.addStyleTag({ content: ':root { --rev-2: var(--ai) !important; }' });
    await expect(expectRevStyle(page, u.revision.mark(2).first(), 2)).rejects.toThrow(/--rev-2 is --fuji/);
  });
});

test.describe('fetching marks (#5)', () => {
  test('one call when the scene opens; none while typing; one 400 ms (± 150) after the last key; none on a Codex entry or a research note', async ({ page }) => {
    const u = await openSample(page);
    await mock.latency(page, 0);
    await openScene(page, SCENE);
    await expect(u.revision.mark(2)).toHaveCount(1);
    await expect.poll(async () => (await mock.revisionMarksCalls(page)).length).toBe(1);
    await page.waitForTimeout(700);
    expect((await mock.revisionMarksCalls(page)).length, 'still one after a pause').toBe(1);
    await setCaret(page, await endOfP2(page));
    await expect(u.editor).toBeFocused();
    await page.evaluate(() => {
      const w = window as unknown as { __revKeys: number[] };
      w.__revKeys = [];
      document.addEventListener('keydown', () => w.__revKeys.push(Date.now()), { capture: true });
    });
    for (let i = 0; i < 10; i++) {
      await page.keyboard.type('x');
      await page.waitForTimeout(100);
    }
    const keys: number[] = await page.evaluate(() => (window as unknown as { __revKeys: number[] }).__revKeys);
    expect(keys, 'ten keys stamped in the page').toHaveLength(10);
    const last = keys.at(-1)!;
    await expect.poll(async () => (await mock.revisionMarksCalls(page)).some((c) => c.body.includes('xxxxxxxxxx')), { timeout: 3_000 }).toBe(true);
    const typed = (await mock.revisionMarksCalls(page)).slice(1);
    const stalls = keys.slice(1).filter((k, i) => k - keys[i] >= 350).length;
    for (const c of typed) {
      const before = Math.max(...keys.filter((k) => k <= c.at));
      expect(c.at - before, `a call ${c.at - before} ms after a key: ${JSON.stringify({ keys, calls: typed.map((x) => x.at) })}`).toBeGreaterThanOrEqual(250);
    }
    expect(typed.length, `calls while typing: ${typed.length}, gaps over 350 ms: ${stalls}`).toBeLessThanOrEqual(stalls + 1);
    const calls = [null, typed.at(-1)!];
    const delay = calls[1]!.at - last;
    expect(delay, `the call came ${delay} ms after the last key`).toBeGreaterThanOrEqual(250);
    expect(delay).toBeLessThanOrEqual(550);
    expect(calls[1]!.body).toContain('xxxxxxxxxx');
    const before = (await mock.revisionMarksCalls(page)).length;
    await openEntry(page, 'Mara Kisaragi');
    await openResearch(page, 'Lantern festival notes');
    await page.waitForTimeout(800);
    expect((await mock.revisionMarksCalls(page)).length, 'none for an entry or a research note').toBe(before);
  });

  test('no call while a composition is open; the timer restarts on compositionend', async ({ page }) => {
    const u = await openLanterns(page);
    await expect(u.revision.mark(2)).toHaveCount(1);
    await setCaret(page, await endOfP2(page));
    await expect(u.editor).toBeFocused();
    const n = (await mock.revisionMarksCalls(page)).length;
    await page.evaluate(() => document.querySelector('.cm-content')!.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true, data: '' })));
    await page.keyboard.type('ab');
    await page.waitForTimeout(900);
    expect((await mock.revisionMarksCalls(page)).length, 'nothing asked while composing').toBe(n);
    const end = await page.evaluate(() => {
      document.querySelector('.cm-content')!.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: 'ab' }));
      return Date.now();
    });
    await expect.poll(async () => (await mock.revisionMarksCalls(page)).length, { timeout: 3_000 }).toBe(n + 1);
    const call = (await mock.revisionMarksCalls(page))[n];
    expect(call.at - end, 'asked after the quiet time').toBeGreaterThanOrEqual(250);
  });
});

test.describe('the margin header (#7)', () => {
  test.describe('with no round (seed mockup)', () => {
    test.use({ mockConfig: { seed: 'mockup' } });

    test('reads "Revision" with no round, offers Start revision 1 and a disabled Show', async ({ page }) => {
      const u = await openLanterns(page);
      await expect(u.revision.header).toBeVisible();
      await expect(u.revision.header).toHaveAttribute('data-revising', 'false');
      await expect(u.revision.headerLabel).toHaveText(t('en', 'margin.header'));
      await expect(u.revision.pill).toHaveText(t('en', 'revision.pillNone'));
      await expect(u.revision.pill).toHaveAttribute('data-round', '');
      await expect(u.revision.pill).toHaveAttribute('aria-haspopup', 'menu');
      await expect(u.revision.pill).toHaveAttribute('aria-expanded', 'false');
      await u.revision.pill.click();
      await expect(u.revision.menu).toBeVisible();
      await expect(u.revision.pill).toHaveAttribute('aria-expanded', 'true');
      await expect(u.revision.start).toHaveText(t('en', 'revision.start', { n: 1 }));
      await expect(u.revision.show).toHaveAttribute('aria-disabled', 'true');
      await expect(u.revision.show).toHaveAttribute('role', 'menuitemcheckbox');
      await expect(u.revision.compare).toHaveCount(0);
      await expect(u.revision.end).toHaveCount(0);
    });

    test('Start revision 1: dirty text is flushed first, every manuscript baseline is on disk, the pill and a quiet toast say so, new text is round 1', async ({ page }) => {
      const u = await openLanterns(page);
      const at = await endOfP2(page);
      await setCaret(page, at);
      await expect(u.editor).toBeFocused();
      await page.keyboard.type('Q');
      const mark = await ipcMark(page);
      await u.revision.pill.click();
      await u.revision.start.click();
      const start = await waitForIpc(page, 'revision_start', { since: mark });
      const calls = await appCalls(page, mark);
      const names = calls.map((c) => c.cmd);
      expect(names.indexOf('doc_write'), 'doc_write before revision_start').toBeGreaterThanOrEqual(0);
      expect(names.indexOf('doc_write')).toBeLessThan(names.indexOf('revision_start'));
      expect(start.result).toMatchObject({ current: 1 });
      const disk = await mock.disk(page);
      const tree = await mock.tree(page);
      const manuscript: { id: string; title: string }[] = [];
      const walk = (n: { id: string; title: string; kind: string; children: unknown[] }) => (n.kind === 'doc' ? manuscript.push(n) : (n.children as (typeof n)[]).forEach(walk));
      walk(tree.manuscript as never);
      expect(manuscript.length).toBeGreaterThanOrEqual(5);
      for (const d of manuscript) expect(disk[`.kalem/revisions/r1/${d.id}.md`], d.title).toBe(await mock.body(page, d.title));
      expect(disk[`.kalem/revisions/r1/${manuscript.find((d) => d.title === SCENE)!.id}.md`]).toContain('hadn’t come back from.Q');
      expect(Object.keys(disk).filter((k) => k.startsWith('.kalem/revisions/r1/round.yaml'))).toHaveLength(1);
      await expect(u.revision.pill).toHaveText(t('en', 'revision.pill', { n: 1 }));
      await expect(u.revision.pill).toHaveAttribute('data-round', '1');
      await expect(u.revision.header).toHaveAttribute('data-revising', 'true');
      const square = await u.revision.pill.locator('i').evaluate((el) => getComputedStyle(el).backgroundColor);
      expectSameColour(square, await resolveColour(page, 'var(--rev-1)'), 'the pill’s square');
      await expect(u.toasts.filter({ hasText: t('en', 'revision.started', { n: 1 }) })).toBeVisible();
      await setCaret(page, at + 1);
      await page.keyboard.type(' later');
      await expect.poll(() => markedInLine(page, END_OF_P2, 1)).toBe(' later');
      expect(await markedInLine(page, END_OF_P2, 2)).toBe('');
    });

    test('keyboard: Enter, Space and ArrowDown open the menu, the arrows move, Esc closes it with the focus on the pill', async ({ page }) => {
      const u = await openLanterns(page);
      for (const key of ['Enter', 'Space', 'ArrowDown']) {
        await u.revision.pill.focus();
        await page.keyboard.press(key);
        await expect(u.revision.menu, key).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(u.revision.menu).toBeHidden();
        await expect(u.revision.pill, `focus back after Esc (${key})`).toBeFocused();
      }
      await u.revision.pill.focus();
      await page.keyboard.press('Enter');
      const active = () => page.evaluate(() => document.activeElement?.getAttribute('data-testid') ?? document.activeElement?.getAttribute('role') ?? '');
      await page.keyboard.press('ArrowDown');
      const first = await active();
      await page.keyboard.press('ArrowDown');
      const second = await active();
      expect(second, 'the arrows move').not.toBe(first);
      await page.keyboard.press('ArrowUp');
      expect(await active()).toBe(first);
      await page.keyboard.press('Escape');
      await expect(u.revision.pill).toBeFocused();
    });

    test('the header sits at the top of the margin: ≥ 8 px above the synopsis note, scrolls with the sheet, hides in focus mode and at 1180 px', async ({ page }) => {
      const u = await openLanterns(page);
      await expect(u.synopsisNote).toBeVisible();
      const header = (await u.revision.header.boundingBox())!;
      const syn = (await u.synopsisNote.boundingBox())!;
      expect(header.y + header.height, 'header bottom vs synopsis top − 8').toBeLessThanOrEqual(syn.y - 8);
      const scroller = page.locator('[data-testid="write-view"] .scroller');
      const before = (await u.revision.header.boundingBox())!.y;
      const delta = await scroller.evaluate((sc) => {
        const was = sc.scrollTop;
        sc.scrollTop = was + 120;
        return sc.scrollTop - was;
      });
      expect(delta, 'the desk scrolled').toBeGreaterThan(50);
      await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
      const moved = before - (await u.revision.header.boundingBox())!.y;
      expect(Math.abs(moved - delta), `moved ${moved}, scrolled ${delta}`).toBeLessThanOrEqual(1);
      await scroller.evaluate((sc) => (sc.scrollTop = 0));
      await page.keyboard.press('Control+Period');
      await expect(u.app).toHaveAttribute('data-focus', 'true');
      await expect(u.revision.header).toBeHidden();
      await page.keyboard.press('Escape');
      await expect(u.revision.header).toBeVisible();
      await page.setViewportSize({ width: 1180, height: 900 });
      await expect(u.revision.header).toBeHidden();
      await page.setViewportSize({ width: 1440, height: 900 });
      await expect(u.revision.header).toBeVisible();
    });

  });

  test.describe('on the other desks (seed research)', () => {
    test.use({ mockConfig: { seed: 'research', settings: SETTINGS } });

    test('there is no header on the Entry desk or on a research note', async ({ page }) => {
      const u = await openLanterns(page);
      await expect(u.revision.header).toBeVisible();
      await openEntry(page, 'Mara Kisaragi');
      await expect(u.revision.header).toHaveCount(0);
      await openResearch(page, 'Lantern festival notes');
      await expect(u.research.desk).toBeVisible();
      await expect(u.revision.header).toHaveCount(0);
    });
  });

  test.describe('with two rounds (seed revised)', () => {
    test('reads "Revision 2" with a --rev-2 square; the menu has Show (checked), Start revision 3, Compare and Finish', async ({ page }) => {
      const u = await openLanterns(page);
      await expect(u.revision.pill).toHaveText(t('en', 'revision.pill', { n: 2 }));
      await expect(u.revision.pill).toHaveAttribute('data-round', '2');
      await expect(u.revision.pill).toHaveAttribute('data-show', 'true');
      expectSameColour(await u.revision.pill.locator('i').evaluate((el) => getComputedStyle(el).backgroundColor), await resolveColour(page, 'var(--rev-2)'), 'the pill’s square');
      await u.revision.pill.click();
      await expect(u.revision.show).toHaveAttribute('aria-checked', 'true');
      await expect(u.revision.show).toHaveAttribute('role', 'menuitemcheckbox');
      await expect(u.revision.start).toHaveText(t('en', 'revision.start', { n: 3 }));
      await expect(u.revision.compare).toHaveText(t('en', 'revision.compare', { n: 2 }));
      await expect(u.revision.end).toHaveText(t('en', 'revision.end'));
    });

    test('Show revision colours off: the marks go within a frame, the setting is stored, nothing is asked while it stays off, it survives a reload; on again, they are back', async ({ page }) => {
      const u = await openLanterns(page);
      await expect(u.revision.mark(2)).toHaveCount(1);
      await u.revision.pill.click();
      await u.revision.show.click();
      await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => r())));
      expect(await u.revision.marks.count(), 'marks one frame after Show off').toBe(0);
      await expect(u.revision.pill).toHaveAttribute('data-show', 'false');
      await expect.poll(() => mock.store(page), { message: 'settings.json › revisionMarks' }).toMatchObject({ revisionMarks: false });
      await setCaret(page, await endOfP2(page));
      await expect(u.editor).toBeFocused();
      const asked = (await mock.revisionMarksCalls(page)).length;
      await page.keyboard.type('hello');
      await page.waitForTimeout(1000);
      expect((await mock.revisionMarksCalls(page)).length, 'no revision_marks while the colours are off').toBe(asked);
      await page.reload();
      await openSample(page);
      await openScene(page, SCENE);
      await expect(u.revision.pill).toHaveAttribute('data-show', 'false');
      await page.waitForTimeout(800);
      expect(await u.revision.marks.count(), 'no marks after a reload with the colours off').toBe(0);
      await u.revision.pill.click();
      await expect(u.revision.show).toHaveAttribute('aria-checked', 'false');
      await u.revision.show.click();
      await expect(u.revision.mark(2).first()).toBeVisible();
      expect((await markTexts(page, 2)).join('|')).toContain(PHRASE);
    });

    test('Compare opens the M3 compare view for round 2 (words); the added phrase is in its added style; layout and granularity switch; Esc and the close button put the focus back on the pill', async ({ page }) => {
      const u = await openLanterns(page);
      for (const how of ['esc', 'button'] as const) {
        const mark = await ipcMark(page);
        await u.revision.pill.click();
        await u.revision.compare.click();
        await expect(u.revision.compareSheet).toBeVisible();
        await expect(u.revision.compareView).toBeVisible();
        const call = await waitForIpc(page, 'revision_compare', { since: mark });
        const id = await mock.findId(page, SCENE);
        expect(call.args).toEqual({ id, round: 2, granularity: 'word' });
        await expect(u.revision.compareView.locator('ins').filter({ hasText: PHRASE }).first()).toBeVisible();
        if (how === 'esc') await page.keyboard.press('Escape');
        else await u.revision.compareClose.click();
        await expect(u.revision.compareSheet).toBeHidden();
        await expect(u.revision.pill, `focus back after ${how}`).toBeFocused();
      }
    });

    test('review fix: Start revision 3 asks first (it can’t be ended on its own); Cancel starts nothing; OK starts it', async ({ page }) => {
      const u = await openLanterns(page);
      await u.revision.pill.click();
      await u.revision.start.click();
      await expect(u.confirm.sheet).toBeVisible();
      await expect(u.confirm.title).toHaveText(t('en', 'revision.startTitle', { n: 3 }));
      await expect(u.confirm.note).toHaveText(t('en', 'revision.startNote', { n: 3 }));
      await expect(u.confirm.ok).toHaveText(t('en', 'revision.startOk', { n: 3 }));
      const akari = await resolveColour(page, 'var(--akari)');
      expectSameColour(parseColour(await u.confirm.ok.evaluate((e) => getComputedStyle(e).color)), akari, 'OK in --akari');
      await u.confirm.cancel.click();
      await expect(u.confirm.sheet).toBeHidden();
      expect(await ipcCalls(page, 'revision_start')).toHaveLength(0);
      await expect(u.revision.pill).toHaveAttribute('data-round', '2');
      await u.revision.pill.click();
      await u.revision.start.click();
      await u.confirm.ok.click();
      await expect.poll(async () => (await ipcCalls(page, 'revision_start')).length).toBe(1);
      await expect(u.revision.pill).toHaveAttribute('data-round', '3');
    });

    test('review fix: the compare view’s switches keep the keys where they are', async ({ page }) => {
      const u = await openLanterns(page);
      await u.revision.pill.click();
      await u.revision.compare.click();
      await expect(u.revision.compareClose).toBeFocused();
      const layout = u.revision.compareSheet.getByTestId('compare-layout');
      const word = u.revision.compareSheet.getByTestId('compare-granularity-word');
      const gran = u.revision.compareSheet.getByTestId('compare-granularity-char');
      await page.keyboard.press('Tab');
      await expect(layout).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(word).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(u.revision.compareClose, 'Tab wraps inside compare sheet when Words is selected').toBeFocused();
      await gran.focus();
      await page.keyboard.press('Enter');
      await expect(u.revision.compareView).toHaveAttribute('data-granularity', 'char');
      await expect(gran).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(u.revision.compareClose, 'Tab wraps inside compare sheet when Letters is selected').toBeFocused();
      await layout.focus();
      await page.keyboard.press('Enter');
      await expect(u.revision.compareView).toHaveAttribute('data-layout', 'side');
      await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
      await expect(layout).toBeFocused();
    });

    test('review fix: with the margin hidden (1,150 px) the title bar carries the pill; its menu compares and starts; closing compare comes back to it', async ({ page }) => {
      const u = await openLanterns(page);
      await expect(u.revision.titlebarPill).toHaveCount(0);
      await page.setViewportSize({ width: 1150, height: 800 });
      await expect(u.revision.pill).toBeHidden();
      await expect(u.revision.titlebarPill).toBeVisible();
      await expect(u.revision.titlebarPill).toHaveText(t('en', 'revision.pill', { n: 2 }));
      await expect(u.revision.titlebarPill).toHaveAttribute('aria-haspopup', 'menu');
      await u.revision.titlebarPill.click();
      await expect(u.revision.menu).toBeVisible();
      await expect(u.revision.compare).toBeVisible();
      await u.revision.compare.click();
      await expect(u.revision.compareSheet).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(u.revision.compareSheet).toBeHidden();
      await expect(u.revision.titlebarPill, 'focus back on the visible pill').toBeFocused();
      await page.keyboard.press('Enter');
      await u.revision.start.click();
      await u.confirm.ok.click();
      await expect(u.revision.titlebarPill).toHaveAttribute('data-round', '3');
      await page.setViewportSize({ width: 1440, height: 900 });
      await expect(u.revision.titlebarPill).toHaveCount(0);
      await expect(u.revision.pill).toBeVisible();
    });

    test('Finish revising asks first; Cancel sends nothing; Finish sends one revision_end, clears the marks and the pill, and History has a before_revision_end checkpoint', async ({ page }) => {
      const u = await openLanterns(page);
      await expect(u.revision.mark(2)).toHaveCount(1);
      await u.revision.pill.click();
      await u.revision.end.click();
      await expect(u.confirm.sheet).toBeVisible();
      await expect(u.confirm.title).toHaveText(t('en', 'revision.endTitle'));
      await expect(u.confirm.note).toHaveText(t('en', 'revision.endNote'));
      await u.confirm.cancel.click();
      await expect(u.confirm.sheet).toBeHidden();
      expect(await ipcCalls(page, 'revision_end')).toHaveLength(0);
      await expect(u.revision.pill, 'focus back on the pill').toBeFocused();
      await u.revision.pill.click();
      await u.revision.end.click();
      await u.confirm.ok.click();
      await expect.poll(async () => (await ipcCalls(page, 'revision_end')).length).toBe(1);
      await expect(u.revision.marks).toHaveCount(0);
      await expect(u.revision.pill).toHaveText(t('en', 'revision.pillNone'));
      await expect(u.revision.pill).toHaveAttribute('data-round', '');
      expect((await mock.history(page)).at(-1)!.reason).toBe('before_revision_end');
      expect(Object.keys(await mock.disk(page)).filter((k) => k.startsWith('.kalem/revisions/'))).toEqual([]);
      await expect(u.toasts.filter({ hasText: t('en', 'revision.ended') })).toBeVisible();
    });

    test('review fix: restoring the "before finishing the revision" checkpoint brings round 2, its pill and its colours back', async ({ page }) => {
      const u = await openLanterns(page);
      await u.revision.pill.click();
      await u.revision.end.click();
      await u.confirm.ok.click();
      await expect(u.revision.pill).toHaveAttribute('data-round', '');
      await expect(u.revision.marks).toHaveCount(0);
      await showView(page, 'history');
      await u.historyScope('project').check();
      await chooseCheckpoint(page, 'before_revision_end');
      const mark = await ipcMark(page);
      await u.restoreVersion.click();
      await u.restoreConfirm.click();
      await waitForIpc(page, 'history_restore', { since: mark });
      await waitForIpc(page, 'revision_status', { since: mark });
      await showView(page, 'write');
      await expect(u.revision.pill).toHaveAttribute('data-round', '2');
      await expect(u.revision.mark(2).first()).toBeVisible();
      expect((await markTexts(page, 2)).join('|')).toContain(PHRASE);
    });

    test.describe('with History off', () => {
      test.use({ mockConfig: { seed: 'revised', settings: SETTINGS, historyLocation: 'broken' } });

      test('the confirmation says it can’t be undone, and it still ends with a null checkpoint', async ({ page }) => {
        const u = await openLanterns(page);
        await u.revision.pill.click();
        await u.revision.end.click();
        await expect(u.confirm.note).toHaveText(t('en', 'confirm.noteNoHistory'));
        await u.confirm.ok.click();
        await expect.poll(async () => (await ipcCalls(page, 'revision_end')).length).toBe(1);
        expect((await ipcCalls(page, 'revision_end'))[0].result).toMatchObject({ checkpoint: null });
      });
    });

    test('another device starting round 3 updates the pill and the marks without a reload', async ({ page }) => {
      const u = await openLanterns(page);
      await expect(u.revision.mark(2)).toHaveCount(1);
      await page.evaluate(() => ((window as unknown as { __kept: string }).__kept = 'still here'));
      const asked = (await mock.revisionMarksCalls(page)).length;
      const id = await mock.findId(page, SCENE);
      const body = (await mock.body(page, SCENE))!;
      await mock.externalRound(page, 3, { [id!]: body.replace('Eleven years,', '') });
      await expect(u.revision.pill).toHaveText(t('en', 'revision.pill', { n: 3 }), { timeout: 5_000 });
      await expect.poll(async () => (await mock.revisionMarksCalls(page)).length).toBeGreaterThan(asked);
      await expect(u.revision.mark(3)).toHaveCount(1);
      expect(await markTexts(page, 3)).toEqual(['Eleven years,']);
      expect(await page.evaluate(() => (window as unknown as { __kept: string }).__kept), 'no reload').toBe('still here');
    });

    test('Finish after another device ended the rounds: the pill goes quiet', async ({ page }) => {
      const u = await openLanterns(page);
      await mock.externalRound(page, 2, null);
      await mock.externalRound(page, 1, null);
      await expect(u.revision.pill).toHaveText(t('en', 'revision.pillNone'), { timeout: 5_000 });
      await expect(u.revision.marks).toHaveCount(0);
    });

    test('axe: the revised scene with the header, menu closed and open, in dark and light', async ({ page }) => {
      test.slow();
      const u = await openLanterns(page);
      await expect(u.revision.mark(2)).toHaveCount(1);
      expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
      await u.revision.pill.click();
      await expect(u.revision.menu).toBeVisible();
      expect(await axe(page)).toEqual([]);
      await page.keyboard.press('Escape');
      await page.emulateMedia({ colorScheme: 'light' });
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
      await u.revision.pill.click();
      expect(await axe(page)).toEqual([]);
    });

    test('axe: the compare sheet', async ({ page }) => {
      const u = await openLanterns(page);
      await u.revision.pill.click();
      await u.revision.compare.click();
      await expect(u.revision.compareView).toBeVisible();
      expect(await axe(page)).toEqual([]);
    });

    test('opening the menu and the compare sheet runs no animation of the menu itself', { tag: '@motion' }, async ({ page }) => {
      const u = await openLanterns(page);
      await expect(u.revision.mark(2)).toHaveCount(1);
      await notesSettled(page);
      const running = () => page.evaluate(() => document.getAnimations().filter((a) => a.playState === 'running' && (a.effect as KeyframeEffect | null)?.getTiming().iterations !== Infinity).map((a) => (a as CSSAnimation).animationName ?? a.constructor.name));
      await expect.poll(running).toEqual([]);
      await u.revision.pill.click();
      await expect(u.revision.menu).toBeVisible();
      expect(await running(), 'no running animation after opening the revision menu').toEqual([]);
    });
  });
});

test.describe('Indonesian (#7)', () => {
  test.use({ mockConfig: { seed: 'revised', settings: { ...SETTINGS, locale: 'id' } } });

  test('the pill and the menu are in Indonesian', async ({ page }) => {
    const u = await openLanterns(page);
    await expect(u.revision.pill).toHaveText(t('id', 'revision.pill', { n: 2 }));
    expect(t('id', 'revision.pill', { n: 2 })).toBe('Revisi 2');
    await u.revision.pill.click();
    await expect(u.revision.show).toHaveText(t('id', 'revision.show'));
    await expect(u.revision.start).toHaveText(t('id', 'revision.start', { n: 3 }));
    expect(t('id', 'revision.start', { n: 3 })).toBe('Mulai revisi 3');
    await expect(u.revision.compare).toHaveText(t('id', 'revision.compare', { n: 2 }));
    await expect(u.revision.end).toHaveText(t('id', 'revision.end'));
    expect(t('id', 'revision.end')).toBe('Selesaikan revisi…');
    expect(t('id', 'revision.show')).toBe('Tampilkan warna revisi');
    await expect(u.revision.headerLabel).toHaveText(t('id', 'margin.header'));
    await u.revision.end.click();
    await expect(u.confirm.title).toHaveText(t('id', 'revision.endTitle'));
    await u.confirm.cancel.click();
    await expect(u.revision.mark(2).first()).toHaveAttribute('title', t('id', 'revision.markTitle', { n: 2 }));
  });
});
