import type { PageBlock, ScriptLine, StoryboardDoc } from './ast';
import { stripToBase } from '../editor/dialect/furigana';
import type { SpreadLayout } from './engine';
import { trimAsciiWs, trimEndAsciiWs } from './mask';
import type { SheetMode } from '../ipc/types/SheetMode';

export type { SheetMode } from '../ipc/types/SheetMode';

const RE_ALNUM = /[\p{Alphabetic}\p{N}]/u;

function stripHtmlComments(input: string): string {
  let out = '';
  let rest = input;
  while (true) {
    const start = rest.indexOf('<!--');
    if (start === -1) return out + rest;
    out += rest.slice(0, start);
    const after = rest.slice(start + 4);
    const end = after.indexOf('-->');
    if (end === -1) return out;
    rest = after.slice(end + 3);
  }
}

function tryConsumeCritic(input: string, i: number): [string, number] | null {
  if (input.startsWith('{++', i)) {
    const end = input.indexOf('++}', i + 3);
    return end === -1 ? null : [input.slice(i + 3, end), end + 3];
  }
  if (input.startsWith('{--', i)) {
    const end = input.indexOf('--}', i + 3);
    return end === -1 ? null : ['', end + 3];
  }
  if (input.startsWith('{~~', i)) {
    const end = input.indexOf('~~}', i + 3);
    if (end === -1) return null;
    const inner = input.slice(i + 3, end);
    const arrow = inner.indexOf('~>');
    return arrow === -1 ? null : [inner.slice(arrow + 2), end + 3];
  }
  if (input.startsWith('{==', i)) {
    const end = input.indexOf('==}', i + 3);
    return end === -1 ? null : [input.slice(i + 3, end), end + 3];
  }
  if (input.startsWith('{>>', i)) {
    const end = input.indexOf('<<}', i + 3);
    return end === -1 ? null : ['', end + 3];
  }
  return null;
}

function resolveCriticInline(input: string): string {
  let out = '';
  let i = 0;
  while (i < input.length) {
    const hit = tryConsumeCritic(input, i);
    if (hit) {
      out += hit[0];
      i = hit[1];
    } else {
      out += input[i];
      i++;
    }
  }
  return out;
}

