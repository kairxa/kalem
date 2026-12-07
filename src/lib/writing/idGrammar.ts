import { matchCase, type GrammarLint } from './text';
import {
  areContiguous,
  buildDialogueMask,
  findDialogueSpans,
  hasStemInSet,
  isInDialogue,
  isSimpleReduplication,
  isWordChar,
  joinedLower,
  markRange,
  matchPhraseCase,
  singleSpaceBetween,
  tokenizeIndonesian,
  type IdToken,
  type TextSpan,
} from './idGrammarTokens';

export interface IdGrammarRules {
  v: number;
  kata_baku: Record<string, string>;
  kata_baku_phrases: Record<string, string>;
  di_locations: string[];
  di_valid_words: string[];
  di_verbs: string[];
  pleonasms: [string, string][];
  plural_quantifiers: string[];
  lexical_reduplications: string[];
  dialogue_tags: string[];
  crutch_words: string[];
  stopwords: string[];
}

export interface CompiledIdRules {
  kataBaku: Map<string, string>;
  kataBakuPhrases: Map<string, string>;
  maxBakuPhraseLen: number;
  diLocations: Set<string>;
  diValidWords: Set<string>;
  diVerbs: Set<string>;
  pleonasms: Map<string, string>;
  maxPleonasmLen: number;
  pluralQuantifiers: Set<string>;
  lexicalReduplications: Set<string>;
  dialogueTags: Set<string>;
  crutchSingle: Set<string>;
  crutchPhrases: Set<string>;
  maxCrutchPhraseLen: number;
  stopwords: Set<string>;
}

export interface IdLintOptions {
  preset: 'fiction' | 'standard';
  customWords: ReadonlySet<string>;
  ignoredRules: ReadonlySet<string>;
  nextParagraphOpensQuote?: boolean;
}

interface ParagraphCtx {
  text: string;
  offset: number;
  tokens: IdToken[];
  tokenByStart: Map<number, IdToken>;
  dialogueSpans: TextSpan[];
  unclosedAt: number | null;
  continuingQuote: boolean;
  dialogueMask: Uint8Array;
  rules: CompiledIdRules;
  opts: IdLintOptions;
}

const SUPERLATIVE_TER = new Set([
  'terbaik', 'terburuk', 'terbesar', 'terkecil', 'tertinggi', 'terendah',
  'tercepat', 'terlambat', 'terindah', 'terkuat', 'terlemah', 'terpanjang',
  'terpendek', 'terluas', 'tersempit', 'terbanyak', 'tersedikit', 'terdekat',
  'terjauh', 'termahal', 'termurah', 'terberat', 'teringan', 'terbaru',
  'tertua', 'termuda', 'terkaya', 'termiskin', 'terpintar', 'tercerdas',
  'terhebat', 'terutama', 'terpenting',
]);

const DIRECTIONAL_PLEONASMS = new Set([
  'naik ke atas',
  'turun ke bawah',
  'masuk ke dalam',
  'keluar ke luar',
  'maju ke depan',
  'mundur ke belakang',
]);

const NON_REDUPLICATED_FUNC = new Set([
  'yang', 'dan', 'di', 'ke', 'dari', 'untuk', 'dengan', 'pada', 'atau', 'ini', 'itu',
  'tidak', 'bukan', 'akan', 'sudah', 'telah', 'sedang', 'masih', 'belum', 'sangat',
  'amat', 'paling', 'lebih', 'hanya', 'saja', 'juga', 'pun', 'adalah', 'ialah',
  'merupakan', 'bahwa', 'agar', 'supaya', 'karena', 'sebab', 'jika', 'kalau', 'bila',
  'ketika', 'saat', 'waktu', 'seperti', 'bagai', 'oleh', 'tentang', 'dalam', 'para',
  'seorang', 'sebuah',
]);

function toLowerSet(items: readonly string[]): Set<string> {
  return new Set(items.map((s) => s.toLowerCase()));
}

function buildPhraseMap(entries: Iterable<[string, string]>): { map: Map<string, string>; maxLen: number } {
  const map = new Map<string, string>();
  let maxLen = 2;
  for (const [k, v] of entries) {
    const lc = k.toLowerCase();
    map.set(lc, v);
    const words = lc.split(' ').length;
    if (words > maxLen) maxLen = words;
  }
  return { map, maxLen };
}

