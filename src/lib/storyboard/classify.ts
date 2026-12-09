import type { BlockKind, RoughRef, ScriptLine, SpreadMeta } from './ast';
import { trimAsciiWs, trimEndAsciiWs, trimStartAsciiWs, type RawLine } from './mask';

const RESERVED_NON_SPEAKERS = new Set([
  'NOTE',
  'TODO',
  'FIXME',
  'BG',
  'BGM',
  'CUT',
  'FX',
  'TITLE',
  'END',
  'SCENE',
  'PANEL',
  'PAGE',
  'SPREAD',
  'CLOSE-UP',
  'CLOSEUP',
  'EXT',
  'INT',
  'POV',
  'ANGLE',
  'SHOT',
  'INSERT',
  'ESTABLISHING',
  'WIDE',
  'MEDIUM',
  'PAN',
  'ZOOM',
  'TRACKING',
  'MONTAGE',
  'FLASHBACK',
  'TRANSITION',
  'CATATAN',
  'LATAR',
  'ADEGAN',
  'HALAMAN',
  '背景',
  '場所',
  '時間',
  '場面',
  'シーン',
  '効果音',
  'モノローグ',
  'ナレーション',
  '回想',
  '注',
  '備考',
  'ト書き',
]);

const RE_UPPER = /\p{Uppercase}/u;
const RE_LOWER = /\p{Lowercase}/u;
const RE_ALPHA = /\p{Alphabetic}/u;
const RE_SPACE = /\p{White_Space}/u;
const RE_ASCII = /^[\x00-\x7f]*$/;
const RE_CJK_PUNCT = /[、。「」（）]/;

function stripTrailingAtx(s: string): string {
  const trimmed = trimEndAsciiWs(s);
  let end = trimmed.length;
  while (end > 0 && trimmed.charCodeAt(end - 1) === 35) end--;
  if (end === trimmed.length) return trimmed;
  if (end === 0) return '';
  const prev = trimmed.charCodeAt(end - 1);
  return prev === 32 || prev === 9 ? trimEndAsciiWs(trimmed.slice(0, end)) : trimmed;
}

function parseHeaderLabel(tail: string): { ok: true; label: string | null } | { ok: false } {
  if (tail.startsWith(' ') || tail.startsWith('\t')) {
    const afterWs = trimStartAsciiWs(tail);
    if (afterWs.startsWith('-') && !afterWs.startsWith('--')) {
      const afterDash = afterWs.slice(1);
      if (afterDash.startsWith(' ') || afterDash.startsWith('\t')) {
        const cleaned = trimAsciiWs(afterDash);
        return { ok: true, label: cleaned.length > 0 ? cleaned : null };
      }
    }
  }
  const trimmed = trimStartAsciiWs(tail);
  const afterSep = trimmed.startsWith('—')
    ? trimmed.slice(1)
    : trimmed.startsWith('--')
      ? trimmed.slice(2)
      : trimmed.startsWith(':')
        ? trimmed.slice(1)
        : null;
  if (afterSep === null) return { ok: false };
  const cleaned = trimAsciiWs(afterSep);
  return { ok: true, label: cleaned.length > 0 ? cleaned : null };
}

export function parseBlockHeader(line: string): [BlockKind, string | null] | null {
  let lead = 0;
  while (lead < line.length && line.charCodeAt(lead) === 32) lead++;
  if (lead > 3) return null;
  const after = line.slice(lead);
  if (!after.startsWith('##')) return null;
  const rest0 = after.slice(2);
  if (!rest0.startsWith(' ') && !rest0.startsWith('\t')) return null;
  const rest = stripTrailingAtx(trimAsciiWs(rest0));
  const hit: [BlockKind, string] | null = rest.startsWith('Page')
    ? ['page', rest.slice(4)]
    : rest.startsWith('Spread')
      ? ['spread', rest.slice(6)]
      : rest.startsWith('Blank')
        ? ['blank', rest.slice(5)]
        : null;
  if (!hit) return null;
  const [kind, tail] = hit;
  if (tail.length === 0) return [kind, null];
  const parsed = parseHeaderLabel(tail);
  return parsed.ok ? [kind, parsed.label] : null;
}

export function parsePanelHeader(line: string): { ok: true; label: string | null } | null {
  let lead = 0;
  while (lead < line.length && line.charCodeAt(lead) === 32) lead++;
  if (lead > 3) return null;
  const after = line.slice(lead);
  if (!after.startsWith('###')) return null;
  const rest0 = after.slice(3);
  if (!rest0.startsWith(' ') && !rest0.startsWith('\t')) return null;
  const rest = stripTrailingAtx(trimAsciiWs(rest0));
  if (!rest.startsWith('Panel')) return null;
  const tail = rest.slice(5);
  if (tail.length === 0) return { ok: true, label: null };
  const first = tail[0];
  if (first !== ' ' && first !== '\t' && first !== '—' && first !== ':' && !tail.startsWith('--')) {
    return null;
  }
  const label = trimAsciiWs(tail);
  return { ok: true, label: label.length > 0 ? label : null };
}

