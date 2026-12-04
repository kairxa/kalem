import { describe, expect, it } from 'vitest';
import { anchorTarget, HEADER_Y, LEAD_IN, LEAD_OUT, LEAD_RUN, layoutNotes, leaderPath, LINE_OFFSET, METER_GAP, NOTE_GAP, TITLE_DOT, TITLE_OFFSET, type NoteBox, type NotePlace } from './layout';

const note = (id: string, order: number, line: number, height: number, extra: Partial<NoteBox> = {}): NoteBox => ({
  id,
  order,
  ...anchorTarget('line', { top: line, height: 30 }),
  height,
  ...extra,
});
const synopsis = (title: number, height: number): NoteBox => ({ id: 'synopsis', order: -1, ...anchorTarget('title', { top: title, height: 43 }), height, pinned: true });
const free = { floor: 0, ceil: Infinity };
const byId = (out: NotePlace[], id: string) => out.find((p) => p.id === id)!;

function expectSound(notes: NoteBox[], out: NotePlace[], ceil: number) {
  const visible = out.filter((p) => !p.hidden);
  for (let i = 1; i < visible.length; i++) {
    const before = notes.find((n) => n.id === visible[i - 1].id)!;
    expect(visible[i].top - (visible[i - 1].top + before.height)).toBeGreaterThanOrEqual(NOTE_GAP - 1e-9);
  }
  for (const p of visible) {
    const n = notes.find((x) => x.id === p.id)!;
    if (!n.pinned && !n.belowFold) expect(p.top + n.height).toBeLessThanOrEqual(ceil + 1e-9);
  }
}

describe('the constants are the mockup\'s', () => {
  it('22 px gap, line middle − 12, title + 4, header at 9, 24 px above the meter, dot at 0.55, leader 6/6/8', () => {
    expect([NOTE_GAP, LINE_OFFSET, TITLE_OFFSET, HEADER_Y, METER_GAP, TITLE_DOT, LEAD_IN, LEAD_OUT, LEAD_RUN]).toEqual([22, 12, 4, 9, 24, 0.55, 6, 6, 8]);
  });
});

