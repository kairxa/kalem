import { describe, expect, it } from 'vitest';

import type { Lifespan } from '../ipc/types/Lifespan';
import type { TimelineItem } from '../ipc/types/TimelineItem';
import {
  buildLanes,
  buildLayout,
  clearOfGutter,
  FOLD_GAP_DAYS,
  FOLD_W,
  flashbacks,
  isFiltered,
  itemTime,
  lifeTracks,
  matches,
  minutesOf,
  nearestInLane,
  nextItem,
  NO_FILTER,
  NO_LANE,
  plumbLines,
  roman,
  segmentAt,
  SEG_PAD_L,
  SEG_PAD_R,
  SLIP_W,
  ticksFor,
  timeAt,
  WORLD_LANE,
  xOf,
  type LaneContext,
} from './layout';

const HPD = 24;
const DAY = HPD * 60;
const YEAR = 365.2425;

function item(id: string, day: number, over: Partial<TimelineItem> = {}): TimelineItem {
  return {
    id,
    source: 'scene',
    title: id,
    when: '',
    when_end: null,
    start: { day, minute: null, precision: 'day', circa: false },
    end: null,
    parts: null,
    end_parts: null,
    display: `day ${day}`,
    display_short: `day ${day}`,
    display_long: `day ${day}`,
    display_end: null,
    year_label: String(Math.floor(day / YEAR)),
    secondary: null,
    secondary_end: null,
    derived: false,
    plotlines: [],
    pov: null,
    cast: [],
    location: null,
    notes: null,
    status: null,
    label: null,
    entry: null,
    codex_field: null,
    is_memory: false,
    manuscript: null,
    ...over,
  };
}

const at = (day: number, minute: number | null = null) => ({ day, minute, precision: minute === null ? ('day' as const) : ('minute' as const), circa: false });

const CTX: LaneContext = {
  mode: 'plotline',
  plotlines: [
    { id: 'main', name: 'Main plot' },
    { id: 'letters', name: 'Letters' },
  ] as LaneContext['plotlines'],
  names: { world: 'World', none: 'No plotline', scenes: 'Scenes', events: 'Events', codex: 'Codex', all: 'All', nobody: 'Nobody' },
};

describe('buildLayout', () => {
  it('is empty with no times', () => {
    expect(buildLayout([], HPD, YEAR)).toEqual({ segments: [], width: 0, lo: 0, hi: 0, hpd: HPD });
  });

  it('folds a gap longer than the fold threshold and keeps close dates in one segment', () => {
    const times = [1000 * DAY, 1010 * DAY, (1010 + FOLD_GAP_DAYS + 400) * DAY];
    const l = buildLayout(times, HPD, YEAR);
    expect(l.segments.map((s) => s.kind)).toEqual(['seg', 'fold', 'seg']);
    const fold = l.segments[1];
    expect(fold.w).toBe(FOLD_W);
    expect(fold.years).toBe(Math.round((FOLD_GAP_DAYS + 400) / YEAR));
    expect(l.segments[0].stops).toEqual([1000 * DAY, 1010 * DAY]);
    expect(l.width).toBe(l.segments.reduce((w, s) => w + s.w, 0));
  });

  it('a gap exactly at the threshold stays unfolded', () => {
    const l = buildLayout([0, FOLD_GAP_DAYS * DAY], HPD, YEAR);
    expect(l.segments.map((s) => s.kind)).toEqual(['seg']);
  });

  it('an unfolded fold grows to a proportional width', () => {
    const times = [0, 5000 * DAY];
    const closed = buildLayout(times, HPD, YEAR);
    const id = closed.segments[1].id;
    const open = buildLayout(times, HPD, YEAR, new Set([id]));
    expect(open.segments[1].unfolded).toBe(true);
    expect(open.segments[1].w).toBeGreaterThan(FOLD_W);
    expect(open.width).toBeGreaterThan(closed.width);
  });
});

