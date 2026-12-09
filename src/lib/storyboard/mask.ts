export type Newline = 'lf' | 'cr_lf';

export interface RawLine {
  text: string;
  eol: string;
  from: number;
  to: number;
}

export interface MaskInfo {
  masked: Uint8Array;
  protectedSpans: [number, number, boolean][];
  unterminatedComment: number | null;
}

export function trimAsciiWs(s: string): string {
  let start = 0;
  let end = s.length;
  while (start < end && (s.charCodeAt(start) === 32 || s.charCodeAt(start) === 9)) start++;
  while (end > start && (s.charCodeAt(end - 1) === 32 || s.charCodeAt(end - 1) === 9)) end--;
  return s.slice(start, end);
}

export function trimStartAsciiWs(s: string): string {
  let start = 0;
  while (start < s.length && (s.charCodeAt(start) === 32 || s.charCodeAt(start) === 9)) start++;
  return s.slice(start);
}

export function trimEndAsciiWs(s: string): string {
  let end = s.length;
  while (end > 0 && (s.charCodeAt(end - 1) === 32 || s.charCodeAt(end - 1) === 9)) end--;
  return s.slice(0, end);
}

export function splitLines(src: string, base: number): RawLine[] {
  const out: RawLine[] = [];
  let pos = 0;
  while (pos < src.length) {
    const nl = src.indexOf('\n', pos);
    const end = nl === -1 ? src.length : nl + 1;
    const chunk = src.slice(pos, end);
    let text = chunk;
    let eol = '';
    if (chunk.endsWith('\r\n')) {
      text = chunk.slice(0, -2);
      eol = '\r\n';
    } else if (chunk.endsWith('\n')) {
      text = chunk.slice(0, -1);
      eol = '\n';
    }
    out.push({ text, eol, from: base + pos, to: base + end });
    pos = end;
  }
  return out;
}

export function detectNewline(src: string): Newline {
  const idx = src.indexOf('\n');
  return idx > 0 && src.charCodeAt(idx - 1) === 13 ? 'cr_lf' : 'lf';
}

function countCharRun(s: string, start: number, code: number): number {
  let n = 0;
  while (start + n < s.length && s.charCodeAt(start + n) === code) n++;
  return n;
}

function maskFences(lines: RawLine[], base: number, masked: Uint8Array, fenced: Uint8Array): void {
  let fence: [number, number] | null = null;
  for (const line of lines) {
    const lead = countCharRun(line.text, 0, 32);
    const rest = line.text.slice(lead);
    const relFrom = line.from - base;
    const relTo = line.to - base;
    if (fence === null) {
      const opener =
        lead <= 3
          ? countCharRun(rest, 0, 96) >= 3
            ? 96
            : countCharRun(rest, 0, 126) >= 3
              ? 126
              : null
          : null;
      if (opener !== null) {
        fence = [opener, countCharRun(rest, 0, opener)];
        masked.fill(1, relFrom, relTo);
        fenced.fill(1, relFrom, relTo);
      }
      continue;
    }
    const [fc, fn] = fence;
    const r = countCharRun(rest, 0, fc);
    if (lead <= 3 && r >= fn && trimAsciiWs(rest.slice(r)).length === 0) fence = null;
    masked.fill(1, relFrom, relTo);
    fenced.fill(1, relFrom, relTo);
  }
}

function skipInlineCode(src: string, fenced: Uint8Array, start: number): number {
  const len = src.length;
  const n = countCharRun(src, start, 96);
  let j = start + n;
  while (j < len && !fenced[j]) {
    if (src.charCodeAt(j) === 10 && isBlankBreak(src, j)) break;
    if (src.charCodeAt(j) === 96) {
      const m = countCharRun(src, j, 96);
      if (m === n) return j + m;
      j += m;
    } else {
      j++;
    }
  }
  return start + n;
}

function isBlankBreak(src: string, j: number): boolean {
  const next = src.charCodeAt(j + 1);
  return next === 10 || (next === 13 && src.charCodeAt(j + 2) === 10);
}

const CRITIC_FORMS: readonly [string, string][] = [
  ['{++', '++}'],
  ['{--', '--}'],
  ['{~~', '~~}'],
  ['{==', '==}'],
  ['{>>', '<<}'],
];

function matchCritic(src: string, start: number): number | null {
  for (const [open, close] of CRITIC_FORMS) {
    if (!src.startsWith(open, start)) continue;
    const bodyStart = start + open.length;
    const closeIdx = src.indexOf(close, bodyStart);
    if (closeIdx === -1) return null;
    if (open === '{~~' && !src.slice(bodyStart, closeIdx).includes('~>')) return null;
    return closeIdx + close.length;
  }
  return null;
}

export function buildMask(src: string, lines: RawLine[], base: number): MaskInfo {
  const len = src.length;
  const masked = new Uint8Array(len);
  const fenced = new Uint8Array(len);
  maskFences(lines, base, masked, fenced);

  const protectedSpans: [number, number, boolean][] = [];
  let unterminatedComment: number | null = null;
  let i = 0;

  while (i < len) {
    if (fenced[i]) {
      i++;
      continue;
    }
    if (src.charCodeAt(i) === 96) {
      i = skipInlineCode(src, fenced, i);
      continue;
    }
    if (src.startsWith('<!--', i)) {
      const endIdx = src.indexOf('-->', i + 4);
      if (endIdx === -1) {
        unterminatedComment = base + i;
        masked.fill(1, i, len);
        break;
      }
      const end = endIdx + 3;
      masked.fill(1, i, end);
      if (src.slice(i, end).includes('\n')) protectedSpans.push([base + i, base + end, false]);
      i = end;
      continue;
    }
    const criticEnd = matchCritic(src, i);
    if (criticEnd !== null) {
      masked.fill(1, i, criticEnd);
      protectedSpans.push([base + i, base + criticEnd, true]);
      i = criticEnd;
      continue;
    }
    i++;
  }

  return { masked, protectedSpans, unterminatedComment };
}

export function hasGitConflictMarkers(lines: RawLine[], masked: Uint8Array, base: number): boolean {
  let sawStart = false;
  let sawMid = false;
  for (const line of lines) {
    const rel = line.from - base;
    if (rel < masked.length && masked[rel]) continue;
    if (line.text.startsWith('<<<<<<<')) sawStart = true;
    else if (sawStart && line.text.startsWith('=======')) sawMid = true;
    else if (sawMid && line.text.startsWith('>>>>>>>')) return true;
  }
  return false;
}
