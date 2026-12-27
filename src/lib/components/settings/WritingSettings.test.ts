import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { setLocale } from '../../i18n';
import { ipc } from '../../ipc';
import { resetTypographyState } from '../../editor/typography';
import { editorMode } from '../../editor/setup';
import { DEFAULT_SETTINGS, settings, TYPOGRAPHY_DEFAULTS } from '../../stores/settings.svelte';
import WritingSettings from './WritingSettings.svelte';

const FONTS = [
  { family: 'Bitstream Charter', monospace: false },
  { family: 'DejaVu Sans', monospace: false },
  { family: 'DejaVu Sans Mono', monospace: true },
];
let fontsList: ReturnType<typeof vi.spyOn>;

const options = () => screen.getAllByTestId('settings-font-option');
const option = (font: string) => options().find((o) => o.dataset.font === font)!;
const root = () => document.documentElement.style;
const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
  await tick();
};

beforeEach(() => {
  resetTypographyState();
  fontsList = vi.spyOn(ipc, 'fontsList').mockResolvedValue(FONTS);
  vi.spyOn(ipc, 'importedFontsList').mockResolvedValue([]);
});

afterEach(() => {
  for (const key of Object.keys(TYPOGRAPHY_DEFAULTS) as (keyof typeof TYPOGRAPHY_DEFAULTS)[]) {
    (settings as unknown as Record<string, unknown>)[key] = TYPOGRAPHY_DEFAULTS[key];
  }
  editorMode.paragraphs = 'book';
  document.documentElement.removeAttribute('style');
  setLocale('en');
  vi.restoreAllMocks();
});

