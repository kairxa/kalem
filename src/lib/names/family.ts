import { t, type MessageKey } from '../i18n';
import type { CodexEntry, CultureInfo, FamilyNote, FamilyRelation, GeneratedName, LineRule, NameOrder, NamePart } from '../ipc';

export const RELATIONS: readonly FamilyRelation[] = [
  'father',
  'mother',
  'parent',
  'child',
  'sibling',
  'spouse',
  'grandparent',
  'grandchild',
  'cousin',
  'aunt',
  'uncle',
  'nibling',
];
export const NOTES: readonly FamilyNote[] = ['no_generation_match', 'no_reading_match', 'no_birth_order_name', 'no_father', 'no_mother', 'no_family_name'];

export function nameCulture(name: Pick<GeneratedName, 'parts' | 'culture'>): string {
  const family = name.parts.find((p) => p.kind === 'family');
  const given = name.parts.find((p) => p.kind === 'given' || p.kind === 'single');
  return (family ?? given)?.culture ?? name.culture.split('+').pop() ?? name.culture;
}

export function givenCulture(name: Pick<GeneratedName, 'parts' | 'culture'>): string {
  const given = name.parts.find((p) => p.kind === 'given' || p.kind === 'single');
  return given?.culture ?? name.culture.split('+')[0];
}

function orderParts(given: NamePart | null, patronym: NamePart | null, family: NamePart[], order: NameOrder): NamePart[] {
  const head = [given, patronym].filter((p): p is NamePart => !!p);
  return order === 'family-given' ? [...family, ...head] : [...head, ...family];
}

const makePart = (kind: NamePart['kind'], text: string, culture: string): NamePart => ({ kind, text, native: null, culture });
const splitWords = (s: string | null | undefined) => (s ?? '').trim().split(/\s+/).filter(Boolean);

function partsFromStructured(n: NonNullable<CodexEntry['name']>, gc: string, fc: string, two: boolean) {
  let given: NamePart | null = null;
  let patronym: NamePart | null = null;
  const g = (n.given ?? n.single ?? '').trim();
  if (g) given = makePart(n.given ? 'given' : 'single', g, gc);
  if (n.patronym?.trim()) patronym = makePart('patronym', n.patronym.trim(), gc);
  const f = splitWords(n.family);
  const family = (two && f.length === 2 ? f : f.length ? [f.join(' ')] : []).map((x) => makePart('family', x, fc));
  return { given, patronym, family };
}

function partsFromTitle(title: string, gc: string, fc: string, order: NameOrder) {
  const w = splitWords(title);
  if (w.length >= 2) {
    return {
      given: makePart('given', w.slice(0, -1).join(' '), gc),
      patronym: null,
      family: [makePart('family', w[w.length - 1], fc)],
    };
  }
  if (w.length === 1) {
    return {
      given: makePart(order === 'single' ? 'single' : 'given', w[0], gc),
      patronym: null,
      family: [] as NamePart[],
    };
  }
  return { given: null, patronym: null, family: [] as NamePart[] };
}

function splitCulturePair(code: string): [string, string] {
  return code.includes('+') ? (code.split('+') as [string, string]) : [code, code];
}

export function personFromEntry(entry: Pick<CodexEntry, 'title' | 'name'>, culture: string | null, cultures: readonly CultureInfo[]): GeneratedName {
  const [gc, fc] = splitCulturePair(culture || entry.name?.culture || 'en');
  const info = cultures.find((c) => c.code === fc);
  const order: NameOrder = info?.order ?? 'given-family';
  const two = (info?.families ?? 1) >= 2;
  const n = entry.name;
  const { given, patronym, family } =
    n && (n.given || n.family || n.single) ? partsFromStructured(n, gc, fc, two) : partsFromTitle(entry.title, gc, fc, order);
  const ord: NameOrder = order === 'single' ? 'given-family' : order;
  const parts = orderParts(given, patronym, family, ord);
  const natives = splitWords(n?.native);
  if (natives.length === parts.length) parts.forEach((p, i) => (p.native = natives[i]));
  return {
    display: parts.map((p) => p.text).join(' '),
    culture: gc === fc ? fc : `${gc}+${fc}`,
    order: order === 'single' && !family.length ? 'single' : ord,
    gender: 'u',
    parts,
  };
}

