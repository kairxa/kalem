import { afterEach, describe, expect, it, vi } from 'vitest';
import { ipc } from '../ipc';
import { TYPOGRAPHY_DEFAULTS, type Typography } from '../stores/settings.svelte';
import { editorMode } from './setup';
import {
  BUNDLED_STACKS,
  applyTypography,
  fontStack,
  missingFont,
  onMissingFontChange,
  quoteFamily,
  resetTypographyState,
  systemFonts,
  typographyVars,
} from './typography';

const root = () => document.documentElement.style;
const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
};

afterEach(() => {
  resetTypographyState();
  editorMode.paragraphs = 'book';
  document.documentElement.removeAttribute('style');
  vi.restoreAllMocks();
});

describe('font stacks', () => {
  it('bundled choices', () => {
    expect(fontStack('literata')).toBe('var(--serif)');
    expect(fontStack('plex-sans')).toMatch(/^'IBM Plex Sans', /);
    expect(fontStack('plex-mono')).toBe("'IBM Plex Mono', ui-monospace, 'Cascadia Mono', monospace");
    expect(fontStack('atkinson')).toMatch(/^'Atkinson Hyperlegible', .*sans-serif$/);
  });

  it('a system family is quoted, escaped, and falls back to Literata', () => {
    expect(fontStack('system:DejaVu Sans')).toBe('"DejaVu Sans", var(--serif)');
    expect(quoteFamily('My "Odd" \\ Font')).toBe('"My \\"Odd\\" \\\\ Font"');
    expect(quoteFamily('Two\nLines')).toBe('"Two Lines"');
    expect(quoteFamily('Ñandú Sans; }')).toBe('"Ñandú Sans; }"');
  });
});

describe('custom properties', () => {
  it('the defaults are exactly the Utsuwa values from before P1', () => {
    expect(typographyVars(TYPOGRAPHY_DEFAULTS)).toEqual({
      '--prose-font': 'var(--serif)',
      '--prose-size': '18px',
      '--prose-leading': '1.66',
      '--prose-opsz': "'opsz' 18",
      '--text-w': '680px',
      '--focus-w': '640px',
      '--focus-prose-size': '20px',
      '--focus-prose-leading': '1.72',
      '--focus-prose-opsz': "'opsz' 20",
    });
  });

  it('focus mode is 2 px larger and 40 px narrower', () => {
    const vars = typographyVars({ ...TYPOGRAPHY_DEFAULTS, editorSize: 24, editorLeading: 1.9, editorWidth: 820 });
    expect(vars['--focus-prose-size']).toBe('26px');
    expect(vars['--focus-w']).toBe('780px');
    expect(vars['--focus-prose-leading']).toBe('1.96');
  });

  it('applyTypography writes them on :root and sets the paragraph style', () => {
    const t: Typography = { editorFont: 'plex-mono', editorSize: 20, editorLeading: 1.5, editorWidth: 600, paragraphStyle: 'spaced' };
    applyTypography(t);
    expect(root().getPropertyValue('--prose-font')).toBe(BUNDLED_STACKS['plex-mono']);
    expect(root().getPropertyValue('--prose-size')).toBe('20px');
    expect(root().getPropertyValue('--prose-leading')).toBe('1.5');
    expect(root().getPropertyValue('--text-w')).toBe('600px');
    expect(root().getPropertyValue('--focus-w')).toBe('560px');
    expect(editorMode.paragraphs).toBe('spaced');
  });
});

