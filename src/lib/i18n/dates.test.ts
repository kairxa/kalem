import { afterEach, describe, expect, it } from 'vitest';
import { setLocale } from '.';
import { LOCALE_CODES } from './locales';
import { formatDate, formatIsoDate, formatSortKey, isoOf, longDate, monthGrid, monthTitle, parseUserDate, shiftDay, shiftMonth, weekdayNames } from './dates';

afterEach(() => setLocale('en'));

describe('alpha.2 (U7): formatSortKey', () => {
  it('a story-order key reads as a day, with its hour when it has one; anything else is left as written', () => {
    expect(formatSortKey('1989-08-14')).toBe('14 Aug 1989');
    expect(formatSortKey('1989-08-14T18')).toBe('14 Aug 1989, 18:00');
    expect(formatSortKey(' 1989-08-14T06:05 ')).toBe('14 Aug 1989, 06:05');
    for (const k of ['1989-08-14T24', '1989-08-14T18:60', '1989-02-30T10', 'Book 1, ch. 3', '1989-08-14 dusk', '']) expect(formatSortKey(k)).toBeNull();
    expect(formatSortKey('1989-03-26T02:30')).toBe('26 Mar 1989, 02:30');
    expect(formatSortKey('2023-03-26T02')).toBe('26 Mar 2023, 02:00');
    setLocale('id');
    expect(formatSortKey('1989-08-14T18')).toBe('14 Agu 1989, 18.00');
  });
});

describe('formatIsoDate', () => {
  it('formats in the UI language, day first, never the OS locale', () => {
    setLocale('en');
    expect(formatIsoDate('2026-10-20')).toBe('20 Oct 2026');
    expect(formatIsoDate('1989-08-14')).toBe('14 Aug 1989');
    setLocale('id');
    expect(formatIsoDate('2026-10-20')).toBe('20 Okt 2026');
    expect(formatIsoDate('1989-08-14')).toBe('14 Agu 1989');
    expect(formatIsoDate('2026-05-01')).toBe('1 Mei 2026');
  });

  it('gives null for anything that is not a real YYYY-MM-DD', () => {
    for (const s of ['', '2026-02-30', '2026-13-01', '20/10/2026', '2026-1-5', 'dusk']) expect(formatIsoDate(s)).toBeNull();
  });

  it('writes a year before 1000 with four digits', () => {
    expect(formatIsoDate('0079-08-24')).toBe('24 Aug 0079');
    expect(formatIsoDate('0850-03-01')).toBe('1 Mar 0850');
    setLocale('id');
    expect(formatIsoDate('0850-08-17')).toBe('17 Agu 0850');
  });

  it('reads back what it writes, years 0001–9999, both languages', () => {
    for (const locale of LOCALE_CODES) {
      setLocale(locale);
      for (const iso of ['0001-01-01', '0009-09-09', '0079-08-24', '0099-12-31', '0100-02-28', '0850-03-01', '0999-09-30', '1000-01-01', '2026-10-20', '9999-12-31']) {
        expect(parseUserDate(formatIsoDate(iso)!), `${locale} ${iso}`).toBe(iso);
      }
      for (let m = 1; m <= 12; m++) {
        const iso = isoOf(850, m, 17)!;
        expect(parseUserDate(formatIsoDate(iso)!), `${locale} ${iso}`).toBe(iso);
      }
    }
  });

  it('formats a Date and a long accessible name', () => {
    expect(formatDate(new Date(2026, 9, 22, 21, 14))).toBe('22 Oct 2026');
    expect(longDate('2026-10-20')).toMatch(/^Tuesday,? 20 October 2026$/);
    setLocale('id');
    expect(longDate('2026-10-20')).toMatch(/^Selasa,? 20 Oktober 2026$/);
  });
});

