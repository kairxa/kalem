import { scanDialect, type CriticSpan } from '../lib/editor/dialect/scan';
import type { SceneMemory } from '../lib/ipc/types/SceneMemory';
import { countBody } from './mock-counts';

export type AiTaskKind = 'synopsis' | 'continuity' | 'feedback' | 'edit' | 'ask' | 'codex';
export const TASK_KINDS: AiTaskKind[] = ['synopsis', 'continuity', 'feedback', 'edit', 'ask', 'codex'];
export interface AiRange {
  start: number;
  end: number;
}
export type AiTask =
  | { kind: 'synopsis'; ids: string[] }
  | { kind: 'continuity'; ids: string[]; range: AiRange | null }
  | { kind: 'feedback'; id: string; range: AiRange | null; focus: string | null }
  | { kind: 'edit'; id: string; range: AiRange | null; instruction: string | null }
  | { kind: 'ask'; question: string }
  | { kind: 'codex' };
export type AiPlaceItem = { kind: 'note'; anchor: string | null; text: string; at: number | null } | { kind: 'edit'; old: string; new: string; why: string };
type PlaceOutcome = 'placed' | 'stale' | 'ambiguous' | 'inside_markup' | 'overlap' | 'unsafe_text';
export interface AiCite {
  doc: string;
  start: number;
  end: number;
  quote: string;
  found: boolean;
}
export interface AiCodexCandidate {
  name: string;
  scenes: number;
  snippet: string;
}
export interface AiCodexIdea {
  name: string;
  kind: string;
  of: string | null;
}

export const OUTPUT: Record<AiTaskKind, { expected: number; cap: number }> = {
  synopsis: { expected: 150, cap: 1000 },
  continuity: { expected: 700, cap: 4000 },
  feedback: { expected: 700, cap: 4000 },
  edit: { expected: 1000, cap: 4000 },
  ask: { expected: 600, cap: 3000 },
  codex: { expected: 300, cap: 2000 },
};
export const ITEM_CAP: Record<'continuity' | 'feedback' | 'edit' | 'codex', number> = { continuity: 12, feedback: 8, edit: 12, codex: 30 };
export const EDIT_MAX_WORDS = 2000;
export const OLLAMA_CTX_CAP = 32_768;
const SYNOPSIS_MAX = 600;
const SYNOPSIS_MIN_CUT = 400;
export const AI_TAG = '@ai:';

const WS_CLASS = '\\t\\n\\v\\f\\r \\u0085\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000';
const WS_ONE = new RegExp(`^[${WS_CLASS}]$`, 'u');
const WS_RUN = new RegExp(`[${WS_CLASS}]+`, 'gu');
const isWs = (ch: string) => WS_ONE.test(ch);
export const trim = (s: string) => s.replace(new RegExp(`^[${WS_CLASS}]+|[${WS_CLASS}]+$`, 'gu'), '');

export function commentRanges(body: string): [number, number][] {
  const spans = scanDialect(body).critic;
  const out: [number, number][] = [];
  const findHtml = (from: number): [number, number] | null => {
    const c = body.indexOf('<!--', from);
    if (c < 0) return null;
    const e = body.indexOf('-->', c + 4);
    return e < 0 ? null : [c, e + 3];
  };
  let pos = 0;
  let next = 0;
  let html = findHtml(0);
  for (;;) {
    while (next < spans.length && spans[next].from < pos) next++;
    if (html && html[0] < pos) html = findHtml(pos);
    const spanAt = next < spans.length ? spans[next].from : null;
    if (spanAt !== null && html && html[0] < spanAt && html[1] > spanAt) pos = html[0] + 1;
    else if (html && (spanAt === null || html[0] < spanAt)) {
      out.push([html[0], html[1]]);
      pos = html[1];
    } else if (spanAt !== null) {
      const sp = spans[next];
      if (sp.kind === 'comment') out.push([sp.from, sp.to]);
      pos = sp.to;
      next++;
    } else break;
  }
  return out;
}