export function relationText(relation: FamilyRelation, name: string): string {
  return t('family.of', { name, relation: t(`family.rel.${relation}` as MessageKey) });
}

export interface EntryRelation {
  relation: FamilyRelation;
  other: CodexEntry;
}

export function entryRelations(entry: Pick<CodexEntry, 'family'>, find: (id: string) => CodexEntry | null): EntryRelation[] {
  const out: EntryRelation[] = [];
  for (const link of entry.family ?? []) {
    const other = find(link.of);
    if (other) out.push({ relation: link.relation, other });
  }
  return out;
}

const RECIPROCAL: Record<FamilyRelation, FamilyRelation> = {
  father: 'child',
  mother: 'child',
  parent: 'child',
  child: 'parent',
  sibling: 'sibling',
  spouse: 'spouse',
  grandparent: 'grandchild',
  grandchild: 'grandparent',
  cousin: 'cousin',
  aunt: 'nibling',
  uncle: 'nibling',
  nibling: 'aunt',
};

export function entryRelationsAll(
  entry: Pick<CodexEntry, 'id' | 'family'>,
  all: readonly CodexEntry[],
): EntryRelation[] {
  const byId = new Map(all.map((e) => [e.id, e]));
  const out = entryRelations(entry, (id) => byId.get(id) ?? null);
  const seen = new Set(out.map((r) => `${r.other.id}\0${r.relation}`));
  const sameGroup = (a: FamilyRelation, b: FamilyRelation) => {
    if (a === b) return true;
    const parents: FamilyRelation[] = ['father', 'mother', 'parent'];
    if (parents.includes(a) && parents.includes(b)) return true;
    const au: FamilyRelation[] = ['aunt', 'uncle'];
    return au.includes(a) && au.includes(b);
  };
  for (const other of all) {
    if (other.id === entry.id) continue;
    for (const link of other.family ?? []) {
      if (link.of !== entry.id) continue;
      const rel = RECIPROCAL[link.relation];
      const key = `${other.id}\0${rel}`;
      if (seen.has(key) || out.some((r) => r.other.id === other.id && sameGroup(r.relation, rel))) continue;
      seen.add(key);
      out.push({ relation: rel, other });
    }
  }
  return out;
}

export interface RulesBlock {
  surname?: string;
  spouse?: string;
  reading?: boolean;
  birth_order?: string[][];
  generation?: boolean;
  nasab?: Record<string, string[]>;
  lines?: string[];
}

export interface RuleControls {
  keepSurname: boolean;
  reading: boolean;
  birthOrder: boolean;
  generation: boolean;
  nasab: boolean;
  lines: Exclude<LineRule, 'none'>[];
}

export function ruleControls(blocks: Record<string, RulesBlock | undefined>, cultures: readonly string[]): RuleControls {
  const out: RuleControls = { keepSurname: false, reading: false, birthOrder: false, generation: false, nasab: false, lines: [] };
  for (const code of new Set(cultures)) {
    const b = blocks[code];
    if (!b) continue;
    if (b.surname === 'shared') out.keepSurname = true;
    if (b.reading) out.reading = true;
    if (b.birth_order?.length) out.birthOrder = true;
    if (b.generation) out.generation = true;
    if (b.nasab) out.nasab = true;
    for (const l of b.lines ?? []) if ((l === 'clan' || l === 'patronym') && !out.lines.includes(l)) out.lines.push(l);
  }
  out.lines.sort((a, b) => (a === b ? 0 : a === 'clan' ? -1 : 1));
  return out;
}

export const noControls = (c: RuleControls): boolean => !c.keepSurname && !c.reading && !c.birthOrder && !c.generation && !c.nasab && !c.lines.length;
