import { ASSETS_DIR, isImagePath, resolveAsset } from '../lib/assets';
import { maskCritic } from '../lib/codex/critic';
import { buildMatcher, mentionCounts, type Matcher, type MentionMatch } from '../lib/codex/matcher';
import { buildPatterns } from '../lib/codex/patterns';
import type { Alias } from '../lib/ipc/types/Alias';
import type { AliasCase } from '../lib/ipc/types/AliasCase';
import type { CodexEntry } from '../lib/ipc/types/CodexEntry';
import type { CodexKind } from '../lib/ipc/types/CodexKind';
import type { CodexKindDef } from '../lib/ipc/types/CodexKindDef';
import { compareKinds, entryKey, isCustomId, trashedKind } from '../lib/codex/kinds';
import type { CodexPattern } from '../lib/ipc/types/CodexPattern';
import type { EntryName } from '../lib/ipc/types/EntryName';
import type { FamilyLink } from '../lib/ipc/types/FamilyLink';
import type { FamilyRelation } from '../lib/ipc/types/FamilyRelation';
import type { Ink } from '../lib/ipc/types/Ink';
import type { TemplateFor } from '../lib/ipc/types/TemplateFor';
import type { TemplateInfo } from '../lib/ipc/types/TemplateInfo';
import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';
import { splitFront } from './mock-conflicts';
import { INKS, isObj, text } from './mock-fields';
import { flowValue, plain, renderPairs } from './mock-front';

export { flowValue, plain };
import { parseYaml } from './mock-yaml';

export const CODEX_KINDS: CodexKind[] = ['character', 'place', 'item', 'lore'];
export type MockKind = string;
const CASES: AliasCase[] = ['auto', 'sensitive', 'insensitive'];

export const kindDir = (k: MockKind) => (k.startsWith('custom:') ? `codex/custom/${k.slice(7)}` : k === 'lore' ? 'codex/lore' : `codex/${k}s`);
export function kindOfPath(path: string): MockKind | null {
  const c = /^codex\/custom\/([^/]+)\/.+\.md$/.exec(path);
  if (c) return isCustomId(c[1]) ? `custom:${c[1]}` : null;
  const m = /^codex\/(characters|places|items|lore)\/.+\.md$/.exec(path);
  return m ? ((m[1] === 'lore' ? 'lore' : m[1].slice(0, -1)) as CodexKind) : null;
}
export const trashedFrom = (k: MockKind) => (k.startsWith('custom:') ? `codex-custom-${k.slice(7)}` : `codex-${k}`);
export const kindOfTrashedFrom = (s: string | null): MockKind | null => trashedKind(s);

export interface CodexData {
  kind: MockKind;
  aliases: Alias[];
  summary: string | null;
  tint: Ink | null;
  portrait: string | null;
  portrait_focus: [number, number] | null;
  link: boolean;
  family: JsonValue | null;
  name: Record<string, JsonValue> | null;
  extra: [string, JsonValue][];
}

export function aliasValue(a: Alias): JsonValue {
  if (a.case === 'auto' && !a.disabled) return a.text;
  return { text: a.text, ...(a.case !== 'auto' ? { case: a.case } : {}), ...(a.disabled ? { disabled: true } : {}) };
}

export function readAliases(v: unknown): Alias[] {
  const list = Array.isArray(v) ? v : v === null || v === undefined ? [] : [v];
  const out: Alias[] = [];
  for (const x of list) {
    let t: string | null = null;
    let c: AliasCase = 'auto';
    let disabled = false;
    if (isObj(x)) {
      t = text(x.text);
      if (typeof x.case === 'string' && CASES.includes(x.case as AliasCase)) c = x.case as AliasCase;
      disabled = x.disabled === true;
    } else t = text(x);
    if (t === null || !t.trim()) continue;
    out.push({ text: t, case: c, disabled });
  }
  return out;
}

export const readTint = (v: unknown): Ink | null => {
  const t = text(v)?.trim().toLowerCase();
  return t && (INKS as string[]).includes(t) ? (t as Ink) : null;
};

export function readPortrait(v: unknown): string | null {
  if (typeof v !== 'string') return null;
  const s = v.trim();
  if (!s) return null;
  const resolved = resolveAsset('codex/entry.md', s);
  if (!resolved || !resolved.startsWith(`${ASSETS_DIR}/`) || !isImagePath(resolved)) return null;
  return resolved;
}

const roundFocus = (n: number) => Math.round(Math.min(1, Math.max(0, n)) * 100) / 100;

export function readPortraitFocus(v: unknown): [number, number] | null {
  if (!Array.isArray(v) || v.length !== 2) return null;
  const [x, y] = v;
  if (typeof x !== 'number' || typeof y !== 'number' || !Number.isFinite(x) || !Number.isFinite(y)) return null;
  return [roundFocus(x), roundFocus(y)];
}

