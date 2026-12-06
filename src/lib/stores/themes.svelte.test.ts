import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../test/mock-adapter';
import { setLocale } from '../i18n';
import { ipc, KalemError, type ThemeFile } from '../ipc';
import { applyTheme, CACHE_KEY, resetApplied } from '../themes/apply';
import { BUILTIN_THEME_IDS } from '../themes/tokens';
import { parseTheme } from '../themes/validate';
import { settings } from './settings.svelte';
import { communityCards, problemText, themes, whyCode } from './themes.svelte';
import { ui } from './ui.svelte';

const fixture = (name: string) => readFileSync(resolve(__dirname, '../../../e2e/fixtures/themes', name), 'utf8');
const f = (file: string, text: string): ThemeFile => ({ file, bytes: text.length, text, error: null });
const theme = (id: string, extra: Record<string, unknown> = {}) => JSON.stringify({ kalem_theme: 1, id, name: { en: id[0].toUpperCase() + id.slice(1), id }, base: 'dark', ...extra });
const html = document.documentElement;
let backend: TestBackend;

beforeEach(() => {
  backend = new TestBackend().install();
  localStorage.clear();
  resetApplied();
  themes.reset();
  setLocale('en');
});

afterEach(() => {
  settings.set('theme', 'auto');
  themes.reset();
  ui.reset();
  clearMocks();
  vi.restoreAllMocks();
});

describe('community cards', () => {
  it('validated in file-name order: the first file of an id wins; errors are unusable cards', () => {
    const cards = communityCards([
      f('twin.json', theme('moss')),
      f('moss.json', theme('moss')),
      { file: 'big.json', bytes: 70_000, text: null, error: 'too_large' },
      f('broken.json', '{'),
      f('clash.json', theme('paper')),
    ]);
    expect(cards.map((c) => [c.file, c.key, c.state, c.problems.map((p) => p.code)])).toEqual([
      ['big.json', 'file:big.json', 'unusable', ['too_large']],
      ['broken.json', 'file:broken.json', 'unusable', ['not_json']],
      ['clash.json', 'file:clash.json', 'unusable', ['builtin_id']],
      ['moss.json', 'moss', 'notes', expect.any(Array)],
      ['twin.json', 'file:twin.json', 'unusable', ['duplicate_id']],
    ]);
  });

  it('cards: the built-ins in order, usable themes by name, then the unusable files', async () => {
    vi.spyOn(ipc, 'themesList').mockResolvedValue({
      dir: '/cfg/themes',
      files: [f('broken.json', '{'), f('dusk.json', fixture('dusk.json')), f('moss.json', fixture('moss.json'))],
    });
    await themes.load();
    expect(themes.cards.map((c) => c.theme?.id ?? c.file)).toEqual([...BUILTIN_THEME_IDS, 'dusk', 'moss', 'broken.json']);
    expect(themes.available.map((t) => t.id)).toEqual([...BUILTIN_THEME_IDS, 'dusk', 'moss']);
    expect(themes.dir).toBe('/cfg/themes');
    expect(themes.cards.find((c) => c.key === 'dusk')!.state).toBe('notes');
  });

  it('without a backend (or a failing list) only the built-ins show, quietly', async () => {
    const warn = vi.spyOn(console, 'error');
    await themes.load();
    expect(themes.loaded).toBe(true);
    expect(themes.cards.map((c) => c.key)).toEqual([...BUILTIN_THEME_IDS]);
    expect(warn).not.toHaveBeenCalled();
  });
});

describe('resolution', () => {
  const choice = (theme: string) => ({ theme, themeLight: 'utsuwa-light', themeDark: 'utsuwa-dark' });

  it('before the folder is read, a community id comes from the boot cache (no flash, no "missing")', () => {
    const moss = parseTheme(fixture('moss.json'), { source: 'community' }).theme!;
    applyTheme(moss);
    const r = themes.resolve(choice('moss'), false);
    expect(r.missing).toBeNull();
    expect(r.theme.id).toBe('moss');
    expect(r.theme.tokens.bg).toBe(moss.tokens.bg);
  });

  it('a hostile boot cache gives no values', () => {
    localStorage.setItem(CACHE_KEY, JSON.stringify({ v: 1, follow: false, fixed: { id: 'moss', base: 'dark', bg: 'url(x)', tokens: [['bg', 'url(x)'], ['ink', '#eeeeee']], glass: false } }));
    expect(themes.resolve(choice('moss'), false).theme.tokens).toEqual({ ink: '#eeeeee' });
  });

  it('once read, an id that is gone is missing and the system\'s Utsuwa shows', async () => {
    vi.spyOn(ipc, 'themesList').mockResolvedValue({ dir: '/cfg/themes', files: [] });
    await themes.load();
    expect(themes.resolve(choice('moss'), true)).toMatchObject({ theme: { id: 'utsuwa-light' }, missing: 'moss' });
    expect(themes.resolve({ theme: 'auto', themeLight: 'gone', themeDark: 'paper' }, true)).toMatchObject({ theme: { id: 'utsuwa-light' }, missing: 'gone' });
    expect(themes.resolve({ theme: 'auto', themeLight: 'gone', themeDark: 'paper' }, false)).toMatchObject({ theme: { id: 'paper' }, missing: null });
  });
});

