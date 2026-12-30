import { syntaxTree } from '@codemirror/language';
import type { Text } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { LensScanResult, LensSpan } from '../editor/extensions/lens';

export const MAX_PAD_CHARS = 4_096;
export const MAX_LENS_MARKS = 2_000;
const MAX_EMPTY_CHECK_CHARS = 250_000;

export interface CharSpan {
  from: number;
  to: number;
}

interface ParagraphDialogue {
  spans: CharSpan[];
  unclosedOpen: { from: number; close: string } | null;
  startsWithOpenQuote: boolean;
}

export const WORD_CHAR_RE = /[\p{L}\p{N}]/u;

const CRITIC_SPECS = [
  { c1: 62, c2: 62, close: '<<}', sub: false },
  { c1: 45, c2: 45, close: '--}', sub: false },
  { c1: 126, c2: 126, close: '~~}', sub: true },
] as const;

const EXCLUDED_SYNTAX_NODES = new Set([
  'InlineCode',
  'FencedCode',
  'CodeBlock',
  'URL',
  'LinkTitle',
  'FootnoteMark',
  'FootnoteLabel',
  'HeaderMark',
  'QuoteMark',
  'EmphasisMark',
  'StrikethroughMark',
  'CriticComment',
  'CriticDelete',
  'FuriganaMark',
  'FuriganaReading',
]);

const QUOTE_PAIRS: readonly { open: string; close: string; single?: boolean }[] = [
  { open: '\u201c', close: '\u201d' },
  { open: '"', close: '"' },
  { open: '\u2018', close: '\u2019', single: true },
  { open: '\u00ab', close: '\u00bb' },
  { open: '\u300c', close: '\u300d' },
  { open: '\u300e', close: '\u300f' },
];

export function mergeCharSpans(spans: CharSpan[]): CharSpan[] {
  if (spans.length <= 1) return spans;
  const sorted = [...spans].sort((a, b) => a.from - b.from || a.to - b.to);
  const out: CharSpan[] = [sorted[0]];
  for (let i = 1; i < sorted.length; i++) {
    const prev = out[out.length - 1];
    const cur = sorted[i];
    if (cur.from <= prev.to) prev.to = Math.max(prev.to, cur.to);
    else out.push({ from: cur.from, to: cur.to });
  }
  return out;
}

function criticKindAt(src: string, i: number): number {
  if (src.charCodeAt(i) !== 123 || i + 2 >= src.length) return -1;
  const c1 = src.charCodeAt(i + 1);
  const c2 = src.charCodeAt(i + 2);
  if (c1 === 62 && c2 === 62) return 0;
  if (c1 === 45 && c2 === 45) return 1;
  if (c1 === 126 && c2 === 126) return 2;
  return -1;
}

function findBounded(src: string, needle: string, from: number, to: number): number {
  const limit = to - needle.length;
  for (let p = from; p <= limit; p++) {
    if (src.startsWith(needle, p)) return p;
  }
  return -1;
}

function findCriticHiddenSpans(src: string, baseOffset: number): CharSpan[] {
  if (!src.includes('{')) return [];
  const out: CharSpan[] = [];
  const noCloseAfter = [-1, -1, -1];
  let i = 0;
  while (i < src.length) {
    const kind = criticKindAt(src, i);
    if (kind < 0) {
      i++;
      continue;
    }
    if (noCloseAfter[kind] !== -1 && i >= noCloseAfter[kind]) {
      i += 3;
      continue;
    }
    const spec = CRITIC_SPECS[kind];
    const closeIdx = src.indexOf(spec.close, i + 3);
    if (closeIdx < 0) {
      noCloseAfter[kind] = i;
      i += 3;
      continue;
    }
    if (spec.sub) {
      const sep = findBounded(src, '~>', i + 3, closeIdx);
      if (sep >= 0) {
        out.push({ from: baseOffset + i, to: baseOffset + sep + 2 });
        out.push({ from: baseOffset + closeIdx, to: baseOffset + closeIdx + 3 });
      }
    } else {
      out.push({ from: baseOffset + i, to: baseOffset + closeIdx + 3 });
    }
    i = closeIdx + 3;
  }
  return out;
}

export function collectExcludedSpans(view: EditorView, from: number, to: number, sliceText: string): CharSpan[] {
  const spans = findCriticHiddenSpans(sliceText, from);
  syntaxTree(view.state).iterate({
    from,
    to,
    enter: (node) => {
      if (EXCLUDED_SYNTAX_NODES.has(node.name)) {
        spans.push({ from: Math.max(from, node.from), to: Math.min(to, node.to) });
        return false;
      }
      if (node.name === 'ListMark' && node.node.parent?.parent?.name === 'BulletList') {
        spans.push({ from: Math.max(from, node.from), to: Math.min(to, node.to) });
        return false;
      }
      return undefined;
    },
  });
  return mergeCharSpans(spans);
}

