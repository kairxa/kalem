import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { clearMocks } from '@tauri-apps/api/mocks';
import { setLocale } from '../../i18n';
import type { BinderNode, CompileScope } from '../../ipc';
import { registerCompileCheck } from '../../editor/extensions';
import { TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { collections } from '../../stores/collections.svelte';
import { compile } from '../../stores/compile.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { ui } from '../../stores/ui.svelte';
import { sheetTabbables } from '../ui/sheet';
import CompileSheet from './CompileSheet.svelte';

const offs: (() => void)[] = [];
let backend: TestBackend;

beforeEach(async () => {
  backend = new TestBackend().install();
  ui.reset();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  cleanup();
  for (const off of offs.splice(0)) off();
  compile.reset();
  collections.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  ui.reset();
  clearMocks();
  setLocale('en');
});

describe('compile checks in the Compile sheet', () => {
  it('a check’s warnings show above Compile…, asked with the scope', async () => {
    const asked: CompileScope[] = [];
    offs.push(
      registerCompileCheck(async (scope) => {
        asked.push(scope);
        return ['2 fake things not reviewed'];
      }),
    );
    render(CompileSheet, { props: { open: true, onclose: () => {} } });
    await waitFor(() => expect(screen.getByTestId('compile-warning').textContent).toBe('2 fake things not reviewed'));
    expect(asked.at(-1)).toEqual({ kind: 'manuscript' });
  });

  it('no check, or a check with nothing to say: no warning', async () => {
    render(CompileSheet, { props: { open: true, onclose: () => {} } });
    await waitFor(() => expect(screen.getByTestId('compile-run')).toBeTruthy());
    offs.push(registerCompileCheck(async () => []));
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByTestId('compile-warning')).toBeNull();
  });

  it('reopening while writing preserves job summary & progress and omits aria-valuenow on indeterminate bar', async () => {
    let release!: () => void;
    backend.compileGate = new Promise((r) => (release = r));
    const view = render(CompileSheet, { props: { open: true, onclose: () => {} } });
    await waitFor(() => expect((screen.getByTestId('compile-run') as HTMLButtonElement).disabled).toBe(false));
    await fireEvent.click(screen.getByTestId('compile-run'));
    await waitFor(() => expect(compile.progress?.done).toBe(4));
    await emit('kalem://compile-progress', { job: 1, stage: 'writing', done: 4, total: 4 });
    await waitFor(() => expect(screen.getByTestId('compile-progress').textContent).toContain('Writing the file'));
    expect(screen.getByTestId('compile-progress').hasAttribute('aria-valuenow')).toBe(false);
    expect(screen.getByTestId('compile-job-meta').textContent).toBe('PDF · Whole manuscript');

    await view.rerender({ open: false, onclose: () => {} });
    await view.rerender({ open: true, onclose: () => {} });
    await waitFor(() => expect(screen.getByTestId('compile-progress').textContent).toContain('Writing the file'));
    expect(screen.getByTestId('compile-job-meta').textContent).toBe('PDF · Whole manuscript');
    expect(screen.getByTestId('compile-progress').hasAttribute('aria-valuenow')).toBe(false);
    expect((screen.getByTestId('compile-run') as HTMLButtonElement).disabled).toBe(true);

    release();
    await waitFor(() => expect(compile.running).toBe(false));
  });

  it('reopening after removing the active export collection keeps the original collection label in footer and scope control', async () => {
    const firstDoc = (function walk(n: BinderNode): string {
      for (const c of n.children) {
        if (c.kind === 'doc') return c.id;
        const hit = walk(c);
        if (hit) return hit;
      }
      return '';
    })(binder.tree!.manuscript);
    const colId = await collections.save({ id: '', name: 'Act One', kind: 'manual', color: 'fuji', items: [firstDoc], query: null });
    expect(colId).toBeTruthy();
    await backend.editCompile((cfg) => {
      cfg.presets.find((p) => p.format === 'pdf')!.scope = { kind: 'collection', id: colId! };
      cfg.last = 'pdf';
    });
    const asked: CompileScope[] = [];
    offs.push(
      registerCompileCheck(async (scope) => {
        asked.push(scope);
        if (scope.kind === 'collection' && !collections.find(scope.id)) throw new Error('NotFound');
        return scope.kind === 'manuscript' ? ['fallback checked'] : [];
      }),
    );
    let release!: () => void;
    backend.compileGate = new Promise((r) => (release = r));
    const view = render(CompileSheet, { props: { open: true, onclose: () => {} } });
    await waitFor(() => expect((screen.getByTestId('compile-run') as HTMLButtonElement).disabled).toBe(false));
    expect(screen.getByTestId('compile-scope').textContent).toContain('Act One');

    try {
      await fireEvent.click(screen.getByTestId('compile-run'));
      await waitFor(() => expect(compile.running).toBe(true));
      await emit('kalem://compile-progress', { job: 1, stage: 'writing', done: 1, total: 1 });
      await waitFor(() => expect(screen.getByTestId('compile-job-meta').textContent).toBe('PDF · Act One'));

      const askedBeforeReopen = asked.length;
      await view.rerender({ open: false, onclose: () => {} });
      await collections.remove(colId!);
      await view.rerender({ open: true, onclose: () => {} });

      await waitFor(() => expect(screen.getByTestId('compile-scope').textContent).toContain('Act One'));
      expect((screen.getByTestId('compile-scope') as HTMLButtonElement).disabled).toBe(true);
      expect(screen.getByTestId('compile-job-meta').textContent).toBe('PDF · Act One');
      expect(screen.queryByTestId('compile-scope-gone')).toBeNull();
      expect(asked.slice(askedBeforeReopen)).toEqual([]);
    } finally {
      release();
    }
    await waitFor(() => expect(compile.running).toBe(false));
    await waitFor(() => expect(screen.getByTestId('compile-scope').textContent).toContain('Whole manuscript'));
    expect(screen.getByTestId('compile-scope-gone')).toBeTruthy();
    await waitFor(() => expect(screen.getByTestId('compile-warning').textContent).toBe('fallback checked'));
  });

  it('names the Libertinus Serif fallback below Font when a PDF preset picks an uninstalled font', async () => {
    await backend.editCompile((cfg) => {
      cfg.presets.find((p) => p.format === 'pdf')!.font = 'EB Garamond';
      cfg.last = 'pdf';
    });
    render(CompileSheet, { props: { open: true, onclose: () => {} } });
    await waitFor(() =>
      expect(screen.getByTestId('compile-font-fallback').textContent).toBe(
        "EB Garamond isn't installed, so the PDF will use Libertinus Serif.",
      ),
    );
    setLocale('id');
    await waitFor(() =>
      expect(screen.getByTestId('compile-font-fallback').textContent).toBe(
        'EB Garamond tidak terpasang, sehingga PDF akan menggunakan Libertinus Serif.',
      ),
    );
  });

  it('keeps keyboard focus inside the sheet when a compile starts and traps Tab', async () => {
    let release!: () => void;
    backend.compileGate = new Promise((r) => (release = r));
    const outside = document.createElement('button');
    document.body.append(outside);
    render(CompileSheet, { props: { open: true, onclose: () => {} } });
    const run = screen.getByTestId('compile-run') as HTMLButtonElement;
    const closeBtn = screen.getByTestId('compile-close') as HTMLButtonElement;
    const sheet = screen.getByTestId('compile-sheet');
    await waitFor(() => expect(run.disabled).toBe(false));

    run.focus();
    try {
      await fireEvent.click(run);
      await waitFor(() => expect(compile.running).toBe(true));
      await waitFor(() => expect(document.activeElement).toBe(closeBtn));

      const tab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
      sheet.dispatchEvent(tab);
      expect(tab.defaultPrevented).toBe(true);
      expect(document.activeElement).toBe(closeBtn);

      outside.focus();
      const winTab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
      window.dispatchEvent(winTab);
      expect(winTab.defaultPrevented).toBe(true);
      expect(document.activeElement).toBe(closeBtn);
    } finally {
      release();
      outside.remove();
    }
    await waitFor(() => expect(compile.running).toBe(false));
  });

  it('shows the EPUB cover picker and collapsible E-book details only for EPUB, imports/removes cover, and validates Book #', async () => {
    render(CompileSheet, { props: { open: true, onclose: () => {} } });
    await waitFor(() => expect((screen.getByTestId('compile-run') as HTMLButtonElement).disabled).toBe(false));
    expect(screen.queryByTestId('compile-cover')).toBeNull();
    expect(screen.queryByTestId('compile-epub-details')).toBeNull();

    const epubRadio = screen.getByTestId('compile-format').querySelector('input[data-format="epub"]') as HTMLInputElement;
    await fireEvent.click(epubRadio);
    await waitFor(() => expect(screen.getByTestId('compile-cover')).toBeTruthy());
    expect(screen.getByTestId('compile-epub-details')).toBeTruthy();
    expect(screen.queryByTestId('compile-series')).toBeNull();

    const pngBytes = Uint8Array.from(
      atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a8b8AAAAASUVORK5CYII='),
      (c) => c.charCodeAt(0),
    );
    const file = new File([pngBytes], 'book-cover.png', { type: 'image/png' });
    const fileInput = screen.getByTestId('compile-cover-input') as HTMLInputElement;
    await fireEvent.change(fileInput, { target: { files: [file] } });
    await waitFor(() => expect(screen.getByTestId('compile-cover-img')).toBeTruthy());
    expect((await backend.config()).cover).toMatch(/^_assets\/book-cover-/);

    await fireEvent.click(screen.getByTestId('compile-epub-details-toggle'));
    const seriesInput = screen.getByTestId('compile-series') as HTMLInputElement;
    const numInput = screen.getByTestId('compile-series-number') as HTMLInputElement;
    const descInput = screen.getByTestId('compile-description') as HTMLTextAreaElement;
    expect(numInput.disabled).toBe(true);

    await fireEvent.input(seriesInput, { target: { value: 'Harbour Cycle' } });
    expect(numInput.disabled).toBe(false);
    await fireEvent.input(numInput, { target: { value: 'Book 1' } });
    await waitFor(() => expect(screen.getByTestId('compile-series-number-error')).toBeTruthy());
    expect((screen.getByTestId('compile-run') as HTMLButtonElement).disabled).toBe(true);

    await fireEvent.input(numInput, { target: { value: '1.5' } });
    await fireEvent.input(descInput, { target: { value: 'A quiet ferry story.' } });
    expect(screen.queryByTestId('compile-series-number-error')).toBeNull();
    expect((screen.getByTestId('compile-run') as HTMLButtonElement).disabled).toBe(false);

    await fireEvent.click(screen.getByTestId('compile-run'));
    await waitFor(() => expect(compile.running).toBe(false));
    const saved = await backend.config();
    expect(saved.series).toBe('Harbour Cycle');
    expect(saved.series_number).toBe('1.5');
    expect(saved.description).toBe('A quiet ferry story.');
    expect(saved.cover).toMatch(/^_assets\/book-cover-/);

    await fireEvent.click(screen.getByTestId('compile-cover-remove'));
    await waitFor(() => expect(screen.queryByTestId('compile-cover-img')).toBeNull());
    expect((await backend.config()).cover).toBeUndefined();
  });

  it('keeps hidden cover input out of Tab order, allows drop under App window guard, shows collapsed Book # error, does not block PDF, and persists blurb on close', async () => {
    const windowGuard = (e: Event) => {
      const de = e as DragEvent;
      if (!de.dataTransfer || ![...de.dataTransfer.types].includes('Files')) return;
      if ((de.target as Element | null)?.closest?.('[data-research-drop], [data-codex-drop], [data-storyboard-drop], [data-compile-drop]')) return;
      de.preventDefault();
      if (de.type === 'dragover') de.dataTransfer.dropEffect = 'none';
    };
    window.addEventListener('dragover', windowGuard);
    window.addEventListener('drop', windowGuard);
    try {
      const view = render(CompileSheet, { props: { open: true, onclose: () => {} } });
      await waitFor(() => expect((screen.getByTestId('compile-run') as HTMLButtonElement).disabled).toBe(false));
      const epubRadio = screen.getByTestId('compile-format').querySelector('input[data-format="epub"]') as HTMLInputElement;
      await fireEvent.click(epubRadio);
      await waitFor(() => expect(screen.getByTestId('compile-cover')).toBeTruthy());

      const sheet = screen.getByTestId('compile-sheet');
      const fileInput = screen.getByTestId('compile-cover-input') as HTMLInputElement;
      expect(fileInput.hidden).toBe(true);
      expect(fileInput.tabIndex).toBe(-1);
      expect(sheetTabbables(sheet)).not.toContain(fileInput);

      const coverWell = screen.getByTestId('compile-cover');
      expect(coverWell.hasAttribute('data-compile-drop')).toBe(true);
      const pngBytes = Uint8Array.from(
        atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a8b8AAAAASUVORK5CYII='),
        (c) => c.charCodeAt(0),
      );
      const dropped = new File([pngBytes], 'dropped-cover.png', { type: 'image/png' });
      const dt = { types: ['Files'], files: [dropped], dropEffect: 'none' };
      await fireEvent.dragOver(coverWell, { dataTransfer: dt });
      expect(dt.dropEffect).toBe('copy');
      await fireEvent.drop(coverWell, { dataTransfer: dt });
      await waitFor(() => expect(screen.getByTestId('compile-cover-img')).toBeTruthy());

      for (const state of ['coverBusy', 'running'] as const) {
        compile[state] = true;
        try {
          const busyDt = { types: ['Files'], files: [dropped], dropEffect: 'copy' };
          const overEvt = new Event('dragover', { bubbles: true, cancelable: true });
          Object.defineProperty(overEvt, 'dataTransfer', { value: busyDt });
          coverWell.dispatchEvent(overEvt);
          expect(overEvt.defaultPrevented).toBe(true);
          expect(busyDt.dropEffect).toBe('none');

          const dropEvt = new Event('drop', { bubbles: true, cancelable: true });
          Object.defineProperty(dropEvt, 'dataTransfer', { value: busyDt });
          coverWell.dispatchEvent(dropEvt);
          expect(dropEvt.defaultPrevented).toBe(true);
        } finally {
          compile[state] = false;
        }
      }

      await fireEvent.click(screen.getByTestId('compile-epub-details-toggle'));
      await fireEvent.input(screen.getByTestId('compile-series'), { target: { value: 'Harbour Cycle' } });
      await fireEvent.input(screen.getByTestId('compile-series-number'), { target: { value: 'Book 1' } });
      await fireEvent.click(screen.getByTestId('compile-epub-details-toggle'));
      const collapsedErr = screen.getByTestId('compile-series-number-error');
      const runBtn = screen.getByTestId('compile-run') as HTMLButtonElement;
      expect(runBtn.disabled).toBe(true);
      expect(runBtn.getAttribute('aria-describedby')).toContain(collapsedErr.id);

      const pdfRadio = screen.getByTestId('compile-format').querySelector('input[data-format="pdf"]') as HTMLInputElement;
      await fireEvent.click(pdfRadio);
      expect(runBtn.disabled).toBe(false);
      await fireEvent.click(runBtn);
      await waitFor(() => expect(compile.running).toBe(false));
      expect(screen.queryByTestId('compile-error')).toBeNull();

      await fireEvent.click(epubRadio);
      await waitFor(() => expect(screen.getByTestId('compile-series-number')).toBeTruthy());
      await fireEvent.input(screen.getByTestId('compile-series-number'), { target: { value: '2' } });
      await fireEvent.input(screen.getByTestId('compile-description'), {
        target: { value: 'First paragraph.\n\nSecond paragraph.' },
      });
      await view.rerender({ open: false, onclose: () => {} });
      await view.rerender({ open: true, onclose: () => {} });
      await waitFor(() => expect((screen.getByTestId('compile-run') as HTMLButtonElement).disabled).toBe(false));
      await fireEvent.click(screen.getByTestId('compile-format').querySelector('input[data-format="epub"]') as HTMLInputElement);
      await waitFor(() =>
        expect((screen.getByTestId('compile-description') as HTMLTextAreaElement).value).toBe('First paragraph.\n\nSecond paragraph.'),
      );
      expect((await backend.config()).description).toBe('First paragraph.\n\nSecond paragraph.');
    } finally {
      window.removeEventListener('dragover', windowGuard);
      window.removeEventListener('drop', windowGuard);
    }
  });
});
