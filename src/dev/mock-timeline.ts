import type { CalendarConfig } from '../lib/ipc/types/CalendarConfig';
import type { CodexEntry } from '../lib/ipc/types/CodexEntry';
import type { ContinuityIssue } from '../lib/ipc/types/ContinuityIssue';
import type { ContinuityKind } from '../lib/ipc/types/ContinuityKind';
import type { CustomCalendar } from '../lib/ipc/types/CustomCalendar';
import type { DateInput } from '../lib/ipc/types/DateInput';
import type { DateParts } from '../lib/ipc/types/DateParts';
import type { DatePrecision } from '../lib/ipc/types/DatePrecision';
import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';
import type { Lifespan } from '../lib/ipc/types/Lifespan';
import type { ParsedWhen } from '../lib/ipc/types/ParsedWhen';
import type { StoryInstant } from '../lib/ipc/types/StoryInstant';
import type { TimelineCast } from '../lib/ipc/types/TimelineCast';
import type { TimelineEvent } from '../lib/ipc/types/TimelineEvent';
import type { TimelineEventPatch } from '../lib/ipc/types/TimelineEventPatch';
import type { TimelineItem } from '../lib/ipc/types/TimelineItem';
import type { TimelineMark } from '../lib/ipc/types/TimelineMark';
import type { TimelineSnapshot } from '../lib/ipc/types/TimelineSnapshot';
import type { UnscheduledScene } from '../lib/ipc/types/UnscheduledScene';

export interface StoredEvent {
  id: string;
  title: string;
  when: string;
  when_end?: string;
  circa?: boolean;
  plotlines?: string[];
  participants?: string[];
  location?: string;
  notes?: string;
  is_memory?: boolean;
}

export interface MockTimelineState {
  calendar: CalendarConfig | null;
  secondary: CalendarConfig | null;
  events: StoredEvent[];
  lang?: string;
  trash?: { index: number; event: StoredEvent }[];
}

export interface SceneInput {
  id: string;
  title: string;
  parent: string;
  status: string | null;
  label: string | null;
  synopsis: string | null;
  meta: Record<string, JsonValue>;
}

const PRECISIONS: DatePrecision[] = ['era', 'year', 'month', 'day', 'hour', 'minute'];
const rank = (p: DatePrecision) => PRECISIONS.indexOf(p);
const MONTHS_EN = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const MONTHS_ID = ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des'];
const LONG_EN = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const LONG_ID = ['Januari', 'Februari', 'Maret', 'April', 'Mei', 'Juni', 'Juli', 'Agustus', 'September', 'Oktober', 'November', 'Desember'];
const WEEK_EN = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const WEEK_ID = ['Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab', 'Min'];
const INTL: Record<string, string> = {
  japanese: 'japanese',
  'hijri-umm-al-qura': 'islamic-umalqura',
  'hijri-tabular': 'islamic-civil',
  chinese: 'chinese',
  dangi: 'dangi',
  hebrew: 'hebrew',
  buddhist: 'buddhist',
  persian: 'persian',
};
const UNIX_RD = 719163;
const div = (a: number, b: number) => Math.floor(a / b);
const mod = (a: number, b: number) => ((a % b) + b) % b;

export class TimelineError extends Error {}

function isLeap(y: number): boolean {
  return mod(y, 4) === 0 && (mod(y, 100) !== 0 || mod(y, 400) === 0);
}

function daysInMonth(y: number, m: number): number {
  if (m === 2) return isLeap(y) ? 29 : 28;
  return [4, 6, 9, 11].includes(m) ? 30 : 31;
}

export function fixedFromGregorian(y: number, m: number, d: number): number {
  const p = y - 1;
  const adj = m <= 2 ? 0 : isLeap(y) ? -1 : -2;
  return 365 * p + div(p, 4) - div(p, 100) + div(p, 400) + div(367 * m - 362, 12) + adj + d;
}

export function gregorianFromFixed(day: number): [number, number, number] {
  const d0 = day - 1;
  const n400 = div(d0, 146097);
  const d1 = mod(d0, 146097);
  const n100 = div(d1, 36524);
  const d2 = mod(d1, 36524);
  const n4 = div(d2, 1461);
  const d3 = mod(d2, 1461);
  const n1 = div(d3, 365);
  let year = 400 * n400 + 100 * n100 + 4 * n4 + n1;
  if (!(n100 === 4 || n1 === 4)) year += 1;
  const prior = day - fixedFromGregorian(year, 1, 1);
  const corr = day < fixedFromGregorian(year, 3, 1) ? 0 : isLeap(year) ? 1 : 2;
  const month = div(12 * (prior + corr) + 373, 367);
  return [year, month, day - fixedFromGregorian(year, month, 1) + 1];
}

const pad = (n: number, w = 2) => String(Math.abs(n)).padStart(w, '0');
const clock = (m: number) => `${pad(Math.floor(m / 60))}:${pad(m % 60)}`;

function yearString(y: number): string {
  if (y >= 0 && y <= 9999) return pad(y, 4);
  return y < 0 ? `-${pad(-y, 4)}` : String(y);
}