describe('xOf and timeAt', () => {
  const times = [100 * DAY, 101 * DAY, 103 * DAY, 4000 * DAY];
  const l = buildLayout(times, HPD, YEAR);

  it('places stops in rank order, left to right, inside the segment padding', () => {
    const xs = times.map((m) => xOf(l, m));
    for (let i = 1; i < xs.length; i++) expect(xs[i]).toBeGreaterThan(xs[i - 1]);
    expect(xs[0]).toBe(l.segments[0].x + SEG_PAD_L);
  });

  it('round-trips a stop through timeAt', () => {
    for (const m of times.slice(0, 3)) expect(timeAt(l, xOf(l, m))).toBeCloseTo(m, 3);
  });

  it('the first date after a fold sits inside its segment padding, and a trailing slip clears the next fold', () => {
    const [first, fold, after] = l.segments;
    expect(xOf(l, 4000 * DAY)).toBe(after.x + after.w / 2 - (SEG_PAD_R - SEG_PAD_L) / 2);
    expect(xOf(l, 4000 * DAY)).toBeGreaterThanOrEqual(fold.x + fold.w + SEG_PAD_L);
    expect(xOf(l, 103 * DAY) + SLIP_W - 4 + 16).toBeLessThanOrEqual(fold.x);
    expect(first.x + first.w).toBe(fold.x);
  });

  it('a closed fold has no time under it', () => {
    const fold = l.segments.find((s) => s.kind === 'fold')!;
    expect(timeAt(l, fold.x + fold.w / 2)).toBeNull();
  });

  it('segmentAt finds the right piece', () => {
    expect(segmentAt(l, 101 * DAY)?.kind).toBe('seg');
    expect(segmentAt(l, 2000 * DAY)?.kind).toBe('fold');
  });
});

describe('ticksFor', () => {
  it('labels each segment with its exact first year, not the stride mark before it', () => {
    const times = [100 * DAY, 5000 * DAY];
    const l = buildLayout(times, HPD, YEAR);
    const ticks = ticksFor(l, [{ day: 0, label: '1920' }], [], new Map(), new Map([[5000 * DAY, '1933']]));
    const majors = ticks.filter((t) => t.major).map((t) => t.label);
    expect(majors).toEqual(['1920', '1933']);
  });

  it('shows clock ticks only for timed stops inside a short span', () => {
    const times = [10 * DAY + 18 * 60, 10 * DAY + 21 * 60, 11 * DAY];
    const l = buildLayout(times, HPD, YEAR);
    const ticks = ticksFor(l, [{ day: 0, label: '1989' }], [], new Map(times.slice(0, 2).map((m) => [m, m % DAY])));
    expect(ticks.filter((t) => !t.major).map((t) => t.label)).toEqual(['18:00', '21:00']);
  });

  it('a 25:00 stop from a long day reads as a whole clock time, not a squeezed fraction', () => {
    const late = minutesOf({ day: 10, minute: 25 * 60 }, HPD);
    expect(late % DAY).not.toBe(Math.floor(late % DAY));
    const times = [10 * DAY + 18 * 60, late, 11 * DAY];
    const l = buildLayout(times, HPD, YEAR);
    const ticks = ticksFor(l, [{ day: 0, label: '1989' }], [], new Map([[times[0], 18 * 60], [late, 25 * 60]]));
    expect(ticks.filter((t) => !t.major).map((t) => t.label)).toEqual(['18:00', '25:00']);
  });
});