export function compileIdRules(raw: IdGrammarRules): CompiledIdRules {
  const kataBaku = new Map<string, string>();
  for (const [k, v] of Object.entries(raw.kata_baku)) {
    kataBaku.set(k.toLowerCase(), v);
  }
  const bakuPhrases = buildPhraseMap(Object.entries(raw.kata_baku_phrases));
  const pleonasmMap = buildPhraseMap(raw.pleonasms);
  const crutchSingle = new Set<string>();
  const crutchPhrases = new Set<string>();
  let maxCrutchPhraseLen = 2;
  for (const item of raw.crutch_words) {
    const lc = item.toLowerCase();
    if (lc.includes(' ')) {
      crutchPhrases.add(lc);
      const words = lc.split(' ').length;
      if (words > maxCrutchPhraseLen) maxCrutchPhraseLen = words;
    } else {
      crutchSingle.add(lc);
    }
  }
  return {
    kataBaku,
    kataBakuPhrases: bakuPhrases.map,
    maxBakuPhraseLen: bakuPhrases.maxLen,
    diLocations: toLowerSet(raw.di_locations),
    diValidWords: toLowerSet(raw.di_valid_words),
    diVerbs: toLowerSet(raw.di_verbs),
    pleonasms: pleonasmMap.map,
    maxPleonasmLen: pleonasmMap.maxLen,
    pluralQuantifiers: toLowerSet(raw.plural_quantifiers),
    lexicalReduplications: toLowerSet(raw.lexical_reduplications),
    dialogueTags: toLowerSet(raw.dialogue_tags),
    crutchSingle,
    crutchPhrases,
    maxCrutchPhraseLen,
    stopwords: toLowerSet(raw.stopwords),
  };
}

function pushLint(
  out: GrammarLint[],
  offset: number,
  from: number,
  to: number,
  kind: GrammarLint['kind'],
  rule: string,
  message: string,
  suggestions: string[],
): void {
  out.push({ from: offset + from, to: offset + to, kind, rule, message, suggestions });
}

function checkDialogueTag(
  ctx: ParagraphCtx,
  span: TextSpan,
  innerStart: number,
  innerEnd: number,
  out: GrammarLint[],
): void {
  const { text, offset, tokenByStart, rules } = ctx;
  const afterClose = span.to;
  if (afterClose + 2 >= text.length || text[afterClose] !== ' ') return;
  const nextTok = tokenByStart.get(afterClose + 1);
  if (!nextTok || nextTok.raw[0] < 'a' || nextTok.raw[0] > 'z' || !rules.dialogueTags.has(nextTok.lower)) return;

  const prevChar = innerEnd > innerStart ? text[innerEnd - 1] : '';
  if (prevChar === '.') {
    const isEllipsis = innerEnd >= innerStart + 3 && text.slice(innerEnd - 3, innerEnd) === '...';
    if (!isEllipsis) {
      pushLint(
        out, offset, innerEnd - 1, span.to, 'grammar', 'IdDialoguePunct',
        'Gunakan koma, bukan titik, sebelum kata pengiring dialog.',
        [`,${text[span.to - 1]}`],
      );
    }
  } else if (isWordChar(prevChar.charCodeAt(0))) {
    pushLint(
      out, offset, innerEnd - 1, span.to, 'grammar', 'IdDialoguePunct',
      'Tambahkan koma sebelum tanda petik penutup di depan pengiring dialog.',
      [`${prevChar},${text[span.to - 1]}`],
    );
  }
}

function lintDialoguePunct(ctx: ParagraphCtx, out: GrammarLint[]): void {
  const { text, offset, dialogueSpans, unclosedAt, continuingQuote } = ctx;
  if (unclosedAt !== null && !continuingQuote) {
    pushLint(
      out, offset, unclosedAt, unclosedAt + 1, 'grammar', 'IdDialoguePunct',
      'Tanda petik dialog ini belum ditutup.',
      [],
    );
  }
  for (const span of dialogueSpans) {
    const innerStart = span.from + 1;
    const innerEnd = span.to - 1;
    if (innerStart < innerEnd && text[innerStart] === ' ') {
      pushLint(
        out, offset, span.from, innerStart + 1, 'grammar', 'IdDialoguePunct',
        'Hapus spasi setelah tanda petik pembuka.',
        [text[span.from]],
      );
    }
    if (innerEnd > innerStart + 1 && text[innerEnd - 1] === ' ') {
      pushLint(
        out, offset, innerEnd - 1, span.to, 'grammar', 'IdDialoguePunct',
        'Hapus spasi sebelum tanda petik penutup.',
        [text[span.to - 1]],
      );
    }
    checkDialogueTag(ctx, span, innerStart, innerEnd, out);
  }
}