export function canonical(at: StoryInstant): string {
  const [y, m, d] = gregorianFromFixed(at.day);
  const ys = yearString(y);
  const c = at.circa ? '~' : '';
  const full = `${ys}-${pad(m)}-${pad(d)}`;
  switch (at.precision) {
    case 'era':
      return m === 1 && d === 1 ? `${c}era:${ys}` : `${c}${full}/era`;
    case 'year':
      return m === 1 && d === 1 ? `${c}${ys}` : `${c}${full}/year`;
    case 'month':
      return d === 1 ? `${c}${ys}-${pad(m)}` : `${c}${full}/month`;
    case 'day':
      return `${c}${full}`;
    case 'hour':
      return `${c}${full}T${pad(Math.floor((at.minute ?? 0) / 60))}`;
    default:
      return `${c}${full}T${clock(at.minute ?? 0)}`;
  }
}

export function sortKey(at: StoryInstant): string {
  const [y] = gregorianFromFixed(at.day);
  if (y < 1) {
    const base = `0000.${String(at.day + 1_000_000_000_000).padStart(13, '0')}`;
    return at.minute !== null ? `${base}.${pad(at.minute, 4)}` : base;
  }
  return canonical({ ...at, circa: false, precision: at.precision === 'era' ? 'year' : at.precision });
}

export function parseSortKey(key: string): StoryInstant | null {
  const text = key.trim();
  if (!text.startsWith('0000.')) return parseCanonical(text);
  const m = /^0000\.(\d+)(?:\.(\d+))?$/.exec(text);
  if (!m) return null;
  const day = Number(m[1]) - 1_000_000_000_000;
  if (!Number.isSafeInteger(day) || gregorianFromFixed(day)[0] >= 1) return null;
  return m[2] !== undefined ? { day, minute: Number(m[2]), precision: 'minute', circa: false } : { day, minute: null, precision: 'day', circa: false };
}

export function shiftEnd(end: StoryInstant, was: StoryInstant, at: StoryInstant, hoursPerDay: number): StoryInstant {
  const days = at.day - was.day;
  if (end.minute === null) return { ...end, day: end.day + days };
  const dayLen = Math.max(1, hoursPerDay) * 60;
  const clock = was.minute !== null && at.minute !== null ? at.minute - was.minute : 0;
  const total = end.day * dayLen + end.minute + days * dayLen + clock;
  const day = Math.floor(total / dayLen);
  const minute = total - day * dayLen;
  return { ...end, day, minute, precision: end.precision === 'hour' && minute % 60 !== 0 ? 'minute' : end.precision };
}

const CANON = /^(~)?\s*(era:)?(-|\+)?(\d{4,10})(?:-(\d{2})(?:-(\d{2})(?:T(\d{2})(?::(\d{2}))?)?)?)?(?:\/(era|year|month))?$/;

export function parseCanonical(text: string): StoryInstant | null {
  const m = CANON.exec(text.trim());
  if (!m) return null;
  const [, circa, era, sign, ys, ms, ds, hs, mins, coarse] = m;
  const year = (sign === '-' ? -1 : 1) * Number(ys);
  const month = ms ? Number(ms) : null;
  const day = ds ? Number(ds) : null;
  if (era && (month || hs || coarse)) return null;
  if (coarse && (!ds || hs)) return null;
  if (month !== null && (month < 1 || month > 12)) return null;
  if (day !== null && (day < 1 || day > daysInMonth(year, month!))) return null;
  if (mins && Number(mins) > 59) return null;
  const precision: DatePrecision = coarse ? (coarse as DatePrecision) : era ? 'era' : hs ? (mins ? 'minute' : 'hour') : day ? 'day' : month ? 'month' : 'year';
  const minute = hs ? Number(hs) * 60 + Number(mins ?? 0) : null;
  return { day: fixedFromGregorian(year, month ?? 1, day ?? 1), minute, precision, circa: !!circa };
}

export function presets(): CustomCalendar[] {
  const months = (list: [string, number][]) => list.map(([name, days]) => ({ name, days }));
  return [
    { name: '12 × 30 days', epoch: '0001-01-01', months: months(Array.from({ length: 12 }, (_, i) => [`Month ${i + 1}`, 30] as [string, number])), eras: [], leap: null, weekdays: [], hours_per_day: 24 },
    {
      name: 'Renamed Earth',
      epoch: '0001-01-01',
      months: months([['Deepwinter', 31], ['Thaw', 28], ['Seedtime', 31], ['Rains', 30], ['Bloom', 31], ['Highsun', 30], ['Harvest', 31], ['Embers', 31], ['Fallow', 30], ['Mist', 31], ['Frost', 30], ['Longnight', 31]]),
      eras: [{ name: 'Common Reckoning', abbr: 'CR', start_year: 1, negative: false }],
      leap: { every_n_years: 4, month_index: 1, extra_days: 1 },
      weekdays: [],
      hours_per_day: 24,
    },
    {
      name: 'Reckoning of Aster',
      epoch: '0001-01-01',
      months: months([['Frostmoon', 30], ['Thawmoon', 30], ['Seedmoon', 30], ['Bloommoon', 30], ['Sunmoon', 30], ['Harvestmoon', 30], ['Embermoon', 30], ['Starmoon', 30], ['Lanternmoon', 30], ['Deepmoon', 30], ['Hollowtide', 5]]),
      eras: [
        { name: 'Before Rising', abbr: 'BR', start_year: 0, negative: true },
        { name: 'After Rising', abbr: 'AR', start_year: 1, negative: false },
      ],
      leap: { every_n_years: 4, month_index: 10, extra_days: 1 },
      weekdays: ['Moonday', 'Emberday', 'Tideday', 'Starday', 'Restday'],
      hours_per_day: 24,
    },
  ];
}