describe('add and remove', () => {
  it('Add theme…: the JSON file dialog, theme_import, the card and an info toast', async () => {
    const moss = fixture('moss.json');
    let files: ThemeFile[] = [];
    vi.spyOn(ipc, 'themesList').mockImplementation(async () => ({ dir: '/cfg/themes', files }));
    const imp = vi.spyOn(ipc, 'themeImport').mockImplementation(async () => {
      files = [f('moss.json', moss)];
      return files[0];
    });
    backend.openAnswers.push('/home/me/Moss.json');
    await themes.add();
    const open = backend.calls.find((c) => c.cmd === 'plugin:dialog|open')!;
    expect((open.args as { options: { filters: { name: string; extensions: string[] }[] } }).options.filters).toEqual([{ name: 'Kalem theme', extensions: ['json'] }]);
    expect(imp).toHaveBeenCalledWith('/home/me/Moss.json', false);
    expect(themes.cards.some((c) => c.key === 'moss')).toBe(true);
    expect(ui.toasts.map((t) => [t.kind, t.text])).toEqual([['info', 'Theme added: Moss']]);
    expect(themes.reveal, 'the picker shows and focuses the new card').toBe('moss');
  });

  it('an added file that can\'t be used: a warning toast with the first reason (ux-2)', async () => {
    let files: ThemeFile[] = [];
    vi.spyOn(ipc, 'themesList').mockImplementation(async () => ({ dir: '/cfg/themes', files }));
    vi.spyOn(ipc, 'themeImport').mockImplementation(async () => {
      files = [f('mytheme.json', JSON.stringify({ kalem_theme: 1, id: 'Bad Id', name: 'Mine', base: 'dark', tokens: {} }))];
      return files[0];
    });
    backend.openAnswers.push('/home/me/mytheme.json');
    await themes.add();
    const card = themes.cards.find((c) => c.file === 'mytheme.json')!;
    expect(card.state).toBe('unusable');
    expect(ui.toasts).toHaveLength(1);
    expect(ui.toasts[0].kind).toBe('warn');
    expect(ui.toasts[0].text).toBe(`mytheme.json was added, but it can't be used: ${problemText(card.problems[0])}`);
    expect(themes.reveal).toBe(card.key);
  });

  it('an added file with notes says so (ux-2)', async () => {
    let files: ThemeFile[] = [];
    vi.spyOn(ipc, 'themesList').mockImplementation(async () => ({ dir: '/cfg/themes', files }));
    vi.spyOn(ipc, 'themeImport').mockImplementation(async () => {
      files = [f('dusk.json', fixture('dusk.json'))];
      return files[0];
    });
    backend.openAnswers.push('/home/me/dusk.json');
    await themes.add();
    expect(ui.toasts.map((t) => [t.kind, t.text])).toEqual([['info', 'Theme added: Dusk. It has notes (3); see its card.']]);
  });

  it('a different file of the same name: asks first, names the file, replaces only on OK (ux-5)', async () => {
    let files: ThemeFile[] = [f('theme.json', fixture('moss.json'))];
    vi.spyOn(ipc, 'themesList').mockImplementation(async () => ({ dir: '/cfg/themes', files }));
    await themes.load();
    const imp = vi.spyOn(ipc, 'themeImport').mockImplementation(async (_path: string, replace?: boolean) => {
      if (!replace) throw new KalemError('theme_import', 'already_exists', 'already exists: /cfg/themes/theme.json');
      files = [f('theme.json', fixture('dusk.json'))];
      return files[0];
    });
    backend.openAnswers.push('/home/me/B/Theme.json');
    await themes.add();
    expect(imp).toHaveBeenCalledExactlyOnceWith('/home/me/B/Theme.json', false);
    expect(ui.toasts, 'no toast yet: a question').toEqual([]);
    const ask = ui.confirm!;
    expect(ask.title).toBe('Replace theme.json?');
    expect(ask.items.map((i) => [i.title, i.detail])).toEqual([['Moss', 'theme.json']]);
    expect(ask.note).toContain('removed');
    expect(ask.ok).toBe('Replace');
    await ask.run();
    expect(imp).toHaveBeenLastCalledWith('/home/me/B/Theme.json', true);
    expect(themes.cards.some((c) => c.key === 'dusk')).toBe(true);
    expect(ui.toasts.map((t) => t.kind)).toEqual(['info']);
  });

  it('Remove asks first, naming the file; theme_remove only on OK, then the focus callback (ux-3)', async () => {
    const moss = f('moss.json', fixture('moss.json'));
    vi.spyOn(ipc, 'themesList').mockResolvedValue({ dir: '/cfg/themes', files: [moss] });
    const rm = vi.spyOn(ipc, 'themeRemove').mockResolvedValue({ dir: '/cfg/themes', files: [] });
    await themes.load();
    const card = themes.cards.find((c) => c.key === 'moss')!;
    const after = vi.fn();
    themes.confirmRemove(card, after);
    expect(rm).not.toHaveBeenCalled();
    const ask = ui.confirm!;
    expect(ask.title).toBe('Remove “Moss”?');
    expect(ask.items.map((i) => [i.title, i.detail])).toEqual([['Moss', 'moss.json']]);
    expect(ask.note).toContain('moss.json');
    expect(ask.afterRun).toBe(after);
    await ask.run();
    expect(rm).toHaveBeenCalledExactlyOnceWith('moss.json');
  });

  it('a refused file: one error toast saying why, in the UI language', async () => {
    vi.spyOn(ipc, 'themeImport').mockRejectedValue(new KalemError('theme_import', 'invalid', 'not_json_ext: theme files end in .json'));
    backend.openAnswers.push('/home/me/notes.txt');
    setLocale('id');
    await themes.add();
    expect(ui.toasts.map((t) => [t.kind, t.text])).toEqual([['error', 'Tema ini tidak bisa ditambahkan: File tema berakhiran .json.']]);
  });

  it('a cancelled dialog does nothing', async () => {
    const imp = vi.spyOn(ipc, 'themeImport');
    await themes.add();
    expect(imp).not.toHaveBeenCalled();
    expect(ui.toasts).toEqual([]);
  });

  it('removing the theme in use falls back to the system\'s Utsuwa and says which is missing', async () => {
    const moss = f('moss.json', fixture('moss.json'));
    vi.spyOn(ipc, 'themesList').mockResolvedValue({ dir: '/cfg/themes', files: [moss] });
    const rm = vi.spyOn(ipc, 'themeRemove').mockResolvedValue({ dir: '/cfg/themes', files: [] });
    await themes.load();
    settings.set('theme', 'moss');
    expect(html.dataset.themeId).toBe('moss');
    await themes.remove('moss.json');
    expect(rm).toHaveBeenCalledWith('moss.json');
    expect(html.dataset.themeId).toBe(settings.systemLight ? 'utsuwa-light' : 'utsuwa-dark');
    expect(themes.missing).toBe('moss');
    expect(settings.theme).toBe('moss');
  });
});