describe('font picker', () => {
  const button = () => screen.getByTestId('settings-font-button');
  const search = () => screen.getByTestId('settings-font-search') as HTMLInputElement;
  const popup = () => screen.queryByTestId('settings-font-popup');
  const openList = async () => {
    await fireEvent.click(button());
    await tick();
  };

  it('the button shows the chosen face; the list has the bundled faces first, then the installed ones (loaded on show)', async () => {
    let release = () => {};
    fontsList.mockImplementation(() => new Promise((resolve) => (release = () => resolve(FONTS))));
    render(WritingSettings);
    expect(fontsList).toHaveBeenCalledTimes(1);
    expect(screen.queryAllByTestId('settings-font-option')).toHaveLength(0);
    expect(button().textContent).toContain('Literata (default)');
    expect(button().getAttribute('aria-expanded')).toBe('false');
    expect(screen.getByTestId('settings-font-preview').style.fontFamily).toBe('var(--serif)');
    await openList();
    expect(button().getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByTestId('settings-font-status').textContent).toBe('Looking for installed fonts…');
    release();
    await settle();
    expect(options().map((o) => o.dataset.font)).toEqual([
      'literata',
      'plex-sans',
      'plex-mono',
      'atkinson',
      'system:Bitstream Charter',
      'system:DejaVu Sans',
      'system:DejaVu Sans Mono',
    ]);
    expect(option('literata').textContent).toContain('Literata (default)');
    expect(option('literata').getAttribute('aria-selected')).toBe('true');
    expect((option('plex-mono').querySelector('.face') as HTMLElement).style.fontFamily).toContain('IBM Plex Mono');
    expect((option('system:DejaVu Sans').querySelector('.face') as HTMLElement).style.fontFamily).toContain('"DejaVu Sans"');
    expect(option('system:DejaVu Sans Mono').textContent).toContain('Monospace');
    expect(option('system:DejaVu Sans').textContent).not.toContain('Monospace');
  });

  it('lists imported fonts without scanning their bytes and removes only the selected copy', async () => {
    const id = 'a'.repeat(64);
    vi.mocked(ipc.importedFontsList).mockResolvedValue([{ id, family: 'Test face' }]);
    const read = vi.spyOn(ipc, 'fontRead').mockRejectedValue(new Error('missing'));
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    const remove = vi.spyOn(ipc, 'fontRemove').mockResolvedValue(undefined);
    render(WritingSettings);
    await settle();
    await openList();
    expect(option(`custom:${id}`).textContent).toContain('Test face');
    expect(read).not.toHaveBeenCalled();
    await fireEvent.click(option(`custom:${id}`));
    expect(settings.editorFont).toBe(`custom:${id}`);
    await vi.waitFor(() => expect(read).toHaveBeenCalledWith(id));
    await vi.waitFor(() =>
     expect(screen.getByTestId('settings-font-missing')).toBeTruthy()
    );
    vi.mocked(ipc.importedFontsList).mockResolvedValue([]);
    await fireEvent.click(screen.getByTestId('settings-font-remove'));
    await vi.waitFor(() => expect(settings.editorFont).toBe('literata'));
    expect(remove).toHaveBeenCalledWith(id);
  });

  it('a click chooses, applies live and closes; in the search box the arrows move, Enter chooses, Esc closes the list only', async () => {
    render(WritingSettings);
    await settle();
    await openList();
    await fireEvent.click(option('plex-sans'));
    expect(settings.editorFont).toBe('plex-sans');
    expect(root().getPropertyValue('--prose-font')).toMatch(/^'IBM Plex Sans'/);
    expect(popup()).toBeNull();
    expect(button().dataset.font).toBe('plex-sans');
    expect(document.activeElement).toBe(button());

    await openList();
    expect(search().getAttribute('aria-activedescendant')).toBe(option('plex-sans').id);
    await fireEvent.keyDown(search(), { key: 'ArrowDown' });
    expect(search().getAttribute('aria-activedescendant')).toBe(option('plex-mono').id);
    expect(settings.editorFont).toBe('plex-sans');
    await fireEvent.keyDown(search(), { key: 'Enter' });
    expect(settings.editorFont).toBe('plex-mono');
    expect(popup()).toBeNull();
    expect(document.activeElement).toBe(button());

    await openList();
    const esc = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    search().dispatchEvent(esc);
    await tick();
    expect(esc.defaultPrevented).toBe(true);
    expect(popup()).toBeNull();
    expect(settings.editorFont).toBe('plex-mono');

    await fireEvent.keyDown(button(), { key: 'ArrowDown' });
    await tick();
    expect(popup()).not.toBeNull();
    await fireEvent.click(option('system:DejaVu Sans'));
    expect(settings.editorFont).toBe('system:DejaVu Sans');
    expect(root().getPropertyValue('--prose-font')).toBe('"DejaVu Sans", var(--serif)');
  });

  it('the search filters every face, bundled and installed; the first match is active', async () => {
    render(WritingSettings);
    await settle();
    await openList();
    await fireEvent.input(search(), { target: { value: 'mono' } });
    expect(options().map((o) => o.dataset.font)).toEqual(['plex-mono', 'system:DejaVu Sans Mono']);
    expect(search().getAttribute('aria-activedescendant')).toBe(option('plex-mono').id);
    await fireEvent.input(search(), { target: { value: 'zzz' } });
    expect(screen.queryAllByTestId('settings-font-option')).toHaveLength(0);
    expect(screen.getByTestId('settings-font-status').textContent).toBe('No font matches.');
  });

  it('a saved system font that is not installed shows the note and keeps the setting', async () => {
    settings.set('editorFont', 'system:Nope Sans');
    render(WritingSettings);
    await settle();
    expect(screen.getByTestId('settings-font-missing').textContent).toBe("Nope Sans isn't installed on this device, so Literata is shown.");
    expect(settings.editorFont).toBe('system:Nope Sans');
    expect(root().getPropertyValue('--prose-font')).toBe('var(--serif)');
    expect(button().textContent).toContain('Nope Sans');
    await openList();
    expect(options().some((o) => o.getAttribute('aria-selected') === 'true')).toBe(false);
    await fireEvent.click(option('atkinson'));
    expect(screen.queryByTestId('settings-font-missing')).toBeNull();
    expect(fontsList).toHaveBeenCalledTimes(1);
  });
});

