import { scanDialect } from '../editor/dialect/scan';
import { chooseRubySpoken, parseFuriganaAt } from '../editor/dialect/furigana';

export interface SpokenChunk {
  text: string;
  from: number;
  to: number;
  sceneId?: string;
  blockIndex?: number;
}

const MAX_CHUNK_CHARS = 280;

const ABBREVIATIONS = new Set([
  'mr.',
  'mrs.',
  'ms.',
  'dr.',
  'prof.',
  'st.',
  'sr.',
  'jr.',
  'bp.',
  'sdr.',
  'h.',
  'hj.',
  'no.',
  'dkk.',
  'dll.',
  'dsb.',
  'hlm.',
  'dst.',
]);

interface CharMap {
  clean: string;
  srcPos: number[];
  srcEnd: number[];
}

interface OutMap {
  chars: string[];
  pos: number[];
  end: number[];
}

function appendMapped(out: OutMap, text: string, baseOffset: number, voiceLang: string): void {
  let i = 0;
  while (i < text.length) {
    if (text.charCodeAt(i) === 123) {
      const sp = parseFuriganaAt(text, i);
      if (sp) {
        const spoken = chooseRubySpoken(sp.base, sp.reading, voiceLang);
        for (let k = 0; k < spoken.length; k++) {
          out.chars.push(spoken[k]);
          out.pos.push(baseOffset + sp.from);
          out.end.push(baseOffset + sp.to);
        }
        i = sp.to;
        continue;
      }
    }
    out.chars.push(text[i]);
    out.pos.push(baseOffset + i);
    out.end.push(baseOffset + i + 1);
    i++;
  }
}

