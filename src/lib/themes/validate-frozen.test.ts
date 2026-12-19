import { describe, expect, it } from 'vitest';
import darkJson from './builtin/utsuwa-dark.json';
import { REQUIRED_TOKENS } from './tokens';
import { parseTheme } from './validate';

const REQUIRED = Object.fromEntries(REQUIRED_TOKENS.map((n) => [n, (darkJson.tokens as Record<string, string>)[n]]));

describe('parseTheme under frozen Object.prototype', () => {
  it('ignores prototype-colliding keys without throwing', () => {
    Object.freeze(Object.prototype);
    expect(Object.isFrozen(Object.prototype)).toBe(true);
    const text = JSON.stringify({
      kalem_theme: 1,
      id: 'frozen-check',
      name: { en: 'Frozen', id: 'Beku' },
      base: 'dark',
      author: 'Test',
      tokens: {
        ...REQUIRED,
        constructor: '#ffffff',
        toString: '#000000',
        hasOwnProperty: '#111111',
      },
    });
    const { theme } = parseTheme(text, { source: 'community', file: 'frozen.json' });
    expect(theme).not.toBeNull();
    expect(theme!.id).toBe('frozen-check');
  });
});
