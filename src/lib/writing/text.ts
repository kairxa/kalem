export type GrammarKind = 'spelling' | 'grammar' | 'style';

export interface GrammarLint {
  from: number;
  to: number;
  kind: GrammarKind;
  rule: string;
  message: string;
  suggestions: string[];
}

export interface ParagraphSlice {
  offset: number;
  text: string;
  hash: string;
  indonesian: boolean;
}

const ID_STOPWORDS = new Set([
  'yang', 'dan', 'di', 'ke', 'dari', 'ini', 'itu', 'tidak', 'nggak', 'bukan',
  'dengan', 'untuk', 'pada', 'adalah', 'akan', 'sudah', 'belum', 'juga', 'atau',
  'tapi', 'tetapi', 'karena', 'kalau', 'jika', 'saat', 'ketika', 'mereka', 'kami',
  'kita', 'kamu', 'aku', 'dia', 'saya', 'saja', 'lagi', 'hanya', 'bisa', 'dapat',
  'harus', 'mau', 'ingin', 'ada', 'oleh', 'seperti', 'sebagai', 'dalam', 'tentang',
  'antara', 'tersebut', 'sekali', 'sangat', 'lebih', 'paling', 'masih', 'baru',
  'semua', 'setiap', 'beberapa', 'banyak', 'sedikit', 'seorang', 'sebuah', 'malam',
  'hari', 'orang', 'kata', 'menulis', 'melihat', 'merasa', 'terasa', 'dekat', 'tanpa',
  'lalu', 'kemudian', 'namun', 'meski', 'bahwa', 'agar', 'supaya', 'sambil', 'hingga',
  'katanya', 'ujarnya', 'bisiknya', 'gumamnya', 'sahutnya', 'tanyanya', 'jawabnya',
  'serunya', 'ucapnya', 'desahnya', 'keluhnya', 'pintanya', 'sini', 'sana', 'pulang',
  'sebentar', 'tunggu', 'pergi', 'datang', 'kenapa', 'mengapa', 'siapa', 'apa',
  'bagaimana', 'jangan', 'ayo', 'mari', 'tolong', 'maaf', 'kau', 'pelan', 'cepat',
]);

const EN_STOPWORDS = new Set([
  'the', 'and', 'of', 'to', 'in', 'is', 'was', 'were', 'it', 'that', 'for', 'with',
  'as', 'on', 'at', 'by', 'from', 'not', 'be', 'are', 'have', 'had', 'has', 'this',
  'but', 'she', 'he', 'they', 'we', 'you', 'his', 'her', 'their', 'would', 'could',
  'should', 'into', 'out', 'about', 'after', 'before', 'when', 'where', 'what', 'which',
  'said', 'asked', 'whispered', 'replied', 'answered', 'wait', 'here', 'there', "don't",
]);

const AMBIGUOUS_NAME_WORDS = new Set(['mari', 'sana', 'tanya']);

type Span = [number, number];

const NOT_LINE_BREAK = /[^\n\r]/g;

function blankRanges(src: string, spans: readonly Span[]): string {
  if (spans.length === 0) return src;
  let out = '';
  let at = 0;
  for (const [rawFrom, rawTo] of spans) {
    const from = Math.max(at, rawFrom);
    const to = Math.min(rawTo, src.length);
    if (to <= from) continue;
    out += src.slice(at, from) + src.slice(from, to).replace(NOT_LINE_BREAK, ' ');
    at = to;
  }
  return at === 0 ? src : out + src.slice(at);
}

function matchSpans(src: string, re: RegExp): Span[] {
  const spans: Span[] = [];
  for (const m of src.matchAll(re)) spans.push([m.index, m.index + m[0].length]);
  return spans;
}