const ENTRY_KEYS = ['id', 'title', 'kind', 'aliases', 'summary', 'tint', 'portrait', 'portrait_focus', 'link', 'name', 'family', 'meta', 'trashed_from'];
export const DOC_KEYS = ['label', 'status', 'synopsis', 'keywords', 'target', 'type'];

export function readEntry(y: Record<string, unknown>, kind: MockKind): CodexData {
  const s = text(y.summary);
  const portrait = readPortrait(y.portrait);
  return {
    kind,
    aliases: readAliases(y.aliases),
    summary: s?.trim() ? s : null,
    tint: readTint(y.tint),
    portrait,
    portrait_focus: portrait ? readPortraitFocus(y.portrait_focus) : null,
    link: y.link !== false,
    family: y.family === undefined ? null : (structuredClone(y.family) as JsonValue),
    name: isObj(y.name) ? (structuredClone(y.name) as Record<string, JsonValue>) : null,
    extra: Object.entries(y)
      .filter(([k]) => !ENTRY_KEYS.includes(k))
      .map(([k, v]) => [k, structuredClone(v) as JsonValue]),
  };
}

const RELATIONS: FamilyRelation[] = ['father', 'mother', 'parent', 'child', 'sibling', 'spouse', 'grandparent', 'grandchild', 'cousin', 'aunt', 'uncle', 'nibling'];

export function readFamily(v: unknown): FamilyLink[] {
  const out: FamilyLink[] = [];
  if (!Array.isArray(v)) return out;
  for (const x of v) {
    if (!isObj(x)) continue;
    const relation = text(x.relation)?.trim();
    const of = typeof x.of === 'string' ? x.of.trim() : null;
    if (!relation || !RELATIONS.includes(relation as FamilyRelation) || !of) continue;
    if (out.some((l) => l.relation === relation && l.of === of)) continue;
    out.push({ relation: relation as FamilyRelation, of });
  }
  return out;
}

export function readEntryName(v: unknown): EntryName | null {
  if (!isObj(v)) return null;
  const part = (k: string) => (typeof v[k] === 'string' && v[k].trim() ? (v[k] as string).trim() : null);
  return { culture: part('culture') ?? '', given: part('given'), family: part('family'), single: part('single'), patronym: part('patronym'), native: part('native') };
}

export interface EntryDoc {
  id: string;
  title: string;
  label: string | null;
  status: string | null;
  synopsis: string | null;
  keywords: string[];
  target: number | null;
  meta: Record<string, JsonValue>;
  trashed_from: string | null;
  body: string;
  codex?: CodexData;
}

export function entryPairs(n: EntryDoc): [string, JsonValue][] {
  const c = n.codex!;
  const out: [string, JsonValue][] = [
    ['id', n.id],
    ['title', n.title],
    ['kind', c.kind],
  ];
  if (c.aliases.length) out.push(['aliases', c.aliases.map(aliasValue)]);
  if (c.summary) out.push(['summary', c.summary]);
  if (c.tint) out.push(['tint', c.tint]);
  if (c.portrait) out.push(['portrait', c.portrait]);
  if (c.portrait && c.portrait_focus) out.push(['portrait_focus', c.portrait_focus]);
  if (!c.link) out.push(['link', false]);
  if (c.name) out.push(['name', c.name]);
  if (c.family !== null) out.push(['family', c.family]);
  if (Object.keys(n.meta).length) out.push(['meta', n.meta]);
  out.push(...c.extra);
  if (n.trashed_from) out.push(['trashed_from', n.trashed_from]);
  return out;
}

function entryFrontLines(n: EntryDoc): string[] {
  return renderPairs(entryPairs(n));
}

export function renderEntry(n: EntryDoc): string {
  return `---\n${entryFrontLines(n).join('\n')}\n---\n${n.body}`;
}

export function compareEntries(a: CodexEntry, b: CodexEntry, kinds: readonly CodexKindDef[] = []): number {
  const k = compareKinds(entryKey(a), entryKey(b), kinds);
  if (k) return k;
  const al = a.title.toLowerCase();
  const bl = b.title.toLowerCase();
  if (al !== bl) return al < bl ? -1 : 1;
  if (a.title !== b.title) return a.title < b.title ? -1 : 1;
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
}

const TEMPLATE_FOR: TemplateFor[] = ['scene', 'character', 'place', 'item', 'lore', 'custom'];
export type BuiltinTemplates = Record<string, Partial<Record<CodexKind, string>>>;

