import { t } from '../i18n';
import type { BeatDef, BinderNode, BinderTree, CountUnit, PlotStructure } from '../ipc';
import { formatNumber } from '../stores/stats.svelte';
import { beatName, formatPercent, templateName, type BeatPlace } from './beats';
import type { Column } from './grid';

type DriftKind = 'on' | 'late' | 'early';

export interface Drift {
  points: number;
  kind: DriftKind;
}

export function beatSpan(beat: BeatDef): [number, number] {
  const end = beat.end ?? beat.at;
  return [beat.at, Math.max(beat.at, end)];
}

export function ringOf(beat: BeatDef): number {
  const [from, to] = beatSpan(beat);
  return (from + to) / 2;
}

export function drift(actual: number, beat: BeatDef): Drift {
  const at = Math.round(actual);
  const [from, to] = beatSpan(beat);
  if (at < from) return { points: Math.round(from - at), kind: 'early' };
  if (at > to) return { points: Math.round(at - to), kind: 'late' };
  return { points: 0, kind: 'on' };
}

export const percentOf = (fraction: number) => Math.max(0, Math.min(100, Math.round(fraction * 100)));

export function spanLabel(beat: BeatDef): string {
  const [from, to] = beatSpan(beat);
  if (to === from) return formatPercent(from / 100);
  return `${formatNumber(from)}–${formatPercent(to / 100)}`;
}

export function driftShort(d: Drift): string {
  if (d.kind === 'on') return t('plot.drift.on');
  return d.kind === 'late' ? `+${formatNumber(d.points)}` : `−${formatNumber(d.points)}`;
}

export function driftText(d: Drift): string {
  if (d.kind === 'on') return t('plot.drift.onFull');
  const one = d.points === 1;
  const n = formatNumber(d.points);
  if (d.kind === 'late') return t(one ? 'plot.drift.late1' : 'plot.drift.late', { n });
  return t(one ? 'plot.drift.early1' : 'plot.drift.early', { n });
}

function manuscriptDocs(tree: BinderTree): BinderNode[] {
  const out: BinderNode[] = [];
  const walk = (nodes: readonly BinderNode[]) => {
    for (const n of nodes) {
      if (n.kind === 'doc') out.push(n);
      walk(n.children);
    }
  };
  walk(tree.manuscript.children);
  return out;
}

export function sceneStarts(tree: BinderTree, unit: CountUnit): Map<string, number> {
  const docs = manuscriptDocs(tree);
  const total = docs.reduce((s, d) => s + d.counts[unit], 0);
  const out = new Map<string, number>();
  let before = 0;
  docs.forEach((d, i) => {
    out.set(d.id, total > 0 ? before / total : docs.length ? i / docs.length : 0);
    before += d.counts[unit];
  });
  return out;
}

export function previewText(beat: BeatDef, structure: PlotStructure, start: number, replaces: string | null): string {
  const span = spanLabel(beat);
  const d = drift(start * 100, beat);
  const base = t('plot.preview', { at: formatPercent(percentOf(start) / 100), span, drift: driftText(d) });
  if (!replaces || replaces === beat.id) return base;
  const old = structure.beats.find((b) => b.id === replaces);
  return old ? `${base} · ${t('plot.previewReplaces', { name: beatName(old, structure.template) })}` : base;
}

export interface Share {
  key: string;
  title: string;
  from: number;
  to: number;
  count: number;
  scenes: number;
}

export function chapterShares(columns: readonly Column[], nodes: ReadonlyMap<string, BinderNode>, unit: CountUnit): Share[] {
  const parts = columns
    .filter((c) => c.kind === 'chapter' || c.kind === 'loose')
    .map((c) => ({ c, count: c.scenes.reduce((s, id) => s + (nodes.get(id)?.counts[unit] ?? 0), 0) }));
  const total = parts.reduce((s, p) => s + p.count, 0);
  const scenes = parts.reduce((s, p) => s + p.c.scenes.length, 0);
  const out: Share[] = [];
  let before = 0;
  let seen = 0;
  for (const { c, count } of parts) {
    if (!c.scenes.length) continue;
    const from = total > 0 ? before / total : seen / Math.max(1, scenes);
    before += count;
    seen += c.scenes.length;
    const to = total > 0 ? before / total : seen / Math.max(1, scenes);
    out.push({ key: c.key, title: c.title ?? '', from, to, count, scenes: c.scenes.length });
  }
  return out;
}

export interface Placed {
  place: BeatPlace;
  at: number;
  drift: Drift;
}

export function placedBeats(places: readonly BeatPlace[]): Placed[] {
  const out: Placed[] = [];
  for (const p of places) {
    if (p.actual === null) continue;
    const at = percentOf(p.actual);
    out.push({ place: p, at, drift: drift(at, p.beat) });
  }
  return out;
}

export function pacingNote(structure: PlotStructure, places: readonly BeatPlace[], emptyChapter: string | null): string {
  const placed = placedBeats(places);
  const name = templateName(structure.template);
  let note: string;
  if (!placed.length) note = t('plot.note.none');
  else {
    const worst = placed.reduce((a, b) => (b.drift.points > a.drift.points ? b : a));
    if (worst.drift.points > 15) {
      note = t(worst.drift.kind === 'late' ? 'plot.note.late' : 'plot.note.early', {
        beat: beatName(worst.place.beat, structure.template),
        at: formatPercent(worst.at / 100),
        n: formatNumber(worst.drift.points),
        template: name,
        span: spanLabel(worst.place.beat),
      });
      if (emptyChapter && worst.drift.kind === 'late') note += ` ${t('plot.note.emptyChapter', { title: emptyChapter })}`;
    } else if (worst.drift.points === 0) note = t('plot.note.on', { template: name });
    else note = t('plot.note.close', { template: name, n: formatNumber(worst.drift.points) });
  }
  return note;
}
