import type { BeatDef } from '../lib/ipc/types/BeatDef';
import type { FieldDef } from '../lib/ipc/types/FieldDef';
import type { IpcError } from '../lib/ipc/types/IpcError';
import type { MetaPatch } from '../lib/ipc/types/MetaPatch';
import type { PlotColumn } from '../lib/ipc/types/PlotColumn';
import type { PlotConfig } from '../lib/ipc/types/PlotConfig';
import type { PlotlineDef } from '../lib/ipc/types/PlotlineDef';
import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';
import { PLOTLINE_INKS, isObj, readPlotlines, text as textOf } from './mock-fields';
import { plain } from './mock-front';
import { flow, parseYaml, scalar } from './mock-yaml';

export interface BuiltinBeats {
  v: number;
  templates: { id: string; beats: { id: string; at: number; end?: number }[] }[];
}

export const BUILTIN_TEMPLATES = ['three-act', 'save-the-cat', 'heros-journey', 'seven-point'];
const BEAT_ID = /^[a-z0-9][a-z0-9-]{0,39}$/;
const KNOWN_PLOT_KEYS = ['structure', 'beats', 'columns'];

const invalid = (message: string): IpcError => ({ kind: 'invalid', message });

interface Doc {
  lines: string[];
  eol: string;
}

function split(text: string): Doc {
  const eol = text.includes('\r\n') ? '\r\n' : '\n';
  const lines = text.split(eol);
  if (lines[lines.length - 1] === '') lines.pop();
  return { lines, eol };
}

const join = (d: Doc): string => (d.lines.length ? d.lines.join(d.eol) + d.eol : '');

interface Entry {
  key: string;
  start: number;
  end: number;
}

const KEY = /^([A-Za-z_][A-Za-z0-9_-]*)[ \t]*:(?:[ \t]|$)/;

function entriesOf(lines: string[]): Entry[] {
  const out: Entry[] = [];
  lines.forEach((l, i) => {
    const m = KEY.exec(l);
    if (m) out.push({ key: m[1], start: i, end: i + 1 });
  });
  out.forEach((e, k) => {
    const limit = k + 1 < out.length ? out[k + 1].start : lines.length;
    for (let i = e.start + 1; i < limit; i++) if (/^[ \t]+\S/.test(lines[i]) || /^-(\s|$)/.test(lines[i])) e.end = i + 1;
  });
  return out;
}

function insertAfter(d: Doc, entry: string[], keys: string[]): void {
  const es = entriesOf(d.lines);
  for (const k of keys) {
    const e = es.find((x) => x.key === k);
    if (e) return void d.lines.splice(e.end, 0, ...entry);
  }
  d.lines.push(...entry);
}

const PLOTLINES_AFTER = ['statuses', 'labels', 'targets', 'lang', 'title', 'id'];
const PLOT_AFTER = ['fields', 'plotlines', ...PLOTLINES_AFTER];

function valueOf(d: Doc, e: Entry): unknown {
  try {
    const v = parseYaml(d.lines.slice(e.start, e.end).join('\n'));
    return isObj(v) ? v[e.key] : undefined;
  } catch {
    return undefined;
  }
}

export function withoutEntries(text: string, keys: string[]): string {
  const d = split(text);
  for (const e of entriesOf(d.lines).filter((x) => keys.includes(x.key)).reverse()) d.lines.splice(e.start, e.end - e.start);
  return join(d);
}

