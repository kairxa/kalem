import { getLocale, messages, t, type MessageKey } from '../i18n';
import type { BeatDef, BinderNode, BinderTree, CountUnit, PlotStructure } from '../ipc';

export const TEMPLATES = ['three-act', 'save-the-cat', 'heros-journey', 'seven-point', 'custom'] as const;

export interface BeatPlace {
  beat: BeatDef;
  expected: number;
  expectedEnd: number | null;
  actual: number | null;
  actualEnd: number | null;
  scenes: string[];
  delta: number | null;
}

export function beatOf(node: BinderNode): string | null {
  const v = node.meta?.beat;
  return typeof v === 'string' && v.trim() ? v.trim() : null;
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

export function beatPlaces(tree: BinderTree, structure: PlotStructure | null, unit: CountUnit): BeatPlace[] {
  if (!structure) return [];
  const docs = manuscriptDocs(tree);
  const total = docs.reduce((s, d) => s + d.counts[unit], 0);
  const span = new Map<string, [number, number]>();
  let before = 0;
  docs.forEach((d, i) => {
    const own = d.counts[unit];
    span.set(d.id, total > 0 ? [before / total, (before + own) / total] : [i / docs.length, (i + 1) / docs.length]);
    before += own;
  });
  return structure.beats.map((beat) => {
    const scenes = docs.filter((d) => beatOf(d) === beat.id).map((d) => d.id);
    const first = scenes.length ? span.get(scenes[0])! : null;
    const last = scenes.length ? span.get(scenes[scenes.length - 1])! : null;
    const expected = beat.at / 100;
    return {
      beat,
      expected,
      expectedEnd: beat.end == null ? null : beat.end / 100,
      actual: first ? first[0] : null,
      actualEnd: last ? last[1] : null,
      scenes,
      delta: first ? first[0] - expected : null,
    };
  });
}

export function beatName(beat: BeatDef, template: string): string {
  if (beat.name) return beat.name;
  const key = `beat.${template}.${beat.id}`;
  return key in messages.en ? t(key as MessageKey) : beat.id;
}

export function templateName(template: string): string {
  const key = `plot.template.${template}`;
  return key in messages.en ? t(key as MessageKey) : template;
}

export function fieldValueLabel(structure: PlotStructure | null, key: string, value: string): string {
  if (key !== 'beat' || !structure) return value;
  const beat = structure.beats.find((b) => b.id === value);
  return beat ? beatName(beat, structure.template) : value;
}

const percentFormats = new Map<string, Intl.NumberFormat>();

export function formatPercent(fraction: number): string {
  const locale = getLocale();
  let f = percentFormats.get(locale);
  if (!f) percentFormats.set(locale, (f = new Intl.NumberFormat(locale, { style: 'percent' })));
  return f.format(fraction);
}

export interface BeatRow {
  id: string | null;
  name: string;
  at: string;
  end: string;
}

export interface RowsError {
  error: 'errorEmpty' | 'errorName' | 'errorAt' | 'errorEnd';
  row: number;
}

export function parsePercent(text: string): number | null {
  const s = text.trim().replace(',', '.');
  if (!/^\d+(\.\d+)?$/.test(s)) return null;
  const n = Number(s);
  return n <= 100 ? n : null;
}

export function beatSlug(name: string): string {
  const plain = name.normalize('NFKD').replace(/\p{M}/gu, '').replace(/['’ʼ]/gu, '').toLowerCase();
  let out = (plain.match(/[a-z0-9]+/g) ?? []).join('-');
  if (out.length > 40) out = out.slice(0, 40).replace(/-+$/, '');
  return out || 'beat';
}

const BEAT_ID = /^[a-z0-9][a-z0-9-]{0,39}$/;

export function rowsToBeats(rows: readonly BeatRow[]): { beats: BeatDef[] } | RowsError {
  if (!rows.length) return { error: 'errorEmpty', row: -1 };
  const parsed: { name: string; at: number; end: number | null }[] = [];
  for (const [i, r] of rows.entries()) {
    const name = r.name.trim();
    if (!name) return { error: 'errorName', row: i };
    const at = parsePercent(r.at);
    if (at === null) return { error: 'errorAt', row: i };
    let end: number | null = null;
    if (r.end.trim()) {
      end = parsePercent(r.end);
      if (end === null || end < at) return { error: 'errorEnd', row: i };
    }
    parsed.push({ name, at, end });
  }
  const taken = new Set<string>();
  const kept = rows.map((r) => (r.id && BEAT_ID.test(r.id) && !taken.has(r.id) ? (taken.add(r.id), r.id) : null));
  const beats = parsed.map((p, i) => {
    let id = kept[i];
    if (!id) {
      const base = beatSlug(p.name);
      id = base;
      for (let n = 2; taken.has(id); n++) id = `${base.slice(0, 40 - String(n).length - 1)}-${n}`;
      taken.add(id);
    }
    return { id, name: p.name, at: p.at, end: p.end };
  });
  return { beats };
}
