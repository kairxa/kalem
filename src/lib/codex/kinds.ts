import type { CodexKind, CodexKindDef, Ink } from '../ipc';

export const BUILTIN_KINDS = ['character', 'place', 'item', 'lore'] as const;
export type BuiltinKind = (typeof BUILTIN_KINDS)[number];
export type CodexInk = Ink | 'seiji';
export const BUILTIN_INK: Record<BuiltinKind, CodexInk> = { character: 'kaki', place: 'koke', item: 'seiji', lore: 'fuji' };
export const BUILTIN_ICON = { character: 'person', place: 'place', item: 'item', lore: 'lore' } as const;
export const CUSTOM_ICON = 'codex' as const;
export const DEFAULT_INK: Ink = 'nezumi';
export const KIND_INKS: readonly Ink[] = ['ai', 'shu', 'kuchiba', 'nezumi', 'fuji', 'koke', 'kaki', 'akari'];

export type KindKey = string;

export const isBuiltin = (key: KindKey): key is BuiltinKind => (BUILTIN_KINDS as readonly string[]).includes(key);

export const keyOf = (kind: CodexKind, custom?: string | null): KindKey => (kind === 'custom' ? `custom:${custom ?? ''}` : kind);

export const entryKey = (e: { kind: CodexKind; custom_kind?: string | null }): KindKey => keyOf(e.kind, e.custom_kind);

export function trashedKind(from: string | null | undefined): KindKey | null {
  if (!from?.startsWith('codex-')) return null;
  const rest = from.slice('codex-'.length);
  if (rest.startsWith('custom-')) return `custom:${rest.slice('custom-'.length)}`;
  return isBuiltin(rest) ? rest : null;
}

export const templateKey = (t: { for: string; custom_kind?: string | null }): KindKey => (t.for === 'custom' ? `custom:${t.custom_kind ?? ''}` : t.for);

export function pairOf(key: KindKey): { kind: CodexKind; custom_kind: string | null } {
  return key.startsWith('custom:') ? { kind: 'custom', custom_kind: key.slice('custom:'.length) } : { kind: key as CodexKind, custom_kind: null };
}

export const customId = (key: KindKey): string | null => (key.startsWith('custom:') ? key.slice('custom:'.length) : null);

function rankOf(key: KindKey, kinds: readonly CodexKindDef[]): [number, number, string] {
  if (isBuiltin(key)) return [BUILTIN_KINDS.indexOf(key), 0, ''];
  const id = customId(key) ?? key;
  const i = kinds.findIndex((k) => k.id === id);
  return i >= 0 ? [4, i, ''] : [5, 0, id];
}

export function compareKinds(a: KindKey, b: KindKey, kinds: readonly CodexKindDef[]): number {
  const [x, y] = [rankOf(a, kinds), rankOf(b, kinds)];
  return x[0] - y[0] || x[1] - y[1] || (x[2] < y[2] ? -1 : x[2] > y[2] ? 1 : 0);
}

const MAX_NAME = 40;
const BUILTIN_LABELS = ['character', 'characters', 'place', 'places', 'item', 'items', 'lore', 'tokoh', 'tempat', 'benda'];

export function cleanName(name: string): string {
  return name
    .normalize('NFC')
    .replace(/[\p{Cc}​-‏‪-‮⁠-⁤﻿]/gu, ' ')
    .split(/\s+/)
    .filter(Boolean)
    .join(' ');
}

export type NameProblem = 'blank' | 'long' | 'taken';

export function nameProblem(name: string, others: readonly Pick<CodexKindDef, 'name'>[]): NameProblem | null {
  const clean = cleanName(name);
  if (!clean) return 'blank';
  if ([...clean].length > MAX_NAME) return 'long';
  const lower = clean.toLowerCase();
  if (BUILTIN_LABELS.includes(lower) || others.some((k) => k.name.toLowerCase() === lower)) return 'taken';
  return null;
}

export function freeInk(kinds: readonly Pick<CodexKindDef, 'color'>[]): Ink {
  return KIND_INKS.find((i) => !kinds.some((k) => k.color === i)) ?? KIND_INKS[0];
}

const RESERVED = [
  'character', 'characters', 'place', 'places', 'item', 'items', 'lore', 'scene', 'custom', 'con', 'prn', 'aux', 'nul',
  ...[...'0123456789'].flatMap((n) => [`com${n}`, `lpt${n}`]),
];
const MAX_ID = 40;

export function isCustomId(s: string): boolean {
  return s.length > 0 && s.length <= MAX_ID && /^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?$/.test(s) && !RESERVED.includes(s);
}

export function slugForName(name: string, taken: readonly string[]): string {
  let out = '';
  for (const c of name.normalize('NFKD').replace(/\p{M}/gu, '')) {
    if (/^[A-Za-z0-9]$/.test(c)) out += c.toLowerCase();
    else if (!out.endsWith('-')) out += '-';
  }
  let base = out.replace(/^-+|-+$/g, '');
  if (base.length > MAX_ID) {
    base = base.slice(0, MAX_ID);
    const cut = base.lastIndexOf('-');
    if (cut > 0) base = base.slice(0, cut);
    base = base.replace(/-+$/, '');
  }
  if (!base) base = 'kind';
  const free = (s: string) => !RESERVED.includes(s) && !taken.some((t) => t.toLowerCase() === s.toLowerCase());
  if (free(base)) return base;
  for (let n = 2; ; n++) {
    const suffix = `-${n}`;
    const s = `${base.slice(0, MAX_ID - suffix.length).replace(/-+$/, '')}${suffix}`;
    if (free(s)) return s;
  }
}
