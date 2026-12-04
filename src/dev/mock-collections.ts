import type { Collection } from '../lib/ipc/types/Collection';
import type { Ink } from '../lib/ipc/types/Ink';
import type { IpcError } from '../lib/ipc/types/IpcError';
import type { SmartQuery } from '../lib/ipc/types/SmartQuery';
import type { TextScope } from '../lib/ipc/types/TextScope';
import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';
import { INKS, isObj, text } from './mock-fields';
import { flow, scalar } from './mock-yaml';

export interface StoredCollection extends Collection {
  extra: Record<string, JsonValue>;
  queryExtra?: Record<string, JsonValue>;
  scopeExtra?: JsonValue[];
  colorRaw?: JsonValue;
  readColor?: Ink;
  readScope?: TextScope[];
  skipped?: JsonValue;
}

export const liveCollections = (list: StoredCollection[]): StoredCollection[] => list.filter((c) => c.skipped === undefined);

export const takenIds = (list: StoredCollection[]): string[] =>
  list.map((c) => (c.skipped === undefined ? c.id : isObj(c.skipped) ? (text(c.skipped.id) ?? '') : ''));

const SCOPES: TextScope[] = ['title', 'synopsis', 'body'];
const KNOWN = ['id', 'name', 'kind', 'color', 'items', 'query'];
const QUERY_KEYS = ['text', 'regex', 'case', 'scope', 'filters'];

export const defaultQuery = (): SmartQuery => ({ text: null, regex: false, case: false, scope: [], filters: {} });

export function normalizeQuery(q: unknown): SmartQuery {
  const o = isObj(q) ? q : {};
  const filters: Record<string, string[]> = {};
  if (isObj(o.filters)) {
    for (const [k, v] of Object.entries(o.filters).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
      const list = Array.isArray(v) ? v : v === null || v === undefined ? [] : [v];
      filters[k] = list.map(text).filter((x): x is string => x !== null);
    }
  }
  return {
    text: text(o.text),
    regex: o.regex === true,
    case: o.case === true,
    scope: Array.isArray(o.scope) ? (o.scope.filter((s) => SCOPES.includes(s as TextScope)) as TextScope[]) : [],
    filters,
  };
}

export function readCollections(v: unknown): StoredCollection[] {
  if (v === null) return [];
  if (!Array.isArray(v)) throw new Error('collections.yaml is not a list');
  const out: StoredCollection[] = [];
  for (const e of v) {
    const id = isObj(e) ? text(e.id) : null;
    if (!isObj(e) || !id?.trim() || (e.kind !== 'manual' && e.kind !== 'smart')) {
      out.push({ id: '', name: '', kind: 'manual', color: 'fuji', items: [], query: null, extra: {}, skipped: e as JsonValue });
      continue;
    }
    const extra: Record<string, JsonValue> = {};
    for (const [k, x] of Object.entries(e)) if (!KNOWN.includes(k)) extra[k] = x as JsonValue;
    const manual = e.kind === 'manual';
    const ink = typeof e.color === 'string' && INKS.includes(e.color.trim().toLowerCase() as Ink) ? (e.color.trim().toLowerCase() as Ink) : null;
    const color = ink ?? 'fuji';
    const query = manual ? null : normalizeQuery(e.query);
    const q = isObj(e.query) ? e.query : {};
    const rawScope = Array.isArray(q.scope) ? q.scope : q.scope === undefined ? [] : [q.scope];
    out.push({
      id,
      name: text(e.name) ?? '',
      kind: e.kind,
      color,
      items: manual && Array.isArray(e.items) ? e.items.map(text).filter((x): x is string => x !== null) : [],
      query,
      extra,
      queryExtra: manual ? {} : Object.fromEntries(Object.entries(q).filter(([k]) => !QUERY_KEYS.includes(k))) as Record<string, JsonValue>,
      scopeExtra: manual ? [] : (rawScope.filter((x) => !SCOPES.includes(x as TextScope)) as JsonValue[]),
      colorRaw: ink === null && e.color !== undefined ? (e.color as JsonValue) : undefined,
      readColor: color,
      readScope: query ? [...query.scope] : [],
    });
  }
  return out;
}

function minimalQuery(q: SmartQuery, c?: StoredCollection): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  if (q.text !== null && q.text.trim()) out.text = q.text;
  if (q.regex) out.regex = true;
  if (q.case) out.case = true;
  const sameScope = !!c?.readScope && JSON.stringify(c.readScope) === JSON.stringify(q.scope);
  const scope = [...q.scope, ...(sameScope ? (c?.scopeExtra ?? []) : [])];
  if (scope.length) out.scope = scope;
  if (Object.keys(q.filters).length) out.filters = q.filters;
  Object.assign(out, c?.queryExtra ?? {});
  return out;
}