function markSkippedLines(docText: string, skip: Uint8Array): void {
  const lines = docText.split('\n');
  let off = 0;
  let inFence: { ch: string; len: number } | null = null;
  let inFootnoteDef = false;
  for (const line of lines) {
    const end = off + line.length;
    const trimmed = line.replace(/^ {0,3}/, '');
    const fence = /^(`{3,}|~{3,})/.exec(trimmed);
    const isEndFence =
      inFence && fence && fence[1][0] === inFence.ch && fence[1].length >= inFence.len && trimmed.slice(fence[1].length).trim() === '';
    if (inFence) {
      skip.fill(1, off, Math.min(end + 1, skip.length));
      if (isEndFence) inFence = null;
    } else if (fence) {
      inFence = { ch: fence[1][0], len: fence[1].length };
      skip.fill(1, off, Math.min(end + 1, skip.length));
    } else if (/^ {0,3}\[\^[^\]]+\]:/.test(line)) {
      inFootnoteDef = true;
      skip.fill(1, off, Math.min(end + 1, skip.length));
    } else if (inFootnoteDef && /^(?: {2,}|\t)/.test(line)) {
      skip.fill(1, off, Math.min(end + 1, skip.length));
    } else {
      inFootnoteDef = false;
      if (/^ {0,3}(?:(?:\* *){3,}|(?:- *){3,}|(?:_ *){3,})$/.test(line)) {
        skip.fill(1, off, Math.min(end, skip.length));
      }
    }
    off = end + 1;
  }
}

function tryConsumeBracket(
  docText: string,
  i: number,
  out: OutMap,
  voiceLang: string,
): number | null {
  if (docText[i] === '!' && docText[i + 1] === '[') {
    const cb = docText.indexOf('](', i + 2);
    const cp = cb !== -1 ? docText.indexOf(')', cb + 2) : -1;
    if (cp !== -1 && !docText.slice(i, cp).includes('\n')) return cp + 1;
    return null;
  }
  if (docText[i] !== '[') return null;
  if (docText[i + 1] === '^') {
    const close = docText.indexOf(']', i + 2);
    if (close !== -1 && !docText.slice(i, close).includes('\n')) return close + 1;
    return null;
  }
  const cb = docText.indexOf('](', i + 1);
  const cp = cb !== -1 ? docText.indexOf(')', cb + 2) : -1;
  if (cp !== -1 && !docText.slice(i, cp).includes('\n')) {
    appendMapped(out, docText.slice(i + 1, cb), i + 1, voiceLang);
    return cp + 1;
  }
  return null;
}

function markCriticForReadAloud(
  docText: string,
  skip: Uint8Array,
  replace: Map<number, { end: number; text: string; baseOffset: number }>,
): void {
  for (const sp of scanDialect(docText).critic) {
    if (sp.kind === 'comment' || sp.kind === 'delete') {
      skip.fill(1, sp.from, sp.to);
    } else if (sp.kind === 'insert' || sp.kind === 'highlight') {
      skip.fill(1, sp.from, Math.min(sp.from + 3, sp.to));
      skip.fill(1, Math.max(sp.from, sp.to - 3), sp.to);
    } else if (sp.kind === 'substitute') {
      const inner = docText.slice(sp.from + 3, sp.to - 3);
      const sep = inner.indexOf('~>');
      const kept = sep >= 0 ? inner.slice(sep + 2) : inner;
      replace.set(sp.from, { end: sp.to, text: kept, baseOffset: sep >= 0 ? sp.from + 5 + sep : sp.from + 3 });
    }
  }
}

function skipLeadingLineSyntax(docText: string, i: number): number | null {
  if (i > 0 && docText[i - 1] !== '\n') return null;
  if (docText[i] !== '#' && docText[i] !== '>') return null;
  let next = i;
  while (next < docText.length && (docText[next] === '#' || docText[next] === '>' || docText[next] === ' ')) next++;
  return next;
}

function buildCleanMap(docText: string, voiceLang: string): CharMap {
  const skip = new Uint8Array(docText.length);
  const replace = new Map<number, { end: number; text: string; baseOffset: number }>();
  markCriticForReadAloud(docText, skip, replace);
  markSkippedLines(docText, skip);

  const out: OutMap = { chars: [], pos: [], end: [] };
  let i = 0;
  while (i < docText.length) {
    const rep = replace.get(i);
    if (rep) {
      appendMapped(out, rep.text, rep.baseOffset, voiceLang);
      i = rep.end;
      continue;
    }
    if (skip[i]) {
      i++;
      continue;
    }
    if (docText.charCodeAt(i) === 123) {
      const sp = parseFuriganaAt(docText, i);
      if (sp) {
        const spoken = chooseRubySpoken(sp.base, sp.reading, voiceLang);
        for (let k = 0; k < spoken.length; k++) {
          out.chars.push(spoken[k]);
          out.pos.push(sp.from);
          out.end.push(sp.to);
        }
        i = sp.to;
        continue;
      }
    }
    const jumped = tryConsumeBracket(docText, i, out, voiceLang) ?? skipLeadingLineSyntax(docText, i);
    if (jumped !== null) {
      i = jumped;
      continue;
    }
    const ch = docText[i];
    if (!'*_~`'.includes(ch)) {
      out.chars.push(ch);
      out.pos.push(i);
      out.end.push(i + 1);
    }
    i++;
  }

  return { clean: out.chars.join(''), srcPos: out.pos, srcEnd: out.end };
}

function endsWithAbbreviation(seg: string): boolean {
  const trimmed = seg.trimEnd();
  const m = /([A-Za-z]+\.)$/.exec(trimmed);
  return m !== null && ABBREVIATIONS.has(m[1].toLowerCase());
}

function startsLowercaseContinuation(seg: string): boolean {
  const trimmed = seg.trimStart();
  if (!trimmed) return false;
  const first = trimmed[0];
  return first === first.toLowerCase() && first !== first.toUpperCase();
}

