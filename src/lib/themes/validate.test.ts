import { describe, expect, it } from 'vitest';
import { parseColor, parseLength } from './color';
import darkJson from './builtin/utsuwa-dark.json';
import { REQUIRED_TOKENS, THEME_MAX_BYTES } from './tokens';
import { parseTheme, type ParseContext, type ParseDeps, type ThemeProblem } from './validate';

const COMMUNITY: ParseContext = { source: 'community', file: 'moss.json' };
const REQUIRED = Object.fromEntries(REQUIRED_TOKENS.map((n) => [n, (darkJson.tokens as Record<string, string>)[n]]));

function file(tokens: Record<string, unknown> = {}, extra: Record<string, unknown> = {}): string {
  return JSON.stringify({ kalem_theme: 1, id: 'moss', name: { en: 'Moss', id: 'Lumut' }, base: 'dark', author: 'A. Writer', tokens: { ...REQUIRED, ...tokens }, ...extra });
}
const parse = (text: string, ctx: ParseContext = COMMUNITY) => parseTheme(text, ctx);
const warn = (code: ThemeProblem['code'], key?: string): ThemeProblem => ({ level: 'warning', code, ...(key !== undefined ? { key } : {}) });
const fatal = (code: ThemeProblem['code'], key?: string): ThemeProblem => ({ level: 'error', code, ...(key !== undefined ? { key } : {}) });

describe('colours: each form and its canonical output', () => {
  const cases: [string, string, string][] = [
    ['akari', '#ABC', '#aabbcc'],
    ['akari', '#AABBCC', '#aabbcc'],
    ['shadow', '#abcd', '#aabbccdd'],
    ['shadow', '#11223380', '#11223380'],
    ['akari', '#112233ff', '#112233'],
    ['akari', 'rgb(10,20,30)', 'rgb(10 20 30)'],
    ['akari', 'rgb(10 20 30)', 'rgb(10 20 30)'],
    ['akari', 'RGB( 1 , 2 , 3 )', 'rgb(1 2 3)'],
    ['akari', 'rgb(100% 0% 50%)', 'rgb(255 0 127.5)'],
    ['shadow', 'rgba(10, 20, 30, 0.5)', 'rgb(10 20 30 / 0.5)'],
    ['shadow', 'rgb(10 20 30 / 50%)', 'rgb(10 20 30 / 0.5)'],
    ['akari', 'rgba(10, 20, 30, 1)', 'rgb(10 20 30)'],
    ['akari', 'hsl(120, 50%, 40%)', 'hsl(120 50% 40%)'],
    ['akari', 'hsl(-30 50% 40%)', 'hsl(330 50% 40%)'],
    ['shadow', 'hsla(120deg 50% 40% / .25)', 'hsl(120 50% 40% / 0.25)'],
    ['akari', 'oklch(62% 0.1 70)', 'oklch(0.62 0.1 70)'],
    ['akari', 'oklch(0.123456 0.1 70)', 'oklch(0.1235 0.1 70)'],
    ['akari', 'oklch(0.5 0.1 430)', 'oklch(0.5 0.1 70)'],
    ['akari', 'oklch(0.5 25% 70deg)', 'oklch(0.5 0.1 70)'],
    ['shadow', 'oklch(0.5 0.1 70 / 40%)', 'oklch(0.5 0.1 70 / 0.4)'],
    ['akari', '  #fff  ', '#ffffff'],
  ];
  for (const [token, input, want] of cases) {
    it(`${token}: ${JSON.stringify(input)} → ${want}`, () => {
      const { theme, problems } = parse(file({ [token]: input }));
      expect(problems).toEqual([]);
      expect(theme!.tokens[token]).toBe(want);
      expect(parseColor(want)!.css, 'canonical is a fixed point').toBe(want);
    });
  }

  const refused: [string, string][] = [
    ['akari', 'oklch(0.5, 0.1, 70)'],
    ['akari', 'rgb(1e2 0 0)'],
    ['akari', 'oklch(1.2 0.1 70)'],
    ['akari', 'oklch(0.5 0.6 70)'],
    ['akari', 'hsl(120 150% 40%)'],
    ['akari', 'rgb(10 20)'],
    ['akari', 'rgb(10 20 30 40 50)'],
    ['akari', 'rgb(10, 20 30)'],
    ['akari', 'rgb(10 20 30 / 2)'],
    ['akari', 'rgb(10deg 20 30)'],
    ['akari', 'oklch(0.5 0.1 70 / 0.5 / 0.5)'],
    ['akari', '#'],
  ];
  for (const [token, input] of refused) {
    it(`${token}: ${JSON.stringify(input)} is refused (bad_value)`, () => {
      const { theme, problems } = parse(file({ [token]: input }));
      expect(problems).toEqual([warn('bad_value', token)]);
      expect(theme!.tokens[token]).toBeUndefined();
    });
  }

  it('alpha only where allowed: see-through akari or bg is ignored with `alpha`', () => {
    const { theme, problems } = parse(file({ akari: '#fff8', bg: 'oklch(0.5 0.1 70 / 0.5)', shadow: '#0008' }));
    expect(problems).toEqual([warn('alpha', 'bg'), warn('alpha', 'akari')]);
    expect(theme!.tokens.akari).toBeUndefined();
    expect(theme!.tokens.bg).toBeUndefined();
    expect(theme!.tokens.shadow).toBe('#00000088');
  });
});