export function renderCollections(list: StoredCollection[]): string {
  if (!list.length) return '[]\n';
  return list
    .map((c) => {
      if (c.skipped !== undefined) return `- ${flow(c.skipped)}\n`;
      const parts = [`id: ${scalar(c.id)}`, `name: ${scalar(c.name)}`, `kind: ${c.kind}`];
      if (c.colorRaw !== undefined && c.color === c.readColor) parts.push(`color: ${flow(c.colorRaw)}`);
      else if (c.color !== 'fuji') parts.push(`color: ${c.color}`);
      const query = minimalQuery(c.query ?? defaultQuery(), c);
      if (c.kind === 'manual' && c.items.length) parts.push(`items: ${flow(c.items)}`);
      if (c.kind === 'smart' && Object.keys(query).length) parts.push(`query: ${flow(query)}`);
      for (const [k, v] of Object.entries(c.extra)) parts.push(`${scalar(k)}: ${flow(v)}`);
      return `- { ${parts.join(', ')} }\n`;
    })
    .join('');
}

export interface Matchable {
  id?: string;
  title: string;
  synopsis: string | null;
  body: string;
  status: string | null;
  label: string | null;
  keywords: string[];
  meta: Record<string, JsonValue>;
}

const norm = (s: string) => s.trim().toLowerCase();
const metaText = (v: JsonValue): string | null => text(v);

const W = '\\p{Alphabetic}\\p{M}\\p{Nd}\\p{Pc}\\p{Join_Control}';
const UNICODE_CLASSES: Record<string, string> = {
  w: `[${W}]`,
  W: `[^${W}]`,
  d: '\\p{Nd}',
  D: '\\P{Nd}',
  s: '\\p{White_Space}',
  S: '\\P{White_Space}',
  b: `(?:(?<=[${W}])(?![${W}])|(?<![${W}])(?=[${W}]))`,
  B: `(?:(?<=[${W}])(?=[${W}])|(?<![${W}])(?![${W}]))`,
};
const UNICODE_IN_CLASS: Record<string, string> = { w: W, d: '\\p{Nd}', s: '\\p{White_Space}' };

export function rustRegex(pattern: string, caseSensitive: boolean): RegExp {
  const bad = (message: string): IpcError => ({ kind: 'invalid', message });
  let flags = caseSensitive ? 'u' : 'iu';
  let src = pattern;
  const lead = /^\(\?([imsU]+)\)/.exec(src);
  if (lead) {
    if (lead[1].includes('U')) throw bad('regex parse error: the mock does not support (?U)');
    for (const f of lead[1]) if (!flags.includes(f)) flags += f;
    src = src.slice(lead[0].length);
  }
  let out = '';
  let inClass = false;
  for (let i = 0; i < src.length; i++) {
    const c = src[i];
    if (c === '\\') {
      const n = src[i + 1] ?? '';
      if (!inClass && (/[1-9]/.test(n) || n === 'k')) throw bad('regex parse error: backreferences are not supported');
      out += (inClass ? UNICODE_IN_CLASS[n] : UNICODE_CLASSES[n]) ?? c + n;
      i++;
      continue;
    }
    if (inClass) {
      if (c === ']') inClass = false;
      out += c;
      continue;
    }
    if (c === '[') inClass = true;
    if (c === '(' && src[i + 1] === '?') {
      const rest = src.slice(i + 2);
      if (/^(=|!|<=|<!)/.test(rest)) throw bad('regex parse error: look-around, including look-ahead and look-behind, is not supported');
      if (rest.startsWith('P<')) {
        out += '(?<';
        i += 3;
        continue;
      }
    }
    out += c;
  }
  try {
    return new RegExp(out, flags);
  } catch (e) {
    throw bad((e as Error).message);
  }
}

export function compileQuery(
  q: SmartQuery,
  mentionsOf: (id: string) => Set<string> = () => new Set(),
  entryNames: (id: string) => string[] | undefined = () => undefined,
): (d: Matchable) => boolean {
  const filters = Object.entries(q.filters ?? {}).filter(([, vals]) => vals?.length);
  let textTest: ((s: string) => boolean) | null = null;
  const needle = q.text;
  if (needle !== null && needle !== undefined && needle.trim()) {
    if (q.regex) {
      const re = rustRegex(needle, q.case);
      textTest = (s) => re.test(s);
    } else if (q.case) textTest = (s) => s.includes(needle);
    else {
      const low = needle.toLowerCase();
      textTest = (s) => s.toLowerCase().includes(low);
    }
  }
  const scope = q.scope?.length ? q.scope : SCOPES;

  const filterOk = (d: Matchable, key: string, vals: string[]): boolean => {
    const want = new Set(vals.map(norm));
    const one = (v: string | null) => v !== null && want.has(norm(v));
    if (key === 'status') return one(d.status);
    if (key === 'label') return one(d.label);
    if (key === 'keywords') return d.keywords.some(one);
    if (key.startsWith('meta.')) {
      const k = key.slice(5);
      if (!(k in d.meta)) return false;
      const v = d.meta[k];
      const oneOrNamed = (x: string | null) => one(x) || (x !== null && (entryNames(x.trim()) ?? []).some(one));
      return Array.isArray(v) ? v.some((x) => oneOrNamed(metaText(x))) : oneOrNamed(metaText(v));
    }
    if (key === 'mentions') {
      const has = mentionsOf(d.id ?? '');
      return [...has].some((e) => want.has(norm(e)));
    }
    return true;
  };

  return (d) => {
    if (!filters.every(([k, vals]) => filterOk(d, k, vals))) return false;
    if (!textTest) return true;
    const parts: Record<TextScope, string> = { title: d.title, synopsis: d.synopsis ?? '', body: d.body };
    return scope.some((s) => textTest!(parts[s]));
  };
}