export const stripComments = (body: string) => stripCommentsIn(body, 0, body.length);

function stripCommentsIn(body: string, from: number, to: number): string {
  let out = '';
  let pos = from;
  for (const [a, b] of commentRanges(body)) {
    if (b <= pos) continue;
    if (a >= to) break;
    if (a > pos) out += body.slice(pos, a);
    pos = Math.min(b, to);
  }
  if (pos < to) out += body.slice(pos, to);
  return out;
}

export interface TaskScene {
  id: string;
  title: string;
  body: string;
  synopsis: string | null;
}
export interface TaskEntry {
  id: string;
  kind: string;
  title: string;
  aliases: { text: string; disabled: boolean }[];
  fields: [string, string][];
  summary: string | null;
  body: string;
  link?: boolean;
}

export function textOf(body: string, range: AiRange | null): string {
  if (!range) return stripComments(body);
  const a = Math.max(0, Math.min(body.length, range.start));
  return stripCommentsIn(body, a, Math.max(a, Math.min(body.length, range.end)));
}

export const sceneInput = (s: { id: string; title: string }, text: string) => `Scene id: ${s.id}\nTitle: ${s.title}\n\n${text}`;
export const titledInput = (title: string, text: string, extra?: [string, string | null]) =>
  `Title: ${title}\n\n${text}${extra && extra[1] !== null && trim(extra[1]) ? `\n\n${extra[0]}: ${trim(extra[1])}` : ''}`;

export function entriesBlock(entries: TaskEntry[]): string {
  return [...entries]
    .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
    .map((e) => {
      const aliases = [...e.aliases.filter((a) => !a.disabled), ...e.aliases.filter((a) => a.disabled)].map((a) => a.text);
      const fields = e.fields.map(([k, v]) => `Field ${k}: ${v}\n`).join('');
      return `### ${e.id}\t${e.kind}\t${e.title}\nAliases: ${aliases.join('; ')}\n${fields}Summary: ${trim(e.summary ?? '')}\n${stripComments(e.body).replace(TRIM_END_WS, '')}\n\n`;
    })
    .join('');
}
const TRIM_END_WS = new RegExp(`[${WS_CLASS}]+$`, 'u');
export const trimEnd = (s: string) => s.replace(TRIM_END_WS, '');

const names = (refs: SceneMemory['who'], entries: TaskEntry[]) => refs.map((r) => ('id' in r && r.id ? (entries.find((e) => e.id === r.id)?.title ?? r.id) : (r as { name: string }).name)).join(', ');

export function earlierLine(title: string, m: SceneMemory, entries: TaskEntry[]): string | null {
  const parts: string[] = [];
  if (m.who.length) parts.push(`who ${names(m.who, entries)}`);
  if (m.where.length) parts.push(`where ${names(m.where, entries)}`);
  if (m.when && trim(m.when)) parts.push(`when ${trim(m.when)}`);
  if (m.changes.length) parts.push(`changes ${m.changes.join(' ')}`);
  return parts.length ? `- ${title}: ${parts.join('; ')}` : null;
}

export function continuityInput(s: TaskScene, text: string, earlier: string[]): string {
  return sceneInput(s, text) + (earlier.length ? `\n\nEarlier scenes:\n${earlier.map((l) => `${l}\n`).join('')}` : '');
}

export const codexInput = (cands: AiCodexCandidate[]) => cands.map((c) => `${c.name}\t${c.scenes}\t${c.snippet}\n`).join('');

export const wordsOf = (text: string) => countBody(text).words;

const splitWs = (s: string) => s.split(WS_RUN).filter(Boolean);

function stripFence(text: string): string {
  const t = trim(text);
  if (t.startsWith('```') && t.length >= 6 && t.endsWith('```')) {
    const inner = t.slice(3, -3);
    const nl = inner.indexOf('\n');
    return nl < 0 ? inner : inner.slice(nl + 1);
  }
  return t;
}

