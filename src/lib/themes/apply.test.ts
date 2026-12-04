import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { applyTheme, CACHE_KEY, inlineProps, resetApplied, type BootCache } from './apply';
import { builtinTheme } from './builtin';
import * as glassModule from './glass.svelte';
import { TOKEN_NAMES } from './tokens';
import { parseTheme, type Theme } from './validate';

const html = document.documentElement;
const theme = (id: string) => builtinTheme(id)!;
function inline(): Record<string, string> {
  const out: Record<string, string> = {};
  for (let i = 0; i < html.style.length; i++) {
    const name = html.style.item(i);
    if (name.startsWith('--')) out[name] = html.style.getPropertyValue(name).trim();
  }
  return out;
}
const cache = (): BootCache => JSON.parse(localStorage.getItem(CACHE_KEY)!);

beforeEach(() => {
  resetApplied();
  localStorage.clear();
  html.removeAttribute('style');
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('applyTheme (P2 #3)', () => {
  it('Paper, then High contrast, then Utsuwa Dark: exactly each theme\'s props, attributes and cache', () => {
    for (const id of ['paper', 'high-contrast', 'utsuwa-dark']) {
      const t = theme(id);
      applyTheme(t);
      expect(html.dataset.themeId).toBe(id);
      expect(html.dataset.theme).toBe(t.base);
      expect(html.style.colorScheme).toBe(t.base);
      const want = id === 'utsuwa-dark' ? {} : Object.fromEntries(Object.entries(t.tokens).map(([k, v]) => [`--${k}`, v]));
      expect(inline(), id).toEqual(want);
      for (const name of Object.keys(inline())) expect(TOKEN_NAMES).toContain(name.slice(2));
      const c = cache();
      expect(c.fixed).toEqual({ id, base: t.base, bg: t.tokens.bg, tokens: id === 'utsuwa-dark' ? [] : Object.entries(t.tokens), glass: false });
      expect(Object.fromEntries(c.fixed.tokens.map(([k, v]) => [`--${k}`, v]))).toEqual(inline());
    }
    expect(html.style.cssText).not.toContain('--');
  });

  it('Glass sets its glass block as --glass-*; leaving it removes them', () => {
    const g = theme('glass');
    applyTheme(g);
    expect(inline()['--glass-blur']).toBe(g.glass!.blur);
    expect(Object.keys(inline()).filter((k) => k.startsWith('--glass-')).sort()).toEqual(Object.keys(g.glass!).map((k) => `--glass-${k}`).sort());
    expect(cache().fixed.glass).toBe(true);
    applyTheme(theme('paper'));
    expect(Object.keys(inline()).some((k) => k.startsWith('--glass-'))).toBe(false);
  });

  it('tells Glass on every switch (want = a glass block, dark = the base); the same theme again is a no-op', () => {
    const sync = vi.spyOn(glassModule, 'syncGlass');
    applyTheme(theme('glass'));
    applyTheme(theme('glass'));
    applyTheme(theme('paper'));
    expect(sync.mock.calls).toEqual([
      [true, true],
      [false, false],
    ]);
  });

  it('removes the boot script\'s first-paint background and any stale theme props', () => {
    html.style.backgroundColor = 'rgb(1, 2, 3)';
    html.style.setProperty('--bg', '#123456');
    html.style.setProperty('--prose-size', '20px');
    applyTheme(theme('utsuwa-light'));
    expect(html.style.backgroundColor).toBe('');
    expect(inline()).toEqual({ '--prose-size': '20px' });
  });

  it('the cache keeps the follow slots', () => {
    applyTheme(theme('high-contrast'), { follow: true, light: theme('paper'), dark: theme('high-contrast') });
    const c = cache();
    expect([c.v, c.follow, c.fixed.id, c.light.id, c.dark.id]).toEqual([1, true, 'high-contrast', 'paper', 'high-contrast']);
    expect(c.light.bg).toBe(theme('paper').tokens.bg);
    expect(c.light.tokens.length).toBeGreaterThan(0);
  });

  it('works without storage (it throws)', () => {
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('denied');
    });
    expect(() => applyTheme(theme('paper'))).not.toThrow();
    expect(html.dataset.themeId).toBe('paper');
  });

  it('data-theme-switching is set by a switch and gone after two frames', async () => {
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal('requestAnimationFrame', (fn: FrameRequestCallback) => frames.push(fn));
    applyTheme(theme('paper'));
    expect(html.hasAttribute('data-theme-switching')).toBe(true);
    frames.shift()!(0);
    expect(html.hasAttribute('data-theme-switching')).toBe(true);
    applyTheme(theme('high-contrast'));
    frames.shift()!(0);
    expect(html.hasAttribute('data-theme-switching')).toBe(true);
    while (frames.length) frames.shift()!(0);
    expect(html.hasAttribute('data-theme-switching')).toBe(false);
    vi.unstubAllGlobals();
  });

  it('syncs Android system bar RGB and luminance-based icon contrast across dark, light, inverted, invalid, and translucent rails', () => {
    const table: Record<string, [number, number, number, number]> = {
      'rgba(0, 0, 0, 0)': [0, 0, 0, 0],
      '#100f0d': [0x10, 0x0f, 0x0d, 255],
      '#f1ece1': [0xf1, 0xec, 0xe1, 255],
      '#181614': [0x18, 0x16, 0x14, 255],
      '#f5f0e6': [0xf5, 0xf0, 0xe6, 255],
      '#201c18': [0x20, 0x1c, 0x18, 255],
      'rgba(255, 255, 255, 0.5)': [255, 255, 255, 128],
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
      const darkCustom: Theme = {
        ...theme('paper'),
        id: 'light-dark-rail',
        base: 'light',
        tokens: { ...theme('paper').tokens, bg: '#f5f0e6', 'bg-rail': '#181614' },
      };
      applyTheme(darkCustom);

      const lightCustom: Theme = {
        ...theme('paper'),
        id: 'light-normal',
        base: 'light',
        tokens: { ...theme('paper').tokens, bg: '#f5f0e6', 'bg-rail': '#f1ece1' },
      };
      applyTheme(lightCustom);

      const invalidRail: Theme = {
        ...theme('paper'),
        id: 'invalid-rail',
        base: 'dark',
        tokens: { ...theme('utsuwa-dark').tokens, bg: '#201c18', 'bg-rail': 'not-a-color' },
      };
      applyTheme(invalidRail);

      const translucentRail: Theme = {
        ...theme('paper'),
        id: 'translucent-rail',
        base: 'dark',
        tokens: { ...theme('utsuwa-dark').tokens, bg: '#201c18', 'bg-rail': 'rgba(255, 255, 255, 0.5)' },
      };
      applyTheme(translucentRail);

      const msgs = postMessage.mock.calls.map(([s]) => JSON.parse(s as string) as { argb: number; lightIcons: boolean });
      expect(msgs).toEqual([
        { argb: 0xff181614 | 0, lightIcons: false },
        { argb: 0xfff1ece1 | 0, lightIcons: true },
        { argb: 0xff201c18 | 0, lightIcons: false },
        { argb: 0xff908e8c | 0, lightIcons: true },
      ]);
    } finally {
      HTMLCanvasElement.prototype.getContext = origGetContext;
      delete (window as unknown as { KalemAndroidChrome?: unknown }).KalemAndroidChrome;
    }
  });
});

describe('hostile files never reach the page (P2 #3)', () => {
  const HOSTILE = [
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
    '<script>',
    'javascript:alert(1)',
  ];
  it('for every hostile value in every slot, <html> style holds no url(, expression, var(, ;} or <', () => {
    for (const value of HOSTILE) {
      const tokens = Object.fromEntries(TOKEN_NAMES.map((n) => [n, value]));
      const text = JSON.stringify({ kalem_theme: 1, id: 'evil', name: 'Evil', base: 'light', tokens, glass: { 'bg-rail': value, blur: value, edge: value } });
      const { theme: t } = parseTheme(text, { source: 'community' });
      applyTheme(t as Theme);
      expect(html.dataset.themeId).toBe('evil');
      expect(html.style.cssText, value).not.toMatch(/url\(|expression|var\(|;\s*\}|</i);
      expect(inlineProps(t as Theme)).toEqual([]);
      expect(localStorage.getItem(CACHE_KEY)).not.toMatch(/url\(|expression|var\(|<script/i);
      resetApplied();
    }
  });
});
