import type { Lifespan } from '../ipc/types/Lifespan';
import type { PlotlineDef } from '../ipc/types/PlotlineDef';
import type { TimelineItem } from '../ipc/types/TimelineItem';
import type { TimelineMark } from '../ipc/types/TimelineMark';

export type LaneMode = 'plotline' | 'pov' | 'type' | 'one';

export const SLIP_W = 150;
const ECHO_W = 124;
export const FOLD_W = 58;
export const GUTTER_W = 118;
export const SEG_PAD_L = 36;
export const SEG_PAD_R = SLIP_W + 24;
const MIN_SEG = 190;
const MAX_SEG = 760;
const STOP_W = SLIP_W + 26;
const MAX_W = 6000;
export const FOLD_GAP_DAYS = 540;
export const WORLD_LANE = '__world';
export const NO_LANE = '__none';

export interface Segment {
  kind: 'seg' | 'fold';
  id: string;
  from: number;
  to: number;
  x: number;
  w: number;
  years: number;
  inside: string[];
  unfolded?: boolean;
  stops: number[];
}

export interface Layout {
  segments: Segment[];
  width: number;
  lo: number;
  hi: number;
  hpd: number;
}

export interface Cluster {
  id: string;
  label: string;
  from: number;
  to: number;
}

export interface Tick {
  x: number;
  label: string;
  major: boolean;
  align?: 'start' | 'end';
}

export interface PlacedSlip {
  item: TimelineItem;
  lane: string;
  row: number;
  x: number;
  w: number;
  echo: boolean;
  endX: number | null;
  flashback: boolean;
}

export interface Lane {
  id: string;
  name: string;
  roman: string;
  rows: number;
  slips: PlacedSlip[];
  primary: number;
  echoes: number;
}

export interface Plumb {
  x: number;
  minute: number;
  ids: string[];
}

const LONGEST_DAY = 99 * 60;

export function minutesOf(at: { day: number; minute: number | null }, hpd: number): number {
  const dayMin = hpd * 60;
  const m = at.minute ?? 0;
  return at.day * dayMin + (m < dayMin ? m : dayMin - 1 + (m - dayMin + 1) / LONGEST_DAY);
}

export function itemTime(item: TimelineItem, hpd: number): number {
  return minutesOf(item.start, hpd);
}

function itemEndTime(item: TimelineItem, hpd: number): number {
  return item.end ? minutesOf(item.end, hpd) : itemTime(item, hpd);
}

export function roman(n: number): string {
  const table: [number, string][] = [
    [1000, 'M'],
    [900, 'CM'],
    [500, 'D'],
    [400, 'CD'],
    [100, 'C'],
    [90, 'XC'],
    [50, 'L'],
    [40, 'XL'],
    [10, 'X'],
    [9, 'IX'],
    [5, 'V'],
    [4, 'IV'],
    [1, 'I'],
  ];
  let rest = Math.max(0, Math.floor(n));
  let out = '';
  for (const [v, s] of table) {
    while (rest >= v) {
      out += s;
      rest -= v;
    }
  }
  return out;
}

export function buildLayout(times: number[], hpd: number, avgYear: number, unfolded: ReadonlySet<string> = new Set()): Layout {
  const dayMin = hpd * 60;
  const all = [...new Set(times)].sort((a, b) => a - b);
  if (!all.length) return { segments: [], width: 0, lo: 0, hi: 0, hpd };
  const clusters: number[][] = [];
  for (const m of all) {
    const last = clusters.at(-1);
    if (last && (m - last[last.length - 1]) / dayMin <= FOLD_GAP_DAYS) last.push(m);
    else clusters.push([m]);
  }
  const segments: Segment[] = [];
  let x = 0;
  clusters.forEach((c, i) => {
    if (i > 0) {
      const prev = clusters[i - 1];
      const from = prev[prev.length - 1];
      const to = c[0];
      const id = `fold:${Math.floor(from / dayMin)}`;
      const years = Math.max(1, Math.round((to - from) / dayMin / avgYear));
      const open = unfolded.has(id);
      const w = open ? Math.min(MAX_SEG * 2, Math.max(MIN_SEG, years * 46)) : FOLD_W;
      segments.push({ kind: 'fold', id, from, to, x, w, years, inside: [], unfolded: open, stops: [] });
      x += w;
    }
    const inner = Math.max(MIN_SEG, Math.min(MAX_W, (c.length - 1) * STOP_W));
    segments.push({ kind: 'seg', id: `seg:${Math.floor(c[0] / dayMin)}`, from: c[0], to: c[c.length - 1], x, w: inner + SEG_PAD_L + SEG_PAD_R, years: (c[c.length - 1] - c[0]) / dayMin / avgYear, inside: [], stops: c });
    x += inner + SEG_PAD_L + SEG_PAD_R;
  });
  return { segments, width: x, lo: Math.floor(all[0] / dayMin), hi: Math.floor(all[all.length - 1] / dayMin), hpd };
}