export function synopsisText(reply: string): string | null {
  const one = splitWs(stripFence(reply)).join(' ');
  if (!one) return null;
  const chars = [...one];
  if (chars.length <= SYNOPSIS_MAX) return one;
  const head = chars.slice(0, SYNOPSIS_MAX).join('');
  let cut = head;
  if (chars[SYNOPSIS_MAX] !== ' ') {
    const i = head.lastIndexOf(' ');
    if (i >= 0 && [...head.slice(0, i)].length >= SYNOPSIS_MIN_CUT) cut = head.slice(0, i);
  }
  return cut.replace(TRIM_END, '');
}
const TRIM_END = new RegExp(`[${WS_CLASS}]+$`, 'u');

export const plainText = (text: string): string | null => trim(text) || null;

function salvage(s: string): unknown[] {
  const out: unknown[] = [];
  let i = 0;
  while (i < s.length) {
    if (s[i] !== '{') {
      i++;
      continue;
    }
    let depth = 0;
    let inStr = false;
    let esc = false;
    let end = -1;
    for (let j = i; j < s.length; j++) {
      const c = s[j];
      if (inStr) {
        if (esc) esc = false;
        else if (c === '\\') esc = true;
        else if (c === '"') inStr = false;
        continue;
      }
      if (c === '"') inStr = true;
      else if (c === '{') depth++;
      else if (c === '}') {
        depth--;
        if (depth === 0) {
          end = j;
          break;
        }
      }
    }
    if (end < 0) break;
    try {
      out.push(JSON.parse(s.slice(i, end + 1)));
    } catch {
    }
    i = end + 1;
  }
  return out;
}

function replyObjects(text: string): unknown[] | null {
  const s = text.indexOf('[');
  const e = text.lastIndexOf(']');
  if (s >= 0 && e > s) {
    try {
      const v = JSON.parse(text.slice(s, e + 1)) as unknown;
      if (Array.isArray(v)) return v;
    } catch {
    }
  }
  const from = s >= 0 ? s + 1 : text.indexOf('{');
  if (from < 0) return null;
  const found = salvage(text.slice(from));
  return found.length ? found : null;
}

export interface Parsed {
  items: Record<string, unknown>[];
  unreadable: number;
}

export function parseItems(text: string, cap: number, ok: (o: Record<string, unknown>) => boolean): Parsed | null {
  const all = replyObjects(text);
  if (!all) return null;
  const out: Parsed = { items: [], unreadable: 0 };
  for (const v of all) {
    const o = v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : null;
    if (o && ok(o)) {
      if (out.items.length < cap) out.items.push(o);
    } else out.unreadable++;
  }
  if (!out.items.length && all.length) return null;
  return out;
}

export const field = (o: Record<string, unknown>, key: string): string | null => (typeof o[key] === 'string' ? trim(o[key] as string) : null);
const nonBlank = (o: Record<string, unknown>, key: string) => !!field(o, key);
const isStr = (o: Record<string, unknown>, key: string) => typeof o[key] === 'string';
const absentOr = (v: unknown, ok: (v: unknown) => boolean) => v === undefined || v === null || ok(v);

export const continuityOk = (o: Record<string, unknown>) =>
  nonBlank(o, 'quote') && nonBlank(o, 'problem') && absentOr(o.entries, (v) => Array.isArray(v) && v.every((x) => typeof x === 'string'));
export const feedbackOk = (o: Record<string, unknown>) => absentOr(o.quote, (v) => typeof v === 'string') && nonBlank(o, 'note');
export const editOk = (o: Record<string, unknown>) => nonBlank(o, 'old') && isStr(o, 'new') && isStr(o, 'why');
const kindOf = (s: string): string | null => {
  const k = trim(s).toLowerCase();
  return ['character', 'place', 'item', 'lore'].includes(k) ? k : null;
};
export const codexOk = (o: Record<string, unknown>) => nonBlank(o, 'name') && !!kindOf(field(o, 'kind') ?? '') && absentOr(o.of, (v) => typeof v === 'string');

