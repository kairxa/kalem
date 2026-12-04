import { messages, t, type MessageKey } from '../../i18n';
import type { JsonValue } from '../../ipc';
import { displayValue, parseNumber } from '../../stores/fields';

export function fieldLabel(key: string): string {
  const k = `codex.field.${key}`;
  return k in messages.en ? t(k as MessageKey) : key;
}

const isScalar = (v: JsonValue) => v === null || typeof v === 'number' || typeof v === 'boolean' || (typeof v === 'string' && !/[\r\n]/.test(v));

export function entryFieldText(value: JsonValue | undefined): { text: string; editable: boolean } {
  if (value === undefined || value === null) return { text: '', editable: true };
  if (typeof value === 'string') return { text: value, editable: !/[\r\n]/.test(value) };
  if (Array.isArray(value)) {
    const ok = value.every((x) => isScalar(x) && !(typeof x === 'string' && x.includes(',')));
    return { text: ok ? displayValue(value) : JSON.stringify(value, null, 1), editable: ok };
  }
  if (typeof value === 'object') return { text: JSON.stringify(value, null, 1), editable: false };
  return { text: String(value), editable: true };
}

export function entryFieldValue(old: JsonValue | undefined, raw: string): JsonValue {
  const s = raw.trim();
  if (Array.isArray(old)) {
    const items = s.split(',').map((x) => x.trim()).filter(Boolean);
    const numbers = old.length > 0 && old.every((x) => typeof x === 'number');
    return items.map((x) => (numbers ? (parseNumber(x) ?? x) : x));
  }
  if (typeof old === 'number') return parseNumber(s) ?? s;
  if (typeof old === 'boolean' && /^(true|false)$/i.test(s)) return s.toLowerCase() === 'true';
  return s;
}
