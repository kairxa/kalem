import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { BUILTIN, BUILTIN_THEMES, PAINTED_BY_CSS, utsuwa } from './builtin';
import { parseColor } from './color';
import { BUILTIN_THEME_IDS, TOKENS } from './tokens';
import { BASE_TOKENS } from './validate';

const css = readFileSync(resolve(__dirname, '../styles/tokens.css'), 'utf8');

function blocks(selector: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (m[1].replace(/\/\*[\s\S]*?\*\//g, '').trim() !== selector) continue;
    for (const d of m[2].matchAll(/--([\w-]+)\s*:\s*([^;]+);/g)) out[d[1]] = d[2].trim();
  }
  return out;
}

const NAMES: Record<string, [string, string]> = {
  'utsuwa-dark': ['Utsuwa Dark', 'Utsuwa Gelap'],
  'utsuwa-light': ['Utsuwa Light', 'Utsuwa Terang'],
  paper: ['Paper', 'Kertas'],
  'high-contrast': ['High contrast', 'Kontras tinggi'],
  glass: ['Glass', 'Kaca'],
};

describe('built-in themes (P2 #4)', () => {
  it('all five load, in picker order, with zero problems', () => {
    expect(BUILTIN_THEMES.map((t) => t.id)).toEqual([...BUILTIN_THEME_IDS]);
    for (const b of BUILTIN) expect(b.problems, b.theme.id).toEqual([]);
  });

  it('names in English and Indonesian', () => {
    for (const t of BUILTIN_THEMES) expect([t.name.en, t.name.id], t.id).toEqual(NAMES[t.id]);
  });

  it('bases: Utsuwa Dark, High contrast and Glass are dark; Utsuwa Light and Paper light', () => {
    expect(Object.fromEntries(BUILTIN_THEMES.map((t) => [t.id, t.base]))).toEqual({
      'utsuwa-dark': 'dark',
      'utsuwa-light': 'light',
      paper: 'light',
      'high-contrast': 'dark',
      glass: 'dark',
    });
    expect(BUILTIN_THEMES.filter((t) => t.glass).map((t) => t.id)).toEqual(['glass']);
  });

  it("Utsuwa Dark and Light list every non-derived token with tokens.css's value (numerically)", () => {
    const dark = blocks(':root');
    const light = { ...dark, ...blocks(":root[data-theme='light']") };
    for (const [id, want] of [['utsuwa-dark', dark] as const, ['utsuwa-light', light] as const]) {
      const theme = BUILTIN_THEMES.find((t) => t.id === id)!;
      for (const spec of TOKENS) {
        if (spec.fallback === 'derived') {
          expect(theme.tokens[spec.name], `${id} ${spec.name}: derived, left to tokens.css`).toBeUndefined();
          continue;
        }
        const got = theme.tokens[spec.name];
        expect(got, `${id} ${spec.name}`).toBeDefined();
        if (spec.kind === 'length') {
          expect(got, `${id} ${spec.name}`).toBe(want[spec.name]);
          continue;
        }
        const a = parseColor(got)!;
        const b = parseColor(want[spec.name])!;
        expect(b, `tokens.css ${spec.name} is in the theme grammar`).not.toBeNull();
        expect(a.alpha, `${id} ${spec.name} alpha`).toBeCloseTo(b.alpha, 6);
        a.rgb.forEach((c, i) => expect(c, `${id} ${spec.name}[${i}]`).toBeCloseTo(b.rgb[i], 6));
      }
    }
  });

  it('Utsuwa is painted by tokens.css alone; the validator\'s base values are the Utsuwa files', () => {
    expect(PAINTED_BY_CSS).toEqual(['utsuwa-dark', 'utsuwa-light']);
    expect(BASE_TOKENS.dark).toEqual(utsuwa(false).tokens);
    expect(BASE_TOKENS.light).toEqual(utsuwa(true).tokens);
  });

  it('every value in a built-in file is already canonical (the files are the authors\' examples)', () => {
    for (const id of BUILTIN_THEME_IDS) {
      const raw = JSON.parse(readFileSync(resolve(__dirname, `builtin/${id}.json`), 'utf8')) as { tokens: Record<string, string> };
      const theme = BUILTIN_THEMES.find((t) => t.id === id)!;
      for (const [k, v] of Object.entries(raw.tokens)) {
        if (k === 'shadow' && v === '#000') continue;
        expect(theme.tokens[k], `${id} ${k}`).toBe(v);
      }
    }
  });

  it('High contrast has the 2 px ring', () => {
    expect(BUILTIN_THEMES.find((t) => t.id === 'high-contrast')!.tokens['focus-ring-width']).toBe('2px');
  });
});