function matchBakuPhrase(ctx: ParagraphCtx, start: number, consumed: Set<number>, out: GrammarLint[]): void {
  const { text, offset, tokens, dialogueMask, rules } = ctx;
  const maxN = Math.min(rules.maxBakuPhraseLen, tokens.length - start);
  for (let n = maxN; n >= 2; n--) {
    if (!areContiguous(text, tokens, start, n)) continue;
    const phraseFrom = tokens[start].from;
    const phraseTo = tokens[start + n - 1].to;
    if (isInDialogue(phraseFrom, phraseTo, dialogueMask)) continue;
    const fix = rules.kataBakuPhrases.get(joinedLower(tokens, start, n));
    if (!fix) continue;
    const orig = text.slice(phraseFrom, phraseTo);
    pushLint(
      out, offset, phraseFrom, phraseTo, 'spelling', 'IdKataBaku',
      `Bentuk baku menurut EYD V adalah “${fix}”.`,
      [matchPhraseCase(orig, fix)],
    );
    markRange(consumed, start, n);
    return;
  }
}

function lintKataBaku(ctx: ParagraphCtx, out: GrammarLint[]): void {
  const { offset, tokens, dialogueMask, rules, opts } = ctx;
  const consumed = new Set<number>();
  for (let i = 0; i < tokens.length; i++) {
    if (isInDialogue(tokens[i].from, tokens[i].to, dialogueMask)) continue;
    matchBakuPhrase(ctx, i, consumed, out);
  }
  for (let i = 0; i < tokens.length; i++) {
    if (consumed.has(i)) continue;
    const tok = tokens[i];
    if (isInDialogue(tok.from, tok.to, dialogueMask) || opts.customWords.has(tok.lower)) continue;
    const fix = rules.kataBaku.get(tok.lower);
    if (fix) {
      pushLint(
        out, offset, tok.from, tok.to, 'spelling', 'IdKataBaku',
        `Bentuk baku menurut EYD V adalah “${fix}”.`,
        [matchCase(tok.raw, fix)],
      );
    }
  }
}

function lintDiPrefix(ctx: ParagraphCtx, out: GrammarLint[]): void {
  const { text, offset, tokens, rules, opts } = ctx;
  for (let i = 0; i < tokens.length; i++) {
    const tok = tokens[i];
    if (opts.customWords.has(tok.lower)) continue;

    if (!tok.hasHyphen && tok.lower.startsWith('di') && tok.lower.length >= 5 && !rules.diValidWords.has(tok.lower)) {
      if (hasStemInSet(tok.lower.slice(2), rules.diLocations)) {
        const suggestion = `${tok.raw.slice(0, 2)} ${tok.raw.slice(2)}`;
        pushLint(
          out, offset, tok.from, tok.to, 'spelling', 'IdDiPrefix',
          `Kata depan “di” yang menunjukkan tempat ditulis terpisah: “${suggestion}”.`,
          [suggestion],
        );
        continue;
      }
    }

    if (tok.lower !== 'di' || i + 1 >= tokens.length) continue;
    const next = tokens[i + 1];
    if (!singleSpaceBetween(text, tok, next)) continue;
    if (next.raw[0] >= 'A' && next.raw[0] <= 'Z') continue;
    if (next.hasHyphen || opts.customWords.has(next.lower) || rules.diLocations.has(next.lower)) continue;
    if (hasStemInSet(next.lower, rules.diVerbs)) {
      const joined = `${tok.raw}${next.raw}`;
      pushLint(
        out, offset, tok.from, next.to, 'spelling', 'IdDiPrefix',
        `Awalan pasif “di-” ditulis serangkai dengan kata kerjanya: “${joined}”.`,
        [joined],
      );
    }
  }
}

function matchPleonasmPhrase(ctx: ParagraphCtx, start: number, out: GrammarLint[]): boolean {
  const { text, offset, tokens, rules } = ctx;
  const maxN = Math.min(rules.maxPleonasmLen, tokens.length - start);
  for (let n = maxN; n >= 2; n--) {
    if (!areContiguous(text, tokens, start, n)) continue;
    const joined = joinedLower(tokens, start, n);
    const fix = rules.pleonasms.get(joined);
    if (!fix) continue;
    if (
      DIRECTIONAL_PLEONASMS.has(joined) &&
      start + n < tokens.length &&
      singleSpaceBetween(text, tokens[start + n - 1], tokens[start + n])
    ) {
      continue;
    }
    const phraseFrom = tokens[start].from;
    const phraseTo = tokens[start + n - 1].to;
    pushLint(
      out, offset, phraseFrom, phraseTo, 'grammar', 'IdPleonasm',
      `Frasa ini berlebihan (pleonasme). Cukup gunakan “${fix}”.`,
      [matchPhraseCase(text.slice(phraseFrom, phraseTo), fix)],
    );
    return true;
  }
  return false;
}

