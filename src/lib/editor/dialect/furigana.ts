import type { Element, InlineContext, MarkdownConfig } from '@lezer/markdown';

export const MAX_BASE_CHARS = 32;
export const MAX_READING_CHARS = 64;

const EDGE_WS_RE =
  /^[\t\n\v\f\r \u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]|[\t\n\v\f\r \u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]$/;
const FORBIDDEN_RE = /[{}|\n\r\0]/;
const HAN_RE = /[\u3005\u3007\u3400-\u4DBF\u4E00-\u9FFF\uF900-\uFAFF\u{20000}-\u{3134F}]/u;
const KANA_CHAR_RE = /[\u3041-\u3096\u30A1-\u30FA\u30FC\u31F0-\u31FF]/;
const KANA_ALLOW_RE = /^[\u3041-\u3096\u30A1-\u30FA\u30FC\u31F0-\u31FF\s\u30FB\u00B7\u30FC\u30FD\u30FE\u309D\u309E]+$/;

export interface FuriganaSpan {
  from: number;
  to: number;
  baseFrom: number;
  baseTo: number;
  readingFrom: number;
  readingTo: number;
  base: string;
  reading: string;
}

export interface BaseProjection {
  text: string;
  origStart: number[];
  origEnd: number[];
  spans: FuriganaSpan[];
  rubySpanOf: (number | null)[];
}

function scalarCount(s: string): number {
  let n = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c >= 0xd800 && c <= 0xdbff && i + 1 < s.length) {
      const lo = s.charCodeAt(i + 1);
      if (lo >= 0xdc00 && lo <= 0xdfff) i++;
    }
    n++;
  }
  return n;
}

function isEscapedAt(text: string, pos: number): boolean {
  let count = 0;
  let i = pos;
  while (i > 0 && text.charCodeAt(i - 1) === 92) {
    count++;
    i--;
  }
  return (count & 1) === 1;
}

function isCriticPrefix(text: string, pos: number): boolean {
  if (pos + 2 >= text.length || text.charCodeAt(pos) !== 123) return false;
  const a = text.charCodeAt(pos + 1);
  const b = text.charCodeAt(pos + 2);
  return a === b && (a === 43 || a === 45 || a === 126 || a === 61 || a === 62);
}

export function isValidFuriganaPart(part: string, maxChars: number): boolean {
  if (!part.length || FORBIDDEN_RE.test(part) || EDGE_WS_RE.test(part)) return false;
  return scalarCount(part) <= maxChars;
}

function advanceScalar(text: string, i: number, c: number): number {
  if (c >= 0xd800 && c <= 0xdbff && i + 1 < text.length) {
    const lo = text.charCodeAt(i + 1);
    if (lo >= 0xdc00 && lo <= 0xdfff) return i + 1;
  }
  return i;
}

function findFuriganaDelims(text: string, pos: number, end: number): { pipe: number; close: number } | null {
  let pipe = -1;
  let count = 0;
  for (let i = pos + 1; i < end; i++) {
    const c = text.charCodeAt(i);
    if (c === 10 || c === 13 || c === 0 || c === 123) return null;
    if (c === 124) {
      if (pipe !== -1) return null;
      pipe = i;
      count = 0;
      continue;
    }
    if (c === 125) return pipe === -1 ? null : { pipe, close: i };
    i = advanceScalar(text, i, c);
    count++;
    if (count > (pipe === -1 ? MAX_BASE_CHARS : MAX_READING_CHARS)) return null;
  }
  return null;
}

export function parseFuriganaAt(text: string, pos: number, end = text.length): FuriganaSpan | null {
  if (pos < 0 || pos >= end || text.charCodeAt(pos) !== 123) return null;
  if (isEscapedAt(text, pos) || isCriticPrefix(text, pos)) return null;
  const delims = findFuriganaDelims(text, pos, end);
  if (!delims) return null;
  const baseFrom = pos + 1;
  const baseTo = delims.pipe;
  const readingFrom = delims.pipe + 1;
  const readingTo = delims.close;
  const base = text.slice(baseFrom, baseTo);
  const reading = text.slice(readingFrom, readingTo);
  if (!isValidFuriganaPart(base, MAX_BASE_CHARS) || !isValidFuriganaPart(reading, MAX_READING_CHARS)) {
    return null;
  }
  return { from: pos, to: delims.close + 1, baseFrom, baseTo, readingFrom, readingTo, base, reading };
}

