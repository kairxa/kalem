import type { HitRef } from '../lib/ipc/types/HitRef';
import type { SearchHit } from '../lib/ipc/types/SearchHit';
import type { SearchQuery } from '../lib/ipc/types/SearchQuery';
import type { SearchResults } from '../lib/ipc/types/SearchResults';
import type { TextScope } from '../lib/ipc/types/TextScope';
import {
  crossesRubyBoundary,
  isValidFuriganaPart,
  MAX_BASE_CHARS,
  projectBaseOnly,
  type BaseProjection,
} from '../lib/editor/dialect/furigana';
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
  projStart: number;
  projEnd: number;
  rubyUnsafe: boolean;
  rubySpanIdx: number | null;
  m: RegExpExecArray;
}

const escape = (s: string) => s.replace(/[\\^$.*+?()[\]{}|]/g, '\\$&');

function compileSearch(q: SearchQuery): RegExp {
  const re = rustRegex(q.regex ? q.text : escape(q.text), q.case);
  return new RegExp(re.source, re.flags + 'g');
}

function matches(
  re: RegExp,
  orig: string,
  wholeWord: boolean,
  proj: BaseProjection | null,
  replacement: string | null,
  isRegex: boolean,
): Match[] {
  const text = proj ? proj.text : orig;
  const out: Match[] = [];
  re.lastIndex = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    const pStart = m.index;
    const pEnd = pStart + m[0].length;
    if (pEnd === pStart) {
      re.lastIndex = pStart + ((text.codePointAt(pStart) ?? 0) > 0xffff ? 2 : 1);
      continue;
    }
    if (wholeWord) {
      const before = [...text.slice(Math.max(0, pStart - 2), pStart)].pop();
      const after = [...text.slice(pEnd, pEnd + 2)][0];
      if ((before && LETTER.test(before)) || (after && LETTER.test(after))) continue;
    }
    let start = pStart;
    let end = pEnd;
    let rubyUnsafe = false;
    let rubySpanIdx: number | null = null;
    if (proj) {
      const mappedStart = proj.origStart[pStart];
      const mappedEnd = proj.origEnd[pEnd - 1];
      if (mappedStart === undefined || mappedEnd === undefined) continue;
      start = mappedStart;
      end = mappedEnd;
      rubyUnsafe = crossesRubyBoundary(proj, pStart, pEnd);
      if (!rubyUnsafe) {
        const spanIdx = proj.rubySpanOf[pStart];
        if (spanIdx !== null && spanIdx !== undefined) {
          rubySpanIdx = spanIdx;
          if (replacement !== null) {
            const sp = proj.spans[spanIdx];
            const rep = isRegex ? expand(m, replacement) : replacement;
            const candidate = orig.slice(sp.baseFrom, start) + rep + orig.slice(end, sp.baseTo);
            if (!isValidFuriganaPart(candidate, MAX_BASE_CHARS)) rubyUnsafe = true;
          }
        }
      }
    }
    out.push({ start, end, projStart: pStart, projEnd: pEnd, rubyUnsafe, rubySpanIdx, m });
  }
  return out;
}

function filterRubyGroups(
  orig: string,
  proj: BaseProjection | null,
  list: Match[],
  replacement: string,
  isRegex: boolean,
): { kept: Match[]; skipped: number } {
  if (!proj) return { kept: list, skipped: 0 };
  const kept: Match[] = [];
  let skipped = 0;
  let i = 0;
  while (i < list.length) {
    const cur = list[i];
    if (cur.rubySpanIdx === null) {
      if (cur.rubyUnsafe) skipped++;
      else kept.push(cur);
      i++;
      continue;
    }
    const spanIdx = cur.rubySpanIdx;
    let j = i + 1;
    while (j < list.length && list[j].rubySpanIdx === spanIdx) j++;
    const safeGroup: Match[] = [];
    for (let k = i; k < j; k++) {
      if (list[k].rubyUnsafe) skipped++;
      else safeGroup.push(list[k]);
    }
    if (safeGroup.length) {
      const sp = proj.spans[spanIdx];
      let combined = '';
      let pos = sp.baseFrom;
      for (const x of safeGroup) {
        combined += orig.slice(pos, x.start) + (isRegex ? expand(x.m, replacement) : replacement);
        pos = x.end;
      }
      combined += orig.slice(pos, sp.baseTo);
      if (isValidFuriganaPart(combined, MAX_BASE_CHARS) && !/^(?:--|\+\+|~~|==|>>)/.test(combined)) {
        kept.push(...safeGroup);
      } else {
        skipped += safeGroup.length;
      }
    }
    i = j;
  }
  return { kept, skipped };
}

