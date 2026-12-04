import { expect, type Page } from '@playwright/test';

import * as layout from '../../src/lib/components/margin/layout';
import { cmDoc, leaderOf, markRanges, setCaret, type NoteGeom, type NotesGeometry } from './ui';

export const NOTE_GAP = 22;
export const LINE_OFFSET = 12;
export const TITLE_OFFSET = 4;
export const HEADER_Y = 9;
export const METER_GAP = 24;

export function layoutConstantsAreTheDoDs(): void {
  expect({ NOTE_GAP: layout.NOTE_GAP, LINE_OFFSET: layout.LINE_OFFSET, TITLE_OFFSET: layout.TITLE_OFFSET, HEADER_Y: layout.HEADER_Y, METER_GAP: layout.METER_GAP }).toEqual({
    NOTE_GAP,
    LINE_OFFSET,
    TITLE_OFFSET,
    HEADER_Y,
    METER_GAP,
  });
}

interface OracleNote {
  order: number;
  want: number;
  height: number;
  pinned: boolean;
  belowFold: boolean;
}

function oraclePlaces(notes: readonly OracleNote[], floor: number, meterLimit: number): { top: number; hidden: boolean }[] {
  const order = notes.map((_, i) => i).sort((a, b) => notes[a].order - notes[b].order || a - b);
  const top: number[] = notes.map((n) => n.want);
  let below = floor;
  for (const i of order) {
    const n = notes[i];
    top[i] = n.pinned ? n.want : Math.max(n.want, below);
    below = Math.max(below, top[i] + n.height + NOTE_GAP);
  }
  let limit = meterLimit;
  for (const i of [...order].reverse()) {
    const n = notes[i];
    if (n.belowFold && !n.pinned) continue;
    if (!n.pinned && top[i] + n.height > limit) top[i] = limit - n.height;
    limit = Math.min(limit, top[i] - NOTE_GAP);
  }
  const hidden = notes.map(() => false);
  below = floor;
  for (const i of order) {
    if (!notes[i].pinned && top[i] < below - 0.5) {
      hidden[i] = true;
      continue;
    }
    below = Math.max(below, top[i] + notes[i].height + NOTE_GAP);
  }
  return notes.map((_, i) => ({ top: top[i], hidden: hidden[i] }));
}

const bottom = (n: { box: { y: number; height: number } }) => n.box.y + n.box.height;
const near = (a: number, b: number, tol: number, what: string) => expect(Math.abs(a - b), `${what}: ${a.toFixed(1)} vs ${b.toFixed(1)}`).toBeLessThanOrEqual(tol);

export async function mentionLines(page: Page): Promise<{ line: number; from: number; to: number; entry: string; text: string }[]> {
  const doc = await cmDoc(page);
  const seen = new Set<number>();
  const out: { line: number; from: number; to: number; entry: string; text: string }[] = [];
  for (const m of await markRanges(page)) {
    const line = doc.slice(0, m.from).split('\n').length;
    if (seen.has(line)) continue;
    seen.add(line);
    out.push({ line, from: m.from, to: m.to, entry: m.entry, text: m.text });
  }
  return out;
}

export async function caretIn(page: Page, m: { from: number }): Promise<void> {
  await setCaret(page, m.from + 1);
  await page.mouse.move(2, 2);
}

export function expectNotesPlaced(g: NotesGeometry, ctx = ''): { hiddenForRoom: Set<string> } {
  const meterLimit = g.meter ? g.meter.y - METER_GAP : Infinity;
  for (const n of g.notes) expect(n.anchorY, `${ctx} ${n.kind} ${n.id}: anchor measured`).not.toBeNull();
  const all = [...g.notes.map((n) => ({ n, shown: true })), ...g.hiddenNotes.filter((n) => n.anchorY !== null).map((n) => ({ n, shown: false }))];
  const places = oraclePlaces(
    all.map(({ n }) => ({
      order: n.kind === 'synopsis' ? -1 : (n.from ?? 0),
      want: n.kind === 'synopsis' ? g.title!.y + TITLE_OFFSET : n.anchorY! - LINE_OFFSET,
      height: n.box.height,
      pinned: n.pinned,
      belowFold: belowFold(g, n),
    })),
    g.layer?.y ?? 0,
    meterLimit,
  );
  const hiddenForRoom = new Set<string>();
  all.forEach(({ n, shown }, i) => {
    const p = places[i];
    const what = `${ctx} ${n.kind} ${n.id}`;
    if (!shown) {
      expect(p.hidden, `${what}: hidden on the page, but the rules give it room at ${p.top.toFixed(0)}`).toBe(true);
      hiddenForRoom.add(n.id);
      return;
    }
    if (n.kind === 'synopsis') {
      expect(g.title, `${what}: a title`).not.toBeNull();
      near(n.box.y, g.title!.y + TITLE_OFFSET, 4, `${what}: top = title top + ${TITLE_OFFSET}`);
      return;
    }
    expect(p.hidden, `${what}: shown, so the rules must give it room`).toBe(false);
    const natural = n.anchorY! - LINE_OFFSET;
    const how = p.top >= natural - 0.5 ? `line middle − ${LINE_OFFSET}, or ${NOTE_GAP} px below the note before` : `lifted to end ${METER_GAP} px above the meter or the lifted note below it (anchor line top ${n.anchorTop!.toFixed(0)}, desk bottom ${g.scrollerBottom.toFixed(0)})`;
    near(n.box.y, p.top, 4, `${what}: top (${how})`);
  });
  const visible = [...g.notes].sort((a, b) => a.box.y - b.box.y);
  for (let i = 1; i < visible.length; i++) expect(visible[i].box.y, `${ctx} ${visible[i].id}: below ${visible[i - 1].id}`).toBeGreaterThanOrEqual(bottom(visible[i - 1]) + NOTE_GAP - 1);
  expectLeaders(g, ctx);
  return { hiddenForRoom };
}