function maskBlocks(body: string): string {
  const spans: Span[] = [];
  let fenceChar = '';
  let fenceLen = 0;
  let lineStart = 0;
  while (lineStart <= body.length) {
    const nl = body.indexOf('\n', lineStart);
    const lineEnd = nl === -1 ? body.length : nl;
    const trimmed = body.slice(lineStart, lineEnd).trimStart();
    const fenceMatch = /^(`{3,}|~{3,})/.exec(trimmed);
    if (fenceChar) {
      spans.push([lineStart, lineEnd]);
      if (fenceMatch && fenceMatch[1][0] === fenceChar && fenceMatch[1].length >= fenceLen && trimmed.slice(fenceMatch[1].length).trim() === '') {
        fenceChar = '';
        fenceLen = 0;
      }
    } else if (fenceMatch) {
      fenceChar = fenceMatch[1][0];
      fenceLen = fenceMatch[1].length;
      spans.push([lineStart, lineEnd]);
    } else if (/^\[\^[^\]]+\]:/.test(trimmed)) {
      spans.push([lineStart, lineEnd]);
    }
    if (nl === -1) break;
    lineStart = nl + 1;
  }
  return blankRanges(body, spans);
}

function substitutionSpans(src: string): Span[] {
  const spans: Span[] = [];
  for (const m of src.matchAll(/\{~~([^\n]*?)~>([^\n]*?)~~\}/g)) {
    const end = m.index + m[0].length;
    spans.push([m.index, m.index + 3 + m[1].length + 2], [end - 3, end]);
  }
  return spans;
}

function linkSpans(src: string): Span[] {
  const spans: Span[] = [];
  for (const m of src.matchAll(/\[([^\]]+)\]\(([^)]*)\)/g)) {
    const closeBracket = m.index + 1 + m[1].length;
    spans.push([m.index, m.index + 1], [closeBracket, m.index + m[0].length]);
  }
  return spans;
}

export function maskForGrammar(body: string): string {
  let masked = maskBlocks(body);
  const blank = (re: RegExp) => {
    masked = blankRanges(masked, matchSpans(masked, re));
  };
  blank(/<!--[\s\S]*?-->/g);
  blank(/`[^`\n]+`/g);
  blank(/\{>>[^\n]*?<<\}/g);
  blank(/\{--[^\n]*?--\}/g);
  masked = blankRanges(masked, substitutionSpans(masked));
  blank(/(\{\+\+|\+\+\}|\{==|==\})/g);
  blank(/!\[[^\]]*\]\([^)]*\)/g);
  masked = blankRanges(masked, linkSpans(masked));
  blank(/\[\^[^\]]+\]/g);
  blank(/https?:\/\/\S+/g);
  return masked.length === body.length ? masked : body;
}

function isIndonesianWord(raw: string, w: string): boolean {
  const isCap = raw[0] >= 'A' && raw[0] <= 'Z';
  if (ID_STOPWORDS.has(w)) return !(isCap && AMBIGUOUS_NAME_WORDS.has(w));
  return !isCap && w.length >= 5 && w.endsWith('nya') && !EN_STOPWORDS.has(w);
}

export function looksIndonesian(text: string): boolean {
  const rawWords = text.match(/[A-Za-z']+/g);
  if (!rawWords || rawWords.length < 2) return false;
  let idCount = 0;
  let enCount = 0;
  for (const raw of rawWords) {
    const w = raw.toLowerCase();
    if (isIndonesianWord(raw, w)) idCount++;
    if (EN_STOPWORDS.has(w)) enCount++;
  }
  if (idCount >= 2 && enCount === 0) return true;
  if (rawWords.length < 4) return false;
  if (idCount >= 3 && idCount > enCount) return true;
  return idCount / rawWords.length >= 0.25 && idCount > enCount;
}

export function looksEnglish(text: string): boolean {
  const words = text.toLowerCase().match(/[a-z']+/g);
  if (!words || words.length < 2) return false;
  let idCount = 0;
  let enCount = 0;
  for (const w of words) {
    if (EN_STOPWORDS.has(w)) enCount++;
    if (ID_STOPWORDS.has(w)) idCount++;
  }
  if (enCount >= 2 && idCount === 0) return true;
  return enCount >= 3 && enCount > idCount;
}

function fnv1a(text: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(16);
}

export function splitParagraphs(masked: string): ParagraphSlice[] {
  const out: ParagraphSlice[] = [];
  const re = /\r?\n[ \t]*\r?\n/g;
  let start = 0;
  for (const m of masked.matchAll(re)) {
    const end = m.index!;
    if (end > start) {
      const text = masked.slice(start, end);
      if (text.trim().length > 0) {
        out.push({ offset: start, text, hash: fnv1a(text), indonesian: looksIndonesian(text) });
      }
    }
    start = end + m[0].length;
  }
  if (start < masked.length) {
    const text = masked.slice(start);
    if (text.trim().length > 0) {
      out.push({ offset: start, text, hash: fnv1a(text), indonesian: looksIndonesian(text) });
    }
  }
  return out;
}

export function dedupeLints(lints: readonly GrammarLint[]): GrammarLint[] {
  const sorted = [...lints].sort((a, b) => a.from - b.from || a.to - b.to || (a.rule === 'SpellCheck' ? 1 : 0) - (b.rule === 'SpellCheck' ? 1 : 0));
  const out: GrammarLint[] = [];
  for (const item of sorted) {
    const prev = out.at(-1);
    if (prev && prev.from === item.from && prev.to === item.to) {
      for (const s of item.suggestions) {
        if (prev.suggestions.length < 5 && !prev.suggestions.includes(s)) prev.suggestions.push(s);
      }
      continue;
    }
    out.push({ ...item, suggestions: [...item.suggestions] });
  }
  return out;
}

export function matchCase(original: string, replacement: string): string {
  if (!original || !replacement) return replacement;
  const letters = original.replace(/[^A-Za-z]/g, '');
  if (letters.length > 1 && letters === letters.toUpperCase()) {
    return replacement.toUpperCase();
  }
  if (original[0] >= 'A' && original[0] <= 'Z') {
    return replacement[0].toUpperCase() + replacement.slice(1);
  }
  return replacement;
}

export { wordAtPos } from './word';