const nameKey = (s: string) => trim(s).normalize('NFC').toLowerCase();

const CRITIC_TOKENS = ['{++', '{--', '{~~', '{==', '{>>', '++}', '--}', '~~}', '==}', '<<}', '~>'];
const holdsToken = (s: string) => CRITIC_TOKENS.some((t) => s.includes(t));

function hasBlankLine(s: string): boolean {
  for (let i = 0; i < s.length; i++) {
    if (s[i] === '\n' || (s[i] === '\r' && s[i + 1] !== '\n')) {
      let j = i + 1;
      while (j < s.length && (s[j] === ' ' || s[j] === '\t')) j++;
      if (j < s.length && (s[j] === '\n' || s[j] === '\r')) return true;
    }
  }
  return false;
}

export function filterEdits(items: { old: string; new: string; why: string }[], body: string): { kept: { old: string; new: string; why: string }[]; dropped: number } {
  const kept: { old: string; new: string; why: string }[] = [];
  const used: [number, number][] = [];
  const n = fold(body);
  let dropped = 0;
  for (const e of items) {
    const words = (x: string) => splitWs(x).length;
    if (!trim(e.old) || words(e.new) > 2 * words(e.old) + 20 || holdsToken(e.old) || holdsToken(e.new) || /[\r\n]/.test(e.new)) {
      dropped++;
      continue;
    }
    const at = findAll(body, e.old, n)[0];
    if (at && used.some((u) => overlaps(at, u))) {
      dropped++;
      continue;
    }
    if (at) used.push(at);
    kept.push(e);
  }
  return { kept, dropped };
}

interface Folded {
  text: string;
  units: [number, number, number][];
}

const joins = (c: string) => /\p{M}/u.test(c) || (c >= 'ᅠ' && c <= 'ᇿ');

function fold(s: string): Folded {
  const chars = [...s];
  let text = '';
  const units: [number, number, number][] = [];
  let off = 0;
  let i = 0;
  while (i < chars.length) {
    const start = off;
    const ws = isWs(chars[i]);
    let j = i + 1;
    off += chars[i].length;
    if (ws) {
      while (j < chars.length && isWs(chars[j])) off += chars[j++].length;
    } else {
      while (j < chars.length && joins(chars[j])) off += chars[j++].length;
    }
    units.push([text.length, start, off]);
    text += ws ? ' ' : s.slice(start, off).normalize('NFC');
    i = j;
  }
  return { text, units };
}

const unitAt = (f: Folded, at: number): number => {
  let lo = 0;
  let hi = f.units.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (f.units[mid][0] === at) return mid;
    if (f.units[mid][0] < at) lo = mid + 1;
    else hi = mid - 1;
  }
  return -1;
};

const foldQuote = (q: string) => fold(trim(q)).text;

export function findAll(body: string, quote: string, f: Folded = fold(body)): [number, number][] {
  const q = foldQuote(quote);
  const out: [number, number][] = [];
  if (!q) return out;
  for (let at = f.text.indexOf(q); at >= 0; at = f.text.indexOf(q, at + (f.text.codePointAt(at)! > 0xffff ? 2 : 1))) {
    const a = unitAt(f, at);
    if (a < 0) continue;
    const end = at + q.length;
    const b = end === f.text.length ? f.units.length : unitAt(f, end);
    if (b > a) out.push([f.units[a][1], f.units[b - 1][2]]);
  }
  return out;
}

const overlaps = (a: [number, number], b: [number, number]) => a[0] < b[1] && b[0] < a[1];

export const noteText = (text: string) => splitWs(text).join(' ').split('<<}').join('<< }');
const commentOf = (text: string, tag = AI_TAG) => {
  const t = noteText(text);
  return t ? `{>>${tag} ${t}<<}` : `{>>${tag}<<}`;
};

