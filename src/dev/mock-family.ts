import type { Alias } from '../lib/ipc/types/Alias';
import type { FamilyLink } from '../lib/ipc/types/FamilyLink';
import type { FamilyMember } from '../lib/ipc/types/FamilyMember';
import type { FamilyNote } from '../lib/ipc/types/FamilyNote';
import type { FamilyPlan } from '../lib/ipc/types/FamilyPlan';
import type { FamilyRelation } from '../lib/ipc/types/FamilyRelation';
import type { FamilyRequest } from '../lib/ipc/types/FamilyRequest';
import type { FamilyRole } from '../lib/ipc/types/FamilyRole';
import type { FamilySide } from '../lib/ipc/types/FamilySide';
import type { FamilySuggestion } from '../lib/ipc/types/FamilySuggestion';
import type { GeneratedName } from '../lib/ipc/types/GeneratedName';
import type { IpcError } from '../lib/ipc/types/IpcError';
import type { NameGender } from '../lib/ipc/types/NameGender';
import type { NameOrder } from '../lib/ipc/types/NameOrder';
import type { NamePart } from '../lib/ipc/types/NamePart';
import type { NamePartKind } from '../lib/ipc/types/NamePartKind';
import { flowValue } from './mock-front';
import { SplitMix64, type DataName, type NamesData } from './mock-names';

interface CultureRules {
  surname?: 'shared' | 'paternal' | 'double' | 'none';
  spouse?: 'takes' | 'keeps';
  reading?: boolean;
  birth_order?: string[][];
  generation?: boolean;
  nasab?: { bin: [string, string]; ibn: [string, string] };
  lines?: ('clan' | 'patronym')[];
}

export interface FamilyRulesData {
  v: number;
  cultures: Record<string, CultureRules>;
}

const invalid = (message: string): IpcError => ({ kind: 'invalid', message });

const givenPart = (n: GeneratedName): NamePart | undefined => n.parts.find((p) => p.kind === 'given' || p.kind === 'single');
const familyParts = (n: GeneratedName): NamePart[] => n.parts.filter((p) => p.kind === 'family');
const patronymPart = (n: GeneratedName): NamePart | undefined => n.parts.find((p) => p.kind === 'patronym');

function cultureOf(n: GeneratedName): string {
  const p = n.parts.find((x) => x.kind === 'family') ?? givenPart(n);
  return p ? p.culture : n.culture;
}

function listOf(data: NamesData, culture: string, kind: NamePartKind): DataName[] {
  const c = data.cultures[culture];
  if (!c) return [];
  if (kind === 'family') return c.family ?? [];
  if (kind === 'single') return c.single ?? [];
  return c.given ?? [];
}

function nativeOf(data: NamesData, p: NamePart): string | null {
  return p.native ?? listOf(data, p.culture, p.kind).find((n) => n.t === p.text)?.n ?? null;
}

function genderOf(data: NamesData, p: NamePart): NameGender {
  return listOf(data, p.culture, p.kind).find((n) => n.t === p.text)?.g ?? 'u';
}

const SMALL_KANA = ['ゃ', 'ゅ', 'ょ', 'ぁ', 'ぃ', 'ぅ', 'ぇ', 'ぉ'];

export function readingPrefix(reading: string): string | null {
  const units: string[] = [];
  for (const c of reading) {
    if (units.length && SMALL_KANA.includes(c)) units[units.length - 1] += c;
    else {
      if (units.length === 2) break;
      units.push(c);
    }
  }
  return units.length === 2 ? units.join('') : null;
}

type Pool = [DataName, bigint][];

function pool(list: DataName[]): Pool {
  return list
    .map((x, i) => ({ x, i }))
    .sort((a, b) => (b.x.w ?? 1) - (a.x.w ?? 1) || a.i - b.i)
    .map(({ x }) => [x, BigInt(Math.max(1, x.w ?? 1))]);
}

