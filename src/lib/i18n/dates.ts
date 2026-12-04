import { getLocale, intlTag } from '.';
import { LOCALES } from './locales';

export const dateLocale = (): string => intlTag();

function dayDate(y: number, m: number, d: number): Date {
  const date = new Date(2000, m - 1, d);
  date.setFullYear(y);
  return date;
}

export function isoOf(y: number, m: number, d: number): string | null {
  if (!Number.isInteger(y) || !Number.isInteger(m) || !Number.isInteger(d)) return null;
  if (y < 1 || y > 9999 || m < 1 || m > 12 || d < 1 || d > 31) return null;
  const date = dayDate(y, m, d);
  if (date.getFullYear() !== y || date.getMonth() !== m - 1 || date.getDate() !== d) return null;
  return `${String(y).padStart(4, '0')}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
}

export const isoOfDate = (date: Date): string => isoOf(date.getFullYear(), date.getMonth() + 1, date.getDate())!;

export function splitIso(iso: string): [number, number, number] | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!m) return null;
  const parts: [number, number, number] = [Number(m[1]), Number(m[2]), Number(m[3])];
  return isoOf(...parts) ? parts : null;
}

export function formatDate(date: Date): string {
  return new Intl.DateTimeFormat(dateLocale(), { day: 'numeric', month: 'short', year: 'numeric' })
    .formatToParts(date)
    .map((p) => (p.type === 'year' ? p.value.padStart(4, '0') : p.value))
    .join('');
}

export function formatIsoDate(iso: string): string | null {
  const parts = splitIso(iso);
  return parts ? formatDate(dayDate(...parts)) : null;
}

export function formatSortKey(key: string): string | null {
  const m = /^(\d{4}-\d{2}-\d{2})(?:T(\d{2})(?::(\d{2}))?)?$/.exec(key.trim());
  if (!m) return null;
  const day = splitIso(m[1]);
  if (!day) return null;
  if (m[2] === undefined) return formatDate(dayDate(...day));
  const [h, min] = [Number(m[2]), Number(m[3] ?? '0')];
  if (h > 23 || min > 59) return null;
  const clock = new Date(Date.UTC(2000, 0, 1, h, min));
  const time = new Intl.DateTimeFormat(dateLocale(), { hour: '2-digit', minute: '2-digit', hourCycle: 'h23', timeZone: 'UTC' }).format(clock);
  return `${formatDate(dayDate(...day))}, ${time}`;
}

export function longDate(iso: string): string {
  const parts = splitIso(iso);
  if (!parts) return iso;
  return new Intl.DateTimeFormat(dateLocale(), { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }).format(dayDate(...parts));
}

const MONTHS: Record<string, number> = {};
const NAMES = [
  ['january', 'jan', 'januari'],
  ['february', 'feb', 'februari', 'pebruari', 'peb'],
  ['march', 'mar', 'maret'],
  ['april', 'apr'],
  ['may', 'mei'],
  ['june', 'jun', 'juni'],
  ['july', 'jul', 'juli'],
  ['august', 'aug', 'agustus', 'agu', 'agt', 'ags'],
  ['september', 'sep', 'sept'],
  ['october', 'oct', 'oktober', 'okt'],
  ['november', 'nov', 'nop', 'nopember'],
  ['december', 'dec', 'desember', 'des'],
];
NAMES.forEach((names, i) => names.forEach((n) => (MONTHS[n] = i + 1)));

export function parseUserDate(text: string): string | null {
  const s = text.trim().replace(/\s+/g, ' ');
  let m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(s);
  if (m) return isoOf(Number(m[1]), Number(m[2]), Number(m[3]));
  m = /^(\d{1,2})([/.-])(\d{1,2})\2(\d{4})$/.exec(s);
  if (m) return isoOf(Number(m[4]), Number(m[3]), Number(m[1]));
  m = /^(\d{1,2})\.? ([\p{L}]+)\.?,? (\d{4})$/u.exec(s);
  if (m) {
    const month = MONTHS[m[2].toLowerCase()];
    return month ? isoOf(Number(m[3]), month, Number(m[1])) : null;
  }
  return null;
}

const weekStart = (): number => LOCALES[getLocale()].weekStart;

export function weekdayNames(): [string, string][] {
  const loc = dateLocale();
  const short = new Intl.DateTimeFormat(loc, { weekday: 'short' });
  const long = new Intl.DateTimeFormat(loc, { weekday: 'long' });
  return Array.from({ length: 7 }, (_, i) => {
    const date = dayDate(2026, 10, 18 + ((weekStart() + i) % 7));
    return [short.format(date), long.format(date)];
  });
}

export function monthTitle(y: number, m: number): string {
  return new Intl.DateTimeFormat(dateLocale(), { month: 'long', year: 'numeric' }).format(dayDate(y, m, 1));
}

export function monthGrid(y: number, m: number): string[][] {
  const first = dayDate(y, m, 1);
  const lead = (first.getDay() - weekStart() + 7) % 7;
  const count = daysIn(y, m);
  const weeks: string[][] = [];
  const total = Math.ceil((lead + count) / 7) * 7;
  for (let i = 0; i < total; i++) {
    if (i % 7 === 0) weeks.push([]);
    weeks.at(-1)!.push(isoOfDate(addDays(first, i - lead)));
  }
  return weeks;
}

const isLeap = (y: number) => (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0;

function daysIn(y: number, m: number): number {
  return [31, isLeap(y) ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1];
}

function addDays(date: Date, n: number): Date {
  const d = new Date(date.getTime());
  d.setDate(d.getDate() + n);
  return d;
}

export function shiftDay(iso: string, n: number): string {
  const p = splitIso(iso)!;
  return isoOfDate(addDays(dayDate(...p), n));
}

export function shiftMonth(iso: string, n: number): string {
  const [y, m, d] = splitIso(iso)!;
  const index = y * 12 + (m - 1) + n;
  const ny = Math.floor(index / 12);
  const nm = (index % 12) + 1;
  return isoOf(ny, nm, Math.min(d, daysIn(ny, nm)))!;
}
