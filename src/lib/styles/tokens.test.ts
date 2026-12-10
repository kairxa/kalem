import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { contrast, oklchToRgb, over, parseOklch } from './oklch';

const root = resolve(__dirname, '../../..');
const css = readFileSync(resolve(__dirname, 'tokens.css'), 'utf8');
const demo = readFileSync(resolve(root, 'design-demos/3-designer.html'), 'utf8');

function block(text: string, selector: string): Record<string, string> {
  const at = text.indexOf(`${selector}{`) >= 0 ? text.indexOf(`${selector}{`) : text.indexOf(`${selector} {`);
  if (at < 0) throw new Error(`no ${selector} block`);
  const body = text.slice(text.indexOf('{', at) + 1, text.indexOf('}', at));
  const out: Record<string, string> = {};
  for (const m of body.matchAll(/--([\w-]+)\s*:\s*([^;]+);/g)) out[m[1]] = m[2].trim();
  return out;
}

const NEUTRALS = ['bg', 'bg-rail', 'bg-drawer', 'bg-raise', 'bg-hover', 'line', 'line-soft', 'ink', 'ink-2', 'ink-3', 'ink-dim'];
const INKS = ['akari', 'shu', 'kaki', 'koke', 'ai', 'fuji', 'kuchiba', 'nezumi'] as const;
const TEXT = ['ink', 'ink-2', 'ink-3', 'ink-dim'];

const dark = block(css, ':root');
const light = { ...dark, ...block(css, ":root[data-theme='light']") };
const themes = { dark, light };

describe('tokens', () => {
  it('dark neutrals and inks equal the Utsuwa demo :root', () => {
    const want = block(demo, ':root');
    for (const name of [...NEUTRALS, ...INKS]) {
      if (name === 'ink-dim') {
        const [dl, dc, dh] = parseOklch(dark[name]);
        const [wl, wc, wh] = parseOklch(want[name]);
        expect(dl, name).toBeGreaterThanOrEqual(wl);
        expect([dc, dh], name).toEqual([wc, wh]);
        continue;
      }
      expect(parseOklch(dark[name]), name).toEqual(parseOklch(want[name]));
    }
  });

  it('light overrides every neutral and ink', () => {
    const own = block(css, ":root[data-theme='light']");
    for (const name of [...NEUTRALS, ...INKS]) expect(own[name], name).toBeDefined();
  });

  for (const [theme, t] of Object.entries(themes)) {
    const rgb = (name: string) => oklchToRgb(t[name]);

    it(`${theme}: text inks are >= 4.5:1 on --bg and --bg-drawer`, () => {
      for (const ink of TEXT) {
        for (const ground of ['bg', 'bg-drawer']) {
          expect(contrast(rgb(ink), rgb(ground)), `${ink} on ${ground}`).toBeGreaterThanOrEqual(4.5);
        }
      }
    });

    it(`${theme}: each ink is >= 3:1 on its 15% tile`, () => {
      for (const ink of INKS) {
        for (const ground of ['bg', 'bg-drawer', 'bg-rail']) {
          const tile = over(rgb(ink), 0.15, rgb(ground));
          expect(contrast(rgb(ink), tile), `${ink} tile on ${ground}`).toBeGreaterThanOrEqual(3);
        }
      }
    });

    it(`${theme}: akari stays readable as small text (selected counts, progress)`, () => {
      for (const ground of ['bg', 'bg-drawer', 'bg-hover']) {
        expect(contrast(rgb('akari'), rgb(ground)), `akari on ${ground}`).toBeGreaterThanOrEqual(4.5);
      }
    });

    it(`${theme}: compare marks keep their text readable (M3 DoD #10, #21)`, () => {
      for (const ground of ['bg', 'bg-drawer']) {
        const wash = over(rgb('koke'), 0.16, rgb(ground));
        expect(contrast(rgb('ink'), wash), `ink on ins wash over ${ground}`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(rgb('ink-2'), wash), `ink-2 on ins wash over ${ground}`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(rgb('nezumi'), rgb(ground)), `del (nezumi) on ${ground}`).toBeGreaterThanOrEqual(4.5);
      }
    });

    it(`${theme}: the chart's ink (ai) and the conflict dot (shu) are >= 3:1 on --bg (non-text)`, () => {
      for (const ink of ['ai', 'nezumi', 'shu']) expect(contrast(rgb(ink), rgb('bg')), ink).toBeGreaterThanOrEqual(3);
    });

    it(`${theme}: the chart's quiet bars are >= 3:1 on --bg yet quieter than the prose`, () => {
      for (const ink of ['chart-ink', 'chart-neg']) {
        expect(contrast(rgb(ink), rgb('bg')), ink).toBeGreaterThanOrEqual(3);
        expect(contrast(rgb(ink), rgb('bg')), ink).toBeLessThan(contrast(rgb('ink-2'), rgb('bg')));
      }
    });

    it(`${theme}: focus-mode dimmed text stays >= 4.5:1 (DoD #14)`, () => {
      expect(contrast(rgb('ink-dim'), rgb('bg'))).toBeGreaterThanOrEqual(4.5);
      const glowMatch = t['glow-focus'].match(/^(oklch\([^/]+)\/\s*([\d.]+)\)$/);
      if (glowMatch) {
        const glowBg = over(oklchToRgb(`${glowMatch[1].trim()})`), Number(glowMatch[2]), rgb('bg'));
        expect(contrast(rgb('ink-dim'), glowBg)).toBeGreaterThanOrEqual(4.5);
      }
    });
  }

  it('defines the Utsuwa radius ladder on :root and aligns sheet actions on --radius-btn', () => {
    expect({
      card: dark['radius-card'],
      sm: dark['radius-sm'],
      btn: dark['radius-btn'],
      lg: dark['radius-lg'],
      pill: dark['radius-pill'],
    }).toEqual({
      card: '3px',
      sm: '4px',
      btn: '6px',
      lg: '8px',
      pill: '999px',
    });
    const typo = readFileSync(resolve(__dirname, 'typography.css'), 'utf8');
    expect(typo).toMatch(/\.btn-action\s*\{[^}]*border-radius:\s*var\(--radius-btn\);/);
    expect(typo).toMatch(/\.btn-cancel\s*\{[^}]*border-radius:\s*var\(--radius-btn\);/);
    expect(typo).toMatch(/kbd\s*\{[^}]*border-radius:\s*var\(--radius-sm\);/);
  });

  it('oklch maths agrees with known values', () => {
    expect(oklchToRgb('oklch(1 0 0)').map((x) => +x.toFixed(3))).toEqual([1, 1, 1]);
    expect(oklchToRgb('oklch(0 0 0)')).toEqual([0, 0, 0]);
    expect(contrast(oklchToRgb('oklch(1 0 0)'), oklchToRgb('oklch(0 0 0)'))).toBeCloseTo(21, 1);
  });
});