function endsWithClosingQuotePunct(seg: string): boolean {
  return /[!?]["”’'»)\]]\s*$/.test(seg);
}

function segmentSentences(para: string, lang: string): { start: number; end: number }[] {
  const raw: { start: number; end: number }[] = [];
  if (typeof Intl !== 'undefined' && 'Segmenter' in Intl) {
    const seg = new Intl.Segmenter(lang === 'id' ? 'id' : 'en', { granularity: 'sentence' });
    for (const part of seg.segment(para)) {
      if (part.segment.trim()) {
        raw.push({ start: part.index, end: part.index + part.segment.length });
      }
    }
  } else {
    const re = /[^.!?]+[.!?]+["”’']*\s*|[^.!?]+$/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(para)) !== null) {
      if (m[0].trim()) raw.push({ start: m.index, end: m.index + m[0].length });
    }
  }

  const merged: { start: number; end: number }[] = [];
  for (const s of raw) {
    const prev = merged.at(-1);
    if (prev) {
      const prevText = para.slice(prev.start, prev.end);
      const curText = para.slice(s.start, s.end);
      if (
        endsWithAbbreviation(prevText) ||
        (endsWithClosingQuotePunct(prevText) && startsLowercaseContinuation(curText))
      ) {
        prev.end = s.end;
        continue;
      }
    }
    merged.push({ ...s });
  }
  return merged;
}

function splitLongSegment(
  para: string,
  seg: { start: number; end: number },
): { start: number; end: number }[] {
  const text = para.slice(seg.start, seg.end);
  if (text.trim().length <= MAX_CHUNK_CHARS) return [seg];
  const out: { start: number; end: number }[] = [];
  let relStart = 0;
  while (relStart < text.length) {
    while (relStart < text.length && /\s/.test(text[relStart])) relStart++;
    if (relStart >= text.length) break;
    const remaining = text.length - relStart;
    if (remaining <= MAX_CHUNK_CHARS) {
      out.push({ start: seg.start + relStart, end: seg.end });
      break;
    }
    const window = text.slice(relStart, relStart + MAX_CHUNK_CHARS);
    let cut = -1;
    for (const sep of ['; ', ' — ', ' – ', ': ', ', ']) {
      const idx = window.lastIndexOf(sep);
      if (idx >= Math.floor(MAX_CHUNK_CHARS * 0.4)) {
        cut = idx + sep.length;
        break;
      }
    }
    if (cut < 0) {
      const sp = window.lastIndexOf(' ');
      cut = sp > 0 ? sp + 1 : MAX_CHUNK_CHARS;
    }
    out.push({ start: seg.start + relStart, end: seg.start + relStart + cut });
    relStart += cut;
  }
  return out;
}

export function prepareReadAloudChunks(
  docText: string,
  lang: string,
  meta?: { sceneId?: string; blockIndex?: number },
): SpokenChunk[] {
  const { clean, srcPos, srcEnd } = buildCleanMap(docText, lang);
  if (!clean.trim()) return [];
  const chunks: SpokenChunk[] = [];
  const paraRe = /[^\n]+(?:\n(?!\n)[^\n]+)*/g;
  let m: RegExpExecArray | null;
  while ((m = paraRe.exec(clean)) !== null) {
    const paraOffset = m.index;
    const paraRaw = m[0];
    if (!paraRaw.trim()) continue;
    const paraFlat = paraRaw.replace(/\n/g, ' ');
    const sentences = segmentSentences(paraFlat, lang);
    for (const sent of sentences) {
      for (const piece of splitLongSegment(paraFlat, sent)) {
        let a = piece.start;
        let b = piece.end;
        while (a < b && /\s/.test(paraFlat[a])) a++;
        while (b > a && /\s/.test(paraFlat[b - 1])) b--;
        if (a >= b) continue;
        const spoken = paraFlat.slice(a, b).replace(/\s+/g, ' ').trim();
        if (!spoken) continue;
        const from = srcPos[paraOffset + a] ?? 0;
        const lastIdx = Math.min(paraOffset + b - 1, srcPos.length - 1);
        const to = Math.min(srcEnd[lastIdx] ?? (srcPos[lastIdx] ?? from) + 1, docText.length);
        chunks.push({
          text: spoken,
          from,
          to: Math.max(from, to),
          ...meta,
        });
      }
    }
  }
  return chunks;
}

export function findChunkAtOffset(chunks: SpokenChunk[], offset: number): number {
  if (chunks.length === 0) return 0;
  for (let i = 0; i < chunks.length; i++) {
    if (offset <= chunks[i].to) return i;
  }
  return chunks.length - 1;
}
