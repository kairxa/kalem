import type { Diff } from '../lib/ipc/types/Diff';
import type { DiffGranularity } from '../lib/ipc/types/DiffGranularity';
import type { DiffOp } from '../lib/ipc/types/DiffOp';
import { countBody, isCjk } from './mock-counts';

const WORD = /[\p{Alphabetic}\p{N}\p{M}]/u;
const WS = /\p{White_Space}/u;
const JOINERS = new Set(["'", '’', '-']);
const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' });

const isWord = (c: string | undefined) => c !== undefined && WORD.test(c) && !isCjk(c);
const isWs = (c: string | undefined) => c !== undefined && WS.test(c);

export function wordTokens(s: string): string[] {
  const cs = [...s];
  const out: string[] = [];
  let i = 0;
  while (i < cs.length) {
    const c = cs[i];
    let j = i + 1;
    if (isWs(c)) while (isWs(cs[j])) j++;
    else if (isWord(c)) {
      for (;;) {
        if (isWord(cs[j])) j++;
        else if (JOINERS.has(cs[j]) && isWord(cs[j + 1])) j += 2;
        else break;
      }
    }
    out.push(cs.slice(i, j).join(''));
    i = j;
  }
  return out;
}

export function charTokens(s: string): string[] {
  return [...graphemes.segment(s)].map((g) => g.segment);
}

export type Kind = 'equal' | 'delete' | 'insert';

export function myers(a: number[], b: number[]): Kind[] {
  let pre = 0;
  while (pre < a.length && pre < b.length && a[pre] === b[pre]) pre++;
  let suf = 0;
  while (suf < a.length - pre && suf < b.length - pre && a[a.length - 1 - suf] === b[b.length - 1 - suf]) suf++;
  const x = a.slice(pre, a.length - suf);
  const y = b.slice(pre, b.length - suf);
  const n = x.length;
  const m = y.length;
  const max = n + m;
  const trace: { base: number; v: Int32Array }[] = [];
  const v = new Int32Array(2 * max + 3);
  const off = max + 1;
  const keep = (d: number) => trace.push({ base: off - d - 1, v: v.slice(off - d - 1, off + d + 2) });
  let found = n === 0 && m === 0;
  for (let d = 0; d <= max && !found; d++) {
    keep(d);
    for (let k = -d; k <= d; k += 2) {
      let px = k === -d || (k !== d && v[off + k - 1] < v[off + k + 1]) ? v[off + k + 1] : v[off + k - 1] + 1;
      let py = px - k;
      while (px < n && py < m && x[px] === y[py]) (px++, py++);
      v[off + k] = px;
      if (px >= n && py >= m) {
        found = true;
        break;
      }
    }
  }
  const mid: Kind[] = [];
  let px = n;
  let py = m;
  for (let d = trace.length - 1; d >= 0 && (px > 0 || py > 0); d--) {
    const { base, v: tv } = trace[d];
    const at = (k: number) => tv[off + k - base];
    const k = px - py;
    const down = k === -d || (k !== d && at(k - 1) < at(k + 1));
    const pk = down ? k + 1 : k - 1;
    const sx = at(pk);
    const sy = sx - pk;
    while (px > sx + (down ? 0 : 1) && py > sy + (down ? 1 : 0)) {
      mid.push('equal');
      px--;
      py--;
    }
    if (d > 0) {
      if (down) (mid.push('insert'), py--);
      else (mid.push('delete'), px--);
    }
  }
  while (px > 0 && py > 0) (mid.push('equal'), px--, py--);
  mid.reverse();
  return [...Array<Kind>(pre).fill('equal'), ...mid, ...Array<Kind>(suf).fill('equal')];
}

type Item = { eq: string[] } | { del: string[]; ins: string[] };
const isEq = (i: Item | undefined): i is { eq: string[] } => !!i && 'eq' in i;
const isChg = (i: Item | undefined): i is { del: string[]; ins: string[] } => !!i && 'del' in i;

