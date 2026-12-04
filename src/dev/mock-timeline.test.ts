import { describe, expect, it } from 'vitest';

import { canonicalAt, canonicalOf, reason } from '../lib/timeline/text';
import { placeTip } from '../lib/timeline/tip';
import { calendarOf, canonical, composeWhen, fixedFromGregorian, gregorianFromFixed, legacyInstant, parseCanonical, parseSortKey, parseWhen, patchedEvent, presets, shiftEnd, sortKey, type MockTimelineState } from './mock-timeline';

const state = (over: Partial<MockTimelineState> = {}): MockTimelineState => ({ calendar: null, secondary: null, events: [], ...over });

describe('the mock calendar matches the Rust canonical form', () => {
  it('Rata Die round-trips the Gregorian calendar, including year 0 and before', () => {
    expect(fixedFromGregorian(1, 1, 1)).toBe(1);
    for (const [y, m, d] of [
      [1989, 8, 14],
      [2000, 2, 29],
      [1, 1, 1],
      [0, 12, 31],
      [-449, 3, 15],
    ] as const) {
      expect(gregorianFromFixed(fixedFromGregorian(y, m, d))).toEqual([y, m, d]);
    }
  });

  it('canonical text round-trips with circa and precision', () => {
    for (const text of ['1989-08-14T21:00', '1989-08-14', '1989-08', '1989', '~1920', '-0450-03-15']) {
      const at = parseCanonical(text)!;
      expect(at, text).not.toBeNull();
      expect(canonical(at)).toBe(text);
    }
  });

  it('coarse dates keep their exact day with a /year, /month, or /era tail', () => {
    for (const text of ['0001-12-27/year', '~0001-12-27/year', '0001-12-27/month', '0001-12-27/era', '~0001-12-27/era', '1989-08-14/month']) {
      const at = parseCanonical(text)!;
      expect(at, text).not.toBeNull();
      expect(canonical(at)).toBe(text);
      expect(canonicalOf(at.day, at.minute, at.precision, at.circa)).toBe(text);
    }
    expect(parseCanonical('0001-12-27/year')!.precision).toBe('year');
    for (const bad of ['0001-12/year', '0001/year', '0001-12-27T10/year', 'era:0001-12-27/year', '0001-12-27/week']) expect(parseCanonical(bad), bad).toBeNull();
    const twelve = { system: 'custom' as const, anchor: null, custom: presets().find((p) => p.name === '12 × 30 days')! };
    const st = state({ calendar: twelve });
    for (const [year, month] of [
      [2, null],
      [2, 3],
      [7, 12],
    ] as const) {
      const made = composeWhen(st, 'en', { era: null, year, month, day: null, minute: null, circa: false });
      const back = parseWhen(st, 'en', made.when);
      expect(back.start.day, made.when).toBe(made.start.day);
      expect(calendarOf(twelve, 'en').parts(back.start.day)!.year).toBe(year);
    }
    expect(composeWhen(st, 'en', { era: null, year: 2, month: null, day: null, minute: null, circa: false }).when).toBe('0001-12-27/year');
    for (let day = -800; day < 800; day += 37) {
      for (const precision of ['era', 'year', 'month', 'day', 'hour', 'minute'] as const) {
        const minute = precision === 'hour' || precision === 'minute' ? 21 * 60 : null;
        expect(canonicalOf(day, minute, precision, false)).toBe(canonical({ day, minute, precision, circa: false }));
      }
    }
  });

  it('sort keys collate in story order across the year 1 boundary', () => {
    const keys = ['-0450-03-15', '0000-06-01', '0001-01-01', '1989-08-14T06:00', '1989-08-14T21:00'].map((t) => sortKey(parseCanonical(t)!));
    expect([...keys].sort()).toEqual(keys);
  });

  it('reads the legacy story_sort and story_date leniently', () => {
    expect(legacyInstant('1989-08-14', null)?.day).toBe(fixedFromGregorian(1989, 8, 14));
    expect(legacyInstant(null, '14 August 1989')?.day).toBe(fixedFromGregorian(1989, 8, 14));
    expect(legacyInstant(null, null)).toBeNull();
  });
});

describe('parseWhen', () => {
  it('reads natural dates, circa, and times', () => {
    expect(parseWhen(state(), 'en', '14 Aug 1989 21:00').when).toBe('1989-08-14T21:00');
    expect(parseWhen(state(), 'en', '~1920').when).toBe('~1920');
    expect(parseWhen(state(), 'id', '14 Agustus 1989').display).toBe('14 Agu 1989');
  });

  it('refuses a time past the end of the day', () => {
    expect(() => parseWhen(state(), 'en', '14 Aug 1989 25:00')).toThrow();
  });
});

