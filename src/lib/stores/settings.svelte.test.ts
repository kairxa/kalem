import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { getLocale, setLocale } from '../i18n';
import { TestBackend } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import * as typography from '../editor/typography';
import { editorMode } from '../editor/setup';
import { ipc } from '../ipc';
import { DEFAULT_DRAWING_EXPORT, DEFAULT_SETTINGS, SettingsStore, TYPOGRAPHY_DEFAULTS, TYPE_RANGES, settings } from './settings.svelte';
import { stats } from './stats.svelte';
import { themes } from './themes.svelte';

let backend: TestBackend;

function stubColorScheme(light: boolean) {
  const listeners: ((e: { matches: boolean }) => void)[] = [];
  const mq = {
    matches: light,
    addEventListener: (_: string, fn: (e: { matches: boolean }) => void) => listeners.push(fn),
  };
  vi.stubGlobal('matchMedia', vi.fn(() => mq));
  return (next: boolean) => {
    mq.matches = next;
    listeners.forEach((fn) => fn({ matches: next }));
  };
}

const html = () => document.documentElement;

beforeEach(() => {
  backend = new TestBackend().install();
});

afterEach(() => {
  editorSession.reset();
  binder.reset();
  stats.reset();
  project.info = null;
  clearMocks();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  setLocale('en');
  delete html().dataset.theme;
});

