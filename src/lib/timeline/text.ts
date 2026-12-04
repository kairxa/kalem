import { t, type MessageKey } from '../i18n';
import type { CalendarConfig } from '../ipc/types/CalendarConfig';
import type { CalendarSystem } from '../ipc/types/CalendarSystem';
import type { ContinuityIssue } from '../ipc/types/ContinuityIssue';
import type { DatePrecision } from '../ipc/types/DatePrecision';
import type { TimelineItem } from '../ipc/types/TimelineItem';
import { roman } from './layout';

export const SYSTEMS: CalendarSystem[] = ['gregorian', 'japanese', 'hijri-umm-al-qura', 'hijri-tabular', 'chinese', 'dangi', 'hebrew', 'buddhist', 'persian', 'relative', 'custom'];

const SYSTEM_KEYS: Record<CalendarSystem, MessageKey> = {
  gregorian: 'timeline.cal.gregorian',
  japanese: 'timeline.cal.japanese',
  'hijri-umm-al-qura': 'timeline.cal.hijriUmmAlQura',
  'hijri-tabular': 'timeline.cal.hijriTabular',
  chinese: 'timeline.cal.chinese',
  dangi: 'timeline.cal.dangi',
  hebrew: 'timeline.cal.hebrew',
  buddhist: 'timeline.cal.buddhist',
  persian: 'timeline.cal.persian',
  relative: 'timeline.cal.relative',
  custom: 'timeline.cal.custom',
};

export function systemName(system: CalendarSystem): string {
  return t(SYSTEM_KEYS[system]);
}

export function calendarName(c: CalendarConfig | null | undefined): string {
  if (!c) return t('timeline.cal.none');
  if (c.system === 'custom' && c.custom?.name.trim()) return c.custom.name.trim();
  return systemName(c.system);
}

export function itemTitle(item: TimelineItem): string {
  if (item.source !== 'codex') return item.title;
  if (item.codex_field === 'born') return t('timeline.item.born', { name: item.title });
  if (item.codex_field === 'died') return t('timeline.item.died', { name: item.title });
  return item.title;
}

export function tintOf(item: TimelineItem): string {
  if (item.source === 'event') return 'kuchiba';
  if (item.source === 'codex') return item.codex_field === 'date' ? 'fuji' : 'kaki';
  switch (item.status) {
    case 'done':
      return 'koke';
    case 'draft':
      return 'ai';
    case 'revised':
      return 'fuji';
    default:
      return 'nezumi';
  }
}

export function cueText(item: TimelineItem): string | null {
  const m = item.manuscript;
  return m ? t('timeline.cue', { chapter: roman(m.chapter), scene: m.scene }) : null;
}

export function shortName(name: string): string {
  return name.trim().split(/\s+/)[0] ?? name;
}

export function issueText(issue: ContinuityIssue, item: TimelineItem): string {
  const key: MessageKey = issue.kind === 'after_death' ? 'timeline.qy.afterDeath' : 'timeline.qy.beforeBirth';
  return t(key, { name: issue.name, title: itemTitle(item), days: issue.days });
}

export function sourceName(source: TimelineItem['source']): string {
  return t(source === 'scene' ? 'timeline.source.scene' : source === 'event' ? 'timeline.source.event' : 'timeline.source.codex');
}

function isLeap(y: number): boolean {
  return ((y % 4) + 4) % 4 === 0 && (((y % 100) + 100) % 100 !== 0 || ((y % 400) + 400) % 400 === 0);
}

function fixedFromGregorian(y: number, m: number, d: number): number {
  const p = y - 1;
  const adj = m <= 2 ? 0 : isLeap(y) ? -1 : -2;
  return 365 * p + Math.floor(p / 4) - Math.floor(p / 100) + Math.floor(p / 400) + Math.floor((367 * m - 362) / 12) + adj + d;
}

function ymdOf(day: number): [number, number, number] {
  let y = Math.floor((day - 1) / 365.2425) + 1;
  while (fixedFromGregorian(y, 1, 1) > day) y--;
  while (fixedFromGregorian(y + 1, 1, 1) <= day) y++;
  let m = 1;
  while (m < 12 && fixedFromGregorian(y, m + 1, 1) <= day) m++;
  return [y, m, day - fixedFromGregorian(y, m, 1) + 1];
}

export function canonicalOf(day: number, minute: number | null, precision: DatePrecision, circa: boolean): string {
  const [y, m, d] = ymdOf(day);
  const pad = (n: number, w = 2) => String(Math.abs(n)).padStart(w, '0');
  const ys = y >= 0 && y <= 9999 ? pad(y, 4) : y < 0 ? `-${pad(-y, 4)}` : String(y);
  const date = `${ys}-${pad(m)}-${pad(d)}`;
  const c = circa ? '~' : '';
  const min = minute ?? 0;
  switch (precision) {
    case 'minute':
      return `${c}${date}T${pad(Math.floor(min / 60))}:${pad(min % 60)}`;
    case 'hour':
      if (min % 60 !== 0) return canonicalOf(day, min, 'minute', circa);
      return `${c}${date}T${pad(Math.floor(min / 60))}`;
    case 'day':
      return `${c}${date}`;
    case 'month':
      return d === 1 ? `${c}${ys}-${pad(m)}` : `${c}${date}/month`;
    case 'year':
      return m === 1 && d === 1 ? `${c}${ys}` : `${c}${date}/year`;
    default:
      return m === 1 && d === 1 ? `${c}era:${ys}` : `${c}${date}/era`;
  }
}

export function snapAt(minutes: number, hpd: number, precision: DatePrecision): { day: number; minute: number | null } {
  const dayMin = hpd * 60;
  const day = Math.floor(minutes / dayMin);
  if (precision !== 'hour' && precision !== 'minute') return { day, minute: null };
  const min = Math.round((minutes - day * dayMin) / 15) * 15;
  return { day, minute: Math.min(dayMin - 15, min) };
}

export function canonicalAt(minutes: number, hpd: number, precision: DatePrecision): string {
  const at = snapAt(minutes, hpd, precision);
  return canonicalOf(at.day, at.minute, precision === 'hour' ? 'minute' : precision, false);
}

export function reason(e: unknown): string {
  const text = e instanceof Error ? e.message : String(e);
  return text.replace(/^timeline_\w+: /, '').replace(/^(date|calendar|timeline): /, '');
}