type SpanKind = CriticSpan['kind'];
interface Piece {
  from: number;
  to: number;
  rank: number;
  text: string;
  spans: [SpanKind, number, number][];
}
const OPEN = -1;
interface Placed {
  range: [number, number];
  pieces: Piece[];
}

function render(body: string, placed: Placed[]): { out: string; spans: [SpanKind, number, number][] } {
  const pieces = placed.flatMap((p, owner) => p.pieces.map((x) => ({ owner, x })));
  pieces.sort((a, b) => a.x.from - b.x.from || a.x.rank - b.x.rank);
  let out = '';
  const spans: [SpanKind, number, number][] = [];
  const opened: (number | null)[] = placed.map(() => null);
  let pos = 0;
  for (const { owner, x } of pieces) {
    out += body.slice(pos, x.from);
    const base = out.length;
    if (x.text === '{==') opened[owner] = base;
    out += x.text;
    for (const [k, at, len] of x.spans) {
      if (len === OPEN) {
        const from = opened[owner] ?? base;
        spans.push([k, from, base + at - from]);
      } else spans.push([k, base + at, len]);
    }
    pos = x.to;
  }
  return { out: out + body.slice(pos), spans };
}

function spansOk(body: string, old: CriticSpan[], placed: Placed[]): boolean {
  const { out, spans: fresh } = render(body, placed);
  const shifts = placed.flatMap((p) => p.pieces).map((p) => [p.to, p.text.length - (p.to - p.from)] as const);
  const want: [SpanKind, number, number][] = old.map((s) => [s.kind, s.from + shifts.filter(([at]) => at <= s.from).reduce((n, [, d]) => n + d, 0), s.to - s.from]);
  want.push(...fresh);
  want.sort((a, b) => a[1] - b[1]);
  const got = scanDialect(out).critic.map((s) => [s.kind, s.from, s.to - s.from] as [SpanKind, number, number]);
  return got.length === want.length && got.every((g, i) => g[0] === want[i][0] && g[1] === want[i][1] && g[2] === want[i][2]);
}

function ranged(body: string, item: AiPlaceItem, r: [number, number], tag: string): Placed {
  if (item.kind === 'note') {
    const c = commentOf(item.text, tag);
    return {
      range: r,
      pieces: [
        { from: r[0], to: r[0], rank: 2, text: '{==', spans: [] },
        { from: r[1], to: r[1], rank: 0, text: `==}${c}`, spans: [['highlight', 3, OPEN], ['comment', 3, c.length]] },
      ],
    };
  }
  const sub = `{~~${body.slice(r[0], r[1])}~>${item.new}~~}`;
  const c = commentOf(item.why, tag);
  return { range: r, pieces: [{ from: r[0], to: r[1], rank: 2, text: sub + c, spans: [['substitute', 0, sub.length], ['comment', sub.length, c.length]] }] };
}

function proseAt(body: string, pos: number): boolean {
  const PROBE = '{++Q++}';
  const t = body.slice(0, pos) + PROBE + body.slice(pos);
  return scanDialect(t).critic.some((s) => s.from === pos && s.to === pos + PROBE.length && s.kind === 'insert');
}

const point = (at: number, text: string, tag: string): Placed => {
  const c = commentOf(text, tag);
  return { range: [at, at], pieces: [{ from: at, to: at, rank: 1, text: c, spans: [['comment', 0, c.length]] }] };
};

function pointAt(spans: CriticSpan[], p: number): number | null {
  for (let n = 0; n <= spans.length * 2 + 1; n++) {
    const inside = spans.find((s) => s.from < p && p < s.to);
    if (inside) {
      p = inside.to;
      continue;
    }
    if (spans.some((s) => s.to === p && s.kind !== 'comment')) {
      const c = spans.find((x) => x.from === p && x.kind === 'comment');
      if (!c) return null;
      p = c.to;
      continue;
    }
    return p;
  }
  return null;
}