describe('settings store', () => {
  it('M5a: formatting marks (per device, applied to the editor at once) and one-time hints', async () => {
    backend.appStore = { formattingMarks: 'never', hintsSeen: ['bubble', 'tour'] };
    const s = new SettingsStore();
    await s.init();
    expect(s.formattingMarks).toBe('never');
    expect(editorMode.marks).toBe('never');
    expect(s.hintsSeen).toEqual(DEFAULT_SETTINGS.hintsSeen);
    s.set('formattingMarks', 'sometimes' as never);
    expect(s.formattingMarks).toBe('never');
    s.set('formattingMarks', 'active-line');
    expect(editorMode.marks).toBe('active-line');
    s.markHintSeen('bubble');
    s.markHintSeen('bubble');
    expect(s.hintsSeen).toEqual(['bubble']);
    await vi.waitFor(() => expect(backend.appStore).toMatchObject({ formattingMarks: 'active-line', hintsSeen: ['bubble'] }));
  });

  it('#20: formatting marks default to never; a saved active-line is still honoured', async () => {
    expect(DEFAULT_SETTINGS.formattingMarks).toBe('never');
    backend.appStore = {};
    const fresh = new SettingsStore();
    await fresh.init();
    expect(fresh.formattingMarks).toBe('never');
    expect(editorMode.marks).toBe('never');

    backend.appStore = { formattingMarks: 'active-line' };
    const kept = new SettingsStore();
    await kept.init();
    expect(kept.formattingMarks).toBe('active-line');
    expect(editorMode.marks).toBe('active-line');
    expect(backend.appStore).toMatchObject({ formattingMarks: 'active-line' });
  });

  it('loads valid saved values, ignores invalid ones and persists changes', async () => {
    backend.appStore = { theme: 'light', sessionMode: 'midnight', showTargets: false, locale: 'constructor', contentsOpen: 'yes' };
    const s = new SettingsStore();
    await s.init();
    expect(s.theme).toBe('utsuwa-light');
    expect(s.sessionMode).toBe('midnight');
    expect(s.showTargets).toBe(false);
    expect(s.locale).toBe(DEFAULT_SETTINGS.locale);
    expect(s.contentsOpen).toBe(DEFAULT_SETTINGS.contentsOpen);

    expect(backend.appStore!.theme).toBe('light');
    s.set('showTargets', true);
    s.set('theme', 'dark');
    s.set('theme', 'Not An Id');
    await vi.waitFor(() => expect(backend.appStore).toMatchObject({ showTargets: true, theme: 'utsuwa-dark' }));
    expect(s.theme).toBe('utsuwa-dark');
  });

  it('M7a: plotOrders (per project), plotSynopses (#49) and contextOpen load, persist and ignore bad values', async () => {
    expect([DEFAULT_SETTINGS.plotOrders, DEFAULT_SETTINGS.plotSynopses, DEFAULT_SETTINGS.contextOpen]).toEqual([{}, false, false]);
    backend.appStore = { plotOrders: { p1: 'story', p2: 'sideways' }, plotSynopses: 'yes', contextOpen: true };
    const s = new SettingsStore();
    await s.init();
    expect(s.plotOrders).toEqual({});
    expect(s.plotSynopses).toBe(false);
    expect(s.contextOpen).toBe(true);
    s.set('plotOrders', { p1: 'story', p2: 'manuscript' });
    s.set('plotSynopses', true);
    await vi.waitFor(() => expect(backend.appStore).toMatchObject({ plotOrders: { p1: 'story', p2: 'manuscript' }, plotSynopses: true }));
    const again = new SettingsStore();
    await again.init();
    expect([again.plotOrders, again.plotSynopses]).toEqual([{ p1: 'story', p2: 'manuscript' }, true]);
  });

  it('persists board views and outliner columns per project, ignoring malformed values', async () => {
    backend.appStore = {
      boardViews: { p1: { 'folder:a': 'outliner' } },
      outlinerColumns: { p1: ['title', 'meta.pov'], p2: 'title' },
    };
    const s = new SettingsStore();
    await s.init();
    expect(s.boardView('p1', 'folder:a')).toBe('outliner');
    expect(s.boardView('p1', 'folder:b')).toBeNull();
    expect(s.columnsFor('p1')).toBeNull();

    s.setBoardView('p1', 'collection:c', 'corkboard');
    s.setBoardView('p2', 'folder:a', 'outliner');
    s.setColumns('p1', ['title', 'words']);
    await vi.waitFor(() =>
      expect(backend.appStore).toMatchObject({
        boardViews: { p1: { 'folder:a': 'outliner', 'collection:c': 'corkboard' }, p2: { 'folder:a': 'outliner' } },
        outlinerColumns: { p1: ['title', 'words'] },
      }),
    );

    const again = new SettingsStore();
    await again.init();
    expect(again.boardView('p1', 'collection:c')).toBe('corkboard');
    expect(again.columnsFor('p1')).toEqual(['title', 'words']);
  });

  it('follows the OS theme on auto, live, and always sets <html data-theme>', () => {
    const flip = stubColorScheme(false);
    const s = new SettingsStore();
    expect(s.effectiveTheme).toBe('dark');
    expect(html().dataset.theme).toBe('dark');
    flip(true);
    expect(s.effectiveTheme).toBe('light');
    expect(html().dataset.theme).toBe('light');
    expect(html().style.colorScheme).toBe('light');

    s.set('theme', 'utsuwa-dark');
    expect(html().dataset.theme).toBe('dark');
    flip(false);
    flip(true);
    expect(s.effectiveTheme).toBe('dark');
    s.set('theme', 'auto');
    expect(s.effectiveTheme).toBe('light');
    expect(html().dataset.themeId).toBe('utsuwa-light');
  });

  it('works without matchMedia (jsdom): auto is dark', () => {
    vi.stubGlobal('matchMedia', undefined);
    const s = new SettingsStore();
    expect(s.effectiveTheme).toBe('dark');
  });

  it('applies the locale: saved, chosen, or the OS language on auto', async () => {
    vi.spyOn(navigator, 'language', 'get').mockReturnValue('id-ID');
    const s = new SettingsStore();
    await s.init();
    expect(s.resolvedLocale).toBe('id');
    expect(getLocale()).toBe('id');
    s.set('locale', 'en');
    expect(getLocale()).toBe('en');
    s.set('locale', 'auto');
    expect(getLocale()).toBe('id');

    backend.appStore = { locale: 'en' };
    const saved = new SettingsStore();
    await saved.init();
    expect(getLocale()).toBe('en');
  });

  it('changing the session mode refetches session_status', async () => {
    await project.open('/home/me/lantern');
    await vi.waitFor(() => expect(stats.status?.mode).toBe('app_opened'));
    backend.calls.length = 0;
    try {
      settings.set('sessionMode', 'midnight');
      await vi.waitFor(() => expect(stats.status?.mode).toBe('midnight'));
      expect(backend.callsOf('session_status')).toEqual([{ mode: 'midnight' }]);
      settings.set('sessionMode', 'midnight');
      expect(backend.callsOf('session_status').length).toBe(1);
    } finally {
      settings.set('sessionMode', 'app_opened');
    }
  });
});

