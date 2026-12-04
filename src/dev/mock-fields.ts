import type { FieldDef } from '../lib/ipc/types/FieldDef';
import type { FieldType } from '../lib/ipc/types/FieldType';
import type { Ink } from '../lib/ipc/types/Ink';
import type { IpcError } from '../lib/ipc/types/IpcError';
import type { PlotlineDef } from '../lib/ipc/types/PlotlineDef';
import type { TagDef } from '../lib/ipc/types/TagDef';
import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';
import { flow, scalar } from './mock-yaml';

export const RESERVED_FIELDS: FieldDef[] = [
  { key: 'pov', name: null, type: 'codex-ref', options: [], reserved: true },
  { key: 'story_date', name: null, type: 'text', options: [], reserved: true },
  { key: 'story_sort', name: null, type: 'sort-key', options: [], reserved: true },
  { key: 'location', name: null, type: 'text', options: [], reserved: true },
  { key: 'plotlines', name: null, type: 'plotlines', options: [], reserved: true },
];

const FIELD_TYPES: FieldType[] = ['text', 'number', 'date', 'choice', 'sort-key', 'plotlines', 'codex-ref'];
const FIELD_KEY = /^[a-z][a-z0-9_]{0,31}$/;
export const INKS: Ink[] = ['nezumi', 'ai', 'fuji', 'koke', 'kaki', 'kuchiba', 'akari', 'shu'];

export interface FileField {
  key: string;
  name: string | null;
  type: FieldType;
  options: string[];
  extra: Record<string, JsonValue>;
  raw?: JsonValue;
  skipped?: boolean;
}

export const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);

export function text(v: unknown): string | null {
  if (typeof v === 'string') return v;
  if (typeof v === 'number' || typeof v === 'boolean') return String(v);
  return null;
}

const invalid = (message: string): IpcError => ({ kind: 'invalid', message });

const STATUS_INK: Record<string, Ink> = { todo: 'nezumi', draft: 'ai', revised: 'fuji', done: 'koke' };
const LABEL_INK: Record<string, Ink> = { chapter: 'kuchiba', interlude: 'kaki', 'vn-route': 'ai' };

export function readTags(v: unknown, kind: 'status' | 'label'): TagDef[] {
  if (!Array.isArray(v)) return [];
  const defaults = kind === 'status' ? STATUS_INK : LABEL_INK;
  const out: TagDef[] = [];
  for (const item of v) {
    const id = isObj(item) ? text(item.id) : text(item);
    if (!id) continue;
    const color = isObj(item) && INKS.includes(item.color as Ink) ? (item.color as Ink) : isObj(item) && item.color != null ? 'nezumi' : (defaults[id] ?? 'nezumi');
    out.push({ id, name: isObj(item) ? text(item.name) : null, color });
  }
  return out;
}

export function readFields(v: unknown): FileField[] {
  if (!isObj(v)) return [];
  const out: FileField[] = [];
  for (const [key, raw] of Object.entries(v)) {
    const o = isObj(raw) ? raw : {};
    const type = FIELD_TYPES.includes(o.type as FieldType) ? (o.type as FieldType) : 'text';
    const options = Array.isArray(o.options) ? o.options.map(text).filter((x): x is string => x !== null) : [];
    const extra: Record<string, JsonValue> = {};
    for (const [k, x] of Object.entries(o)) if (!['type', 'name', 'options'].includes(k)) extra[k] = x as JsonValue;
    const name = text(o.name);
    out.push({ key, name: name?.trim() ? name : null, type, options, extra, raw: raw as JsonValue, skipped: !FIELD_KEY.test(key) || undefined });
  }
  return out;
}

function plotlineName(v: unknown): string | null {
  const name = text(v);
  if (!name?.trim()) return null;
  return /[\r\n]/.test(name)
    ? name
        .split(/[\r\n]/)
        .map((x) => x.trim())
        .filter(Boolean)
        .join(' ')
    : name;
}

export function readPlotlines(v: unknown): PlotlineDef[] {
  if (!Array.isArray(v)) return [];
  const out: PlotlineDef[] = [];
  for (const p of v) {
    const id = (isObj(p) ? text(p.id) : text(p))?.trim();
    if (!id || [...id].length > 64 || /[\r\n]/.test(id) || out.some((x) => x.id === id)) continue;
    const color = isObj(p) ? plotlineColor(p.color) : null;
    out.push({ id, name: isObj(p) ? plotlineName(p.name) : null, ...(color ? { color } : {}) });
  }
  return out;
}

