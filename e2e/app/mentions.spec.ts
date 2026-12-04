import type { Page } from '@playwright/test';
import { Emoji, GFM, Subscript, Superscript, parser as mdParser } from '@lezer/markdown';

import { buildMatcher } from '../../src/lib/codex/matcher';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { expectSameColour, resolveColour } from '../helpers/colour';
import { t } from '../helpers/i18n';
import { sheetBody } from '../helpers/resources';
import { startProbe, stopProbe } from '../helpers/frameStrip';
import { appCalls, callsSince, diffLines, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { NOTE_GAP, METER_GAP, expectNotesPlaced } from '../helpers/notes';
import { CAST, caretOnMention, cmDoc, cmSelection, createEntryFromSelection, openCreateEntry, selectText, markRanges, marginCardGeometry, notesGeometry, notesSettled, openAnnotated, openDetails, openEntry, openSample, openScene, pointOfText, sceneWith, selectByDrag, setCaret, visibleRanges } from '../helpers/ui';

const FILLER = 'The tide came in slowly over the flat stones, and nobody on the breakwater said a word for a long time.';

const MARGIN_BODY = [...Array(6).fill(FILLER), 'Kai stood up at last.', FILLER, 'Mara and Sumi laughed at the same moment.', FILLER].join('\n\n') + '\n';

async function marginScene(page: Page, body = MARGIN_BODY, title = 'Margin Test') {
  const u = await openSample(page);
  await mock.externalAdd(page, 'Chapter 1: The Last Ferry', title, body);
  await expect(u.node(title)).toBeVisible();
  await openScene(page, title);
  await expect(u.marks().first()).toBeVisible();
  return u;
}

async function scrollUntilCard(page: Page) {
  const card = page.getByTestId('codex-card');
  for (let y = 100; y <= 900 && !(await card.isVisible()); y += 100) {
    await page.locator('[data-testid="write-view"] .scroller').evaluate((el, top) => (el.scrollTop = top), y);
    await page.waitForTimeout(120);
  }
  await expect(card).toBeVisible();
}

const md = mdParser.configure([GFM, Subscript, Superscript, Emoji]);

function linkSkips(doc: string): [number, number][] {
  const skips: [number, number][] = [];
  md.parse(doc).iterate({
    enter(node) {
      if (node.name === 'URL' || node.name === 'LinkTitle') {
        skips.push([node.from, node.to]);
        return false;
      }
    },
  });
  return skips;
}

async function expectedRanges(page: Page) {
  const patterns = await mock.patterns(page);
  const m = buildMatcher(patterns);
  const doc = await cmDoc(page);
  const skips = linkSkips(doc);
  let at = 0;
  const kinds = new Map((await mock.codex(page)).map((e) => [e.id, e.kind]));
  return doc.split('\n').flatMap((line) => {
    const found = m
      .matchAll(line, at)
      .filter((x) => !skips.some(([a, b]) => x.start < b && x.end > a))
      .map((x) => ({ from: x.start, to: x.end, entry: x.entryId, kind: kinds.get(x.entryId)!, text: doc.slice(x.start, x.end) }));
    at += line.length + 1;
    return found;
  });
}

test.describe('marks (M4 #8)', () => {
  test('exactly the matcher ranges in the visible lines, with entry and kind', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await setCaret(page, 0);
    const want = await expectedRanges(page);
    const vis = await visibleRanges(page);
    const inView = want.filter((r) => vis.some((v) => r.from >= v.from && r.to <= v.to));
    expect(inView.length).toBeGreaterThanOrEqual(3);
    expect(await markRanges(page)).toEqual(inView);
    await expect(u.marks(CAST.mara).first()).toHaveAttribute('data-kind', 'character');
  });

  test('P1.5-margin #17: no marks inside link URLs or titles, on the caret line and off it; one underline on marked link text', async ({ page }) => {
    const body = 'A line before.\n\nSee [Kai\'s old chart](https://example.com/Kai "Kai\'s chart") tonight.\n\nAnother line.\n';
    const u = await marginScene(page, body, 'Link Test');
    const doc = await cmDoc(page);
    const linkText = doc.indexOf('Kai');
    const want = await expectedRanges(page);
    expect(want.map((r) => [r.from, r.text]), 'the matcher minus URL / title: only the link text\'s Kai').toEqual([[linkText, 'Kai']]);
    for (const at of [0, doc.indexOf('tonight')]) {
      await setCaret(page, at);
      await page.mouse.move(2, 2);
      const where = at === 0 ? 'off the caret line' : 'on the caret line';
      await expect(u.marks(CAST.kai), where).toHaveCount(1);
      expect(await markRanges(page), where).toEqual(want);
      const lines = await u.marks(CAST.kai).first().evaluate((mark) => {
        const line = mark.closest('.cm-line')!;
        const els: Element[] = [mark, ...mark.querySelectorAll('*')];
        for (let e = mark.parentElement; e && e !== line.parentElement; e = e.parentElement) els.push(e);
        return els.filter((e) => getComputedStyle(e).textDecorationLine.includes('underline')).map((e) => `${e.className} ${getComputedStyle(e).textDecorationStyle}`);
      });
      expect(lines, `${where}: elements underlining the marked text`).toHaveLength(1);
      expect(lines[0], where).toMatch(/cm-codex-mention.* dotted$/);
      const own = await page.evaluate(() => {
        const line = [...document.querySelectorAll('[data-testid="editor-host"] .cm-line')].find((l) => l.textContent?.includes('old chart'))!;
        const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
        for (let n = walker.nextNode(); n; n = walker.nextNode()) {
          if (!n.textContent?.includes('old chart')) continue;
          for (let e = n.parentElement; e && e !== line.parentElement; e = e.parentElement) if (getComputedStyle(e).textDecorationLine.includes('underline')) return getComputedStyle(e).textDecorationStyle;
          return null;
        }
        return 'no text';
      });
      expect(own, `${where}: the link's own underline on unmarked link text`).toBe('solid');
    }
  });

  test('on the active line and around hidden markup (`**Kai**` marks Kai), in scenes and in entries', async ({ page }) => {
    const u = await marginScene(page, 'A line about **Kai** and _Mara_.\n\nAnother line: Sumi.\n', 'Markup Test');
    await setCaret(page, (await cmDoc(page)).indexOf('Another'));
    await expect(u.line('A line about').locator('.cm-codex-mention')).toHaveText(['Kai', 'Mara']);
    await setCaret(page, 3);
    await expect(u.line('A line about').locator('.cm-codex-mention')).toHaveText(['Kai', 'Mara']);
    await openEntry(page, 'Kai Asano');
    await expect(u.marks(CAST.shiomi)).toHaveText(['Shiomi Harbour']);
  });

  test('styled like the mockup .cx: dotted 1.5 px underline offset 5 px in the ink at 70 %, text colour unchanged; hover tints 14 %', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const mark = u.marks(CAST.mara).first();
    const s = await mark.evaluate((el) => {
      const cs = getComputedStyle(el);
      const parent = getComputedStyle(el.parentElement!);
      return {
        line: cs.textDecorationLine,
        style: cs.textDecorationStyle,
        thickness: cs.textDecorationThickness,
        offset: cs.textUnderlineOffset,
        decoColor: cs.textDecorationColor,
        color: cs.color,
        parentColor: parent.color,
        bg: cs.backgroundColor,
      };
    });
    expect(s).toMatchObject({ line: 'underline', style: 'dotted', thickness: '1.5px', offset: '5px' });
    expect(s.color).toBe(s.parentColor);
    expect(s.decoColor).toMatch(/0\.7\)$|\/ 0\.7\)$/);
    await mark.hover();
    await expect.poll(() => mark.evaluate((el) => getComputedStyle(el).backgroundColor)).not.toBe(s.bg);
    const place = await page.evaluate(async () => {
      const probe = document.createElement('span');
      probe.className = 'cm-codex-mention';
      probe.dataset.kind = 'place';
      document.querySelector('[data-testid="editor-host"] .cm-content')!.appendChild(probe);
      const c = getComputedStyle(probe).textDecorationColor;
      probe.remove();
      return c;
    });
    expect(place).not.toBe(s.decoColor);
  });

  test('in focus mode the underline takes --ink-dim', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const before = await u.marks(CAST.mara).first().evaluate((el) => getComputedStyle(el).textDecorationColor);
    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect.poll(() => u.marks(CAST.mara).first().evaluate((el) => getComputedStyle(el).textDecorationColor)).not.toBe(before);
  });

  test('a pattern change re-decorates without reloading the doc or moving the caret', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await setCaret(page, 40);
    const sel = await cmSelection(page);
    const mark = await ipcMark(page);
    const file = (await mock.disk(page))['codex/characters/Kai Asano.md'];
    await mock.externalCodexEdit(page, 'codex/characters/Kai Asano.md', file.replace('aliases: [Kai]', 'aliases: [Kai, timetable]'));
    await expect(u.marks(CAST.kai)).toContainText(['timetable']);
    expect(await cmSelection(page)).toEqual(sel);
    expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
  });
});