describe('Settings › Writing (P1 #15, #16)', () => {
  it('loads valid Writing values and ignores out-of-range or wrong-type ones', async () => {
    vi.spyOn(ipc, 'fontsList').mockResolvedValue([{ family: 'DejaVu Serif', monospace: false }]);
    backend.appStore = { editorFont: 'system:DejaVu Serif', editorSize: 22, editorLeading: 1.9, editorWidth: 760, paragraphStyle: 'spaced', detailsOpen: true };
    const s = new SettingsStore();
    await s.init();
    expect(s.typography).toEqual({ editorFont: 'system:DejaVu Serif', editorSize: 22, editorLeading: 1.9, editorWidth: 760, paragraphStyle: 'spaced' });
    expect(s.detailsOpen).toBe(true);

    for (const bad of [
      { editorFont: '' },
      { editorFont: 'system:' },
      { editorFont: 'comic' },
      { editorFont: 7 },
      { editorSize: 13 },
      { editorSize: 27 },
      { editorSize: '18' },
      { editorSize: Number.NaN },
      { editorLeading: 1.2 },
      { editorLeading: 2.2 },
      { editorWidth: 510 },
      { editorWidth: 910 },
      { editorWidth: null },
      { paragraphStyle: 'indented' },
      { detailsOpen: 'yes' },
    ]) {
      backend.appStore = bad;
      const other = new SettingsStore();
      await other.init();
      expect(other.typography, JSON.stringify(bad)).toEqual(TYPOGRAPHY_DEFAULTS);
      expect(other.detailsOpen).toBe(false);
    }
  });

  it('accepts the range ends', async () => {
    const s = new SettingsStore();
    await s.init();
    for (const key of ['editorSize', 'editorLeading', 'editorWidth'] as const) {
      s.set(key, TYPE_RANGES[key].min);
      expect(s[key]).toBe(TYPE_RANGES[key].min);
      s.set(key, TYPE_RANGES[key].max);
      expect(s[key]).toBe(TYPE_RANGES[key].max);
      s.set(key, TYPE_RANGES[key].max + 1);
      expect(s[key]).toBe(TYPE_RANGES[key].max);
    }
  });

  it('applyTypography runs on init and on every Writing change, not on others', async () => {
    backend.appStore = {};
    const spy = vi.spyOn(typography, 'applyTypography').mockImplementation(() => {});
    const s = new SettingsStore();
    await s.init();
    expect(spy).toHaveBeenCalledTimes(1);
    expect(spy).toHaveBeenLastCalledWith(TYPOGRAPHY_DEFAULTS);
    s.set('editorSize', 20);
    s.set('paragraphStyle', 'spaced');
    s.set('editorFont', 'plex-mono');
    expect(spy).toHaveBeenCalledTimes(4);
    expect(spy).toHaveBeenLastCalledWith({ ...TYPOGRAPHY_DEFAULTS, editorSize: 20, paragraphStyle: 'spaced', editorFont: 'plex-mono' });
    s.set('editorSize', 20);
    s.set('showTargets', false);
    expect(spy).toHaveBeenCalledTimes(4);
    await vi.waitFor(() => expect(backend.appStore).toMatchObject({ editorSize: 20, paragraphStyle: 'spaced', editorFont: 'plex-mono' }));
  });

  it('resetTypography puts back Literata / 18 / 1.66 / 680 / book and persists them', async () => {
    backend.appStore = {};
    vi.spyOn(ipc, 'fontsList').mockResolvedValue([]);
    const s = new SettingsStore();
    await s.init();
    s.set('editorFont', 'system:DejaVu Sans');
    s.set('editorSize', 24);
    s.set('editorLeading', 2);
    s.set('editorWidth', 900);
    s.set('paragraphStyle', 'spaced');
    s.set('detailsOpen', true);
    s.resetTypography();
    expect(s.typography).toEqual({ editorFont: 'literata', editorSize: 18, editorLeading: 1.66, editorWidth: 680, paragraphStyle: 'book' });
    expect(s.detailsOpen).toBe(true);
    await vi.waitFor(() => expect(backend.appStore).toMatchObject(TYPOGRAPHY_DEFAULTS));
  });
});

describe('Names filters (M4 #21: settings.json › namesFilter, per device)', () => {
  it('loads a valid filter, ignores a malformed one, and persists changes', async () => {
    const good = { cultures: ['id', 'ja'], gender: 'f', commonness: 'rare', mix: true };
    backend.appStore = { namesFilter: good };
    const s = new SettingsStore();
    await s.init();
    expect(s.namesFilter).toEqual(good);
    for (const bad of [
      { cultures: 'ja', gender: 'any', commonness: 'any', mix: false },
      { cultures: ['JA!'], gender: 'any', commonness: 'any', mix: false },
      { cultures: [], gender: 'x', commonness: 'any', mix: false },
      { cultures: [], gender: 'any', commonness: 'often', mix: false },
      { cultures: [], gender: 'any', commonness: 'any', mix: 'yes' },
      null,
    ]) {
      backend.appStore = { namesFilter: bad };
      const other = new SettingsStore();
      await other.init();
      expect(other.namesFilter, JSON.stringify(bad)).toEqual(DEFAULT_SETTINGS.namesFilter);
    }
    backend.appStore = {};
    const live = new SettingsStore();
    await live.init();
    live.set('namesFilter', { ...live.namesFilter, gender: 'm' });
    expect(live.namesFilter.gender).toBe('m');
    await vi.waitFor(() => expect(backend.appStore?.namesFilter).toMatchObject({ gender: 'm' }));
  });
});