function segX(s: Segment, minutes: number): number {
  const left = s.x + SEG_PAD_L;
  const inner = s.w - SEG_PAD_L - SEG_PAD_R;
  const n = s.stops.length;
  if (n <= 1) return left + inner / 2;
  const step = inner / (n - 1);
  if (minutes <= s.stops[0]) return left;
  for (let i = 0; i < n - 1; i++) {
    const a = s.stops[i];
    const b = s.stops[i + 1];
    if (minutes <= b) return left + (i + (minutes - a) / Math.max(1, b - a)) * step;
  }
  return left + inner;
}

export function xOf(layout: Layout, minutes: number): number {
  const segs = layout.segments;
  if (!segs.length) return 0;
  if (minutes <= segs[0].from) return segX(segs[0], minutes);
  for (const s of segs) {
    if (s.kind === 'seg' && minutes >= s.from && minutes <= s.to) return segX(s, minutes);
    if (s.kind === 'fold' && minutes > s.from && minutes < s.to) return s.x + ((minutes - s.from) / Math.max(1, s.to - s.from)) * s.w;
  }
  return segX(segs[segs.length - 1], minutes);
}

export function timeAt(layout: Layout, x: number): number | null {
  for (const s of layout.segments) {
    if (s.kind === 'fold') {
      if (s.unfolded && x >= s.x && x <= s.x + s.w) return s.from + ((x - s.x) / Math.max(1, s.w)) * (s.to - s.from);
      continue;
    }
    const left = s.x + SEG_PAD_L;
    const inner = s.w - SEG_PAD_L - SEG_PAD_R;
    if (x < s.x || x > s.x + s.w) continue;
    const n = s.stops.length;
    if (n <= 1) return s.stops[0] ?? s.from;
    const pos = Math.max(0, Math.min(n - 1, ((x - left) / inner) * (n - 1)));
    const i = Math.min(n - 2, Math.floor(pos));
    return s.stops[i] + (pos - i) * (s.stops[i + 1] - s.stops[i]);
  }
  return null;
}

export function segmentAt(layout: Layout, minutes: number): Segment | null {
  return layout.segments.find((s) => minutes >= s.from && minutes <= s.to) ?? null;
}

function clock(minute: number): string {
  return `${String(Math.floor(minute / 60)).padStart(2, '0')}:${String(minute % 60).padStart(2, '0')}`;
}

export function ticksFor(layout: Layout, years: TimelineMark[], months: TimelineMark[], timed: ReadonlyMap<number, number> = new Map(), yearAt: ReadonlyMap<number, string> = new Map()): Tick[] {
  const dayMin = layout.hpd * 60;
  const out: Tick[] = [];
  const before = (marks: TimelineMark[], day: number) => [...marks].reverse().find((m) => m.day <= day)?.label ?? null;
  for (const s of layout.segments) {
    if (s.kind === 'fold') {
      if (!s.unfolded) continue;
      for (const y of years) if (y.day * dayMin > s.from && y.day * dayMin < s.to) out.push({ x: xOf(layout, y.day * dayMin), label: y.label, major: false });
      continue;
    }
    const firstDay = Math.floor(s.from / dayMin);
    const spanDays = (s.to - s.from) / dayMin;
    out.push({ x: xOf(layout, s.from), label: yearAt.get(s.from) ?? before(years, firstDay) ?? years[0]?.label ?? '', major: true });
    s.stops.forEach((m, i) => {
      const day = Math.floor(m / dayMin);
      const raw = timed.get(m);
      const label = spanDays <= 3 ? (raw !== undefined ? clock(raw) : null) : spanDays <= 800 ? before(months, day) : before(years, day);
      if (label && (i > 0 || spanDays <= 3)) out.push({ x: xOf(layout, m), label, major: false });
    });
  }
  return [...thin(out.filter((t) => t.major), 60), ...thin(out.filter((t) => !t.major), 46)];
}

function thin(ticks: Tick[], gap: number): Tick[] {
  const out: Tick[] = [];
  for (const t of [...ticks].sort((a, b) => a.x - b.x)) {
    const last = out.at(-1);
    if (last && t.x - last.x < gap) continue;
    out.push(t);
  }
  return out;
}