test.describe('derived, never written (M4 #7)', () => {
  test('opening, scrolling, typing next to mentions and creating / renaming / deleting entries change no other bytes', async ({ page }) => {
    const u = await openSample(page);
    const scenes = async () => Object.fromEntries(Object.entries(await mock.disk(page)).filter(([p]) => p.startsWith('manuscript/')));
    await mock.externalAdd(page, 'Chapter 1: The Last Ferry', 'Long Mentions', [...Array(14).fill(FILLER), 'Kai and Mara, and Sumi.'].join('\n\n') + '\n');
    const before = await scenes();
    const mark = await ipcMark(page);
    let scrolled = 0;
    for (const t of ['Platform at Dusk', 'Lanterns on the Water', 'Cap Pos', 'Toko Alat Tulis Kisaragi', 'Long Mentions']) {
      await openScene(page, t);
      const top = await page.locator('[data-testid="write-view"] .scroller').evaluate((el) => {
        el.scrollTop = el.scrollHeight;
        return el.scrollTop;
      });
      scrolled = Math.max(scrolled, top);
      await page.waitForTimeout(100);
    }
    expect(scrolled, 'some scene scrolled').toBeGreaterThan(0);
    await openScene(page, 'Platform at Dusk');
    const at = (await cmDoc(page)).indexOf('Mara') + 4;
    await setCaret(page, at);
    await page.keyboard.type('h');
    await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 6000 });
    const id = await createEntryFromSelection(page, 'timetable');
    await expect(u.marks(id).first()).toBeVisible();
    await openEntry(page, 'timetable');
    await u.sceneTitle.click();
    await expect(u.sceneTitleInput).toBeFocused();
    await page.keyboard.press('End');
    await page.keyboard.type(' board');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'node_rename', { since: mark });
    await expect(u.codexRowId(id)).toContainText('timetable board');
    await openScene(page, 'Platform at Dusk');
    await mock.externalCodexEdit(page, 'codex/items/The Brass Lantern.md', null);
    await page.waitForTimeout(400);
    const after = await scenes();
    const changed = Object.keys(after).filter((p) => after[p] !== before[p]);
    expect(changed).toHaveLength(1);
    expect(changed[0]).toMatch(/\/Platform at Dusk\.md$/);
    expect(after[changed[0]].replace('Marah', 'Mara')).toBe(before[changed[0]]);
    const writes = (await callsSince(page, 'doc_write', mark)).map((c) => (c.args as { id: string }).id);
    expect(new Set(writes)).toEqual(new Set([await mock.findId(page, 'Platform at Dusk')]));
    expect(await callsSince(page, 'doc_set_meta', mark)).toEqual([]);
  });
});