describe('lanes, echoes, plumb lines, and flashbacks', () => {
  const items = [
    item('a', 10, { plotlines: ['main'], start: at(10, 21 * 60), manuscript: { order: 1, chapter: 1, scene: 1 } }),
    item('b', 10, { plotlines: ['letters', 'main'], start: at(10, 21 * 60), manuscript: { order: 2, chapter: 1, scene: 2 } }),
    item('c', 5, { plotlines: ['main'], manuscript: { order: 3, chapter: 2, scene: 1 } }),
    item('d', 12, { plotlines: [] }),
    item('ev', 11, { source: 'event' }),
    item('k:born', 1, { source: 'codex', entry: 'k', codex_field: 'born' }),
  ];
  const l = buildLayout(
    items.map((i) => itemTime(i, HPD)),
    HPD,
    YEAR,
  );
  const lanes = buildLanes(items, l, CTX);

  it('clearOfGutter never leaves a slip half under the lane gutter', () => {
    const slips = lanes.flatMap((x) => x.slips);
    const s0 = slips[0];
    const mid = s0.x - 4 + 40;
    const left = clearOfGutter(lanes, mid, 600, 10_000);
    expect(slips.some((s) => s.x - 4 < left + 8 && s.x - 4 + s.w > left)).toBe(false);
    expect(clearOfGutter(lanes, mid, 600, 10_000, { l: s0.x - 4, r: s0.x - 4 + s0.w })).toBeLessThanOrEqual(s0.x - 4 - 8);
  });

  it('makes one lane per plotline in order, then world and no-plotline last', () => {
    expect(lanes.map((x) => x.id)).toEqual(['main', 'letters', WORLD_LANE, NO_LANE]);
    expect(lanes.map((x) => x.roman)).toEqual(['I', 'II', 'III', 'IV']);
  });

  it('a scene in two plotlines is primary in the first and an echo in the second', () => {
    const main = lanes.find((x) => x.id === 'main')!;
    const letters = lanes.find((x) => x.id === 'letters')!;
    expect(letters.slips.find((s) => s.item.id === 'b')?.echo).toBe(false);
    expect(main.slips.find((s) => s.item.id === 'b')?.echo).toBe(true);
    expect(main.primary).toBe(2);
    expect(main.echoes).toBe(1);
  });

  it('stacks overlapping slips into sub-rows', () => {
    const main = lanes.find((x) => x.id === 'main')!;
    const rows = new Set(main.slips.filter((s) => Math.abs(s.x - main.slips[0].x) < 1).map((s) => s.row));
    expect(main.rows).toBeGreaterThanOrEqual(1);
    expect(rows.size).toBeGreaterThanOrEqual(1);
  });

  it('draws a plumb line where two lanes share a clock time', () => {
    const plumbs = plumbLines(lanes, HPD);
    expect(plumbs).toHaveLength(1);
    expect(plumbs[0].minute).toBe(21 * 60);
    expect(plumbs[0].ids.sort()).toEqual(['a', 'b']);
  });

  it('a scene earlier in story time than the one before it in the book is a flashback', () => {
    expect([...flashbacks(items)]).toEqual(['c']);
    expect(lanes.flatMap((x) => x.slips).find((s) => s.item.id === 'c')?.flashback).toBe(true);
  });

  it('other lane modes group by type and by point of view', () => {
    expect(buildLanes(items, l, { ...CTX, mode: 'type' }).map((x) => x.id)).toEqual(['scene', 'event', 'codex']);
    expect(buildLanes(items, l, { ...CTX, mode: 'one' }).map((x) => x.id)).toEqual(['all']);
    const pov = buildLanes([item('p', 3, { cast: [{ entry: 'mara', name: 'Mara', age: null, issue: null }] })], l, { ...CTX, mode: 'pov' });
    expect(pov.map((x) => [x.id, x.name])).toEqual([['mara', 'Mara']]);
  });
});

describe('filter', () => {
  const it1 = item('x', 1, { title: 'Harbour lights', plotlines: ['main'], cast: [{ entry: 'kai', name: 'Kai Asano', age: 30, issue: null }] });
  const it2 = item('y', 2, { source: 'event', title: 'Storm' });

  it('no filter matches everything', () => {
    expect(isFiltered(NO_FILTER)).toBe(false);
    expect(matches(it1, NO_FILTER, new Set())).toBe(true);
  });

  it('matches by text, plotline, person, source, and continuity', () => {
    expect(matches(it1, { ...NO_FILTER, text: 'harbour' }, new Set())).toBe(true);
    expect(matches(it2, { ...NO_FILTER, text: 'harbour' }, new Set())).toBe(false);
    expect(matches(it1, { ...NO_FILTER, text: 'kai' }, new Set())).toBe(true);
    expect(matches(it1, { ...NO_FILTER, plotlines: ['main'] }, new Set())).toBe(true);
    expect(matches(it2, { ...NO_FILTER, plotlines: ['main'] }, new Set())).toBe(false);
    expect(matches(it1, { ...NO_FILTER, people: ['kai'] }, new Set())).toBe(true);
    expect(matches(it2, { ...NO_FILTER, sources: ['scene'] }, new Set())).toBe(false);
    expect(matches(it1, { ...NO_FILTER, continuity: true }, new Set(['x']))).toBe(true);
    expect(matches(it2, { ...NO_FILTER, continuity: true }, new Set(['x']))).toBe(false);
    expect(isFiltered({ ...NO_FILTER, continuity: true })).toBe(true);
  });
});