function fenceStart(line: string): { ch: string; len: number } | null {
  let lead = 0;
  while (lead < line.length && line[lead] === ' ') lead++;
  if (lead > 3 || lead >= line.length) return null;
  const ch = line[lead];
  if (ch !== '`' && ch !== '~') return null;
  let len = 0;
  while (lead + len < line.length && line[lead + len] === ch) len++;
  return len >= 3 ? { ch, len } : null;
}

function isFenceEnd(line: string, ch: string, minLen: number): boolean {
  let lead = 0;
  while (lead < line.length && line[lead] === ' ') lead++;
  if (lead > 3) return false;
  const rest = line.slice(lead).replace(/[ \t\r\n]+$/, '');
  if (rest.length < minLen) return false;
  for (let i = 0; i < rest.length; i++) if (rest[i] !== ch) return false;
  return true;
}

function isLinkDefLine(line: string): boolean {
  const t = line.replace(/^ +/, '');
  if (!t.startsWith('[') || t.startsWith('[^')) return false;
  const idx = t.indexOf(']:');
  return idx > 1 && !t.slice(1, idx).includes('[') && !t.slice(1, idx).includes(']');
}

function isHtmlBlockStart(line: string): boolean {
  let lead = 0;
  while (lead < line.length && line[lead] === ' ') lead++;
  if (lead > 3) return false;
  const t = line.slice(lead);
  return (
    t.startsWith('<!--') ||
    t.startsWith('<?') ||
    t.startsWith('<!') ||
    t.startsWith('<pre') ||
    t.startsWith('<script') ||
    t.startsWith('<style')
  );
}

function findBacktickRun(text: string, from: number, end: number, n: number): number {
  let i = from;
  while (i < end) {
    if (text.charCodeAt(i) === 96) {
      let len = 0;
      while (i + len < end && text.charCodeAt(i + len) === 96) len++;
      if (len === n) return i;
      i += len;
    } else {
      i++;
    }
  }
  return -1;
}

function skipInlineHtmlOrAutolink(text: string, start: number, end: number): number {
  const s = text.slice(start, end);
  if (s.startsWith('<!--')) {
    const close = s.indexOf('-->', 4);
    return close >= 0 ? close + 3 : -1;
  }
  if (s.length < 3) return -1;
  const first = s[1];
  if (!/[A-Za-z/!?]/.test(first)) return -1;
  const close = s.indexOf('>', 1);
  if (close < 0) return -1;
  const inner = s.slice(1, close);
  if (inner.includes('<')) return -1;
  if (inner.includes(':') || inner.includes('@') || first === '/' || first === '!' || first === '?') {
    return close + 1;
  }
  return /^[A-Za-z0-9-]+/.test(inner) ? close + 1 : -1;
}

function skipLinkDestination(text: string, from: number, end: number): number {
  let i = from;
  let depth = 1;
  while (i < end) {
    const c = text.charCodeAt(i);
    if (c === 92) i += 2;
    else if (c === 40) {
      depth++;
      i++;
    } else if (c === 41) {
      depth--;
      i++;
      if (depth === 0) return i;
    } else {
      i++;
    }
  }
  return -1;
}

function skipBacktickSpan(text: string, i: number, end: number): number {
  let ticks = 0;
  while (i + ticks < end && text.charCodeAt(i + ticks) === 96) ticks++;
  const close = findBacktickRun(text, i + ticks, end, ticks);
  return close >= 0 ? close + ticks : i + ticks;
}

function skipBracketOrBrace(text: string, i: number, end: number, c: number): number {
  if (isEscapedAt(text, i)) return -1;
  if (c === 123 && text.startsWith('{>>', i)) {
    const close = text.indexOf('<<}', i + 3);
    return close >= 0 && close + 3 <= end ? close + 3 : i + 3;
  }
  if (c === 91 && i + 1 < end && text.charCodeAt(i + 1) === 94) {
    const close = text.indexOf(']', i + 2);
    return close >= 0 && close < end ? close + 1 : -1;
  }
  if (c === 93 && i + 1 < end && text.charCodeAt(i + 1) === 40) {
    const destEnd = skipLinkDestination(text, i + 2, end);
    return destEnd > 0 ? destEnd : -1;
  }
  return -1;
}