export function maskSlice(text: string, baseOffset: number, excluded: readonly CharSpan[]): string {
  if (excluded.length === 0) return text;
  let out = '';
  let cursor = 0;
  for (const ex of excluded) {
    const relFrom = Math.max(0, ex.from - baseOffset);
    const relTo = Math.min(text.length, ex.to - baseOffset);
    if (relTo <= cursor || relFrom >= text.length) continue;
    const start = Math.max(cursor, relFrom);
    if (start > cursor) out += text.slice(cursor, start);
    out += ' '.repeat(relTo - start);
    cursor = relTo;
  }
  return cursor < text.length ? out + text.slice(cursor) : out;
}

function isSingleQuoteApostrophe(text: string, idx: number, isOpen: boolean): boolean {
  const prev = idx > 0 ? text[idx - 1] : '';
  const next = idx + 1 < text.length ? text[idx + 1] : '';
  if (isOpen) {
    return (!!prev && WORD_CHAR_RE.test(prev)) || !next || /\s/.test(next);
  }
  return !!prev && WORD_CHAR_RE.test(prev) && !!next && WORD_CHAR_RE.test(next);
}

function findQuoteClose(text: string, start: number, close: string, single: boolean): number {
  for (let j = start; j < text.length; j++) {
    if (text[j] !== close) continue;
    if (single && isSingleQuoteApostrophe(text, j, false)) continue;
    return j;
  }
  return -1;
}

export function scanParagraphDialogue(text: string, baseOffset: number): ParagraphDialogue {
  const spans: CharSpan[] = [];
  let unclosedOpen: { from: number; close: string } | null = null;
  const trimmedStart = text.search(/\S/);
  const startsWithOpenQuote =
    trimmedStart >= 0 && QUOTE_PAIRS.some((q) => text[trimmedStart] === q.open);

  let i = 0;
  let noSingleCloseAfter = -1;
  while (i < text.length) {
    const pair = QUOTE_PAIRS.find((q) => q.open === text[i]);
    if (!pair) {
      i++;
      continue;
    }
    if (pair.single) {
      if (isSingleQuoteApostrophe(text, i, true)) {
        i++;
        continue;
      }
      if (noSingleCloseAfter !== -1 && i >= noSingleCloseAfter) {
        i++;
        continue;
      }
    }
    if (pair.open === '"' && i > 0 && WORD_CHAR_RE.test(text[i - 1])) {
      i++;
      continue;
    }
    const foundClose = findQuoteClose(text, i + 1, pair.close, Boolean(pair.single));
    if (foundClose >= 0) {
      if (foundClose > i + 1) spans.push({ from: baseOffset + i, to: baseOffset + foundClose + 1 });
      i = foundClose + 1;
    } else if (!pair.single) {
      unclosedOpen = { from: baseOffset + i, close: pair.close };
      break;
    } else {
      noSingleCloseAfter = i;
      i++;
    }
  }
  return { spans, unclosedOpen, startsWithOpenQuote };
}

const dialoguePresenceCache = new WeakMap<Text, boolean>();

