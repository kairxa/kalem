import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { ipc, type BoardData, type BoardNode, type CodexEntry } from '../ipc';
import { TestBackend } from '../test/mock-adapter';
import { boards, computeLiveKinEdges } from './boards.svelte';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { stats } from './stats.svelte';
import { ui } from './ui.svelte';

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const node = (id: string, x = 0): BoardNode => ({ id, type: 'text', x, y: 0, width: 100, height: 50, text: id }) as BoardNode;

beforeEach(async () => {
  new TestBackend().install();
  ui.reset();
  await project.open('/home/me/lantern');
  await vi.waitFor(() => expect(stats.status).not.toBeNull());
  boards.reset();
  await boards.create('Alpha', [node('a')]);
  await boards.create('Beta', [node('b')]);
  ui.reset();
});

afterEach(() => {
  boards.reset();
  editorSession.reset();
  binder.reset();
  stats.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('boards: out-of-order replies', () => {
  it('open(A) then open(B): a late reply for A does not replace B', async () => {
    const real = ipc.boardRead.bind(ipc);
    const gates = new Map<string, ReturnType<typeof deferred<void>>>();
    vi.spyOn(ipc, 'boardRead').mockImplementation(async (id: string) => {
      const gate = deferred<void>();
      gates.set(id, gate);
      await gate.promise;
      return real(id);
    });
    const a = boards.open('Alpha');
    const b = boards.open('Beta');
    gates.get('Beta')!.resolve();
    await b;
    gates.get('Alpha')!.resolve();
    expect(await a).toBeNull();
    expect(boards.current?.info.id).toBe('Beta');
    expect(boards.loading).toBe(false);
  });

  it('a list that lands after the user picked a board keeps the user pick', async () => {
    const list = deferred<void>();
    const real = ipc.boardList.bind(ipc);
    vi.spyOn(ipc, 'boardList').mockImplementation(async () => {
      await list.promise;
      return real();
    });
    const loading = boards.loadList('Alpha');
    await boards.open('Beta');
    list.resolve();
    await loading;
    expect(boards.current?.info.id).toBe('Beta');
    expect(boards.list.map((b) => b.id)).toEqual(['Alpha', 'Beta']);
    expect(boards.loading).toBe(false);
  });
});

describe('boards: project close', () => {
  it('closing the project clears the boards', async () => {
    expect(boards.current).not.toBeNull();
    await project.close();
    expect(boards.current).toBeNull();
    expect(boards.list).toEqual([]);
  });

  it('a list in flight when the project closes neither fills the store nor toasts on Welcome', async () => {
    const list = deferred<void>();
    vi.spyOn(ipc, 'boardList').mockImplementation(async () => {
      await list.promise;
      throw new Error('no_project');
    });
    boards.reset();
    const loading = boards.loadList();
    await project.close();
    list.resolve();
    await loading;
    expect(boards.list).toEqual([]);
    expect(boards.current).toBeNull();
    expect(boards.loading).toBe(false);
    expect(ui.toasts.filter((x) => x.kind === 'error')).toEqual([]);
  });

  it('a save in flight when the project closes does not bring the old board back', async () => {
    const save = deferred<void>();
    const real = ipc.boardSave.bind(ipc);
    vi.spyOn(ipc, 'boardSave').mockImplementation(async (...args: Parameters<typeof ipc.boardSave>) => {
      await save.promise;
      return real(...args);
    });
    const saving = boards.save([node('b', 5)], []);
    await vi.waitFor(() => expect(ipc.boardSave).toHaveBeenCalled());
    await project.close();
    save.resolve();
    expect(await saving).toBe(false);
    expect(boards.current).toBeNull();
    expect(boards.list).toEqual([]);
    expect(boards.saving).toBe(false);
  });
});

describe('boards: save is serialized', () => {
  it('two quick edits send one save at a time, the second on the rev the first returned', async () => {
    const revs: (string | null | undefined)[] = [];
    const real = ipc.boardSave.bind(ipc);
    const first = deferred<void>();
    let calls = 0;
    vi.spyOn(ipc, 'boardSave').mockImplementation(async (...args: Parameters<typeof ipc.boardSave>) => {
      revs.push(args[3]);
      if (calls++ === 0) await first.promise;
      return real(...args);
    });
    const startRev = boards.current!.info.rev;
    const one = boards.save([node('b', 1)], []);
    await vi.waitFor(() => expect(revs).toHaveLength(1));
    const two = boards.save([node('b', 2)], []);
    await Promise.resolve();
    expect(revs).toHaveLength(1);
    first.resolve();
    expect(await one).toBe(true);
    expect(await two).toBe(true);
    expect(revs).toHaveLength(2);
    expect(revs[0]).toBe(startRev);
    expect(revs[1]).not.toBe(startRev);
    expect(boards.conflict).toBe(false);
    expect(boards.current?.nodes[0].x).toBe(2);
    expect(boards.saving).toBe(false);
  });

  it('edits queued behind a running save coalesce into one save of the latest board', async () => {
    const sent: BoardNode[][] = [];
    const real = ipc.boardSave.bind(ipc);
    const first = deferred<void>();
    vi.spyOn(ipc, 'boardSave').mockImplementation(async (...args: Parameters<typeof ipc.boardSave>) => {
      sent.push(args[1]);
      if (sent.length === 1) await first.promise;
      return real(...args);
    });
    const saves = [boards.save([node('b', 1)], [])];
    await vi.waitFor(() => expect(sent).toHaveLength(1));
    saves.push(boards.save([node('b', 2)], []), boards.save([node('b', 3)], []));
    first.resolve();
    expect(await Promise.all(saves)).toEqual([true, true, true]);
    expect(sent.map((n) => n[0].x)).toEqual([1, 3]);
    expect((boards.current as BoardData).nodes[0].x).toBe(3);
  });

  it('a finished save does not overwrite current while a newer save is still queued', async () => {
    const real = ipc.boardSave.bind(ipc);
    const first = deferred<void>();
    const second = deferred<void>();
    let calls = 0;
    vi.spyOn(ipc, 'boardSave').mockImplementation(async (...args: Parameters<typeof ipc.boardSave>) => {
      const n = calls++;
      if (n === 0) await first.promise;
      if (n === 1) await second.promise;
      return real(...args);
    });
    const before = boards.current;
    const one = boards.save([node('b', 1)], []);
    await vi.waitFor(() => expect(calls).toBe(1));
    const two = boards.save([node('b', 2)], []);
    first.resolve();
    expect(await one).toBe(true);
    expect(boards.current).toBe(before);
    await vi.waitFor(() => expect(calls).toBe(2));
    second.resolve();
    expect(await two).toBe(true);
    expect(boards.current?.nodes[0].x).toBe(2);
  });

  it('open(id) drops a queued save for that board and remove(id) silences an in-flight save error', async () => {
    const real = ipc.boardSave.bind(ipc);
    const first = deferred<void>();
    const sent: BoardNode[][] = [];
    vi.spyOn(ipc, 'boardSave').mockImplementation(async (...args: Parameters<typeof ipc.boardSave>) => {
      sent.push(args[1]);
      if (sent.length === 1) await first.promise;
      return real(...args);
    });
    const one = boards.save([node('b', 1)], []);
    await vi.waitFor(() => expect(sent).toHaveLength(1));
    const two = boards.save([node('b', 2)], []);
    await boards.open('Beta');
    first.resolve();
    expect(await one).toBe(false);
    expect(await two).toBe(false);
    expect(sent).toHaveLength(1);

    const fail = deferred<void>();
    vi.spyOn(ipc, 'boardSave').mockImplementationOnce(async () => {
      await fail.promise;
      throw new Error('not_found');
    });
    const inFlight = boards.save([node('b', 9)], []);
    await vi.waitFor(() => expect(ipc.boardSave).toHaveBeenCalledTimes(2));
    expect(await boards.remove('Beta')).toBe(true);
    fail.resolve();
    expect(await inFlight).toBe(false);
    expect(ui.toasts.filter((x) => x.kind === 'error')).toEqual([]);
  });
});

function charEntry(id: string, family: CodexEntry['family'] = []): CodexEntry {
  return {
    id,
    kind: 'character',
    title: id,
    aliases: [],
    summary: '',
    tint: null,
    meta: {},
    path: `codex/${id}.md`,
    link: true,
    family,
    name: null,
  };
}

function fileNode(id: string, kalemId: string): BoardNode {
  return { id, type: 'file', file: `codex/${kalemId}.md`, kalemId, x: 0, y: 0, width: 100, height: 50 } as BoardNode;
}

describe('computeLiveKinEdges', () => {
  it('resolves direct, inferred sibling, and both-direction grandparent edges without duplicating direct links', () => {
    const entries: CodexEntry[] = [
      charEntry('gp', [{ relation: 'parent', of: 'p' }]),
      charEntry('p', [{ relation: 'parent', of: 'c1' }, { relation: 'parent', of: 'c2' }]),
      charEntry('c1', [{ relation: 'spouse', of: 'c2' }]),
      charEntry('c2'),
      charEntry('c3', [{ relation: 'child', of: 'p' }]),
    ];

    const forward = computeLiveKinEdges(
      [fileNode('n-gp', 'gp'), fileNode('n-c1', 'c1'), fileNode('n-c2', 'c2'), fileNode('n-c3', 'c3')],
      entries,
    );
    expect(forward).toContainEqual({ id: 'kin:n-c1:n-c2', fromNodeId: 'n-c1', toNodeId: 'n-c2', relation: 'spouse' });
    expect(forward).toContainEqual({ id: 'kin:n-c1:n-c3', fromNodeId: 'n-c1', toNodeId: 'n-c3', relation: 'sibling' });
    expect(forward).toContainEqual({ id: 'kin:n-c2:n-c3', fromNodeId: 'n-c2', toNodeId: 'n-c3', relation: 'sibling' });
    expect(forward).toContainEqual({ id: 'kin:n-gp:n-c1', fromNodeId: 'n-gp', toNodeId: 'n-c1', relation: 'grandparent' });
    expect(forward.filter((e) => (e.fromNodeId === 'n-c1' && e.toNodeId === 'n-c2') || (e.fromNodeId === 'n-c2' && e.toNodeId === 'n-c1'))).toHaveLength(1);

    const reversed = computeLiveKinEdges([fileNode('n-c1', 'c1'), fileNode('n-gp', 'gp')], entries);
    expect(reversed).toEqual([{ id: 'kin:n-gp:n-c1', fromNodeId: 'n-gp', toNodeId: 'n-c1', relation: 'grandparent' }]);
  });
});
