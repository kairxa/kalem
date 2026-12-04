import type { RevisionMark } from '../lib/ipc/types/RevisionMark';
import { scanDialect } from '../lib/editor/dialect/scan';
import { diffTexts, myers } from './mock-diff';

export interface MockRound {
  n: number;
  started: string;
  baselines: Record<string, string>;
}

export const ROUNDS_COMPARED = 4;
const REGION_CAP = 24_000;

interface Stripped {
  text: string;
  pieces: [number, number, number][];
}

const strippedCache = new Map<string, Stripped>();

function stripComments(text: string): Stripped {
  if (!rules.stripComments) return { text, pieces: [[0, 0, text.length]] };
  const hit = strippedCache.get(text);
  if (hit) return hit;
  let out: Stripped;
  if (!text.includes('{>>') && !text.includes('{==')) out = { text, pieces: [[0, 0, text.length]] };
  else {
    const comments: { from: number; to: number }[] = [];
    for (const s of scanDialect(text).critic) {
      if (s.kind === 'comment') comments.push(s);
      else if (s.kind === 'highlight') comments.push({ from: s.from, to: s.from + 3 }, { from: s.to - 3, to: s.to });
    }
    let kept = '';
    const pieces: [number, number, number][] = [];
    let at = 0;
    for (const c of comments) {
      if (c.from > at) pieces.push([kept.length, at, c.from - at]), (kept += text.slice(at, c.from));
      at = c.to;
    }
    if (at < text.length) pieces.push([kept.length, at, text.length - at]), (kept += text.slice(at));
    out = { text: kept, pieces };
  }
  if (strippedCache.size > 64) strippedCache.clear();
  strippedCache.set(text, out);
  return out;
}

interface Para {
  text: string;
  from: number;
  to: number;
}

function paragraphs(text: string): Para[] {
  const out: Para[] = [];
  let start = -1;
  let end = 0;
  let pos = 0;
  while (pos <= text.length) {
    const nl = text.indexOf('\n', pos);
    const lineEnd = nl < 0 ? text.length : nl;
    const contentEnd = lineEnd > pos && text.charCodeAt(lineEnd - 1) === 13 && nl >= 0 ? lineEnd - 1 : lineEnd;
    let blank = true;
    for (let i = pos; i < contentEnd; i++) {
      const c = text.charCodeAt(i);
      if (c !== 32 && c !== 9) {
        blank = false;
        break;
      }
    }
    if (blank) {
      if (start >= 0) out.push({ text: text.slice(start, end), from: start, to: end });
      start = -1;
    } else {
      if (start < 0) start = pos;
      end = contentEnd;
    }
    if (nl < 0) break;
    pos = nl + 1;
  }
  if (start >= 0) out.push({ text: text.slice(start, end), from: start, to: end });
  return out;
}

export function paragraphSet(baselines: string[]): Set<string> {
  const s = new Set<string>();
  for (const b of baselines) for (const p of paragraphs(stripComments(b).text)) s.add(p.text.trim());
  return s;
}

export interface RoundInput {
  n: number;
  thisText: string | null;
  others: Set<string>;
}

export const rules = { moved: true, stripComments: true, newestWins: true };

const shared = (a: string, b: string): number => {
  const m = Math.min(a.length, b.length);
  let pre = 0;
  while (pre < m && a[pre] === b[pre]) pre++;
  let suf = 0;
  while (suf < m - pre && a[a.length - 1 - suf] === b[b.length - 1 - suf]) suf++;
  return pre + suf;
};

function pairwise(del: Para[], fresh: Para[]): [number, number][] {
  const out: [number, number][] = [];
  let i = 0;
  for (const f of fresh) {
    let k = i;
    while (k < del.length && k < i + 3 && shared(del[k].text, f.text) * 2 < Math.min(del[k].text.length, f.text.length)) k++;
    if (k >= del.length || k >= i + 3) {
      out.push([f.from, f.to]);
      continue;
    }
    i = k + 1;
    let pos = 0;
    for (const op of diffTexts(del[k].text, f.text, 'char').ops) {
      if (op.kind === 'delete') continue;
      if (op.kind === 'insert') out.push([f.from + pos, f.from + pos + op.text.length]);
      pos += op.text.length;
    }
  }
  return out;
}