export interface LaneContext {
  mode: LaneMode;
  plotlines: readonly PlotlineDef[];
  names: {
    world: string;
    none: string;
    scenes: string;
    events: string;
    codex: string;
    all: string;
    nobody: string;
  };
}

function laneKeys(item: TimelineItem, mode: LaneMode): string[] {
  if (mode === 'one') return ['all'];
  if (mode === 'type') return [item.source];
  if (item.source === 'codex') return [WORLD_LANE];
  if (mode === 'pov') {
    if (item.source === 'event') return [WORLD_LANE];
    const pov = item.cast[0];
    return [pov ? (pov.entry ?? pov.name) : NO_LANE];
  }
  if (!item.plotlines.length) return item.source === 'event' ? [WORLD_LANE] : [NO_LANE];
  return item.plotlines;
}

export function flashbacks(items: readonly TimelineItem[]): Set<string> {
  const scenes = items.filter((i) => i.source === 'scene' && i.manuscript).sort((a, b) => a.manuscript!.order - b.manuscript!.order);
  const out = new Set<string>();
  let latest = -Infinity;
  for (const s of scenes) {
    const t = s.start.day * 100_000 + (s.start.minute ?? 0);
    if (t < latest) out.add(s.id);
    latest = Math.max(latest, t);
  }
  return out;
}

export function buildLanes(items: readonly TimelineItem[], layout: Layout, ctx: LaneContext): Lane[] {
  const flash = flashbacks(items);
  const order: string[] = [];
  const names = new Map<string, string>();
  const note = (id: string, name: string) => {
    if (!names.has(id)) {
      names.set(id, name);
      order.push(id);
    }
  };
  if (ctx.mode === 'plotline') for (const p of ctx.plotlines) note(p.id, p.name ?? p.id);
  if (ctx.mode === 'type') {
    note('scene', ctx.names.scenes);
    note('event', ctx.names.events);
    note('codex', ctx.names.codex);
  }
  if (ctx.mode === 'one') note('all', ctx.names.all);
  const placed = new Map<string, PlacedSlip[]>();
  for (const item of items) {
    const keys = laneKeys(item, ctx.mode);
    keys.forEach((k, i) => {
      if (!names.has(k)) {
        const name = k === WORLD_LANE ? ctx.names.world : k === NO_LANE ? (ctx.mode === 'pov' ? ctx.names.nobody : ctx.names.none) : ctx.mode === 'pov' ? (item.cast.find((c) => (c.entry ?? c.name) === k)?.name ?? k) : k;
        note(k, name);
      }
      const echo = i > 0;
      const x = xOf(layout, itemTime(item, layout.hpd));
      const endX = item.end ? xOf(layout, itemEndTime(item, layout.hpd)) : null;
      const list = placed.get(k) ?? [];
      list.push({ item, lane: k, row: 0, x, w: echo ? ECHO_W : SLIP_W, echo, endX, flashback: flash.has(item.id) });
      placed.set(k, list);
    });
  }
  const tail = [WORLD_LANE, NO_LANE].filter((k) => names.has(k));
  const ids = [...order.filter((k) => !tail.includes(k)), ...tail];
  const lanes: Lane[] = [];
  for (const id of ids) {
    const slips = (placed.get(id) ?? []).sort((a, b) => a.x - b.x || Number(a.echo) - Number(b.echo));
    if (!slips.length && ctx.mode !== 'plotline') continue;
    const rowEnds: number[] = [];
    for (const s of slips) {
      let r = rowEnds.findIndex((end) => end + 8 <= s.x);
      if (r < 0) {
        r = rowEnds.length;
        rowEnds.push(0);
      }
      rowEnds[r] = s.x + s.w;
      s.row = r;
    }
    lanes.push({
      id,
      name: names.get(id) ?? id,
      roman: roman(lanes.length + 1),
      rows: Math.max(1, rowEnds.length),
      slips,
      primary: slips.filter((s) => !s.echo).length,
      echoes: slips.filter((s) => s.echo).length,
    });
  }
  return lanes.filter((l) => l.slips.length || ctx.mode === 'plotline');
}

export function plumbLines(lanes: readonly Lane[], hpd: number): Plumb[] {
  const groups = new Map<number, { x: number; minute: number; ids: string[]; lanes: Set<string> }>();
  for (const lane of lanes) {
    for (const s of lane.slips) {
      if (s.echo || s.item.start.minute === null) continue;
      const t = itemTime(s.item, hpd);
      const g = groups.get(t) ?? { x: s.x, minute: s.item.start.minute, ids: [], lanes: new Set<string>() };
      g.ids.push(s.item.id);
      g.lanes.add(lane.id);
      groups.set(t, g);
    }
  }
  return [...groups.entries()]
    .filter(([, g]) => g.lanes.size > 1)
    .map(([, g]) => ({ x: g.x, minute: g.minute, ids: g.ids }));
}

