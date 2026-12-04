import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { applyTheme, CACHE_KEY, resetApplied } from './apply';
import { builtinTheme } from './builtin';

const root = resolve(__dirname, '../../..');
const script = readFileSync(resolve(root, 'public/theme-boot.js'), 'utf8');
const html = document.documentElement;

function boot(): void {
  new Function(script)();
}

function clearHtml() {
  for (const a of ['data-theme', 'data-theme-id', 'style']) html.removeAttribute(a);
}

function systemLight(light: boolean) {
  vi.stubGlobal('matchMedia', (q: string) => ({ matches: q === '(prefers-color-scheme: light)' ? light : false }));
}

beforeEach(() => {
  localStorage.clear();
  resetApplied();
  clearHtml();
  systemLight(false);
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  clearHtml();
});

function reloadAfter(fn: () => void) {
  fn();
  clearHtml();
  boot();
}

describe('theme-boot.js (P2 #8)', () => {
  it('paints the last applied theme: attributes, colour scheme, tokens and the ground', () => {
    const paper = builtinTheme('paper')!;
    reloadAfter(() => applyTheme(paper));
    expect(html.getAttribute('data-theme-id')).toBe('paper');
    expect(html.getAttribute('data-theme')).toBe('light');
    expect(html.style.colorScheme).toBe('light');
    expect(html.style.getPropertyValue('--bg')).toBe(paper.tokens.bg);
    expect(html.style.getPropertyValue('--ink')).toBe(paper.tokens.ink);
    expect(html.style.backgroundColor).not.toBe('');
  });

  it('Utsuwa sets no tokens, only its attributes and ground', () => {
    reloadAfter(() => applyTheme(builtinTheme('utsuwa-light')!));
    expect(html.getAttribute('data-theme-id')).toBe('utsuwa-light');
    expect([...Array(html.style.length).keys()].map((i) => html.style.item(i)).filter((n) => n.startsWith('--'))).toEqual([]);
  });

  it('following the system: picks the light or the dark slot by prefers-color-scheme', () => {
    const plan = { follow: true, light: builtinTheme('paper')!, dark: builtinTheme('high-contrast')! };
    reloadAfter(() => applyTheme(plan.dark, plan));
    expect(html.getAttribute('data-theme-id')).toBe('high-contrast');
    systemLight(true);
    clearHtml();
    boot();
    expect(html.getAttribute('data-theme-id')).toBe('paper');
    expect(html.getAttribute('data-theme')).toBe('light');
  });

  it('no cache: nothing set (Utsuwa Dark, as on a first start)', () => {
    boot();
    expect(html.hasAttribute('data-theme-id')).toBe(false);
    expect(html.getAttribute('style')).toBeNull();
  });

  it('a corrupt cache, a wrong version or a wrong shape: nothing set, no exception', () => {
    for (const text of ['{oops', '[]', '7', '{"v":2,"fixed":{"id":"paper","base":"light"}}', '{"v":1,"follow":false,"fixed":"paper"}', '{"v":1,"fixed":{"id":"Paper!","base":"light"}}', '{"v":1,"fixed":{"id":"paper","base":"sepia"}}']) {
      localStorage.setItem(CACHE_KEY, text);
      clearHtml();
      expect(() => boot(), text).not.toThrow();
      expect(html.hasAttribute('data-theme-id'), text).toBe(false);
    }
  });

  it('a hostile value or name in the cache is never set', () => {
    const evil = {
      v: 1,
      follow: false,
      fixed: {
        id: 'paper',
        base: 'light',
        bg: 'url(x)',
        tokens: [
          ['bg', 'url(x)'],
          ['ink', 'expression(alert(1))'],
          ['akari', 'var(--x)'],
          ['shu', '#fff;}body{display:none}'],
          ['x;}body{', '#ffffff'],
          ['kaki', 'oklch(0.5 0.1 70) url(x)'],
          ['koke', 7],
          'nope',
          ['ai', '#123456'],
        ],
        glass: false,
      },
    };
    localStorage.setItem(CACHE_KEY, JSON.stringify(evil));
    boot();
    expect(html.getAttribute('data-theme-id')).toBe('paper');
    expect(html.style.cssText).not.toMatch(/url|expression|var\(|body|display/);
    expect(html.style.getPropertyValue('--ai')).toBe('#123456');
    expect(html.style.backgroundColor).toBe('');
  });

  it('a localStorage that throws: nothing set, no exception', () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('SecurityError');
    });
    expect(() => boot()).not.toThrow();
    expect(html.hasAttribute('data-theme-id')).toBe(false);
  });

  it('index.html loads it as the first script in <head>, a classic script (not a module)', () => {
    const page = readFileSync(resolve(root, 'index.html'), 'utf8');
    const head = page.slice(page.indexOf('<head>'), page.indexOf('</head>'));
    const scripts = [...head.matchAll(/<script\b[^>]*>/g)].map((m) => m[0]);
    expect(scripts[0]).toBe('<script src="/theme-boot.js">');
    expect(page.indexOf('/theme-boot.js')).toBeLessThan(page.indexOf('<script type="module"'));
    expect(script).not.toMatch(/\bimport\b|\bexport\b/);
  });

  it('syncs the cached rail colour to KalemAndroidChrome on cold start', () => {
    const table: Record<string, [number, number, number, number]> = {
      'rgba(0, 0, 0, 0)': [0, 0, 0, 0],
      'oklch(0.93 0.014 80)': [0xeb, 0xe6, 0xdd, 255],
      'oklch(0.96 0.012 82)': [0xf4, 0xf1, 0xea, 255],
    };
    const origGetContext = HTMLCanvasElement.prototype.getContext;
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(() => {
      let current: [number, number, number, number] = [0, 0, 0, 0];
      return {
        clearRect: () => {
          current = [0, 0, 0, 0];
        },
        set fillStyle(val: string) {
          const hit = table[val.trim().toLowerCase()];
          if (hit) current = hit;
        },
        fillRect: () => {},
        getImageData: () => ({ data: new Uint8ClampedArray(current) }),
      } as unknown as CanvasRenderingContext2D;
    });
    const postMessage = vi.fn();
    (window as unknown as { KalemAndroidChrome?: { postMessage: typeof postMessage } }).KalemAndroidChrome = { postMessage };
    try {
      applyTheme(builtinTheme('utsuwa-light')!);
      postMessage.mockClear();
      clearHtml();
      boot();
      expect(postMessage).toHaveBeenCalledTimes(1);
      expect(JSON.parse(postMessage.mock.calls[0][0] as string)).toEqual({
        argb: 0xffebe6dd | 0,
        lightIcons: true,
      });
    } finally {
      HTMLCanvasElement.prototype.getContext = origGetContext;
      delete (window as unknown as { KalemAndroidChrome?: unknown }).KalemAndroidChrome;
    }
  });
});