function pick(rng: SplitMix64, p: Pool): DataName | null {
  const total = p.reduce((s, [, w]) => s + w, 0n);
  if (total === 0n) return null;
  let r = (rng.next() * total) >> 64n;
  for (const [x, w] of p) {
    if (r < w) return x;
    r -= w;
  }
  return null;
}

const genderOk = (g: NameGender | undefined, f: 'any' | 'm' | 'f'): boolean => f === 'any' || (g ?? 'u') === f || (g ?? 'u') === 'u';

type Slot = { derived: NamePart } | { fixed: NamePart } | 'draw';

interface Patronym {
  name: string;
  native: string | null;
  culture: string;
  particles: [string, string] | null;
}

type Given = { derived: NamePart } | { fixed: NamePart } | { kind: NamePartKind; culture: string; pool: Pool };

interface Shape {
  given: Given;
  family: Slot[];
  exclude: string[];
  familyPool: Pool;
  familyCulture: string;
  patronym: Patronym | null;
  ruleOrder: NameOrder;
  notes: FamilyNote[];
  takenDisplay: string[];
  takenGiven: string[];
}

const NOTE_ORDER: FamilyNote[] = ['no_generation_match', 'no_reading_match', 'no_birth_order_name', 'no_father', 'no_mother', 'no_family_name'];

function check(data: NamesData, req: FamilyRequest): void {
  const known = (c: string) => !!data.cultures[c];
  if (req.culture !== '' && !known(req.culture)) throw invalid(`unknown culture ${req.culture}`);
  const cc = req.rules.child_culture;
  if (cc !== null && cc !== undefined && !known(cc)) throw invalid(`unknown culture ${cc}`);
  for (const n of [req.person, ...req.members.map((m) => m.name)]) {
    const bad = n.parts.find((p) => !known(p.culture));
    if (bad) throw invalid(`unknown culture ${bad.culture}`);
  }
  if (!givenPart(req.person) && !familyParts(req.person).length) throw invalid('the person has no name parts');
  if (req.role === 'grandparent' && !req.side) throw invalid('a grandparent needs a side');
  if (req.role !== 'grandparent' && req.side) throw invalid('only a grandparent has a side');
}

