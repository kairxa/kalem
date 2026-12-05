import { matchCase, type GrammarLint } from './text';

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

interface Token {
  raw: string;
  lower: string;
  from: number;
  to: number;
  hasHyphen: boolean;
}

interface Span {
  from: number;
  to: number;
}

const SUPERLATIVE_TER = new Set([
    'terbaik', 'terburuk', 'terbesar', 'terkecil', 'tertinggi', 'terendah',
    'tercepat', 'terlambat', 'terindah', 'terkuat', 'terlemah', 'terpanjang',
    'terpendek', 'terluas', 'tersempit', 'terbanyak', 'tersedikit', 'terdekat',
    'terjauh', 'termahal', 'termurah', 'terberat', 'teringan', 'terbaru',
    'tertua', 'termuda', 'terkaya', 'termiskin', 'terpintar', 'tercerdas',
    'terhebat', 'terutama', 'terpenting',
]);

const POSSESSIVE_SUFFIXES = ['nya', 'ku', 'mu'] as const;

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

export function compileIdRules(raw: IdGrammarRules): CompiledIdRules {
  const kataBaku = new Map<string, string>();
  for (const [k, v] of Object.entries(raw.kata_baku)) {
    kataBaku.set(k.toLowerCase(), v);
  }
  const kataBakuPhrases = new Map<string, string>();
  let maxBakuPhraseLen = 2;
  for (const [k, v] of Object.entries(raw.kata_baku_phrases)) {
    const lc = k.toLowerCase();
    kataBakuPhrases.set(lc, v);
    const words = lc.split(' ').length;
    if (words > maxBakuPhraseLen) maxBakuPhraseLen = words;
  }
  const pleonasms = new Map<string, string>();
  let maxPleonasmLen = 2;
  for (const [phrase, fix] of raw.pleonasms) {
    const lc = phrase.toLowerCase();
    pleonasms.set(lc, fix);
    const words = lc.split(' ').length;
    if (words > maxPleonasmLen) maxPleonasmLen = words;
  }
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
    kataBakuPhrases,
    maxBakuPhraseLen,
    diLocations: new Set(raw.di_locations.map((s) => s.toLowerCase())),
    diValidWords: new Set(raw.di_valid_words.map((s) => s.toLowerCase())),
    diVerbs: new Set(raw.di_verbs.map((s) => s.toLowerCase())),
    pleonasms,
    maxPleonasmLen,
    pluralQuantifiers: new Set(raw.plural_quantifiers.map((s) => s.toLowerCase())),
    lexicalReduplications: new Set(raw.lexical_reduplications.map((s) => s.toLowerCase())),
    dialogueTags: new Set(raw.dialogue_tags.map((s) => s.toLowerCase())),
    crutchSingle,
    crutchPhrases,
    maxCrutchPhraseLen,
    stopwords: new Set(raw.stopwords.map((s) => s.toLowerCase())),
  };
}

function isWordChar(code: number): boolean {
  return (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
}

function isWordOrDigit(code: number): boolean {
  return isWordChar(code) || (code >= 48 && code <= 57);
}

function tokenize(text: string): Token[] {
  const out: Token[] = [];
  const len = text.length;
  let i = 0;
  while (i < len) {
    if (!isWordChar(text.charCodeAt(i))) {
      i++;
      continue;
    }
    const start = i;
    let hasHyphen = false;
    while (i < len) {
      const ch = text.charCodeAt(i);
      if (isWordChar(ch)) {
        i++;
      } else if (ch === 45 && i + 1 < len && isWordChar(text.charCodeAt(i + 1))) {
        hasHyphen = true;
        i++;
      } else if ((ch === 39 || ch === 8217) && i + 1 < len && isWordChar(text.charCodeAt(i + 1))) {
        i++;
      } else {
        break;
      }
    }
    const raw = text.slice(start, i);
    const lower = raw.replace(/\u2019/g, "'").toLowerCase();
    out.push({ raw, lower, from: start, to: i, hasHyphen });
  }
  return out;
}

function findDialogueSpans(text: string): { spans: Span[]; unclosedAt: number | null } {
  const spans: Span[] = [];
  let openStraight = -1;
  let openCurly = -1;

  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (ch === '"') {
      if (openStraight < 0) {
        if (i === 0 || !isWordOrDigit(text.charCodeAt(i - 1))) {
          openStraight = i;
        }
      } else {
        spans.push({ from: openStraight, to: i + 1 });
        openStraight = -1;
      }
    } else if (ch === '“') {
      if (openCurly < 0) openCurly = i;
    } else if (ch === '”') {
      if (openCurly >= 0) {
        spans.push({ from: openCurly, to: i + 1 });
        openCurly = -1;
      }
    }
  }
  const unclosedAt = openStraight >= 0 ? openStraight : openCurly >= 0 ? openCurly : null;
  return { spans, unclosedAt };
}