export function parseSpreadMetaLine(line: string): SpreadMeta | null {
  const t = trimAsciiWs(line);
  if (!t.startsWith('<!--') || !t.endsWith('-->')) return null;
  const inner = trimAsciiWs(t.slice(4, -3));
  if (!inner.startsWith('spread-meta:')) return null;
  try {
    const parsed = JSON.parse(trimAsciiWs(inner.slice('spread-meta:'.length)));
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return null;
    const out: SpreadMeta = {};
    if (typeof parsed.lead_label === 'string') out.lead_label = parsed.lead_label;
    if (typeof parsed.trail_label === 'string') out.trail_label = parsed.trail_label;
    if (parsed.rough_side === 'leading' || parsed.rough_side === 'trailing') {
      out.rough_side = parsed.rough_side;
    }
    return out;
  } catch {
    return null;
  }
}

function isQuotedTitle(s: string): boolean {
  return (
    s.length >= 2 &&
    ((s.startsWith('"') && s.endsWith('"')) || (s.startsWith("'") && s.endsWith("'")))
  );
}

function parseImageDest(trimmed: string): string | null {
  if (trimmed.startsWith('<')) {
    const close = trimmed.indexOf('>');
    if (close <= 1) return null;
    const afterAngle = trimAsciiWs(trimmed.slice(close + 1));
    if (afterAngle.length > 0 && !isQuotedTitle(afterAngle)) return null;
    return trimmed.slice(1, close);
  }
  for (let i = 0; i < trimmed.length; i++) {
    const c = trimmed.charCodeAt(i);
    if (c !== 32 && c !== 9) continue;
    const tail = trimAsciiWs(trimmed.slice(i));
    return isQuotedTitle(tail) ? trimmed.slice(0, i) : null;
  }
  return trimmed;
}

function findAltEnd(rest: string): number {
  let depth = 0;
  for (let i = 0; i < rest.length; i++) {
    const ch = rest[i];
    if (ch === '\\' && i + 1 < rest.length) {
      i++;
      continue;
    }
    if (ch === '[') depth++;
    else if (ch === ']') {
      if (depth === 0) return i;
      depth--;
    }
  }
  return -1;
}

export function parseStandaloneImage(line: string, from: number, to: number): RoughRef | null {
  const t = trimAsciiWs(line);
  if (!t.startsWith('![')) return null;
  const rest = t.slice(2);
  const altEnd = findAltEnd(rest);
  if (altEnd === -1) return null;
  const after = rest.slice(altEnd + 1);
  if (!after.startsWith('(') || !after.endsWith(')')) return null;
  const trimmed = trimAsciiWs(after.slice(1, -1));
  if (trimmed.length === 0) return null;
  const path = parseImageDest(trimmed);
  return path ? { alt: rest.slice(0, altEnd), path, from, to } : null;
}

export function isContinuationIndent(line: string): boolean {
  let spaces = 0;
  while (spaces < line.length && line.charCodeAt(spaces) === 32) spaces++;
  if (spaces < 2 || spaces > 3) return false;
  const rest = line.slice(spaces);
  return rest.length > 0 && !rest.startsWith(' ') && !rest.startsWith('\t');
}

export function endsWithHardBreak(line: string): boolean {
  const t = trimEndAsciiWs(line);
  let slashes = 0;
  for (let i = t.length - 1; i >= 0 && t.charCodeAt(i) === 92; i--) slashes++;
  return slashes % 2 === 1;
}

function extractLeadingCues(line: string): [string[], string] {
  const cues: string[] = [];
  let rest = trimAsciiWs(line);
  while (rest.startsWith('[')) {
    const close = rest.indexOf(']', 1);
    if (close === -1) break;
    const token = rest.slice(1, close);
    if (token.length < 1 || token.length > 24 || !/^[a-z0-9_-]+$/.test(token)) break;
    const afterClose = rest.slice(close + 1);
    if (afterClose.length > 0 && !afterClose.startsWith(' ') && !afterClose.startsWith('\t')) break;
    cues.push(token);
    rest = trimStartAsciiWs(afterClose);
  }
  return [cues, rest];
}

function findUnescapedDelimiter(line: string): [number, ':' | '：'] | null {
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (ch === '\\') {
      i++;
      continue;
    }
    if (ch === ':') return line.startsWith('://', i) ? null : [i, ':'];
    if (ch === '：') return [i, '：'];
  }
  return null;
}

function toAsciiUpper(s: string): string {
  return s.replace(/[a-z]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 32));
}

function eqAsciiIgnoreCase(a: string, b: string): boolean {
  return a.length === b.length && toAsciiUpper(a) === toAsciiUpper(b);
}

