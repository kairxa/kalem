import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { startProbe, stopProbe } from '../helpers/frameStrip';
import { appCalls, ipcMark, mock } from '../helpers/ipc';
import {
  LINE_OFFSET,
  NOTE_BOXES_EXPR,
  NOTE_GAP,
  TITLE_OFFSET,
  caretIn,
  expectHeaderClear,
  expectLeaders,
  expectNoOverlaps,
  expectNotesPlaced,
  layoutConstantsAreTheDoDs,
  mentionLines,
  mustNote,
  type NoteBoxes,
} from '../helpers/notes';
import { CAST, chooseFont, cmDoc, frames, leaderOf, openAnnotated, selectByDrag, noteOf, notesGeometry, notesGeometryUnfolded, notesSettled, openDetails, openEntry, openSample, openScene, openWriting, pointOfText, setCaret, settled, ui } from '../helpers/ui';

const SCENE = 'Lanterns on the Water';
const VH = 900;

test.use({ mockConfig: { seed: 'mockup' }, viewport: { width: 1440, height: VH } });

async function openMockup(page: Page) {
  const u = await openSample(page);
  await openScene(page, SCENE);
  await expect(u.synopsisNote).toBeVisible();
  await expect(u.marks().first()).toBeVisible();
  await page.mouse.move(2, 2);
  await notesSettled(page);
  return u;
}

const scroller = (page: Page) => page.locator('[data-testid="write-view"] .scroller');
async function scrollTo(page: Page, where: 'top' | 'middle' | 'bottom' | number): Promise<number> {
  return scroller(page).evaluate((el, w) => {
    const max = el.scrollHeight - el.clientHeight;
    el.scrollTop = typeof w === 'number' ? w : w === 'top' ? 0 : w === 'middle' ? max / 2 : max;
    return el.scrollTop;
  }, where);
}

async function cardAt(page: Page, m: { from: number; entry: string }) {
  await caretIn(page, m);
  await expect(ui(page).codexCard).toHaveAttribute('data-from', String(m.from));
  await expect(ui(page).codexCard).toHaveAttribute('data-source', 'caret');
  await notesSettled(page);
  return notesGeometry(page);
}

const near = (a: number, b: number, tol: number, what: string) => expect(Math.abs(a - b), `${what}: ${a.toFixed(1)} vs ${b.toFixed(1)}`).toBeLessThanOrEqual(tol);

test.describe('P1.5-margin #3 measured alignment', () => {
  test('the synopsis level with the title (+4), the card at each mention line\'s middle − 12, leaders at both ends', async ({ page }) => {
    const u = await openMockup(page);
    let g = await notesGeometry(page);
    const syn = mustNote(g, 'synopsis');
    near(syn.box.y, g.title!.y + TITLE_OFFSET, 4, 'synopsis top = title top + 4');
    expect(await u.note('synopsis').getAttribute('data-hot')).toBe('false');
    expectLeaders(g, 'idle');
    const lines = await mentionLines(page);
    expect(lines.length, 'mention lines in the mockup scene').toBeGreaterThanOrEqual(5);
    const synBottom = syn.box.y + syn.box.height;
    let aligned = 0;
    for (const m of lines) {
      g = await cardAt(page, m);
      const card = mustNote(g, 'codex', `line ${m.line}`);
      expect(card.entry).toBe(m.entry);
      const want = card.anchorY! - LINE_OFFSET;
      const clear = want >= synBottom + NOTE_GAP - 0.5 && want + card.box.height <= g.meter!.y - 10;
      if (clear) {
        near(card.box.y, want, 4, `line ${m.line}: card top = line middle − 12`);
        aligned++;
      }
      expectNotesPlaced(g, `line ${m.line}`);
    }
    expect(aligned, 'lines checked with no collision').toBeGreaterThanOrEqual(3);
  });
});

test.describe('P1.5-margin #4 leaders, always', () => {
  test('one svg; one 1 px leader per visible note in its ink at 0.5, dot r 1.8; none for a hidden note', async ({ page }) => {
    const u = await openMockup(page);
    await expect(u.marginLeaders).toHaveCount(1);
    await setCaret(page, 0);
    await page.mouse.move(2, 2);
    const first = (await mentionLines(page))[0];
    if (first.line === 1) await setCaret(page, (await cmDoc(page)).indexOf('\n\n') + 2);
    await expect(u.codexCard).toBeHidden();
    await notesSettled(page);
    let g = await notesGeometry(page);
    expect(g.notes.map((n) => n.kind)).toEqual(['synopsis']);
    await expect(u.leader()).toHaveCount(1);
    await expect(u.leader('synopsis')).toHaveCount(1);
    await expect(u.leaderDot('synopsis')).toHaveCount(1);
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    g = await cardAt(page, kai);
    await expect(u.leader('codex')).toHaveCount(1);
    await expect(u.leaderDot('codex')).toHaveCount(1);
    expect(g.leaders).toHaveLength(2);
    for (const n of g.notes) {
      const l = leaderOf(g, n.id)!;
      expect(l.strokeWidth, `${n.kind} stroke width`).toBe('1px');
      expect(l.stroke, `${n.kind} stroke = the note's --c`).toBe(n.ink);
      expect(l.dotFill, `${n.kind} dot fill = the note's --c`).toBe(n.ink);
      near(l.strokeOpacity, 0.5, 0.05, `${n.kind} stroke-opacity at rest`);
      near(l.dotR!, 1.8, 0.05, `${n.kind} dot r at rest`);
    }
    expect(g.notes[0].ink).not.toBe(g.notes[1].ink);
    for (const id of g.hiddenIds) expect(leaderOf(g, id)).toBeUndefined();
  });
});