describe('why an import was refused', () => {
  const err = (message: string, kind: 'invalid' | 'not_found' | 'io' = 'invalid') => new KalemError('theme_import', kind, message);
  it('maps the contract codes and plain messages', () => {
    expect(whyCode(err('not_absolute: x'))).toBe('not_absolute');
    expect(whyCode(err('the path must be absolute'))).toBe('not_absolute');
    expect(whyCode(err('not a UTF-8 file'))).toBe('not_utf8');
    expect(whyCode(err('larger than 65536 bytes'))).toBe('too_large');
    expect(whyCode(err('theme files end in .json'))).toBe('not_json_ext');
    expect(whyCode(err('not a regular file'))).toBe('not_file');
    expect(whyCode(err('gone', 'not_found'))).toBe('other');
    expect(whyCode(new Error('x'))).toBe('other');
  });

  it("maps every refusal message of contract/themes.json (when the platform track has filled them in)", () => {
    const table = JSON.parse(readFileSync(resolve(__dirname, '../../../src-tauri/tests/fixtures/contract/themes.json'), 'utf8')) as {
      refusals: { messages: Record<string, string> };
    };
    for (const [code, message] of Object.entries(table.refusals.messages)) {
      if (code === 'not_found' || code === 'bad_file') continue;
      expect(whyCode(err(message)), code).toBe(code);
    }
  });
});
