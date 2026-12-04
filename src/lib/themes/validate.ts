import darkJson from './builtin/utsuwa-dark.json';
import lightJson from './builtin/utsuwa-light.json';
import { contrast, parseColor, parseLength, type Rgb } from './color';
import {
  GLASS_MIN_ALPHA,
  GLASS_TOKENS,
  RESERVED_THEME_IDS,
  THEME_ID,
  THEME_MAX_BYTES,
  TOKENS,
  type TokenSpec,
} from './tokens';

export type ThemeBase = 'dark' | 'light';
type ThemeSource = 'builtin' | 'community';

type FatalCode = 'too_large' | 'not_utf8' | 'unreadable' | 'not_json' | 'not_object' | 'bad_id' | 'builtin_id' | 'duplicate_id';
type WarningCode = 'bad_version' | 'bad_base' | 'bad_name' | 'unknown_key' | 'bad_value' | 'alpha' | 'missing' | 'low_contrast';

export interface ThemeProblem {
  level: 'error' | 'warning';
  code: FatalCode | WarningCode;
  key?: string;
  on?: string;
  ratio?: string;
}

export interface Theme {
  id: string;
  name: { en: string; id: string };
  base: ThemeBase;
  author: string | null;
  tokens: Readonly<Record<string, string>>;
  glass: Readonly<Record<string, string>> | null;
  source: ThemeSource;
  file: string | null;
}

export interface ParseContext {
  source: ThemeSource;
  file?: string;
  takenIds?: readonly string[];
}

export interface ParseResult {
  theme: Theme | null;
  problems: ThemeProblem[];
}

export interface ParseDeps {
  color: typeof parseColor;
}
const DEPS: ParseDeps = { color: parseColor };

const TOP_KEYS = new Set(['kalem_theme', 'id', 'name', 'base', 'author', 'tokens', 'glass']);
const NAME_MAX = 40;
const AUTHOR_MAX = 80;
const CONTRAST_INKS = ['ink', 'ink-2', 'ink-3'];
const CONTRAST_GROUNDS = ['bg', 'bg-drawer'];
const MIN_CONTRAST = 4.5;

function canonical(raw: Record<string, string>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const spec of TOKENS) {
    if (!Object.hasOwn(raw, spec.name)) continue;
    const v = spec.kind === 'color' ? parseColor(raw[spec.name])?.css : parseLength(raw[spec.name], spec.range!);
    if (v) out[spec.name] = v;
  }
  return out;
}

export const BASE_TOKENS: Readonly<Record<ThemeBase, Readonly<Record<string, string>>>> = {
  dark: canonical(darkJson.tokens),
  light: canonical(lightJson.tokens),
};

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);

function cleanText(v: unknown, max: number): string | null {
  if (typeof v !== 'string') return null;
  // eslint-disable-next-line no-control-regex
  const s = [...v.replace(/[\u0000-\u001f\u007f-\u009f‎‏‪-‮⁦-⁩]/g, '').trim()].slice(0, max).join('').trim();
  return s || null;
}

const byteLength = (s: string) => new TextEncoder().encode(s).length;

export function fileProblem(code: 'too_large' | 'not_utf8' | 'unreadable'): ThemeProblem {
  return { level: 'error', code };
}