function shape(data: NamesData, rules: FamilyRulesData, req: FamilyRequest): Shape {
  check(data, req);
  const p = req.person;
  const member = (role: FamilyRole) => req.members.find((m) => m.role === role);
  const ofRole = (role: FamilyRole) => req.members.filter((m) => m.role === role);
  const father = member('father');
  const mother = member('mother');
  const spouse = member('spouse');
  const siblings = ofRole('sibling');
  const children = ofRole('child');
  const pCulture = cultureOf(p);
  const pGiven = givenPart(p);
  const pFamily = familyParts(p);

  const pIsFather = p.gender !== 'f';
  const spouseName = spouse?.name;
  const childFather = pIsFather ? p : spouseName;
  const childMother = pIsFather ? spouseName : p;

  const role = req.role;
  const ruleCulture = role === 'child' ? (req.rules.child_culture ?? (childFather ? cultureOf(childFather) : pCulture)) : pCulture;
  const own = req.culture === '' ? (pGiven ? pGiven.culture : pCulture) : req.culture;
  for (const c of [ruleCulture, own]) if (!data.cultures[c]) throw invalid(`unknown culture ${c}`);
  const block: CultureRules = rules.cultures[ruleCulture] ?? {};
  const surname = block.surname ?? 'none';
  const ownData = data.cultures[own];
  const ruleOrder = data.cultures[ruleCulture].order;

  const r = req.rules;
  const keepSurname = r.keep_surname && surname === 'shared';
  const generation = block.generation ? r.generation : 'off';
  const reading = !!block.reading && r.reading;
  const birthOrder = r.birth_order && !!block.birth_order?.length;
  const particles: [string, string] | null | undefined = !block.nasab
    ? undefined
    : r.nasab === 'bin'
      ? block.nasab.bin
      : r.nasab === 'ibn'
        ? block.nasab.ibn
        : r.nasab === 'plain'
          ? null
          : undefined;
  const nasabOn = particles !== undefined;
  const line = surname === 'none' && (block.lines ?? []).includes(r.line as 'clan' | 'patronym') ? r.line : 'none';
  const patronymOn = nasabOn || line === 'patronym';
  const kin = role === 'sibling' || role === 'child';
  const notes: FamilyNote[] = [];

  const mode = surname === 'none' && line === 'clan' ? 'paternal' : surname;
  const g = req.gender;
  const side = req.side;
  const deriveAll = (from: NamePart[]): Slot[] => {
    if (!from.length) {
      notes.push('no_family_name');
      return ['draw'];
    }
    return from.map((x) => ({ derived: x }));
  };
  const nth = (v: NamePart[], i: number): Slot => (v[i] ? { derived: v[i] } : 'draw');
  const famOf = (m: FamilyMember | undefined): NamePart[] | null => (m ? familyParts(m.name) : null);
  let exclude: string[] = [];
  let family: Slot[];
  if (mode === 'shared') {
    if (role === 'father' || role === 'sibling' || role === 'child') family = deriveAll(pFamily);
    else if (role === 'grandparent' && side === 'paternal') family = deriveAll(pFamily);
    else if ((role === 'mother' || role === 'spouse') && !keepSurname) family = deriveAll(pFamily);
    else if (role === 'grandparent') {
      const f = famOf(mother);
      family = keepSurname && f && f.length ? f.map((x) => ({ derived: x })) : ['draw'];
    } else family = ['draw'];
  } else if (mode === 'paternal') {
    if (role === 'father' || role === 'sibling') family = deriveAll(pFamily);
    else if (role === 'grandparent' && g === 'm') {
      if (side === 'paternal') family = deriveAll(pFamily);
      else {
        const f = famOf(mother);
        family = f && f.length ? f.map((x) => ({ derived: x })) : ['draw'];
      }
    } else if (role === 'child') {
      if (childFather) family = deriveAll(familyParts(childFather));
      else {
        notes.push('no_father');
        family = ['draw'];
      }
    } else {
      exclude = pFamily.map((x) => x.text);
      family = ['draw'];
    }
  } else if (mode === 'double') {
    const pf = pFamily;
    if (role === 'father') family = [nth(pf, 0), 'draw'];
    else if (role === 'mother') family = [nth(pf, 1), 'draw'];
    else if (role === 'sibling') family = [nth(pf, 0), nth(pf, 1)];
    else if (role === 'spouse') family = ['draw', 'draw'];
    else if (role === 'child') {
      const first = (n: GeneratedName | undefined, note: FamilyNote): Slot => {
        if (!n) {
          notes.push(note);
          return 'draw';
        }
        const f = familyParts(n)[0];
        return f ? { derived: f } : 'draw';
      };
      family = [first(childFather, 'no_father'), first(childMother, 'no_mother')];
    } else {
      const [fromP, parent] = side === 'paternal' ? [0, father] : [1, mother];
      if (g === 'm') family = [nth(pf, fromP), 'draw'];
      else if (g === 'f') {
        const f = famOf(parent);
        family = [f ? nth(f, 1) : 'draw', 'draw'];
      } else family = ['draw', 'draw'];
    }
  } else {
    const n = line === 'patronym' && kin ? 0 : ownData.families;
    family = Array.from({ length: n }, () => 'draw' as const);
  }
  const lockFamily = req.fixed?.family;
  if (lockFamily) {
    const i = family.indexOf('draw');
    if (i >= 0) family[i] = { fixed: lockFamily };
  }
  if (!ownData.family?.length) family = family.filter((s) => s !== 'draw');

  const allParticles = block.nasab ? [...block.nasab.bin, ...block.nasab.ibn] : null;
  const strip = (text: string): string => {
    const i = text.indexOf(' ');
    if (i < 0 || !allParticles || !allParticles.includes(text.slice(0, i))) return text;
    return text.slice(i + 1);
  };
  const pp = patronymPart(p);
  const pPatronymName: NamePart | null = pp ? { kind: 'given', text: strip(pp.text), native: null, culture: pp.culture } : null;
  let patronym: Patronym | null = null;
  if (patronymOn && kin) {
    let from: NamePart | null = null;
    if (role === 'sibling') from = (father && givenPart(father.name)) || pPatronymName;
    else from = childFather ? (givenPart(childFather) ?? null) : null;
    if (!from) notes.push('no_father');
    else patronym = { name: from.text, native: nativeOf(data, from), culture: from.culture, particles: particles ?? null };
  }

  const givenKind: NamePartKind = ownData.order === 'single' ? 'single' : 'given';
  const takenGiven = [p, ...req.members.map((m) => m.name)].map((n) => givenPart(n)?.text).filter((t): t is string => t !== undefined);
  let given: Given;
  const lockGiven = req.fixed?.given;
  if (role === 'father' && pPatronymName && patronymOn) {
    const part: NamePart = { ...pPatronymName, kind: givenKind };
    part.native = nativeOf(data, part);
    given = { derived: part };
  } else if (lockGiven) given = { fixed: lockGiven };
  else {
    const list = listOf(data, own, givenKind).filter((n) => genderOk(n.g, g) && !takenGiven.includes(n.t));
    let chosen = list;
    let ordered = false;
    if (birthOrder && kin) {
      const place = role === 'sibling' ? 2 + siblings.length : 1 + children.length;
      const wanted = block.birth_order![place - 1];
      const hits = g === 'm' && wanted ? list.filter((n) => n.n !== undefined && wanted.includes(n.n)) : [];
      if (!hits.length) notes.push('no_birth_order_name');
      else {
        chosen = hits;
        ordered = true;
      }
    }
    let reference: { native: string | null } | null = null;
    if (role === 'sibling') reference = { native: pGiven ? nativeOf(data, pGiven) : null };
    else if (role === 'child' && children.length) {
      const cg = givenPart(children[0].name);
      reference = { native: cg ? nativeOf(data, cg) : null };
    }
    if (reading && kin && !ordered && reference) {
      const prefix = reference.native === null ? null : readingPrefix(reference.native);
      if (prefix === null) notes.push('no_reading_match');
      else {
        const hits = chosen.filter((n) => n.n !== undefined && n.n.startsWith(prefix));
        if (!hits.length) notes.push('no_reading_match');
        else chosen = hits;
      }
    }
    if (generation !== 'off' && kin && reference) {
      const at = generation === 'second' ? 1 : 0;
      const ref = reference.native === null ? null : [...reference.native];
      const ch = ref && ref.length === 2 ? ref[at] : null;
      const hits = ch === null ? [] : chosen.filter((n) => n.n !== undefined && [...n.n].length === 2 && [...n.n][at] === ch);
      if (!hits.length) notes.push('no_generation_match');
      else chosen = hits;
    }
    given = { kind: givenKind, culture: own, pool: pool(chosen) };
  }

  return {
    given,
    family,
    exclude,
    familyPool: pool(listOf(data, own, 'family')),
    familyCulture: own,
    patronym,
    ruleOrder,
    notes,
    takenDisplay: [p, ...req.members.map((m) => m.name)].map((n) => n.display),
    takenGiven,
  };
}