interface Fields {
  year: number;
  month: number;
  day: number;
}

export class MockCalendar {
  readonly hoursPerDay: number;
  readonly avgYearDays: number;
  private readonly custom: CustomCalendar | null;
  private readonly epoch: number;
  private readonly base: number;
  private readonly anchor: number;

  constructor(
    readonly config: CalendarConfig,
    readonly lang: 'en' | 'id',
  ) {
    this.custom = config.system === 'custom' ? config.custom : null;
    if (config.system === 'custom') {
      const c = this.custom;
      if (!c || !c.months.length) throw new TimelineError('a custom calendar needs its months');
      if (c.months.some((m) => !m.name.trim())) throw new TimelineError('a month needs a name');
      if (c.months.some((m) => m.days < 1 || m.days > 400)) throw new TimelineError('a month has 1 to 400 days');
      if (c.leap && (c.leap.every_n_years < 1 || c.leap.month_index >= c.months.length || c.leap.extra_days < 1)) throw new TimelineError('the leap month is not in the calendar');
      if (c.hours_per_day < 1 || c.hours_per_day > 99) throw new TimelineError('a day has 1 to 99 hours');
    }
    this.epoch = parseCanonical(this.custom?.epoch ?? '0001-01-01')?.day ?? 1;
    this.base = this.custom ? this.custom.months.reduce((s, m) => s + m.days, 0) : 365;
    this.hoursPerDay = this.custom?.hours_per_day ?? 24;
    const leap = this.custom?.leap;
    this.avgYearDays = this.custom ? this.base + (leap ? leap.extra_days / leap.every_n_years : 0) : config.system.startsWith('hijri') ? 354.367 : 365.2425;
    const a = config.system === 'relative' ? parseCanonical(config.anchor ?? '') : null;
    this.anchor = a?.day ?? 1;
  }

  private yearStartCustom(y: number): number {
    const leap = this.custom!.leap;
    const k = y - 1;
    return this.epoch + k * this.base + (leap ? div(k, leap.every_n_years) * leap.extra_days : 0);
  }

  private lengths(y: number): number[] {
    const out = this.custom!.months.map((m) => m.days);
    const leap = this.custom!.leap;
    if (leap && mod(y, leap.every_n_years) === 0) out[leap.month_index] += leap.extra_days;
    return out;
  }

  private customYearOf(day: number): number {
    let y = 1 + Math.floor((day - this.epoch) / this.avgYearDays);
    while (this.yearStartCustom(y) > day) y--;
    while (this.yearStartCustom(y + 1) <= day) y++;
    return y;
  }

  fields(day: number): Fields {
    if (this.custom) {
      const year = this.customYearOf(day);
      let rest = day - this.yearStartCustom(year);
      let month = 1;
      for (const len of this.lengths(year)) {
        if (rest < len) break;
        rest -= len;
        month++;
      }
      return { year, month: Math.min(month, this.custom.months.length), day: rest + 1 };
    }
    const [year, month, d] = gregorianFromFixed(day);
    return { year, month, day: d };
  }

  age(born: number, at: number): number {
    if (this.config.system === 'relative') return Math.floor((at - born) / 365.2425);
    const b = this.fields(born);
    const a = this.fields(at);
    let y = a.year - b.year;
    if (a.month < b.month || (a.month === b.month && a.day < b.day)) y--;
    return y;
  }

  private eraOf(y: number): [string, number] | null {
    const eras = this.custom?.eras ?? [];
    const pos = eras.filter((e) => !e.negative && e.start_year <= y).sort((a, b) => b.start_year - a.start_year)[0];
    if (pos) return [pos.abbr || pos.name, y - pos.start_year + 1];
    const neg = eras.filter((e) => e.negative && e.start_year >= y).sort((a, b) => a.start_year - b.start_year)[0];
    return neg ? [neg.abbr || neg.name, neg.start_year - y + 1] : null;
  }

  private intl(day: number, precision: DatePrecision): string {
    const date = new Date((day - UNIX_RD) * 86_400_000);
    const opts: Intl.DateTimeFormatOptions = { timeZone: 'UTC', year: 'numeric' };
    if (rank(precision) >= rank('month')) opts.month = 'long';
    if (rank(precision) >= rank('day')) opts.day = 'numeric';
    if (this.config.system !== 'chinese' && this.config.system !== 'dangi') opts.era = 'short';
    const parts = new Intl.DateTimeFormat(`en-u-ca-${INTL[this.config.system]}`, opts).formatToParts(date);
    const get = (t: string) => parts.filter((p) => p.type === t).map((p) => p.value).join('');
    const year = [get('relatedYear') || get('year') || get('yearName'), get('era')].filter(Boolean).join(' ');
    return [get('day'), get('month'), year].filter(Boolean).join(' ');
  }