export interface PlaceResult {
  body: string;
  items: { index: number; outcome: PlaceOutcome }[];
}

export function placeItems(body: string, items: AiPlaceItem[], tag = AI_TAG, range: AiRange | null = null): PlaceResult {
  const old = scanDialect(body).critic;
  const f = fold(body);
  const placed: Placed[] = [];
  const w: [number, number] | null = range ? [Math.min(range.start, body.length), Math.min(range.end, body.length)] : null;
  const inside = (r: [number, number]) => !w || (w[0] <= r[0] && r[1] <= w[1]);
  let cursor = w ? w[0] : 0;
  const outcome = (item: AiPlaceItem): PlaceOutcome => {
    const anchor = item.kind === 'note' ? (item.anchor !== null && trim(item.anchor) ? item.anchor : null) : item.old;
    if (anchor === null) {
      const note = item as Extract<AiPlaceItem, { kind: 'note' }>;
      let at = Math.max(0, Math.min(body.length, note.at ?? body.length));
      if (!inside([at, at])) return 'stale';
      while (at > 0 && (body[at - 1] === '\n' || body[at - 1] === '\r')) at--;
      const p = pointAt(old, at);
      if (p === null) return 'inside_markup';
      if (placed.some((x) => x.range[0] < p && p < x.range[1])) return 'overlap';
      if (!proseAt(body, p)) return 'inside_markup';
      placed.push(point(p, note.text, tag));
      if (spansOk(body, old, placed)) return 'placed';
      placed.pop();
      return 'inside_markup';
    }
    if (holdsToken(anchor) || hasBlankLine(anchor)) return 'unsafe_text';
    if (item.kind === 'edit' && (holdsToken(item.new) || /[\r\n]/.test(item.new))) return 'unsafe_text';
    const all = findAll(body, anchor, f).filter(inside);
    if (!all.length) return 'stale';
    let first: PlaceOutcome | null = null;
    for (const r of [...all.filter((x) => x[0] >= cursor), ...all.filter((x) => x[0] < cursor)]) {
      const slice = body.slice(r[0], r[1]);
      let why: PlaceOutcome;
      if (placed.some((x) => overlaps(x.range, r))) why = 'overlap';
      else if (hasBlankLine(slice) || old.some((s) => overlaps([s.from, s.to], r))) why = 'ambiguous';
      else if (holdsToken(slice)) why = 'unsafe_text';
      else if (!proseAt(body, r[0]) || !proseAt(body, r[1])) why = 'inside_markup';
      else {
        placed.push(ranged(body, item, r, tag));
        if (spansOk(body, old, placed)) {
          cursor = r[1];
          return 'placed';
        }
        placed.pop();
        why = 'inside_markup';
      }
      first ??= why;
    }
    return first ?? 'stale';
  };
  const results = items.map((item, index) => ({ index, outcome: outcome(item) }));
  return { body: placed.length ? render(body, placed).out : body, items: results };
}

export function unplace(body: string, tag = AI_TAG): string {
  const spans = scanDialect(body).critic;
  const edits: [number, number, string][] = [];
  spans.forEach((s, i) => {
    if (s.kind !== 'comment' || !body.slice(s.innerFrom, s.innerTo).startsWith(tag)) return;
    const prev = spans[i - 1];
    if (prev && prev.to === s.from) {
      if (prev.kind === 'highlight') edits.push([prev.from, prev.innerFrom, ''], [prev.innerTo, prev.to, '']);
      else if (prev.kind === 'substitute') edits.push([prev.from, prev.to, body.slice(prev.innerFrom, prev.arrow)]);
    }
    edits.push([s.from, s.to, '']);
  });
  return applyCuts(body, edits);
}