export function parseTheme(text: string, ctx: ParseContext, deps: ParseDeps = DEPS): ParseResult {
  const fatal = (code: FatalCode, key?: string): ParseResult => ({ theme: null, problems: [{ level: 'error', code, ...(key ? { key } : {}) }] });
  if (typeof text !== 'string') return fatal('not_object');
  if (text.length > THEME_MAX_BYTES || byteLength(text) > THEME_MAX_BYTES) return fatal('too_large');
  const body = text.startsWith('﻿') ? text.slice(1) : text;

  let doc: unknown;
  try {
    doc = JSON.parse(body);
  } catch {
    return fatal('not_json');
  }
  if (!isObject(doc)) return fatal('not_object');

  const has = (o: Record<string, unknown>, k: string) => Object.hasOwn(o, k);
  const id = has(doc, 'id') ? doc.id : undefined;
  if (typeof id !== 'string' || !THEME_ID.test(id)) return fatal('bad_id', 'id');
  if (ctx.source === 'community' && RESERVED_THEME_IDS.includes(id)) return fatal('builtin_id', 'id');
  if (ctx.takenIds?.includes(id)) return fatal('duplicate_id', 'id');

  const problems: ThemeProblem[] = [];
  const warn = (code: WarningCode, key?: string, extra: Partial<ThemeProblem> = {}) =>
    problems.push({ level: 'warning', code, ...(key !== undefined ? { key } : {}), ...extra });

  for (const k of Object.keys(doc)) if (!TOP_KEYS.has(k)) warn('unknown_key', k);
  if (!has(doc, 'kalem_theme') || doc.kalem_theme !== 1) warn('bad_version', 'kalem_theme');

  const rawName = has(doc, 'name') ? doc.name : undefined;
  let en: string | null = null;
  let idn: string | null = null;
  if (isObject(rawName)) {
    en = has(rawName, 'en') ? cleanText(rawName.en, NAME_MAX) : null;
    idn = has(rawName, 'id') ? cleanText(rawName.id, NAME_MAX) : null;
  } else {
    en = idn = cleanText(rawName, NAME_MAX);
  }
  if (!en && !idn) warn('bad_name', 'name');
  const name = { en: en ?? idn ?? id, id: idn ?? en ?? id };

  const rawBase = has(doc, 'base') ? doc.base : undefined;
  const base: ThemeBase = rawBase === 'dark' || rawBase === 'light' ? rawBase : 'dark';
  if (base !== rawBase) warn('bad_base', 'base');

  const author = has(doc, 'author') ? cleanText(doc.author, AUTHOR_MAX) : null;

  const readBlock = (raw: Record<string, unknown>, specs: readonly TokenSpec[], prefix: string): Map<string, string> => {
    const out = new Map<string, string>();
    const names = new Set(specs.map((s) => s.name));
    for (const k of Object.keys(raw)) if (!names.has(k)) warn('unknown_key', prefix + k);
    for (const s of specs) {
      const key = prefix + s.name;
      if (!has(raw, s.name)) {
        if (s.required) warn('missing', key);
        continue;
      }
      const v = raw[s.name];
      if (s.kind === 'length') {
        const len = parseLength(v, s.range!);
        if (len) out.set(s.name, len);
        else warn('bad_value', key);
        continue;
      }
      const c = deps.color(v);
      if (!c) warn('bad_value', key);
      else if (c.alpha < 1 && !s.alpha) warn('alpha', key);
      else if (prefix && s.name.startsWith('bg-') && c.alpha < GLASS_MIN_ALPHA) warn('bad_value', key);
      else out.set(s.name, c.css);
    }
    return out;
  };

  const rawTokens = has(doc, 'tokens') ? doc.tokens : undefined;
  if (rawTokens !== undefined && !isObject(rawTokens)) warn('bad_value', 'tokens');
  const tokens = readBlock(isObject(rawTokens) ? rawTokens : {}, TOKENS, '');
  const rawGlass = has(doc, 'glass') ? doc.glass : undefined;
  if (rawGlass !== undefined && rawGlass !== null && !isObject(rawGlass)) warn('bad_value', 'glass');
  const glass = isObject(rawGlass) ? readBlock(rawGlass, GLASS_TOKENS, 'glass.') : null;

  const value = (n: string) => tokens.get(n) ?? BASE_TOKENS[base][n];
  const rgb = (n: string): Rgb | null => parseColor(value(n))?.rgb ?? null;
  for (const ink of CONTRAST_INKS) {
    for (const ground of CONTRAST_GROUNDS) {
      if (!tokens.has(ink) && !tokens.has(ground)) continue;
      const a = rgb(ink);
      const b = rgb(ground);
      if (!a || !b) continue;
      const ratio = contrast(a, b);
      if (ratio < MIN_CONTRAST) warn('low_contrast', ink, { on: ground, ratio: (Math.floor(ratio * 10) / 10).toFixed(1) });
    }
  }

  return {
    theme: {
      id,
      name,
      base,
      author,
      tokens: Object.fromEntries(tokens),
      glass: glass ? Object.fromEntries(glass) : null,
      source: ctx.source,
      file: ctx.file ?? null,
    },
    problems,
  };
}

