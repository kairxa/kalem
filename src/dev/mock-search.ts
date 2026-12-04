import type { HitRef } from '../lib/ipc/types/HitRef';
import type { SearchHit } from '../lib/ipc/types/SearchHit';
import type { SearchQuery } from '../lib/ipc/types/SearchQuery';
import type { SearchResults } from '../lib/ipc/types/SearchResults';
import type { TextScope } from '../lib/ipc/types/TextScope';
import { rustRegex } from './mock-collections';

const HIT_CAP = 1000;
const CONTEXT = 40;
const LETTER = /[\p{L}\p{N}]/u;
const FIELD_ORDER: TextScope[] = ['title', 'synopsis', 'body'];

export interface SearchableDoc {
  id: string;
  title: string;
  path: string;
  synopsis: string | null;
  body: string;
}

interface Match {
  start: number;
  end: number;
  m: RegExpExecArray;
}

const escape = (s: string) => s.replace(/[\\^$.*+?()[\]{}|]/g, '\\$&');

function compileSearch(q: SearchQuery): RegExp {
  const re = rustRegex(q.regex ? q.text : escape(q.text), q.case);
  return new RegExp(re.source, re.flags + 'g');
}

function matches(re: RegExp, text: string, wholeWord: boolean): Match[] {
  const out: Match[] = [];
  re.lastIndex = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    const start = m.index;
    const end = start + m[0].length;
    if (end === start) {
      re.lastIndex = start + ((text.codePointAt(start) ?? 0) > 0xffff ? 2 : 1);
      continue;
    }
    if (wholeWord) {
      const before = [...text.slice(Math.max(0, start - 2), start)].pop();
      const after = [...text.slice(end, end + 2)][0];
      if ((before && LETTER.test(before)) || (after && LETTER.test(after))) continue;
    }
    out.push({ start, end, m });
  }
  return out;
}

function hitOf(text: string, x: Match, field: TextScope, replacement: string | null): SearchHit {
  const lineStart = text.lastIndexOf('\n', x.start - 1) + 1;
  let lineEnd = text.indexOf('\n', x.end);
  if (lineEnd < 0) lineEnd = text.length;
  if (text[lineEnd - 1] === '\r' && lineEnd - 1 >= x.end) lineEnd--;
  const before = [...text.slice(lineStart, x.start)].slice(-CONTEXT).join('');
  const after = [...text.slice(x.end, lineEnd)].slice(0, CONTEXT).join('');
  let line = 1;
  for (let i = text.indexOf('\n'); i >= 0 && i < x.start; i = text.indexOf('\n', i + 1)) line++;
  return { field, start: x.start, end: x.end, line, before, text: x.m[0], after, replacement };
}

const fieldText = (d: SearchableDoc, f: TextScope): string | null => (f === 'title' ? d.title : f === 'synopsis' ? d.synopsis : d.body);

const fieldsOf = (q: SearchQuery): TextScope[] => (q.fields.length ? FIELD_ORDER.filter((f) => q.fields.includes(f)) : ['body']);

export function runSearch(docs: SearchableDoc[], q: SearchQuery, replacement: string | null = null): SearchResults {
  const out: SearchResults = { docs: [], total: 0, truncated: false };
  if (!q.text) return out;
  const re = compileSearch(q);
  for (const d of docs) {
    const hits: SearchHit[] = [];
    for (const f of fieldsOf(q)) {
      const text = fieldText(d, f);
      if (text === null) continue;
      for (const x of matches(re, text, q.whole_word)) {
        if (out.total >= HIT_CAP) {
          out.truncated = true;
          break;
        }
        const rep = replacement === null ? null : q.regex ? expand(x.m, replacement) : replacement;
        hits.push(hitOf(text, x, f, rep));
        out.total++;
      }
    }
    if (hits.length) out.docs.push({ id: d.id, title: d.title, path: d.path, hits });
    if (out.truncated) break;
  }
  return out;
}

export function expand(m: RegExpExecArray, rep: string): string {
  let out = '';
  let i = 0;
  while (i < rep.length) {
    const c = rep[i];
    if (c !== '$') {
      out += c;
      i++;
      continue;
    }
    if (rep[i + 1] === '$') {
      out += '$';
      i += 2;
      continue;
    }
    let name: string | null = null;
    let next = i + 1;
    if (rep[i + 1] === '{') {
      const close = rep.indexOf('}', i + 2);
      if (close > i + 2) {
        name = rep.slice(i + 2, close);
        next = close + 1;
      }
    } else {
      const run = /^[_0-9A-Za-z]+/.exec(rep.slice(i + 1));
      if (run) {
        name = run[0];
        next = i + 1 + run[0].length;
      }
    }
    if (name === null) {
      out += '$';
      i++;
      continue;
    }
    const group = /^\d+$/.test(name) ? m[Number(name)] : m.groups?.[name];
    out += group ?? '';
    i = next;
  }
  return out;
}

export interface FieldEdit {
  doc: string;
  field: TextScope;
  before: string;
  after: string;
  count: number;
}

export function planReplace(
  docs: SearchableDoc[],
  q: SearchQuery,
  replacement: string,
  refs: HitRef[] | null,
): { edits: FieldEdit[]; replaced: number; skipped: number } {
  const edits: FieldEdit[] = [];
  let replaced = 0;
  let used = 0;
  if (!q.text) return { edits, replaced, skipped: refs?.length ?? 0 };
  const re = compileSearch(q);
  const wanted = (d: string, f: TextScope, x: Match) =>
    !refs || refs.some((r) => r.doc === d && r.field === f && r.start === x.start && r.end === x.end);
  for (const d of docs) {
    for (const f of fieldsOf(q)) {
      const text = fieldText(d, f);
      if (text === null) continue;
      const picked = matches(re, text, q.whole_word).filter((x) => wanted(d.id, f, x));
      if (!picked.length) continue;
      let after = '';
      let at = 0;
      for (const x of picked) {
        after += text.slice(at, x.start) + (q.regex ? expand(x.m, replacement) : replacement);
        at = x.end;
      }
      after += text.slice(at);
      replaced += picked.length;
      used += picked.length;
      edits.push({ doc: d.id, field: f, before: text, after, count: picked.length });
    }
  }
  return { edits, replaced, skipped: refs ? refs.length - used : 0 };
}