test.describe('P1.5-margin #5 hot from either end', () => {
  async function restOf(page: Page, kind: string) {
    await page.mouse.move(2, 2);
    await notesSettled(page);
    const g = await notesGeometry(page);
    return { g, n: mustNote(g, kind, 'rest') };
  }

  async function expectHot(page: Page, kind: 'synopsis' | 'codex', rest: { x: number }, how: string) {
    const u = ui(page);
    const note = u.note(kind);
    await expect(note, how).toHaveAttribute('data-hot', 'true');
    await expect(note).toHaveClass(/\bhot\b/);
    await notesSettled(page);
    const g = await notesGeometry(page);
    const n = mustNote(g, kind, how);
    near(n.box.x, rest.x - 3, 0.5, `${how}: shifted 3 px left`);
    expect(n.transform, `${how}: no transform`).toBe('none');
    expect(n.left, `${how}: the shift is left`).toBe('-3px');
    expect(n.bodyColor, `${how}: body text in --ink`).toBe(g.inkColor);
    const l = leaderOf(g, n.id)!;
    near(l.strokeOpacity, 0.95, 0.05, `${how}: leader opacity`);
    near(l.dotR!, 2.4, 0.05, `${how}: dot r`);
    if (kind === 'synopsis') await expect(u.sceneTitle).toHaveClass(/\bhot\b/);
    else await expect(page.locator('[data-testid="editor-host"] .cm-codex-mention.hot').first()).toBeVisible();
    expectLeaders(g, how);
  }

  async function expectRest(page: Page, kind: 'synopsis' | 'codex', rest: { x: number; bodyColor: string | null }, how: string) {
    const u = ui(page);
    await expect(u.note(kind), how).toHaveAttribute('data-hot', 'false');
    await notesSettled(page);
    const g = await notesGeometry(page);
    const n = mustNote(g, kind, how);
    near(n.box.x, rest.x, 0.5, `${how}: back in place`);
    expect(n.bodyColor).toBe(rest.bodyColor);
    near(leaderOf(g, n.id)!.strokeOpacity, 0.5, 0.05, `${how}: leader opacity back`);
    near(leaderOf(g, n.id)!.dotR!, 1.8, 0.05, `${how}: dot r back`);
    if (kind === 'synopsis') await expect(u.sceneTitle).not.toHaveClass(/\bhot\b/);
    else await expect(page.locator('[data-testid="editor-host"] .cm-codex-mention.hot')).toHaveCount(0);
  }

  test('the synopsis: hovering the title, hovering the note, Tab into it', async ({ page }) => {
    const u = await openMockup(page);
    const { n: rest, g } = await restOf(page, 'synopsis');
    expect(rest.bodyColor, 'at rest the body is not --ink').not.toBe(g.inkColor);
    await u.sceneTitle.hover();
    await expectHot(page, 'synopsis', rest.box, 'hover the title');
    await page.mouse.move(2, 2);
    await expectRest(page, 'synopsis', { x: rest.box.x, bodyColor: rest.bodyColor }, 'title mouse-out');
    await u.synopsisNote.hover();
    await expectHot(page, 'synopsis', rest.box, 'hover the note');
    await page.mouse.move(2, 2);
    await expectRest(page, 'synopsis', { x: rest.box.x, bodyColor: rest.bodyColor }, 'note mouse-out');
    await u.inspectorSynopsis.focus();
    await expectHot(page, 'synopsis', rest.box, 'focus inspector-synopsis');
    await page.keyboard.press('Tab');
    await expect(u.detailsToggle).toBeFocused();
    await expectHot(page, 'synopsis', rest.box, 'focus margin-details-toggle');
    await u.editor.focus();
    await expectRest(page, 'synopsis', { x: rest.box.x, bodyColor: rest.bodyColor }, 'blur');
  });

  test('the card: hovering its mark, hovering the card, Tab to codex-card-open', async ({ page }) => {
    const u = await openMockup(page);
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    await cardAt(page, kai);
    const { n: rest, g } = await restOf(page, 'codex');
    expect(rest.bodyColor, 'at rest the summary is not --ink').not.toBe(g.inkColor);
    const p = await pointOfText(page, 'Kai Asano');
    await page.mouse.move(p.x, p.y);
    await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    await expectHot(page, 'codex', rest.box, 'hover the mark');
    await page.mouse.move(2, 2);
    await expectRest(page, 'codex', { x: rest.box.x, bodyColor: rest.bodyColor }, 'mark mouse-out');
    await u.codexCard.hover();
    await expectHot(page, 'codex', rest.box, 'hover the card');
    await page.mouse.move(2, 2);
    await expectRest(page, 'codex', { x: rest.box.x, bodyColor: rest.bodyColor }, 'card mouse-out');
    await u.detailsToggle.focus();
    await page.keyboard.press('Tab');
    await expect(u.codexCardOpen).toBeFocused();
    await expectHot(page, 'codex', rest.box, 'focus codex-card-open');
    await expect(u.note('synopsis')).toHaveAttribute('data-hot', 'false');
    await u.editor.focus();
    await expectRest(page, 'codex', { x: rest.box.x, bodyColor: rest.bodyColor }, 'blur');
  });

  test('the date picker opened from a focused (hot) Details date field sits directly under its text box', async ({ page }) => {
    const u = await openMockup(page);
    await openDetails(page);
    const field = page.locator('[data-testid="inspector-field"]').filter({ has: page.getByTestId('date-picker-toggle') }).first();
    await expect(field).toBeVisible();
    const input = field.getByTestId('inspector-input');
    const fy = (await field.boundingBox())!.y;
    if (fy > 300) await scrollTo(page, (await scroller(page).evaluate((el) => el.scrollTop)) + fy - 250);
    await frames(page, 2);
    expect((await field.boundingBox())!.y, 'the field in the upper half').toBeLessThan(450);
    await input.focus();
    await expect(u.note('synopsis')).toHaveAttribute('data-hot', 'true');
    await notesSettled(page);
    await field.getByTestId('date-picker-toggle').click();
    await expect(u.datePicker).toBeVisible();
    await expect(u.note('synopsis')).toHaveAttribute('data-hot', 'true');
    await notesSettled(page);
    const wrap = (await input.locator('xpath=..').boundingBox())!;
    const pop = (await u.datePicker.boundingBox())!;
    near(pop.y, wrap.y + wrap.height + 6, 4, 'picker top = the box bottom + 6');
    near(pop.x + pop.width, Math.min(wrap.x + wrap.width + 6, 1440 - 8), 4, 'picker right-aligned with the box');
    await page.keyboard.press('Escape');
    await expect(u.datePicker).toBeHidden();
  });

  test('a pointer resting on a hot note\'s right edge keeps it hot (the shift never slides the box from under it)', async ({ page }) => {
    const u = await openMockup(page);
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    await cardAt(page, kai);
    const rest = (await u.codexCard.boundingBox())!;
    await page.mouse.move(rest.x + rest.width - 1.5, rest.y + rest.height / 2, { steps: 4 });
    await expect(u.codexCard).toHaveAttribute('data-hot', 'true');
    const seq = await page.evaluate(async () => {
      let out = '';
      for (let i = 0; i < 25; i++) {
        out += document.querySelector('[data-testid="codex-card"]')?.getAttribute('data-hot') === 'true' ? 'T' : 'f';
        await new Promise((r) => setTimeout(r, 80));
      }
      return out;
    });
    expect(seq, 'data-hot every 80 ms').toBe('T'.repeat(25));
    const hot = (await u.codexCard.boundingBox())!;
    near(hot.x + hot.width, rest.x + rest.width, 0.5, 'the right edge stays');
    const n = mustNote(await notesGeometry(page), 'codex');
    expect(n.left, 'shifted with left').toBe('-3px');
    near(n.box.x, rest.x - 3, 0.5, 'its left edge 3 px left');
  });
});

