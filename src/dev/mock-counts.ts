import type { Counts } from '../lib/ipc/types/Counts';
import { scanDialect } from '../lib/editor/dialect/scan';
import { parseFuriganaAt } from '../lib/editor/dialect/furigana';

const WS = /\p{White_Space}/u;
const isWs = (c: string | undefined) => c !== undefined && WS.test(c);
const ALNUM = /[\p{Alphabetic}\p{N}]/u;
const isAlnum = (c: string | undefined) => c !== undefined && ALNUM.test(c);
const isAsciiPunct = (c: string) => /^[!-/:-@[-`{-~]$/.test(c);
const isAsciiAlpha = (c: string) => /^[A-Za-z]$/.test(c);
const trimStart = (s: string) => s.replace(/^\p{White_Space}+/u, '');
const trimEnd = (s: string) => s.replace(/\p{White_Space}+$/u, '');
const trim = (s: string) => trimEnd(trimStart(s));

export function countBody(body: string): Counts {
  const text = countableText(body);
  return { words: words(text), chars: chars(text) };
}

function lines(s: string): string[] {
  if (s === '') return [];
  const out = s.split('\n');
  if (out[out.length - 1] === '') out.pop();
  return out;
}

export function countableText(body: string): string {
  body = stripSpans(body);
  let out = '';
  let fence: [string, number] | null = null;
  let prevPara = false;
  for (const raw of lines(body)) {
    let line = raw.replace(/\r+$/, '');
    if (fence) {
      const m = fenceMarker(line);
      if (m && m[0] === fence[0] && m[1] >= fence[1] && m[2] === '') fence = null;
      else out += line + '\n';
      continue;
    }
    const open = fenceMarker(line);
    if (open) {
      fence = [open[0], open[1]];
      prevPara = false;
      continue;
    }
    line = stripContainers(line);
    const trimmed = trim(line);
    if (trimmed === '' || isBreak(trimmed) || isLinkDefinition(trimmed)) {
      prevPara = false;
      continue;
    }
    if (prevPara && isSetextUnderline(trimmed)) {
      prevPara = false;
      continue;
    }
    const [atx, heading] = stripAtx(line);
    const text: string[] = [];
    inline(stripFootnoteDefinition(atx), text);
    out += text.join('') + '\n';
    prevPara = !heading;
  }
  return out;
}

function isAscii(s: string): boolean {
  for (let i = 0; i < s.length; i++) if (s.charCodeAt(i) >= 0x80) return false;
  return true;
}

const isAsciiWsCode = (c: number) => c === 0x20 || (c >= 0x09 && c <= 0x0d);
const isAsciiAlnumCode = (c: number) => (c >= 0x30 && c <= 0x39) || (c >= 0x41 && c <= 0x5a) || (c >= 0x61 && c <= 0x7a);

function words(text: string): number {
  if (isAscii(text)) {
    let n = 0;
    let hasAlnum = false;
    for (let i = 0; i < text.length; i++) {
      const c = text.charCodeAt(i);
      if (isAsciiWsCode(c)) {
        if (hasAlnum) {
          n++;
          hasAlnum = false;
        }
      } else if (isAsciiAlnumCode(c)) {
        hasAlnum = true;
      }
    }
    return hasAlnum ? n + 1 : n;
  }
  let n = 0;
  for (const token of text.split(/[\p{White_Space}—–…]/u)) {
    let hasAlnum = false;
    for (const c of token) {
      if (isCjk(c)) {
        n += 1 + (hasAlnum ? 1 : 0);
        hasAlnum = false;
      } else if (isAlnum(c)) hasAlnum = true;
    }
    if (hasAlnum) n++;
  }
  return n;
}

const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' });

function chars(text: string): number {
  if (isAscii(text)) {
    let n = 0;
    for (let i = 0; i < text.length; i++) if (!isAsciiWsCode(text.charCodeAt(i))) n++;
    return n;
  }
  let n = 0;
  for (const { segment } of graphemes.segment(text)) if (![...segment].every((c) => isWs(c) || isNoncharacter(c))) n++;
  return n;
}

const isNoncharacter = (c: string) => {
  const u = c.codePointAt(0)!;
  return u >= 0xfdd0 && u <= 0xfdef;
};

export function isCjk(c: string): boolean {
  const u = c.codePointAt(0)!;
  return (
    u === 0x3005 ||
    u === 0x3007 ||
    (u >= 0x3040 && u <= 0x30ff) ||
    (u >= 0x31f0 && u <= 0x31ff) ||
    (u >= 0x3400 && u <= 0x4dbf) ||
    (u >= 0x4e00 && u <= 0x9fff) ||
    (u >= 0xf900 && u <= 0xfaff) ||
    (u >= 0xff66 && u <= 0xff9f) ||
    (u >= 0x20000 && u <= 0x3134f)
  );
}

function stripSpans(body: string): string {
  const hasCritic = body.includes('{');
  let nextComment = body.indexOf('<!--');
  if (!hasCritic && nextComment < 0) return body;
  const spans = hasCritic ? scanDialect(body).critic : [];
  if (!spans.length && nextComment < 0) return body;
  let nextClose = nextComment >= 0 ? body.indexOf('-->', nextComment + 4) : -1;
  let out = '';
  let i = 0;
  let k = 0;
  while (i < body.length) {
    if (k < spans.length && spans[k].from === i) {
      const sp = spans[k++];
      if (sp.kind === 'insert' || sp.kind === 'highlight') out += body.slice(sp.innerFrom, sp.innerTo);
      else if (sp.kind === 'substitute') out += sp.arrow === undefined ? '' : body.slice(sp.arrow + 2, sp.innerTo);
      i = sp.to;
      continue;
    }
    const stop = k < spans.length ? spans[k].from : body.length;
    if (nextComment >= 0 && nextComment < i) nextComment = body.indexOf('<!--', i);
    if (nextComment >= 0 && nextComment < stop) {
      if (nextClose >= 0 && nextClose < nextComment + 4) nextClose = body.indexOf('-->', nextComment + 4);
      if (nextClose >= 0 && nextClose + 3 <= stop) {
        if (nextComment > i) out += body.slice(i, nextComment);
        i = nextClose + 3;
        continue;
      }
      out += body.slice(i, nextComment + 4);
      i = nextComment + 4;
      continue;
    }
    out += body.slice(i, stop);
    i = stop;
  }
  return out;
}

function indent3(line: string): string | null {
  const spaces = line.length - line.replace(/^ +/, '').length;
  return spaces <= 3 ? line.slice(spaces) : null;
}

function fenceMarker(line: string): [string, number, string] | null {
  const s = indent3(line);
  if (s === null || (s[0] !== '`' && s[0] !== '~')) return null;
  const c = s[0];
  let n = 0;
  while (s[n] === c) n++;
  return n >= 3 ? [c, n, trim(s.slice(n))] : null;
}

function stripContainers(line: string): string {
  for (;;) {
    const s = indent3(line);
    if (s === null) return line;
    if (s.startsWith('>')) {
      const rest = s.slice(1);
      line = rest.startsWith(' ') ? rest.slice(1) : rest;
      continue;
    }
    const rest = listMarker(s);
    if (rest !== null) {
      line = stripTask(rest);
      continue;
    }
    return line;
  }
}

function listMarker(s: string): string | null {
  if (isBreak(trim(s))) return null;
  const digits = s.length - s.replace(/^[0-9]+/, '').length;
  let marker: number;
  if (s[0] === '-' || s[0] === '*' || s[0] === '+') marker = 1;
  else if (digits >= 1 && digits <= 9 && (s[digits] === '.' || s[digits] === ')')) marker = digits + 1;
  else return null;
  const rest = s.slice(marker);
  if (rest === '') return rest;
  return rest[0] === ' ' || rest[0] === '\t' ? rest.slice(1) : null;
}

function stripTask(s: string): string {
  for (const box of ['[ ] ', '[x] ', '[X] ']) if (s.startsWith(box)) return s.slice(box.length);
  return s;
}

function isBreak(s: string): boolean {
  const c = s[0];
  if (c !== '*' && c !== '-' && c !== '_') return false;
  const cs = [...s];
  return cs.every((x) => x === c || x === ' ' || x === '\t') && cs.filter((x) => x === c).length >= 3;
}

function isSetextUnderline(s: string): boolean {
  s = trimEnd(s);
  return s !== '' && (/^=+$/.test(s) || /^-+$/.test(s));
}

function isLinkDefinition(s: string): boolean {
  if (!s.startsWith('[') || s.startsWith('[^')) return false;
  const i = s.indexOf(']:');
  return i >= 0 && !/[[\]]/.test(s.slice(1, i));
}

function stripAtx(line: string): [string, boolean] {
  const s = indent3(line);
  if (s === null) return [line, false];
  const level = s.length - s.replace(/^#+/, '').length;
  let rest = s.slice(level);
  if (level < 1 || level > 6 || !(rest === '' || rest[0] === ' ' || rest[0] === '\t')) return [line, false];
  rest = trim(rest);
  const closed = rest.replace(/#+$/, '');
  if (closed === '' || closed.endsWith(' ') || closed.endsWith('\t')) rest = trimEnd(closed);
  return [rest, true];
}

function stripFootnoteDefinition(line: string): string {
  const s = trimStart(line);
  if (s.startsWith('[^')) {
    const i = s.indexOf(']:');
    if (i >= 0) return trimStart(s.slice(i + 2));
  }
  return line;
}

const INLINE_SPECIAL = /[\\`![<*_~{]/;

function inline(s: string, out: string[]): void {
  if (!INLINE_SPECIAL.test(s)) {
    out.push(s);
    return;
  }
  const c = [...s];
  let i = 0;
  while (i < c.length) {
    const ch = c[i];
    if (ch === '\\') {
      const n = c[i + 1];
      if (n !== undefined && isAsciiPunct(n)) out.push(n);
      else if (n !== undefined) out.push('\\', n);
      i += 2;
    } else if (ch === '`') {
      const n = run(c, i, '`');
      const end = findRun(c, i + n, '`', n);
      if (end !== null) {
        out.push(...c.slice(i + n, end));
        i = end + n;
      } else {
        out.push(...c.slice(i, i + n));
        i += n;
      }
    } else if (ch === '!' && c[i + 1] === '[') {
      const l = link(c, i + 1);
      if (l) i = l[1];
      else {
        out.push('!');
        i += 1;
      }
    } else if (ch === '[' && c[i + 1] === '^') {
      const end = closeBracket(c, i);
      if (end !== null) i = end + 1;
      else {
        out.push('[');
        i += 1;
      }
    } else if (ch === '[') {
      const l = link(c, i);
      if (l) {
        inline(c.slice(l[0][0], l[0][1]).join(''), out);
        i = l[1];
      } else {
        out.push('[');
        i += 1;
      }
    } else if (ch === '<') {
      const end = tagEnd(c, i);
      if (end !== null) i = end;
      else {
        out.push('<');
        i += 1;
      }
    } else if (ch === '{') {
      const joined = c.slice(i).join('');
      const sp = parseFuriganaAt(joined, 0);
      if (sp) {
        out.push(sp.base);
        i += [...joined.slice(0, sp.to)].length;
      } else {
        out.push('{');
        i += 1;
      }
    } else if (ch === '*' || ch === '_' || ch === '~') {
      const n = run(c, i, ch);
      if (!isDelimiter(ch, n, c[i - 1], c[i + n])) out.push(...c.slice(i, i + n));
      i += n;
    } else {
      out.push(ch);
      i += 1;
    }
  }
}

function run(c: string[], i: number, ch: string): number {
  let n = 0;
  while (c[i + n] === ch) n++;
  return n;
}

function findRun(c: string[], from: number, ch: string, n: number): number | null {
  let i = from;
  while (i < c.length) {
    if (c[i] === ch) {
      const len = run(c, i, ch);
      if (len === n) return i;
      i += len;
    } else i += 1;
  }
  return null;
}

function isDelimiter(ch: string, n: number, before: string | undefined, after: string | undefined): boolean {
  const solid = (x: string | undefined) => x !== undefined && !isWs(x);
  if (!solid(before) && !solid(after)) return false;
  if (ch === '_') return !(isAlnum(before) && isAlnum(after));
  if (ch === '~') return n <= 2;
  return true;
}

function closeMatching(c: string[], open: number, o: string, cl: string): number | null {
  let depth = 0;
  for (let i = open; i < c.length; i++) {
    if (c[i] === '\\') i += 1;
    else if (c[i] === o) depth += 1;
    else if (c[i] === cl) {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return null;
}
const closeBracket = (c: string[], open: number) => closeMatching(c, open, '[', ']');
const closeParen = (c: string[], open: number) => closeMatching(c, open, '(', ')');

function link(c: string[], open: number): [[number, number], number] | null {
  const close = closeBracket(c, open);
  if (close === null) return null;
  const text: [number, number] = [open + 1, close];
  const next = c[close + 1];
  const end = next === '(' ? closeParen(c, close + 1) : next === '[' ? closeBracket(c, close + 1) : null;
  return end === null ? null : [text, end + 1];
}

function tagEnd(c: string[], open: number): number | null {
  const first = c[open + 1];
  if (first === undefined || !(isAsciiAlpha(first) || first === '/')) return null;
  for (let i = open + 1; i < c.length; i++) {
    if (c[i] === '>') return i + 1;
    if (c[i] === '<') return null;
  }
  return null;
}
