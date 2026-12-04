import type { CodexPattern } from '../ipc/types/CodexPattern';

export interface MentionMatch {
  start: number;
  end: number;
  entryId: string;
  pattern: number;
}

const ID_SUFFIXES = ['nya', 'lah', 'kah', 'pun', 'ku', 'mu'] as const;
const ID_SUFFIX_SRC = `(?:${ID_SUFFIXES.map((s) => [...s].map((c) => `[${c}${c.toUpperCase()}]`).join('')).join('|')})?`;

const WORD = /[\p{L}\p{N}]/u;
const LATIN = /\p{Script=Latin}/u;

function isCjk(c: string): boolean {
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

function needsBoundary(c: string | undefined): boolean {
  return !!c && WORD.test(c) && !isCjk(c);
}

const SYNTAX = /[\\^$.*+?()[\]{}|/]/;
const ASCII_LETTER = /^[A-Za-z]$/;
const UPPER = /^\p{Lu}$/u;

function escapeChar(c: string): string {
  return SYNTAX.test(c) ? `\\${c}` : c;
}

function patternSource(p: CodexPattern): string {
  const chars = [...p.text];
  let body = '';
  chars.forEach((c, i) => {
    const exactFirst = p.case === 'auto' && i === 0 && UPPER.test(c);
    if (p.case !== 'sensitive' && !exactFirst && ASCII_LETTER.test(c)) body += `[${c.toLowerCase()}${c.toUpperCase()}]`;
    else body += escapeChar(c);
  });
  const first = chars[0];
  const last = chars[chars.length - 1];
  const left = needsBoundary(first) ? '(?<![\\p{L}\\p{N}])' : '';
  let right = '';
  if (needsBoundary(last)) {
    const suffix = LATIN.test(last) ? ID_SUFFIX_SRC : '';
    right = `(?=${suffix}(?![\\p{L}\\p{N}]))`;
  }
  return left + body + right;
}

export interface Matcher {
  patterns: readonly CodexPattern[];
  regexp: RegExp | null;
  matchAll(text: string, offset?: number): MentionMatch[];
}

export function buildMatcher(patterns: readonly CodexPattern[]): Matcher {
  const regexp = patterns.length ? new RegExp(patterns.map((p) => `(${patternSource(p)})`).join('|'), 'gu') : null;
  return {
    patterns,
    regexp,
    matchAll(text: string, offset = 0): MentionMatch[] {
      if (!regexp) return [];
      const out: MentionMatch[] = [];
      regexp.lastIndex = 0;
      for (let m = regexp.exec(text); m; m = regexp.exec(text)) {
        let i = 1;
        while (m[i] === undefined) i++;
        out.push({ start: offset + m.index, end: offset + m.index + m[0].length, entryId: patterns[i - 1].entry_id, pattern: i - 1 });
        if (m[0].length === 0) regexp.lastIndex++;
      }
      return out;
    },
  };
}

export function mentionCounts(matches: readonly MentionMatch[]): Map<string, { count: number; first: MentionMatch }> {
  const out = new Map<string, { count: number; first: MentionMatch }>();
  for (const m of matches) {
    const old = out.get(m.entryId);
    if (old) old.count++;
    else out.set(m.entryId, { count: 1, first: m });
  }
  return out;
}