test.describe('the hover card (M4 #11)', () => {
  test.use({ viewport: { width: 1100, height: 820 } });

  test('300 ms on a mark: kind, name, summary, "Appears in N scenes" and Open; out and Esc hide it; keys stay in the editor', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await u.editor.click();
    const mark = u.marks(CAST.kai).first();
    const m0 = await ipcMark(page);
    await mark.hover();
    await expect(u.codexHover).toBeVisible();
    await expect(u.codexHover).toHaveAttribute('data-entry-id', CAST.kai);
    await expect(u.codexHover).toContainText('Character');
    await expect(u.codexHover).toContainText('Kai Asano');
    await expect(u.codexHover).toContainText('childhood friend');
    const n = (await mock.mentions(page, CAST.kai)).length;
    await expect(u.codexHover).toContainText(`Appears in ${n} scenes`);
    await expect(u.codexHoverOpen).toBeVisible();
    await expect(u.editor).toBeFocused();
    const caps = await u.codexHover.getByText('Character', { exact: true }).evaluate((el) => {
      const cs = getComputedStyle(el);
      return cs.fontVariantCaps + ' ' + cs.textTransform;
    });
    expect(caps).toMatch(/small-caps|all-small-caps|uppercase/);
    expect(await axe(page, '[data-testid="codex-hover"]')).toEqual([]);
    await page.mouse.move(5, 5);
    await expect(u.codexHover).toBeHidden();
    await mark.hover();
    await expect(u.codexHover).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.codexHover).toBeHidden();
    await expect(u.editor).toBeFocused();
    const calls = (await appCalls(page, m0)).map((c) => c.cmd);
    expect(calls.filter((c) => c !== 'mentions')).toEqual([]);
    expect(calls.filter((c) => c === 'mentions').length).toBeLessThanOrEqual(1);
  });

  test('review fix: typing or moving the caret hides it (a pointer left where the caret was put)', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const mark = u.marks(CAST.kai).first();
    const box = (await mark.boundingBox())!;
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    await expect(u.codexHover).toBeVisible();
    await page.keyboard.type(' and then');
    await expect(u.codexHover).toBeHidden();
    await page.waitForTimeout(500);
    await expect(u.codexHover).toBeHidden();
    await page.mouse.move(5, 5);
    await u.marks(CAST.mara).first().hover();
    await expect(u.codexHover).toBeVisible();
    await page.keyboard.press('ArrowDown');
    await expect(u.codexHover).toBeHidden();
  });

  test('no summary shows a quiet "No summary"; Open opens the entry', async ({ page }) => {
    const u = await openSample(page);
    const file = (await mock.disk(page))['codex/characters/Tokio.md'];
    await mock.externalCodexEdit(page, 'codex/characters/Tokio.md', file.replace(/^summary: .*\n/m, '').replace('aliases: [the ferryman]', 'aliases: [the ferryman, clerk]'));
    await openScene(page, 'Platform at Dusk');
    await u.marks(CAST.tokio).first().hover();
    await expect(u.codexHover).toContainText('No summary');
    await u.codexHoverOpen.click();
    await expect(u.deskEntry).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Tokio');
  });
});