describe('settings store: themes (P2 #6)', () => {
  afterEach(() => {
    themes.reset();
  });

  it('theme is auto or an id; themeLight / themeDark are ids (defaults the Utsuwa pair); the rest is ignored', async () => {
    backend.appStore = { theme: 'paper', themeLight: 'auto', themeDark: 'high-contrast' };
    const s = new SettingsStore();
    expect(s.themeLight).toBe('utsuwa-light');
    expect(s.themeDark).toBe('utsuwa-dark');
    await s.init();
    expect(s.theme).toBe('paper');
    expect(s.themeLight).toBe('utsuwa-light');
    expect(s.themeDark).toBe('high-contrast');
    for (const bad of ['', 'Paper', '-x', 'a'.repeat(41), 7, null, 'system']) {
      s.set('theme', bad as never);
      expect(s.theme, String(bad)).toBe('paper');
    }
    for (const bad of ['dark', 'light', 'auto', 'system', 'X']) {
      s.set('themeLight', bad);
      expect(s.themeLight, bad).toBe('utsuwa-light');
    }
    s.set('theme', 'auto');
    expect(s.theme).toBe('auto');
  });

  it('resolves: auto + light → themeLight, auto + dark → themeDark, a fixed id wins; effectiveTheme is the base', async () => {
    const flip = stubColorScheme(true);
    const s = new SettingsStore();
    s.set('themeLight', 'paper');
    s.set('themeDark', 'high-contrast');
    expect(html().dataset.themeId).toBe('paper');
    expect(s.effectiveTheme).toBe('light');
    flip(false);
    expect(html().dataset.themeId).toBe('high-contrast');
    expect(s.effectiveTheme).toBe('dark');
    s.set('theme', 'paper');
    expect(html().dataset.themeId).toBe('paper');
    expect(html().dataset.theme).toBe('light');
    expect(s.effectiveTheme).toBe('light');
    expect(themes.missing).toBeNull();
  });

  it('an unknown id falls back to the system\'s Utsuwa once the folder is read, and says which id is missing', async () => {
    const flip = stubColorScheme(true);
    vi.spyOn(ipc, 'themesList').mockResolvedValue({ dir: '/cfg/themes', files: [] });
    const s = new SettingsStore();
    s.set('theme', 'moss');
    expect(themes.missing).toBeNull();
    await themes.load();
    expect(themes.missing).toBe('moss');
    expect(html().dataset.themeId).toBe('utsuwa-light');
    expect(s.effectiveTheme).toBe('light');
    flip(false);
    expect(html().dataset.themeId).toBe('utsuwa-dark');
    s.set('theme', 'paper');
    expect(themes.missing).toBeNull();
  });

  it('a community theme applies once listed', async () => {
    stubColorScheme(false);
    const moss = JSON.stringify({ kalem_theme: 1, id: 'moss', name: 'Moss', base: 'dark', tokens: { bg: '#12170f' } });
    vi.spyOn(ipc, 'themesList').mockResolvedValue({ dir: '/cfg/themes', files: [{ file: 'moss.json', bytes: moss.length, text: moss, error: null }] });
    const s = new SettingsStore();
    s.set('theme', 'moss');
    await themes.load();
    expect(html().dataset.themeId).toBe('moss');
    expect(html().style.getPropertyValue('--bg')).toBe('#12170f');
    expect(s.effectiveTheme).toBe('dark');
  });

  it('persists and validates drawingExport preferences', async () => {
    const custom = {
      format: 'png' as const,
      blue_pencil: false,
      include_guides: false,
      include_underlay: true,
      include_empty_pages: false,
      background: 'transparent' as const,
      size: 'screen1600' as const,
    };
    backend.appStore = { drawingExport: custom };
    const loaded = new SettingsStore();
    await loaded.init();
    expect(loaded.drawingExport).toEqual(custom);

    backend.appStore = { drawingExport: { ...custom, format: 'bmp' } };
    const invalid = new SettingsStore();
    await invalid.init();
    expect(invalid.drawingExport).toEqual(DEFAULT_DRAWING_EXPORT);
  });
});