describe('lengths', () => {
  const ok: [string, string][] = [
    ['2px', '2px'],
    ['1px', '1px'],
    ['2.5px', '2.5px'],
    ['3PX', '3px'],
  ];
  for (const [input, want] of ok) {
    it(`focus-ring-width ${input} → ${want}`, () => {
      const { theme, problems } = parse(file({ 'focus-ring-width': input }));
      expect(problems).toEqual([]);
      expect(theme!.tokens['focus-ring-width']).toBe(want);
    });
  }
  for (const input of ['0.5px', '4px', '-1px', '2em', '2 px', '2', 2, '1e0px', 'calc(1px + 1px)']) {
    it(`focus-ring-width ${JSON.stringify(input)} is refused`, () => {
      const { theme, problems } = parse(file({ 'focus-ring-width': input }));
      expect(problems).toEqual([warn('bad_value', 'focus-ring-width')]);
      expect(theme!.tokens['focus-ring-width']).toBeUndefined();
    });
  }
  it('parseLength keeps the range', () => {
    expect(parseLength('48px', { min: 0, max: 48 })).toBe('48px');
    expect(parseLength('48.5px', { min: 0, max: 48 })).toBeNull();
  });
});

describe('the glass block', () => {
  it('is read with its own rules: grounds at least 0.5 opaque, blur 0–48 px, unknown keys warned', () => {
    const glass = { 'bg-rail': 'oklch(0.2 0 0 / 0.9)', 'bg-drawer': 'oklch(0.2 0 0 / 0.4)', blur: '28px', edge: '#ffffff24', foo: 1 };
    const { theme, problems } = parse(file({}, { glass }));
    expect(problems).toEqual([warn('unknown_key', 'glass.foo'), warn('bad_value', 'glass.bg-drawer')]);
    expect(theme!.glass).toEqual({ 'bg-rail': 'oklch(0.2 0 0 / 0.9)', blur: '28px', edge: '#ffffff24' });
  });
  it('blur out of range; not an object; null and absent mean no glass', () => {
    expect(parse(file({}, { glass: { blur: '49px' } })).problems).toEqual([warn('bad_value', 'glass.blur')]);
    const notObject = parse(file({}, { glass: 'frosted' }));
    expect(notObject.problems).toEqual([warn('bad_value', 'glass')]);
    expect(notObject.theme!.glass).toBeNull();
    expect(parse(file({}, { glass: null })).theme!.glass).toBeNull();
    expect(parse(file()).theme!.glass).toBeNull();
    expect(parse(file({}, { glass: {} })).theme!.glass).toEqual({});
  });
});