test.describe('the margin card (M4 #12, §14 #15)', () => {
  test.use({ viewport: { width: 1280, height: 820 } });

  test('anchored to the caret line: header at the line (±4 px), leader from the column edge to the card, no IPC', async ({ page }) => {
    const u = await marginScene(page);
    const m0 = await ipcMark(page);
    const at = await caretOnMention(page, CAST.kai);
    await expect(u.codexCard).toBeVisible();
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
    await expect(u.codexCard).toHaveAttribute('data-line', String(at.line));
    await expect(u.codexCard).toContainText('Kai Asano');
    await expect(u.codexCard).toContainText('childhood friend');
    await expect(u.codexLeader).toHaveCount(1);
    await page.waitForTimeout(400);
    const g = await marginCardGeometry(page);
    expect(g.lineMiddle).not.toBeNull();
    const floor = g.synopsisNote!.y + g.synopsisNote!.height + NOTE_GAP;
    if (g.lineMiddle! - 12 >= floor) expect(Math.abs(g.header!.y - (g.lineMiddle! - 12))).toBeLessThanOrEqual(4);
    else expect(Math.abs(g.card!.y - floor)).toBeLessThanOrEqual(4);
    expect(g.leader).not.toBeNull();
    const ends = [g.leader!.start, g.leader!.end].sort((a, b) => a.x - b.x);
    expect(Math.abs(ends[0].x - g.columnRight)).toBeLessThanOrEqual(8);
    expect(Math.abs(ends[0].y - g.lineMiddle!)).toBeLessThanOrEqual(4);
    expect(Math.abs(ends[1].x - g.card!.x)).toBeLessThanOrEqual(8);
    const stroke = await u.codexLeader.evaluate((el) => ({ w: getComputedStyle(el).strokeWidth, c: getComputedStyle(el).stroke }));
    expect(stroke.w).toBe('1px');
    expect(stroke.c).not.toBe('none');
    expect(await appCalls(page, m0)).toEqual([]);
    expect(await axe(page, '[data-testid="codex-card"]')).toEqual([]);
  });

  test('which entry: under the caret, else the nearest before it on the line, else the line\'s first; re-anchors and hides', async ({ page }) => {
    const u = await marginScene(page);
    await page.mouse.move(2, 2);
    const m0 = await ipcMark(page);
    const sumi = await caretOnMention(page, CAST.sumi);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
    const doc = await cmDoc(page);
    const lineStart = doc.indexOf('Mara and Sumi');
    await setCaret(page, lineStart + 'Mara and Sumi laughed at the same'.length);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
    await setCaret(page, lineStart);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.mara);
    await expect(u.codexCard).toHaveAttribute('data-line', String(sumi.line));
    const kai = await caretOnMention(page, CAST.kai);
    await expect(u.codexCard).toHaveAttribute('data-line', String(kai.line));
    await setCaret(page, 5);
    await expect(u.codexCard).toBeHidden();
    expect(await appCalls(page, m0)).toEqual([]);
  });

  for (const details of ['folded', 'unfolded'] as const) {
    test(`never moves the synopsis or the Details toggle (probed every frame, Details ${details}); sits below the synopsis note`, { tag: '@motion' }, async ({ page }) => {
      test.slow();
      if (details === 'unfolded') await page.setViewportSize({ width: 1440, height: 900 });
      const u = await marginScene(page);
      if (details === 'unfolded') {
        await openDetails(page);
        await caretOnMention(page, CAST.kai);
        await scrollUntilCard(page);
      }
      await setCaret(page, 3);
      await expect(u.codexCard).toBeHidden();
      await notesSettled(page);
      await startProbe(
        page,
        `JSON.stringify(['inspector-synopsis','margin-details-toggle'].map(t => { const r = document.querySelector('[data-testid="'+t+'"]')?.getBoundingClientRect(); return r ? [r.x, r.y, r.width, r.height].map(v => Math.round(v * 10) / 10) : null; }))`,
      );
      await caretOnMention(page, CAST.sumi);
      if (details === 'folded') await expect(u.codexCard).toBeVisible();
      await page.waitForTimeout(350);
      await caretOnMention(page, CAST.kai);
      await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
      await expect(u.codexCard).toBeVisible();
      await page.waitForTimeout(350);
      await setCaret(page, 3);
      await expect(u.codexCard).toBeHidden();
      await page.waitForTimeout(350);
      const samples = await stopProbe<string>(page);
      expect(samples.length).toBeGreaterThan(20);
      const moves: string[] = [];
      samples.forEach((v, i) => (i === 0 || v !== samples[i - 1]) && moves.push(`frame ${i} of ${samples.length}: ${v}`));
      expect(new Set(samples).size, `the synopsis and Details boxes in every frame (${moves.join(' → ')})`).toBe(1);
      await caretOnMention(page, CAST.kai);
      await page.waitForTimeout(350);
      const g = await marginCardGeometry(page);
      await expect(u.codexCard).toBeVisible();
      expect(g.card!.y).toBeGreaterThanOrEqual(g.synopsisNote!.y + g.synopsisNote!.height + NOTE_GAP - 1);
    });
  }

  test('a line higher than the synopsis note\'s foot puts the card 22 px below it, the leader still at the line', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await marginScene(page);
    await openDetails(page);
    await caretOnMention(page, CAST.kai);
    await page.mouse.move(2, 2);
    await scrollUntilCard(page);
    await page.waitForTimeout(350);
    const g = await marginCardGeometry(page);
    const floor = g.synopsisNote!.y + g.synopsisNote!.height + NOTE_GAP;
    expect(g.lineMiddle! - 12, 'the line is above the floor').toBeLessThan(floor);
    expect(Math.abs(g.card!.y - floor)).toBeLessThanOrEqual(4);
    const ends = [g.leader!.start, g.leader!.end].sort((a, b) => a.x - b.x);
    expect(Math.abs(ends[0].y - g.lineMiddle!), 'the leader starts at the line').toBeLessThanOrEqual(4);
    expect(Math.abs(ends[0].x - g.columnRight)).toBeLessThanOrEqual(8);
    expect(Math.abs(ends[1].y - (g.card!.y + 9))).toBeLessThanOrEqual(4);
  });

  test('review fix: after switching scenes, unfolding Details never leaves the card over it', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await openScene(page, 'Platform at Dusk');
    await caretOnMention(page, CAST.mara);
    await expect(u.codexCard).toBeVisible();
    await page.waitForTimeout(350);
    await openDetails(page);
    await page.waitForTimeout(350);
    const g = await marginCardGeometry(page);
    if (await u.codexCard.isVisible()) expect(g.card!.y).toBeGreaterThanOrEqual(g.synopsisNote!.y + g.synopsisNote!.height + NOTE_GAP - 1);
    else await expect(u.codexCard).toBeHidden();
    const fieldBox = (await page.locator('[data-testid="inspector"]').boundingBox())!;
    const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest('[data-testid="codex-card"]') !== null, [fieldBox.x + 20, fieldBox.y + fieldBox.height - 20] as const);
    expect(hit).toBe(false);
  });

  test('near the bottom it lifts above the target meter (the line in view, the leader at it)', async ({ page }) => {
    const body = [...Array(14).fill(FILLER), 'At the very end, Kai.'].join('\n\n') + '\n';
    const u = await marginScene(page, body, 'Bottom Test');
    const scroller = page.locator('[data-testid="write-view"] .scroller');
    await scroller.evaluate((el) => (el.scrollTop = el.scrollHeight));
    expect(await scroller.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
    await caretOnMention(page, CAST.kai);
    await expect(u.codexCard).toBeVisible();
    await page.waitForTimeout(350);
    const vh = page.viewportSize()!.height;
    let g = await marginCardGeometry(page);
    await scroller.evaluate((el, d) => (el.scrollTop -= d), vh - 60 - g.lineMiddle!);
    await page.waitForTimeout(350);
    g = await marginCardGeometry(page);
    expect(g.lineMiddle!, 'the line is on screen').toBeGreaterThan(vh - 120);
    expect(g.lineMiddle!).toBeLessThan(vh);
    expect(g.meter).not.toBeNull();
    expect(g.lineMiddle! - 12 + g.card!.height, 'aligned to the line it would cover the meter').toBeGreaterThan(g.meter!.y);
    expect(g.card!.y + g.card!.height).toBeLessThanOrEqual(g.meter!.y - METER_GAP + 1);
    const ends = [g.leader!.start, g.leader!.end].sort((a, b) => a.x - b.x);
    expect(Math.abs(ends[0].y - g.lineMiddle!), 'the leader starts at the line').toBeLessThanOrEqual(4);
  });

  test('P1.5-margin #9: the pointer first (data-source=pointer), the caret line otherwise (caret)', async ({ page }) => {
    const u = await marginScene(page);
    await page.mouse.move(2, 2);
    const kai = await caretOnMention(page, CAST.kai);
    await expect(u.codexCard).toHaveAttribute('data-source', 'caret');
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
    const m0 = await ipcMark(page);
    const p = await pointOfText(page, 'Sumi');
    await page.mouse.move(p.x, p.y);
    await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
    await expect(u.codexCard).not.toHaveAttribute('data-line', String(kai.line));
    await notesSettled(page);
    expectNotesPlaced(await notesGeometry(page), 'pointer on Sumi');
    await page.mouse.move(2, 2);
    await expect(u.codexCard).toHaveAttribute('data-source', 'caret', { timeout: 2000 });
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
    await expect(u.codexCard).toHaveAttribute('data-line', String(kai.line));
    await setCaret(page, 3);
    await expect(u.codexCard).toBeHidden();
    await page.mouse.move(p.x, p.y);
    await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    await expect(u.codexCard).toBeVisible();
    expect(await appCalls(page, m0).then((c) => c.map((x) => x.cmd).filter((x) => x !== 'mentions'))).toEqual([]);
  });

  test('P1.5-margin #9: 400 ms grace after leaving the mark; kept while the pointer is on the card', async ({ page }) => {
    const u = await marginScene(page);
    await page.mouse.move(2, 2);
    await caretOnMention(page, CAST.kai);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
    const p = await pointOfText(page, 'Sumi');
    await page.mouse.move(p.x, p.y);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
    await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    await page.evaluate(() => {
      const w = window as unknown as { __grace: { out: number; switched: number } };
      const g = (w.__grace = { out: 0, switched: 0 });
      document.querySelector('[data-testid="editor-host"] .cm-content')!.addEventListener(
        'mouseout',
        (e) => {
          const off = (e.target as Element).closest('.cm-codex-mention') && !((e as MouseEvent).relatedTarget as Element | null)?.closest?.('.cm-codex-mention');
          if (off && !g.out) g.out = performance.now();
        },
        true,
      );
      const layer = document.querySelector('[data-testid="margin-notes"]')!;
      const mo = new MutationObserver(() => {
        if (g.switched) return;
        if (document.querySelector('[data-testid="codex-card"]')?.getAttribute('data-entry-id') !== 'sumiksrg') {
          g.switched = performance.now();
          mo.disconnect();
        }
      });
      mo.observe(layer, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-entry-id'] });
    });
    const away = await pointOfText(page, 'flat stones');
    await page.mouse.move(away.x, away.y);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai, { timeout: 2000 });
    await expect(u.codexCard).toHaveAttribute('data-source', 'caret');
    const grace = await page.evaluate(() => (window as unknown as { __grace: { out: number; switched: number } }).__grace);
    expect(grace.out, 'the pointer left the mark').toBeGreaterThan(0);
    const held = grace.switched - grace.out;
    expect(held, 'Sumi\'s card held ~400 ms after the pointer left the mark').toBeGreaterThanOrEqual(380);
    expect(held, 'then back to the caret\'s mention').toBeLessThanOrEqual(800);
    await page.mouse.move(p.x, p.y);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
    await page.waitForTimeout(350);
    const card = (await u.codexCard.boundingBox())!;
    await page.mouse.move(card.x + card.width / 2, card.y + 12, { steps: 8 });
    await expect(u.codexCard).toHaveClass(/\bhot\b/);
    await page.waitForTimeout(900);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
    await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    await expect(u.codexCardOpen).toBeVisible();
    await page.mouse.move(2, 2);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai, { timeout: 2000 });
  });

  test.describe('seed mockup (dense prose)', () => {
    test.use({ mockConfig: { seed: 'mockup' } });
    test('P1.5-margin #9: on the way from a mark to its card, crossing other marks keeps the card (hover intent)', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      const doc = await cmDoc(page);
      await setCaret(page, doc.indexOf('Below her'));
      await page.mouse.move(2, 2);
      await expect(u.codexCard).toBeHidden();
      const from = await pointOfText(page, 'Shiomi');
      const sumi = await pointOfText(page, 'Sumi');
      await page.evaluate(() => {
        const w = window as unknown as { __crossed: [string, string, number][] };
        w.__crossed = [];
        const content = document.querySelector('[data-testid="editor-host"] .cm-content')!;
        for (const type of ['mouseover', 'mouseout'])
          content.addEventListener(type, (e) => {
            const id = (e.target as Element).closest?.('.cm-codex-mention')?.getAttribute('data-entry-id');
            if (id) w.__crossed.push([type, id, performance.now()]);
          });
      });
      const cross = async (): Promise<number> => {
        await page.mouse.move(from.x, from.y, { steps: 4 });
        await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.shiomi);
        await notesSettled(page);
        await page.waitForTimeout(350);
        await expect(page.getByTestId('codex-hover')).toHaveCount(0);
        const open = (await u.codexCardOpen.boundingBox())!;
        await page.evaluate(() => ((window as unknown as { __crossed: unknown[] }).__crossed.length = 0));
        await page.mouse.move(sumi.x, sumi.y, { steps: 1 });
        await page.mouse.move(open.x + open.width / 2, open.y + open.height / 2, { steps: 1 });
        const crossed = await page.evaluate(() => (window as unknown as { __crossed: [string, string, number][] }).__crossed);
        const inAt = crossed.find(([t, id]) => t === 'mouseover' && id === CAST.sumi)?.[2];
        const outAt = crossed.find(([t, id]) => t === 'mouseout' && id === CAST.sumi)?.[2];
        expect(inAt, `crossed Sumi's mark: ${JSON.stringify(crossed)}`).toBeDefined();
        expect(outAt).toBeDefined();
        return outAt! - inAt!;
      };
      let dwell = Infinity;
      for (let i = 0; i < 4 && dwell >= 150; i++) dwell = await cross();
      expect(dwell, 'the pointer only passed over Sumi (shorter than the 150 ms hover intent)').toBeLessThan(150);
      await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.shiomi);
      await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
      await expect(u.codexCard).toHaveAttribute('data-hot', 'true');
      await page.waitForTimeout(600);
      await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.shiomi);
      await page.mouse.move(sumi.x, sumi.y, { steps: 4 });
      await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
      await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    });
  });

  test('hovering the card lights the mark and the other way round; Open opens the entry', async ({ page }) => {
    const u = await marginScene(page);
    await caretOnMention(page, CAST.kai);
    await expect(u.codexCard).toBeVisible();
    await u.codexCard.hover();
    await expect(u.marks(CAST.kai).first()).toHaveClass(/hot/);
    await page.mouse.move(5, 5);
    await expect(u.marks(CAST.kai).first()).not.toHaveClass(/hot/);
    await u.marks(CAST.kai).first().hover();
    await expect(u.codexCard).toHaveClass(/hot/);
    await u.codexCardOpen.click();
    await expect(u.deskEntry).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Kai Asano');
  });

  test('alpha.2 U6: with the margin shown, a mark under the pointer lights its card (+ "Appears in N scenes"), no hover card', async ({ page }) => {
    const u = await marginScene(page);
    await setCaret(page, 0);
    const mark = u.marks(CAST.kai).first();
    await mark.hover();
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
    await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    await expect(u.codexCard).toHaveClass(/hot/);
    const n = (await mock.mentions(page, CAST.kai)).length;
    await expect(page.getByTestId('codex-card-appears')).toHaveText(`Appears in ${n} scenes`);
    await page.waitForTimeout(450);
    await expect(u.codexHover).toHaveCount(0);
    await page.mouse.move(5, 5);
    await caretOnMention(page, CAST.kai);
    await expect(u.codexCard).toHaveAttribute('data-source', 'caret');
    await expect(page.getByTestId('codex-card-appears')).toHaveCount(0);
  });

  test('alpha.2 U6: in Focus the margin is away, so the hover card shows; marks have no underline until the pointer is on them', async ({ page }) => {
    const u = await marginScene(page);
    await setCaret(page, 0);
    await u.focusToggle.click();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await page.mouse.move(5, 5);
    const mark = u.marks(CAST.kai).first();
    const underline = () => mark.evaluate((el) => getComputedStyle(el).textDecorationColor);
    expect(await underline()).toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
    await mark.hover();
    await expect(u.codexHover).toBeVisible();
    await expect.poll(underline).not.toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
  });

  test('hidden in focus mode and below 1,181 px', async ({ page }) => {
    const u = await marginScene(page);
    await caretOnMention(page, CAST.kai);
    await expect(u.codexCard).toBeVisible();
    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.codexCard).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.codexCard).toBeVisible();
    await page.setViewportSize({ width: 1180, height: 820 });
    await expect(u.codexCard).toBeHidden();
    await page.setViewportSize({ width: 1181, height: 820 });
    await expect(u.codexCard).toBeVisible();
  });
});