function added(body: Para[], r: RoundInput): [number, number][] {
  const base = paragraphs(stripComments(r.thisText ?? '').text);
  const own = new Set(base.map((p) => p.text.trim()));
  const ids = new Map<string, number>();
  const id = (p: Para) => {
    let n = ids.get(p.text);
    if (n === undefined) ids.set(p.text, (n = ids.size));
    return n;
  };
  const script = myers(base.map(id), body.map(id));
  const out: [number, number][] = [];
  let i = 0;
  let j = 0;
  for (let s = 0; s < script.length; ) {
    if (script[s] === 'equal') {
      i++, j++, s++;
      continue;
    }
    const del: Para[] = [];
    const ins: Para[] = [];
    for (; s < script.length && script[s] !== 'equal'; s++) {
      if (script[s] === 'delete') del.push(base[i++]);
      else ins.push(body[j++]);
    }
    const fresh = rules.moved ? ins.filter((p) => !r.others.has(p.text.trim()) && !own.has(p.text.trim())) : ins;
    if (!fresh.length) continue;
    const oldText = del.map((p) => p.text).join('\n\n');
    const newText = fresh.map((p) => p.text).join('\n\n');
    if (!del.length) {
      for (const p of fresh) out.push([p.from, p.to]);
      continue;
    }
    if (oldText.length + newText.length > REGION_CAP) {
      out.push(...pairwise(del, fresh));
      continue;
    }
    const starts: number[] = [];
    let at = 0;
    for (const p of fresh) (starts.push(at), (at += p.text.length + 2));
    let pos = 0;
    for (const op of diffTexts(oldText, newText, 'char').ops) {
      if (op.kind === 'delete') continue;
      const from = pos;
      pos += op.text.length;
      if (op.kind !== 'insert') continue;
      fresh.forEach((p, k) => {
        const a = Math.max(from, starts[k]);
        const b = Math.min(pos, starts[k] + p.text.length);
        if (a < b) out.push([p.from + a - starts[k], p.from + b - starts[k]]);
      });
    }
  }
  return out;
}

export function revisionMarks(body: string, rounds: RoundInput[]): RevisionMark[] {
  const compared = rounds.slice(-ROUNDS_COMPARED);
  if (!compared.length) return [];
  const s = stripComments(body);
  const paras = paragraphs(s.text);
  const paint = new Int32Array(s.text.length);
  const order = rules.newestWins ? compared : [...compared].reverse();
  for (const r of order) {
    for (const [a, b] of added(paras, r)) paint.fill(r.n, a, b);
  }
  const marks: RevisionMark[] = [];
  let k = 0;
  for (let i = 0; i < paint.length; ) {
    if (!paint[i]) {
      i++;
      continue;
    }
    let j = i;
    while (j < paint.length && paint[j] === paint[i]) j++;
    while (k > 0 && s.pieces[k][0] > i) k--;
    for (let p = k; p < s.pieces.length; p++) {
      const [at, orig, len] = s.pieces[p];
      if (at >= j) break;
      const a = Math.max(i, at);
      const b = Math.min(j, at + len);
      if (a < b) marks.push({ from: orig + a - at, to: orig + b - at, round: paint[i] });
      k = p;
    }
    i = j;
  }
  return marks;
}

export function dropEvery(body: string, every: number): string {
  const end = body.endsWith('\n') ? '\n' : '';
  let n = 0;
  const paras = body
    .slice(0, body.length - end.length)
    .split('\n\n')
    .map((para) => (para.match(/\S+\s*/g) ?? []).filter(() => ++n % every !== 0).join('').trimEnd())
    .filter((p) => p !== '');
  return paras.join('\n\n') + end;
}