const HOSTILE: unknown[] = [
  'url(https://x/a.png)',
  'URL(x)',
  'u\\72l(x)',
  'expression(alert(1))',
  'red; background: url(x)',
  '#fff;}body{display:none}',
  'var(--ink)',
  'calc(1px + 1px)',
  'env(safe-area-inset-top)',
  'attr(x)',
  'image-set(x)',
  'oklch(0.5 0.1 70) url(x)',
  'oklch(0.5 0.1 70)/**/',
  'oklch(0.5 0.1 70',
  'rgb(300 0 0)',
  '#ggg',
  '#12345',
  'red',
  'transparent',
  'javascript:alert(1)',
  '<script>',
  'x'.repeat(10_000),
  '\u0000',
  42,
  ['#fff'],
  { r: 1 },
  null,
  true,
];
const label = (v: unknown) => (typeof v === 'string' && v.length > 40 ? `${v.length}-char string` : JSON.stringify(v));
const DANGER = /url|expression|var\(|calc|env\(|attr|image-set|javascript|<|;|\}|\u0000|red|transparent|\*/i;

describe('hostile values are ignored with bad_value and never reach the output', () => {
  for (const value of HOSTILE) {
    it(`bg = ${label(value)}`, () => {
      const { theme, problems } = parse(file({ bg: value }));
      expect(problems).toEqual([warn('bad_value', 'bg')]);
      expect(theme!.tokens.bg).toBeUndefined();
      for (const v of Object.values(theme!.tokens)) expect(v).not.toMatch(DANGER);
    });
  }

  it('also in an alpha slot (shadow) and in the glass block', () => {
    for (const value of HOSTILE) {
      const { theme, problems } = parse(file({ shadow: value }, { glass: { edge: value, 'bg-raise': value } }));
      expect(problems, label(value)).toEqual([warn('bad_value', 'shadow'), warn('bad_value', 'glass.bg-raise'), warn('bad_value', 'glass.edge')]);
      expect(theme!.tokens.shadow).toBeUndefined();
      expect(theme!.glass).toEqual({});
    }
  });

  it('mutation check: a grammar loosened to accept any (...) lets the hostile values through', () => {
    const loose: ParseDeps = {
      color: (v) => (typeof v === 'string' && /^[\w\\-]+\(.*\)/s.test(v) ? { css: v, rgb: [0, 0, 0], alpha: 1 } : parseColor(v)),
    };
    const through = HOSTILE.filter((value) => parseTheme(file({ bg: value }), COMMUNITY, loose).theme!.tokens.bg !== undefined);
    expect(through).toEqual(expect.arrayContaining(['url(https://x/a.png)', 'URL(x)', 'expression(alert(1))', 'var(--ink)', 'calc(1px + 1px)', 'oklch(0.5 0.1 70) url(x)']));
    expect(through.length).toBeGreaterThanOrEqual(10);
  });
});

describe('keys', () => {
  it('--bg, "bg " and BG are unknown keys (names come from the token list only)', () => {
    const { theme, problems } = parse(file({ '--bg': '#000', 'bg ': '#000', BG: '#000' }));
    expect(problems).toEqual([warn('unknown_key', '--bg'), warn('unknown_key', 'bg '), warn('unknown_key', 'BG')]);
    expect(theme!.tokens.bg).toBe(REQUIRED.bg);
  });

  it('__proto__ and constructor are just unknown keys: nothing is polluted', () => {
    const text = '{"__proto__": {"polluted": 1}, "kalem_theme": 1, "id": "moss", "name": "Moss", "base": "dark", "tokens": {"__proto__": {"x": 1}, "constructor": "#fff"}}';
    const { theme, problems } = parse(text);
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
    expect((Object.prototype as Record<string, unknown>).x).toBeUndefined();
    expect(problems.every((p) => p.level === 'warning')).toBe(true);
    expect(problems.slice(0, 3)).toEqual([warn('unknown_key', '__proto__'), warn('unknown_key', '__proto__'), warn('unknown_key', 'constructor')]);
    expect(Object.keys(theme!.tokens)).toEqual([]);
    expect(theme!.tokens.constructor).toBe(Object);
  });

  it('an unknown top-level key is warned and ignored', () => {
    expect(parse(file({}, { css: 'body { display: none }' })).problems).toEqual([warn('unknown_key', 'css')]);
  });
});

describe('fatal problems: the theme is unusable', () => {
  const cases: [string, string, ParseContext, ThemeProblem][] = [
    ['70 KB', file({}, { pad: 'x'.repeat(70_000) }), COMMUNITY, fatal('too_large')],
    ['[]', '[]', COMMUNITY, fatal('not_object')],
    ['"x"', '"x"', COMMUNITY, fatal('not_object')],
    ['null', 'null', COMMUNITY, fatal('not_object')],
    ['{', '{', COMMUNITY, fatal('not_json')],
    ['empty', '', COMMUNITY, fatal('not_json')],
    ['no id', JSON.stringify({ kalem_theme: 1, name: 'x' }), COMMUNITY, fatal('bad_id', 'id')],
    ['id Moss', file({}, { id: 'Moss' }), COMMUNITY, fatal('bad_id', 'id')],
    ['id -moss', file({}, { id: '-moss' }), COMMUNITY, fatal('bad_id', 'id')],
    ['id of 41', file({}, { id: 'a'.repeat(41) }), COMMUNITY, fatal('bad_id', 'id')],
    ['id 7', file({}, { id: 7 }), COMMUNITY, fatal('bad_id', 'id')],
    ['id paper', file({}, { id: 'paper' }), COMMUNITY, fatal('builtin_id', 'id')],
    ['id utsuwa-dark', file({}, { id: 'utsuwa-dark' }), COMMUNITY, fatal('builtin_id', 'id')],
    ['id auto', file({}, { id: 'auto' }), COMMUNITY, fatal('builtin_id', 'id')],
    ['id system', file({}, { id: 'system' }), COMMUNITY, fatal('builtin_id', 'id')],
    ['id dark', file({}, { id: 'dark' }), COMMUNITY, fatal('builtin_id', 'id')],
    ['id light', file({}, { id: 'light' }), COMMUNITY, fatal('builtin_id', 'id')],
    ['a taken id', file(), { ...COMMUNITY, takenIds: ['moss'] }, fatal('duplicate_id', 'id')],
  ];
  for (const [name, text, ctx, problem] of cases) {
    it(name, () => {
      expect(parseTheme(text, ctx)).toEqual({ theme: null, problems: [problem] });
    });
  }

  it('the size limit is in bytes (UTF-8), 65,536 exactly is fine', () => {
    const base = file();
    const fill = (n: number) => file({}, { pad: 'é'.repeat(n) });
    const at = Math.floor((THEME_MAX_BYTES - new TextEncoder().encode(fill(0)).length) / 2);
    expect(new TextEncoder().encode(fill(at)).length).toBeLessThanOrEqual(THEME_MAX_BYTES);
    expect(parse(fill(at)).theme).not.toBeNull();
    expect(parse(fill(at + 1)).problems).toEqual([fatal('too_large')]);
    expect(base.length).toBeLessThan(THEME_MAX_BYTES);
  });

  it('a built-in may use its own id', () => {
    expect(parseTheme(file({}, { id: 'paper' }), { source: 'builtin' }).theme!.id).toBe('paper');
  });
});

describe('warnings: the theme works, the value is ignored', () => {
  it('an unknown or missing kalem_theme is read as 1', () => {
    expect(parse(file({}, { kalem_theme: 2 })).problems).toEqual([warn('bad_version', 'kalem_theme')]);
    const text = JSON.stringify({ ...JSON.parse(file()), kalem_theme: undefined });
    expect(parse(text).problems).toEqual([warn('bad_version', 'kalem_theme')]);
  });

  it('a bad or missing base: dark is used', () => {
    const { theme, problems } = parse(file({}, { base: 'sepia' }));
    expect(problems).toEqual([warn('bad_base', 'base')]);
    expect(theme!.base).toBe('dark');
    expect(parse(JSON.stringify({ ...JSON.parse(file()), base: undefined })).problems).toEqual([warn('bad_base', 'base')]);
    expect(parse(file({}, { base: 'light' })).theme!.base).toBe('light');
  });

  it('every missing required token is named, and the tokens block may be anything', () => {
    const none = JSON.stringify({ kalem_theme: 1, id: 'moss', name: 'Moss', base: 'dark' });
    expect(parse(none).problems).toEqual(REQUIRED_TOKENS.map((n) => warn('missing', n)));
    const notObject = JSON.stringify({ kalem_theme: 1, id: 'moss', name: 'Moss', base: 'dark', tokens: 'x' });
    expect(parse(notObject).problems).toEqual([warn('bad_value', 'tokens'), ...REQUIRED_TOKENS.map((n) => warn('missing', n))]);
    const { ink: _, ...withoutInk } = REQUIRED;
    void _;
    expect(parse(JSON.stringify({ kalem_theme: 1, id: 'moss', name: 'Moss', base: 'dark', tokens: withoutInk })).problems).toEqual([warn('missing', 'ink')]);
  });

  it('low contrast: ink, ink-2, ink-3 under 4.5:1 on bg or bg-drawer (with the ratio)', () => {
    const { theme, problems } = parse(file({ 'ink-3': '#444444' }));
    expect(problems).toEqual([
      { level: 'warning', code: 'low_contrast', key: 'ink-3', on: 'bg', ratio: '1.9' },
      { level: 'warning', code: 'low_contrast', key: 'ink-3', on: 'bg-drawer', ratio: '1.9' },
    ]);
    expect(theme!.tokens['ink-3']).toBe('#444444');
    expect(parse(file({ bg: '#999999' })).problems.map((p) => [p.key, p.on])).toEqual([
      ['ink', 'bg'],
      ['ink-2', 'bg'],
      ['ink-3', 'bg'],
    ]);
  });
});

describe('names, author, BOM and line ends', () => {
  const name = (n: unknown) => parse(file({}, { name: n }));
  it('a string is both languages; a missing language takes the other', () => {
    expect(name('Moss').theme!.name).toEqual({ en: 'Moss', id: 'Moss' });
    expect(name({ en: 'Moss' }).theme!.name).toEqual({ en: 'Moss', id: 'Moss' });
    expect(name({ id: 'Lumut' }).theme!.name).toEqual({ en: 'Lumut', id: 'Lumut' });
    expect(name({ en: 'Moss', id: 'Lumut', ja: 'Koke' }).theme!.name).toEqual({ en: 'Moss', id: 'Lumut' });
  });
  it('no usable name: the id, with bad_name', () => {
    for (const n of [undefined, '', '   ', 7, {}, { en: 3 }]) {
      const r = name(n);
      expect(r.theme!.name, JSON.stringify(n)).toEqual({ en: 'moss', id: 'moss' });
      expect(r.problems).toEqual([warn('bad_name', 'name')]);
    }
  });
  it('control characters and bidi overrides removed, cut to 40 characters', () => {
    expect(name('Mo\u0000ss‮\n').theme!.name.en).toBe('Moss');
    expect(name('x'.repeat(60)).theme!.name.en).toBe('x'.repeat(40));
    expect(name('é'.repeat(50)).theme!.name.en).toHaveLength(40);
  });
  it('author: text or null', () => {
    expect(parse(file()).theme!.author).toBe('A. Writer');
    expect(parse(file({}, { author: { name: 'x' } })).theme!.author).toBeNull();
  });
  it('a UTF-8 BOM and CRLF line ends are fine', () => {
    const text = '﻿' + JSON.stringify(JSON.parse(file()), null, 2).replace(/\n/g, '\r\n');
    const { theme, problems } = parse(text);
    expect(problems).toEqual([]);
    expect(theme!.id).toBe('moss');
    expect(theme!.source).toBe('community');
    expect(theme!.file).toBe('moss.json');
  });
});