test.describe('M6a CriticMarkup and mentions', () => {
  test('no mark inside a comment, a deletion or a substitution\'s old side; the new side and plain text are still marked', async ({ page }) => {
    await openSample(page);
    const body = 'Mara {--and Kai--} walked {~~Sumi~>Tokio~~} home.\n';
    const u = await sceneWith(page, 'Critic Marks', body);
    await expect(u.marks().first()).toBeVisible();
    await setCaret(page, 3);
    const marked = (await markRanges(page)).map((m) => m.text);
    expect(marked).toContain('Mara');
    expect(marked).toContain('Tokio');
    expect(marked).not.toContain('Kai');
    expect(marked).not.toContain('Sumi');
    const mentions = async (id: string) => (await mock.mentions(page, id)).map((m) => m.title);
    expect(await mentions(CAST.mara)).toContain('Critic Marks');
    expect(await mentions(CAST.tokio)).toContain('Critic Marks');
    expect(await mentions(CAST.kai)).not.toContain('Critic Marks');
    expect(await mentions(CAST.sumi)).not.toContain('Critic Marks');
  });

  test.describe('seed annotated', () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

    test('a comment typed through the note ("Ask Kai") draws no mention mark inside its text, with the caret on its line', async ({ page }) => {
      const u = await openAnnotated(page);
      await selectByDrag(page, 'Mara lifted');
      await page.keyboard.press('Control+Alt+m');
      await expect(page.locator('[data-note-id="comment-2"] [data-testid="comment-text"]')).toBeFocused();
      await page.keyboard.type('Ask Kai', { delay: 15 });
      await page.keyboard.press('Enter');
      await expect(u.editor).toBeFocused();
      const doc = await cmDoc(page);
      expect(doc).toContain('{==Mara lifted==}{>>Ask Kai<<}');
      const a = doc.indexOf('Ask Kai');
      const b = a + 'Ask Kai'.length;
      await setCaret(page, doc.indexOf('Mara lifted') + 2);
      await expect(u.marks(CAST.mara).first()).toBeVisible();
      const marks = await markRanges(page);
      expect(marks.filter((m) => m.from < b && m.to > a), 'marks overlapping the comment text').toEqual([]);
      expect(marks.some((m) => m.entry === CAST.mara && m.from === doc.indexOf('Mara lifted')), 'the highlighted text is still marked').toBe(true);
      expect(marks.some((m) => m.entry === CAST.kai), 'Kai elsewhere in the scene is still marked').toBe(true);
    });
  });

  test('"Appears in": a scene whose only mention of Sumi is inside a comment is not listed', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalAdd(page, 'Chapter 1: The Last Ferry', 'Only Comment', 'Rain.{>>Sumi would know<<}\n');
    await mock.externalAdd(page, 'Chapter 1: The Last Ferry', 'Plain Mention', 'Rain. Sumi would know.\n');
    await expect(u.node('Only Comment')).toBeVisible();
    await expect.poll(async () => (await mock.mentions(page, CAST.sumi)).map((m) => m.title)).toContain('Plain Mention');
    expect((await mock.mentions(page, CAST.sumi)).map((m) => m.title)).not.toContain('Only Comment');
    await openEntry(page, 'Sumi Kisaragi');
    const plain = (await mock.findId(page, 'Plain Mention'))!;
    const only = (await mock.findId(page, 'Only Comment'))!;
    await expect(u.appearsRow(plain)).toBeVisible();
    await expect(u.appearsRow(only)).toHaveCount(0);
  });
});