  private dateText(day: number, precision: DatePrecision): string {
    const sys = this.config.system;
    if (sys === 'relative') return `${this.lang === 'id' ? 'Hari' : 'Day'} ${day - this.anchor + 1}`;
    if (INTL[sys]) return this.intl(day, precision);
    const f = this.fields(day);
    let year: string;
    let month: string;
    if (this.custom) {
      const era = this.eraOf(f.year);
      year = era ? `${era[1]} ${era[0]}` : String(f.year);
      month = this.custom.months[f.month - 1].name;
    } else {
      year = f.year >= 1 ? String(f.year) : `${1 - f.year} ${this.lang === 'id' ? 'SM' : 'BCE'}`;
      month = (this.lang === 'id' ? MONTHS_ID : MONTHS_EN)[f.month - 1];
    }
    if (precision === 'era' || precision === 'year') return year;
    if (precision === 'month') return `${month} ${year}`;
    return `${f.day} ${month} ${year}`;
  }

  format(at: StoryInstant): string {
    let core = this.dateText(at.day, at.precision);
    if ((at.precision === 'hour' || at.precision === 'minute') && at.minute !== null) core = `${core}, ${clock(at.minute)}`;
    return at.circa || at.precision === 'era' ? `c. ${core}` : core;
  }

  weekday(day: number): string | null {
    if (this.custom) return this.custom.weekdays.length ? this.custom.weekdays[mod(day - this.epoch, this.custom.weekdays.length)] : null;
    if (this.config.system === 'relative') return null;
    return (this.lang === 'id' ? WEEK_ID : WEEK_EN)[mod(day - 1, 7)];
  }

  formatShort(at: StoryInstant): string {
    if (rank(at.precision) < rank('day') || this.config.system === 'relative') return this.format(at);
    const full = this.dateText(at.day, 'day');
    const year = this.dateText(at.day, 'year');
    let core = full.endsWith(` ${year}`) ? full.slice(0, -year.length - 1) : full;
    if ((at.precision === 'hour' || at.precision === 'minute') && at.minute !== null) core = `${core}, ${clock(at.minute)}`;
    return at.circa ? `c. ${core}` : core;
  }

  yearLabel(day: number): string {
    return this.dateText(day, 'year');
  }

  formatLong(at: StoryInstant): string {
    const text = this.format(at);
    const w = rank(at.precision) >= rank('day') ? this.weekday(at.day) : null;
    return w ? `${w}, ${text}` : text;
  }

  yearStart(year: number): number {
    return this.custom ? this.yearStartCustom(year) : fixedFromGregorian(year, 1, 1);
  }

  yearMarks(lo: number, hi: number, max: number): TimelineMark[] {
    if (hi < lo) return [];
    const nice = (span: number) => {
      for (let b = 1; ; b *= 10) for (const m of [1, 2, 5]) if (span / (b * m) <= max) return b * m;
    };
    if (this.config.system === 'relative') {
      const s = nice(Math.max(1, hi - lo));
      const out: TimelineMark[] = [];
      for (let d = div(lo - this.anchor, s) * s + this.anchor; d <= hi + s && out.length <= max; d += s) out.push({ day: d, label: this.dateText(d, 'day') });
      return out;
    }
    const first = this.fields(lo).year;
    const last = this.fields(hi).year + 1;
    const s = nice(Math.max(1, last - first));
    const out: TimelineMark[] = [];
    for (let y = div(first, s) * s; y <= last && out.length <= max; y += s) {
      const day = this.yearStart(y);
      out.push({ day, label: this.dateText(day, 'year') });
    }
    return out;
  }

  monthMarks(yearDay: number): TimelineMark[] {
    if (this.config.system === 'relative') return [];
    const y = this.fields(yearDay).year;
    if (this.custom) {
      let day = this.yearStartCustom(y);
      return this.lengths(y).map((len, i) => {
        const m = { day, label: this.custom!.months[i].name };
        day += len;
        return m;
      });
    }
    return Array.from({ length: 12 }, (_, i) => {
      const day = fixedFromGregorian(y, i + 1, 1);
      return { day, label: INTL[this.config.system] ? this.intl(day, 'month').split(' ')[0] : (this.lang === 'id' ? MONTHS_ID : MONTHS_EN)[i] };
    });
  }

  parts(day: number): DateParts | null {
    const sys = this.config.system;
    if (sys === 'relative' || INTL[sys]) return null;
    const f = this.fields(day);
    let era: string | null = null;
    let year = f.year;
    if (this.custom) {
      const eras = this.custom.eras;
      const pos = eras.filter((e) => !e.negative && e.start_year <= f.year).sort((a, b) => b.start_year - a.start_year)[0];
      const neg = pos ? null : eras.filter((e) => e.negative && e.start_year >= f.year).sort((a, b) => a.start_year - b.start_year)[0];
      if (pos) [era, year] = [pos.name.trim(), f.year - pos.start_year + 1];
      else if (neg) [era, year] = [neg.name.trim(), neg.start_year - f.year + 1];
    }
    const p = { era, year, month: f.month, day: f.day };
    try {
      return this.dayOfParts(era, year, f.month, f.day) === day ? p : null;
    } catch {
      return null;
    }
  }

  monthLabels(): string[] {
    const sys = this.config.system;
    if (sys === 'relative' || INTL[sys]) return [];
    return this.custom ? this.custom.months.map((m) => m.name) : this.lang === 'id' ? LONG_ID : LONG_EN;
  }

  eraLabels(): string[] {
    return (this.custom?.eras ?? []).map((e) => e.name.trim()).filter(Boolean);
  }