test.describe('P1.5-margin #6 no overlaps', () => {
  for (const details of ['folded', 'unfolded'] as const) {
    test(`every mention line × scroll top / middle / bottom, Details ${details}`, async ({ page }) => {
      test.setTimeout(120_000);
      const u = await openMockup(page);
      if (details === 'unfolded') await openDetails(page);
      const lines = await mentionLines(page);
      let checked = 0;
      for (const m of lines) {
        await scrollTo(page, 'top');
        await cardAt(page, m);
        for (const where of ['top', 'middle', 'bottom'] as const) {
          await scrollTo(page, where);
          await frames(page, 2);
          const g = await notesGeometry(page);
          const ctx = `Details ${details}, line ${m.line}, ${where}`;
          expectNoOverlaps(g, ctx, { detailsOpen: details === 'unfolded' });
          expectNotesPlaced(g, ctx);
          await expectHeaderClear(page, ctx);
          checked++;
        }
      }
      expect(checked).toBeGreaterThanOrEqual(15);
      await expect(u.synopsisNote).toBeVisible();
    });
  }

  test('self-check: a header moved 40 px down is caught by the header check', async ({ page }) => {
    await openMockup(page);
    await expectHeaderClear(page, 'as built');
    await page.addStyleTag({ content: '[data-testid="margin-header"] { transform: translateY(40px); }' });
    await expect(expectHeaderClear(page, 'moved')).rejects.toThrow(/header/);
  });

  test('a pointer-hovered mention just under the title goes below the synopsis note', async ({ page }) => {
    const u = await openMockup(page);
    for (const details of ['folded', 'unfolded'] as const) {
      if (details === 'unfolded') await openDetails(page);
      const first = (await mentionLines(page))[0];
      const p = await pointOfText(page, first.text);
      await page.mouse.move(p.x, p.y);
      await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
      await expect(u.codexCard).toHaveAttribute('data-from', String(first.from));
      await notesSettled(page);
      let g = await notesGeometry(page);
      const ctx = `hovered first mention, Details ${details}`;
      expectNoOverlaps(g, ctx, { detailsOpen: details === 'unfolded' });
      expectNotesPlaced(g, ctx);
      await expectHeaderClear(page, ctx);
      if (details === 'unfolded') {
        expect(g.notes.map((n) => n.kind), `${ctx}: hidden at the top`).toEqual(['synopsis']);
        expect(g.hiddenIds).toContain('codex');
        for (let y = 100; y <= 900 && !noteOf(g, 'codex'); y += 100) {
          await scrollTo(page, y);
          await frames(page, 2);
          const q = await pointOfText(page, first.text);
          await page.mouse.move(q.x, q.y);
          await expect(u.codexCard).toHaveAttribute('data-from', String(first.from));
          await notesSettled(page);
          g = await notesGeometry(page);
        }
        expectNoOverlaps(g, `${ctx}, scrolled`, { detailsOpen: true });
        expectNotesPlaced(g, `${ctx}, scrolled`);
      }
      const syn = mustNote(g, 'synopsis');
      const card = mustNote(g, 'codex', ctx);
      expect(card.source).toBe('pointer');
      expect(card.box.y).toBeGreaterThanOrEqual(syn.box.y + syn.box.height + NOTE_GAP - 1);
      await page.mouse.move(2, 2);
      await scrollTo(page, 'top');
    }
  });

  test('probed every frame: the card never overlaps the synopsis note while Details unfolds and folds; the M4 probe holds', { tag: '@motion' }, async ({ page }) => {
    const u = await openMockup(page);
    const lines = await mentionLines(page);
    const kai = lines.find((m) => m.text === 'Kai Asano')!;
    await page.setViewportSize({ width: 1440, height: 1400 });
    await cardAt(page, kai);
    const gap = (s: NoteBoxes) => s.card![1] - (s.syn![1] + s.syn![3]);
    const seqOf = (samples: NoteBoxes[]) => samples.map((s) => (s.syn ? `${s.card ? s.card[1].toFixed(0) : '–'}/${(s.syn[1] + s.syn[3]).toFixed(0)}` : '?')).join(' ');
    for (const [what, open] of [
      ['unfolds', true],
      ['folds', false],
    ] as const) {
      const before = (await notesGeometry(page)).synopsisNote!;
      await startProbe(page, NOTE_BOXES_EXPR);
      await u.detailsToggle.click();
      await expect(u.details).toBeVisible({ visible: open });
      await page.waitForTimeout(500);
      const samples = await stopProbe<NoteBoxes>(page);
      const seq = seqOf(samples);
      const moving = samples.filter((s) => s.syn && Math.abs(s.syn[1] + s.syn[3] - (before.y + before.height)) > 1);
      expect(moving.length, `frames while Details ${what} (card top / synopsis bottom: ${seq})`).toBeGreaterThan(5);
      const both = moving.filter((s) => s.card);
      expect(both.length / moving.length, `the card shows while Details ${what} (${seq})`).toBeGreaterThanOrEqual(0.9);
      expect(new Set(both.map((s) => Math.round(s.syn![1] + s.syn![3]))).size, `the probe saw the synopsis mid-${what.slice(0, -1)} (${seq})`).toBeGreaterThanOrEqual(open ? 3 : 1);
      for (const [i, s] of both.entries()) expect(gap(s), `Details ${what}, frame ${i}: card top − synopsis bottom (${seq})`).toBeGreaterThanOrEqual(NOTE_GAP - 1);
    }
    await page.setViewportSize({ width: 1440, height: VH });
    await setCaret(page, 0);
    await page.mouse.move(2, 2);
    await notesSettled(page);
    const noneLine = (await cmDoc(page)).split('\n').findIndex((l, i) => l && !lines.some((m) => m.line === i + 1));
    if (noneLine >= 0) await setCaret(page, (await cmDoc(page)).split('\n').slice(0, noneLine).join('\n').length + 1);
    await notesSettled(page);
    await startProbe(
      page,
      `JSON.stringify(['inspector-synopsis','margin-details-toggle'].map(t => { const r = document.querySelector('[data-testid="'+t+'"]')?.getBoundingClientRect(); return r ? [r.x, r.y, r.width, r.height].map(v => Math.round(v * 10) / 10) : null; }))`,
    );
    const picked = lines.find((m) => m.line >= kai.line)!;
    const later = lines.filter((m) => m.line > picked.line);
    await caretIn(page, picked);
    await page.waitForTimeout(350);
    if (later[0]) await caretIn(page, later[0]);
    await page.waitForTimeout(350);
    await setCaret(page, 0);
    await page.waitForTimeout(350);
    const boxes = await stopProbe<string>(page);
    expect(boxes.length).toBeGreaterThan(20);
    expect(new Set(boxes).size, 'the synopsis and Details boxes in every frame').toBe(1);
  });
});