describe('event patches', () => {
  it('a title patch keeps notes, and a start past the end is refused', () => {
    const old = { id: 'e1', title: 'Storm', when: '1985-08-01', when_end: '1985-08-03', notes: 'From the tablet', mood: 'grim' };
    const next = patchedEvent(state(), 'en', old, { title: 'Great storm' });
    expect(next).toEqual({ ...old, title: 'Great storm' });
    expect(() => patchedEvent(state(), 'en', old, { when: '1985-08-09' })).toThrow('the end comes before the start');
    expect(patchedEvent(state(), 'en', old, { when: '1985-08-09', when_end: '1985-08-11' })).toMatchObject({ when: '1985-08-09', when_end: '1985-08-11', notes: 'From the tablet' });
  });
});

describe('custom calendars', () => {
  it('the Aster preset has its leap day every fourth year and its eras', () => {
    const aster = presets().find((p) => p.name === 'Reckoning of Aster')!;
    const cal = calendarOf({ system: 'custom', anchor: null, custom: aster }, 'en');
    const len = (y: number) => cal.yearStart(y + 1) - cal.yearStart(y);
    const base = aster.months.reduce((s, m) => s + m.days, 0);
    expect([1, 2, 3, 4].map(len)).toEqual([base, base, base, base + 1]);
    expect(cal.format({ day: cal.yearStart(1), minute: null, precision: 'year', circa: false })).toContain('AR');
  });

  it('a nameless month is refused with the Rust message', () => {
    expect(() => calendarOf({ system: 'custom', anchor: null, custom: { ...presets()[0], months: [{ name: ' ', days: 30 }] } }, 'en')).toThrow('a month needs a name');
  });
});

describe('timeline text helpers', () => {
  it('canonicalAt snaps a dragged minute to the quarter hour and keeps precision', () => {
    const day = fixedFromGregorian(1989, 8, 14);
    expect(canonicalAt(day * 1440 + 21 * 60 + 7, 24, 'minute')).toBe('1989-08-14T21:00');
    expect(canonicalAt(day * 1440 + 23 * 60 + 59, 24, 'hour')).toBe('1989-08-14T23:45');
    expect(canonicalAt(day * 1440, 24, 'day')).toBe('1989-08-14');
    expect(canonicalAt(day * 1440, 24, 'month')).toBe('1989-08-14/month');
    expect(canonicalAt(fixedFromGregorian(1989, 8, 1) * 1440, 24, 'month')).toBe('1989-08');
  });

  it('reason drops the command and module prefixes', () => {
    expect(reason(new Error('timeline_parse: date: that time is past the end of the day'))).toBe('that time is past the end of the day');
    expect(reason('plain')).toBe('plain');
  });

  it('placeTip stays inside the viewport and flips below near the top', () => {
    const rect = { left: 2, top: 4, right: 22, bottom: 24, width: 20, height: 20, x: 2, y: 4 } as DOMRect;
    const at = placeTip(rect, 200, 30, 400, 300);
    expect(at.left).toBeGreaterThanOrEqual(8);
    expect(at.top).toBeGreaterThan(rect.bottom);
    const right = placeTip({ ...rect, left: 390, right: 400 } as DOMRect, 200, 30, 400, 300);
    expect(right.left + 200).toBeLessThanOrEqual(392);
  });
});

describe('sort keys decode back to their dates', () => {
  it('CE and BCE keys, with and without a time, round-trip through parseSortKey', () => {
    for (const text of ['1989-08-14', '1989-08-14T09:30', '-0044-03-15', '-0044-03-15T09:30']) {
      const at = parseCanonical(text)!;
      const back = parseSortKey(sortKey(at))!;
      expect(back.day, text).toBe(at.day);
      expect(back.minute ?? null, text).toBe(at.minute ?? null);
    }
    expect(sortKey(parseCanonical('-0044-03-15')!)).toMatch(/^0000\./);
    expect(parseSortKey('0000.x')).toBeNull();
    expect(legacyInstant(sortKey(parseCanonical('-0044-03-15')!), null)?.day).toBe(parseCanonical('-0044-03-15')!.day);
  });

  it('a timed end moves by the whole-minute shift of its start, promoting hours to minutes', () => {
    const was = parseCanonical('1989-08-14T10:00')!;
    const at = parseCanonical('1989-08-14T12:15')!;
    expect(canonical(shiftEnd(parseCanonical('1989-08-14T11:00')!, was, at, 24))).toBe('1989-08-14T13:15');
    expect(canonical(shiftEnd(parseCanonical('1989-08-14T11')!, was, at, 24))).toBe('1989-08-14T13:15');
  });
});