function checkPluralReduplication(ctx: ParagraphCtx, i: number, out: GrammarLint[]): boolean {
  const { text, offset, tokens, rules } = ctx;
  if (i + 1 >= tokens.length || !rules.pluralQuantifiers.has(tokens[i].lower)) return false;
  const next = tokens[i + 1];
  if (!singleSpaceBetween(text, tokens[i], next) || rules.lexicalReduplications.has(next.lower)) return false;
  const base = isSimpleReduplication(next.lower);
  if (!base) return false;
  const sug = `${tokens[i].raw} ${next.raw.slice(0, base.length)}`;
  pushLint(
    out, offset, tokens[i].from, next.to, 'grammar', 'IdPleonasm',
    `Kata “${tokens[i].raw}” sudah bermakna jamak; tidak perlu kata ulang. Gunakan “${sug}”.`,
    [sug],
  );
  return true;
}

function lintPleonasm(ctx: ParagraphCtx, out: GrammarLint[]): void {
  const { text, offset, tokens } = ctx;
  for (let i = 0; i < tokens.length; i++) {
    if (matchPleonasmPhrase(ctx, i, out) || checkPluralReduplication(ctx, i, out)) continue;

    if (
      i + 2 < tokens.length &&
      (tokens[i].lower === 'sangat' || tokens[i].lower === 'amat') &&
      tokens[i + 2].lower === 'sekali' &&
      areContiguous(text, tokens, i, 3)
    ) {
      const adjRaw = tokens[i + 1].raw;
      const optA = `${tokens[i].raw} ${adjRaw}`;
      const optB = matchPhraseCase(tokens[i].raw, `${adjRaw} ${tokens[i + 2].raw}`);
      pushLint(
        out, offset, tokens[i].from, tokens[i + 2].to, 'grammar', 'IdPleonasm',
        `Bentuk “${tokens[i].lower} … sekali” berlebihan; pilih salah satu penegas saja.`,
        [optA, optB],
      );
      continue;
    }

    if (
      i + 1 < tokens.length &&
      tokens[i].lower === 'paling' &&
      singleSpaceBetween(text, tokens[i], tokens[i + 1]) &&
      SUPERLATIVE_TER.has(tokens[i + 1].lower)
    ) {
      const sug = matchPhraseCase(tokens[i].raw, tokens[i + 1].raw);
      pushLint(
        out, offset, tokens[i].from, tokens[i + 1].to, 'grammar', 'IdPleonasm',
        `Awalan “ter-” sudah bermakna paling; cukup gunakan “${sug}”.`,
        [sug],
      );
    }
  }
}

function lintRepeatedWord(ctx: ParagraphCtx, out: GrammarLint[]): void {
  const { text, offset, tokens } = ctx;
  for (let i = 0; i + 1 < tokens.length; i++) {
    const a = tokens[i];
    const b = tokens[i + 1];
    if (a.hasHyphen || b.hasHyphen) continue;
    if (a.lower.length < 2 || a.lower !== b.lower) continue;
    if (!singleSpaceBetween(text, a, b)) continue;
    const suggestions = NON_REDUPLICATED_FUNC.has(a.lower)
      ? [a.raw]
      : [`${a.raw}-${b.raw.toLowerCase()}`, a.raw];
    pushLint(
      out, offset, a.from, b.to, 'style', 'IdRepeatedWord',
      `Kata “${a.raw}” tertulis dua kali berturut-turut.`,
      suggestions,
    );
  }
}

interface CrutchHit {
  from: number;
  to: number;
  raw: string;
}

function recordCrutchHit(hitsByKey: Map<string, CrutchHit[]>, key: string, hit: CrutchHit): void {
  const list = hitsByKey.get(key) ?? [];
  list.push(hit);
  hitsByKey.set(key, list);
}

function matchCrutchPhrase(
  ctx: ParagraphCtx,
  start: number,
  consumed: Set<number>,
  hitsByKey: Map<string, CrutchHit[]>,
): boolean {
  const { text, tokens, dialogueMask, rules } = ctx;
  const maxN = Math.min(rules.maxCrutchPhraseLen, tokens.length - start);
  for (let n = maxN; n >= 2; n--) {
    if (!areContiguous(text, tokens, start, n)) continue;
    const phraseFrom = tokens[start].from;
    const phraseTo = tokens[start + n - 1].to;
    if (isInDialogue(phraseFrom, phraseTo, dialogueMask)) continue;
    const joined = joinedLower(tokens, start, n);
    if (!rules.crutchPhrases.has(joined)) continue;
    recordCrutchHit(hitsByKey, joined, { from: phraseFrom, to: phraseTo, raw: text.slice(phraseFrom, phraseTo) });
    markRange(consumed, start, n);
    return true;
  }
  return false;
}