test.describe('P1.5-margin #7 re-layout', { tag: '@motion' }, () => {
  async function holds(page: Page, ctx: string, instant: boolean, detailsOpen = false) {
    if (instant) await frames(page, 2);
    else {
      const t0 = Date.now();
      await settled(page);
      await notesSettled(page);
      await frames(page, 3);
      await notesSettled(page);
      expect(Date.now() - t0, `${ctx}: settled`).toBeLessThan(1500);
    }
    const g = instant ? await notesGeometryUnfolded(page) : await notesGeometry(page);
    expectNotesPlaced(g, ctx);
    expectNoOverlaps(g, ctx, { detailsOpen });
    return g;
  }

  test('scroll, resize 1440 → 1281 → 1440, Details, all with no IPC', async ({ page }) => {
    const u = await openMockup(page);
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    let g = await cardAt(page, kai);
    const m0 = await ipcMark(page);
    const before = mustNote(g, 'codex');
    const top = await scrollTo(page, 120);
    expect(top, 'the desk scrolls').toBeGreaterThan(0);
    g = await holds(page, 'scrolled 120', true);
    near(mustNote(g, 'codex').box.y, before.box.y - top, 1, 'the card scrolled with its line');
    near(mustNote(g, 'synopsis').box.y, g.title!.y + TITLE_OFFSET, 1, 'the synopsis scrolled with the title');
    await scrollTo(page, 0);
    await holds(page, 'scrolled back', true);
    await page.setViewportSize({ width: 1281, height: VH });
    await holds(page, '1281 px', true);
    await page.setViewportSize({ width: 1440, height: VH });
    await holds(page, '1440 px again', true);
    await u.detailsToggle.click();
    await expect(u.details).toBeVisible();
    await holds(page, 'Details unfolded', true, true);
    await u.detailsToggle.click();
    await expect(u.details).toBeHidden();
    await holds(page, 'Details folded', true);
    expect((await appCalls(page, m0)).map((c) => c.cmd)).toEqual([]);
  });

  test('Enter above a mention line, typing until a mention line wraps', async ({ page }) => {
    const u = await openMockup(page);
    const lines = await mentionLines(page);
    const tokio = lines.filter((m) => m.entry === CAST.tokio);
    expect(tokio.length).toBe(2);
    const doc = await cmDoc(page);
    const endOfFirst = doc.indexOf('\n', tokio[0].from);
    await setCaret(page, endOfFirst);
    await page.mouse.move(2, 2);
    const yBefore = (await notesGeometry(page)).notes.length;
    expect(yBefore).toBeGreaterThan(0);
    await page.keyboard.press('Enter');
    await page.keyboard.type('Kai looked away.');
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
    await holds(page, 'a new line with Kai', true);
    await page.keyboard.press('ArrowDown');
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.tokio);
    await holds(page, 'the moved Tokio line', false);
    const doc2 = await cmDoc(page);
    const second = doc2.indexOf('Tokio', doc2.indexOf('Kai looked away.'));
    await setCaret(page, doc2.indexOf('\n', second));
    await page.mouse.move(2, 2);
    const rows = () => page.evaluate(() => (document.querySelector('[data-testid="editor-host"] .cm-activeLine') as HTMLElement).getClientRects().length && (document.querySelector('[data-testid="editor-host"] .cm-activeLine') as HTMLElement).getBoundingClientRect().height);
    const h0 = await rows();
    for (let i = 0; i < 12 && (await rows()) <= h0 + 1; i++) await page.keyboard.type(' and the water kept its own counsel');
    expect(await rows(), 'the line wrapped').toBeGreaterThan(h0 + 1);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.tokio);
    await holds(page, 'the Tokio line wrapped', true);
  });

  test('the block above the text grows: a title that wraps, a colophon that wraps (no editor update)', async ({ page }) => {
    const u = await openMockup(page);
    await page.setViewportSize({ width: 1440, height: 1400 });
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    let g = await cardAt(page, kai);
    const y0 = mustNote(g, 'codex').anchorY!;
    await u.sceneTitle.click();
    const input = page.getByTestId('scene-title-input');
    await expect(input).toBeFocused();
    await page.keyboard.press('End');
    await page.keyboard.type(', and every lantern on the water went down the river to the sea at once');
    g = await holds(page, 'the title wraps (typing)', true);
    const y1 = mustNote(g, 'codex').anchorY!;
    expect(y1, 'the text moved down').toBeGreaterThan(y0 + 20);
    await page.keyboard.press('Enter');
    await expect(u.sceneTitle).toContainText('went down the river');
    g = await holds(page, 'the title wraps (renamed)', true);
    await openDetails(page);
    await expect(u.codexCard).toBeVisible();
    g = await holds(page, 'Details unfolded', true, true);
    const y2 = mustNote(g, 'codex').anchorY!;
    const field = u.fieldInput('location');
    await field.fill('Shiomi Harbour, the end of the long pier past the ferry office and the fish market, by the old lighthouse');
    await page.keyboard.press('Tab');
    await expect(u.colophonItem('location')).toContainText('old lighthouse');
    g = await holds(page, 'the colophon wraps', true, true);
    expect(mustNote(g, 'codex').anchorY!, 'the text moved down again').toBeGreaterThan(y2 + 10);
  });

  test('Settings › Writing: text size 18 → 24, line spacing, font', async ({ page }) => {
    const u = await openMockup(page);
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    await cardAt(page, kai);
    const m0 = await ipcMark(page);
    await openWriting(page);
    await u.textSize.focus();
    for (let i = 0; i < 6; i++) await page.keyboard.press('ArrowRight');
    await expect(u.textSize).toHaveValue('24');
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('settings-sheet')).toBeHidden();
    await holds(page, 'text size 24', false);
    await openWriting(page);
    await u.lineSpacing.focus();
    for (let i = 0; i < 10; i++) await page.keyboard.press('ArrowRight');
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('settings-sheet')).toBeHidden();
    await holds(page, 'line spacing', false);
    await openWriting(page);
    await chooseFont(page, 'plex-sans');
    while (await page.getByTestId('settings-sheet').isVisible()) await page.keyboard.press('Escape');
    await page.evaluate(() => document.fonts.ready);
    await holds(page, 'font Plex Sans', false);
    expect((await appCalls(page, m0)).map((c) => c.cmd).filter((c) => c !== 'fonts_list' && c !== 'names_info' && c !== 'themes_list')).toEqual([]);
  });

  test('switching scenes, and an entry summary edited on disk (CODEX_CHANGED: the card grows)', async ({ page }) => {
    const u = await openMockup(page);
    const kai0 = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    await cardAt(page, kai0);
    await openScene(page, 'Platform at Dusk');
    await holds(page, 'Platform at Dusk', true);
    const plat = await mentionLines(page);
    await cardAt(page, plat[0]);
    await holds(page, 'Platform at Dusk, a mention line', true);
    await openScene(page, SCENE);
    await holds(page, 'back on the mockup scene', true);
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    let g = await cardAt(page, kai);
    await holds(page, 'back on the mockup scene, Kai', true);
    const h0 = mustNote(g, 'codex').box.height;
    const m0 = await ipcMark(page);
    const path = 'codex/characters/Kai Asano.md';
    const file = (await mock.disk(page))[path];
    const long = 'Mara’s childhood friend; left Shiomi in 1978 for the city, wrote for a while, then stopped; works the night ferry now and keeps a tide table in his coat.';
    await mock.externalCodexEdit(page, path, file.replace(/^summary: .*$/m, `summary: "${long}"`));
    await expect(u.codexCard).toContainText('keeps a tide table');
    g = await holds(page, 'CODEX_CHANGED', true);
    expect(mustNote(g, 'codex').box.height).toBeGreaterThan(h0);
    expect((await appCalls(page, m0)).map((c) => c.cmd).filter((c) => !/^codex_(list|patterns)$|^mentions$|^session_status$/.test(c))).toEqual([]);
  });
});