export const PLOTLINE_INKS = ['ai', 'fuji', 'koke', 'kaki', 'kuchiba', 'seiji', 'nezumi'] as const;

function plotlineColor(v: unknown): string | null {
  const ink = text(v)?.trim();
  return ink && (PLOTLINE_INKS as readonly string[]).includes(ink) ? ink : null;
}

export function deriveFields(file: FileField[] | null): FieldDef[] {
  const out: FieldDef[] = (file ?? []).filter((f) => !f.skipped).map((f) => {
    const r = RESERVED_FIELDS.find((x) => x.key === f.key);
    const type = r ? r.type : f.type;
    return { key: f.key, name: f.name, type, options: type === 'choice' ? [...f.options] : [], reserved: !!r };
  });
  for (const r of RESERVED_FIELDS) if (!out.some((f) => f.key === r.key)) out.push(structuredClone(r));
  return out;
}

export function checkFields(defs: FieldDef[], old: FileField[] | null): FileField[] {
  if (!Array.isArray(defs)) throw `invalid args \`fields\` for command \`fields_set\`: ${JSON.stringify(defs)}`;
  const seen = new Set<string>();
  const out: FileField[] = [];
  const read = deriveFields(old);
  for (const d of defs) {
    if (!d || !FIELD_TYPES.includes(d.type)) throw `invalid args \`fields\` for command \`fields_set\`: ${JSON.stringify(d)}`;
    if (typeof d.key !== 'string' || !FIELD_KEY.test(d.key)) throw invalid(`bad field key: ${JSON.stringify(d.key)}`);
    if (seen.has(d.key)) throw invalid(`duplicate field key: ${d.key}`);
    seen.add(d.key);
    if (d.name !== null && (typeof d.name !== 'string' || !d.name.trim())) throw invalid(`field ${d.key}: the name is blank`);
    const r = RESERVED_FIELDS.find((x) => x.key === d.key);
    if (r && r.type !== d.type) throw invalid(`field ${d.key} is reserved with type ${r.type}`);
    const prev = old?.find((f) => f.key === d.key && !f.skipped);
    const was = read.find((f) => f.key === d.key);
    const options = d.type === 'choice' ? (d.options ?? []).map(String) : [];
    const name = d.name === null ? null : d.name.trim();
    const same = !!prev && !!was && was.name === name && was.type === d.type && JSON.stringify(was.options) === JSON.stringify(options);
    out.push(
      same
        ? structuredClone(prev)
        : { key: d.key, name, type: d.type, options, extra: structuredClone(prev?.extra ?? {}) },
    );
  }
  const missing = RESERVED_FIELDS.filter((r) => !seen.has(r.key)).map((r) => r.key);
  if (missing.length) throw invalid(`reserved fields missing: ${missing.join(', ')}`);
  (old ?? []).forEach((f, j) => {
    if (!f.skipped) return;
    let at = 0;
    for (let i = j - 1; i >= 0; i--) {
      const k = out.findIndex((x) => x.key === old![i].key);
      if (k >= 0) {
        at = k + 1;
        break;
      }
    }
    out.splice(at, 0, structuredClone(f));
  });
  return out;
}

export function renderFields(file: FileField[]): string {
  const line = (f: FileField) => {
    if (f.raw !== undefined) {
      if (!isObj(f.raw)) return `  ${scalar(f.key)}: ${flow(f.raw)}\n`;
      const o = f.raw as Record<string, JsonValue>;
      const keys = [...['type', 'name', 'options'].filter((k) => k in o), ...Object.keys(o).filter((k) => !['type', 'name', 'options'].includes(k))];
      return `  ${scalar(f.key)}: { ${keys.map((k) => `${scalar(k)}: ${flow(o[k])}`).join(', ')} }\n`;
    }
    const parts = [`type: ${f.type}`];
    if (f.name) parts.push(`name: ${scalar(f.name)}`);
    if (f.type === 'choice') parts.push(`options: ${flow(f.options)}`);
    for (const [k, v] of Object.entries(f.extra)) parts.push(`${scalar(k)}: ${flow(v)}`);
    return `  ${f.key}: { ${parts.join(', ')} }\n`;
  };
  return `fields:\n${file.map(line).join('')}`;
}

export function renderPlotlines(list: PlotlineDef[]): string {
  return `plotlines:\n${list.map((p) => `  - ${flow({ id: p.id, ...(p.name ? { name: p.name } : {}), ...(p.color ? { color: p.color } : {}) })}\n`).join('')}`;
}