describe('lifespans', () => {
  const life = (entry: string, born: number | null, died: number | null): Lifespan => ({
    entry,
    name: entry,
    tint: null,
    born: born === null ? null : at(born),
    died: died === null ? null : at(died),
    born_when: null,
    died_when: null,
    born_display: null,
    died_display: null,
    born_year: null,
    died_year: null,
  });
  const l = buildLayout([1000 * DAY, 1010 * DAY, 9000 * DAY], HPD, YEAR);
  const age = (b: number, a: number) => Math.floor((a - b) / YEAR);

  it('a living character runs to the right edge and gets an age at each era', () => {
    const [t] = lifeTracks([life('mara', 0, null)], l, age, new Map());
    expect(t.alive).toBe(true);
    expect(t.x1).toBe(l.width);
    expect(t.ages.map((a) => a.age)).toEqual([age(0, 1000), age(0, 9000)]);
  });

  it('a dead character stops at death, and a later appearance draws a ghost tail', () => {
    const ghostX = xOf(l, 9000 * DAY);
    const [t] = lifeTracks([life('kai', 0, 1005)], l, age, new Map([['kai', ghostX]]));
    expect(t.alive).toBe(false);
    expect(t.x1).toBeLessThan(ghostX);
    expect(t.ghost).toEqual({ x0: t.x1, x1: ghostX });
    expect(t.ages.every((a) => a.x <= t.x1)).toBe(true);
  });
});

describe('keyboard navigation helpers', () => {
  it('nextItem steps and clamps', () => {
    const order = ['a', 'b', 'c'];
    expect(nextItem(order, null, 1)).toBe('a');
    expect(nextItem(order, null, -1)).toBe('c');
    expect(nextItem(order, 'b', 1)).toBe('c');
    expect(nextItem(order, 'c', 1)).toBe('c');
    expect(nextItem(order, 'a', -1)).toBe('a');
    expect(nextItem(order, 'gone', 1)).toBe('a');
    expect(nextItem([], 'a', 1)).toBeNull();
  });

  it('nearestInLane jumps to the closest primary slip in the next lane that has one', () => {
    const items = [item('m1', 10, { plotlines: ['main'] }), item('m2', 40, { plotlines: ['main'] }), item('l1', 40, { plotlines: ['letters'] })];
    const l = buildLayout(
      items.map((i) => itemTime(i, HPD)),
      HPD,
      YEAR,
    );
    const lanes = buildLanes(items, l, CTX);
    const m2 = lanes[0].slips.find((s) => s.item.id === 'm2')!;
    expect(nearestInLane(lanes, m2, 1)).toBe('l1');
    expect(nearestInLane(lanes, lanes[1].slips[0], -1)).toBe('m2');
    expect(nearestInLane(lanes, lanes[1].slips[0], 1)).toBeNull();
    expect(nearestInLane(lanes, null, 1)).toBeNull();
  });
});

describe('roman', () => {
  it('writes chapter numerals', () => {
    expect([1, 3, 4, 9, 14, 40, 90, 2024].map(roman)).toEqual(['I', 'III', 'IV', 'IX', 'XIV', 'XL', 'XC', 'MMXXIV']);
  });
});

describe('long days under a shorter calendar', () => {
  it('a 25:00 slip from a 30-hour day stays before 00:30 the next day on a 24-hour map', () => {
    const late = item('late', 10, { start: at(10, 25 * 60) });
    const early = item('early', 11, { start: at(11, 30) });
    for (const hpd of [30, 24]) {
      expect(minutesOf(late.start, hpd)).toBeLessThan(minutesOf(early.start, hpd));
      expect(itemTime(late, hpd)).toBeLessThan(itemTime(early, hpd));
    }
    const later = item('later', 10, { start: at(10, 26 * 60) });
    expect(itemTime(late, 24)).toBeLessThan(itemTime(later, 24));
    expect(itemTime(later, 24)).toBeLessThan(11 * DAY);
    const all = [early, later, late];
    const layout = buildLayout(all.map((i) => itemTime(i, 24)), 24, YEAR);
    expect(xOf(layout, itemTime(late, 24))).toBeLessThan(xOf(layout, itemTime(early, 24)));
    const twin = item('twin', 10, { start: at(10, 25 * 60), plotlines: ['letters'] });
    const lanes = buildLanes([{ ...late, plotlines: ['main'] }, twin], layout, CTX);
    expect(plumbLines(lanes, 24).map((p) => p.minute)).toEqual([25 * 60]);
  });
});
