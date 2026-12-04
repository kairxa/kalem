import type { CultureInfo } from '../lib/ipc/types/CultureInfo';
import type { GeneratedName } from '../lib/ipc/types/GeneratedName';
import type { IpcError } from '../lib/ipc/types/IpcError';
import type { NameFilter } from '../lib/ipc/types/NameFilter';
import type { NameGender } from '../lib/ipc/types/NameGender';
import type { NameOrder } from '../lib/ipc/types/NameOrder';
import type { NamePart } from '../lib/ipc/types/NamePart';
import type { NamePartKind } from '../lib/ipc/types/NamePartKind';
import type { NamesInfo } from '../lib/ipc/types/NamesInfo';
import type { NameSource } from '../lib/ipc/types/NameSource';
import { flowValue } from './mock-codex';
import { isObj, text } from './mock-fields';
import { parseYaml } from './mock-yaml';

export interface DataName {
  t: string;
  n?: string;
  g?: NameGender;
  w?: number;
}

interface DataCulture {
  name: string;
  order: NameOrder;
  families: number;
  macrons: boolean;
  given?: DataName[];
  family?: DataName[];
  single?: DataName[];
}

export interface NamesData {
  v: number;
  sources: NameSource[];
  cultures: Record<string, DataCulture>;
}

const MASK = 0xffffffffffffffffn;

export class SplitMix64 {
  private s: bigint;
  constructor(seed: number | bigint) {
    this.s = BigInt(seed) & MASK;
  }
  next(): bigint {
    this.s = (this.s + 0x9e3779b97f4a7c15n) & MASK;
    let z = this.s;
    z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & MASK;
    z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & MASK;
    return z ^ (z >> 31n);
  }
  below(n: number): number {
    return Number(this.next() % BigInt(n));
  }
}

const invalid = (message: string): IpcError => ({ kind: 'invalid', message });

export function namesInfo(data: NamesData): NamesInfo {
  const cultures: CultureInfo[] = Object.keys(data.cultures)
    .sort()
    .map((code) => {
      const c = data.cultures[code];
      return {
        code,
        name: c.name,
        order: c.order,
        families: c.families,
        given: c.given?.length ?? 0,
        family: c.family?.length ?? 0,
        single: c.single?.length ?? 0,
        macrons: c.macrons,
      };
    });
  return { version: data.v, cultures, sources: data.sources.map((s) => ({ ...s, cultures: [...s.cultures] })) };
}

function ranked(list: DataName[]): DataName[] {
  return list
    .map((x, i) => ({ x, i }))
    .sort((a, b) => (b.x.w ?? 1) - (a.x.w ?? 1) || a.i - b.i)
    .map(({ x }) => x);
}

export function commonnessSlice(list: DataName[], commonness: NameFilter['commonness']): DataName[] {
  const r = ranked(list);
  if (commonness === 'common') return r.slice(0, Math.max(1, Math.ceil(r.length / 4)));
  if (commonness === 'rare') return r.slice(r.length - Math.max(1, Math.ceil(r.length / 2)));
  return r;
}

function keepGender(x: DataName, g: NameFilter['gender']): boolean {
  return g === 'any' || (x.g ?? 'u') === g || (x.g ?? 'u') === 'u';
}

const mixable = (c: DataCulture) => c.order !== 'single' && c.families > 0 && !!c.given?.length && !!c.family?.length;

export function generateNames(data: NamesData, f: NameFilter, clockSeed: () => number = () => Date.now()): GeneratedName[] {
  if (!f || typeof f !== 'object') throw `invalid args \`filter\` for command \`names_generate\`: ${JSON.stringify(f)}`;
  const count = f.count;
  if (!Number.isInteger(count) || count < 1 || count > 100) throw invalid(`count must be 1–100, not ${count}`);
  for (const c of f.cultures ?? []) if (!data.cultures[c]) throw invalid(`unknown culture: ${c}`);
  const selected = f.cultures?.length ? [...f.cultures] : Object.keys(data.cultures).sort();
  const mixers = selected.filter((c) => mixable(data.cultures[c]));
  const mix = !!f.mix && mixers.length >= 2;
  const rng = new SplitMix64(f.seed ?? clockSeed());

  const pools = new Map<string, DataName[]>();
  const pool = (code: string, kind: NamePartKind): DataName[] => {
    const key = `${code}/${kind}`;
    let p = pools.get(key);
    if (!p) {
      const raw = (kind === 'patronym' ? [] : data.cultures[code][kind]) ?? [];
      const byGender = kind === 'family' ? raw : raw.filter((x) => keepGender(x, f.gender));
      p = byGender.length ? commonnessSlice(byGender, f.commonness) : [];
      pools.set(key, p);
    }
    return p;
  };
  const draw = (list: DataName[]): DataName | null => {
    if (!list.length) return null;
    if (f.commonness === 'rare') return list[rng.below(list.length)];
    const total = list.reduce((s, x) => s + (x.w ?? 1), 0);
    let r = rng.below(total);
    for (const x of list) {
      r -= x.w ?? 1;
      if (r < 0) return x;
    }
    return list[list.length - 1];
  };
  const part = (kind: NamePartKind, code: string, x: DataName): NamePart => ({ kind, text: x.t, native: x.n ?? null, culture: code });
  const genderOf = (p: NamePart): NameGender => {
    const list = data.cultures[p.culture]?.[p.kind === 'single' ? 'single' : 'given'] ?? [];
    return list.find((x) => x.t === p.text)?.g ?? 'u';
  };

  const out: GeneratedName[] = [];
  const seen = new Set<string>();
  for (let tries = 0; out.length < count && tries < 50 * count; tries++) {
    let givenCode: string;
    let familyCode: string;
    if (mix) {
      givenCode = mixers[rng.below(mixers.length)];
      const others = mixers.filter((c) => c !== givenCode);
      familyCode = others[rng.below(others.length)];
    } else givenCode = familyCode = selected[rng.below(selected.length)];
    const fam = data.cultures[familyCode];
    const order: NameOrder = mix ? (fam.order === 'family-given' ? 'family-given' : 'given-family') : fam.order;
    const parts: NamePart[] = [];
    let ok = true;
    if (order === 'single') {
      const x = draw(pool(givenCode, 'single'));
      if (!x) ok = false;
      else parts.push(part('single', givenCode, x));
    } else {
      let given: NamePart | null = f.fixed?.given ?? null;
      if (!given) {
        const x = draw(pool(givenCode, 'given'));
        if (x) given = part('given', givenCode, x);
      }
      const families: NamePart[] = [];
      if (f.fixed?.family) families.push(f.fixed.family);
      for (let guard = 0; families.length < fam.families && guard < 20; guard++) {
        const x = draw(pool(familyCode, 'family'));
        if (!x) break;
        if (!families.some((p) => p.text === x.t)) families.push(part('family', familyCode, x));
      }
      if (!given || families.length < fam.families) ok = false;
      else if (order === 'family-given') parts.push(...families, given);
      else parts.push(given, ...families);
    }
    if (!ok) continue;
    const display = parts.map((p) => p.text).join(' ');
    if (seen.has(display)) continue;
    seen.add(display);
    const head = parts.find((p) => p.kind === 'given' || p.kind === 'single')!;
    out.push({
      display,
      culture: mix ? `${givenCode}+${familyCode}` : givenCode,
      order,
      gender: genderOf(head),
      parts,
    });
  }
  return out;
}