function draw(s: Shape, rng: SplitMix64, data: NamesData): GeneratedName | null {
  let given: NamePart;
  if ('derived' in s.given) given = { ...s.given.derived };
  else if ('fixed' in s.given) given = { ...s.given.fixed };
  else {
    const n = pick(rng, s.given.pool);
    if (!n) return null;
    given = { kind: s.given.kind, text: n.t, native: n.n ?? null, culture: s.given.culture };
  }
  const family: NamePart[] = [];
  const ruled = s.family.flatMap((x) => (x === 'draw' ? [] : ['derived' in x ? x.derived.text : x.fixed.text]));
  for (const slot of s.family) {
    if (slot !== 'draw') {
      family.push({ ...('derived' in slot ? slot.derived : slot.fixed) });
      continue;
    }
    const taken = (t: string) => s.exclude.includes(t) || family.some((x) => x.text === t) || ruled.includes(t);
    let n = pick(rng, s.familyPool);
    if (!n) return null;
    if (taken(n.t)) {
      n = pick(
        rng,
        s.familyPool.filter(([x]) => !taken(x.t)),
      );
      if (!n) return null;
    }
    family.push({ kind: 'family', text: n.t, native: n.n ?? null, culture: s.familyCulture });
  }
  const gender = genderOf(data, given);
  let patronym: NamePart | null = null;
  if (s.patronym) {
    const pt = s.patronym;
    patronym = pt.particles
      ? { kind: 'patronym', text: `${gender === 'f' ? pt.particles[1] : pt.particles[0]} ${pt.name}`, native: null, culture: pt.culture }
      : { kind: 'patronym', text: pt.name, native: pt.native, culture: pt.culture };
  }
  const single = given.kind === 'single' && !family.length && !patronym;
  const order: NameOrder = single ? 'single' : s.ruleOrder === 'family-given' ? 'family-given' : 'given-family';
  const head = patronym ? [given, patronym] : [given];
  const culture = family[0] && family[0].culture !== given.culture ? `${given.culture}+${family[0].culture}` : given.culture;
  const parts = order === 'family-given' ? [...family, ...head] : [...head, ...family];
  const display = parts.map((x) => x.text).join(' ');
  if (s.takenDisplay.includes(display) || s.takenGiven.includes(given.text)) return null;
  return { display, culture, order, gender, parts };
}