function applyCuts(body: string, edits: [number, number, string][]): string {
  edits.sort((a, b) => a[0] - b[0]);
  let out = '';
  let pos = 0;
  for (const [a, b, t] of edits) {
    out += body.slice(pos, a) + t;
    pos = b;
  }
  return out + body.slice(pos);
}

export function unmarkBody(body: string, tag = AI_TAG): { body: string; removed: number } {
  const spans = scanDialect(body).critic;
  const cuts: [number, number, string][] = [];
  let removed = 0;
  spans.forEach((s, i) => {
    if (s.kind !== 'comment' || !body.slice(s.innerFrom, s.innerTo).startsWith(tag)) return;
    removed++;
    const h = spans[i - 1];
    if (h && h.kind === 'highlight' && h.to === s.from) cuts.push([h.from, h.innerFrom, ''], [h.innerTo, h.to, '']);
    cuts.push([s.from, s.to, '']);
  });
  return { body: cuts.length ? applyCuts(body, cuts) : body, removed };
}

export function taggedSuggestions(body: string, tag = AI_TAG): number {
  const s = scanDialect(body).critic;
  return s.filter((x, i) => ['insert', 'delete', 'substitute'].includes(x.kind) && s[i + 1]?.kind === 'comment' && s[i + 1].from === x.to && body.slice(s[i + 1].innerFrom, s[i + 1].innerTo).startsWith(tag)).length;
}

