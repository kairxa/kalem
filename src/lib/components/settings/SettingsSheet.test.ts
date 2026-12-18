import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { settings } from '../../stores/settings.svelte';
import { stats } from '../../stores/stats.svelte';
import { getLocale, setLocale } from '../../i18n';
import { ipc } from '../../ipc';
import { themes } from '../../stores/themes.svelte';
import { ui } from '../../stores/ui.svelte';
import { aiHooks } from '../../ai-off/hooks';
import { capabilities } from '../../sync/capabilities.svelte';
import { syncHooks } from '../../sync/hooks';
import { resetApplied } from '../../themes/apply';
import { BUILTIN_THEME_IDS } from '../../themes/tokens';
import SettingsSheet from './SettingsSheet.svelte';
import '../../sync/components/SyncSettings.svelte';

let backend: TestBackend;
let opener: HTMLButtonElement;

const radio = (group: string, value: string) =>
  screen.getByTestId(group).querySelector<HTMLInputElement>(`input[value="${value}"]`)!;
const input = (id: string) => screen.getByTestId(id) as HTMLInputElement;
const card = (id: string) => document.querySelector<HTMLElement>(`[data-testid="theme-card"][data-theme-id="${id}"]`)!;
const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
  await tick();
};

function openSheet() {
  const onclose = vi.fn();
  opener.focus();
  const view = render(SettingsSheet, { open: true, onclose });
  flushSync();
  return { onclose, view };
}

beforeEach(async () => {
  backend = new TestBackend().install();
  vi.spyOn(ipc, 'fontsList').mockResolvedValue([{ family: 'DejaVu Sans', monospace: false }]);
  await project.open('/home/me/lantern');
  await vi.waitFor(() => expect(stats.status).not.toBeNull());
  opener = document.createElement('button');
  document.body.append(opener);
  backend.calls.length = 0;
});

afterEach(() => {
  opener.remove();
  editorSession.reset();
  binder.reset();
  stats.reset();
  project.info = null;
  settings.set('theme', 'auto');
  settings.set('themeLight', 'utsuwa-light');
  settings.set('themeDark', 'utsuwa-dark');
  themes.reset();
  ui.confirm = null;
  ui.helpQuery = '';
  resetApplied();
  settings.locale = 'auto';
  settings.sessionMode = 'app_opened';
  settings.showTargets = true;
  setLocale('en');
  clearMocks();
  vi.restoreAllMocks();
});