export function suggestFamily(names: NamesData, rules: FamilyRulesData, request: FamilyRequest, clockSeed: () => number): FamilySuggestion {
  if (!request || typeof request !== 'object' || !request.person || !Array.isArray(request.members)) {
    throw `invalid args \`request\` for command \`family_suggest\`: ${JSON.stringify(request)}`;
  }
  const count = request.count;
  if (!Number.isInteger(count) || count < 1 || count > 20) throw invalid(`count ${count} is not 1–20`);
  const s = shape(names, rules, request);
  const rng = new SplitMix64(request.seed ?? clockSeed());
  const out: GeneratedName[] = [];
  for (let i = 0; i < 50 * count && out.length < count; i++) {
    const n = draw(s, rng, names);
    if (n && !out.some((o) => o.display === n.display)) out.push(n);
  }
  const derived: NamePartKind[] = [];
  if ('derived' in s.given) derived.push(s.given.derived.kind);
  if (s.family.some((x) => x !== 'draw' && 'derived' in x)) derived.push('family');
  if (s.patronym) derived.push('patronym');
  const notes = NOTE_ORDER.filter((n) => s.notes.includes(n));
  return { names: out, derived, notes };
}

const parent = (n: GeneratedName): FamilyRelation => (n.gender === 'm' ? 'father' : n.gender === 'f' ? 'mother' : 'parent');

type Who = { role: FamilyRole; side: FamilySide | null } | null;

