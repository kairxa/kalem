import { messages, t, type MessageKey } from '../i18n';
import { parseUserDate } from '../i18n/dates';
import type { FieldDef, FieldType, JsonValue } from '../ipc';

export function fieldName(def: Pick<FieldDef, 'key' | 'name'>): string {
  if (def.name?.trim()) return def.name;
  const key = `field.${def.key}`;
  return key in messages.en ? t(key as MessageKey) : def.key;
}

export function displayValue(value: JsonValue | undefined): string {
  if (value === null || value === undefined) return '';
  if (Array.isArray(value)) return value.map(displayValue).filter(Boolean).join(', ');
  if (typeof value === 'object') return JSON.stringify(value);
  return String(value);
}

export function listValue(value: JsonValue | undefined): string[] {
  if (value === null || value === undefined || value === '') return [];
  if (Array.isArray(value)) return value.map(displayValue).filter(Boolean);
  return [displayValue(value)];
}

export function inputText(type: FieldType, value: JsonValue | undefined): string {
  if (type === 'plotlines') return listValue(value).join(', ');
  return oneLine(displayValue(value));
}

export function oneLine(text: string | null | undefined): string {
  return (text ?? '').replace(/\s+/g, ' ').trim();
}

export type Parsed = { ok: true; value: JsonValue | null } | { ok: false };

export function isIsoDate(s: string): boolean {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(s);
  if (!m) return false;
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
  const date = new Date(Date.UTC(y, mo - 1, d));
  return date.getUTCFullYear() === y && date.getUTCMonth() === mo - 1 && date.getUTCDate() === d;
}

export function parseNumber(raw: string): number | null {
  const s = raw.trim().replace(/\s+/g, '');
  if (!/^[-+]?(\d+([.,]\d+)?|[.,]\d+)$/.test(s)) return null;
  if (/^[-+]?[1-9]\d{0,2}[.,]\d{3}$/.test(s)) return null;
  const n = Number(s.replace(',', '.'));
  return Number.isFinite(n) ? n : null;
}

export function parseInput(type: FieldType, raw: string): Parsed {
  const s = raw.trim();
  switch (type) {
    case 'number': {
      if (!s) return { ok: true, value: null };
      const n = parseNumber(s);
      return n === null ? { ok: false } : { ok: true, value: n };
    }
    case 'date':
      if (!s) return { ok: true, value: null };
      const iso = parseUserDate(s);
      return iso ? { ok: true, value: iso } : { ok: false };
    case 'plotlines': {
      const list = uniqueList(s.split(','));
      return { ok: true, value: list.length ? list : null };
    }
    default:
      return { ok: true, value: s || null };
  }
}

export function uniqueList(values: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of values) {
    const v = raw.trim();
    const key = v.toLocaleLowerCase();
    if (!v || seen.has(key)) continue;
    seen.add(key);
    out.push(v);
  }
  return out;
}

export function sameValue(a: JsonValue | null | undefined, b: JsonValue | null | undefined): boolean {
  const norm = (v: JsonValue | null | undefined) => (v === undefined || v === '' ? null : v);
  return JSON.stringify(norm(a)) === JSON.stringify(norm(b));
}

export function fieldKey(name: string, taken: Iterable<string>): string {
  let base = name
    .normalize('NFKD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_+|_+$/g, '');
  if (!base) base = 'field';
  if (/^[0-9]/.test(base)) base = `f_${base}`;
  base = base.slice(0, 32).replace(/_+$/, '');
  const used = new Set(taken);
  if (!used.has(base)) return base;
  for (let i = 2; ; i++) {
    const suffix = `_${i}`;
    const key = base.slice(0, 32 - suffix.length) + suffix;
    if (!used.has(key)) return key;
  }
}

export const NEW_FIELD_TYPES: readonly FieldType[] = ['text', 'number', 'date', 'choice'];

export function typeName(type: FieldType): string {
  return t(`fieldType.${type}` as MessageKey);
}