test.describe('Lore: linking (M7b #21)', () => {
  test.use({ mockConfig: { seed: 'lore', settings: { hintsSeen: ['bubble'] } } });

  const FEST = 'lorefest';
  const FERRY = 'loreferr';
  const FERRY_FILE = 'codex/lore/The ferry stopped in 1978.md';
  const ferryTraces = (page: Page) => page.locator(`[data-testid="editor-host"] [data-entry-id="${FERRY}"], [data-testid="codex-card"][data-entry-id="${FERRY}"], [data-testid="codex-hover"][data-entry-id="${FERRY}"]`);
  const sceneTitles = async (page: Page) => {
    const out: string[] = [];
    const walk = (n: { kind: string; title: string; children: unknown[] }) => (n.kind === 'doc' ? out.push(n.title) : (n.children as (typeof n)[]).forEach(walk));
    walk((await mock.tree(page)).manuscript);
    return out;
  };
  const occurrences = (body: string, phrase: string) => [...body.matchAll(new RegExp(`(?<![\\p{L}\\p{N}])${phrase}(?![\\p{L}\\p{N}])`, 'giu'))].length;
  const scrollSteps = async (page: Page, each: () => Promise<void>) => {
    const scroller = page.locator('[data-testid="editor-host"] .cm-scroller');
    await each();
    const max = await scroller.evaluate((el) => el.scrollHeight - el.clientHeight);
    for (let y = 0; y <= max; y += 300) {
      await scroller.evaluate((el, top) => (el.scrollTop = top), y);
      await each();
    }
  };

  test('in every sample scene each "paper lanterns" is a lore mark of Lantern festival, and the unlinked entry never underlines', async ({ page }) => {
    const u = await openSample(page);
    const titles = await sceneTitles(page);
    expect(titles.length).toBeGreaterThanOrEqual(5);
    const holders: string[] = [];
    for (const title of titles) {
      await openScene(page, title);
      const body = await mock.body(page, title);
      const want = occurrences(body!, 'paper lanterns');
      if (want) holders.push(title);
      await scrollSteps(page, async () => {
        await expect(ferryTraces(page), `${title}: marks of the unlinked entry`).toHaveCount(0);
      });
      await expect.poll(() => u.marks(FEST).count(), { message: `${title}: marks of Lantern festival` }).toBe(want);
      for (const m of await u.marks(FEST).all()) {
        await expect(m).toHaveAttribute('data-kind', 'lore');
        expect((await m.textContent())!.toLowerCase()).toBe('paper lanterns');
      }
    }
    expect(holders, 'at least one sample scene says "paper lanterns"').not.toEqual([]);
    await u.spineCodex.click();
    await openEntry(page, 'Lantern festival');
    const tree = await mock.tree(page);
    const ids = holders.map((h) => {
      const find = (n: { id: string; title: string; children: unknown[] }): string | undefined => (n.title === h ? n.id : (n.children as (typeof n)[]).map(find).find(Boolean));
      return find(tree.manuscript)!;
    });
    expect((await u.appearsRows.evaluateAll((els) => els.map((e) => e.getAttribute('data-doc-id')))).sort()).toEqual([...ids].sort());
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
  });

  test('the hover card and the margin card read "Lore" in fuji with the summary', async ({ page }) => {
    const wide = page.viewportSize()!;
    await page.setViewportSize({ width: 1100, height: 820 });
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await u.editor.click();
    const mark = u.marks(FEST).first();
    await mark.hover();
    await expect(u.codexHover).toBeVisible();
    await expect(u.codexHover).toHaveAttribute('data-entry-id', FEST);
    await expect(u.codexHover).toContainText(t('en', 'codex.kind.lore'));
    await expect(u.codexHover).toContainText('Every Obon the harbour floats paper lanterns');
    const fuji = await resolveColour(page, 'var(--fuji)');
    expectSameColour(await u.codexHover.getByText(t('en', 'codex.kind.lore'), { exact: true }).evaluate((el) => getComputedStyle(el).color), fuji, 'the hover card\'s kind');
    await page.mouse.move(5, 5);
    await expect(u.codexHover).toBeHidden();
    await page.setViewportSize(wide);
    await caretOnMention(page, FEST);
    await expect(u.codexCard).toBeVisible();
    await expect(u.codexCard).toHaveAttribute('data-entry-id', FEST);
    await expect(u.codexCard).toContainText(t('en', 'codex.kind.lore'));
    await expect(u.codexCard).toContainText('Every Obon the harbour floats paper lanterns');
  });

  test('typing "The last ferry left." into a scene marks nothing of the unlinked entry; its desk says linking is off', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await expect(ferryTraces(page)).toHaveCount(0);
    await openScene(page, 'Kai Returns');
    await u.editor.click();
    await page.keyboard.type('The last ferry left.');
    await expect(u.editor).toContainText('The last ferry left.');
    await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 6000 });
    await expect(ferryTraces(page)).toHaveCount(0);
    await u.spineCodex.click();
    await openEntry(page, 'The ferry stopped in 1978');
    await expect(page.getByTestId('appears-off')).toBeVisible();
    await expect(u.appearsRows).toHaveCount(0);
    expect(await mock.mentions(page, FERRY)).toEqual([]);
  });

  test('entry-link on: one codex_set, the link: false line goes, the scenes are marked; off again: the line is back and the marks go', async ({ page }) => {
    const u = await openSample(page);
    const scenesBefore = Object.fromEntries(Object.entries(await mock.disk(page)).filter(([p]) => p.startsWith('manuscript/')));
    await u.spineCodex.click();
    await openEntry(page, 'The ferry stopped in 1978');
    const original = (await mock.disk(page))[FERRY_FILE];
    expect(original).toContain('link: false\n');
    let mark = await ipcMark(page);
    await page.getByTestId('entry-link').click();
    await waitForIpc(page, 'codex_set', { since: mark });
    expect((await callsSince(page, 'codex_set', mark)).map((e) => e.args)).toEqual([{ id: FERRY, patch: { link: true } }]);
    expect(diffLines(original, (await mock.disk(page))[FERRY_FILE])).toEqual({ removed: ['link: false'], added: [] });
    await expect(page.getByTestId('appears-off')).toHaveCount(0);
    await expect.poll(() => u.appearsRows.count()).toBe((await mock.mentions(page, FERRY)).length);
    expect((await mock.mentions(page, FERRY)).length).toBeGreaterThanOrEqual(2);
    await openScene(page, 'Platform at Dusk');
    await expect.poll(() => u.marks(FERRY).count(), { timeout: 300 }).toBe(1);
    await expect(u.marks(FERRY).first()).toHaveText(/last ferry/i);
    await expect(u.marks(FERRY).first()).toHaveAttribute('data-kind', 'lore');
    await u.spineCodex.click();
    await openEntry(page, 'The ferry stopped in 1978');
    mark = await ipcMark(page);
    await page.getByTestId('entry-link').click();
    await waitForIpc(page, 'codex_set', { since: mark });
    expect((await mock.disk(page))[FERRY_FILE]).toBe(original);
    await openScene(page, 'Platform at Dusk');
    await expect(u.marks(FERRY)).toHaveCount(0);
    expect(Object.fromEntries(Object.entries(await mock.disk(page)).filter(([p]) => p.startsWith('manuscript/')))).toEqual(scenesBefore);
  });

  test('with the scene open, the entry\'s linking switched on from outside marks "last ferry" within 300 ms: no doc_read, caret and scroll kept', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await expect(u.marks(FERRY)).toHaveCount(0);
    await setCaret(page, 40);
    const sel = await cmSelection(page);
    const scroll = await page.locator('[data-testid="editor-host"] .cm-scroller').evaluate((el) => el.scrollTop);
    const mark = await ipcMark(page);
    const file = (await mock.disk(page))[FERRY_FILE];
    await page.evaluate((ferry) => {
      const w = window as unknown as { __linkMs: { t0: number; t1: number } };
      w.__linkMs = { t0: 0, t1: 0 };
      const done = () => document.querySelectorAll(`[data-testid="editor-host"] .cm-codex-mention[data-entry-id="${ferry}"]`).length === 1;
      new MutationObserver((_, obs) => {
        if (w.__linkMs.t0 && !w.__linkMs.t1 && done()) {
          w.__linkMs.t1 = performance.now();
          obs.disconnect();
        }
      }).observe(document.querySelector('[data-testid="editor-host"]')!, { subtree: true, childList: true, attributes: true, characterData: true });
    }, FERRY);
    await page.evaluate(
      ([p, t]) => {
        (window as unknown as { __linkMs: { t0: number } }).__linkMs.t0 = performance.now();
        return window.__kalemMock!.externalCodexEdit(p, t);
      },
      [FERRY_FILE, file.replace('link: false\n', '')] as const,
    );
    await expect(u.marks(FERRY)).toHaveCount(1);
    const linkMs = await page.evaluate(() => {
      const m = (window as unknown as { __linkMs: { t0: number; t1: number } }).__linkMs;
      return { t0: m.t0, t1: m.t1 };
    });
    expect(linkMs.t1, 'the mark landed after t0 was stamped (t1 === 0 is a failure, not a pass)').toBeGreaterThan(0);
    expect(linkMs.t1 - linkMs.t0, 'external linking change → marked (ms)').toBeLessThanOrEqual(300);
    expect(await cmSelection(page)).toEqual(sel);
    expect(await page.locator('[data-testid="editor-host"] .cm-scroller').evaluate((el) => el.scrollTop)).toBe(scroll);
    expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
    await mock.externalCodexEdit(page, FERRY_FILE, file);
    await expect(u.marks(FERRY)).toHaveCount(0);
  });
});