export function readTemplate(id: string, fileText: string, builtin = false): { info: TemplateInfo; front: Record<string, unknown>; body: string } | null {
  const { front, body } = splitFront(fileText);
  let y: unknown = {};
  try {
    y = front === null ? {} : (parseYaml(front) ?? {});
  } catch {
    return null;
  }
  if (!isObj(y)) return null;
  const forRaw = text(y.template_for)?.trim().toLowerCase();
  const tKind = text(y.template_kind)?.trim() ?? '';
  const known = TEMPLATE_FOR.includes(forRaw as TemplateFor) && (forRaw !== 'custom' || isCustomId(tKind));
  const tFor = known ? (forRaw as TemplateFor) : 'scene';
  const stem = id.replace(/^templates\//, '').replace(/\.md$/, '');
  const headings: string[] = [];
  let fence: string | null = null;
  for (const l of body.split('\n')) {
    const f = /^ {0,3}(`{3,}|~{3,})/.exec(l)?.[1];
    if (f && (fence === null || f[0] === fence[0])) {
      fence = fence === null ? f : null;
      continue;
    }
    if (fence !== null) continue;
    const h = /^ {0,3}#{1,6}[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*\r?$/.exec(l)?.[1];
    if (h) headings.push(h);
  }
  return {
    info: {
      id,
      title: text(y.title)?.trim() || stem,
      for: tFor,
      ...(tFor === 'custom' ? { custom_kind: tKind } : {}),
      builtin,
      fields: isObj(y.meta) ? Object.keys(y.meta).sort() : [],
      headings,
    },
    front: y,
    body,
  };
}

export function compareTemplates(a: TemplateInfo, b: TemplateInfo): number {
  const f = TEMPLATE_FOR.indexOf(a.for) - TEMPLATE_FOR.indexOf(b.for);
  if (f) return f;
  const al = a.title.toLowerCase();
  const bl = b.title.toLowerCase();
  if (al !== bl) return al < bl ? -1 : 1;
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
}

export const fillTemplate = (body: string, title: string, date: string) => body.replaceAll('{{title}}', title).replaceAll('{{date}}', date);

export function templateFront(front: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(front)) if (!['id', 'title', 'template_for', 'trashed_from'].includes(k)) out[k] = structuredClone(v);
  return out;
}

export interface DocCount {
  count: number;
  first_start: number;
  first_end: number;
}

export interface IndexDoc {
  id: string;
  body: string;
}

function patternsKey(entries: { id: string; title: string; aliases: Alias[]; link?: boolean }[]): string {
  return JSON.stringify(entries.map((e) => [e.id, e.title, e.aliases, e.link === false]));
}

export class MentionsIndex {
  patterns: CodexPattern[] = [];
  private key = '\u0000';
  private matcher: Matcher = buildMatcher([]);
  private lines = new Map<string, MentionMatch[]>();
  private docs = new Map<string, { body: string; counts: Map<string, DocCount> }>();

  sync(entries: { id: string; title: string; aliases: Alias[]; link?: boolean }[], docs: IndexDoc[]): string[] {
    const changed = new Set<string>();
    const key = patternsKey(entries);
    const repattern = key !== this.key;
    if (repattern) {
      this.key = key;
      this.patterns = buildPatterns(entries);
      this.matcher = buildMatcher(this.patterns);
      this.lines.clear();
    }
    const live = new Set<string>();
    for (const d of docs) {
      live.add(d.id);
      const old = this.docs.get(d.id);
      if (old && !repattern && old.body === d.body) continue;
      const counts = this.count(d.body);
      this.diff(old?.counts, counts, changed);
      this.docs.set(d.id, { body: d.body, counts });
    }
    for (const [id, old] of this.docs) {
      if (live.has(id)) continue;
      this.diff(old.counts, undefined, changed);
      this.docs.delete(id);
    }
    return [...changed].sort();
  }

  of(entry: string, order: string[]): { id: string; c: DocCount }[] {
    const out: { id: string; c: DocCount }[] = [];
    for (const id of order) {
      const c = this.docs.get(id)?.counts.get(entry);
      if (c) out.push({ id, c });
    }
    return out;
  }

  entriesIn(doc: string): Set<string> {
    return new Set(this.docs.get(doc)?.counts.keys() ?? []);
  }

  private diff(a: Map<string, DocCount> | undefined, b: Map<string, DocCount> | undefined, out: Set<string>): void {
    for (const [e, c] of a ?? []) if (b?.get(e)?.count !== c.count) out.add(e);
    for (const [e, c] of b ?? []) if (a?.get(e)?.count !== c.count) out.add(e);
  }

  private count(body: string): Map<string, DocCount> {
    const all: MentionMatch[] = [];
    let at = 0;
    if (body.includes('{')) body = maskCritic(body);
    for (const line of body.split('\n')) {
      let found = this.lines.get(line);
      if (!found) {
        found = this.matcher.matchAll(line);
        if (this.lines.size > 50_000) this.lines.clear();
        this.lines.set(line, found);
      }
      for (const m of found) all.push({ ...m, start: m.start + at, end: m.end + at });
      at += line.length + 1;
    }
    const out = new Map<string, DocCount>();
    for (const [e, { count, first }] of mentionCounts(all)) out.set(e, { count, first_start: first.start, first_end: first.end });
    return out;
  }
}
