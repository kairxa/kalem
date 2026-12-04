import type { SceneMemory } from '../lib/ipc/types/SceneMemory';
import { stripComments, trimEnd as trimEndWs, type TaskEntry } from './mock-ai-tasks';
import { tokens } from './mock-ai-tokens';

interface CtxScene {
  id: string;
  title: string;
  body: string;
  synopsis: string | null;
}
export interface CtxBook {
  title: string;
  logline: string | null;
  synopsis: string | null;
  scenes: CtxScene[];
  entries: TaskEntry[];
}

const K1 = 1.2;
const B = 0.75;
type Kind = 'scene' | 'codex' | 'lore' | 'memory';
const KIND_ORDER: Kind[] = ['scene', 'codex', 'lore', 'memory'];

const isCjk = (c: number) =>
  (c >= 0x3400 && c <= 0x4dbf) || (c >= 0x4e00 && c <= 0x9fff) || (c >= 0xf900 && c <= 0xfaff) || (c >= 0x20000 && c <= 0x2fa1f) || (c >= 0x3040 && c <= 0x309f) || (c >= 0x30a0 && c <= 0x30ff) || (c >= 0xac00 && c <= 0xd7af);
const ALNUM = /^[\p{Alphabetic}\p{N}]$/u;

function terms(text: string): string[] {
  const out: string[] = [];
  let cur = '';
  for (const c of text.normalize('NFC').toLowerCase()) {
    if (isCjk(c.codePointAt(0)!)) {
      if (cur) out.push(cur);
      cur = '';
      out.push(c);
    } else if (ALNUM.test(c)) cur += c;
    else if (cur) {
      out.push(cur);
      cur = '';
    }
  }
  if (cur) out.push(cur);
  return out;
}

interface Doc {
  kind: Kind;
  id: string;
  len: number;
}

class Index {
  docs: Doc[] = [];
  postings = new Map<string, [number, number][]>();
  avg = 0;

  add(kind: Kind, id: string, fields: [string, number][]): void {
    const doc = this.docs.length;
    const tf = new Map<string, number>();
    let len = 0;
    for (const [text, w] of fields) {
      for (const t of terms(text)) {
        tf.set(t, (tf.get(t) ?? 0) + w);
        len += w;
      }
    }
    for (const [t, n] of tf) {
      let l = this.postings.get(t);
      if (!l) this.postings.set(t, (l = []));
      l.push([doc, n]);
    }
    this.docs.push({ kind, id, len });
  }

  static build(book: CtxBook, memories: SceneMemory[]): Index {
    const ix = new Index();
    for (const s of book.scenes) ix.add('scene', s.id, [[s.title, 2], [s.synopsis ?? '', 1], [s.body, 1]]);
    for (const e of book.entries) {
      ix.add(e.kind === 'lore' ? 'lore' : 'codex', e.id, [[e.title, 2], [e.aliases.filter((a) => !a.disabled).map((a) => a.text).join(' '), 2], [e.summary ?? '', 1], [e.body, 1]]);
    }
    for (const m of memories) ix.add('memory', m.id, [[m.summary, 1], [m.when ?? '', 1], [m.changes.join('\n'), 1]]);
    const total = ix.docs.reduce((n, d) => n + d.len, 0);
    ix.avg = ix.docs.length ? total / ix.docs.length : 0;
    return ix;
  }