function fenceMarker(line: string): string | null {
  const m = /^\s{0,3}(`{3,}|~{3,})/.exec(line);
  return m ? m[1] : null;
}

function maskPresenceText(src: string): string {
  const spans = findCriticHiddenSpans(src, 0);
  return maskSlice(src, 0, spans);
}

export function docHasAnyDialogue(doc: Text): boolean {
  const cached = dialoguePresenceCache.get(doc);
  if (cached !== undefined) return cached;
  const maxChars = Math.min(doc.length, MAX_EMPTY_CHECK_CHARS);
  const full = maskPresenceText(doc.sliceString(0, maxChars));
  let found = false;
  let prevUnclosed = false;
  let openFence: string | null = null;
  let lineStart = 0;
  while (lineStart <= full.length) {
    const nl = full.indexOf('\n', lineStart);
    const lineEnd = nl < 0 ? full.length : nl;
    const raw = full.slice(lineStart, lineEnd);
    const fm = fenceMarker(raw);
    if (fm) {
      if (!openFence) openFence = fm;
      else if (fm[0] === openFence[0] && fm.length >= openFence.length && raw.trim().length === fm.length) {
        openFence = null;
      }
      prevUnclosed = false;
    } else if (!openFence && raw.trim().length > 0) {
      const scanned = scanParagraphDialogue(raw, lineStart);
      if (scanned.spans.length > 0 || (prevUnclosed && scanned.startsWithOpenQuote)) {
        found = true;
        break;
      }
      prevUnclosed = scanned.unclosedOpen !== null;
    }
    if (nl < 0) break;
    lineStart = nl + 1;
  }
  dialoguePresenceCache.set(doc, found);
  return found;
}

function appendDialogueDims(
  out: LensSpan[],
  merged: readonly CharSpan[],
  lineFrom: number,
  lineTo: number,
  visFrom: number,
  visTo: number,
  invert: boolean,
): void {
  if (invert) {
    for (const s of merged) {
      if (out.length >= MAX_LENS_MARKS) return;
      const from = Math.max(visFrom, s.from);
      const to = Math.min(visTo, s.to);
      if (to > from) out.push({ from, to, kind: 'dim' });
    }
    return;
  }
  let cursor = Math.max(visFrom, lineFrom);
  const lineEnd = Math.min(visTo, lineTo);
  for (const s of merged) {
    if (out.length >= MAX_LENS_MARKS) return;
    const sFrom = Math.max(cursor, s.from);
    const sTo = Math.min(lineEnd, s.to);
    if (sFrom > cursor) out.push({ from: cursor, to: sFrom, kind: 'dim' });
    cursor = Math.max(cursor, sTo);
  }
  if (cursor < lineEnd && out.length < MAX_LENS_MARKS) {
    out.push({ from: cursor, to: lineEnd, kind: 'dim' });
  }
}

function parseVisibleDialogueLines(
  doc: Text,
  masked: string,
  sliceFrom: number,
  sliceTo: number,
): { from: number; to: number; res: ParagraphDialogue }[] {
  const startLn = doc.lineAt(sliceFrom).number;
  const endLn = doc.lineAt(sliceTo).number;
  const out: { from: number; to: number; res: ParagraphDialogue }[] = [];
  for (let ln = startLn; ln <= endLn; ln++) {
    const line = doc.line(ln);
    const lFrom = Math.max(line.from, sliceFrom);
    const lTo = Math.min(line.to, sliceTo);
    if (lTo > lFrom) {
      out.push({
        from: lFrom,
        to: lTo,
        res: scanParagraphDialogue(masked.slice(lFrom - sliceFrom, lTo - sliceFrom), lFrom),
      });
    }
  }
  return out;
}

export function collectSliceDialogue(doc: Text, masked: string, sliceFrom: number, sliceTo: number): CharSpan[] {
  const lines = parseVisibleDialogueLines(doc, masked, sliceFrom, sliceTo);
  const dialogueSpans: CharSpan[] = [];
  for (let i = 0; i < lines.length; i++) {
    for (const s of lines[i].res.spans) dialogueSpans.push(s);
    if (lines[i].res.unclosedOpen && lines[i + 1]?.res.startsWithOpenQuote) {
      dialogueSpans.push({ from: lines[i].res.unclosedOpen!.from, to: lines[i].to });
    }
  }
  return mergeCharSpans(dialogueSpans);
}

export function scanDialogueLens(view: EditorView, invert: boolean): LensScanResult {
  const doc = view.state.doc;
  if (!docHasAnyDialogue(doc)) return { spans: [], noDialogue: true };
  const out: LensSpan[] = [];
  for (const vis of view.visibleRanges) {
    if (out.length >= MAX_LENS_MARKS) break;
    const firstLine = doc.lineAt(vis.from);
    const lastLine = doc.lineAt(vis.to);
    let prevLn = firstLine.number;
    while (prevLn > 1) {
      const cand = doc.line(prevLn - 1);
      if (vis.from - cand.from > MAX_PAD_CHARS) break;
      prevLn--;
      if (cand.text.trim().length > 0) break;
    }
    let nextLn = lastLine.number;
    while (nextLn < doc.lines) {
      const cand = doc.line(nextLn + 1);
      if (cand.to - vis.to > MAX_PAD_CHARS) break;
      nextLn++;
      if (cand.text.trim().length > 0) break;
    }
    const sliceFrom = Math.max(doc.line(prevLn).from, vis.from - MAX_PAD_CHARS);
    const sliceTo = Math.min(doc.line(nextLn).to, vis.to + MAX_PAD_CHARS);
    const sliceText = doc.sliceString(sliceFrom, sliceTo);
    const masked = maskSlice(sliceText, sliceFrom, collectExcludedSpans(view, sliceFrom, sliceTo, sliceText));
    const lines = parseVisibleDialogueLines(doc, masked, sliceFrom, sliceTo);

    for (let idx = 0; idx < lines.length && out.length < MAX_LENS_MARKS; idx++) {
      const entry = lines[idx];
      if (entry.to <= vis.from || entry.from >= vis.to) continue;
      const spans = [...entry.res.spans];
      if (entry.res.unclosedOpen && lines[idx + 1]?.res.startsWithOpenQuote) {
        spans.push({ from: entry.res.unclosedOpen.from, to: entry.to });
      }
      appendDialogueDims(out, mergeCharSpans(spans), entry.from, entry.to, vis.from, vis.to, invert);
    }
  }
  return { spans: out, noDialogue: false };
}