  private dayOfParts(era: string | null, y: number, m: number, d: number): number {
    const name = era?.trim().toLowerCase();
    const def = name ? this.custom?.eras.find((e) => e.name.trim().toLowerCase() === name || e.abbr.trim().toLowerCase() === name) : undefined;
    if (name && !def) throw new TimelineError(`unknown era: ${era}`);
    let year = y;
    if (def) year = def.negative ? def.start_year - y + 1 : def.start_year + y - 1;
    else if (this.custom) {
      const last = [...this.custom.eras].reverse().find((e) => !e.negative);
      if (last) year = last.start_year + y - 1;
    }
    if (this.custom) {
      const lens = this.lengths(year);
      if (m < 1 || m > lens.length || d < 1 || d > lens[m - 1]) throw new TimelineError('that day is not in the calendar');
      return this.yearStartCustom(year) + lens.slice(0, m - 1).reduce((s, x) => s + x, 0) + d - 1;
    }
    if (m < 1 || m > 12 || d < 1 || d > daysInMonth(year, m)) throw new TimelineError('that day is not in the calendar');
    return fixedFromGregorian(year, m, d);
  }

  compose(input: DateInput): StoryInstant {
    const sys = this.config.system;
    if (sys === 'relative' || INTL[sys]) throw new TimelineError('type this date as text');
    if (input.minute !== null && (input.month === null || input.day === null)) throw new TimelineError('a time needs a full date');
    if (input.minute !== null && input.minute >= this.hoursPerDay * 60) throw new TimelineError('that time is past the end of the day');
    const precision: DatePrecision = input.month === null ? 'year' : input.day === null ? 'month' : input.minute === null ? 'day' : 'minute';
    const day = this.dayOfParts(input.era, input.year, input.month ?? 1, input.day ?? 1);
    return { day, minute: input.minute, precision, circa: input.circa };
  }

  parse(text: string, lenient = false): StoryInstant {
    const exact = parseCanonical(text);
    if (exact) return exact;
    let rest = text.trim();
    let circa = false;
    for (;;) {
      const m = /^(~|c\.|ca\.|circa\b|sekitar\b|around\b)\s*/i.exec(rest);
      if (!m) break;
      circa = true;
      rest = rest.slice(m[0].length);
    }
    const again = parseCanonical(rest);
    if (again) return { ...again, circa: again.circa || circa };
    const time = /(\d{1,2}):(\d{2})/.exec(rest);
    const minute = time ? Number(time[1]) * 60 + Number(time[2]) : null;
    if (time && (Number(time[2]) > 59 || minute! >= this.hoursPerDay * 60)) throw new TimelineError('that time is past the end of the day');
    if (time) rest = rest.replace(time[0], ' ');
    const finish = (day: number, precision: DatePrecision): StoryInstant => ({ day, minute: minute ?? null, precision: minute !== null ? 'minute' : precision, circa });
    const words = rest.split(/[\s,/]+/).filter(Boolean);
    if (this.config.system === 'relative') {
      const n = words.map(Number).filter((x) => Number.isInteger(x));
      if (n.length !== 1 || words.some((w) => !/^-?\d+$/.test(w) && !/^(day|hari)$/i.test(w))) throw new TimelineError('write a day number, like Day 3');
      return finish(this.anchor + n[0] - 1, 'day');
    }
    const names = this.custom ? this.custom.months.map((m) => [m.name]) : MONTHS_EN.map((m, i) => [LONG_EN[i], LONG_ID[i], m, MONTHS_ID[i]]);
    const eras: [string, number, boolean][] = this.custom
      ? this.custom.eras.flatMap((e) => [[e.name, e.start_year, e.negative], [e.abbr, e.start_year, e.negative]] as [string, number, boolean][]).filter(([n]) => n)
      : [['BCE', 0, true], ['BC', 0, true], ['SM', 0, true], ['CE', 1, false], ['AD', 1, false], ['M', 1, false]];
    let month: number | null = null;
    let monthAt = -1;
    let era: [string, number, boolean] | null = null;
    let eraWord = false;
    const nums: [number, number][] = [];
    const lowered = rest.toLowerCase();
    for (const [i, list] of names.entries()) {
      for (const n of list) {
        const at = lowered.indexOf(n.toLowerCase());
        if (at >= 0 && (month === null || n.length > 3)) {
          month = i + 1;
          monthAt = at;
        }
      }
    }
    for (const e of eras) if (new RegExp(`(^|\\s)${e[0]}(\\s|$)`, 'i').test(rest)) era = e;
    const tokens = rest.split(/[\s,/]+/).filter(Boolean);
    let pos = 0;
    for (const w of tokens) {
      const at = lowered.indexOf(w.toLowerCase(), pos);
      pos = at + w.length;
      if (/^-?\d+$/.test(w)) nums.push([at, Number(w)]);
      else if (/^era$/i.test(w)) eraWord = true;
      else if (month !== null && names[month - 1].some((n) => n.toLowerCase().includes(w.toLowerCase().replace(/\.$/, '')))) continue;
      else if (era && era[0].toLowerCase() === w.toLowerCase()) continue;
      else if (!lenient) throw new TimelineError(`unrecognised word: ${w}`);
    }
    const toYear = (y: number) => (era ? (era[2] ? era[1] - y + 1 : era[1] + y - 1) : this.custom ? ((e) => (e ? e.start_year + y - 1 : y))([...this.custom.eras].reverse().find((e) => !e.negative)) : y);
    const dayOf = (y: number, m: number, d: number) => {
      const year = toYear(y);
      if (this.custom) {
        const lens = this.lengths(year);
        if (m < 1 || m > lens.length || d < 1 || d > lens[m - 1]) throw new TimelineError('that day is not in the calendar');
        return this.yearStartCustom(year) + lens.slice(0, m - 1).reduce((s, x) => s + x, 0) + d - 1;
      }
      if (m < 1 || m > 12 || d < 1 || d > daysInMonth(year, m)) throw new TimelineError('that day is not in the calendar');
      return fixedFromGregorian(year, m, d);
    };
    if (month === null && nums.length === 1) {
      if (minute !== null) throw new TimelineError('a time needs a full date');
      return finish(dayOf(nums[0][1], 1, 1), eraWord ? 'era' : 'year');
    }
    if (month !== null && nums.length === 1) return finish(dayOf(nums[0][1], month, 1), 'month');
    if (month !== null && nums.length === 2) {
      const [[ai, a], [, b]] = nums;
      const [d, y] = ai < monthAt || b > 31 ? [a, b] : [b, a];
      return finish(dayOf(y, month, d), 'day');
    }
    throw new TimelineError('could not read that date');
  }
}

