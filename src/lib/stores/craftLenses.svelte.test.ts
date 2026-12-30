import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import '../test/dom';
import LensPopover from '../components/write/LensPopover.svelte';
import { codemirror, editorView } from '../editor/codemirror';
import { createLensExtension, NO_LENS } from '../editor/extensions/lens';
import {
  applyEditorMode,
  compartments,
  editorExtensions,
  editorMode,
  focusMode,
  focusModeNoDim,
  setLensExtension,
} from '../editor/setup';
import { ipc } from '../ipc';
import { TestBackend } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { craftLenses } from './craftLenses.svelte';
import { deskDock } from './deskDock.svelte';
import { drafting } from './drafting.svelte';
import { project } from './project.svelte';
import { sprint } from './sprint.svelte';
import { ui } from './ui.svelte';

describe('craftLenses store & Focus integration', () => {
  let backend: TestBackend;

  beforeEach(async () => {
    vi.spyOn(console, 'debug').mockImplementation(() => {});
    backend = new TestBackend().install();
    craftLenses.reset();
    drafting.reset();
    sprint.reset();
    ui.reset();
    editorMode.focus = false;
    setLensExtension(NO_LENS);
    await project.create('/books/lens-a', 'Lens Book A');
    const id = await binder.create('doc');
    await binder.select(id!);
  });

  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
  });

  it('persists watch words via style.yaml, clears Veil without stopping Sprint, and reloads on external change', async () => {
    ui.setFocus(true);
    await sprint.start({ durationMin: 10, veilDuringSprint: true });
    expect(drafting.veilActive).toBe(true);
    expect(sprint.status).toBe('running');

    craftLenses.setLens('words');
    expect(drafting.veilActive).toBe(false);
    expect(sprint.status).toBe('running');

    expect(craftLenses.addWord('suddenly')).toBe(true);
    expect(await craftLenses.flushPending()).toBe(true);
    expect(craftLenses.words).toEqual(['suddenly']);
    expect(craftLenses.rev).toBeTruthy();

    backend.mock.styleFromOutside({ words: ['suddenly', 'really'] });
    await craftLenses.onExternalStyleChanged();
    expect(craftLenses.words).toEqual(['suddenly', 'really']);

    backend.mock.styleFromOutside({ status: 'invalid', words: [], error: 'bad yaml' });
    await craftLenses.onExternalStyleChanged();
    expect(craftLenses.status).toBe('invalid');
    expect(craftLenses.addWord('just')).toBe(false);
  });

  it('refuses activating lenses on comic script documents and skips Escape lens-clear on comic docs', async () => {
    craftLenses.setLens('dialogue');
    expect(craftLenses.active).toBe('dialogue');
    const comicId = await binder.create('doc', { docType: 'comic' });
    await binder.select(comicId!);
    expect(craftLenses.activeDocIsProse).toBe(false);
    expect(deskDock.clearActiveLens()).toBe(false);
    craftLenses.setLens('repeats');
    expect(craftLenses.active).toBe('dialogue');
  });

  it('retains newer queued edits across a delayed write failure, blocks project import, and recovers via LensPopover UI', async () => {
    let rejectFirst!: (e: unknown) => void;
    const firstSpy = vi.spyOn(ipc, 'styleWrite').mockImplementationOnce(
      () => new Promise((_, rej) => {
        rejectFirst = rej;
      }),
    );
    expect(craftLenses.addWord('first')).toBe(true);
    expect(craftLenses.addWord('second')).toBe(true);
    rejectFirst({ kind: 'io', message: 'disk full' });
    expect(await craftLenses.flushPending()).toBe(false);
    firstSpy.mockRestore();

    const failImport = vi.spyOn(ipc, 'styleWrite').mockRejectedValueOnce({ kind: 'io', message: 'disk full' });
    expect(await project.importProject('markdown', '/tmp/src', '/tmp/dst', 'en')).toBeNull();
    failImport.mockRestore();

    craftLenses.setLens('words');
    const { unmount } = render(LensPopover, { props: { onclose: () => {} } });
    try {
      expect(screen.getByTestId('lens-words-failed')).toBeTruthy();
      await fireEvent.click(screen.getByTestId('lens-words-retry'));
      await vi.waitFor(() => expect(craftLenses.saveFailed).toBe(false));
      expect(craftLenses.words).toEqual(['first', 'second']);

      backend.mock.styleFromOutside({ status: 'invalid', words: [], error: 'bad yaml' });
      await craftLenses.onExternalStyleChanged();
      expect(screen.getByTestId('lens-words-invalid')).toBeTruthy();
      expect(screen.getByTestId('lens-words-reload')).toBeTruthy();

      backend.mock.styleFromOutside({ status: 'ok', words: ['recovered'] });
      await fireEvent.click(screen.getByTestId('lens-words-reload'));
      await vi.waitFor(() => expect(craftLenses.status).toBe('ok'));
      expect(craftLenses.words).toEqual(['recovered']);
    } finally {
      unmount();
    }
  });

  it('blocks project teardown when a style write fails and prevents stale reads from clobbering optimistic edits', async () => {
    let releaseRead!: (v: { status: 'ok'; words: string[]; rev: string | null }) => void;
    const readSpy = vi.spyOn(ipc, 'styleRead').mockImplementationOnce(
      () => new Promise((r) => {
        releaseRead = r;
      }),
    );
    const loadP = craftLenses.loadStyle();
    expect(craftLenses.addWord('suddenly')).toBe(true);
    expect(await craftLenses.flushPending()).toBe(true);
    releaseRead({ status: 'ok', words: ['stale'], rev: 'old' });
    await loadP;
    expect(craftLenses.words).toEqual(['suddenly']);
    readSpy.mockRestore();

    const failSpy = vi.spyOn(ipc, 'styleWrite').mockRejectedValueOnce({ kind: 'io', message: 'disk full' });
    expect(craftLenses.addWord('really')).toBe(true);
    expect(await craftLenses.flushPending()).toBe(false);
    expect(craftLenses.saveFailed).toBe(true);
    failSpy.mockRestore();

    const stillFail = vi.spyOn(ipc, 'styleWrite').mockRejectedValueOnce({ kind: 'io', message: 'disk full' });
    await project.close();
    expect(project.info?.title).toBe('Lens Book A');
    stillFail.mockRestore();

    await craftLenses.reloadStyle();
    expect(craftLenses.saveFailed).toBe(false);
    await project.close();
    expect(project.info).toBeNull();
  });

  it('flushes before project switch and guards against cross-project write bleed', async () => {
    craftLenses.addWord('very');
    await project.create('/books/lens-b', 'Lens Book B');
    await craftLenses.loadStyle();
    expect(craftLenses.words).toEqual([]);

    await project.open('/books/lens-a');
    await craftLenses.loadStyle();
    expect(craftLenses.words).toEqual(['very']);
  });

  it('preserves Focus margins & data-focus-mode via focusModeNoDim when a lens is active', () => {
    const parent = document.createElement('div');
    const view = new EditorView({
      state: EditorState.create({ doc: 'Hello world.', extensions: editorExtensions() }),
      parent,
    });
    try {
      editorMode.focus = true;
      applyEditorMode(view);
      expect(compartments.focus.get(view.state)).toBe(focusMode);

      const ext = createLensExtension(
        { id: 'repeats', dialogueInvert: false, words: [], codexWords: [], version: 1 },
        () => ({ spans: [] }),
      );
      setLensExtension(ext);
      applyEditorMode(view);
      expect(compartments.focus.get(view.state)).toBe(focusModeNoDim);
      expect(view.dom.getAttribute('data-focus-mode')).toBe('true');
      expect(view.dom.getAttribute('data-lens')).toBe('true');

      const prevIsComic = editorMode.isComic;
      editorMode.isComic = () => true;
      try {
        applyEditorMode(view);
        expect(compartments.lens.get(view.state)).toBe(NO_LENS);
        expect(compartments.focus.get(view.state)).toBe(focusMode);
      } finally {
        editorMode.isComic = prevIsComic;
      }

      const host = document.createElement('div');
      const mounted = codemirror(host);
      try {
        const live = editorView()!;
        setLensExtension(ext);
        expect(compartments.lens.get(live.state)).toBe(ext);
        Object.defineProperty(live, 'composing', { value: true, configurable: true });
        craftLenses.clear();
        expect(compartments.lens.get(live.state)).toBe(ext);
        Object.defineProperty(live, 'composing', { value: false, configurable: true });
        craftLenses.clear();
        expect(compartments.lens.get(live.state)).toBe(NO_LENS);
      } finally {
        mounted?.destroy?.();
      }
    } finally {
      editorMode.focus = false;
      setLensExtension(NO_LENS);
      view.destroy();
    }
  });
});
