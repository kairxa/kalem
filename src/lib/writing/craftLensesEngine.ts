import type { EditorView } from '@codemirror/view';
import type { LensConfig, LensScanResult } from '../editor/extensions/lens';
import { STEM_EXCEPTIONS, STOPWORDS } from './craftLensesData';
import {
  collectExcludedSpans,
  collectSliceDialogue,
  docHasAnyDialogue,
  maskSlice,
  MAX_LENS_MARKS,
  MAX_PAD_CHARS,
  mergeCharSpans,
  scanDialogueLens,
  scanParagraphDialogue,
  WORD_CHAR_RE,
  type CharSpan,
} from './craftLensesDialogue';

export { docHasAnyDialogue, scanParagraphDialogue };

const MAX_TOKEN_LEN = 128;
const REPEAT_WINDOW_WORDS = 25;
const LETTER_RE = /\p{L}/u;

interface Token {
  raw: string;
  fold: string;
  from: number;
  to: number;
  hasHyphen: boolean;
}

interface TrieNode {
  next: Map<string, TrieNode>;
  terminal: boolean;
}

interface CompiledWordMatcher {
  root: TrieNode;
  size: number;
}

function foldToken(raw: string): string {
  return raw.normalize('NFKC').toLowerCase().replace(/\u0307/g, '');
}

function isTokenConnector(c: string): boolean {
  return c === '-' || c === '\'' || c === '\u2019';
}

function isWordOrComb(c: string): boolean {
  return WORD_CHAR_RE.test(c) || (c >= '\u0300' && c <= '\u036f');
}

function scanTokenEnd(src: string, start: number): { end: number; hasHyphen: boolean; oversized: boolean } {
  const n = src.length;
  let i = start + 1;
  let hasHyphen = false;
  while (i < n) {
    const c = src[i];
    if (isWordOrComb(c)) {
      i++;
    } else if (isTokenConnector(c) && i + 1 < n && WORD_CHAR_RE.test(src[i + 1])) {
      if (c === '-') hasHyphen = true;
      i++;
    } else {
      break;
    }
    if (i - start > MAX_TOKEN_LEN) {
      while (i < n && (isWordOrComb(src[i]) || isTokenConnector(src[i]))) i++;
      return { end: i, hasHyphen, oversized: true };
    }
  }
  return { end: i, hasHyphen, oversized: false };
}

function tokenizeSlice(src: string, baseOffset: number): Token[] {
  const out: Token[] = [];
  let i = 0;
  while (i < src.length) {
    if (!WORD_CHAR_RE.test(src[i])) {
      i++;
      continue;
    }
    const { end, hasHyphen, oversized } = scanTokenEnd(src, i);
    if (!oversized) {
      const raw = src.slice(i, end);
      out.push({ raw, fold: foldToken(raw), from: baseOffset + i, to: baseOffset + end, hasHyphen });
    }
    i = end;
  }
  return out;
}

export function isIndonesianReduplication(fold: string): boolean {
  const idx = fold.indexOf('-');
  if (idx <= 0 || idx === fold.length - 1) return false;
  const left = fold.slice(0, idx);
  const right = fold.slice(idx + 1);
  if (left.length < 2 || right.length < 2) return false;
  if (left === right) return true;
  if (left.length > right.length && left.endsWith(right) && right.length >= 3) return true;
  if (right.length > left.length && (right.startsWith(left) || right.endsWith(left)) && left.length >= 3) return true;
  return left.length >= 4 && right.length >= 5 && left.length - 1 >= 3 && right.endsWith(left.slice(1));
}

export function normalizeRepeatStem(fold: string): string {
  if (fold.length < 5 || STEM_EXCEPTIONS.has(fold)) return fold;
  for (const suf of ['nya', 'lah', 'kah', 'ku', 'mu']) {
    if (fold.endsWith(suf) && fold.length - suf.length >= 4) {
      const stem = fold.slice(0, -suf.length);
      if (!STEM_EXCEPTIONS.has(stem)) return stem;
    }
  }
  for (const suf of ['ing', 'es', 'ed', 's']) {
    if (fold.endsWith(suf) && fold.length - suf.length >= 4 && !(suf === 's' && fold.endsWith('ss'))) {
      return fold.slice(0, -suf.length);
    }
  }
  return fold;
}