describe('installed fonts', () => {
  it('no fonts_list for a bundled font', () => {
    const spy = vi.spyOn(ipc, 'fontsList');
    applyTypography(TYPOGRAPHY_DEFAULTS);
    expect(spy).not.toHaveBeenCalled();
    expect(missingFont()).toBeNull();
  });

  it('a missing system family shows Literata, keeps the setting and says so; asked once', async () => {
    const spy = vi.spyOn(ipc, 'fontsList').mockResolvedValue([{ family: 'DejaVu Sans', monospace: false }]);
    const changed = vi.fn();
    onMissingFontChange(changed);
    const t: Typography = { ...TYPOGRAPHY_DEFAULTS, editorFont: 'system:Nope Sans' };
    applyTypography(t);
    await settle();
    expect(missingFont()).toBe('Nope Sans');
    expect(changed).toHaveBeenCalled();
    expect(root().getPropertyValue('--prose-font')).toBe('var(--serif)');

    applyTypography({ ...t, editorFont: 'system:dejavu sans' });
    expect(missingFont()).toBeNull();
    expect(root().getPropertyValue('--prose-font')).toBe('"dejavu sans", var(--serif)');
    await systemFonts();
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it('a failed fonts_list never claims a font is missing, and is retried later', async () => {
    const spy = vi.spyOn(ipc, 'fontsList').mockRejectedValueOnce(new Error('boom')).mockResolvedValue([]);
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    applyTypography({ ...TYPOGRAPHY_DEFAULTS, editorFont: 'system:Anything' });
    await settle();
    expect(missingFont()).toBeNull();
    expect(await systemFonts()).toEqual([]);
    expect(spy).toHaveBeenCalledTimes(2);
  });
});

describe('imported writing fonts', () => {
  const id = 'a'.repeat(64);
  const t: Typography = { ...TYPOGRAPHY_DEFAULTS, editorFont: `custom:${id}` };

  function faces() {
    const face = { load: vi.fn() } as unknown as FontFace;
    vi.mocked(face.load).mockResolvedValue(face);
    const add = vi.fn();
    const remove = vi.fn();
    const original = Object.getOwnPropertyDescriptor(document, 'fonts');
    Object.defineProperty(document, 'fonts', { configurable: true, value: { add, delete: remove } });
    vi.stubGlobal('FontFace', class { constructor() { return face; } });
    return { face, add, remove, restore: () => {
      resetTypographyState();
      if (original) Object.defineProperty(document, 'fonts', original);
      else Reflect.deleteProperty(document, 'fonts');
      vi.unstubAllGlobals();
    } };
  }

  it('loads the selected face from bytes, applies it, then unregisters on switch', async () => {
    const mock = faces();
    try {
      const read = vi.spyOn(ipc, 'fontRead').mockResolvedValue('AAEAAA==');
      applyTypography(t);
      expect(root().getPropertyValue('--prose-font')).toBe('var(--serif)');
      await vi.waitFor(() => expect(mock.add).toHaveBeenCalledWith(mock.face));
      expect(read).toHaveBeenCalledWith(id);
      expect(root().getPropertyValue('--prose-font')).toContain(`kalem-imported-${id}`);
      expect(document.documentElement.hasAttribute('data-imported-prose-font')).toBe(true);
      applyTypography(TYPOGRAPHY_DEFAULTS);
      expect(mock.remove).toHaveBeenCalledWith(mock.face);
      expect(document.documentElement.hasAttribute('data-imported-prose-font')).toBe(false);
    } finally { mock.restore(); }
  });

  it('does not register a late response after switching to a bundled face', async () => {
    const mock = faces();
    try {
      let resolve!: (value: string) => void;
      const read = vi.spyOn(ipc, 'fontRead').mockImplementation(() => new Promise((r) => { resolve = r; }));
      applyTypography(t);
      await vi.waitFor(() => expect(read).toHaveBeenCalled());
      applyTypography(TYPOGRAPHY_DEFAULTS);
      resolve('AAEAAA==');
      await vi.waitFor(() => expect(mock.face.load).toHaveBeenCalled());
      await settle();
      expect(mock.add).not.toHaveBeenCalled();
      expect(root().getPropertyValue('--prose-font')).toBe('var(--serif)');
    } finally { mock.restore(); }
  });

  it('keeps the saved custom choice but falls back when loading fails', async () => {
    vi.spyOn(ipc, 'fontRead').mockRejectedValue(new Error('missing'));
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    applyTypography(t);
    await vi.waitFor(() => expect(missingFont()).toBe(id));
    expect(root().getPropertyValue('--prose-font')).toBe('var(--serif)');
  });
});