function isReservedNonSpeaker(speaker: string): boolean {
  if (RESERVED_NON_SPEAKERS.has(speaker)) return true;
  if (!RE_ASCII.test(speaker)) return false;
  const upper = speaker.toUpperCase();
  return (
    RESERVED_NON_SPEAKERS.has(upper) ||
    upper.startsWith('INT.') ||
    upper.startsWith('EXT.') ||
    /^(?:PANEL|PAGE|SPREAD|SCENE)[ \t]+\d+$/.test(upper)
  );
}

function isValidSpeaker(speaker: string, codexNames: readonly string[]): boolean {
  const count = [...speaker].length;
  if (count === 0 || count > 48 || isReservedNonSpeaker(speaker)) return false;
  const hasUpper = RE_UPPER.test(speaker);
  const hasLower = RE_LOWER.test(speaker);
  if (hasUpper && !hasLower) return true;
  const isCaselessShort =
    RE_ALPHA.test(speaker) &&
    !hasUpper &&
    !hasLower &&
    count <= 8 &&
    !RE_SPACE.test(speaker) &&
    !RE_CJK_PUNCT.test(speaker);
  if (isCaselessShort) return true;
  return codexNames.some((name) => {
    const t = name.trim();
    return t.length > 0 && (t === speaker || eqAsciiIgnoreCase(t, speaker));
  });
}

function parseSpeakerAndModifier(prefix: string): [string, string | undefined] | null {
  const p = trimAsciiWs(prefix);
  if (p.length === 0) return null;
  if (!p.endsWith(')')) return [p, undefined];
  const withoutClose = p.slice(0, -1);
  const openIdx = withoutClose.lastIndexOf('(');
  if (openIdx === -1) return [p, undefined];
  const modifier = trimAsciiWs(withoutClose.slice(openIdx + 1));
  const speaker = trimAsciiWs(withoutClose.slice(0, openIdx));
  const modLen = [...modifier].length;
  return speaker.length > 0 && modLen >= 1 && modLen <= 32 && !modifier.includes('(')
    ? [speaker, modifier]
    : [p, undefined];
}

function isBlockedTarget(target: string): boolean {
  if (target.length === 0) return true;
  const first = target[0];
  return (
    first === '#' ||
    first === '>' ||
    first === '`' ||
    first === '!' ||
    target.startsWith('- ') ||
    target.startsWith('* ') ||
    target.startsWith('[^') ||
    /^\d+:\d/.test(target)
  );
}

function tryClassifyPrefixed(
  line: RawLine,
  cues: string[],
  target: string,
  codexNames: readonly string[],
): ScriptLine | null {
  if (isBlockedTarget(target)) return null;
  const found = findUnescapedDelimiter(target);
  if (!found) return null;
  const [delimIdx, delim] = found;
  const prefix = trimAsciiWs(target.slice(0, delimIdx));
  const after = trimStartAsciiWs(target.slice(delimIdx + delim.length));
  if (prefix.length === 0 || after.length === 0) return null;
  if (eqAsciiIgnoreCase(prefix, 'SFX')) {
    return {
      kind: 'sfx',
      raw: line.text,
      eol: line.eol,
      from: line.from,
      to: line.to,
      cues,
      delimiter: delim,
      text: after,
      continuation_raws: [],
    };
  }
  if (eqAsciiIgnoreCase(prefix, 'CAPTION') || eqAsciiIgnoreCase(prefix, 'NARRATION')) {
    return {
      kind: 'caption',
      raw: line.text,
      eol: line.eol,
      from: line.from,
      to: line.to,
      cues,
      delimiter: delim,
      text: after,
      continuation_raws: [],
    };
  }
  const parsed = parseSpeakerAndModifier(prefix);
  if (!parsed || !isValidSpeaker(parsed[0], codexNames)) return null;
  return {
    kind: 'dialogue',
    raw: line.text,
    eol: line.eol,
    from: line.from,
    to: line.to,
    cues,
    speaker: parsed[0],
    ...(parsed[1] !== undefined ? { modifier: parsed[1] } : {}),
    delimiter: delim,
    text: after,
    continuation_raws: [],
  };
}

export function classifyScriptLine(line: RawLine, codexNames: readonly string[]): ScriptLine {
  const trimmed = trimAsciiWs(line.text);
  if (trimmed.length === 0) {
    return {
      kind: 'blank',
      raw: line.text,
      eol: line.eol,
      from: line.from,
      to: line.to,
      cues: [],
      text: '',
      continuation_raws: [],
    };
  }
  const [cues, rest] = extractLeadingCues(trimmed);
  const target = cues.length === 0 ? trimmed : rest;
  const hit = tryClassifyPrefixed(line, cues, target, codexNames);
  if (hit) return hit;
  return {
    kind: 'beat',
    raw: line.text,
    eol: line.eol,
    from: line.from,
    to: line.to,
    cues,
    text: rest,
    continuation_raws: [],
  };
}