function isInsideSpans(from: number, to: number, spans: readonly CharSpan[]): boolean {
  let lo = 0;
  let hi = spans.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >>> 1;
    const s = spans[mid];
    if (to <= s.from) hi = mid - 1;
    else if (from >= s.to) lo = mid + 1;
    else return true;
  }
  return false;
}

function repeatStemFor(tok: Token, codexSet: ReadonlySet<string>): string | null {
  if (tok.fold.length < 4 || !LETTER_RE.test(tok.fold)) return null;
  if (tok.hasHyphen && isIndonesianReduplication(tok.fold)) return null;
  if (STOPWORDS.has(tok.fold) || codexSet.has(tok.fold)) return null;
  const stem = normalizeRepeatStem(tok.fold);
  return STOPWORDS.has(stem) || codexSet.has(stem) ? null : stem;
}

function scanRepeatsSlice(
  tokens: readonly Token[],
  dialogue: readonly CharSpan[],
  codexSet: ReadonlySet<string>,
  visFrom: number,
  visTo: number,
  marks: CharSpan[],
): void {
  const lastSeen = new Map<string, { idx: number; from: number; to: number }>();
  let narrIdx = 0;
  for (const tok of tokens) {
    if (marks.length >= MAX_LENS_MARKS * 2) return;
    if (isInsideSpans(tok.from, tok.to, dialogue)) continue;
    narrIdx++;
    const stem = repeatStemFor(tok, codexSet);
    if (!stem) continue;
    const prev = lastSeen.get(stem);
    if (prev && narrIdx - prev.idx > 1 && narrIdx - prev.idx <= REPEAT_WINDOW_WORDS) {
      if (prev.to > visFrom && prev.from < visTo) marks.push({ from: prev.from, to: prev.to });
      if (tok.to > visFrom && tok.from < visTo) marks.push({ from: tok.from, to: tok.to });
    }
    lastSeen.set(stem, { idx: narrIdx, from: tok.from, to: tok.to });
  }
}

function scanRepeatsLens(view: EditorView, codexWords: readonly string[]): LensScanResult {
  const doc = view.state.doc;
  const codexSet = new Set(codexWords);
  const marks: CharSpan[] = [];
  for (const vis of view.visibleRanges) {
    const sliceFrom = Math.max(0, vis.from - MAX_PAD_CHARS);
    const sliceTo = Math.min(doc.length, vis.to + MAX_PAD_CHARS);
    const sliceText = doc.sliceString(sliceFrom, sliceTo);
    const masked = maskSlice(sliceText, sliceFrom, collectExcludedSpans(view, sliceFrom, sliceTo, sliceText));
    const dialogue = collectSliceDialogue(doc, masked, sliceFrom, sliceTo);
    scanRepeatsSlice(tokenizeSlice(masked, sliceFrom), dialogue, codexSet, vis.from, vis.to, marks);
  }
  const merged = mergeCharSpans(marks).slice(0, MAX_LENS_MARKS);
  return { spans: merged.map((s) => ({ from: s.from, to: s.to, kind: 'mark' })) };
}

const matcherCache = new WeakMap<readonly string[], CompiledWordMatcher>();

export function compileWordMatcher(words: readonly string[]): CompiledWordMatcher {
  const cached = matcherCache.get(words);
  if (cached) return cached;
  const root: TrieNode = { next: new Map(), terminal: false };
  let size = 0;
  for (const phrase of words) {
    const toks = tokenizeSlice(phrase, 0).map((t) => t.fold);
    if (toks.length === 0) continue;
    let node = root;
    for (const tok of toks) {
      let child = node.next.get(tok);
      if (!child) {
        child = { next: new Map(), terminal: false };
        node.next.set(tok, child);
      }
      node = child;
    }
    if (!node.terminal) {
      node.terminal = true;
      size++;
    }
  }
  const compiled: CompiledWordMatcher = { root, size };
  matcherCache.set(words, compiled);
  return compiled;
}

