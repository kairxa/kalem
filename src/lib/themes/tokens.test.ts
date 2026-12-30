import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { DERIVED } from './contrast-rules';
import { GLASS_TOKENS, REQUIRED_TOKENS, TOKEN_NAMES, TOKENS } from './tokens';

const root = resolve(__dirname, '../../..');
const read = (p: string) => readFileSync(resolve(root, p), 'utf8');
const css = read('src/lib/styles/tokens.css');

function blocks(text: string, selector: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const m of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (m[1].replace(/\/\*[\s\S]*?\*\//g, '').trim() !== selector) continue;
    for (const d of m[2].matchAll(/--([\w-]+)\s*:\s*([^;]+);/g)) out[d[1]] = d[2].trim();
  }
  return out;
}

describe('the token list (P2 #1)', () => {
  it('TOKENS: kinds, flags, fallbacks and meanings are complete', () => {
    expect(REQUIRED_TOKENS).toHaveLength(19);
    expect(new Set(TOKEN_NAMES).size).toBe(TOKEN_NAMES.length);
    for (const t of TOKENS) {
      expect(['color', 'length'], t.name).toContain(t.kind);
      expect(t.meaning.length, t.name).toBeGreaterThan(5);
      if (t.kind === 'length') expect(t.range, t.name).toBeDefined();
      if (t.required) expect([t.alpha, t.fallback], t.name).toEqual([false, 'base']);
    }
    expect(TOKENS.filter((t) => t.fallback === 'derived').map((t) => t.name)).toEqual(Object.keys(DERIVED));
  });

  it("docs/themes.md's token table lists exactly TOKENS (name, kind, required, alpha, fallback, meaning)", () => {
    const doc = read('docs/themes.md');
    const at = doc.indexOf('| Name | Kind | Required | Alpha | Fallback | Meaning |');
    expect(at).toBeGreaterThan(0);
    const rows = doc
      .slice(at)
      .split('\n')
      .slice(2)
      .filter((_, i, all) => all.slice(0, i + 1).every((l) => l.startsWith('|')))
      .map((l) => l.split('|').slice(1, -1).map((c) => c.trim()));
    const want = TOKENS.map((t) => [`\`${t.name}\``, t.kind, t.required ? 'yes' : 'no', t.alpha ? 'yes' : 'no', t.fallback, t.meaning]);
    expect(rows).toEqual(want);
    for (const g of GLASS_TOKENS) expect(doc, g.name).toContain(`| \`${g.name}\` |`);
  });

  it('tokens.css defines every token on :root and the light base overrides every required one', () => {
    const dark = blocks(css, ':root');
    const light = blocks(css, ":root[data-theme='light']");
    for (const n of TOKEN_NAMES) expect(dark[n], n).toBeDefined();
    for (const n of REQUIRED_TOKENS) expect(light[n], n).toBeDefined();
  });

  it('the derived tokens are color-mix() of the theme\'s own tokens (the percentages contrast-rules.ts uses)', () => {
    const dark = blocks(css, ':root');
    const light = { ...dark, ...blocks(css, ":root[data-theme='light']") };
    for (const [base, values] of [['dark', dark] as const, ['light', light] as const]) {
      for (const [name, d] of Object.entries(DERIVED)) {
        const want = d.pct[base] === 100 ? `var(--${d.from})` : `color-mix(in oklch, var(--${d.from}) ${d.pct[base]}%, transparent)`;
        expect(values[name], `${base} ${name}`).toBe(want);
      }
    }
    expect(dark['focus-ring-width']).toBe('2px');
  });

  it('the focus ring, ::selection and the editor selection use the tokens', () => {
    const typo = read('src/lib/styles/typography.css');
    expect(typo).toMatch(/:focus-visible\s*\{\s*outline:\s*var\(--focus-ring-width\) solid var\(--focus-ring\);/);
    expect(typo).toMatch(/::selection\s*\{\s*background:\s*var\(--selection\);/);
    expect(read('src/lib/editor/setup.ts')).toContain("background: 'var(--selection) !important'");
    expect(typo).toMatch(/:root\[data-theme-switching\] \*[\s\S]*?transition: none !important;/);
  });
});

const ALLOWED_LITERALS: { file: string; text: string }[] = [
  { file: 'src/lib/components/board/Card.svelte', text: 'oklch(1 0 0 / 0.035)' },
  { file: 'src/lib/components/board/Card.svelte', text: 'oklch(1 0 0 / 0.05)' },
  { file: 'src/lib/components/titlebar/Titlebar.svelte', text: '#fff' },
  { file: 'src/views/Write.svelte', text: '#000' },
  { file: 'src/lib/mobile/mobile.css', text: '#000' },
  { file: 'src/lib/mobile/MobileContentsSheet.svelte', text: '#000' },
  { file: 'src/lib/mobile/MobileMarginSheet.svelte', text: '#000' },
  { file: 'src/lib/mobile/MobileLandscapeRail.svelte', text: '#000' },
  { file: 'src/lib/mobile/MobilePortraitBar.svelte', text: '#000' },
  { file: 'src/lib/report/screenshot.ts', text: '#fff' },
  { file: 'src/lib/storyboard/sketch.ts', text: '#f8f6f1' },
  { file: 'src/lib/storyboard/sketch.ts', text: '#e6e2d8' },
  { file: 'src/lib/storyboard/sketch.ts', text: '#1b1a18' },
  { file: 'src/lib/storyboard/sketch.ts', text: '#3b82c4' },
  { file: 'src/lib/storyboard/sketch.ts', text: '#8a867e' },
  { file: 'src/lib/storyboard/sketch.ts', text: '#c44536' },
];
const NOT_THEME_VARS = new Set([
  ...['serif', 'sans', 'ui-size', 'ui-small', 'prose-size', 'prose-leading', 'prose-opsz', 'prose-font'],
  ...['focus-prose-size', 'focus-prose-leading', 'focus-prose-opsz'],
  ...['titlebar-h', 'wc-room', 'mac-traffic-room', 'spine-w', 'mobile-spine-h', 'mobile-margin-w', 'mobile-margin-exposed', 'mobile-pad-x', 'mobile-pad-top', 'mobile-pad-bottom', 'kb', 'safe-top', 'safe-right', 'safe-bottom', 'safe-left', 'safe-bottom-eff', 'duo-rail-w', 'duo-rail-top', 'sheet-w', 'text-w', 'focus-w', 'margin-gap', 'margin-w', 'room-top', 'room-x', 'room-x-end', 'drawer-w', 'sheet-span', 'pad-top', 'ease', 'aside-w'],
  ...['radius-card', 'radius-sm', 'radius-btn', 'radius-lg', 'radius-sheet-float', 'radius-sheet', 'radius-pill'],
  ...['c', 'cx', 'p', 'd', 'at', 'depth', 'head-top', 'head-right', 'side-w', 'keep-beside-w', 'sheet-action-gap', 'pct', 'def'],
  ...['gutter', 'chart-w', 'ruler-bg'],
  ...['glow-at', 'glow-tint', 'glow-stop', 'grain'],
  ...['row-c', 'prim-c', 'tip-c', 'thread-y', 'gutter', 'sb', 'sbh', 'plot-margin-w', 'ft-label-scale', 'sb-card-w', 'sb-spine-w'],
]);

function sources(dir: string): string[] {
  const out: string[] = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) {
      if (!['dev', 'test', 'types'].includes(name)) out.push(...sources(p));
    } else if (/\.(svelte|css|ts)$/.test(name) && !/\.test\.ts$/.test(name)) out.push(p);
  }
  return out;
}

const LITERAL = /#[0-9a-fA-F]{3,8}\b|\b(?:rgba?|hsla?|oklch)\(\s*[\d.]/g;

describe('no colour outside the token list (P2 #1)', () => {
  const files = sources(resolve(root, 'src')).filter((p) => !p.endsWith('tokens.css'));

  it('finds no colour literal outside tokens.css but the reviewed ones', () => {
    const found: string[] = [];
    for (const p of files) {
      const rel = relative(root, p);
      if (rel.startsWith('src/lib/themes/')) continue;
      const text = readFileSync(p, 'utf8');
      for (const m of text.matchAll(LITERAL)) {
        const rest = text.slice(m.index!, m.index! + 40);
        if (ALLOWED_LITERALS.some((a) => a.file === rel && rest.startsWith(a.text))) continue;
        found.push(`${rel}: ${rest.split(/[;\n]/)[0]}`);
      }
    }
    expect(found).toEqual([]);
  });

  it('every focus outline draws var(--focus-ring) at var(--focus-ring-width); no outline mixes akari', () => {
    const found: string[] = [];
    for (const p of files) {
      const rel = relative(root, p);
      const text = readFileSync(p, 'utf8');
      for (const m of text.matchAll(/([^{}]*)\{([^{}]*)\}/g)) {
        const [, selector, body] = m;
        for (const d of body.matchAll(/(?:^|;|\n)\s*outline\s*:\s*([^;}]+)/g)) {
          const value = d[1].replace(/['"`,]/g, '').trim();
          if (/color-mix\([^)]*--akari/.test(value)) found.push(`${rel}: outline: ${value} (akari mixed by hand)`);
          else if (/:focus/.test(selector) && !/^(none|0)$/.test(value) && value !== 'var(--focus-ring-width) solid var(--focus-ring)')
            found.push(`${rel}: ${selector.trim().split('\n').pop()} { outline: ${value} }`);
        }
      }
    }
    expect(found).toEqual([]);
  });

  it('every custom property read is a token, a layout/type token, a documented local or a Glass value', () => {
    const unknown = new Set<string>();
    for (const p of files) {
      if (relative(root, p).startsWith('src/lib/themes/')) continue;
      for (const m of readFileSync(p, 'utf8').matchAll(/var\(--([\w-]+)/g)) {
        const n = m[1];
        if (TOKEN_NAMES.includes(n) || NOT_THEME_VARS.has(n) || n.startsWith('glass-')) continue;
        unknown.add(`${relative(root, p)}: --${n}`);
      }
    }
    expect([...unknown]).toEqual([]);
  });

  it('no rounded card or container uses a thick/accent left-border highlight', () => {
    const found: string[] = [];
    for (const p of files) {
      if (!/\.(svelte|css)$/.test(p)) continue;
      const rel = relative(root, p);
      const text = readFileSync(p, 'utf8');
      const blocks = p.endsWith('.svelte') ? [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]) : [text];
      for (const css of blocks) {
        for (const m of css.matchAll(/([^{}]+)\{([^{}]+)\}/g)) {
          const sel = m[1].replace(/\s+/g, ' ').trim();
          const body = m[2];
          const rad = body.match(/border-radius\s*:\s*([^;]+)/);
          if (!rad) continue;
          const rval = rad[1].trim();
          if (/^(?:0(?:px)?|50%|999px|var\(--radius-pill\))$/.test(rval)) continue;
          const bl = body.match(/border-left\s*:\s*([^;]+)/);
          if (bl) {
            const bval = bl[1].trim();
            if (!/^(?:0|none)$/.test(bval) && !/^1px\s+solid\s+var\(--line/.test(bval)) {
              found.push(`${rel}: ${sel} { border-left: ${bval} }`);
            }
          }
          const ins = body.match(/inset\s+([2-9]\d*(?:\.\d+)?|1\.[5-9]\d*)px\s+0\s+0/);
          if (ins) found.push(`${rel}: ${sel} { box-shadow: ${ins[0]} }`);
        }
      }
    }
    expect(found).toEqual([]);
  });

  it('the scan bites: a stray literal is found', () => {
    expect('color: #a0b0c0; background: oklch(0.5 0.1 70)'.match(LITERAL)).toHaveLength(2);
    expect('var(--ink) #fff8'.match(LITERAL)).toEqual(['#fff8']);
  });
});