export interface Filter {
  text: string;
  plotlines: string[];
  people: string[];
  sources: string[];
  continuity: boolean;
}

export const NO_FILTER: Filter = { text: '', plotlines: [], people: [], sources: [], continuity: false };

export function isFiltered(f: Filter): boolean {
  return !!f.text.trim() || f.plotlines.length > 0 || f.people.length > 0 || f.sources.length > 0 || f.continuity;
}

export function matches(item: TimelineItem, f: Filter, flagged: ReadonlySet<string>): boolean {
  const q = f.text.trim().toLowerCase();
  if (q && ![item.title, item.notes ?? '', item.location ?? '', item.display, ...item.cast.map((c) => c.name)].some((s) => s.toLowerCase().includes(q))) return false;
  if (f.plotlines.length && !item.plotlines.some((p) => f.plotlines.includes(p))) return false;
  if (f.people.length && !item.cast.some((c) => f.people.includes(c.entry ?? c.name)) && !(item.entry && f.people.includes(item.entry))) return false;
  if (f.sources.length && !f.sources.includes(item.source)) return false;
  if (f.continuity && !flagged.has(item.id)) return false;
  return true;
}

export interface LifeTrack {
  life: Lifespan;
  x0: number;
  x1: number;
  alive: boolean;
  ages: { x: number; age: number }[];
  ghost: { x0: number; x1: number } | null;
}

export function lifeTracks(lives: readonly Lifespan[], layout: Layout, ageAt: (born: number, at: number) => number, ghosts: ReadonlyMap<string, number>): LifeTrack[] {
  const dayMin = layout.hpd * 60;
  return lives.map((life) => {
    const born = life.born ? minutesOf(life.born, layout.hpd) : (layout.segments[0]?.from ?? 0);
    const died = life.died ? minutesOf(life.died, layout.hpd) : null;
    const x0 = xOf(layout, born);
    const x1 = died !== null ? xOf(layout, died) : layout.width;
    const ages = life.born
      ? layout.segments
          .filter((s) => s.kind === 'seg' && s.from >= born && (died === null || s.from <= died))
          .map((s) => ({ x: xOf(layout, s.from), age: ageAt(life.born!.day, Math.floor(s.from / dayMin)) }))
          .filter((a) => a.age >= 0)
      : [];
    const ghostAt = ghosts.get(life.entry);
    return { life, x0, x1, alive: died === null, ages, ghost: died !== null && ghostAt !== undefined && ghostAt > x1 ? { x0: x1, x1: ghostAt } : null };
  });
}

export function approxAge(born: number, at: number, avgYear: number): number {
  return Math.floor((at - born) / avgYear);
}

export function nextItem(order: readonly string[], current: string | null, dir: 1 | -1): string | null {
  if (!order.length) return null;
  if (current === null) return dir === 1 ? order[0] : order[order.length - 1];
  const i = order.indexOf(current);
  if (i < 0) return order[0];
  return order[Math.max(0, Math.min(order.length - 1, i + dir))];
}

export function nearestInLane(lanes: readonly Lane[], current: PlacedSlip | null, dir: 1 | -1): string | null {
  if (!current) return null;
  const li = lanes.findIndex((l) => l.id === current.lane);
  for (let i = li + dir; i >= 0 && i < lanes.length; i += dir) {
    const slips = lanes[i].slips.filter((s) => !s.echo);
    if (!slips.length) continue;
    return slips.reduce((best, s) => (Math.abs(s.x - current.x) < Math.abs(best.x - current.x) ? s : best)).item.id;
  }
  return null;
}

export function clearOfGutter(lanes: readonly Lane[], want: number, view: number, max: number, keep?: { l: number; r: number }): number {
  const spans = lanes.flatMap((l) => l.slips.map((s) => [s.x - 4, s.x - 4 + s.w] as const));
  let left = Math.max(0, Math.min(max, want));
  for (let pass = 0; pass < 4; pass++) {
    const cut = spans.find(([a, b]) => a < left + 8 && b > left && a > 0);
    if (!cut) break;
    const show = Math.max(0, cut[0] - 8);
    left = !keep || keep.r <= show + view || cut[1] > max ? show : cut[1];
  }
  return left;
}