test.describe('P1.5-margin #8 the synopsis note', () => {
  test('anchored to the title, scrolls with it, never covered; Details inside it', async ({ page }) => {
    const u = await openMockup(page);
    await expect(u.synopsisNote.getByTestId('inspector')).toBeVisible();
    await expect(u.synopsisNote.getByTestId('inspector-synopsis')).toBeVisible();
    await expect(u.synopsisNote.getByTestId('margin-details-toggle')).toBeVisible();
    await expect(u.inspectorSynopsis).toHaveValue(/At the Obon lantern festival/);
    await expect(u.note('synopsis')).toHaveAttribute('data-note-kind', 'synopsis');
    for (const y of [0, 60, 140]) {
      await scrollTo(page, y);
      await frames(page, 2);
      const g = await notesGeometry(page);
      near(mustNote(g, 'synopsis').box.y, g.title!.y + TITLE_OFFSET, 1, `scrolled ${y}: synopsis with the title`);
    }
    await scrollTo(page, 0);
    const first = (await mentionLines(page))[0];
    const p = await pointOfText(page, first.text);
    await page.mouse.move(p.x, p.y);
    await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    await notesSettled(page);
    for (const t of ['inspector-synopsis', 'margin-details-toggle']) {
      const b = (await page.getByTestId(t).boundingBox())!;
      const top = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest('[data-testid="synopsis-note"]') !== null, [b.x + b.width / 2, b.y + b.height / 2] as const);
      expect(top, `${t} is on top`).toBe(true);
    }
  });

  test('the margin grows: scrolled to the end, an unfolded Details\' last field is above the meter', async ({ page }) => {
    const u = await openMockup(page);
    await openDetails(page);
    await notesSettled(page);
    await scrollTo(page, 'bottom');
    await frames(page, 2);
    const last = (await page.getByTestId('inspector-field').last().boundingBox())!;
    const meter = (await u.targetMeter.boundingBox())!;
    expect(last.y + last.height, 'the last field\'s bottom').toBeLessThanOrEqual(meter.y);
  });

  test('a scene shorter than the window, Details unfolded: the margin grows for the hidden card, which scrolls into room', async ({ page }) => {
    const u = await openMockup(page);
    const doc = await cmDoc(page);
    const cut = doc.indexOf('\n\n', doc.indexOf('Below her'));
    await page.evaluate((from) => {
      type View = { dispatch(tr: unknown): void; state: { doc: { length: number } } };
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as unknown as { cmTile: { root: { view: View } } }).cmTile.root.view;
      view.dispatch({ changes: { from, to: view.state.doc.length } });
    }, cut);
    await openDetails(page);
    await setCaret(page, (await cmDoc(page)).indexOf('Sumi') + 1);
    await page.mouse.move(2, 2);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
    await notesSettled(page);
    let g = await notesGeometry(page);
    expect(g.hiddenIds, 'no room under the unfolded Details at the top (rule 4)').toContain('codex');
    expect(await scroller(page).evaluate((el) => el.scrollHeight - el.clientHeight), 'the desk can scroll').toBeGreaterThan(0);
    await scrollTo(page, 'bottom');
    await frames(page, 2);
    g = await notesGeometry(page);
    const card = mustNote(g, 'codex', 'scrolled to the end');
    expect(card.entry).toBe(CAST.sumi);
    expectNoOverlaps(g, 'short scene, scrolled to the end', { detailsOpen: true });
    expectNotesPlaced(g, 'short scene, scrolled to the end');
  });

  test('no layer on the empty desk; the Entry desk keeps its fields with no notes', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.editorEmpty).toBeVisible();
    await expect(u.marginNotes).toHaveCount(0);
    await expect(u.marginLeaders).toHaveCount(0);
    await openEntry(page, 'Kai Asano');
    await expect(u.entryFields).toBeVisible();
    await expect(u.note()).toHaveCount(0);
    await expect(u.leader()).toHaveCount(0);
  });
});

