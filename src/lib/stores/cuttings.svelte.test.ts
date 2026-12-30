import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { TestBackend } from '../test/mock-adapter';
import { ipc, KalemError } from '../ipc';
import { readAloudMark, setSceneOpFrozen } from '../editor/extensions/readAloudMark';
import { describeSceneOpsError } from '../writing/sceneOpsErrors';
import { adoptDiskBodyOnHost } from './editorSessionExtra';
import { buildReplaceBodySpec, handleExternalChange, type DocEntry, type SyncSessionHost } from './editorSessionHelpers';
import { binder } from './binder.svelte';
import { cuttings } from './cuttings.svelte';
import { deskDock } from './deskDock.svelte';
import { editorSession } from './editorSession.svelte';
import { keepBeside } from './keepBeside.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';

describe('cuttings store', () => {
  let view: EditorView | null = null;

  beforeEach(async () => {
    new TestBackend().install();
    deskDock.resetForTests();
    await project.open('/home/me/lantern');
  });

  afterEach(async () => {
    cuttings.close();
    keepBeside.close();
    view?.destroy();
    view = null;
    await project.close();
    clearMocks();
    vi.restoreAllMocks();
  });

  it('keeps the cutting and does not delete scene text if editor changed during Move IPC', async () => {
    const docId = binder.rows.find((r) => r.node.kind === 'doc')!.node.id;
    await editorSession.open(docId);
    const initial = 'Keep me. Move this paragraph.';
    const from = initial.indexOf('Move this');
    const to = initial.length;
    view = new EditorView({
      state: EditorState.create({ doc: initial, selection: { anchor: from, head: to } }),
    });
    vi.spyOn(editorSession, 'view', 'get').mockReturnValue(view);
    const toastSpy = vi.spyOn(ui, 'toast');

    const origCreate = ipc.cuttingCreate.bind(ipc);
    vi.spyOn(ipc, 'cuttingCreate').mockImplementation(async (inst, req) => {
      const res = await origCreate(inst, req);
      view!.dispatch({ changes: { from: 0, insert: 'Edited while saving. ' } });
      return res;
    });

    const ok = await cuttings.saveSelection('move');
    expect(ok).toBe(true);
    expect(view.state.doc.toString()).toContain('Move this paragraph.');
    expect(toastSpy).toHaveBeenCalledWith(
      expect.stringContaining('scene changed'),
      'info',
      expect.anything(),
    );
  });

  it('deletes a cutting and restores the exact item via Undo toast', async () => {
    const inst = project.openContext!.instance;
    const created = await ipc.cuttingCreate(inst, {
      kind: 'cutting',
      title: 'Alternate ending',
      body: 'She stepped onto the ferry.',
      source_scene_id: null,
      source_title: null,
    });
    await cuttings.openDrawer('all');
    expect(cuttings.listing.items.some((i) => i.id === created.id)).toBe(true);

    let undoRun: (() => void) | undefined;
    vi.spyOn(ui, 'toast').mockImplementation((_msg, _tone, opts) => {
      undoRun = opts?.action?.run;
      return 1;
    });

    await cuttings.deleteCutting(created.id);
    expect(cuttings.listing.items.some((i) => i.id === created.id)).toBe(false);
    expect(undoRun).toBeTypeOf('function');

    undoRun!();
    await vi.waitFor(() =>
      expect(cuttings.listing.items.some((i) => i.id === created.id && i.title === 'Alternate ending')).toBe(true),
    );
  });

  it('restores at most one peer when AI claims and releases deskDock', async () => {
    const docId = binder.rows.find((r) => r.node.kind === 'doc')!.node.id;
    keepBeside.pinScene(docId);
    expect(keepBeside.active).toBe(true);

    await cuttings.openDrawer('all');
    expect(cuttings.active).toBe(true);
    expect(keepBeside.active).toBe(false);

    deskDock.claim('ai');
    expect(cuttings.active).toBe(false);
    expect(keepBeside.active).toBe(false);

    deskDock.release('ai');
    expect(cuttings.active).toBe(true);
    expect(keepBeside.active).toBe(false);
  });

  it('does not restore a deleted cutting into another project after switching books', async () => {
    const inst = project.openContext!.instance;
    const created = await ipc.cuttingCreate(inst, {
      kind: 'cutting',
      title: 'Book A spare',
      body: 'Only for Book A.',
      source_scene_id: null,
      source_title: null,
    });
    let undoRun: (() => void) | undefined;
    vi.spyOn(ui, 'toast').mockImplementation((_msg, _tone, opts) => {
      undoRun = opts?.action?.run;
      return 7;
    });
    const dismissSpy = vi.spyOn(ui, 'dismiss');

    await cuttings.deleteCutting(created.id);
    expect(undoRun).toBeTypeOf('function');

    await project.close();
    expect(dismissSpy).toHaveBeenCalledWith(7);
    await project.open('/home/me/lantern');
    const restoreSpy = vi.spyOn(ipc, 'cuttingRestore');
    undoRun!();
    await new Promise((r) => setTimeout(r, 10));
    expect(restoreSpy).not.toHaveBeenCalled();
  });

  it('retains original prose as a copy when cuttingCreate reports a durability warning', async () => {
    const docId = binder.rows.find((r) => r.node.kind === 'doc')!.node.id;
    await editorSession.open(docId);
    const initial = 'Keep me. Move with warning.';
    const from = initial.indexOf('Move with warning.');
    view = new EditorView({
      state: EditorState.create({ doc: initial, selection: { anchor: from, head: initial.length } }),
    });
    vi.spyOn(editorSession, 'view', 'get').mockReturnValue(view);
    const origCreate = ipc.cuttingCreate.bind(ipc);
    vi.spyOn(ipc, 'cuttingCreate').mockImplementation(async (inst, req) => {
      const res = await origCreate(inst, req);
      return { ...res, durability_warning: true };
    });

    const ok = await cuttings.saveSelection('move');
    expect(ok).toBe(true);
    expect(view.state.doc.toString()).toBe(initial);
  });

  it('restores keepBeside even when an inactive ai peer is registered earlier in deskDock', async () => {
    deskDock.registerPeer('ai', () => {}, undefined, () => false);
    const docId = binder.rows.find((r) => r.node.kind === 'doc')!.node.id;
    keepBeside.pinScene(docId);
    expect(keepBeside.active).toBe(true);

    await cuttings.openDrawer('all');
    expect(keepBeside.active).toBe(false);
    cuttings.close();
    expect(keepBeside.active).toBe(true);
  });

  it('adoptDiskBodyOnHost preserves multiline CRLF states and disk base', () => {
    let state = EditorState.create({
      doc: 'old1\r\nold2',
      extensions: [EditorState.lineSeparator.of('\r\n'), readAloudMark],
    });
    const entry: DocEntry = {
      id: 'd1',
      title: 'One',
      hash: 'h0',
      dirty: true,
      failures: 0,
      save: 'dirty',
      error: null,
      orphan: false,
    };
    let savedBase = '';
    adoptDiskBodyOnHost(
      {
        docs: { d1: entry },
        stateOf: () => state,
        clearTimer: () => {},
        clearDirtySince: () => {},
        update: (_id, spec) => {
          state = state.update(spec).state;
        },
        setBase: (_id, b) => {
          savedBase = b;
        },
        bumpRev: () => {},
      },
      'd1',
      'line1\r\nline2\r\nline3',
      'h1',
    );
    expect(state.doc.lines).toBe(3);
    expect(state.doc.line(2).text).toBe('line2');
    expect(savedBase).toBe('line1\r\nline2\r\nline3');
    expect(entry.hash).toBe('h1');

    const replaceSpec = buildReplaceBodySpec(state, 'line1\r\nupdatedA\r\nupdatedB\r\nline3', false);
    expect(replaceSpec && replaceSpec !== 'recreate').toBe(true);
    if (replaceSpec && replaceSpec !== 'recreate') {
      state = state.update(replaceSpec).state;
    }
    expect(state.doc.lines).toBe(4);
    expect(state.doc.line(2).text).toBe('updatedA');
    expect(state.doc.line(3).text).toBe('updatedB');
  });

  it('defers external disk updates while sceneOpFrozen without advancing hash', async () => {
    const docId = binder.rows.find((r) => r.node.kind === 'doc')!.node.id;
    const entry: DocEntry = {
      id: docId,
      title: 'Scene',
      hash: 'h-old',
      dirty: false,
      failures: 0,
      save: 'saved',
      error: null,
      orphan: false,
    };
    let currentBody = 'old body';
    let base = 'old body';
    vi.spyOn(ipc, 'docRead').mockResolvedValue({
      body: 'new external body',
      hash: 'h-new',
      meta: {
        id: docId,
        title: 'Scene',
        label: null,
        status: null,
        synopsis: null,
        keywords: [],
        target: null,
        compile: true,
        doc_type: undefined,
        trashed_from: null,
        meta: {},
      },
    });
    const host: SyncSessionHost = {
      docOf: (id) => (id === docId ? entry : undefined),
      bodyOf: () => currentBody,
      close: () => false,
      clearTimer: () => {},
      recover: async () => null,
      replaceBody: (_id, b) => {
        currentBody = b;
        return true;
      },
      setBase: (_id, b) => {
        base = b;
      },
      getBase: () => base,
      waitInflight: () => undefined,
      rebase: () => false,
      markDirtyNow: () => {},
      clearDirtySince: () => {},
    };

    setSceneOpFrozen(true);
    try {
      await handleExternalChange(host, { kind: 'doc_modified', id: docId, hash: 'h-new' });
      expect(entry.hash).toBe('h-old');
      expect(base).toBe('old body');
      expect(currentBody).toBe('old body');
    } finally {
      setSceneOpFrozen(false);
    }
    await new Promise((r) => setTimeout(r, 15));
    expect(entry.hash).toBe('h-new');
    expect(base).toBe('new external body');
    expect(currentBody).toBe('new external body');
  });

  it('maps real backend scene-op error codes cleanly without misleading messages', () => {
    const criticMsg = describeSceneOpsError(new KalemError('scene_split', 'invalid', 'split_inside_critic_markup'));
    expect(criticMsg).toMatch(/suggestion|comment/i);
    const ckptMsg = describeSceneOpsError(new KalemError('scene_split', 'invalid', 'checkpoint_incomplete'));
    expect(ckptMsg).not.toMatch(/^Saved/i);
    expect(ckptMsg).toMatch(/checkpoint/i);
    expect(describeSceneOpsError(new KalemError('scene_split', 'invalid', 'split_requires_prose_scene'))).toMatch(/prose/i);
    expect(describeSceneOpsError(new KalemError('scenes_merge', 'invalid', 'merge_requires_prose_scenes'))).toMatch(/prose/i);
    const fallback = describeSceneOpsError(new KalemError('scene_split', 'io', 'some_unknown_code'));
    expect(fallback).not.toMatch(/cutting/i);
  });
});
