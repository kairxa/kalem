import { describe, expect, it } from 'vitest';
import { slug, uniqueSlug } from './slug';

describe('slug (M7a plotline ids)', () => {
  it.each([
    ['Main plot', 'main'],
    ['The harbour', 'harbour'],
    ['A Plot of Land', 'of-land'],
    ['The Plot', 'the-plot'],
    ['Plot', 'plot'],
    ['Alur Utama', 'utama'],
    ['Subplot B', 'subplot-b'],
    ["Kai's letters", 'kai-letters'],
    ['Kai’s letters', 'kai-letters'],
    ["Don't look back", 'dont-look-back'],
    ['Pāua and Māori', 'paua-and-maori'],
    ['Café crème', 'cafe-creme'],
    ['  The   harbour!! ', 'harbour'],
    ['Act 2: Rising', 'act-2-rising'],
    ['ＡＢＣ１', 'abc1'],
    ['---', 'plotline'],
    ['', 'plotline'],
    ['星空', 'plotline'],
    ['ß', 'plotline'],
  ])('%j → %j', (name, id) => expect(slug(name)).toBe(id));

  it('is at most 40 chars, with no dash at the end', () => {
    const id = slug('a very long plotline name that keeps on going and going');
    expect(id.length).toBeLessThanOrEqual(40);
    expect(id.endsWith('-')).toBe(false);
    expect(id).toBe('very-long-name-that-keeps-on-going-and');
    expect(slug('abcdefghij abcdefghij abcdefghij abcdefghi xyz')).toBe('abcdefghij-abcdefghij-abcdefghij');
    expect(slug('abcdefghij abcdefghij abcdefghij abcdefg xyz')).toBe('abcdefghij-abcdefghij-abcdefghij-abcdefg');
    expect(slug('x'.repeat(60))).toBe('x'.repeat(40));
  });

  it('ids match the plotline id rules (one line, ≤ 64)', () => {
    for (const name of ['Main plot', "Kai's letters", '!!', 'x'.repeat(100), 'The the']) expect(slug(name)).toMatch(/^[a-z0-9][a-z0-9-]{0,39}$/);
  });

  it('a clash gets -2, -3', () => {
    expect(uniqueSlug('Main plot', [])).toBe('main');
    expect(uniqueSlug('Main plot', ['main'])).toBe('main-2');
    expect(uniqueSlug('Main  plot', ['main', 'main-2'])).toBe('main-3');
    expect(uniqueSlug('?', ['plotline'])).toBe('plotline-2');
  });
});