test.describe('P1.5-margin #9 the card on the layer', () => {
  test('pointer first (data-source=pointer), else the caret line (caret); neither hides it', async ({ page }) => {
    const u = await openMockup(page);
    const lines = await mentionLines(page);
    const kai = lines.find((m) => m.text === 'Kai Asano')!;
    const tokio = lines.find((m) => m.entry === CAST.tokio)!;
    await cardAt(page, kai);
    const p = await pointOfText(page, 'Tokio');
    await page.mouse.move(p.x, p.y);
    await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.tokio);
    await expect(u.codexCard).toHaveAttribute('data-from', String(tokio.from));
    await notesSettled(page);
    expectNotesPlaced(await notesGeometry(page), 'pointer on Tokio');
    await page.mouse.move(2, 2);
    await expect(u.codexCard).toHaveAttribute('data-source', 'caret', { timeout: 2000 });
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
    await notesSettled(page);
    expectNotesPlaced(await notesGeometry(page), 'back to the caret');
    await setCaret(page, 0);
    const none = (await cmDoc(page)).split('\n').findIndex((l, i) => l && !lines.some((m) => m.line === i + 1));
    await setCaret(page, (await cmDoc(page)).split('\n').slice(0, none).join('\n').length + 1);
    await page.mouse.move(2, 2);
    await expect(u.codexCard).toBeHidden({ timeout: 2000 });
  });
});

test.describe('P1.5-margin #9 the pointer resting where the card was', () => {
  test('the card unmounts under the pointer: a later hover still goes back to the caret after the grace', async ({ page }) => {
    const u = await openMockup(page);
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    await cardAt(page, kai);
    await page.waitForTimeout(300);
    const box = (await u.codexCard.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + 12, { steps: 4 });
    await expect(u.codexCard).toHaveAttribute('data-hot', 'true');
    const doc = await cmDoc(page);
    await setCaret(page, doc.indexOf('Below her'));
    await expect(u.codexCard).toBeHidden();
    const p = await pointOfText(page, 'Sumi');
    await page.mouse.move(p.x, p.y);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
    await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    const away = await pointOfText(page, 'Below her');
    await page.mouse.move(away.x, away.y);
    await expect(u.codexCard).toBeHidden({ timeout: 1500 });
  });
});

test.describe('P1.5-margin #11 hidden in focus mode and at 1,180 px', () => {
  test('gone in focus mode and at 1,180; back and laid out on leaving focus and at 1,181', async ({ page }) => {
    const u = await openMockup(page);
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    await cardAt(page, kai);
    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.marginNotes).toBeHidden();
    await expect(u.marginLeaders).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect(u.marginNotes).toBeVisible();
    await expect(u.codexCard).toBeVisible();
    await notesSettled(page);
    expectNotesPlaced(await notesGeometry(page), 'after focus mode');
    await page.setViewportSize({ width: 1180, height: VH });
    await expect(u.marginNotes).toBeHidden();
    await expect(u.marginLeaders).toBeHidden();
    await page.setViewportSize({ width: 1181, height: VH });
    await expect(u.marginNotes).toBeVisible();
    await expect(u.marginLeaders).toBeVisible();
    await notesSettled(page);
    const kinds = async () => (await notesGeometry(page)).notes.map((n) => n.kind).sort();
    await expect.poll(kinds).toEqual(['codex', 'synopsis']);
    expectNotesPlaced(await notesGeometry(page), 'at 1,181 px');
  });
});

test.describe('P1.5-margin #12 no IPC from layout', () => {
  test('hover (title, marks, notes), caret moves, scroll and resize make no IPC call', async ({ page }) => {
    const u = await openMockup(page);
    const lines = await mentionLines(page);
    const m0 = await ipcMark(page);
    for (const m of lines) await cardAt(page, m);
    await u.sceneTitle.hover();
    await u.synopsisNote.hover();
    for (const t of ['Kai Asano', 'Tokio', 'Shiomi']) {
      const p = await pointOfText(page, t);
      await page.mouse.move(p.x, p.y);
      await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    }
    await u.codexCard.hover();
    await page.mouse.move(2, 2);
    await scrollTo(page, 'bottom');
    await scrollTo(page, 'top');
    await page.setViewportSize({ width: 1300, height: 800 });
    await page.setViewportSize({ width: 1440, height: VH });
    await notesSettled(page);
    expect((await appCalls(page, m0)).map((c) => c.cmd).filter((c) => c !== 'mentions')).toEqual([]);
  });
});