function skipSpecialInline(text: string, i: number, end: number, c: number): number {
  if (c === 92) {
    if (i + 1 >= end) return end;
    return Math.min(advanceScalar(text, i + 1, text.charCodeAt(i + 1)) + 1, end);
  }
  if (c === 96) return skipBacktickSpan(text, i, end);
  if (c === 60) {
    const skip = skipInlineHtmlOrAutolink(text, i, end);
    return skip > 0 ? i + skip : -1;
  }
  if (c === 123 || c === 91 || c === 93) return skipBracketOrBrace(text, i, end, c);
  return -1;
}

function scanLineInline(text: string, start: number, end: number, out: FuriganaSpan[]): void {
  let i = start;
  while (i < end) {
    const c = text.charCodeAt(i);
    const next = skipSpecialInline(text, i, end, c);
    if (next >= 0) {
      i = next;
      continue;
    }
    if (c === 123) {
      const sp = parseFuriganaAt(text, i, end);
      if (sp) {
        out.push(sp);
        i = sp.to;
        continue;
      }
    }
    i++;
  }
}

export function splitProjectedSegments(
  proj: BaseProjection,
  pFrom: number,
  pTo: number,
  lineFrom: number,
): [number, number][] {
  if (pTo <= pFrom || pTo > proj.origEnd.length) return [];
  const segs: [number, number][] = [];
  let segStart = proj.origStart[pFrom];
  let segEnd = proj.origEnd[pFrom];
  for (let k = pFrom + 1; k < pTo; k++) {
    const s = proj.origStart[k];
    const e = proj.origEnd[k];
    if (s === segEnd) {
      segEnd = e;
    } else {
      segs.push([lineFrom + segStart, lineFrom + segEnd]);
      segStart = s;
      segEnd = e;
    }
  }
  segs.push([lineFrom + segStart, lineFrom + segEnd]);
  return segs;
}

export function scanFurigana(text: string): FuriganaSpan[] {
  if (!text.includes('{') || !text.includes('|')) return [];
  const out: FuriganaSpan[] = [];
  let fence: { ch: string; len: number } | null = null;
  let prevBlank = true;
  let inHtmlComment = false;
  let offset = 0;

  while (offset < text.length) {
    const nl = text.indexOf('\n', offset);
    const nextOffset = nl >= 0 ? nl + 1 : text.length;
    const rawLine = text.slice(offset, nextOffset);
    const line = rawLine.replace(/[\r\n]+$/, '');

    if (fence) {
      if (isFenceEnd(line, fence.ch, fence.len)) fence = null;
      offset = nextOffset;
      prevBlank = false;
      continue;
    }
    const f = fenceStart(line);
    if (f) {
      fence = f;
      offset = nextOffset;
      prevBlank = false;
      continue;
    }
    if (inHtmlComment) {
      if (line.includes('-->')) inHtmlComment = false;
      offset = nextOffset;
      prevBlank = false;
      continue;
    }
    if (!line.trim()) {
      offset = nextOffset;
      prevBlank = true;
      continue;
    }
    if (prevBlank && (line.startsWith('    ') || line.startsWith('\t'))) {
      offset = nextOffset;
      continue;
    }
    if (isLinkDefLine(line)) {
      offset = nextOffset;
      prevBlank = false;
      continue;
    }
    if (isHtmlBlockStart(line)) {
      if (line.trimStart().startsWith('<!--') && !line.includes('-->')) inHtmlComment = true;
      offset = nextOffset;
      prevBlank = false;
      continue;
    }

    scanLineInline(text, offset, offset + line.length, out);
    offset = nextOffset;
    prevBlank = false;
  }
  return out;
}

export function stripToBase(text: string): string {
  const spans = scanFurigana(text);
  if (!spans.length) return text;
  let out = '';
  let cur = 0;
  for (const sp of spans) {
    out += text.slice(cur, sp.from) + sp.base;
    cur = sp.to;
  }
  return out + text.slice(cur);
}