export function renderShortlist(names: GeneratedName[]): string {
  return names
    .map((g) => {
      const parts = g.parts.map((x) => ({ kind: x.kind, text: x.text, ...(x.native ? { native: x.native } : {}), culture: x.culture }));
      return `- ${flowValue({ display: g.display, culture: g.culture, order: g.order, gender: g.gender, parts }, false)}\n`;
    })
    .join('');
}

const ORDERS: NameOrder[] = ['given-family', 'family-given', 'single'];
const KINDS: NamePartKind[] = ['given', 'family', 'single'];

export function readShortlist(fileText: string | null): GeneratedName[] {
  if (fileText === null) return [];
  const out: GeneratedName[] = [];
  for (const line of fileText.split('\n')) {
    if (!line.trim().startsWith('-')) continue;
    let y: unknown;
    try {
      y = parseYaml(line);
    } catch {
      continue;
    }
    const g = Array.isArray(y) ? y[0] : null;
    if (!isObj(g) || typeof g.display !== 'string' || !Array.isArray(g.parts)) continue;
    const parts: NamePart[] = [];
    for (const x of g.parts) {
      if (!isObj(x) || typeof x.text !== 'string' || !KINDS.includes(x.kind as NamePartKind)) continue;
      parts.push({ kind: x.kind as NamePartKind, text: x.text, native: text(x.native), culture: text(x.culture) ?? '' });
    }
    out.push({
      display: g.display,
      culture: text(g.culture) ?? '',
      order: ORDERS.includes(g.order as NameOrder) ? (g.order as NameOrder) : 'given-family',
      gender: g.gender === 'm' || g.gender === 'f' ? g.gender : 'u',
      parts,
    });
  }
  return out;
}

interface ShortlistItem {
  text: string;
  display: string | null;
}

function shortlistItems(fileText: string): { head: string; items: ShortlistItem[] } | null {
  let head = '';
  const items: ShortlistItem[] = [];
  for (const l of fileText.split(/(?<=\n)/)) {
    if (!l) continue;
    const bare = l.replace(/[\r\n]+$/, '');
    if (bare === '-' || bare.startsWith('- ')) items.push({ text: l, display: null });
    else if (items.length && (bare === '' || /^[ \t#]/.test(bare))) items[items.length - 1].text += l;
    else if (!items.length && (bare.trim() === '' || bare.trimStart().startsWith('#'))) head += l;
    else return null;
  }
  for (const it of items) it.display = readShortlist(it.text)[0]?.display ?? null;
  return { head, items };
}

const pushItem = (text: string, item: string) => (text && !text.endsWith('\n') ? `${text}\n${item}` : text + item);

export function setShortlist(fileText: string | null, names: GeneratedName[]): string {
  const at = shortlistItems(fileText ?? '') ?? { head: '', items: [] };
  let out = at.head;
  for (const it of at.items) if (it.display === null) out = pushItem(out, it.text);
  for (const line of renderShortlist(names).split(/(?<=\n)/)) if (line) out = pushItem(out, line);
  return out;
}

export function toggleShortlist(fileText: string | null, name: GeneratedName, on: boolean): string | null {
  const at = shortlistItems(fileText ?? '');
  if (!at) {
    const names = readShortlist(fileText).filter((n) => n.display !== name.display);
    return setShortlist(null, on ? [...names, name] : names);
  }
  const has = at.items.some((it) => it.display === name.display);
  if (has === on) return null;
  let out = at.head;
  for (const it of at.items) if (it.display !== name.display) out = pushItem(out, it.text);
  return on ? pushItem(out, renderShortlist([name])) : out;
}