test.describe('Lore: create from the selection (M7b #22)', () => {
  test.use({ mockConfig: { seed: 'lore', settings: { hintsSeen: ['bubble'] } } });

  test('"curfew bell" + Ctrl+Shift+E › Lore › Enter: codex/lore/curfew bell.md from the lore sheet, marked and carded within 300 ms, the scene\'s bytes unchanged', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Kai Returns');
    await u.editor.click();
    await page.keyboard.type('The curfew bell rang twice.');
    await expect(u.editor).toContainText('The curfew bell rang twice.');
    await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 6000 });
    await selectText(page, 'curfew bell');
    await openCreateEntry(page);
    await expect(u.codexCreateName).toHaveValue('curfew bell');
    await u.codexCreateKind('lore').check();
    const sceneBefore = await mock.body(page, 'Kai Returns');
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    const made = await waitForIpc(page, 'codex_create', { since: mark });
    expect(made.args).toMatchObject({ kind: 'lore', title: 'curfew bell' });
    const file = (await mock.disk(page))['codex/lore/curfew bell.md'];
    expect(file).toMatch(/^---\nid: [a-z2-7]{8}\ntitle: curfew bell\nkind: lore\n/);
    expect(file.endsWith(sheetBody('en', 'lore'))).toBe(true);
    const id = (made.result as { id: string }).id;
    await expect.poll(() => u.marks(id).count(), { timeout: 300 }).toBe(1);
    await expect(u.marks(id).first()).toHaveAttribute('data-kind', 'lore');
    await expect(u.codexCard).toBeVisible({ timeout: 300 });
    await expect(u.codexCard).toHaveAttribute('data-entry-id', id);
    expect(await mock.body(page, 'Kai Returns')).toBe(sceneBefore);
    expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
  });
});