const belowFold = (g: NotesGeometry, n: NoteGeom): boolean => n.anchorTop !== null && n.anchorTop >= g.scrollerBottom - 0.5;

export function expectLeaders(g: NotesGeometry, ctx = ''): void {
  expect(g.leaders.map((l) => l.id).sort(), `${ctx} one leader per visible note`).toEqual(g.notes.map((n) => n.id).sort());
  for (const id of g.hiddenIds) expect(leaderOf(g, id), `${ctx} no leader for hidden ${id}`).toBeUndefined();
  for (const n of g.notes) {
    const l = leaderOf(g, n.id)!;
    const what = `${ctx} ${n.kind} leader`;
    expect(l.kind, `${what}: testid`).toBe(n.kind);
    near(l.start.y, n.anchorY!, 4, `${what} start y = anchor`);
    near(l.start.x, g.columnRight, 8, `${what} start x = text column's edge`);
    const endTarget = (n.leaderTargetY ?? n.box.y) + HEADER_Y;
    near(l.end.y, endTarget, 4, `${what} end y = heading top + ${HEADER_Y}`);
    near(l.end.x, n.box.x, 8, `${what} end x = note's left edge`);
  }
}

export function expectNoOverlaps(g: NotesGeometry, ctx = '', opts: { detailsOpen?: boolean } = {}): void {
  const notes = [...g.notes].sort((a, b) => a.box.y - b.box.y);
  for (let i = 1; i < notes.length; i++) {
    const gap = notes[i].box.y - bottom(notes[i - 1]);
    expect(gap, `${ctx} gap ${notes[i - 1].kind} → ${notes[i].kind}`).toBeGreaterThanOrEqual(NOTE_GAP - 1);
  }
  if (!g.meter) return;
  for (const n of notes) {
    if (n.kind === 'synopsis' && opts.detailsOpen) continue;
    if (belowFold(g, n)) continue;
    const clear = bottom(n) <= g.meter.y + 0.5 || n.box.y >= g.meter.y + g.meter.height - 0.5;
    expect(clear, `${ctx} ${n.kind} [${n.box.y.toFixed(0)}–${bottom(n).toFixed(0)}] over the meter at ${g.meter.y.toFixed(0)}`).toBe(true);
  }
}

export function mustNote(g: NotesGeometry, kind: string, ctx = ''): NoteGeom {
  const n = g.notes.find((x) => x.kind === kind);
  expect(n, `${ctx} a visible ${kind} note`).toBeDefined();
  return n!;
}

export const NOTE_BOXES_EXPR = `(() => {
  const b = (sel) => {
    const el = document.querySelector(sel);
    if (!el || getComputedStyle(el).visibility !== 'visible') return null;
    const r = el.getBoundingClientRect();
    return r.height ? [r.x, r.y, r.width, r.height].map((v) => Math.round(v * 10) / 10) : null;
  };
  return { syn: b('[data-testid="synopsis-note"]'), card: b('[data-testid="codex-card"]') };
})()`;
export type NoteBoxes = { syn: number[] | null; card: number[] | null };

export function placedNote(page: Page, selector: string): Promise<{ shown: boolean; top: number }> {
  return page.evaluate((sel) => {
    const el = document.querySelector<HTMLElement>(sel);
    if (!el || !(el.offsetParent instanceof HTMLElement)) return { shown: false, top: NaN };
    const shown = getComputedStyle(el).visibility === 'visible' && el.classList.contains('placed');
    return { shown, top: el.offsetParent.getBoundingClientRect().top + el.offsetParent.clientTop + el.offsetTop };
  }, selector);
}

export async function expectHeaderClear(page: Page, ctx = ''): Promise<void> {
  const r = await page.evaluate(() => {
    const h = document.querySelector('[data-testid="margin-header"]');
    if (!h) return null;
    const box = (el: Element) => {
      const b = el.getBoundingClientRect();
      return { x: b.x, y: b.y, w: b.width, h: b.height };
    };
    const notes = [...document.querySelectorAll('.note')]
      .filter((n) => getComputedStyle(n).visibility !== 'hidden' && n.getBoundingClientRect().height > 0)
      .map((n) => ({ id: n.getAttribute('data-testid') ?? n.className, ...box(n) }));
    return { header: box(h), notes };
  });
  expect(r, `${ctx} a margin header`).not.toBeNull();
  const { header: h, notes } = r!;
  for (const n of notes) {
    const apart = h.x + h.w <= n.x + 0.5 || n.x + n.w <= h.x + 0.5 || h.y + h.h <= n.y + 0.5 || n.y + n.h <= h.y + 0.5;
    expect(apart, `${ctx} header [${h.x.toFixed(0)},${h.y.toFixed(0)} ${h.w.toFixed(0)}×${h.h.toFixed(0)}] vs ${n.id} [${n.x.toFixed(0)},${n.y.toFixed(0)} ${n.w.toFixed(0)}×${n.h.toFixed(0)}]`).toBe(true);
    if (n.id === 'synopsis-note') expect(h.y + h.h, `${ctx} header bottom ≥ 8 px above the synopsis note (${n.y.toFixed(0)})`).toBeLessThanOrEqual(n.y - 8);
  }
}