const MARKER = /\[S(\d{1,6})(?:\s*[:,]?\s*["“”«»„]([^"“”«»„\]\n]*)["“”«»„])?\]/g;

export function resolveCites(answer: string, keys: string[], bodyOf: (doc: string) => string | null): { text: string; cites: AiCite[] } {
  const cites: AiCite[] = [];
  let out = '';
  let pos = 0;
  for (const m of answer.matchAll(MARKER)) {
    out += answer.slice(pos, m.index);
    pos = m.index! + m[0].length;
    const n = Number(m[1]);
    const doc = n >= 1 ? keys[n - 1] : undefined;
    if (!doc) {
      const rest = answer.slice(pos);
      if (out.endsWith(' ') && (rest.startsWith(' ') || /^[.,;:]/.test(rest))) out = out.slice(0, -1);
      continue;
    }
    const quote = trim(m[2] ?? '');
    const body = quote ? bodyOf(doc) : null;
    const comments = body !== null ? commentRanges(body) : [];
    const at = body !== null ? findAll(body, quote).find((r) => !comments.some((c) => c[0] < r[1] && r[0] < c[1])) : undefined;
    const cite: AiCite = at ? { doc, start: at[0], end: at[1], quote, found: true } : { doc, start: 0, end: 0, quote, found: false };
    let k = cites.findIndex((c) => c.doc === cite.doc && c.quote === cite.quote);
    if (k < 0) k = cites.push(cite) - 1;
    out += `[${k + 1}]`;
  }
  return { text: trim(out + answer.slice(pos)), cites };
}

const CANDIDATES_TOP = 30;
const SNIPPET = 160;
const BEFORE = 60;

function snippetOf(body: string, name: string): string {
  const flat = [...splitWs(body).join(' ')];
  const lower = flat.map((c) => c.toLowerCase());
  const want = [...name].map((c) => c.toLowerCase());
  let found = -1;
  if (want.length) {
    for (let i = 0; i + want.length <= lower.length; i++) {
      if (want.every((w, k) => lower[i + k] === w)) {
        found = i;
        break;
      }
    }
  }
  const at = Math.max(found, 0);
  const nameEnd = found < 0 ? 0 : found + want.length;
  let start = Math.max(0, at - BEFORE);
  let end = Math.min(start + SNIPPET, flat.length);
  const cutStart = start > 0;
  const cutEnd = end < flat.length;
  if (cutStart) {
    const p = flat.slice(start, at).indexOf(' ');
    if (p >= 0) start += p + 1;
  }
  if (cutEnd) {
    const from = Math.max(nameEnd, start);
    const p = flat.slice(from, end).lastIndexOf(' ');
    if (p >= 0) end = from + p;
  }
  return (cutStart ? '…' : '') + trim(flat.slice(start, end).join('')) + (cutEnd ? '…' : '');
}

export function codexCandidates(scenes: { id: string; body: string; memory: SceneMemory | null }[], entries: TaskEntry[], dismissed: string[]): AiCodexCandidate[] {
  const known = new Set(entries.flatMap((e) => [e.title, ...e.aliases.map((a) => a.text)]).map(nameKey));
  const gone = new Set(dismissed.map(nameKey));
  const seen = new Map<string, { scenes: number[]; spellings: [string, number][] }>();
  const order: string[] = [];
  scenes.forEach((s, i) => {
    if (!s.memory) return;
    for (const r of [...s.memory.who, ...s.memory.where]) {
      const raw = (r as { name?: string | null }).name;
      const name = raw ? trim(raw) : '';
      if (!name) continue;
      const k = nameKey(name);
      if (known.has(k) || gone.has(k)) continue;
      let g = seen.get(k);
      if (!g) {
        order.push(k);
        seen.set(k, (g = { scenes: [], spellings: [] }));
      }
      if (g.scenes[g.scenes.length - 1] !== i) g.scenes.push(i);
      const spelled = name.normalize('NFC');
      const sp = g.spellings.find(([n]) => n === spelled);
      if (sp) sp[1]++;
      else g.spellings.push([spelled, 1]);
    }
  });
  const out: [string, AiCodexCandidate][] = [];
  for (const k of order) {
    const g = seen.get(k)!;
    if (g.scenes.length < 2) continue;
    let best = g.spellings[0];
    for (const sp of g.spellings.slice(1)) if (sp[1] > best[1]) best = sp;
    out.push([k, { name: best[0], scenes: g.scenes.length, snippet: snippetOf(stripComments(scenes[g.scenes[0]].body), best[0]) }]);
  }
  out.sort((a, b) => b[1].scenes - a[1].scenes || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
  return out.slice(0, CANDIDATES_TOP).map(([, c]) => c);
}

function resolveName(item: string, entries: TaskEntry[]): string | null {
  const t = trim(item);
  if (entries.some((e) => e.id === t)) return t;
  const k = nameKey(t);
  const byId = [...entries].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  for (const e of byId) if ([e.title, ...e.aliases.filter((a) => !a.disabled).map((a) => a.text)].some((n) => nameKey(n) === k)) return e.id;
  return null;
}

export function resolveEntries(list: string[], entries: TaskEntry[]): string[] {
  const out: string[] = [];
  for (const n of list) {
    const id = resolveName(n, entries);
    const e = id ? entries.find((x) => x.id === id) : undefined;
    if (e && !out.includes(e.title)) out.push(e.title);
  }
  return out;
}

export function codexIdeas(items: Record<string, unknown>[], cands: AiCodexCandidate[], entries: TaskEntry[]): { ideas: AiCodexIdea[]; unreadable: number } {
  const ideas: AiCodexIdea[] = [];
  let unreadable = 0;
  for (const o of items) {
    const c = cands.find((x) => nameKey(x.name) === nameKey(field(o, 'name') ?? ''));
    if (!c) {
      unreadable++;
      continue;
    }
    const kind = kindOf(field(o, 'kind') ?? '');
    const ofText = field(o, 'of');
    let of: string | null = null;
    if (ofText) {
      of = resolveName(ofText, entries);
      if (!of) {
        unreadable++;
        continue;
      }
    }
    if (!kind || ideas.some((i) => i.name === c.name)) continue;
    if (ideas.length < CANDIDATES_TOP) ideas.push({ name: c.name, kind, of });
  }
  return { ideas, unreadable };
}

export const continuityText = (problem: string, titles: string[]) => (titles.length ? `${problem} (${titles.join('; ')})` : problem);