function buildDialogueMask(len: number, spans: readonly Span[]): Uint8Array {
  const mask = new Uint8Array(len);
  for (const s of spans) {
    const end = Math.min(len, s.to);
    for (let i = Math.max(0, s.from); i < end; i++) mask[i] = 1;
  }
  return mask;
}

function isInDialogue(from: number, to: number, mask: Uint8Array): boolean {
  if (from < 0 || to <= from || to > mask.length) return false;
  return mask[from] === 1 && mask[to - 1] === 1;
}

function singleSpaceBetween(text: string, a: Token, b: Token): boolean {
  if (b.from <= a.to) return false;
  const gap = text.slice(a.to, b.from);
  return gap === ' ';
}

function matchPhraseCase(original: string, replacement: string): string {
  if (!original || !replacement) return replacement;
  if (original[0] >= 'A' && original[0] <= 'Z' && replacement[0] >= 'a' && replacement[0] <= 'z') {
    return replacement[0].toUpperCase() + replacement.slice(1);
  }
  return replacement;
}

function isSimpleReduplication(lower: string): string | null {
  const dash = lower.indexOf('-');
  if (dash <= 1 || dash !== lower.lastIndexOf('-')) return null;
  const left = lower.slice(0, dash);
  const right = lower.slice(dash + 1);
  return left === right ? left : null;
}

function isDiVerbCandidate(lower: string, verbs: ReadonlySet<string>): boolean {
  if (verbs.has(lower)) return true;
  for (const suf of POSSESSIVE_SUFFIXES) {
    if (lower.endsWith(suf) && lower.length > suf.length + 2) {
      const stem = lower.slice(0, lower.length - suf.length);
      if (verbs.has(stem)) return true;
    }
  }
  return false;
}