export function diffTexts(oldText: string, newText: string, granularity: DiffGranularity): Diff {
  const tok = granularity === 'char' ? charTokens : wordTokens;
  const a = tok(oldText);
  const b = tok(newText);
  const ids = new Map<string, number>();
  const id = (t: string) => {
    let n = ids.get(t);
    if (n === undefined) ids.set(t, (n = ids.size));
    return n;
  };
  const script = myers(a.map(id), b.map(id));

  let items: Item[] = [];
  let ia = 0;
  let ib = 0;
  for (const k of script) {
    const last = items[items.length - 1];
    if (k === 'equal') {
      if (isEq(last)) last.eq.push(a[ia]);
      else items.push({ eq: [a[ia]] });
      ia++;
      ib++;
    } else {
      const chg = isChg(last) ? last : (items.push({ del: [], ins: [] }), items[items.length - 1] as { del: string[]; ins: string[] });
      if (k === 'delete') chg.del.push(a[ia++]);
      else chg.ins.push(b[ib++]);
    }
  }

  for (let i = 0; i < items.length; i++) {
    const it = items[i];
    if (!isChg(it) || (it.del.length > 0) === (it.ins.length > 0)) continue;
    const run = it.del.length ? it.del : it.ins;
    const next = items[i + 1];
    if (!isEq(next)) continue;
    while (next.eq.length && next.eq[0] === run[0]) {
      let prev = items[i - 1];
      if (!isEq(prev)) {
        prev = { eq: [] };
        items.splice(i, 0, prev);
        i++;
      }
      prev.eq.push(run.shift()!);
      run.push(next.eq.shift()!);
    }
    if (!next.eq.length) items.splice(i + 1, 1);
  }
  items = mergeChanges(items);

  const joined: Item[] = [];
  for (let i = 0; i < items.length; i++) {
    const it = items[i];
    const prev = joined[joined.length - 1];
    const next = items[i + 1];
    if (isEq(it) && isChg(prev) && isChg(next) && it.eq.every((t) => isWs(t[0]))) {
      prev.del.push(...it.eq, ...next.del);
      prev.ins.push(...it.eq, ...next.ins);
      i++;
    } else joined.push(it);
  }

  const ops: DiffOp[] = [];
  const push = (kind: Kind, toks: string[]) => {
    if (!toks.length) return;
    const text = toks.join('');
    const last = ops[ops.length - 1];
    if (last && last.kind === kind) last.text += text;
    else ops.push({ kind, text });
  };
  for (const it of joined) {
    if (isEq(it)) push('equal', it.eq);
    else {
      push('delete', it.del);
      push('insert', it.ins);
    }
  }
  const inserted = { words: 0, chars: 0 };
  const deleted = { words: 0, chars: 0 };
  for (const op of ops) {
    if (op.kind === 'equal') continue;
    const c = countBody(op.text);
    const sum = op.kind === 'insert' ? inserted : deleted;
    sum.words += c.words;
    sum.chars += c.chars;
  }
  return { ops, inserted, deleted };
}

function mergeChanges(items: Item[]): Item[] {
  const out: Item[] = [];
  for (const it of items) {
    if (isEq(it) && !it.eq.length) continue;
    if (isChg(it) && !it.del.length && !it.ins.length) continue;
    const last = out[out.length - 1];
    if (isChg(it) && isChg(last)) {
      last.del.push(...it.del);
      last.ins.push(...it.ins);
    } else if (isEq(it) && isEq(last)) last.eq.push(...it.eq);
    else out.push(it);
  }
  return out;
}

export function sides(d: Diff): { old: string; new: string } {
  let o = '';
  let n = '';
  for (const op of d.ops) {
    if (op.kind !== 'insert') o += op.text;
    if (op.kind !== 'delete') n += op.text;
  }
  return { old: o, new: n };
}