describe('parseUserDate', () => {
  const ok: [string, string][] = [
    ['2026-10-20', '2026-10-20'],
    ['2026-1-5', '2026-01-05'],
    ['20/10/2026', '2026-10-20'],
    ['20-10-2026', '2026-10-20'],
    ['20.10.2026', '2026-10-20'],
    ['5/1/2026', '2026-01-05'],
    ['05/01/2026', '2026-01-05'],
    ['1.2.2026', '2026-02-01'],
    ['  20/10/2026  ', '2026-10-20'],
    ['29/02/2024', '2024-02-29'],
    ['20 Oct 2026', '2026-10-20'],
    ['20 oct 2026', '2026-10-20'],
    ['20 OCT 2026', '2026-10-20'],
    ['20 Oct. 2026', '2026-10-20'],
    ['20 Oct, 2026', '2026-10-20'],
    ['20 October 2026', '2026-10-20'],
    ['20 Okt 2026', '2026-10-20'],
    ['20 Oktober 2026', '2026-10-20'],
    ['1 Mei 2026', '2026-05-01'],
    ['1 May 2026', '2026-05-01'],
    ['17 Agu 1945', '1945-08-17'],
    ['17 Agustus 1945', '1945-08-17'],
    ['17 Aug 1945', '1945-08-17'],
    ['25 Des 2026', '2026-12-25'],
    ['25 December 2026', '2026-12-25'],
    ['3 Sept 2026', '2026-09-03'],
    ['9 maret 2026', '2026-03-09'],
    ['9  Mar   2026', '2026-03-09'],
  ];
  it.each(ok)('reads %j as %s', (text, iso) => {
    expect(parseUserDate(text)).toBe(iso);
  });

  it('reads the same in either UI language', () => {
    setLocale('id');
    expect(parseUserDate('20 Oct 2026')).toBe('2026-10-20');
    expect(parseUserDate('20/10/2026')).toBe('2026-10-20');
  });

  const refused = [
    '',
    'tomorrow',
    '31/02/2026',
    '10/20/2026',
    '29/02/2026',
    '2026-02-30',
    '2026-13-01',
    '0/10/2026',
    '20/10/26',
    '20/10-2026',
    'Oct 20 2026',
    '20 Foo 2026',
    '32 Oct 2026',
    '20 Oct',
    '2026/10/20',
  ];
  it.each(refused)('refuses %j', (text) => {
    expect(parseUserDate(text)).toBeNull();
  });
});

describe('calendar helpers', () => {
  it('validates days without rolling over', () => {
    expect(isoOf(2026, 2, 29)).toBeNull();
    expect(isoOf(2024, 2, 29)).toBe('2024-02-29');
    expect(isoOf(2026, 4, 31)).toBeNull();
  });

  it('lays a month out in whole weeks, Monday first in English and Sunday first in Indonesian', () => {
    const en = monthGrid(2026, 10);
    expect(en[0][0]).toBe('2026-09-28');
    expect(en[0][3]).toBe('2026-10-01');
    expect(en.at(-1)!.at(-1)).toBe('2026-11-01');
    expect(en.every((w) => w.length === 7)).toBe(true);
    expect(weekdayNames()[0]).toEqual(['Mon', 'Monday']);
    expect(monthTitle(2026, 10)).toBe('October 2026');
    setLocale('id');
    const id = monthGrid(2026, 10);
    expect(id[0][0]).toBe('2026-09-27');
    expect(weekdayNames()[0][1]).toBe('Minggu');
    expect(monthTitle(2026, 10)).toBe('Oktober 2026');
  });

  it('moves by day and by month, clamping to the month end', () => {
    expect(shiftDay('2026-10-31', 1)).toBe('2026-11-01');
    expect(shiftDay('2026-01-01', -1)).toBe('2025-12-31');
    expect(shiftMonth('2026-01-31', 1)).toBe('2026-02-28');
    expect(shiftMonth('2024-03-31', -1)).toBe('2024-02-29');
    expect(shiftMonth('2026-01-15', -1)).toBe('2025-12-15');
    expect(shiftMonth('2026-12-15', 1)).toBe('2027-01-15');
  });
});