export function lintIndonesianParagraph(
  text: string,
  offset: number,
  rules: CompiledIdRules,
  opts: IdLintOptions,
): GrammarLint[] {
  const out: GrammarLint[] = [];
  const tokens = tokenize(text);
  const tokenByStart = new Map<number, Token>();
  for (const tok of tokens) tokenByStart.set(tok.from, tok);
  const { spans: dialogueSpans, unclosedAt } = findDialogueSpans(text);
  const continuingQuote = unclosedAt !== null && opts.nextParagraphOpensQuote === true;
  const effectiveSpans = continuingQuote
    ? [...dialogueSpans, { from: unclosedAt, to: text.length }]
    : dialogueSpans;
  const dialogueMask = buildDialogueMask(text.length, effectiveSpans);

  if (!opts.ignoredRules.has('IdDialoguePunct')) {
    if (unclosedAt !== null && !continuingQuote) {
      out.push({
        from: offset + unclosedAt,
        to: offset + unclosedAt + 1,
        kind: 'grammar',
        rule: 'IdDialoguePunct',
        message: 'Tanda petik dialog ini belum ditutup.',
        suggestions: [],
      });
    }

    for (const span of dialogueSpans) {
      const innerStart = span.from + 1;
      const innerEnd = span.to - 1;
      if (innerStart < innerEnd && text[innerStart] === ' ') {
        out.push({
          from: offset + span.from,
          to: offset + innerStart + 1,
          kind: 'grammar',
          rule: 'IdDialoguePunct',
          message: 'Hapus spasi setelah tanda petik pembuka.',
          suggestions: [text[span.from]],
        });
      }
      if (innerEnd > innerStart + 1 && text[innerEnd - 1] === ' ') {
        out.push({
          from: offset + innerEnd - 1,
          to: offset + span.to,
          kind: 'grammar',
          rule: 'IdDialoguePunct',
          message: 'Hapus spasi sebelum tanda petik penutup.',
          suggestions: [text[span.to - 1]],
        });
      }

      const afterClose = span.to;
      if (afterClose + 2 < text.length && text[afterClose] === ' ') {
        const nextTok = tokenByStart.get(afterClose + 1);
        if (
          nextTok &&
          nextTok.raw[0] >= 'a' &&
          nextTok.raw[0] <= 'z' &&
          rules.dialogueTags.has(nextTok.lower)
        ) {
          const prevChar = innerEnd > innerStart ? text[innerEnd - 1] : '';
          if (prevChar === '.') {
            const isEllipsis = innerEnd >= innerStart + 3 && text.slice(innerEnd - 3, innerEnd) === '...';
            if (!isEllipsis) {
              out.push({
                from: offset + innerEnd - 1,
                to: offset + span.to,
                kind: 'grammar',
                rule: 'IdDialoguePunct',
                message: 'Gunakan koma, bukan titik, sebelum kata pengiring dialog.',
                suggestions: [`,${text[span.to - 1]}`],
              });
            }
          } else if (isWordChar(prevChar.charCodeAt(0))) {
            out.push({
              from: offset + innerEnd - 1,
              to: offset + span.to,
              kind: 'grammar',
              rule: 'IdDialoguePunct',
              message: 'Tambahkan koma sebelum tanda petik penutup di depan pengiring dialog.',
              suggestions: [`${prevChar},${text[span.to - 1]}`],
            });
          }
        }
      }
    }
  }

  const consumedForBaku = new Set<number>();

  if (!opts.ignoredRules.has('IdKataBaku')) {
    for (let i = 0; i < tokens.length; i++) {
      if (isInDialogue(tokens[i].from, tokens[i].to, dialogueMask)) continue;
      for (let n = Math.min(rules.maxBakuPhraseLen, tokens.length - i); n >= 2; n--) {
        let contiguous = true;
        for (let k = 0; k < n - 1; k++) {
          if (!singleSpaceBetween(text, tokens[i + k], tokens[i + k + 1])) {
            contiguous = false;
            break;
          }
        }
        if (!contiguous) continue;
        const phraseFrom = tokens[i].from;
        const phraseTo = tokens[i + n - 1].to;
        if (isInDialogue(phraseFrom, phraseTo, dialogueMask)) continue;
        const joined = tokens
          .slice(i, i + n)
          .map((t) => t.lower)
          .join(' ');
        const fix = rules.kataBakuPhrases.get(joined);
        if (fix) {
          const orig = text.slice(phraseFrom, phraseTo);
          out.push({
            from: offset + phraseFrom,
            to: offset + phraseTo,
            kind: 'spelling',
            rule: 'IdKataBaku',
            message: `Bentuk baku menurut EYD V adalah “${fix}”.`,
            suggestions: [matchPhraseCase(orig, fix)],
          });
          for (let k = 0; k < n; k++) consumedForBaku.add(i + k);
          break;
        }
      }
    }

    for (let i = 0; i < tokens.length; i++) {
      if (consumedForBaku.has(i)) continue;
      const tok = tokens[i];
      if (isInDialogue(tok.from, tok.to, dialogueMask)) continue;
      if (opts.customWords.has(tok.lower)) continue;
      const fix = rules.kataBaku.get(tok.lower);
      if (fix) {
        out.push({
          from: offset + tok.from,
          to: offset + tok.to,
          kind: 'spelling',
          rule: 'IdKataBaku',
          message: `Bentuk baku menurut EYD V adalah “${fix}”.`,
          suggestions: [matchCase(tok.raw, fix)],
        });
      }
    }
  }

  if (!opts.ignoredRules.has('IdDiPrefix')) {
    for (let i = 0; i < tokens.length; i++) {
      const tok = tokens[i];
      if (opts.customWords.has(tok.lower)) continue;

      if (!tok.hasHyphen && tok.lower.startsWith('di') && tok.lower.length >= 5 && !rules.diValidWords.has(tok.lower)) {
        const rest = tok.lower.slice(2);
        let matched = rules.diLocations.has(rest);
        if (!matched) {
          for (const suf of POSSESSIVE_SUFFIXES) {
            if (rest.endsWith(suf) && rest.length > suf.length + 2) {
              const root = rest.slice(0, rest.length - suf.length);
              if (rules.diLocations.has(root)) {
                matched = true;
                break;
              }
            }
          }
        }
        if (matched) {
          const restRaw = tok.raw.slice(2);
          const prefixRaw = tok.raw.slice(0, 2);
          out.push({
            from: offset + tok.from,
            to: offset + tok.to,
            kind: 'spelling',
            rule: 'IdDiPrefix',
            message: `Kata depan “di” yang menunjukkan tempat ditulis terpisah: “${prefixRaw} ${restRaw}”.`,
            suggestions: [`${prefixRaw} ${restRaw}`],
          });
          continue;
        }
      }

      if (tok.lower === 'di' && i + 1 < tokens.length) {
        const next = tokens[i + 1];
        if (!singleSpaceBetween(text, tok, next)) continue;
        if (next.raw[0] >= 'A' && next.raw[0] <= 'Z') continue;
        if (next.hasHyphen || opts.customWords.has(next.lower)) continue;
        if (rules.diLocations.has(next.lower)) continue;
        if (isDiVerbCandidate(next.lower, rules.diVerbs)) {
          const joined = `${tok.raw}${next.raw}`;
          out.push({
            from: offset + tok.from,
            to: offset + next.to,
            kind: 'spelling',
            rule: 'IdDiPrefix',
            message: `Awalan pasif “di-” ditulis serangkai dengan kata kerjanya: “${joined}”.`,
            suggestions: [joined],
          });
        }
      }
    }
  }

  if (!opts.ignoredRules.has('IdPleonasm')) {
    for (let i = 0; i < tokens.length; i++) {
      let hitPhrase = false;
      for (let n = Math.min(rules.maxPleonasmLen, tokens.length - i); n >= 2; n--) {
        let contiguous = true;
        for (let k = 0; k < n - 1; k++) {
          if (!singleSpaceBetween(text, tokens[i + k], tokens[i + k + 1])) {
            contiguous = false;
            break;
          }
        }
        if (!contiguous) continue;
        const joined = tokens
          .slice(i, i + n)
          .map((t) => t.lower)
          .join(' ');
        const fix = rules.pleonasms.get(joined);
        if (fix) {
          if (
            DIRECTIONAL_PLEONASMS.has(joined) &&
            i + n < tokens.length &&
            singleSpaceBetween(text, tokens[i + n - 1], tokens[i + n])
          ) {
            continue;
          }
          const orig = text.slice(tokens[i].from, tokens[i + n - 1].to);
          out.push({
            from: offset + tokens[i].from,
            to: offset + tokens[i + n - 1].to,
            kind: 'grammar',
            rule: 'IdPleonasm',
            message: `Frasa ini berlebihan (pleonasme). Cukup gunakan “${fix}”.`,
            suggestions: [matchPhraseCase(orig, fix)],
          });
          hitPhrase = true;
          break;
        }
      }
      if (hitPhrase) continue;

      if (i + 1 < tokens.length && rules.pluralQuantifiers.has(tokens[i].lower) && singleSpaceBetween(text, tokens[i], tokens[i + 1])) {
        const next = tokens[i + 1];
        if (!rules.lexicalReduplications.has(next.lower)) {
          const base = isSimpleReduplication(next.lower);
          if (base) {
            const baseRaw = next.raw.slice(0, base.length);
            const sug = `${tokens[i].raw} ${baseRaw}`;
            out.push({
              from: offset + tokens[i].from,
              to: offset + next.to,
              kind: 'grammar',
              rule: 'IdPleonasm',
              message: `Kata “${tokens[i].raw}” sudah bermakna jamak; tidak perlu kata ulang. Gunakan “${sug}”.`,
              suggestions: [sug],
            });
            continue;
          }
        }
      }

      if (
        i + 2 < tokens.length &&
        (tokens[i].lower === 'sangat' || tokens[i].lower === 'amat') &&
        tokens[i + 2].lower === 'sekali' &&
        singleSpaceBetween(text, tokens[i], tokens[i + 1]) &&
        singleSpaceBetween(text, tokens[i + 1], tokens[i + 2])
      ) {
        const adjRaw = tokens[i + 1].raw;
        const optA = `${tokens[i].raw} ${adjRaw}`;
        const optB = matchPhraseCase(tokens[i].raw, `${adjRaw} ${tokens[i + 2].raw}`);
        out.push({
          from: offset + tokens[i].from,
          to: offset + tokens[i + 2].to,
          kind: 'grammar',
          rule: 'IdPleonasm',
          message: `Bentuk “${tokens[i].lower} … sekali” berlebihan; pilih salah satu penegas saja.`,
          suggestions: [optA, optB],
        });
        continue;
      }

      if (
        i + 1 < tokens.length &&
        tokens[i].lower === 'paling' &&
        singleSpaceBetween(text, tokens[i], tokens[i + 1]) &&
        SUPERLATIVE_TER.has(tokens[i + 1].lower)
      ) {
        const terWord = tokens[i + 1].raw;
        const sug = matchPhraseCase(tokens[i].raw, terWord);
        out.push({
          from: offset + tokens[i].from,
          to: offset + tokens[i + 1].to,
          kind: 'grammar',
          rule: 'IdPleonasm',
          message: `Awalan “ter-” sudah bermakna paling; cukup gunakan “${sug}”.`,
          suggestions: [sug],
        });
      }
    }
  }

  if (!opts.ignoredRules.has('IdRepeatedWord')) {
    for (let i = 0; i + 1 < tokens.length; i++) {
      const a = tokens[i];
      const b = tokens[i + 1];
      if (a.hasHyphen || b.hasHyphen) continue;
      if (a.lower.length < 2 || a.lower !== b.lower) continue;
      if (!singleSpaceBetween(text, a, b)) continue;
      const suggestions = NON_REDUPLICATED_FUNC.has(a.lower)
        ? [a.raw]
        : [`${a.raw}-${b.raw.toLowerCase()}`, a.raw];
      out.push({
        from: offset + a.from,
        to: offset + b.to,
        kind: 'style',
        rule: 'IdRepeatedWord',
        message: `Kata “${a.raw}” tertulis dua kali berturut-turut.`,
        suggestions,
      });
    }
  }

  if (!opts.ignoredRules.has('IdCrutchWord')) {
    const hitsByKey = new Map<string, { from: number; to: number; raw: string }[]>();
    const consumedForCrutch = new Set<number>();
    for (let i = 0; i < tokens.length; i++) {
      if (consumedForCrutch.has(i)) continue;
      const tok = tokens[i];
      if (isInDialogue(tok.from, tok.to, dialogueMask)) continue;

      let matchedPhrase = false;
      for (let n = Math.min(rules.maxCrutchPhraseLen, tokens.length - i); n >= 2; n--) {
        let contiguous = true;
        for (let k = 0; k < n - 1; k++) {
          if (!singleSpaceBetween(text, tokens[i + k], tokens[i + k + 1])) {
            contiguous = false;
            break;
          }
        }
        if (!contiguous) continue;
        const phraseFrom = tokens[i].from;
        const phraseTo = tokens[i + n - 1].to;
        if (isInDialogue(phraseFrom, phraseTo, dialogueMask)) continue;
        const joined = tokens
          .slice(i, i + n)
          .map((t) => t.lower)
          .join(' ');
        if (rules.crutchPhrases.has(joined)) {
          const list = hitsByKey.get(joined) ?? [];
          list.push({ from: phraseFrom, to: phraseTo, raw: text.slice(phraseFrom, phraseTo) });
          hitsByKey.set(joined, list);
          for (let k = 0; k < n; k++) consumedForCrutch.add(i + k);
          matchedPhrase = true;
          break;
        }
      }
      if (!matchedPhrase && rules.crutchSingle.has(tok.lower)) {
        const list = hitsByKey.get(tok.lower) ?? [];
        list.push({ from: tok.from, to: tok.to, raw: tok.raw });
        hitsByKey.set(tok.lower, list);
      }
    }

    for (const [, list] of hitsByKey) {
      if (opts.preset === 'fiction' && list.length < 2) continue;
      const toFlag = opts.preset === 'fiction' ? list.slice(1) : list;
      for (const h of toFlag) {
        out.push({
          from: offset + h.from,
          to: offset + h.to,
          kind: 'style',
          rule: 'IdCrutchWord',
          message: `Kata tumpuan “${h.raw}” sering melemahkan ritme prosa; pertimbangkan variasi atau langsung ke aksi.`,
          suggestions: [],
        });
      }
    }
  }

  if (opts.preset === 'standard' && !opts.ignoredRules.has('IdEchoWord')) {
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
        out.push({
          from: offset + tok.from,
          to: offset + tok.to,
          kind: 'style',
          rule: 'IdEchoWord',
          message: `Kata “${tok.raw}” baru saja muncul berdekatan; pertimbangkan sinonim dari tesaurus.`,
          suggestions: [],
        });
      }
      lastSeen.set(tok.lower, narrIdx);
    }
  }

  return out;
}
