import { fireEvent, render } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { BinderNode, BinderTree, DocMeta } from '../ipc';
import { ipc } from '../ipc';
import CellEditor from '../components/outliner/CellEditor.svelte';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import { project } from '../stores/project.svelte';
import {
  lockBatchForTeardown,
  registerSketchFlush,
  registerStoryboardDraftFlush,
  resetInlineSaveState,
  trackInlineSave,
} from '../stores/sketchFlush';
import { ui } from '../stores/ui.svelte';
import { batchMoveToFolder, batchSetMeta, preflightBatch } from './batchOps.svelte';
import { computeRestoreIndex, confirmBatchTrash, trashManyWithUndo } from './batchTrash';

function docNode(id: string, title = id, overrides: Partial<BinderNode> = {}): BinderNode {
  return {
    id,
    kind: 'doc',
    title,
    path: `${id}.md`,
    status: null,
    label: null,
    synopsis: null,
    keywords: [],
    meta: {},
    doc_type: 'prose',
    compile: true,
    counts: { words: 10, chars: 50 },
    trashed_from: null,
    children: [],
    ...overrides,
  };
}

function folderNode(id: string, title: string, children: BinderNode[]): BinderNode {
  return {
    id,
    kind: 'folder',
    title,
    path: title,
    status: null,
    label: null,
    synopsis: null,
    keywords: [],
    meta: {},
    doc_type: null,
    compile: true,
    counts: { words: 0, chars: 0 },
    trashed_from: null,
    children,
  };
}

function makeTree(): BinderTree {
  return {
    manuscript: folderNode('ms', 'Manuscript', [
      folderNode('ch1', 'Chapter 1', [docNode('a', 'A'), docNode('b', 'B'), docNode('c', 'C'), docNode('d', 'D')]),
      folderNode('ch2', 'Chapter 2', [docNode('e', 'E')]),
    ]),
    trash: [],
  };
}

function fakeMeta(patch: Partial<DocMeta> = {}): DocMeta {
  return {
    id: 'a',
    title: 'A',
    status: null,
    label: null,
    synopsis: null,
    keywords: [],
    target: null,
    trashed_from: null,
    meta: {},
    doc_type: 'prose',
    compile: true,
    ...patch,
  };
}

function removeFromFolder(tree: BinderTree, id: string): { next: BinderTree; removed: BinderNode | null } {
  let removed: BinderNode | null = null;
  const filter = (nodes: BinderNode[]): BinderNode[] =>
    nodes.flatMap((n) => {
      if (n.id === id) {
        removed = n;
        return [];
      }
      return [{ ...n, children: filter(n.children) }];
    });
  return {
    next: { manuscript: { ...tree.manuscript, children: filter(tree.manuscript.children) }, trash: [...tree.trash] },
    removed,
  };
}

function insertIntoFolder(tree: BinderTree, parentId: string, node: BinderNode, index: number): BinderTree {
  const add = (n: BinderNode): BinderNode => {
    if (n.id === parentId) {
      const nextChildren = [...n.children.filter((c) => c.id !== node.id)];
      nextChildren.splice(Math.min(index, nextChildren.length), 0, node);
      return { ...n, children: nextChildren };
    }
    return { ...n, children: n.children.map(add) };
  };
  return { manuscript: add(tree.manuscript), trash: [...tree.trash] };
}