describe('layoutNotes', () => {
  it('aligns a line note 12 px above its line middle and the title note 4 px below the title top', () => {
    expect(anchorTarget('line', { top: 100, height: 30 })).toEqual({ want: 103, anchorY: 115 });
    expect(anchorTarget('title', { top: 40, height: 40 })).toEqual({ want: 44, anchorY: 62 });
    const [a] = layoutNotes([note('a', 5, 100, 60)], free);
    expect(a).toEqual({ id: 'a', top: 103, anchorY: 115, hidden: false, natural: 103 });
  });

  it('keeps document order and pushes down by NOTE_GAP; a pinned note never moves', () => {
    const out = layoutNotes([note('c', 20, 110, 50), note('syn', -1, 0, 200, { want: 40, pinned: true }), note('b', 10, 100, 50)], free);
    expect(out.map((p) => p.id)).toEqual(['syn', 'b', 'c']);
    expect(out[0].top).toBe(40);
    expect(out[1].top).toBe(40 + 200 + NOTE_GAP);
    expect(out[2].top).toBe(out[1].top + 50 + NOTE_GAP);
  });

  it('several notes on one line: input order on a tie, each 22 px below the one before, leaders all at the line', () => {
    const notes = [note('x', 50, 300, 40), note('y', 50, 300, 70), note('z', 50, 300, 30)];
    const out = layoutNotes(notes, free);
    expect(out.map((p) => p.id)).toEqual(['x', 'y', 'z']);
    expect(out.map((p) => p.top)).toEqual([303, 303 + 40 + 22, 303 + 40 + 22 + 70 + 22]);
    expect(new Set(out.map((p) => p.anchorY))).toEqual(new Set([315]));
    expectSound(notes, out, Infinity);
  });

  it('a note far below the one before keeps its own place (no pull up)', () => {
    const out = layoutNotes([note('a', 1, 100, 40), note('b', 2, 400, 40)], free);
    expect(byId(out, 'b').top).toBe(403);
  });

  it('lifts a note anchored in view above the meter, ending METER_GAP above it (ceil is meter top − 10)', () => {
    const lifted = layoutNotes([note('a', 5, 480, 60)], { floor: 0, ceil: 500 });
    expect(lifted[0]).toMatchObject({ top: 440, anchorY: 495, hidden: false });
  });

  it('the stack above a lifted note lifts in turn, bottom-up, keeping the gap', () => {
    const notes = [note('a', 1, 380, 50), note('b', 2, 400, 50), note('c', 3, 460, 50)];
    const out = layoutNotes(notes, { floor: 0, ceil: 520 });
    expect(out.map((p) => p.top)).toEqual([326, 398, 470]);
    expect(out.every((p) => !p.hidden)).toBe(true);
    expectSound(notes, out, 520);
  });

  it('a tall pinned block (the synopsis with Details): never moved or hidden, even past the meter; later notes go below or hide', () => {
    const notes = [synopsis(40, 700), note('in-view', 10, 200, 80), note('far', 90, 2000, 80, { belowFold: true })];
    const out = layoutNotes(notes, { floor: 0, ceil: 600 });
    expect(byId(out, 'synopsis')).toMatchObject({ top: 44, hidden: false });
    expect(byId(out, 'in-view').hidden).toBe(true);
    expect(byId(out, 'far')).toMatchObject({ top: 2003, hidden: false });
    expectSound(notes, out, 600);
  });

  it('a hidden note keeps its natural place (pushed below the pinned block): the margin grows to it', () => {
    const out = layoutNotes([synopsis(40, 700), note('card', 10, 200, 150)], { floor: 0, ceil: 600 });
    expect(byId(out, 'card')).toMatchObject({ hidden: true, natural: 44 + 700 + NOTE_GAP });
    const lifted = layoutNotes([synopsis(40, 700), note('card', 10, 200, 150)], { floor: 0, ceil: 600 + 44 + 700 + NOTE_GAP + 150 - 600 });
    expect(byId(lifted, 'card')).toMatchObject({ hidden: false, top: 44 + 700 + NOTE_GAP });
  });

  it('a note below the fold that is pushed stays below the note before it, not lifted', () => {
    const out = layoutNotes([synopsis(40, 900), note('a', 5, 920, 60, { belowFold: true })], { floor: 0, ceil: 800 });
    expect(byId(out, 'a')).toMatchObject({ top: 44 + 900 + NOTE_GAP, hidden: false });
  });

  it('a full margin: every visible note keeps the gap and ends above the meter; the ones with no room are hidden', () => {
    const notes = [synopsis(40, 150), ...Array.from({ length: 8 }, (_, i) => note(`n${i}`, 10 + i, 120 + i * 40, 90))];
    const out = layoutNotes(notes, { floor: 0, ceil: 700 });
    const visible = out.filter((p) => !p.hidden);
    const hidden = out.filter((p) => p.hidden);
    expect(visible.length).toBeGreaterThan(1);
    expect(hidden.length).toBeGreaterThan(0);
    expect(byId(out, 'synopsis').hidden).toBe(false);
    expect(byId(out, 'n7').hidden).toBe(false);
    expect(byId(out, 'n0').hidden).toBe(true);
    expectSound(notes, out, 700);
  });

  it('a note that would be lifted above the margin top is hidden', () => {
    const out = layoutNotes([note('a', 5, 20, 120)], { floor: 0, ceil: 100 });
    expect(out[0].hidden).toBe(true);
  });

  it('a fake third note type interleaves with the synopsis and a codex note by document order alone', () => {
    const specs = [
      { id: 'codex', kind: 'codex', order: 640, line: 500, height: 110 },
      { id: 'fake-1', kind: 'fake', order: 120, line: 260, height: 60 },
      { id: 'synopsis', kind: 'synopsis', order: -1, line: 40, height: 150 },
      { id: 'fake-2', kind: 'fake', order: 700, line: 500, height: 40 },
    ];
    const notes = specs.map((s) => (s.kind === 'synopsis' ? { ...synopsis(s.line, s.height), id: s.id } : note(s.id, s.order, s.line, s.height)));
    const out = layoutNotes(notes, { floor: 0, ceil: 860 });
    expect(out.map((p) => p.id)).toEqual(['synopsis', 'fake-1', 'codex', 'fake-2']);
    expect(byId(out, 'synopsis').top).toBe(44);
    expect(byId(out, 'fake-1').top).toBe(263);
    expect(byId(out, 'codex').top).toBe(503);
    expect(byId(out, 'fake-2').top).toBe(503 + 110 + NOTE_GAP);
    expect(out.every((p) => !p.hidden)).toBe(true);
    expectSound(notes, out, 860);
  });

  it('takes another gap when asked', () => {
    const out = layoutNotes([note('a', 1, 100, 40), note('b', 1, 100, 40)], { floor: 0, ceil: Infinity, gap: 10 });
    expect(out[1].top).toBe(103 + 40 + 10);
  });
});

describe('leaderPath', () => {
  it('draws the proof leader: dot end, short run, diagonal, short run into the header', () => {
    expect(leaderPath(115, 103, 56)).toBe('M6 115 H14 L42 112 H50');
  });

  it('is M6 y H14 L(w−14) (top+9) H(w−6) for any width', () => {
    expect(leaderPath(62, 44, 48)).toBe(`M6 62 H14 L${48 - 14} ${44 + 9} H${48 - 6}`);
  });

  it('honours a displaced header offset when context sits above the heading', () => {
    expect(leaderPath(115, 103, 56, 36)).toBe('M6 115 H14 L42 139 H50');
  });

  it('routes steep downward leaders vertically down the left lane before turning into the heading', () => {
    expect(leaderPath(100, 180, 56)).toBe('M6 100 H14 V161 L42 189 H50');
  });
});