function lintCrutchWord(ctx: ParagraphCtx, out: GrammarLint[]): void {
  const { offset, tokens, dialogueMask, rules, opts } = ctx;
  const hitsByKey = new Map<string, CrutchHit[]>();
  const consumed = new Set<number>();
  for (let i = 0; i < tokens.length; i++) {
    if (consumed.has(i)) continue;
    const tok = tokens[i];
    if (isInDialogue(tok.from, tok.to, dialogueMask)) continue;
    if (!matchCrutchPhrase(ctx, i, consumed, hitsByKey) && rules.crutchSingle.has(tok.lower)) {
      recordCrutchHit(hitsByKey, tok.lower, { from: tok.from, to: tok.to, raw: tok.raw });
    }
  }
  for (const [, list] of hitsByKey) {
    if (opts.preset === 'fiction' && list.length < 2) continue;
    const toFlag = opts.preset === 'fiction' ? list.slice(1) : list;
    for (const h of toFlag) {
      pushLint(
        out, offset, h.from, h.to, 'style', 'IdCrutchWord',
        `Kata tumpuan “${h.raw}” sering melemahkan ritme prosa; pertimbangkan variasi atau langsung ke aksi.`,
        [],
      );
    }
  }
}

function lintEchoWord(ctx: ParagraphCtx, out: GrammarLint[]): void {
  const { offset, tokens, dialogueMask, rules, opts } = ctx;
  const WINDOW = 12;
  const lastSeen = new Map<string, number>();
  let narrIdx = 0;
  for (let i = 0; i < tokens.length; i++) {
    const tok = tokens[i];
    if (isInDialogue(tok.from, tok.to, dialogueMask)) continue;
    narrIdx++;
    if (tok.hasHyphen || tok.lower.length < 4) continue;
    if (rules.stopwords.has(tok.lower) || opts.customWords.has(tok.lower)) continue;
    const prev = lastSeen.get(tok.lower);
    if (prev !== undefined && narrIdx - prev > 1 && narrIdx - prev <= WINDOW) {
      pushLint(
        out, offset, tok.from, tok.to, 'style', 'IdEchoWord',
        `Kata “${tok.raw}” baru saja muncul berdekatan; pertimbangkan sinonim dari tesaurus.`,
        [],
      );
    }
    lastSeen.set(tok.lower, narrIdx);
  }
}

export function lintIndonesianParagraph(
  text: string,
  offset: number,
  rules: CompiledIdRules,
  opts: IdLintOptions,
): GrammarLint[] {
  const tokens = tokenizeIndonesian(text);
  const tokenByStart = new Map<number, IdToken>();
  for (const tok of tokens) tokenByStart.set(tok.from, tok);
  const { spans: dialogueSpans, unclosedAt } = findDialogueSpans(text);
  const continuingQuote = unclosedAt !== null && opts.nextParagraphOpensQuote === true;
  const effectiveSpans = continuingQuote
    ? [...dialogueSpans, { from: unclosedAt, to: text.length }]
    : dialogueSpans;
  const ctx: ParagraphCtx = {
    text,
    offset,
    tokens,
    tokenByStart,
    dialogueSpans,
    unclosedAt,
    continuingQuote,
    dialogueMask: buildDialogueMask(text.length, effectiveSpans),
    rules,
    opts,
  };

  const out: GrammarLint[] = [];
  if (!opts.ignoredRules.has('IdDialoguePunct')) lintDialoguePunct(ctx, out);
  if (!opts.ignoredRules.has('IdKataBaku')) lintKataBaku(ctx, out);
  if (!opts.ignoredRules.has('IdDiPrefix')) lintDiPrefix(ctx, out);
  if (!opts.ignoredRules.has('IdPleonasm')) lintPleonasm(ctx, out);
  if (!opts.ignoredRules.has('IdRepeatedWord')) lintRepeatedWord(ctx, out);
  if (!opts.ignoredRules.has('IdCrutchWord')) lintCrutchWord(ctx, out);
  if (opts.preset === 'standard' && !opts.ignoredRules.has('IdEchoWord')) lintEchoWord(ctx, out);
  return out;
}
