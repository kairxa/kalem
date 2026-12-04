import { afterEach, describe, expect, it } from 'vitest';
import { setLocale } from '../i18n';
import { displayValue, fieldKey, fieldName, inputText, isIsoDate, listValue, oneLine, parseInput, parseNumber, sameValue, uniqueList } from './fields';

afterEach(() => setLocale('en'));

describe('fieldName', () => {
  it('uses the kalem.yaml name, the reserved translation, else the key', () => {
    expect(fieldName({ key: 'location', name: 'Place' })).toBe('Place');
    expect(fieldName({ key: 'pov', name: null })).toBe('POV');
    expect(fieldName({ key: 'mood', name: null })).toBe('mood');
    setLocale('id');
    expect(fieldName({ key: 'location', name: null })).toBe('Tempat');
  });
});

describe('values', () => {
  it('shows lists joined and scalars as written', () => {
    expect(displayValue(['main', 'kai'])).toBe('main, kai');
    expect(displayValue(3)).toBe('3');
    expect(displayValue(null)).toBe('');
    expect(displayValue(undefined)).toBe('');
    expect(listValue('main')).toEqual(['main']);
    expect(listValue(null)).toEqual([]);
    expect(inputText('plotlines', ['a', 'b'])).toBe('a, b');
  });

  it('parses numbers strictly', () => {
    expect(parseNumber('1840')).toBe(1840);
    expect(parseNumber(' -2,5 ')).toBe(-2.5);
    expect(parseNumber('1.5')).toBe(1.5);
    expect(parseNumber('12a')).toBeNull();
    for (const s of ['12,000', '1,500', '1.840', '-1.000', '1,234.5', '12,000,000']) expect(parseNumber(s), s).toBeNull();
    expect(parseNumber('0.125')).toBe(0.125);
    expect(parseNumber('1234,5')).toBe(1234.5);
    expect(parseNumber('12,5')).toBe(12.5);
    expect(parseInput('number', '12,000')).toEqual({ ok: false });
    expect(parseNumber('')).toBeNull();
    expect(parseInput('number', 'x')).toEqual({ ok: false });
    expect(parseInput('number', '')).toEqual({ ok: true, value: null });
    expect(parseInput('number', '7')).toEqual({ ok: true, value: 7 });
  });

  it('accepts only real dates, stored as YYYY-MM-DD', () => {
    expect(isIsoDate('1989-08-14')).toBe(true);
    expect(isIsoDate('1989-02-30')).toBe(false);
    expect(isIsoDate('14 Aug 1989')).toBe(false);
    expect(parseInput('date', '1989-08-14')).toEqual({ ok: true, value: '1989-08-14' });
    expect(parseInput('date', 'tomorrow')).toEqual({ ok: false });
    expect(parseInput('date', '14/8/1989')).toEqual({ ok: true, value: '1989-08-14' });
    expect(parseInput('date', '14 Agu 1989')).toEqual({ ok: true, value: '1989-08-14' });
    expect(parseInput('date', '8/14/1989')).toEqual({ ok: false });
  });

  it('trims text, clears on empty, and splits plotlines', () => {
    expect(parseInput('text', '  Shiomi  ')).toEqual({ ok: true, value: 'Shiomi' });
    expect(parseInput('codex-ref', ' ')).toEqual({ ok: true, value: null });
    expect(parseInput('plotlines', 'main, kai, Main')).toEqual({ ok: true, value: ['main', 'kai'] });
    expect(parseInput('plotlines', ' , ')).toEqual({ ok: true, value: null });
  });

  it('dedupes lists case-insensitively and compares deeply', () => {
    expect(uniqueList([' night', 'Night', '', 'rain '])).toEqual(['night', 'rain']);
    expect(sameValue(['a'], ['a'])).toBe(true);
    expect(sameValue('', null)).toBe(true);
    expect(sameValue(1, '1')).toBe(false);
  });
});

describe('fieldKey', () => {
  it('slugs names and keeps keys unique', () => {
    expect(fieldKey('Suasana Hati', [])).toBe('suasana_hati');
    expect(fieldKey('Café — mood!', [])).toBe('cafe_mood');
    expect(fieldKey('1st draft', [])).toBe('f_1st_draft');
    expect(fieldKey('POV', ['pov'])).toBe('pov_2');
    expect(fieldKey('POV', ['pov', 'pov_2'])).toBe('pov_3');
    expect(fieldKey('漢字', [])).toBe('field');
    expect(fieldKey('x'.repeat(40), [])).toHaveLength(32);
  });
});

describe('oneLine', () => {
  it('a synopsis is one paragraph: line breaks become single spaces', () => {
    expect(oneLine('Kai leaves.\nNext morning  he returns.\r\n')).toBe('Kai leaves. Next morning he returns.');
    expect(oneLine(null)).toBe('');
    expect(inputText('text', 'a.\nb')).toBe('a. b');
  });
});
