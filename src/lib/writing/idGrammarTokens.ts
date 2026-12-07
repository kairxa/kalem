export interface IdToken {
  raw: string;
  lower: string;
  from: number;
  to: number;
  hasHyphen: boolean;
}

export interface TextSpan {
  from: number;
  to: number;
}

const POSSESSIVE_SUFFIXES = ['nya', 'ku', 'mu'] as const;

export function isWordChar(code: number): boolean {
  return (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
}

function isWordOrDigit(code: number): boolean {
  return isWordChar(code) || (code >= 48 && code <= 57);
}

export function tokenizeIndonesian(text: string): IdToken[] {
  const out: IdToken[] = [];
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

export function findDialogueSpans(text: string): { spans: TextSpan[]; unclosedAt: number | null } {
  const spans: TextSpan[] = [];
  let openStraight = -1;
  let openCurly = -1;

  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (ch === '"') {
      if (openStraight < 0) {
        if (i === 0 || !isWordOrDigit(text.charCodeAt(i - 1))) openStraight = i;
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

export function buildDialogueMask(len: number, spans: readonly TextSpan[]): Uint8Array {
  const mask = new Uint8Array(len);
  for (const s of spans) {
    const end = Math.min(len, s.to);
    for (let i = Math.max(0, s.from); i < end; i++) mask[i] = 1;
  }
  return mask;
}

export function isInDialogue(from: number, to: number, mask: Uint8Array): boolean {
  if (from < 0 || to <= from || to > mask.length) return false;
  return mask[from] === 1 && mask[to - 1] === 1;
}

export function singleSpaceBetween(text: string, a: IdToken, b: IdToken): boolean {
  return b.from > a.to && text.slice(a.to, b.from) === ' ';
}

export function areContiguous(text: string, tokens: readonly IdToken[], start: number, count: number): boolean {
  for (let k = 0; k < count - 1; k++) {
    if (!singleSpaceBetween(text, tokens[start + k], tokens[start + k + 1])) return false;
  }
  return true;
}

export function joinedLower(tokens: readonly IdToken[], start: number, count: number): string {
  return tokens
    .slice(start, start + count)
    .map((t) => t.lower)
    .join(' ');
}

export function markRange(set: Set<number>, start: number, count: number): void {
  for (let k = 0; k < count; k++) set.add(start + k);
}

export function matchPhraseCase(original: string, replacement: string): string {
  if (!original || !replacement) return replacement;
  if (original[0] >= 'A' && original[0] <= 'Z' && replacement[0] >= 'a' && replacement[0] <= 'z') {
    return replacement[0].toUpperCase() + replacement.slice(1);
  }
  return replacement;
}

export function isSimpleReduplication(lower: string): string | null {
  const dash = lower.indexOf('-');
  if (dash <= 1 || dash !== lower.lastIndexOf('-')) return null;
  const left = lower.slice(0, dash);
  const right = lower.slice(dash + 1);
  return left === right ? left : null;
}

export function hasStemInSet(lower: string, words: ReadonlySet<string>): boolean {
  if (words.has(lower)) return true;
  for (const suf of POSSESSIVE_SUFFIXES) {
    if (lower.endsWith(suf) && lower.length > suf.length + 2) {
      if (words.has(lower.slice(0, lower.length - suf.length))) return true;
    }
  }
  return false;
}