function stripFootnotes(input: string): string {
  let out = '';
  let i = 0;
  while (i < input.length) {
    if (input.startsWith('[^', i)) {
      const close = input.indexOf(']', i + 2);
      const id = close > i + 2 ? input.slice(i + 2, close) : '';
      if (id.length > 0 && input[close + 1] !== ':' && !/[ \t\n[]/.test(id)) {
        i = close + 1;
        continue;
      }
    }
    out += input[i];
    i++;
  }
  return out;
}

function tryConsumeLink(input: string, i: number): [string, number] | null {
  if (input.startsWith('[[', i)) {
    const close = input.indexOf(']]', i + 2);
    if (close === -1) return null;
    const inner = input.slice(i + 2, close);
    const pipe = inner.indexOf('|');
    return [pipe === -1 ? inner : inner.slice(pipe + 1), close + 2];
  }
  if (input[i] !== '[') return null;
  const closeBracket = input.indexOf('](', i + 1);
  if (closeBracket === -1) return null;
  const label = input.slice(i + 1, closeBracket);
  const closeParen = input.indexOf(')', closeBracket + 2);
  return closeParen !== -1 && !label.includes('\n') ? [label, closeParen + 1] : null;
}

function stripMarkdownLinks(input: string): string {
  let out = '';
  let i = 0;
  while (i < input.length) {
    const hit = tryConsumeLink(input, i);
    if (hit) {
      out += hit[0];
      i = hit[1];
    } else {
      out += input[i];
      i++;
    }
  }
  return out;
}

function findMatchingTicks(input: string, start: number, n: number): number {
  let j = start;
  while (j < input.length) {
    if (input.charCodeAt(j) !== 96) {
      j++;
      continue;
    }
    let m = 0;
    while (j + m < input.length && input.charCodeAt(j + m) === 96) m++;
    if (m === n) return j;
    j += m;
  }
  return -1;
}

function stripInlineCode(input: string): string {
  let out = '';
  let i = 0;
  while (i < input.length) {
    if (input.charCodeAt(i) === 96) {
      let n = 0;
      while (i + n < input.length && input.charCodeAt(i + n) === 96) n++;
      const found = findMatchingTicks(input, i + n, n);
      if (found !== -1) {
        out += input.slice(i + n, found);
        i = found + n;
        continue;
      }
    }
    out += input[i];
    i++;
  }
  return out;
}

function isAlnumAtEnd(s: string): boolean {
  if (s.length === 0) return false;
  const chars = [...s];
  return RE_ALNUM.test(chars[chars.length - 1]);
}

function isAlnumAtStart(s: string): boolean {
  if (s.length === 0) return false;
  const cp = s.codePointAt(0);
  return cp !== undefined && RE_ALNUM.test(String.fromCodePoint(cp));
}

function findClosingDelim(after: string, delim: string, requireWordEdge: boolean): number {
  let pos = 0;
  while (true) {
    const idx = after.indexOf(delim, pos);
    if (idx === -1) return -1;
    const nextPos = idx + delim.length;
    const nextOk = !requireWordEdge || !isAlnumAtStart(after.slice(nextPos));
    const prevCh = idx > 0 ? after[idx - 1] : '';
    if (idx > 0 && nextOk && prevCh !== ' ' && prevCh !== '\t' && prevCh !== '\n') return idx;
    pos = nextPos;
  }
}

function stripDelimPair(input: string, delim: string, requireWordEdge: boolean): string {
  let out = '';
  let i = 0;
  while (i < input.length) {
    const matched = input.startsWith(delim, i) && (!requireWordEdge || !isAlnumAtEnd(out));
    if (matched) {
      const after = input.slice(i + delim.length);
      const first = after[0] ?? '';
      const end =
        first !== ' ' && first !== '\t' && first !== '\n'
          ? findClosingDelim(after, delim, requireWordEdge)
          : -1;
      if (end > 0) {
        out += after.slice(0, end);
        i += delim.length + end + delim.length;
        continue;
      }
    }
    out += input[i];
    i++;
  }
  return out;
}

export function stripLetteringMarkup(input: string): string {
  let s = stripToBase(stripInlineCode(stripMarkdownLinks(stripFootnotes(resolveCriticInline(stripHtmlComments(input))))));
  s = stripDelimPair(s, '***', false);
  s = stripDelimPair(s, '___', true);
  s = stripDelimPair(s, '**', false);
  s = stripDelimPair(s, '__', true);
  s = stripDelimPair(s, '~~', false);
  s = stripDelimPair(s, '*', false);
  s = stripDelimPair(s, '_', true);
  return s
    .split('\n')
    .map((line) => {
      const t = trimEndAsciiWs(line);
      return trimAsciiWs(t.endsWith('\\') ? t.slice(0, -1) : t);
    })
    .join('\n');
}

export function formatLineForSheet(
  line: ScriptLine,
  mode: SheetMode,
  includeSfx = false,
): string | null {
  if (line.kind === 'blank' || line.kind === 'masked') return null;
  if (line.kind === 'beat') {
    if (mode !== 'full') return null;
    const clean = stripLetteringMarkup(line.text);
    const parts = [...line.cues.map((c) => `[${c}]`), ...(clean ? [clean] : [])];
    return parts.length > 0 ? parts.join(' ') : null;
  }
  const clean = stripLetteringMarkup(line.text);
  if (!clean) return null;
  if (mode === 'balloons') {
    if (line.kind === 'sfx') return includeSfx ? clean : null;
    return clean;
  }
  if (line.kind === 'caption') return `CAPTION: ${clean}`;
  if (line.kind === 'sfx') return `SFX: ${clean}`;
  const speaker = line.speaker ?? '';
  const sep = line.delimiter === '：' ? '：' : ': ';
  return line.modifier ? `${speaker} (${line.modifier})${sep}${clean}` : `${speaker}${sep}${clean}`;
}

export function formatPageSheet(block: PageBlock, mode: SheetMode, includeSfx = false): string {
  const lines: string[] = [];
  for (const p of block.panels) {
    for (const ln of p.lines) {
      const formatted = formatLineForSheet(ln, mode, includeSfx);
      if (formatted !== null) lines.push(formatted);
    }
  }
  return lines.join(mode === 'balloons' ? '\n\n' : '\n');
}

function buildBlockFolios(doc: StoryboardDoc, layout: SpreadLayout): [number, number][] {
  const blockFolios: [number, number][] = doc.blocks.map((_, i) => [i + 1, i + 1]);
  for (const row of layout.rows) {
    for (const slot of row.slots) {
      if (slot.kind === 'block' && slot.block_index < blockFolios.length) {
        blockFolios[slot.block_index] = [slot.folio_start, slot.folio_end];
      }
    }
  }
  return blockFolios;
}

function formatBalloonsSheet(doc: StoryboardDoc, includeSfx: boolean): string {
  const balloons: string[] = [];
  for (const block of doc.blocks) {
    if (block.kind === 'blank') continue;
    const page = formatPageSheet(block, 'balloons', includeSfx);
    if (page) balloons.push(page);
  }
  return balloons.join('\n\n');
}

export function formatSheet(
  doc: StoryboardDoc,
  layout: SpreadLayout,
  mode: SheetMode,
  includeSfx = false,
): string {
  if (mode === 'balloons') return formatBalloonsSheet(doc, includeSfx);

  const blockFolios = buildBlockFolios(doc, layout);
  const sections: string[] = [];

  for (const block of doc.blocks) {
    if (block.kind === 'blank') continue;
    const [f0, f1] = blockFolios[block.index] ?? [block.index + 1, block.index + 1];
    const folioLabel = f0 === f1 ? `PAGE ${f0}` : `PAGES ${f0}–${f1}`;
    const heading = block.label ? `${folioLabel} — ${block.label}` : folioLabel;

    const panelChunks: string[] = [];
    for (let pIdx = 0; pIdx < block.panels.length; pIdx++) {
      const outLines = block.panels[pIdx].lines
        .map((l) => formatLineForSheet(l, mode, includeSfx))
        .filter((s): s is string => s !== null);
      if (outLines.length > 0) panelChunks.push(`PANEL ${pIdx + 1}\n${outLines.join('\n')}`);
    }
    if (panelChunks.length > 0) sections.push(`${heading}\n${panelChunks.join('\n\n')}`);
  }

  return sections.join('\n\n');
}