function relation(x: Who, xn: GeneratedName, y: Who): FamilyRelation | null {
  if (x === null) {
    if (y === null) return null;
    return ({ father: 'child', mother: 'child', sibling: 'sibling', spouse: 'spouse', child: parent(xn), grandparent: 'grandchild' } as const)[y.role];
  }
  const yr = y?.role ?? 'person';
  const ys = y?.side ?? null;
  switch (x.role) {
    case 'father':
      return yr === 'person' ? 'father' : yr === 'mother' ? 'spouse' : yr === 'sibling' ? 'father' : yr === 'grandparent' && ys === 'paternal' ? 'child' : null;
    case 'mother':
      return yr === 'person' ? 'mother' : yr === 'father' ? 'spouse' : yr === 'sibling' ? 'mother' : yr === 'grandparent' && ys === 'maternal' ? 'child' : null;
    case 'sibling':
      return yr === 'person' ? 'sibling' : yr === 'father' || yr === 'mother' ? 'child' : yr === 'sibling' ? 'sibling' : yr === 'grandparent' ? 'grandchild' : null;
    case 'spouse':
      return yr === 'person' ? 'spouse' : yr === 'child' ? parent(xn) : null;
    case 'child':
      return yr === 'person' ? 'child' : yr === 'spouse' ? 'child' : yr === 'child' ? 'sibling' : null;
    case 'grandparent':
      if (yr === 'person') return 'grandparent';
      if (yr === 'father' && x.side === 'paternal') return parent(xn);
      if (yr === 'mother' && x.side === 'maternal') return parent(xn);
      if (yr === 'sibling') return 'grandparent';
      if (yr === 'grandparent' && x.side === ys) return 'spouse';
      return null;
  }
}

export function familyLinks(plan: FamilyPlan, ids: string[]): FamilyLink[][] {
  const who: [Who, GeneratedName][] = [[null, plan.person.name], ...plan.members.map((m): [Who, GeneratedName] => [{ role: m.role, side: m.side }, m.name])];
  return who.map(([x, xn], i) =>
    who.flatMap(([y], j) => {
      if (i === j) return [];
      const r = relation(x, xn, y);
      return r ? [{ relation: r, of: ids[j] }] : [];
    }),
  );
}

export function familyAliases(plan: FamilyPlan): Alias[][] {
  const names = [plan.person.name, ...plan.members.map((m) => m.name)];
  return names.map((n, i) => {
    const title = n.display.trim();
    const shared = new Set(names.flatMap((o, j) => (j === i ? [] : familyParts(o).map((p) => p.text.trim()))));
    const own = new Set(familyParts(n).map((p) => p.text.trim()));
    const patronyms = new Set(n.parts.filter((p) => p.kind === 'patronym').map((p) => p.text.trim()));
    const ordered = [...n.parts.filter((p) => p.kind !== 'family'), ...n.parts.filter((p) => p.kind === 'family')];
    const out: Alias[] = [];
    for (const p of ordered) {
      const t = p.text.trim();
      if (t === title || [...t].length < 2 || out.some((a) => a.text === t)) continue;
      out.push({ text: t, case: 'auto', disabled: false });
    }
    return out.filter((a) => !patronyms.has(a.text) && !(own.has(a.text) && shared.has(a.text)));
  });
}

export function familyLine(links: FamilyLink[]): string {
  return links.length ? `family: ${flowValue(links.map((l) => ({ relation: l.relation, of: l.of })), false)}` : '';
}

const isCjkOrHangul = (c: string): boolean => {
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
    (u >= 0x20000 && u <= 0x3134f) ||
    (u >= 0x1100 && u <= 0x11ff) ||
    (u >= 0x3130 && u <= 0x318f) ||
    (u >= 0xac00 && u <= 0xd7af)
  );
};

export function nativeOfParts(parts: readonly { native: string | null }[]): string | undefined {
  const natives = parts.map((p) => p.native);
  return natives.length && natives.every((n): n is string => typeof n === 'string') ? natives.join(natives.every((n) => [...n].every(isCjkOrHangul)) ? '' : ' ') : undefined;
}

export function nameLine(name: GeneratedName): string {
  const join = (kind: NamePartKind) => {
    const t = name.parts.filter((p) => p.kind === kind).map((p) => p.text);
    return t.length ? t.join(' ') : undefined;
  };
  const native = nativeOfParts(name.parts);
  const map: Record<string, string> = { culture: name.culture };
  const rest: [string, string | undefined][] = [
    ['given', join('given')],
    ['family', join('family')],
    ['single', join('single')],
    ['patronym', join('patronym')],
    ['native', native],
  ];
  for (const [k, v] of rest) if (v !== undefined) map[k] = v;
  return `name: ${flowValue(map, false)}`;
}