test.describe('P1.5-margin #12 one read per frame, no dispatch', () => {
  test('layout reads the DOM at most once per frame and never dispatches to the editor', { tag: '@motion' }, async ({ page }) => {
    const u = await openMockup(page);
    const lines = await mentionLines(page);
    await page.evaluate(() => {
      type Probe = { frame: number; reads: number[]; stacks: string[]; stop: boolean };
      const w = window as unknown as { __notes: Probe };
      const p: Probe = (w.__notes = { frame: -1, reads: [], stacks: [], stop: false });
      const raf = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) =>
        raf((ts) => {
          p.frame = ts;
          cb(ts);
        });
      const tick = () => {
        if (!p.stop) requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
      const layer = document.querySelector('[data-testid="margin-notes"]') as HTMLElement;
      const read = layer.getBoundingClientRect.bind(layer);
      layer.getBoundingClientRect = () => {
        if (!/notesGeometryInPage/.test(new Error().stack ?? '')) p.reads.push(p.frame);
        return read();
      };
      type View = { dispatch: (...a: unknown[]) => void };
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as unknown as { cmTile: { root: { view: View } } }).cmTile.root.view;
      const dispatch = view.dispatch.bind(view);
      view.dispatch = (...a: unknown[]) => {
        p.stacks.push(new Error().stack ?? '');
        return dispatch(...a);
      };
    });
    await frames(page, 2);
    const stacks = () => page.evaluate(() => (window as unknown as { __notes: { stacks: string[] } }).__notes.stacks.length);
    for (const m of lines.slice(0, 4)) await cardAt(page, m);
    await u.sceneTitle.hover();
    await u.synopsisNote.hover();
    for (const t of ['Kai Asano', 'Tokio']) {
      const p = await pointOfText(page, t);
      await page.mouse.move(p.x, p.y);
      await expect(u.codexCard).toHaveAttribute('data-source', 'pointer');
    }
    await u.codexCard.hover();
    await page.mouse.move(2, 2);
    await notesSettled(page);
    const quiet = await stacks();
    await scrollTo(page, 'bottom');
    await frames(page, 3);
    await scrollTo(page, 'top');
    await frames(page, 3);
    await page.setViewportSize({ width: 1300, height: 800 });
    await frames(page, 3);
    await page.setViewportSize({ width: 1440, height: VH });
    await frames(page, 3);
    await u.detailsToggle.click();
    await expect(u.details).toBeVisible();
    await page.waitForTimeout(450);
    await u.detailsToggle.click();
    await expect(u.details).toBeHidden();
    await page.waitForTimeout(450);
    const r = await page.evaluate(() => {
      const p = (window as unknown as { __notes: { reads: number[]; stacks: string[]; stop: boolean } }).__notes;
      p.stop = true;
      return { reads: p.reads, stacks: p.stacks };
    });
    const per = new Map<number, number>();
    for (const f of r.reads) per.set(f, (per.get(f) ?? 0) + 1);
    expect(r.reads.length, 'layouts ran').toBeGreaterThan(5);
    const twice = [...per].filter(([, n]) => n > 1);
    expect(twice, `frames with more than one layout read (of ${per.size} frames with a read)`).toEqual([]);
    expect(r.stacks.filter((st) => /components\/margin\/|CodexCard\.svelte/.test(st)), 'dispatches from the notes layer or the card').toEqual([]);
    expect(r.stacks.length - quiet, 'no dispatch while scrolling, resizing and folding Details').toBe(0);
  });
});

test.describe('P1.5-margin #20 axe and Tab order', () => {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(theme, () => {
      test.use({ colorScheme: theme });
      test(`the margin with notes: folded, hot, unfolded (${theme})`, async ({ page }) => {
        const u = await openMockup(page);
        const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
        await cardAt(page, kai);
        expect(await axe(page, '[data-testid="margin"]'), 'folded').toEqual([]);
        await u.codexCard.hover();
        await notesSettled(page);
        expect(await axe(page, '[data-testid="margin"]'), 'the card hot').toEqual([]);
        await u.sceneTitle.hover();
        await notesSettled(page);
        expect(await axe(page, '[data-testid="margin"]'), 'the synopsis hot').toEqual([]);
        await page.mouse.move(2, 2);
        await openDetails(page);
        await notesSettled(page);
        expect(await axe(page, '[data-testid="margin"]'), 'unfolded').toEqual([]);
      });
    });
  }

  test('Tab follows document order: title area → synopsis → Details toggle → Details fields → codex-card-open', async ({ page }) => {
    const u = await openMockup(page);
    const kai = (await mentionLines(page)).find((m) => m.text === 'Kai Asano')!;
    await cardAt(page, kai);
    await page.setViewportSize({ width: 1440, height: 1400 });
    await openDetails(page);
    await notesSettled(page);
    await expect(u.codexCard).toBeVisible();
    await u.statusChip.focus();
    const seen: string[] = [];
    const doc = await cmDoc(page);
    for (let i = 0; i < 60; i++) {
      await page.keyboard.press('Tab');
      const id = await page.evaluate(() => {
        const a = document.activeElement;
        if (!a) return '';
        if (a.closest('.cm-content')) return 'editor';
        return a.closest('[data-testid]')?.getAttribute('data-testid') ?? a.tagName;
      });
      seen.push(id);
      if (id === 'codex-card-open') break;
    }
    expect(await cmDoc(page), 'Tab never typed into the scene').toBe(doc);
    const at = (t: string) => seen.indexOf(t);
    expect(at('codex-card-open'), seen.join(' → ')).toBeGreaterThan(0);
    expect(at('inspector-synopsis'), seen.join(' → ')).toBeGreaterThanOrEqual(0);
    expect(at('inspector-synopsis')).toBeLessThan(at('margin-details-toggle'));
    const firstField = seen.findIndex((s, i) => i > at('margin-details-toggle') && s !== 'margin-details-toggle');
    expect(firstField, seen.join(' → ')).toBeGreaterThan(at('margin-details-toggle'));
    expect(firstField).toBeLessThan(at('codex-card-open'));
    expect(seen.slice(0, at('inspector-synopsis')).some((s) => s === 'codex-card-open' || s === 'margin-details-toggle')).toBe(false);
  });
});