export function projectBaseOnly(text: string): BaseProjection {
  const spans = scanFurigana(text);
  if (!spans.length) {
    const origStart = new Array<number>(text.length);
    const origEnd = new Array<number>(text.length);
    const rubySpanOf = new Array<number | null>(text.length);
    for (let i = 0; i < text.length; i++) {
      origStart[i] = i;
      origEnd[i] = i + 1;
      rubySpanOf[i] = null;
    }
    return { text, origStart, origEnd, spans, rubySpanOf };
  }
  let out = '';
  const origStart: number[] = [];
  const origEnd: number[] = [];
  const rubySpanOf: (number | null)[] = [];
  const append = (from: number, to: number, spanIdx: number | null) => {
    out += text.slice(from, to);
    for (let i = from; i < to; i++) {
      origStart.push(i);
      origEnd.push(i + 1);
      rubySpanOf.push(spanIdx);
    }
  };
  let cur = 0;
  for (let idx = 0; idx < spans.length; idx++) {
    const sp = spans[idx];
    append(cur, sp.from, null);
    append(sp.baseFrom, sp.baseTo, idx);
    cur = sp.to;
  }
  append(cur, text.length, null);
  return { text: out, origStart, origEnd, spans, rubySpanOf };
}

export function crossesRubyBoundary(proj: BaseProjection, projStart: number, projEnd: number): boolean {
  if (projStart >= projEnd || projEnd > proj.rubySpanOf.length) return false;
  const first = proj.rubySpanOf[projStart];
  for (let i = projStart; i < projEnd; i++) {
    if (proj.rubySpanOf[i] !== first) return true;
  }
  if (first !== null) {
    const start = proj.origStart[projStart];
    const end = proj.origEnd[projEnd - 1];
    if (end - start !== projEnd - projStart) return true;
    const sp = proj.spans[first];
    if (start < sp.baseFrom || end > sp.baseTo) return true;
  }
  return false;
}

export function touchesRuby(proj: BaseProjection, projStart: number, projEnd: number): boolean {
  if (projStart >= projEnd || projEnd > proj.rubySpanOf.length) return false;
  for (let i = projStart; i < projEnd; i++) {
    if (proj.rubySpanOf[i] !== null) return true;
  }
  return false;
}

function hasHan(s: string): boolean {
  return HAN_RE.test(s);
}

function isKanaOnly(s: string): boolean {
  return KANA_CHAR_RE.test(s) && KANA_ALLOW_RE.test(s);
}

export function chooseRubySpoken(base: string, reading: string, voiceLang: string): string {
  if (hasHan(base)) return reading;
  if (/^ja(?:-|$)/i.test(voiceLang) && isKanaOnly(reading)) return reading;
  return base;
}

function parseFuriganaInline(cx: InlineContext, next: number, pos: number): number {
  if (next !== 123) return -1;
  const rel = pos - cx.offset;
  if (rel < 0 || rel >= cx.text.length) return -1;
  const sp = parseFuriganaAt(cx.text, rel);
  if (!sp) return -1;
  const from = pos;
  const to = cx.offset + sp.to;
  const baseFrom = cx.offset + sp.baseFrom;
  const baseTo = cx.offset + sp.baseTo;
  const readingFrom = cx.offset + sp.readingFrom;
  const readingTo = cx.offset + sp.readingTo;
  const children: Element[] = [
    cx.elt('FuriganaMark', from, baseFrom),
    cx.elt('FuriganaBase', baseFrom, baseTo),
    cx.elt('FuriganaMark', baseTo, readingFrom),
    cx.elt('FuriganaReading', readingFrom, readingTo),
    cx.elt('FuriganaMark', readingTo, to),
  ];
  return cx.addElement(cx.elt('Furigana', from, to, children));
}

export const Furigana: MarkdownConfig = {
  defineNodes: ['Furigana', 'FuriganaMark', 'FuriganaBase', 'FuriganaReading'],
  parseInline: [{ name: 'Furigana', parse: parseFuriganaInline, before: 'Emphasis' }],
};
