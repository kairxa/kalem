import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { emit } from '@tauri-apps/api/event';
import { clearMocks } from '@tauri-apps/api/mocks';
import { setLocale } from '../../i18n';
import { IMPORT_REFUSALS } from '../../importRefusals';
import { TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { importer } from '../../stores/import.svelte';
import { project } from '../../stores/project.svelte';
import ImportSheet from './ImportSheet.svelte';

let backend: TestBackend;
const settle = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
  await tick();
};

beforeEach(() => {
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  importer.reset();
});
afterEach(() => {
  cleanup();
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
  setLocale('en');
});

function open() {
  const onclose = vi.fn();
  render(ImportSheet, { open: true, onclose });
  flushSync();
  return onclose;
}

describe('ImportSheet', () => {
  it('kinds with descriptions, Scrivener first and checked; Choose… fills the path and the title; Run waits for both', async () => {
    open();
    const sheet = screen.getByTestId('import-sheet');
    expect(sheet.getAttribute('role')).toBe('dialog');
    const kinds = [...screen.getByTestId('import-kind').querySelectorAll<HTMLInputElement>('input[type="radio"]')];
    expect(kinds.map((k) => [k.value, k.checked])).toEqual([
      ['scrivener', true],
      ['markdown', false],
      ['docx', false],
    ]);
    expect(document.getElementById(kinds[1].getAttribute('aria-describedby')!)?.textContent).toBe('A folder of .md files, such as an Obsidian vault.');
    expect(document.activeElement).toBe(kinds[0]);
    const run = screen.getByTestId('import-run') as HTMLButtonElement;
    expect(run.disabled).toBe(true);
    backend.openAnswers.push('/mock/sources/Bintang.scriv');
    await fireEvent.click(screen.getByTestId('import-choose'));
    await settle();
    expect(screen.getByTestId('import-source-path').textContent).toBe('/mock/sources/Bintang.scriv');
    expect((screen.getByTestId('import-title') as HTMLInputElement).value).toBe('Bintang');
    expect(run.disabled).toBe(false);
    await fireEvent.input(screen.getByTestId('import-title'), { target: { value: '  ' } });
    expect(run.disabled).toBe(true);
  });

  it('the report: the counts exactly, each issue under its kind; Done closes', async () => {
    const onclose = open();
    backend.openAnswers.push('/mock/sources/Bintang.scriv', '/home/me');
    backend.importReport = {
      saved_to: '.kalem/import-report.md',
      title: 'Bintang',
      docs: 7,
      folders: 5,
      images: 1,
      trashed: 1,
      research_files: 1,
      collections: 0,
      custom_fields: 0,
      snapshots: 0,
      issues: [
        { kind: 'unsupported', item: 'custom_metadata', detail: null },
        { kind: 'unsupported', item: 'a_future_feature', detail: null },
        { kind: 'text_with_children', item: 'Arrival', detail: 'made a folder' },
      ],
    };
    await fireEvent.click(screen.getByTestId('import-choose'));
    await settle();
    await fireEvent.click(screen.getByTestId('import-run'));
    await vi.waitFor(() => expect(screen.queryByTestId('import-report')).not.toBeNull());
    expect(screen.getByTestId('import-report-counts').textContent).toBe('7 scenes · 5 folders · 1 image · 1 in the trash');
    const issues = screen.getAllByTestId('import-issue');
    expect(issues.map((i) => i.dataset.kind)).toEqual(['text_with_children', 'unsupported', 'unsupported']);
    expect(issues[0].closest('.issue-group')?.querySelector('h4')?.textContent).toBe('Text with sub-items, made into a folder');
    expect(issues.slice(1).map((i) => i.querySelector('.item')?.textContent)).toEqual(['Custom metadata', 'a_future_feature']);
    setLocale('id');
    await tick();
    expect(screen.getAllByTestId('import-issue')[1].querySelector('.item')?.textContent).toBe('Metadata khusus');
    setLocale('en');
    await fireEvent.click(screen.getByTestId('import-done'));
    expect(onclose).toHaveBeenCalled();
  });

  it('a failure is an alert in words; Esc closes while idle', async () => {
    const onclose = open();
    backend.openAnswers.push('/mock/sources/Hujan', '/home/me');
    backend.m5bFail.set('import_project', { kind: 'already_exists', message: '/home/me/Hujan' });
    await fireEvent.click(screen.getByTestId('import-choose'));
    await settle();
    await fireEvent.click(screen.getByTestId('import-run'));
    await vi.waitFor(() => expect(screen.queryByTestId('import-error')).not.toBeNull());
    const error = screen.getByTestId('import-error');
    expect(error.getAttribute('role')).toBe('alert');
    expect(error.textContent).toContain('A folder with that name is already there');
    expect(error.closest('.field-error')?.textContent).toContain('Change the title, or pick another folder when Kalem asks where to save it.');
    expect((screen.getByTestId('import-run') as HTMLButtonElement).disabled).toBe(false);
    await fireEvent.keyDown(screen.getByTestId('import-sheet'), { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
  });

  it('routes nested destination refusals to the footer and keeps source refusals inline beside Choose…', async () => {
    open();
    backend.openAnswers.push('/mock/sources/Bintang.scriv', '/mock/sources/Bintang.scriv');
    backend.m5bFail.set('import_project', { kind: 'invalid', message: IMPORT_REFUSALS.nested });
    await fireEvent.click(screen.getByTestId('import-choose'));
    await settle();
    await fireEvent.click(screen.getByTestId('import-run'));
    await vi.waitFor(() => expect(screen.queryByTestId('import-error')).not.toBeNull());
    const nestedErr = screen.getByTestId('import-error');
    expect(nestedErr.getAttribute('role')).toBe('alert');
    expect(nestedErr.closest('footer')).not.toBeNull();
    expect(nestedErr.closest('.field-error')).toBeNull();
    expect(nestedErr.textContent).toBe("The new project can't go inside the source, or the source inside it.");
    expect(nestedErr.closest('footer')?.textContent).toContain('Choose a destination folder outside the source.');

    backend.openAnswers.push('/home/me');
    backend.m5bFail.set('import_project', { kind: 'invalid', message: IMPORT_REFUSALS.not_scrivener });
    await fireEvent.click(screen.getByTestId('import-run'));
    await vi.waitFor(() => expect(screen.getByTestId('import-error').closest('.field-error')).not.toBeNull());
    expect(screen.getByTestId('import-error').closest('footer')).toBeNull();
  });

  it('while it runs: the progress bar, Run and close locked, Esc ignored', async () => {
    const onclose = open();
    backend.openAnswers.push('/mock/sources/Hujan', '/home/me');
    let release!: () => void;
    backend.importGate = new Promise((r) => (release = r));
    await fireEvent.click(screen.getByTestId('import-choose'));
    await settle();
    await fireEvent.click(screen.getByTestId('import-kind').querySelector('input[value="markdown"]')!);
    await fireEvent.click(screen.getByTestId('import-run'));
    await vi.waitFor(() => expect(screen.getByTestId('import-progress').getAttribute('aria-valuenow')).toBe('7'));
    const bar = screen.getByTestId('import-progress');
    expect(bar.getAttribute('role')).toBe('progressbar');
    expect(bar.getAttribute('aria-valuemax')).toBe('7');
    expect(bar.textContent).toContain('Reading 7 of 7…');
    expect((screen.getByTestId('import-run') as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByTestId('import-close') as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.keyDown(screen.getByTestId('import-sheet'), { key: 'Escape' });
    expect(onclose).not.toHaveBeenCalled();
    release();
    await vi.waitFor(() => expect(screen.queryByTestId('import-report')).not.toBeNull());
  });

  it('Indonesian', async () => {
    setLocale('id');
    open();
    expect(screen.getByTestId('import-sheet').textContent).toContain('Proyek Scrivener 3');
    expect(screen.getByTestId('import-run').textContent).toBe('Impor…');
  });

  it('keeps focus inside the sheet while import runs and omits aria-valuenow/valuemax during indeterminate writing', async () => {
    open();
    const sheet = screen.getByTestId('import-sheet');
    const outside = document.createElement('button');
    document.body.append(outside);
    backend.openAnswers.push('/mock/sources/Hujan', '/home/me');
    let release!: () => void;
    backend.importGate = new Promise((r) => (release = r));
    await fireEvent.click(screen.getByTestId('import-choose'));
    await settle();
    await fireEvent.click(screen.getByTestId('import-kind').querySelector('input[value="markdown"]')!);
    const run = screen.getByTestId('import-run') as HTMLButtonElement;
    run.focus();
    try {
      await fireEvent.click(run);
      await vi.waitFor(() => expect(importer.running).toBe(true));
      await vi.waitFor(() => expect(document.activeElement).toBe(sheet));

      const tab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
      sheet.dispatchEvent(tab);
      expect(tab.defaultPrevented).toBe(true);
      expect(document.activeElement).toBe(sheet);

      outside.focus();
      const winTab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
      window.dispatchEvent(winTab);
      expect(winTab.defaultPrevented).toBe(true);
      expect(document.activeElement).toBe(sheet);

      await emit('kalem://import-progress', { job: 1, stage: 'writing', done: 7, total: 7 });
      await settle();
      const bar = screen.getByTestId('import-progress');
      expect(bar.hasAttribute('aria-valuenow')).toBe(false);
      expect(bar.hasAttribute('aria-valuemax')).toBe(false);
    } finally {
      release();
      outside.remove();
    }
    await vi.waitFor(() => expect(screen.queryByTestId('import-report')).not.toBeNull());
  });

  it('clears title aria-invalid and error immediately when the writer edits the title', async () => {
    open();
    backend.openAnswers.push('/mock/sources/Hujan', '/home/me');
    backend.m5bFail.set('import_project', { kind: 'already_exists', message: '/home/me/Hujan' });
    await fireEvent.click(screen.getByTestId('import-choose'));
    await settle();
    await fireEvent.click(screen.getByTestId('import-run'));
    await vi.waitFor(() => expect(screen.queryByTestId('import-error')).not.toBeNull());
    const titleInput = screen.getByTestId('import-title') as HTMLInputElement;
    expect(titleInput.getAttribute('aria-invalid')).toBe('true');

    await fireEvent.input(titleInput, { target: { value: 'Hujan 2' } });
    await settle();
    expect(titleInput.hasAttribute('aria-invalid')).toBe(false);
    expect(screen.queryByTestId('import-error')).toBeNull();
  });
});