test.describe('M6a notes on the layer', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });

  async function openWithTwoComments(page: Page) {
    const u = await openAnnotated(page);
    await selectByDrag(page, 'Tokio says');
    await page.keyboard.press('Control+Alt+m');
    await expect(page.locator('[data-note-id="comment-1"] [data-testid="comment-text"]')).toBeFocused();
    await page.keyboard.type('x', { delay: 15 });
    await page.keyboard.press('Enter');
    await expect(u.editor).toBeFocused();
    await expect(u.review.commentNote).toHaveCount(2);
    await page.mouse.move(2, 2);
    await notesSettled(page);
    return u;
  }

  async function paragraphStart(page: Page, n: number) {
    const doc = await cmDoc(page);
    let at = 0;
    for (let i = 1; i < n; i++) at = doc.indexOf('\n\n', at) + 2;
    return at;
  }

  const KINDS = ['comment', 'footnote'] as const;

  const anchoredInView = (page: Page) =>
    page.evaluate(() => {
      const scroller = document.querySelector('[data-testid="margin-notes"]')?.closest('.scroller')?.getBoundingClientRect();
      if (!scroller) return [];
      const ids = new Set<string>();
      for (const a of document.querySelectorAll<HTMLElement>('[data-testid="editor-host"] .cm-content [data-note-id]')) {
        const r = a.getClientRects()[0];
        if (r && r.top >= scroller.top && r.bottom <= scroller.bottom) ids.add(a.dataset.noteId!);
      }
      return [...ids];
    });

  test('the oracle uses the DoD\'s numbers', () => layoutConstantsAreTheDoDs());

  test('Details folded / unfolded x the caret on paragraphs 2, 5, 6, 8 x the desk at top / middle / bottom: aligned, never overlapping, none over the meter', async ({ page }) => {
    const u = await openWithTwoComments(page);
    const seen = { comment: 0, footnote: 0 };
    for (const detailsOpen of [false, true]) {
      if (detailsOpen) await openDetails(page);
      for (const para of [2, 5, 6, 8]) {
        await setCaret(page, (await paragraphStart(page, para)) + 3);
        await page.mouse.move(2, 2);
        for (const where of ['top', 'middle', 'bottom'] as const) {
          await scrollTo(page, where);
          await notesSettled(page);
          const g = await notesGeometry(page);
          const ctx = `Details ${detailsOpen ? 'open' : 'folded'}, caret in paragraph ${para}, desk ${where}`;
          expectNoOverlaps(g, ctx, { detailsOpen });
          const { hiddenForRoom } = expectNotesPlaced(g, ctx);
          for (const id of await anchoredInView(page)) {
            const shown = g.notes.some((n) => n.id === id);
            expect(shown || hiddenForRoom.has(id), `${ctx}: ${id} is anchored in view, so its note shows (or has no room)`).toBe(true);
          }
          for (const k of KINDS) seen[k] += g.notes.filter((n) => n.kind === k).length;
        }
      }
      await scrollTo(page, 'top');
    }
    expect(seen.comment, 'comment notes seen across the combinations').toBeGreaterThanOrEqual(8);
    expect(seen.footnote, 'footnote notes seen across the combinations').toBeGreaterThanOrEqual(4);
    await expect(u.review.commentNote).toHaveCount(2);
  });

  test('at rest the comment and footnote notes sit level with their lines (line middle − 12, ±4) unless pushed by the note before', async ({ page }) => {
    await openWithTwoComments(page);
    await setCaret(page, (await paragraphStart(page, 1)) + 3);
    await page.mouse.move(2, 2);
    await scrollTo(page, 'top');
    await notesSettled(page);
    const g = await notesGeometry(page);
    const kinds = g.notes.map((n) => n.kind);
    expect(kinds.filter((k) => k === 'comment').length, 'comments visible').toBeGreaterThanOrEqual(1);
    expect(kinds, 'the footnote note is visible').toContain('footnote');
    expectNotesPlaced(g, 'at rest');
    const ys = g.notes.filter((n) => n.kind !== 'synopsis').sort((a, b) => a.box.y - b.box.y).map((n) => n.anchorY!);
    expect(ys).toEqual([...ys].sort((a, b) => a - b));
  });

  test('scroll, resize 1440 → 1281 → 1440, Enter above paragraph 6 and text size 24 put them right within 2 frames, with no IPC', { tag: '@motion' }, async ({ page }) => {
    const u = await openWithTwoComments(page);
    await setCaret(page, (await paragraphStart(page, 1)) + 3);
    await page.mouse.move(2, 2);
    await notesSettled(page);
    const m0 = await ipcMark(page);
    const holds = async (ctx: string) => {
      await frames(page, 2);
      const g = await notesGeometry(page);
      expectNotesPlaced(g, ctx);
      expectNoOverlaps(g, ctx);
      expect(g.notes.filter((n) => n.kind === 'comment' || n.kind === 'footnote').length, `${ctx}: review notes visible`).toBeGreaterThanOrEqual(1);
      return g;
    };
    await scrollTo(page, 120);
    await holds('scrolled 120');
    await scrollTo(page, 0);
    await holds('scrolled back');
    await page.setViewportSize({ width: 1281, height: VH });
    await holds('1281 px');
    await page.setViewportSize({ width: 1440, height: VH });
    await holds('1440 px again');
    const before = await notesGeometry(page);
    const fn0 = before.notes.find((n) => n.kind === 'footnote')!;
    const doc = await cmDoc(page);
    await setCaret(page, doc.indexOf('\n\n', await paragraphStart(page, 5)));
    await page.keyboard.press('Enter');
    await page.keyboard.type('Soon.', { delay: 10 });
    const after = await holds('Enter above paragraph 6');
    const fn1 = after.notes.find((n) => n.kind === 'footnote')!;
    expect(fn1.anchorY!, 'the footnote\'s line moved down').toBeGreaterThan(fn0.anchorY! + 5);
    await openWriting(page);
    await u.textSize.focus();
    for (let i = 0; i < 6; i++) await page.keyboard.press('ArrowRight');
    await expect(u.textSize).toHaveValue('24');
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('settings-sheet')).toBeHidden();
    await settled(page);
    await notesSettled(page);
    await holds('text size 24');
    expect((await appCalls(page, m0)).map((c) => c.cmd).filter((c) => !/^(doc_write|session_status|fonts_list|names_info|themes_list|mentions|codex_patterns)$/.test(c))).toEqual([]);
  });

  test('hidden in focus mode and at 1,180 px', { tag: '@motion' }, async ({ page }) => {
    const u = await openWithTwoComments(page);
    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.marginNotes).toBeHidden();
    await expect(u.review.commentNote.first()).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect(u.review.commentNote.first()).toBeVisible();
    await notesSettled(page);
    await expect(u.review.commentNote).toHaveCount(2);
    for (const n of await u.review.commentNote.all()) await expect(n).toBeVisible();
    await expect(u.review.footnoteNote).toBeVisible();
    const back = await notesGeometry(page);
    expectNotesPlaced(back, 'after focus mode');
    for (const n of back.notes) expect(n.box.height, `${n.id} height after focus mode`).toBeLessThan(160);
    await page.setViewportSize({ width: 1180, height: VH });
    await expect(u.marginNotes).toBeHidden();
    await expect(u.review.commentNote.first()).toBeHidden();
    await expect(u.review.footnoteNote).toBeHidden();
    await page.setViewportSize({ width: 1181, height: VH });
    await expect(u.review.footnoteNote).toBeVisible();
  });
});
