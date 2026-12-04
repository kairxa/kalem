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
});