describe('sliders, paragraphs and reset', () => {
  const slider = (id: string) => screen.getByTestId(id) as HTMLInputElement;

  it('the sliders carry the ranges and steps, show their value and apply live', async () => {
    render(WritingSettings);
    expect([slider('settings-text-size').min, slider('settings-text-size').max, slider('settings-text-size').step]).toEqual(['14', '26', '1']);
    expect([slider('settings-line-spacing').min, slider('settings-line-spacing').max, slider('settings-line-spacing').step]).toEqual(['1.3', '2.1', '0.02']);
    expect([slider('settings-column-width').min, slider('settings-column-width').max, slider('settings-column-width').step]).toEqual(['520', '900', '10']);
    expect(screen.getByTestId('settings-text-size-value').textContent).toBe('18 px');
    expect(screen.getByTestId('settings-line-spacing-value').textContent).toBe('1.66');

    await fireEvent.input(slider('settings-text-size'), { target: { value: '21' } });
    expect(settings.editorSize).toBe(21);
    expect(root().getPropertyValue('--prose-size')).toBe('21px');
    expect(root().getPropertyValue('--focus-prose-size')).toBe('23px');
    expect(screen.getByTestId('settings-text-size-value').textContent).toBe('21 px');

    await fireEvent.input(slider('settings-line-spacing'), { target: { value: '1.8' } });
    expect(settings.editorLeading).toBe(1.8);
    expect(root().getPropertyValue('--prose-leading')).toBe('1.8');

    await fireEvent.input(slider('settings-column-width'), { target: { value: '760' } });
    expect(settings.editorWidth).toBe(760);
    expect(root().getPropertyValue('--text-w')).toBe('760px');
    expect(root().getPropertyValue('--focus-w')).toBe('720px');
    expect(slider('settings-column-width').getAttribute('aria-valuetext')).toBe('760 px');
  });

  it('shows line spacing in the UI language', () => {
    setLocale('id');
    render(WritingSettings);
    flushSync();
    expect(screen.getByTestId('settings-line-spacing-value').textContent).toBe('1,66');
    expect(screen.getByTestId('settings-text-size-value').textContent).toBe('18 px');
  });

  it('the paragraph style switches the editor mode; reset puts every default back', async () => {
    render(WritingSettings);
    const radio = (v: string) => screen.getByTestId('settings-paragraph-style').querySelector<HTMLInputElement>(`input[value="${v}"]`)!;
    expect(radio('book').checked).toBe(true);
    await fireEvent.click(radio('spaced'));
    expect(settings.paragraphStyle).toBe('spaced');
    expect(editorMode.paragraphs).toBe('spaced');

    settings.set('editorFont', 'plex-mono');
    settings.set('editorSize', 24);
    await fireEvent.click(screen.getByTestId('settings-typography-reset'));
    expect(settings.typography).toEqual(TYPOGRAPHY_DEFAULTS);
    expect(editorMode.paragraphs).toBe('book');
    expect(root().getPropertyValue('--prose-font')).toBe('var(--serif)');
    expect(root().getPropertyValue('--prose-size')).toBe('18px');
    expect(radio('book').checked).toBe(true);
  });

  it('reset typography offers in-sheet Undo, restores all five fields, and clears Undo on subsequent edit', async () => {
    settings.set('editorFont', 'plex-sans');
    settings.set('editorSize', 22);
    settings.set('editorLeading', 1.9);
    settings.set('editorWidth', 760);
    settings.set('paragraphStyle', 'spaced');
    render(WritingSettings);
    const reset = screen.getByTestId('settings-typography-reset');
    expect(reset.getAttribute('aria-disabled')).toBe('false');
    await fireEvent.click(reset);
    await tick();
    expect(reset.getAttribute('aria-disabled')).toBe('true');
    const undo = screen.getByTestId('settings-typography-undo');
    expect(document.activeElement).toBe(undo);
    await fireEvent.click(undo);
    await tick();
    expect(settings.editorFont).toBe('plex-sans');
    expect(settings.editorSize).toBe(22);
    expect(settings.editorLeading).toBe(1.9);
    expect(settings.editorWidth).toBe(760);
    expect(settings.paragraphStyle).toBe('spaced');
    expect(screen.queryByTestId('settings-typography-undo')).toBeNull();

    await fireEvent.click(reset);
    await tick();
    expect(screen.getByTestId('settings-typography-undo')).toBeTruthy();
    settings.set('editorSize', 20);
    await tick();
    expect(screen.queryByTestId('settings-typography-undo')).toBeNull();
  });
});

describe('formatting marks (M5a #3)', () => {
  afterEach(() => {
    settings.set('formattingMarks', 'never');
  });

  it('two radios, never first and checked by default; Show marks where I’m editing applies at once (#20)', async () => {
    expect(DEFAULT_SETTINGS.formattingMarks).toBe('never');
    expect(settings.formattingMarks).toBe('never');
    render(WritingSettings);
    const group = screen.getByTestId('settings-formatting-marks');
    const radios = [...group.querySelectorAll<HTMLInputElement>('input[type="radio"]')];
    expect(radios.map((r) => r.value)).toEqual(['never', 'active-line']);
    expect(radios[0].checked).toBe(true);
    expect(radios[1].checked).toBe(false);
    expect(group.textContent).toContain("Show marks where I'm editing");
    await fireEvent.click(radios[1]);
    flushSync();
    expect(settings.formattingMarks).toBe('active-line');
    expect(editorMode.marks).toBe('active-line');
    expect(radios[1].checked).toBe(true);
    expect(radios[0].checked).toBe(false);
  });
});