function hitOf(orig: string, ctxText: string, x: Match, field: TextScope, replacement: string | null): SearchHit {
  const lineStart = ctxText.lastIndexOf('\n', x.projStart - 1) + 1;
  let lineEnd = ctxText.indexOf('\n', x.projEnd);
  if (lineEnd < 0) lineEnd = ctxText.length;
  if (ctxText[lineEnd - 1] === '\r' && lineEnd - 1 >= x.projEnd) lineEnd--;
  const before = [...ctxText.slice(lineStart, x.projStart)].slice(-CONTEXT).join('');
  const after = [...ctxText.slice(x.projEnd, lineEnd)].slice(0, CONTEXT).join('');
  let line = 1;
  for (let i = orig.indexOf('\n'); i >= 0 && i < x.start; i = orig.indexOf('\n', i + 1)) line++;
  return { field, start: x.start, end: x.end, line, before, text: x.m[0], after, replacement };
}

const fieldText = (d: SearchableDoc, f: TextScope): string | null => (f === 'title' ? d.title : f === 'synopsis' ? d.synopsis : d.body);

const fieldsOf = (q: SearchQuery): TextScope[] => (q.fields.length ? FIELD_ORDER.filter((f) => q.fields.includes(f)) : ['body']);

export function runSearch(docs: SearchableDoc[], q: SearchQuery, replacement: string | null = null): SearchResults {
  const out: SearchResults = { docs: [], total: 0, truncated: false, skipped_ruby_boundary: 0 };
  if (!q.text) return out;
  const re = compileSearch(q);
  for (const d of docs) {
    const hits: SearchHit[] = [];
    for (const f of fieldsOf(q)) {
      const text = fieldText(d, f);
      if (text === null) continue;
      const proj = f === 'body' ? projectBaseOnly(text) : null;
      const ctxText = proj ? proj.text : text;
      const raw = matches(re, text, q.whole_word, proj, replacement, q.regex);
      const list =
        replacement !== null
          ? (() => {
              const res = filterRubyGroups(text, proj, raw, replacement, q.regex);
              out.skipped_ruby_boundary = (out.skipped_ruby_boundary ?? 0) + res.skipped;
              return res.kept;
            })()
          : raw;
      for (const x of list) {
        if (out.total >= HIT_CAP) {
          out.truncated = true;
          break;
        }
        const rep = replacement === null ? null : q.regex ? expand(x.m, replacement) : replacement;
        hits.push(hitOf(text, ctxText, x, f, rep));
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
): { edits: FieldEdit[]; replaced: number; skipped: number; skippedRubyBoundary: number } {
  const edits: FieldEdit[] = [];
  let replaced = 0;
  let used = 0;
  let skippedRubyBoundary = 0;
  if (!q.text) return { edits, replaced, skipped: refs?.length ?? 0, skippedRubyBoundary };
  const re = compileSearch(q);
  const wanted = (d: string, f: TextScope, x: Match) =>
    !refs || refs.some((r) => r.doc === d && r.field === f && r.start === x.start && r.end === x.end);
  for (const d of docs) {
    for (const f of fieldsOf(q)) {
      const text = fieldText(d, f);
      if (text === null) continue;
      const proj = f === 'body' ? projectBaseOnly(text) : null;
      const all = matches(re, text, q.whole_word, proj, replacement, q.regex);
      const selected = all.filter((x) => wanted(d.id, f, x));
      const { kept: picked, skipped: rubySkipped } = filterRubyGroups(text, proj, selected, replacement, q.regex);
      skippedRubyBoundary += rubySkipped;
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
  return { edits, replaced, skipped: refs ? Math.max(0, refs.length - used - skippedRubyBoundary) : 0, skippedRubyBoundary };
}