export function calendarOf(config: CalendarConfig | null, lang: string): MockCalendar {
  return new MockCalendar(config ?? { system: 'gregorian', anchor: null, custom: null }, lang === 'id' ? 'id' : 'en');
}

function gregorianPeriodEnd(at: StoryInstant): number {
  const [y, m] = gregorianFromFixed(at.day);
  if (at.precision === 'era' || at.precision === 'year') return fixedFromGregorian(y + 1, 1, 1) - 1;
  if (at.precision === 'month') return m === 12 ? fixedFromGregorian(y + 1, 1, 1) - 1 : fixedFromGregorian(y, m + 1, 1) - 1;
  return at.day;
}

function periodEnd(cal: MockCalendar, at: StoryInstant): number {
  if (cal.config.system === 'relative') return gregorianPeriodEnd(at);
  const nextYear = () => cal.yearStart(cal.fields(at.day).year + 1);
  let next: number;
  if (at.precision === 'era' || at.precision === 'year') next = nextYear();
  else if (at.precision === 'month') next = cal.monthMarks(at.day).map((m) => m.day).find((d) => d > at.day) ?? nextYear();
  else return at.day;
  return next - 1 >= at.day ? next - 1 : gregorianPeriodEnd(at);
}

const order = (a: StoryInstant) => a.day * 10_000 + (a.minute ?? 0);
const text = (v: JsonValue | undefined): string | null => (typeof v === 'string' ? v.trim() || null : typeof v === 'number' ? String(v) : null);
const list = (v: JsonValue | undefined): string[] => (Array.isArray(v) ? v.map((x) => text(x)).filter((x): x is string => !!x) : text(v) ? [text(v)!] : []);
const uniq = (xs: string[]) => [...new Set(xs.map((x) => x.trim()).filter(Boolean))];

export function legacyInstant(sort: string | null, date: string | null): StoryInstant | null {
  if (sort) {
    const exact = parseSortKey(sort);
    if (exact) return exact;
    const head = /^[\d\-T:]+/.exec(sort)?.[0].replace(/[-T:]+$/, '');
    const h = head ? parseCanonical(head) : null;
    if (h) return h;
  }
  if (!date) return null;
  const exact = parseCanonical(date);
  if (exact) return exact;
  try {
    return calendarOf(null, 'en').parse(date, true);
  } catch {
    return null;
  }
}