describe('settings sheet: dialog behaviour', () => {
  it('is a modal dialog that takes focus, and closes on Esc, the close button and the scrim', async () => {
    const { onclose } = openSheet();
    const dialog = screen.getByRole('dialog', { name: 'Settings' });
    expect(dialog.getAttribute('aria-modal')).toBe('true');
    expect(dialog.contains(document.activeElement)).toBe(true);
    await fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
    await fireEvent.click(screen.getByRole('button', { name: 'Close settings' }));
    expect(onclose).toHaveBeenCalledTimes(2);
    await fireEvent.click(document.querySelector('.scrim')!);
    expect(onclose).toHaveBeenCalledTimes(3);
  });

  it('traps Tab inside (only the checked radio of a group is a stop)', async () => {
    openSheet();
    const close = screen.getByRole('button', { name: 'Close settings' });
    const last = input('settings-reopen-last');
    last.focus();
    await fireEvent.keyDown(last, { key: 'Tab' });
    expect(document.activeElement).toBe(close);
    await fireEvent.keyDown(close, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(last);
    const middle = input('theme-follow');
    middle.focus();
    const event = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
    middle.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  });

  it('has the Writing section; the font is one Tab stop, its button, with no list in the sheet (P1 #20)', async () => {
    openSheet();
    await settle();
    const writing = screen.getByTestId('settings-writing');
    expect(writing.querySelector('h3')!.textContent).toBe('Writing');
    expect(writing.querySelectorAll('[data-testid="settings-font-option"]')).toHaveLength(0);
    expect(screen.getByTestId('settings-font-button').tabIndex).toBe(0);
    const reset = screen.getByTestId('settings-typography-reset');
    reset.focus();
    const event = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
    reset.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
  });

  it('returns focus to the opener when it closes', async () => {
    const { view } = openSheet();
    expect(document.activeElement).not.toBe(opener);
    await view.rerender({ open: false, onclose: () => {} });
    flushSync();
    expect(screen.queryByTestId('settings-sheet')).toBeNull();
    expect(document.activeElement).toBe(opener);
  });
});

describe('settings sheet: values', () => {
  it('theme and language apply live', async () => {
    openSheet();
    expect(input('theme-follow').checked).toBe(true);
    await fireEvent.click(input('theme-follow'));
    expect(settings.theme).toBe('utsuwa-dark');
    await fireEvent.click(card('utsuwa-light'));
    expect(settings.theme).toBe('utsuwa-light');
    expect(document.documentElement.dataset.theme).toBe('light');
    expect(document.documentElement.dataset.themeId).toBe('utsuwa-light');
    await fireEvent.click(radio('settings-language', 'id'));
    expect(settings.locale).toBe('id');
    expect(getLocale()).toBe('id');
    expect(screen.getByRole('dialog').getAttribute('aria-label')).toBe('Pengaturan');
  });

  it('session mode refetches session_status; show targets toggles', async () => {
    openSheet();
    await fireEvent.click(radio('settings-session', 'midnight'));
    await settle();
    expect(settings.sessionMode).toBe('midnight');
    expect(backend.callsOf('session_status')).toEqual([{ mode: 'midnight' }]);
    await fireEvent.click(input('settings-show-targets'));
    expect(settings.showTargets).toBe(false);
  });

  it('the unit goes to kalem.yaml through targets_set', async () => {
    openSheet();
    expect(radio('settings-unit', 'words').checked).toBe(true);
    await fireEvent.click(radio('settings-unit', 'chars'));
    await settle();
    expect(backend.callsOf('targets_set')).toEqual([{ targets: { project: 90000, session: 1000, unit: 'chars' } }]);
    expect(project.info?.targets.unit).toBe('chars');
  });

  it('target numbers commit on change; empty clears; non-positive shows an inline error and sends nothing', async () => {
    openSheet();
    const field = input('settings-project-target');
    expect(field.value).toBe('90000');
    for (const bad of ['0', '-5', '2.5']) {
      await fireEvent.change(field, { target: { value: bad } });
      expect(screen.getByTestId('settings-project-target-error').textContent).toContain('whole number above 0');
      expect(field.getAttribute('aria-invalid')).toBe('true');
    }
    expect(backend.callsOf('targets_set')).toEqual([]);

    await fireEvent.change(field, { target: { value: '120000' } });
    await settle();
    expect(screen.queryByTestId('settings-project-target-error')).toBeNull();
    expect(backend.callsOf('targets_set').at(-1)).toEqual({ targets: { project: 120000, session: 1000, unit: 'words' } });

    const session = input('settings-session-target');
    await fireEvent.change(session, { target: { value: '' } });
    await settle();
    expect(backend.callsOf('targets_set').at(-1)).toEqual({ targets: { project: 120000, session: null, unit: 'words' } });
    expect(project.info?.targets.session).toBeNull();
    expect(session.placeholder).toBe('No target');
  });

  it('keeps sibling and same-field drafts intact during in-flight saves, and lets Clear supersede a pending save', async () => {
    openSheet();
    const projectField = input('settings-project-target');
    const sessionField = input('settings-session-target');

    const pending: Array<{
      targets: { project: number | null; session: number | null; unit: 'words' | 'chars' };
      resolve: (info: NonNullable<typeof project.info>) => void;
    }> = [];
    vi.spyOn(ipc, 'targetsSet').mockImplementation(
      (targets) =>
        new Promise((resolve) => {
          pending.push({ targets, resolve });
        }),
    );

    await fireEvent.input(projectField, { target: { value: '125000' } });
    await fireEvent.change(projectField, { target: { value: '125000' } });
    await fireEvent.input(sessionField, { target: { value: '2500' } });
    await fireEvent.input(projectField, { target: { value: '130000' } });

    pending[0].resolve({ ...project.info!, targets: pending[0].targets });
    await settle();

    expect(sessionField.value).toBe('2500');
    expect(projectField.value).toBe('130000');

    await fireEvent.change(projectField, { target: { value: '130000' } });
    await settle();
    expect(pending).toHaveLength(2);
    const clearBtn = screen.getByTestId('settings-project-target-clear');
    await fireEvent.click(clearBtn);
    expect(projectField.value).toBe('');

    pending[1].resolve({ ...project.info!, targets: pending[1].targets });
    await settle();
    expect(projectField.value).toBe('');
    expect(pending).toHaveLength(3);
    expect(pending[2].targets).toEqual({ project: null, session: 1000, unit: 'words' });

    pending[2].resolve({ ...project.info!, targets: pending[2].targets });
    await settle();
    expect(projectField.value).toBe('');
    expect(project.info?.targets.project).toBeNull();
    expect(sessionField.value).toBe('2500');
  });

  it('without a project the target fields are disabled with a hint', async () => {
    project.info = null;
    openSheet();
    expect(input('settings-project-target').disabled).toBe(true);
    expect(input('settings-session-target').disabled).toBe(true);
    expect((screen.getByTestId('settings-unit') as HTMLFieldSetElement).disabled).toBe(true);
    expect(screen.getByTestId('settings-targets-hint').textContent).toBe('Open a project to set its targets.');
    expect(input('settings-show-targets').disabled).toBe(false);
    const reopen = input('settings-reopen-last');
    reopen.focus();
    await fireEvent.keyDown(reopen, { key: 'Tab' });
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Close settings' }));
  });
});

describe('settings sheet: pages (alpha.2)', () => {
  afterEach(() => {
    ui.settingsPage = 'general';
    settings.reopenLast = true;
  });
  const tabs = () => [...screen.getByTestId('settings-tabs').querySelectorAll<HTMLElement>('[role="tab"]')];
  const page = () => screen.getByTestId('settings-page').dataset.page;

  it('General, Sync, Help and About (the plain flavour has no AI page); a tab click shows its page', async () => {
    openSheet();
    expect(tabs().map((x) => x.textContent!.trim())).toEqual(['General', 'Sync', 'Help', 'About']);
    expect(page()).toBe('general');
    expect(screen.getByTestId('settings-writing')).toBeTruthy();
    expect(screen.queryByTestId('settings-about')).toBeNull();
    await fireEvent.click(screen.getByTestId('settings-tab-about'));
    expect(page()).toBe('about');
    expect(screen.getByTestId('settings-updates')).toBeTruthy();
    expect(screen.getByTestId('settings-about')).toBeTruthy();
    expect(screen.queryByTestId('settings-writing')).toBeNull();
    expect(screen.getByTestId('settings-tab-about').getAttribute('aria-selected')).toBe('true');
    const panel = screen.getByRole('tabpanel');
    expect(panel.getAttribute('aria-labelledby')).toBe(screen.getByTestId('settings-tab-about').id);
  });

  it('opens on the page asked for; an AI page asked for in the plain flavour shows General', async () => {
    ui.settingsPage = 'about';
    openSheet();
    expect(page()).toBe('about');
    ui.settingsPage = 'ai';
    flushSync();
    expect(page()).toBe('general');
  });

  it('a rejected AI chunk shows a load-error line and toasts once', async () => {
    vi.spyOn(aiHooks, 'settingsSection').mockReturnValue(Promise.reject(new Error('chunk gone')));
    const label = Object.getOwnPropertyDescriptor(aiHooks, 'settingsLabel')!;
    Object.defineProperty(aiHooks, 'settingsLabel', { ...label, value: 'AI' });
    const toasts = ui.toasts;
    try {
      ui.settingsPage = 'ai';
      openSheet();
      await vi.waitFor(() => expect(screen.getByTestId('settings-ai-error').textContent).toBe("This Settings page couldn't be loaded."));
      expect(ui.toasts.length).toBe(toasts.length + 1);
      expect(ui.toasts.at(-1)!.kind).toBe('error');
    } finally {
      Object.defineProperty(aiHooks, 'settingsLabel', label);
      ui.toasts = toasts;
    }
  });

  it('one Tab stop for the tabs; ←/→ move between pages and keep focus on the tabs', async () => {
    openSheet();
    expect(tabs().map((x) => x.tabIndex)).toEqual([0, -1, -1, -1]);
    const general = screen.getByTestId('settings-tab-general');
    general.focus();
    await fireEvent.keyDown(general, { key: 'ArrowRight' });
    expect(page()).toBe('sync');
    expect(document.activeElement).toBe(screen.getByTestId('settings-tab-sync'));
    expect(tabs().map((x) => x.tabIndex)).toEqual([-1, 0, -1, -1]);
    await fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' });
    expect(page()).toBe('help');
    expect(document.activeElement).toBe(screen.getByTestId('settings-tab-help'));
    expect(tabs().map((x) => x.tabIndex)).toEqual([-1, -1, 0, -1]);
    await fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' });
    expect(page()).toBe('about');
    await fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' });
    expect(page()).toBe('general');
    await fireEvent.keyDown(document.activeElement!, { key: 'End' });
    expect(page()).toBe('about');
    await fireEvent.keyDown(document.activeElement!, { key: 'Home' });
    expect(page()).toBe('general');
  });

  it('General › Starting Kalem: "Reopen the last project" is on by default and saved on this device', async () => {
    openSheet();
    const box = input('settings-reopen-last');
    expect(box.checked).toBe(true);
    await fireEvent.click(box);
    expect(settings.reopenLast).toBe(false);
  });

  it('the tab names follow the language', async () => {
    openSheet();
    setLocale('id');
    await tick();
    expect(tabs().map((x) => x.textContent!.trim())).toEqual(['Umum', 'Sync', 'Bantuan', 'Tentang']);
  });
});

describe('settings sheet: the Sync tab (Sync E4 commit P, D1.11)', () => {
  afterEach(() => {
    capabilities.reset();
    ui.settingsPage = 'general';
  });
  const tabs = () => [...screen.getByTestId('settings-tabs').querySelectorAll<HTMLElement>('[role="tab"]')];

  it('without the capability the Sync tab shows the coming-soon notice in EN and ID and makes zero sync IPC calls', async () => {
    const section = vi.spyOn(syncHooks, 'settingsSection');
    openSheet();
    expect(tabs().map((x) => x.textContent!.trim())).toEqual(['General', 'Sync', 'Help', 'About']);
    await fireEvent.click(screen.getByTestId('settings-tab-sync'));
    expect(screen.getByTestId('settings-page').dataset.page).toBe('sync');
    const soon = screen.getByTestId('settings-sync-coming-soon');
    expect(soon.querySelector('h3')!.textContent).toBe('Sync');
    expect(screen.getByTestId('settings-sync-soon-pill').textContent).toBe('Coming soon');
    expect(soon.textContent).toContain('Kalem Sync');
    expect(soon.textContent).toContain('Markdown and YAML');
    expect(soon.textContent).toContain('https://kalem.ink');
    expect(soon.querySelectorAll('a[href]')).toHaveLength(0);
    expect(screen.queryByTestId('settings-sync')).toBeNull();
    expect(section).toHaveBeenCalledTimes(1);
    expect(section).toHaveReturnedWith(null);
    expect(backend.calls.filter((c) => c.cmd.startsWith('sync_'))).toEqual([]);

    setLocale('id');
    await tick();
    expect(screen.getByTestId('settings-sync-soon-pill').textContent).toBe('Segera hadir');
    expect(soon.textContent).toContain('Di komputer');
    expect(soon.textContent).toContain('Markdown dan YAML');
    expect(soon.textContent).toContain('https://kalem.ink');
    expect(backend.calls.filter((c) => c.cmd.startsWith('sync_'))).toEqual([]);
  });

  it('keyboard Tab from the Sync tab reaches the coming-soon controls and wraps to Close; Help jump switches to Help', async () => {
    openSheet();
    const syncTab = screen.getByTestId('settings-tab-sync');
    await fireEvent.click(syncTab);
    const panel = screen.getByTestId('settings-page');
    expect(panel.tabIndex).toBe(-1);
    const copyBtn = screen.getByTestId('settings-sync-copy-url');
    const helpBtn = screen.getByTestId('settings-sync-help');
    helpBtn.focus();
    await fireEvent.keyDown(helpBtn, { key: 'Tab' });
    expect(document.activeElement).toBe(screen.getByTestId('settings-close'));
    await fireEvent.keyDown(screen.getByTestId('settings-close'), { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(helpBtn);
    expect(copyBtn.textContent?.trim()).toBe('https://kalem.ink');
    await fireEvent.click(helpBtn);
    await tick();
    expect(ui.settingsPage).toBe('help');
    expect(ui.helpQuery).toBe('backup');
  });

  it('with the capability the Sync tab shows the Sync frame', async ({ signal }) => {
    capabilities.sync = true;
    await syncHooks.settingsSection();
    signal.throwIfAborted();
    ui.settingsPage = 'sync';
    openSheet();
    expect(tabs().map((x) => x.textContent!.trim())).toEqual(['General', 'Sync', 'Help', 'About']);
    expect(screen.getByTestId('settings-page').dataset.page).toBe('sync');
    await vi.waitFor(() => expect(screen.getByTestId('settings-sync')).toBeTruthy());
    expect(screen.getByTestId('settings-sync').querySelector('h3')!.textContent).toBe('Sync');
    expect(screen.queryByTestId('settings-sync-coming-soon')).toBeNull();
  }, 15_000);

  it('a rejected Sync chunk shows a load-error line and toasts once', async () => {
    capabilities.sync = true;
    vi.spyOn(syncHooks, 'settingsSection').mockReturnValue(Promise.reject(new Error('chunk gone')));
    const toasts = ui.toasts;
    try {
      ui.settingsPage = 'sync';
      openSheet();
      await vi.waitFor(() => expect(screen.getByTestId('settings-sync-error').textContent).toBe("This Settings page couldn't be loaded."));
      expect(screen.getByTestId('settings-sync-retry')).toBeTruthy();
      expect(ui.toasts.length).toBe(toasts.length + 1);
      expect(ui.toasts.at(-1)!.kind).toBe('error');
      expect(screen.queryByTestId('settings-sync')).toBeNull();
      expect(screen.queryByTestId('settings-sync-coming-soon')).toBeNull();
    } finally {
      ui.toasts = toasts;
    }
  });
});

describe('settings sheet: Appearance › Theme (P2 #7, #9)', () => {
  const cards = () => [...document.querySelectorAll<HTMLElement>('[data-testid="theme-card"]')];
  const keydown = async (el: HTMLElement, key: string) => {
    await fireEvent.keyDown(el, { key });
    flushSync();
  };
  const theme = (id: string, extra: Record<string, unknown> = {}) =>
    JSON.stringify({ kalem_theme: 1, id, name: { en: id.toUpperCase(), id }, base: 'dark', author: 'Someone', ...extra });
  const listing = (files: { file: string; text: string }[]) => ({ dir: 'C:\\Users\\me\\AppData\\Roaming\\ink.kalem\\themes', files: files.map((f) => ({ ...f, bytes: f.text.length, error: null })) });

  it('follows the system by default: two pickers holding the Utsuwa pair, no grid', async () => {
    openSheet();
    await settle();
    expect(input('theme-follow').checked).toBe(true);
    expect(screen.queryByTestId('theme-grid')).toBeNull();
    expect(screen.getByTestId('theme-for-light').dataset.value).toBe('utsuwa-light');
    expect(screen.getByTestId('theme-for-dark').dataset.value).toBe('utsuwa-dark');
    expect(screen.getByTestId('settings-theme').textContent).toContain('When the system is light');
  });

  it('unticked: the five built-ins in order, one radio group with roving focus; the arrows choose at once', async () => {
    openSheet();
    await fireEvent.click(input('theme-follow'));
    flushSync();
    const grid = screen.getByTestId('theme-grid');
    expect(grid.getAttribute('role')).toBe('radiogroup');
    expect(cards().map((c) => c.dataset.themeId)).toEqual([...BUILTIN_THEME_IDS]);
    expect(cards().map((c) => [c.getAttribute('role'), c.dataset.base, c.dataset.source, c.dataset.state])[2]).toEqual(['radio', 'light', 'builtin', 'ok']);
    expect(cards().map((c) => c.tabIndex)).toEqual([0, -1, -1, -1, -1]);
    expect(cards()[0].getAttribute('aria-checked')).toBe('true');
    expect(cards()[2].textContent).toContain('Paper');
    const swatch = cards()[2].querySelector<HTMLElement>('[data-testid="theme-swatch"]')!;
    expect(swatch.style.getPropertyValue('--bg')).toBe(themes.find('paper')!.tokens.bg);

    cards()[0].focus();
    await keydown(cards()[0], 'ArrowRight');
    expect(settings.theme).toBe('utsuwa-light');
    expect(document.activeElement).toBe(cards()[1]);
    expect(document.documentElement.dataset.themeId).toBe('utsuwa-light');
    await keydown(cards()[1], 'End');
    expect(settings.theme).toBe('glass');
    expect(document.activeElement).toBe(cards()[4]);
    await keydown(cards()[4], 'ArrowDown');
    expect(settings.theme).toBe('utsuwa-dark');
    await keydown(cards()[0], 'ArrowUp');
    expect(settings.theme).toBe('glass');
    await keydown(cards()[4], 'Home');
    expect(settings.theme).toBe('utsuwa-dark');
    expect(cards().map((c) => c.tabIndex)).toEqual([0, -1, -1, -1, -1]);
  });

  it('Glass without a window material shows the quiet note', async () => {
    vi.spyOn(ipc, 'windowVibrancySet').mockImplementation(async (effect) => ({ applied: 'none', reason: effect === 'none' ? null : 'unsupported' }));
    openSheet();
    await fireEvent.click(input('theme-follow'));
    flushSync();
    expect(screen.queryByTestId('glass-note')).toBeNull();
    await fireEvent.click(cards()[4]);
    await settle();
    const note = screen.getByTestId('glass-note');
    expect(note.dataset.reason).toBe('unsupported');
    expect(note.textContent).toBe('Glass needs Windows 11 or macOS; here it shows solid.');
    await fireEvent.click(cards()[0]);
    await settle();
    expect(screen.queryByTestId('glass-note')).toBeNull();
  });

  it('community files: usable ones by name, notes on request, unusable ones say why and can\'t be chosen; remove', async () => {
    vi.spyOn(ipc, 'themesList').mockResolvedValue(
      listing([
        { file: 'broken.json', text: '{' },
        { file: 'moss.json', text: readFileSync(resolve(__dirname, '../../../../e2e/fixtures/themes/moss.json'), 'utf8') },
        { file: 'dusk.json', text: theme('dusk', { sparkle: 1, tokens: { shu: 'url(x)' } }) },
      ]),
    );
    const remove = vi.spyOn(themes, 'remove').mockResolvedValue();
    openSheet();
    await fireEvent.click(input('theme-follow'));
    await settle();
    expect(cards().map((c) => c.dataset.themeId ?? c.dataset.file)).toEqual([...BUILTIN_THEME_IDS, 'dusk', 'moss', 'broken.json']);
    expect(screen.getByTestId('theme-folder').textContent).toBe('Theme files live in C:\\Users\\me\\AppData\\Roaming\\ink.kalem\\themes');

    const cell = (card: HTMLElement) => card.closest<HTMLElement>('[data-testid="theme-cell"]')!;
    expect(cards().some((c) => c.querySelector('button'))).toBe(false);
    const dusk = cards()[5];
    expect([dusk.dataset.source, dusk.dataset.state]).toEqual(['community', 'notes']);
    const toggle = cell(dusk).querySelector<HTMLElement>('[data-testid="theme-card-notes"]')!;
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    await fireEvent.click(toggle);
    flushSync();
    expect(settings.theme).toBe('utsuwa-dark');
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    const notes = [...cell(dusk).querySelectorAll<HTMLElement>('[data-testid="theme-note"]')];
    const got = notes.map((n) => [n.dataset.code, n.dataset.key ?? null]);
    expect(got[0]).toEqual(['unknown_key', 'sparkle']);
    expect(got.slice(1).sort()).toEqual([['bad_value', 'shu'], ...REQUIRED_MISSING].sort());
    expect(toggle.textContent).toBe(`Notes (${got.length})`);
    expect(notes[0].textContent).toBe('“sparkle” isn\'t a theme setting; ignored');

    const broken = cards()[7];
    expect([broken.dataset.state, broken.getAttribute('aria-disabled'), broken.tabIndex]).toEqual(['unusable', 'true', -1]);
    expect(broken.textContent).toContain("Can't use this file: Not a JSON file");
    await fireEvent.click(broken);
    expect(settings.theme).toBe('utsuwa-dark');

    const moss = cards()[6];
    expect(cell(moss).querySelector('[data-testid="theme-card-notes"]')).toBeNull();
    const x = cell(moss).querySelector<HTMLElement>('[data-testid="theme-card-remove"]')!;
    expect(x.getAttribute('aria-label')).toBe('Remove Moss');
    await fireEvent.click(x);
    expect(remove).not.toHaveBeenCalled();
    expect(ui.confirm?.items.map((i) => i.detail)).toEqual(['moss.json']);
    await ui.confirm!.run();
    expect(remove).toHaveBeenCalledWith('moss.json');
    expect(settings.theme).toBe('utsuwa-dark');
    expect(cell(cards()[0]).querySelector('[data-testid="theme-card-remove"]')).toBeNull();

    const why = document.getElementById(broken.getAttribute('aria-describedby')!)!;
    expect(why.textContent).toContain('Not a JSON file');
    const by = moss.getAttribute('aria-describedby');
    expect(by && document.getElementById(by)?.textContent).toMatch(/^by /);
  });

  it('following the system, the community files are still listed with notes, reasons and Remove (ux-2)', async () => {
    vi.spyOn(ipc, 'themesList').mockResolvedValue(
      listing([
        { file: 'broken.json', text: '{' },
        { file: 'dusk.json', text: theme('dusk', { sparkle: 1 }) },
      ]),
    );
    openSheet();
    await settle();
    expect(input('theme-follow').checked).toBe(true);
    expect(screen.queryByTestId('theme-grid')).toBeNull();
    const files = screen.getByTestId('theme-files');
    const listed = [...files.querySelectorAll<HTMLElement>('[data-testid="theme-card"]')];
    expect(listed.map((c) => c.dataset.themeId ?? c.dataset.file)).toEqual(['dusk', 'broken.json']);
    expect(listed.map((c) => [c.getAttribute('role'), c.getAttribute('aria-checked'), c.tabIndex])).toEqual([
      ['group', null, -1],
      ['group', null, -1],
    ]);
    expect(listed[1].textContent).toContain("Can't use this file: Not a JSON file");
    expect(files.querySelectorAll('[data-testid="theme-card-remove"]')).toHaveLength(2);
    expect(files.querySelector('[data-testid="theme-card-notes"]')?.textContent).toMatch(/^Notes \(/);
  });

  it('a chosen theme that is gone: the system\'s Utsuwa, and Settings says so', async () => {
    vi.spyOn(ipc, 'themesList').mockResolvedValue(listing([]));
    settings.set('theme', 'moss');
    openSheet();
    await settle();
    expect(screen.getByTestId('theme-missing').textContent).toBe('“moss” isn\'t available any more; using Utsuwa Dark.');
    expect(document.documentElement.dataset.themeId).toBe('utsuwa-dark');
  });

  it('Add theme… goes through the store', async () => {
    const add = vi.spyOn(themes, 'add').mockResolvedValue();
    openSheet();
    await fireEvent.click(screen.getByTestId('theme-add'));
    expect(add).toHaveBeenCalledTimes(1);
  });
});

const REQUIRED_MISSING = ['bg', 'bg-rail', 'bg-drawer', 'bg-raise', 'bg-hover', 'line', 'line-soft', 'ink', 'ink-2', 'ink-3', 'ink-dim', 'akari', 'kaki', 'koke', 'ai', 'fuji', 'kuchiba', 'nezumi'].map(
  (k) => ['missing', k],
);