function textEntry(d: Doc, e: Entry | undefined): string | null {
  if (!e) return null;
  const rest = d.lines[e.start].replace(KEY, '').replace(/(^|\s)#.*$/, '').trim();
  const block = /^([|>])([+-]?)$/.exec(rest);
  if (block) {
    const body = d.lines.slice(e.start + 1, e.end);
    const indent = Math.min(...body.filter((l) => l.trim()).map((l) => l.length - l.trimStart().length));
    const rows = body.map((l) => (l.trim() ? l.slice(indent) : ''));
    let s = block[1] === '|' ? rows.join('\n') : rows.join('\n').replace(/([^\n])\n(?=[^\n])/g, '$1 ');
    if (block[2] !== '-') s += '\n';
    return s.trim() ? s : null;
  }
  const v = valueOf(d, e);
  return typeof v === 'string' && v.trim() ? v : null;
}

export function setFieldsText(yaml: string, block: string): string {
  const d = split(yaml);
  const e = entriesOf(d.lines).find((x) => x.key === 'fields');
  const lines = block.replace(/\n$/, '').split('\n');
  if (e) d.lines.splice(e.start, e.end - e.start, ...lines);
  else insertAfter(d, lines, ['plotlines', ...PLOTLINES_AFTER]);
  return join(d);
}

export function setTextEntry(text: string, key: 'logline' | 'synopsis', value: string): string {
  const d = split(text);
  const es = entriesOf(d.lines);
  const old = es.find((x) => x.key === key);
  if (old) d.lines.splice(old.start, old.end - old.start);
  insertAfter(d, [`${key}: ${scalar(value)}`], key === 'logline' ? ['title', 'id'] : ['logline', 'title', 'id']);
  return join(d);
}

function trailingComment(line: string): string {
  const rest = line.replace(KEY, '');
  let at = 0;
  const q = rest.trimStart()[0];
  if (q === '"' || q === "'") {
    const open = rest.indexOf(q);
    let i = open + 1;
    while (i < rest.length && (rest[i] !== q || (q === '"' && rest[i - 1] === '\\'))) i++;
    at = i + 1;
  }
  const m = /\s+#.*$/.exec(rest.slice(at));
  return m ? m[0] : '';
}

const bookValue = (v: string): string => (v.includes("'") ? JSON.stringify(v) : plain(v));

export function bookSetText(yaml: string, patch: { logline?: string | null; synopsis?: string | null }): string {
  for (const k of ['logline', 'synopsis'] as const) {
    const v = patch[k];
    if (typeof v === 'string' && /[\r\n]/.test(v)) throw invalid(`${k} must be one line`);
  }
  const d = split(yaml);
  for (const k of ['logline', 'synopsis'] as const) {
    const v = patch[k];
    if (v === undefined) continue;
    const e = entriesOf(d.lines).find((x) => x.key === k);
    const value = typeof v === 'string' ? v.trim() : '';
    if (!value) {
      if (e) d.lines.splice(e.start, e.end - e.start);
      continue;
    }
    if (e && textEntry(d, e) === value) continue;
    const comment = e && e.end - e.start === 1 ? trailingComment(d.lines[e.start]) : '';
    const line = `${k}: ${bookValue(value)}${comment}`;
    if (e) d.lines.splice(e.start, e.end - e.start, line);
    else insertAfter(d, [line], k === 'logline' ? ['title', 'id'] : ['logline', 'title', 'id']);
  }
  return join(d);
}

export function carryOver(base: string, raw: string): string {
  const r = split(raw);
  const b = split(base);
  const res = entriesOf(r.lines);
  for (const key of ['logline', 'synopsis', 'plot']) {
    const e = res.find((x) => x.key === key);
    if (!e || entriesOf(b.lines).some((x) => x.key === key)) continue;
    const lines = r.lines.slice(e.start, e.end);
    insertAfter(b, lines, key === 'plot' ? PLOT_AFTER : key === 'logline' ? ['title', 'id'] : ['logline', 'title', 'id']);
  }
  return join(b);
}

export interface PlotRead {
  plotlines: PlotlineDef[];
  logline: string | null;
  synopsis: string | null;
  plot: PlotConfig;
  beatField: FieldDef | null;
}

function builtinBeats(builtin: BuiltinBeats | null, template: string): BeatDef[] | null {
  const t = builtin?.templates.find((x) => x.id === template);
  return t ? t.beats.map((b) => ({ id: b.id, name: null, at: b.at, end: b.end ?? null })) : null;
}

function beatFieldOf(structure: PlotConfig['structure']): FieldDef | null {
  return structure ? { key: 'beat', name: null, type: 'choice', options: structure.beats.map((b) => b.id), reserved: true } : null;
}

export function withBeatField(fields: FieldDef[], structure: PlotConfig['structure']): FieldDef[] {
  const derived = beatFieldOf(structure);
  return derived ? [...fields.filter((f) => f.key !== 'beat'), derived] : fields;
}

function readBeat(raw: unknown): BeatDef | null {
  if (!isObj(raw)) return null;
  const id = textOf(raw.id);
  const name = textOf(raw.name);
  const at = raw.at;
  const end = raw.end;
  if (!id || !BEAT_ID.test(id) || !name?.trim()) return null;
  if (typeof at !== 'number' || !Number.isFinite(at) || at < 0 || at > 100) return null;
  if (end !== undefined && end !== null && (typeof end !== 'number' || !Number.isFinite(end) || end < at || end > 100)) return null;
  return { id, name, at, end: typeof end === 'number' ? end : null };
}

function readPlotValue(v: unknown, builtin: BuiltinBeats | null): PlotConfig {
  const empty: PlotConfig = { structure: null, columns: [] };
  if (!isObj(v)) return empty;
  let structure: PlotConfig['structure'] = null;
  const template = textOf(v.structure)?.trim();
  const seen = new Set<string>();
  const beats: BeatDef[] = [];
  for (const raw of Array.isArray(v.beats) ? v.beats : []) {
    const b = readBeat(raw);
    if (!b || seen.has(b.id)) continue;
    seen.add(b.id);
    beats.push(b);
  }
  if (template === 'custom') {
    if (beats.length) structure = { template, beats };
  } else if (template && BUILTIN_TEMPLATES.includes(template)) {
    const beats = builtinBeats(builtin, template);
    if (beats) structure = { template, beats };
  }
  const columns: PlotColumn[] = [];
  for (const raw of Array.isArray(v.columns) ? v.columns : []) {
    if (!isObj(raw)) continue;
    const id = textOf(raw.id)?.trim();
    const parent = textOf(raw.parent)?.trim();
    if (!id || !parent || columns.some((c) => c.id === id)) continue;
    const title = textOf(raw.title);
    columns.push({ id, title: title?.trim() ? title : null, parent, after: textOf(raw.after)?.trim() || null });
  }
  return template !== 'custom' && beats.length ? { structure, columns, custom_beats: beats } : { structure, columns };
}

export function readPlot(yaml: string, builtin: BuiltinBeats | null): PlotRead {
  const d = split(yaml);
  const es = entriesOf(d.lines);
  const entry = (k: string) => es.find((e) => e.key === k);
  const pl = entry('plotlines');
  const pe = entry('plot');
  const plot = readPlotValue(pe ? valueOf(d, pe) : null, builtin);
  return {
    plotlines: pl ? readPlotlines(valueOf(d, pl)) : [],
    logline: textEntry(d, entry('logline')),
    synopsis: textEntry(d, entry('synopsis')),
    plot,
    beatField: beatFieldOf(plot.structure),
  };
}

interface Item {
  id: string;
  name: string | null;
  color: string | null;
  extra: [string, JsonValue][];
  lead: string[];
  body: string[];
}

function plotlineItems(d: Doc, e: Entry): { items: Item[]; tail: string[]; indent: string; inline: boolean } {
  const inline = d.lines[e.start].replace(KEY, '').replace(/(^|\s)#.*$/, '').trim() !== '';
  const items: Item[] = [];
  let lead: string[] = [];
  let indent = '  ';
  let dash = -1;
  for (let i = e.start + 1; i < e.end; i++) {
    const line = d.lines[i];
    const ind = line.length - line.trimStart().length;
    if (/^\s*-(\s|$)/.test(line) && (dash < 0 || ind <= dash)) {
      if (dash < 0) indent = line.slice(0, ind);
      dash = ind;
      items.push({ id: '', name: null, color: null, extra: [], lead, body: [line] });
      lead = [];
    } else if (!line.trim() || line.trimStart().startsWith('#')) lead.push(line);
    else if (items.length) {
      const it = items[items.length - 1];
      it.body.push(...lead, line);
      lead = [];
    }
  }
  for (const it of items) {
    try {
      const v = parseYaml(it.body.join('\n'));
      const o = Array.isArray(v) ? v[0] : null;
      const read = readPlotlines([o])[0];
      it.id = read?.id ?? '';
      it.name = read?.name ?? null;
      it.color = read?.color ?? null;
      if (isObj(o)) it.extra = Object.entries(o).filter(([k]) => k !== 'id' && k !== 'name' && k !== 'color') as [string, JsonValue][];
    } catch {
    }
  }
  if (inline) {
    for (const p of readPlotlines(valueOf(d, e))) items.push({ id: p.id, name: p.name, color: p.color ?? null, extra: [], lead: [], body: [] });
  }
  return { items, tail: lead, indent, inline };
}

function text(s: string): string {
  const plainUnicode = /[^\x00-\x7f]/.test(s) && /^\p{L}[\p{L}\p{N}\p{M} _.’-]*$/u.test(s) && !/ $/.test(s);
  return !s.includes("'") && plainUnicode ? s : scalar(s);
}

const plotlineLine = (indent: string, id: string, name: string | null, color: string | null, extra: [string, JsonValue][]) =>
  `${indent}- { ${[`id: ${scalar(id)}`, ...(name ? [`name: ${text(name)}`] : []), ...(color ? [`color: ${color}`] : []), ...extra.map(([k, x]) => `${scalar(k)}: ${flow(x)}`)].join(', ')} }`;

export function plotlinesSetText(yaml: string, list: PlotlineDef[]): string {
  if (!Array.isArray(list)) throw `invalid args \`plotlines\` for command \`plotlines_set\`: ${JSON.stringify(list)}`;
  const seen = new Set<string>();
  for (const p of list) {
    if (typeof p?.id !== 'string' || !p.id.trim()) throw invalid('a plotline id is blank');
    if (p.id.length > 64 || /[\r\n]/.test(p.id)) throw invalid(`bad plotline id: ${JSON.stringify(p.id)}`);
    if (seen.has(p.id)) throw invalid(`duplicate plotline id: ${p.id}`);
    seen.add(p.id);
    if (p.name !== null && p.name !== undefined && (typeof p.name !== 'string' || !p.name.trim())) throw invalid(`plotline ${p.id}: the name is blank`);
    if (p.name && /[\r\n]/.test(p.name)) throw invalid(`plotline ${p.id}: the name has a line break`);
    if (p.color != null && !(PLOTLINE_INKS as readonly string[]).includes(p.color)) throw invalid(`plotline ${p.id}: the color ${JSON.stringify(p.color)} is not a plotline ink`);
  }
  const d = split(yaml);
  const e = entriesOf(d.lines).find((x) => x.key === 'plotlines');
  if (!list.length) {
    if (!e) return yaml;
    d.lines.splice(e.start, e.end - e.start);
    return join(d);
  }
  const old = e ? plotlineItems(d, e) : { items: [] as Item[], tail: [] as string[], indent: '  ', inline: false };
  const lines: string[] = [e && !old.inline ? d.lines[e.start] : 'plotlines:'];
  for (const p of list) {
    const name = p.name?.trim() || null;
    const color = p.color ?? null;
    const was = old.items.find((x) => x.id === p.id);
    if (was && was.body.length && was.name === name && was.color === color) lines.push(...was.lead, ...was.body);
    else lines.push(...(was?.lead ?? []), plotlineLine(old.indent, p.id, name, color, was?.extra ?? []));
  }
  lines.push(...old.tail);
  if (e) d.lines.splice(e.start, e.end - e.start, ...lines);
  else insertAfter(d, lines, PLOTLINES_AFTER);
  const out = join(d);
  return out === join(split(yaml)) ? yaml : out;
}

const normPlot = (c: PlotConfig) =>
  JSON.stringify({
    s: c.structure ? { t: c.structure.template, b: c.structure.template === 'custom' ? c.structure.beats.map((b) => [b.id, b.name, b.at, b.end ?? null]) : [] } : null,
    c: c.columns.map((x) => [x.id, x.title?.trim() || null, x.parent, x.after ?? null]),
  });

function unknownPlotLines(d: Doc, e: Entry): string[] {
  const rest = d.lines[e.start].replace(KEY, '').replace(/(^|\s)#.*$/, '').trim();
  if (rest) {
    const v = valueOf(d, e);
    return isObj(v) ? Object.entries(v).filter(([k]) => !KNOWN_PLOT_KEYS.includes(k)).map(([k, x]) => `  ${scalar(k)}: ${flow(x)}`) : [];
  }
  const body = d.lines.slice(e.start + 1, e.end);
  const content = body.filter((l) => l.trim() && !l.trimStart().startsWith('#'));
  if (!content.length) return [];
  const ind = Math.min(...content.map((l) => l.length - l.trimStart().length));
  const out: string[] = [];
  let keep = false;
  for (const l of body) {
    const m = l.length - l.trimStart().length === ind ? /^\s*("[^"]*"|'[^']*'|[^\s:#][^:]*?)\s*:(\s|$)/.exec(l) : null;
    if (m) keep = !KNOWN_PLOT_KEYS.includes(m[1]);
    if (keep) out.push(l);
  }
  while (out.length && !out[out.length - 1].trim()) out.pop();
  return out;
}

function beatsLines(d: Doc, e: Entry): string[] {
  const rest = d.lines[e.start].replace(KEY, '').replace(/(^|\s)#.*$/, '').trim();
  if (rest) {
    const v = valueOf(d, e);
    if (!isObj(v) || !('beats' in v)) return [];
    const list = v.beats;
    return Array.isArray(list) ? ['  beats:', ...list.map((b) => `    - ${flow(b as JsonValue)}`)] : [`  beats: ${flow(list as JsonValue)}`];
  }
  const body = d.lines.slice(e.start + 1, e.end);
  const content = body.filter((l) => l.trim() && !l.trimStart().startsWith('#'));
  if (!content.length) return [];
  const ind = Math.min(...content.map((l) => l.length - l.trimStart().length));
  const out: string[] = [];
  let notes: string[] = [];
  let inBeats = false;
  for (const l of body) {
    const lead = l.length - l.trimStart().length;
    if (!l.trim() || (l.trimStart().startsWith('#') && (!inBeats || lead <= ind))) {
      notes.push(l);
      continue;
    }
    const m = lead === ind ? /^\s*("[^"]*"|'[^']*'|[^\s:#][^:]*?)\s*:(\s|$)/.exec(l) : null;
    if (m) {
      inBeats = m[1] === 'beats';
      if (inBeats) out.push(...notes);
    } else if (inBeats) out.push(...notes);
    notes = [];
    if (inBeats) out.push(l);
  }
  return out;
}

export function plotSetText(yaml: string, plot: PlotConfig, liveFolders: string[], newId: () => string, builtin: BuiltinBeats | null): string {
  if (!plot || typeof plot !== 'object' || !Array.isArray(plot.columns)) throw `invalid args \`plot\` for command \`plot_set\`: ${JSON.stringify(plot)}`;
  const s = plot.structure;
  if (s) {
    if (s.template !== 'custom' && !BUILTIN_TEMPLATES.includes(s.template)) throw invalid(`unknown structure: ${s.template}`);
    if (s.template === 'custom') {
      if (!s.beats?.length) throw invalid('a custom structure needs a beat');
      const seen = new Set<string>();
      for (const b of s.beats) {
        if (typeof b.id !== 'string' || !BEAT_ID.test(b.id)) throw invalid(`bad beat id: ${JSON.stringify(b.id)}`);
        if (seen.has(b.id)) throw invalid(`duplicate beat id: ${b.id}`);
        seen.add(b.id);
        if (typeof b.name !== 'string' || !b.name.trim() || /[\r\n]/.test(b.name)) throw invalid(`beat ${b.id}: the name is blank`);
        if (typeof b.at !== 'number' || !(b.at >= 0 && b.at <= 100)) throw invalid(`beat ${b.id}: at is outside 0-100`);
        if (b.end !== null && b.end !== undefined && (typeof b.end !== 'number' || !(b.end >= b.at && b.end <= 100))) throw invalid(`beat ${b.id}: bad end`);
      }
    }
  }
  const cur = readPlot(yaml, builtin).plot;
  const ids = new Set<string>();
  for (const c of plot.columns) {
    const kept = !!c.id && cur.columns.some((x) => x.id === c.id && x.parent === c.parent);
    if (!liveFolders.includes(c.parent) && !kept) throw invalid(`column parent is not a manuscript folder: ${c.parent}`);
    if (c.id) {
      if (ids.has(c.id)) throw invalid(`duplicate column id: ${c.id}`);
      ids.add(c.id);
    }
  }
  const d = split(yaml);
  const e = entriesOf(d.lines).find((x) => x.key === 'plot');
  if (normPlot(cur) === normPlot(plot)) return yaml;
  const columns = plot.columns.map((c) => {
    let id = c.id;
    while (!id || (!c.id && (ids.has(id) || yaml.includes(id)))) id = newId();
    ids.add(id);
    return { ...c, id };
  });
  const lines: string[] = [];
  if (s) {
    lines.push(`  structure: ${s.template}`);
    if (s.template === 'custom') {
      lines.push('  beats:');
      for (const b of s.beats) lines.push(`    - { id: ${b.id}, name: ${text(b.name!)}, at: ${b.at}${b.end !== null && b.end !== undefined ? `, end: ${b.end}` : ''} }`);
    }
  }
  if (e && s?.template !== 'custom') lines.push(...beatsLines(d, e));
  if (columns.length) {
    lines.push('  columns:');
    for (const c of columns) {
      const title = c.title?.trim();
      lines.push(`    - { id: ${c.id}, ${title ? `title: ${text(title)}, ` : ''}parent: ${c.parent}${c.after ? `, after: ${c.after}` : ''} }`);
    }
  }
  if (e) lines.push(...unknownPlotLines(d, e));
  if (!lines.length) {
    if (e) d.lines.splice(e.start, e.end - e.start);
    return join(d);
  }
  if (e) d.lines.splice(e.start, e.end - e.start, 'plot:', ...lines);
  else insertAfter(d, ['plot:', ...lines], PLOT_AFTER);
  return join(d);
}

export function checkMetaPatch(patch: MetaPatch): void {
  if (!patch || typeof patch !== 'object' || Array.isArray(patch)) throw invalid('bad meta patch');
  if (patch.target !== undefined && patch.target !== null && !(Number.isFinite(patch.target) && patch.target > 0)) throw invalid('target must be positive');
  if (patch.keywords?.some((k) => typeof k !== 'string' || !k.trim())) throw invalid('a keyword is blank');
  for (const v of [patch.label, patch.status]) if (typeof v === 'string' && !v.trim()) throw invalid('a label or status is blank');
  if (patch.meta && Object.keys(patch.meta).some((k) => !k.trim())) throw invalid('a meta key is blank');
}