export function buildSnapshot(state: MockTimelineState, lang: string, scenes: SceneInput[], entries: CodexEntry[]): TimelineSnapshot {
  const warnings: string[] = [];
  let cal: MockCalendar;
  try {
    cal = calendarOf(state.calendar, lang);
  } catch (e) {
    warnings.push(`kalem.yaml: \`calendar\` is not usable (${(e as Error).message}); Gregorian is shown`);
    cal = calendarOf(null, lang);
  }
  const sec = state.secondary ? calendarOf(state.secondary, lang) : null;
  const read = (t: string | null) => {
    if (!t) return null;
    try {
      return cal.parse(t, true);
    } catch {
      return null;
    }
  };
  const characters = entries.filter((e) => e.kind === 'character');
  const byName = new Map<string, string>();
  for (const e of characters) {
    byName.set(e.title.trim().toLowerCase(), byName.get(e.title.trim().toLowerCase()) ?? e.id);
    for (const a of e.aliases) if (!a.disabled) byName.set(a.text.trim().toLowerCase(), byName.get(a.text.trim().toLowerCase()) ?? e.id);
  }
  const names = new Map(characters.map((e) => [e.id, e.title]));
  const castOf = (raw: string[]): TimelineCast[] => {
    const seen = new Set<string>();
    return uniq(raw)
      .map(resolve)
      .filter((c) => {
        const key = c.entry ?? c.name.toLowerCase();
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      });
  };
  const resolve = (raw: string): TimelineCast => {
    const entry = names.has(raw.trim()) ? raw.trim() : (byName.get(raw.trim().toLowerCase()) ?? null);
    return { entry, name: entry ? names.get(entry)! : raw.trim(), age: null, issue: null };
  };
  const make = (id: string, source: TimelineItem['source'], title: string, start: StoryInstant, end: StoryInstant | null): TimelineItem => ({
    id,
    source,
    title,
    when: canonical(start),
    when_end: end ? canonical(end) : null,
    start,
    end,
    parts: cal.parts(start.day),
    end_parts: end ? cal.parts(end.day) : null,
    display: cal.format(start),
    display_short: cal.formatShort(start),
    display_long: cal.formatLong(start),
    display_end: end ? cal.format(end) : null,
    year_label: cal.yearLabel(start.day),
    secondary: sec ? sec.format(start) : null,
    secondary_end: sec && end ? sec.format(end) : null,
    derived: false,
    plotlines: [],
    pov: null,
    cast: [],
    location: null,
    notes: null,
    status: null,
    label: null,
    entry: null,
    codex_field: null,
    is_memory: false,
    manuscript: null,
  });
  const items: TimelineItem[] = [];
  const unscheduled: UnscheduledScene[] = [];
  const counts = { scenes: 0, events: 0, codex: 0, unscheduled: 0 };
  const chapters = new Map<string, number>();
  const inChapter = new Map<string, number>();
  scenes.forEach((s, i) => {
    if (!chapters.has(s.parent)) chapters.set(s.parent, chapters.size + 1);
    inChapter.set(s.parent, (inChapter.get(s.parent) ?? 0) + 1);
    const place = { order: i + 1, chapter: chapters.get(s.parent)!, scene: inChapter.get(s.parent)! };
    const whenText = text(s.meta.when);
    const start = whenText ? read(whenText) : legacyInstant(text(s.meta.story_sort), text(s.meta.story_date));
    const plotlines = list(s.meta.plotlines);
    const pov = text(s.meta.pov);
    if (!start) {
      counts.unscheduled++;
      unscheduled.push({ id: s.id, title: s.title, status: s.status, plotlines, pov, synopsis: s.synopsis, manuscript: place });
      return;
    }
    const endRaw = read(text(s.meta.when_end));
    const end = endRaw && order(endRaw) >= order(start) ? endRaw : null;
    counts.scenes++;
    const item = make(s.id, 'scene', s.title, start, end);
    item.derived = !whenText;
    item.plotlines = plotlines;
    item.cast = castOf([...(pov ? [pov] : []), ...list(s.meta.participants)]);
    item.pov = pov;
    item.location = text(s.meta.location);
    item.notes = s.synopsis;
    item.status = s.status;
    item.label = s.label;
    item.is_memory = s.meta.is_memory === true;
    item.manuscript = place;
    items.push(item);
  });
  for (const ev of state.events) {
    const start = read(ev.when);
    if (!start) {
      warnings.push(`timeline.yaml: \`${ev.title}\` has no readable date`);
      continue;
    }
    start.circa = start.circa || !!ev.circa;
    const endRaw = read(ev.when_end ?? null);
    const end = endRaw && order(endRaw) >= order(start) ? endRaw : null;
    counts.events++;
    const item = make(ev.id, 'event', ev.title, start, end);
    item.plotlines = uniq(ev.plotlines ?? []);
    item.cast = castOf(ev.participants ?? []);
    item.location = ev.location ?? null;
    item.notes = ev.notes ?? null;
    item.is_memory = !!ev.is_memory;
    items.push(item);
  }
  const lives: Lifespan[] = [];
  for (const e of entries) {
    const born = read(text(e.meta.born));
    const died = read(text(e.meta.died));
    const date = read(text(e.meta.date));
    const dateEndRaw = read(text(e.meta.date_end));
    const dateEnd = date && dateEndRaw && order(dateEndRaw) >= order(date) ? dateEndRaw : null;
    if (e.kind === 'character' && (born || died)) {
      lives.push({
        entry: e.id,
        name: e.title,
        tint: e.tint,
        born,
        died,
        born_when: born ? canonical(born) : null,
        died_when: died ? canonical(died) : null,
        born_display: born ? cal.format(born) : null,
        died_display: died ? cal.format(died) : null,
        born_year: born ? cal.yearLabel(born.day) : null,
        died_year: died ? cal.yearLabel(died.day) : null,
      });
    }
    for (const [field, at, end] of [['born', born, null], ['died', died, null], ['date', date, dateEnd]] as const) {
      if (!at) continue;
      counts.codex++;
      const item = make(`${e.id}:${field}`, 'codex', e.title, at, end);
      item.entry = e.id;
      item.codex_field = field;
      item.label = e.kind === 'custom' ? (e.custom_kind ?? 'custom') : e.kind;
      items.push(item);
    }
  }
  const lifeOf = new Map(lives.map((l) => [l.entry, l]));
  const issues: ContinuityIssue[] = [];
  for (const item of items) {
    if (item.source === 'codex') continue;
    for (const c of item.cast) {
      const l = c.entry ? lifeOf.get(c.entry) : undefined;
      if (!l) continue;
      const first = item.start.day;
      const last = periodEnd(cal, item.end ?? item.start);
      const age = l.born ? cal.age(l.born.day, first) : null;
      c.age = age !== null && age >= 0 ? age : null;
      if (item.is_memory || item.start.circa) continue;
      let issue: [ContinuityKind, number] | null = null;
      if (l.died && !l.died.circa && first > periodEnd(cal, l.died)) issue = ['after_death', first - periodEnd(cal, l.died)];
      else if (l.born && !l.born.circa && last < l.born.day) {
        issue = ['before_birth', l.born.day - last];
        c.age = null;
      }
      if (issue) {
        c.issue = issue[0];
        issues.push({ item: item.id, entry: l.entry, name: l.name, kind: issue[0], days: issue[1] });
      }
    }
  }
  items.sort((a, b) => order(a.start) - order(b.start) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  let lo = Infinity;
  let hi = -Infinity;
  for (const i of items) {
    lo = Math.min(lo, i.start.day);
    hi = Math.max(hi, i.end?.day ?? i.start.day);
  }
  for (const l of lives) for (const d of [l.born, l.died]) if (d) ((lo = Math.min(lo, d.day)), (hi = Math.max(hi, d.day)));
  const years = lo <= hi ? cal.yearMarks(lo, hi, 80) : [];
  const secondYears = sec && lo <= hi ? sec.yearMarks(lo, hi, 80) : [];
  const monthYears = new Set<number>();
  for (const i of items) if (rank(i.start.precision) >= rank('month') && monthYears.size < 40) monthYears.add(cal.yearStart(cal.fields(i.start.day).year));
  const months = [...monthYears].sort((a, b) => a - b).flatMap((d) => cal.monthMarks(d));
  return {
    calendar: state.calendar ?? { system: 'gregorian', anchor: null, custom: null },
    secondary: state.secondary,
    hours_per_day: cal.hoursPerDay,
    avg_year_days: cal.avgYearDays,
    items,
    unscheduled,
    lives,
    issues,
    counts,
    years,
    second_years: secondYears,
    months,
    month_names: cal.monthLabels(),
    era_names: cal.eraLabels(),
    warnings,
  };
}

export function parseWhen(state: MockTimelineState, lang: string, input: string): ParsedWhen {
  const cal = calendarOf(state.calendar, lang);
  const sec = state.secondary ? calendarOf(state.secondary, lang) : null;
  const start = cal.parse(input);
  return { when: canonical(start), start, display: cal.format(start), display_long: cal.formatLong(start), secondary: sec ? sec.format(start) : null, sort_key: sortKey(start) };
}

export function composeWhen(state: MockTimelineState, lang: string, input: DateInput): ParsedWhen {
  const cal = calendarOf(state.calendar, lang);
  const sec = state.secondary ? calendarOf(state.secondary, lang) : null;
  const start = cal.compose(input);
  return { when: canonical(start), start, display: cal.format(start), display_long: cal.formatLong(start), secondary: sec ? sec.format(start) : null, sort_key: sortKey(start) };
}

export function storedEvent(state: MockTimelineState, lang: string, ev: TimelineEvent, id: string): StoredEvent {
  const title = ev.title.trim();
  if (!title) throw new TimelineError('an event needs a title');
  const cal = calendarOf(state.calendar, lang);
  const start = cal.parse(ev.when);
  const circa = ev.circa || start.circa;
  let whenEnd: string | undefined;
  if (ev.when_end?.trim()) {
    const end = cal.parse(ev.when_end);
    if (order(end) < order(start)) throw new TimelineError('the end comes before the start');
    whenEnd = canonical({ ...end, circa: false });
  }
  const out: StoredEvent = { id, title, when: canonical({ ...start, circa: false }) };
  if (whenEnd) out.when_end = whenEnd;
  if (circa) out.circa = true;
  const plotlines = uniq(ev.plotlines);
  if (plotlines.length) out.plotlines = plotlines;
  const participants = uniq(ev.participants);
  if (participants.length) out.participants = participants;
  if (ev.location?.trim()) out.location = ev.location.trim();
  if (ev.notes?.trim()) out.notes = ev.notes.trim();
  if (ev.is_memory) out.is_memory = true;
  return out;
}

export function patchedEvent(state: MockTimelineState, lang: string, old: StoredEvent, patch: TimelineEventPatch): StoredEvent {
  const cal = calendarOf(state.calendar, lang);
  const next: StoredEvent = { ...old };
  const set = <K extends keyof StoredEvent>(key: K, value: StoredEvent[K] | null | undefined) => {
    if (value === null || value === undefined || value === false || (Array.isArray(value) && !value.length) || value === '') delete next[key];
    else next[key] = value;
  };
  if (patch.title !== undefined) {
    const title = patch.title.trim();
    if (!title) throw new TimelineError('an event needs a title');
    next.title = title;
  }
  let textCirca = false;
  if (patch.when !== undefined) {
    const start = cal.parse(patch.when);
    textCirca = start.circa;
    next.when = canonical({ ...start, circa: false });
  }
  const circa = (patch.circa ?? !!old.circa) || textCirca;
  set('circa', circa);
  if (patch.when_end !== undefined) set('when_end', patch.when_end?.trim() ? canonical({ ...cal.parse(patch.when_end), circa: false }) : null);
  if (patch.when !== undefined || patch.when_end !== undefined) {
    const read = (t: string | undefined) => {
      if (!t) return null;
      try {
        return cal.parse(t, true);
      } catch {
        return null;
      }
    };
    const a = read(next.when);
    const b = read(next.when_end);
    if (a && b && order(b) < order(a)) throw new TimelineError('the end comes before the start');
  }
  if (patch.plotlines) set('plotlines', uniq(patch.plotlines));
  if (patch.participants) set('participants', uniq(patch.participants));
  if (patch.location !== undefined) set('location', patch.location?.trim() || null);
  if (patch.notes !== undefined) set('notes', patch.notes?.trim() || null);
  if (patch.is_memory !== undefined) set('is_memory', patch.is_memory);
  return next;
}
