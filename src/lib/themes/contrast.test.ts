import { describe, expect, it } from 'vitest';
import { BUILTIN_THEMES } from './builtin';
import { contrastChecks, failures } from './contrast-rules';
import type { Theme } from './validate';

const fmt = (c: { rule: string; what: string; ratio: number; min: number }) => `${c.rule} ${c.what}: ${c.ratio.toFixed(2)} < ${c.min}`;

describe('contrast for every built-in theme (P2 #5)', () => {
  for (const theme of BUILTIN_THEMES) {
    it(`${theme.id} meets C1–C11${theme.id === 'high-contrast' ? ' and the AAA rules' : ''}${theme.glass ? ' and the glass grounds' : ''}`, () => {
      const checks = contrastChecks(theme);
      const rules = new Set(checks.map((c) => c.rule));
      for (const r of ['C1', 'C2', 'C3', 'C4', 'C5', 'C6', 'C7', 'C8', 'C9', 'C10', 'C11']) expect(rules, r).toContain(r);
      if (theme.id === 'high-contrast') expect(rules).toContain('HC');
      if (theme.glass) expect(checks.filter((c) => c.rule === 'Glass')).toHaveLength(3 * 3 * 4);
      expect(failures(checks).map(fmt)).toEqual([]);
    });
  }

  it('mutation check: Paper with ink-3 lowered below 4.5:1 fails C1', () => {
    const paper = BUILTIN_THEMES.find((t) => t.id === 'paper')!;
    const pale: Theme = { ...paper, tokens: { ...paper.tokens, 'ink-3': 'oklch(0.62 0.03 62)' } };
    const failed = failures(contrastChecks(pale));
    expect(failed.some((c) => c.rule === 'C1' && c.what.startsWith('ink-3'))).toBe(true);
  });

  it('mutation check: High contrast with a 1 px ring or a quiet line fails its own rules', () => {
    const hc = BUILTIN_THEMES.find((t) => t.id === 'high-contrast')!;
    const thin = failures(contrastChecks({ ...hc, tokens: { ...hc.tokens, 'focus-ring-width': '1px', line: hc.tokens['line-soft'] } }));
    expect(thin.map((c) => c.what)).toEqual(expect.arrayContaining(['focus-ring-width ≥ 2px', 'line against bg']));
  });

  it('mutation check: a glass ground at alpha 0.5 fails over white', () => {
    const glass = BUILTIN_THEMES.find((t) => t.id === 'glass')!;
    const thin = { ...glass, glass: { ...glass.glass, 'bg-rail': 'oklch(0.138 0.005 70 / 0.5)' } };
    expect(failures(contrastChecks(thin)).some((c) => c.rule === 'Glass' && c.what.includes('over white'))).toBe(true);
  });
});