describe('batchOps and batchTrash', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    resetInlineSaveState();
    ui.reset();
    binder.reset();
    project.info = {
      id: 'p1',
      title: 'Test',
      root: '/tmp/test',
      lang: 'en',
      statuses: [],
      labels: [],
      fields: [],
      plotlines: [],
      targets: { manuscript: 0, session: 0, deadline: null },
      codex_kinds: [],
      book: {},
    } as unknown as typeof project.info;
    binder.setTree(makeTree());
  });

  afterEach(() => {
    vi.restoreAllMocks();
    resetInlineSaveState();
    binder.reset();
    ui.reset();
    project.info = null;
  });

  it('aborts preflight with zero destructive IPC when a blur-triggered inline save rejects', async () => {
    const trashSpy = vi.spyOn(ipc, 'nodeTrash');
    trackInlineSave(Promise.resolve(false));
    const res = await trashManyWithUndo(['a', 'b'], false);
    expect(res.aborted).toBe(true);
    expect(trashSpy).not.toHaveBeenCalled();
  });

  it('aborts preflight when a storyboard draft flush fails', async () => {
    const off = registerStoryboardDraftFlush(async () => false);
    try {
      const ok = await preflightBatch(['a', 'b'], project.session);
      expect(ok).toBe(false);
    } finally {
      off();
    }
  });

  it('aborts preflight when an open doc stays dirty after secure (recovery-only success)', async () => {
    const secureSpy = vi.spyOn(editorSession, 'secure').mockResolvedValue([]);
    editorSession.docs['a'] = {
      id: 'a',
      title: 'A',
      dirty: true,
      orphan: false,
      failures: 1,
      error: 'disk full',
      save: 'unsaved',
    } as unknown as (typeof editorSession.docs)[string];
    try {
      const ok = await preflightBatch(['a', 'b'], project.session);
      expect(secureSpy).toHaveBeenCalledWith(['a']);
      expect(ok).toBe(false);
    } finally {
      delete editorSession.docs['a'];
    }
  });

  it('aborts preflight when sketch flush fails for a comic doc', async () => {
    const tree = makeTree();
    tree.manuscript.children[0].children[0].doc_type = 'comic';
    binder.setTree(tree);
    const off = registerSketchFlush(async () => false);
    try {
      const ok = await preflightBatch(['a'], project.session);
      expect(ok).toBe(false);
    } finally {
      off();
    }
  });

  it('applies batch status to docs only and skips folders, while label applies to both', async () => {
    const setMetaSpy = vi.spyOn(ipc, 'docSetMeta').mockImplementation(async (_id, patch) =>
      fakeMeta({ status: patch.status ?? null, label: patch.label ?? null }),
    );
    const statusRes = await batchSetMeta(['ch1', 'a', 'b'], { status: 'draft' }, 'status');
    expect(statusRes.succeeded).toEqual(['a', 'b']);
    expect(statusRes.skipped).toEqual(['ch1']);

    setMetaSpy.mockClear();
    const labelRes = await batchSetMeta(['ch1', 'a'], { label: 'main' }, 'label');
    expect(labelRes.succeeded).toEqual(['ch1', 'a']);
    expect(labelRes.skipped).toEqual([]);
  });

  it('skips same-parent moves and rejects cycle moves', async () => {
    const moveSpy = vi.spyOn(ipc, 'nodeMove').mockImplementation(async (id, parent, idx) => {
      const { next, removed } = removeFromFolder(binder.tree!, id);
      return insertIntoFolder(next, parent, removed!, idx);
    });
    const cycleRes = await batchMoveToFolder(['ch1', 'a'], 'ch1');
    expect(cycleRes.aborted).toBe(true);
    expect(moveSpy).not.toHaveBeenCalled();

    const mixedRes = await batchMoveToFolder(['a', 'e'], 'ch2');
    expect(mixedRes.aborted).toBe(false);
    expect(mixedRes.succeeded).toEqual(['a']);
    expect(mixedRes.skipped).toEqual(['e']);
    expect(moveSpy).toHaveBeenCalledTimes(1);
  });

  it('aborts confirmBatchTrash when history.checkEnabled returns null', async () => {
    vi.spyOn(history, 'checkEnabled').mockResolvedValue(null);
    await confirmBatchTrash(['a', 'b']);
    expect(ui.confirm).toBeNull();
    expect(ui.toasts.some((toast) => toast.kind === 'error')).toBe(true);
  });

  it('restores adjacent leading [A, B] from [A, B, C, D] to exact original order on single-use Undo', async () => {
    vi.spyOn(ipc, 'historyCheckpoint').mockResolvedValue(null);
    vi.spyOn(ipc, 'nodeTrash').mockImplementation(async (id) => {
      const { next, removed } = removeFromFolder(binder.tree!, id);
      return { ...next, trash: [...next.trash, { ...removed!, trashed_from: 'ch1' }] };
    });
    vi.spyOn(ipc, 'nodeRestore').mockImplementation(async (id) => {
      const item = binder.tree!.trash.find((n) => n.id === id)!;
      const without = { manuscript: binder.tree!.manuscript, trash: binder.tree!.trash.filter((n) => n.id !== id) };
      return insertIntoFolder(without, 'ch1', { ...item, trashed_from: null }, 999);
    });
    vi.spyOn(ipc, 'nodeMove').mockImplementation(async (id, parent, idx) => {
      const { next, removed } = removeFromFolder(binder.tree!, id);
      return insertIntoFolder(next, parent, removed!, idx);
    });

    const trashRes = await trashManyWithUndo(['b', 'a'], true);
    expect(trashRes.succeeded).toEqual(['a', 'b']);
    expect(binder.find('ch1')?.node.children.map((c) => c.id)).toEqual(['c', 'd']);

    const undoToast = ui.toasts.find((toast) => toast.key?.startsWith('trash-undo:batch:'));
    expect(undoToast?.action).toBeDefined();
    undoToast!.action!.run();
    undoToast!.action!.run();
    await new Promise((r) => setTimeout(r, 20));
    expect(binder.find('ch1')?.node.children.map((c) => c.id)).toEqual(['a', 'b', 'c', 'd']);
  });

  it('emits Undo for succeeded items and retains remaining items on partial trash failure', async () => {
    binder.setMulti('binder', ['a', 'b', 'c'], 'a', 'a');
    let calls = 0;
    vi.spyOn(ipc, 'nodeTrash').mockImplementation(async (id) => {
      calls++;
      if (calls === 2) throw new Error('disk busy');
      const { next, removed } = removeFromFolder(binder.tree!, id);
      return { ...next, trash: [...next.trash, { ...removed!, trashed_from: 'ch1' }] };
    });

    const res = await trashManyWithUndo(['a', 'b', 'c'], false);
    expect(res.aborted).toBe(true);
    expect(res.succeeded).toEqual(['c']);
    expect(res.failed).toEqual(['b']);
    expect(res.unattempted).toEqual(['a']);
    expect([...binder.multiIds]).toEqual(['a', 'b']);
    expect(ui.toasts.some((toast) => toast.key?.startsWith('trash-undo:batch:'))).toBe(true);
    expect(ui.toasts.some((toast) => toast.key === 'batch-op' && toast.kind === 'error')).toBe(true);
  });

  it('awaits async cancelable kalem-commit handshake and aborts destructive IPC when it returns false', async () => {
    const input = document.createElement('input');
    document.body.appendChild(input);
    input.focus();
    const onCommit = (e: Event) => {
      e.preventDefault();
      const cb = (e as CustomEvent<{ done?: (p: Promise<boolean>) => void }>).detail?.done;
      cb?.(new Promise<boolean>((r) => setTimeout(() => r(false), 5)));
    };
    input.addEventListener('kalem-commit', onCommit);
    const trashSpy = vi.spyOn(ipc, 'nodeTrash');
    try {
      const res = await trashManyWithUndo(['a', 'b'], false);
      expect(res.aborted).toBe(true);
      expect(trashSpy).not.toHaveBeenCalled();
    } finally {
      input.removeEventListener('kalem-commit', onCommit);
      input.remove();
    }
  });

  it('aborts preflight when an affected doc has a pending open in editorSession.openingId', async () => {
    vi.spyOn(editorSession, 'openingId', 'get').mockReturnValue('a');
    const trashSpy = vi.spyOn(ipc, 'nodeTrash');
    const res = await trashManyWithUndo(['a', 'b'], false);
    expect(res.aborted).toBe(true);
    expect(trashSpy).not.toHaveBeenCalled();
  });

  it('secures and preserves newly dirty buffers typed during deferred nodeTrash instead of discarding', async () => {
    editorSession.docs['a'] = {
      id: 'a',
      title: 'A',
      dirty: false,
      orphan: false,
      failures: 0,
      error: null,
      save: 'saved',
    } as unknown as (typeof editorSession.docs)[string];
    let resolveTrash!: (tree: BinderTree) => void;
    vi.spyOn(ipc, 'nodeTrash').mockImplementation(
      () => new Promise<BinderTree>((r) => { resolveTrash = r; }),
    );
    const secureSpy = vi.spyOn(editorSession, 'secure').mockImplementation(async (ids) => {
      if (editorSession.docs['a']?.dirty) return ids ?? ['a'];
      return [];
    });
    const closeSpy = vi.spyOn(editorSession, 'close').mockReturnValue(false);
    try {
      const run = trashManyWithUndo(['a'], false);
      await new Promise((r) => setTimeout(r, 10));
      editorSession.docs['a'].dirty = true;
      const { next, removed } = removeFromFolder(binder.tree!, 'a');
      resolveTrash({ ...next, trash: [...next.trash, { ...removed!, trashed_from: 'ch1' }] });
      await run;
      expect(secureSpy).toHaveBeenCalledTimes(2);
      expect(closeSpy).toHaveBeenCalledWith('a');
      expect(ui.toasts.some((toast) => toast.key === 'trash:a' && toast.kind === 'error')).toBe(true);
    } finally {
      delete editorSession.docs['a'];
    }
  });

  it('holds teardown lock across lockBatchForTeardown and blocks new batches until released', async () => {
    const release = await lockBatchForTeardown();
    const metaSpy = vi.spyOn(ipc, 'docSetMeta');
    try {
      const res = await batchSetMeta(['a', 'b'], { status: 'draft' }, 'status');
      expect(res.aborted).toBe(true);
      expect(metaSpy).not.toHaveBeenCalled();
    } finally {
      release();
    }
  });

  it('does not poison subsequent batch ops after partial meta failure or retried inline save', async () => {
    let failFirst = true;
    vi.spyOn(ipc, 'docSetMeta').mockImplementation(async () => {
      if (failFirst) {
        failFirst = false;
        throw new Error('transient');
      }
      return fakeMeta({ status: 'draft' });
    });
    const first = await batchSetMeta(['a', 'b'], { status: 'draft' }, 'status');
    expect(first.aborted).toBe(true);

    await trackInlineSave(Promise.resolve(false), 'rename:a');
    await trackInlineSave(Promise.resolve(true), 'rename:a');

    const second = await batchSetMeta(['a', 'b'], { status: 'draft' }, 'status');
    expect(second.aborted).toBe(false);
    expect(second.succeeded).toEqual(['a', 'b']);
  });

  it('drains binder.settleMeta when inline save fails so the next clean batch succeeds on first try', async () => {
    vi.spyOn(ipc, 'docSetMeta').mockRejectedValueOnce(new Error('disk busy')).mockResolvedValue(fakeMeta({ status: 'draft' }));
    await trackInlineSave(binder.setMeta('a', { synopsis: 'draft' }), 'cell:a:synopsis');
    const first = await batchSetMeta(['a', 'b'], { status: 'draft' }, 'status');
    expect(first.aborted).toBe(true);
    const second = await batchSetMeta(['a', 'b'], { status: 'draft' }, 'status');
    expect(second.aborted).toBe(false);
    expect(second.succeeded).toEqual(['a', 'b']);
  });

  it('blocks opening affected scenes during deferred nodeTrash so no docRead or held input is lost', async () => {
    let resolveTrash!: (tree: BinderTree) => void;
    vi.spyOn(ipc, 'nodeTrash').mockImplementation(
      () => new Promise<BinderTree>((r) => { resolveTrash = r; }),
    );
    const docReadSpy = vi.spyOn(ipc, 'docRead');
    const run = trashManyWithUndo(['a'], false);
    await new Promise((r) => setTimeout(r, 10));
    await editorSession.open('a', { holdInput: true });
    expect(docReadSpy).not.toHaveBeenCalled();
    expect(editorSession.openingId).toBeNull();
    const { next, removed } = removeFromFolder(binder.tree!, 'a');
    resolveTrash({ ...next, trash: [...next.trash, { ...removed!, trashed_from: 'ch1' }] });
    await run;
  });

  it('aborts trash on historyCheckpoint failure and handles failed Undo reposition without losing remaining roots', async () => {
    const trashSpy = vi.spyOn(ipc, 'nodeTrash');
    vi.spyOn(ipc, 'historyCheckpoint').mockRejectedValueOnce(new Error('git locked'));
    const cpFail = await trashManyWithUndo(['a', 'b'], true);
    expect(cpFail.aborted).toBe(true);
    expect(trashSpy).not.toHaveBeenCalled();

    trashSpy.mockImplementation(async (id) => {
      const { next, removed } = removeFromFolder(binder.tree!, id);
      return { ...next, trash: [...next.trash, { ...removed!, trashed_from: 'ch1' }] };
    });
    vi.spyOn(ipc, 'nodeRestore').mockImplementation(async (id) => {
      const item = binder.tree!.trash.find((n) => n.id === id)!;
      const without = { manuscript: binder.tree!.manuscript, trash: binder.tree!.trash.filter((n) => n.id !== id) };
      return insertIntoFolder(without, 'ch1', { ...item, trashed_from: null }, 999);
    });
    vi.spyOn(ipc, 'nodeMove').mockRejectedValue(new Error('move failed'));
    const refreshSpy = vi.spyOn(binder, 'refresh').mockResolvedValue();

    await trashManyWithUndo(['a', 'b'], false);
    const undoToast = ui.toasts.find((toast) => toast.key?.startsWith('trash-undo:batch:'));
    undoToast!.action!.run();
    await new Promise((r) => setTimeout(r, 20));
    expect(binder.tree!.trash).toHaveLength(0);
    expect(refreshSpy).toHaveBeenCalled();
    expect(ui.toasts.some((toast) => toast.key === 'batch-op' && toast.kind === 'warn')).toBe(true);
  });

  it('retains failed keyword draft via onkeep when CellEditor unmounts before delayed rejection', async () => {
    let rejectSave!: (err: Error) => void;
    vi.spyOn(ipc, 'docSetMeta').mockImplementation(
      () => new Promise<DocMeta>((_r, rej) => { rejectSave = rej; }),
    );
    const kept = new Map<string, string>();
    const onkeep = (text: string | null) => {
      if (text === null) kept.delete('a');
      else kept.set('a', text);
    };
    const onclose = vi.fn();
    const view = render(CellEditor, {
      props: { node: docNode('a', 'A'), col: 'keywords', def: null, label: 'Keywords', kept: kept.get('a'), onkeep, onclose },
    });
    const input = view.container.querySelector('input')!;
    await fireEvent.input(input, { target: { value: 'mystery' } });
    await fireEvent.keyDown(input, { key: 'Tab' });
    expect(onclose).toHaveBeenCalledWith('tab');
    view.unmount();
    rejectSave(new Error('disk busy'));
    await new Promise((r) => setTimeout(r, 15));
    expect(kept.get('a')).toBe('mystery');

    const reopened = render(CellEditor, {
      props: { node: docNode('a', 'A'), col: 'keywords', def: null, label: 'Keywords', kept: kept.get('a'), onkeep, onclose },
    });
    expect(reopened.container.querySelector('input')!.value).toBe('mystery');
    reopened.unmount();
  });

  it('computes restore index accurately against surviving neighbors', () => {
    const ch1 = folderNode('ch1', 'Ch 1', [docNode('c'), docNode('d'), docNode('a')]);
    expect(computeRestoreIndex(ch1, { id: 'a', parentId: 'ch1', index: 0, prevSiblingId: null, nextSiblingId: 'b' })).toBe(0);
    const ch1WithA = folderNode('ch1', 'Ch 1', [docNode('a'), docNode('c'), docNode('d'), docNode('b')]);
    expect(computeRestoreIndex(ch1WithA, { id: 'b', parentId: 'ch1', index: 1, prevSiblingId: 'a', nextSiblingId: 'c' })).toBe(1);
  });
});
