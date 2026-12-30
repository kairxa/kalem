import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';

const RESERVED_WORD = /^(null|Null|NULL|~|true|True|TRUE|false|False|FALSE|y|Y|yes|Yes|YES|n|N|no|No|NO|on|On|ON|off|Off|OFF)$/;
const NUMBERISH = /^[-+]?(\.[0-9]+|[0-9][0-9_]*(\.[0-9]*)?)([eE][-+]?[0-9]+)?$|^0x[0-9a-fA-F]+$|^0o[0-7]+$|^[-+]?\.(inf|Inf|INF)$|^\.(nan|NaN|NAN)$/;

export function plain(s: string, inFlow = false): string {
  const needs =
    s === '' ||
    s !== s.trim() ||
    /[\n\r\t\p{Cc}]/u.test(s) ||
    /^[-?:,[\]{}#&*!|>'"%@`]/.test(s) ||
    /: |:$| #/.test(s) ||
    RESERVED_WORD.test(s) ||
    NUMBERISH.test(s) ||
    (inFlow && /[,[\]{}]/.test(s));
  return needs ? JSON.stringify(s) : s;
}

export function flowValue(v: JsonValue | undefined, inFlow = true): string {
  if (v === null || v === undefined) return 'null';
  if (typeof v === 'string') return plain(v, inFlow);
  if (typeof v === 'number' || typeof v === 'boolean') return String(v);
  if (Array.isArray(v)) return `[${v.map((x) => flowValue(x)).join(', ')}]`;
  const e = Object.entries(v).filter(([, x]) => x !== undefined);
  return e.length ? `{ ${e.map(([k, x]) => `${plain(k, true)}: ${flowValue(x as JsonValue)}`).join(', ')} }` : '{}';
}

export interface RawFront {
  lines: string[];
  eol: string;
  finalEol?: boolean;
  base: Record<string, string>;
}

export const DOC_ORDER = ['id', 'title', 'label', 'status', 'synopsis', 'keywords', 'target', 'meta', 'trashed_from', 'type', 'default_type', 'order', 'author_note_before', 'author_note_after'];
export const ENTRY_ORDER = ['id', 'title', 'kind', 'aliases', 'summary', 'tint', 'link', 'name', 'family', 'meta'];

function yamlValue(v: JsonValue): string {
  if (typeof v === 'string') return plain(v);
  return flowValue(v, true);
}

function keyLines(key: string, v: JsonValue): string[] {
  if (key === 'meta' && v && typeof v === 'object' && !Array.isArray(v)) {
    const entries = Object.entries(v).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    return ['meta:', ...entries.map(([k, x]) => `  ${k}: ${yamlValue(x as JsonValue)}`)];
  }
  return [`${key}: ${yamlValue(v)}`];
}

export function renderPairs(pairs: [string, JsonValue][]): string[] {
  return pairs.flatMap(([k, v]) => keyLines(k, v));
}

interface Segment {
  key: string | null;
  lines: string[];
}

function segments(lines: string[]): Segment[] {
  const out: Segment[] = [];
  for (const line of lines) {
    const m = /^([^\s#\-][^:]*?)\s*:(\s|$)/.exec(line);
    if (m) out.push({ key: m[1].replace(/^["']|["']$/g, ''), lines: [line] });
    else if (/^(\s|- |-$)/.test(line) && out.length && out[out.length - 1].key !== null) out[out.length - 1].lines.push(line);
    else out.push({ key: null, lines: [line] });
  }
  return out;
}

export function patchFront(raw: RawFront, now: [string, JsonValue][], order: string[]): string[] {
  const segs = segments(raw.lines);
  const nowMap = new Map(now);
  const keys = new Set([...Object.keys(raw.base), ...nowMap.keys()]);
  for (const key of keys) {
    const value = nowMap.get(key);
    const json = value === undefined ? undefined : JSON.stringify(value);
    if (json === raw.base[key]) continue;
    const at = segs.findIndex((s) => s.key === key);
    if (value === undefined) {
      if (at >= 0) segs.splice(at, 1);
      continue;
    }
    const lines = keyLines(key, value);
    if (at >= 0) {
      segs[at] = { key, lines };
      continue;
    }
    const pos = order.indexOf(key);
    let after = -1;
    if (pos >= 0) {
      for (let i = pos - 1; i >= 0 && after < 0; i--) after = segs.findIndex((s) => s.key === order[i]);
    } else {
      for (let i = segs.length - 1; i >= 0 && after < 0; i--) if (segs[i].key !== null) after = i;
    }
    segs.splice(after + 1, 0, { key, lines });
  }
  return segs.flatMap((s) => s.lines);
}

export function baseOf(pairs: [string, JsonValue][]): Record<string, string> {
  return Object.fromEntries(pairs.map(([k, v]) => [k, JSON.stringify(v)]));
}
