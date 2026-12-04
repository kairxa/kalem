import { describe, expect, it } from 'vitest';
import type { PlotlineDef } from '../ipc';
import { DYES, dyeAt, dyeMap, isDye, roman, setColor } from './dyes';
import { NO_PLOTLINE } from './grid';

const PL = (...items: [string, string?][]): PlotlineDef[] => items.map(([id, color]) => (color ? { id, name: id, color } : { id, name: id }));

describe('plotline dyes', () => {
  it('the seven dyes match the Rust ink list, with no akari or shu', () => {
    expect(DYES).toEqual(['ai', 'fuji', 'koke', 'kaki', 'kuchiba', 'seiji', 'nezumi']);
    expect(isDye('akari')).toBe(false);
    expect(isDye('shu')).toBe(false);
    expect(isDye(null)).toBe(false);
    expect(isDye('seiji')).toBe(true);
  });

  it('a plotline without its own dye takes the next one in rotation by index', () => {
    const list = PL(...Array.from({ length: 9 }, (_, i): [string] => [`p${i}`]));
    expect(list.map((_, i) => dyeAt(list, i))).toEqual([...DYES, 'ai', 'fuji']);
  });

  it('an own dye wins; an unknown one falls back to the rotation', () => {
    const list = PL(['a', 'kaki'], ['b', 'red'], ['c']);
    expect([0, 1, 2].map((i) => dyeAt(list, i))).toEqual(['kaki', 'fuji', 'koke']);
  });

  it('dyeMap keys by id and paints No plotline nezumi', () => {
    const m = dyeMap(PL(['a'], ['b', 'seiji']));
    expect(m.get('a')).toBe('ai');
    expect(m.get('b')).toBe('seiji');
    expect(m.get(NO_PLOTLINE)).toBe('nezumi');
  });

  it('setColor sets or clears one plotline and leaves the rest alone', () => {
    const list = PL(['a', 'ai'], ['b']);
    expect(setColor(list, 'b', 'koke')).toEqual([{ id: 'a', name: 'a', color: 'ai' }, { id: 'b', name: 'b', color: 'koke' }]);
    const cleared = setColor(list, 'a', null);
    expect(cleared[0]).toEqual({ id: 'a', name: 'a' });
    expect('color' in cleared[0]).toBe(false);
    expect(cleared[1]).toBe(list[1]);
  });
});

describe('roman', () => {
  it('writes the numerals the loom uses', () => {
    expect([1, 2, 3, 4, 5, 9, 14, 40, 49, 90, 400, 1994, 3999].map(roman)).toEqual(['I', 'II', 'III', 'IV', 'V', 'IX', 'XIV', 'XL', 'XLIX', 'XC', 'CD', 'MCMXCIV', 'MMMCMXCIX']);
  });

  it('falls back to digits outside 1–3999', () => {
    expect([0, -2, 4000, 2.5].map(roman)).toEqual(['0', '-2', '4000', '2.5']);
  });
});