function isSimpleWsGap(text: string, from: number, to: number): boolean {
  if (to <= from) return false;
  for (let p = from; p < to; p++) {
    const c = text.charCodeAt(p);
    if (c !== 32 && c !== 9) return false;
  }
  return true;
}

export function scanWordsInSlice(
  maskedText: string,
  baseOffset: number,
  matcher: CompiledWordMatcher,
  visFrom: number,
  visTo: number,
): CharSpan[] {
  if (matcher.size === 0) return [];
  const tokens = tokenizeSlice(maskedText, baseOffset);
  if (tokens.length === 0) return [];
  const wsGap = new Uint8Array(tokens.length);
  for (let i = 0; i + 1 < tokens.length; i++) {
    if (isSimpleWsGap(maskedText, tokens[i].to - baseOffset, tokens[i + 1].from - baseOffset)) {
      wsGap[i] = 1;
    }
  }
  const hits: CharSpan[] = [];
  for (let i = 0; i < tokens.length && hits.length < MAX_LENS_MARKS * 2; i++) {
    const first = matcher.root.next.get(tokens[i].fold);
    if (!first) continue;
    let node: TrieNode = first;
    let bestEnd = node.terminal ? i : -1;
    let k = i;
    while (wsGap[k] === 1 && k + 1 < tokens.length) {
      const child: TrieNode | undefined = node.next.get(tokens[k + 1].fold);
      if (!child) break;
      node = child;
      k++;
      if (node.terminal) bestEnd = k;
    }
    if (bestEnd >= i) {
      const from = tokens[i].from;
      const to = tokens[bestEnd].to;
      if (to > visFrom && from < visTo) hits.push({ from, to });
    }
  }
  return mergeCharSpans(hits).slice(0, MAX_LENS_MARKS);
}

function scanWordsLens(view: EditorView, words: readonly string[]): LensScanResult {
  if (words.length === 0) return { spans: [] };
  const matcher = compileWordMatcher(words);
  const doc = view.state.doc;
  const all: CharSpan[] = [];
  for (const vis of view.visibleRanges) {
    if (all.length >= MAX_LENS_MARKS) break;
    const sliceFrom = Math.max(0, vis.from - 256);
    const sliceTo = Math.min(doc.length, vis.to + 256);
    const sliceText = doc.sliceString(sliceFrom, sliceTo);
    const masked = maskSlice(sliceText, sliceFrom, collectExcludedSpans(view, sliceFrom, sliceTo, sliceText));
    for (const h of scanWordsInSlice(masked, sliceFrom, matcher, vis.from, vis.to)) {
      all.push(h);
      if (all.length >= MAX_LENS_MARKS) break;
    }
  }
  return { spans: mergeCharSpans(all).slice(0, MAX_LENS_MARKS).map((s) => ({ from: s.from, to: s.to, kind: 'mark' })) };
}

export function scanCraftLens(view: EditorView, config: LensConfig): LensScanResult {
  if (config.id === 'dialogue') return scanDialogueLens(view, config.dialogueInvert);
  if (config.id === 'repeats') return scanRepeatsLens(view, config.codexWords);
  if (config.id === 'words') return scanWordsLens(view, config.words);
  return { spans: [] };
}

export function tokenizeCodexNames(
  entries: readonly { title: string; aliases: readonly { text: string; disabled: boolean }[] }[],
): string[] {
  const set = new Set<string>();
  const add = (text: string) => {
    for (const tok of tokenizeSlice(text, 0)) {
      if (tok.fold.length >= 2) {
        set.add(tok.fold);
        set.add(normalizeRepeatStem(tok.fold));
      }
    }
  };
  for (const e of entries) {
    add(e.title);
    for (const a of e.aliases) {
      if (!a.disabled) add(a.text);
    }
  }
  return [...set];
}