  search(query: string, kinds: Kind[], limit: number): { kind: Kind; id: string; score: number }[] {
    const q = [...new Set(terms(query))].sort();
    const n = this.docs.length;
    const scores = new Map<number, number>();
    for (const t of q) {
      const list = this.postings.get(t);
      if (!list) continue;
      const df = list.length;
      const idf = Math.log(1 + (n - df + 0.5) / (df + 0.5));
      for (const [doc, tf] of list) {
        const norm = 1 - B + (B * this.docs[doc].len) / Math.max(this.avg, 1);
        scores.set(doc, (scores.get(doc) ?? 0) + (idf * tf * (K1 + 1)) / (tf + K1 * norm));
      }
    }
    return [...scores]
      .map(([doc, score]) => ({ kind: this.docs[doc].kind, id: this.docs[doc].id, score }))
      .filter((h) => kinds.includes(h.kind))
      .sort((a, b) => b.score - a.score || KIND_ORDER.indexOf(a.kind) - KIND_ORDER.indexOf(b.kind) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
      .slice(0, limit);
  }
}

const head = (b: CtxBook) => `# ${b.title}\n\n${b.logline !== null ? `Logline: ${b.logline}\n` : ''}${b.synopsis !== null ? `Synopsis: ${b.synopsis}\n` : ''}\n`;
const trimEnd = trimEndWs;

function entryFull(e: TaskEntry): string {
  const enabled = e.aliases.filter((a) => !a.disabled).map((a) => a.text);
  let s = `## ${e.title} (${e.kind}, ${e.id})\n`;
  if (enabled.length) s += `Aliases: ${enabled.join('; ')}\n`;
  if (e.summary !== null) s += `${e.summary}\n`;
  const body = stripComments(e.body);
  if (body.trim()) s += `\n${trimEnd(body)}\n`;
  return s + '\n';
}
const sceneFull = (key: string, s: CtxScene) => `## Scene ${key}: ${s.title} (${s.id})\n\n${trimEnd(stripComments(s.body))}\n\n`;
const summaryLine = (key: string, s: CtxScene, m: SceneMemory) => `- ${key} ${s.title}: ${m.summary}\n`;

function wholeBook(b: CtxBook): string {
  return head(b) + b.entries.map(entryFull).join('') + b.scenes.map((s, i) => sceneFull(`S${i + 1}`, s)).join('');
}

export interface Context {
  text: string;
  scenes: string[];
  keys: string[];
}

export function assemble(b: CtxBook, memories: Map<string, SceneMemory>, budget: number, query: string): Context {
  const whole = wholeBook(b);
  if (tokens(whole) <= budget) return { text: whole, scenes: b.scenes.map((s) => s.id), keys: b.scenes.map((s) => s.id) };
  const wide = `S${'9'.repeat(String(Math.max(b.scenes.length, 1)).length)}`;
  let used = 0;
  const fits = (piece: string) => {
    const t = tokens(piece);
    if (used + t > budget) return false;
    used += t;
    return true;
  };
  type Piece = { text: string } | { summary: number } | { full: number };
  const pieces: Piece[] = [];
  const text = (s: string) => {
    const ok = fits(s);
    if (ok) pieces.push({ text: s });
    return ok;
  };
  text(head(b));
  if (b.entries.length && text('## Entries\n')) {
    for (const e of b.entries) text(e.summary !== null ? `- ${e.title} (${e.kind}): ${e.summary}\n` : `- ${e.title} (${e.kind})\n`);
    text('\n');
  }
  if (text('## Scene summaries\n')) {
    b.scenes.forEach((s, i) => {
      const m = memories.get(s.id);
      if (m && fits(summaryLine(wide, s, m))) pieces.push({ summary: i });
    });
    text('\n');
  }
  const mems = b.scenes.flatMap((s) => (memories.has(s.id) ? [memories.get(s.id)!] : []));
  const ix = Index.build(b, mems);
  const at = new Map(b.scenes.map((s, i) => [s.id, i]));
  const seen = new Set<number>();
  const scenes: string[] = [];
  for (const hit of ix.search(query, ['scene', 'memory'], b.scenes.length + mems.length)) {
    const i = at.get(hit.id);
    if (i === undefined || seen.has(i)) continue;
    seen.add(i);
    if (fits(sceneFull(wide, b.scenes[i]))) {
      pieces.push({ full: i });
      scenes.push(b.scenes[i].id);
    }
  }
  const included = [...new Set(pieces.flatMap((p) => ('summary' in p ? [p.summary] : 'full' in p ? [p.full] : [])))].sort((x, y) => x - y);
  const nOf = new Map(included.map((i, n) => [i, n + 1]));
  let out = '';
  for (const p of pieces) {
    if ('text' in p) out += p.text;
    else if ('summary' in p) out += summaryLine(`S${nOf.get(p.summary)}`, b.scenes[p.summary], memories.get(b.scenes[p.summary].id)!);
    else out += sceneFull(`S${nOf.get(p.full)}`, b.scenes[p.full]);
  }
  return { text: out, scenes, keys: included.map((i) => b.scenes[i].id) };
}
