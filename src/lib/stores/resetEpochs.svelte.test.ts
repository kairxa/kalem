import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { ipc, KalemError, type GeneratedName, type VersionDoc } from '../ipc';
import { TestBackend } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { codex } from './codex.svelte';
import { editorSession } from './editorSession.svelte';
import { history } from './history.svelte';
import { names } from './names.svelte';
import { project } from './project.svelte';
import { timeline } from './timeline.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;

function deferred<T = void>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const errors = () => ui.toasts.filter((x) => x.kind === 'error');
const boom = () => new KalemError('test', 'io', 'late failure from the previous project');

const BUDI: GeneratedName = { display: 'Budi', culture: 'jv', order: 'single', gender: 'm', parts: [{ kind: 'single', text: 'Budi', native: null, culture: 'jv' }] };

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  await project.open('/home/me/lantern');
  ui.reset();
});

afterEach(() => {
  timeline.reset();
  history.reset();
  names.reset();
  codex.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('timeline reset', () => {
  it('a reset during a load leaves no spinner, error, or announcement behind', async () => {
    const gate = deferred();
    const real = ipc.timelineSnapshot.bind(ipc);
    vi.spyOn(ipc, 'timelineSnapshot').mockImplementation(async (...args: Parameters<typeof ipc.timelineSnapshot>) => {
      await gate.promise;
      return real(...args);
    });
    const loading = timeline.load();
    expect(timeline.loading).toBe(true);
    timeline.error = 'old failure';
    timeline.announce = 'Moved “Arrival”.';
    timeline.reset();
    expect(timeline.loading).toBe(false);
    expect(timeline.error).toBeNull();
    expect(timeline.announce).toBe('');
    gate.resolve();
    await loading;
    expect(timeline.loading).toBe(false);
    expect(timeline.snap).toBeNull();
  });
});

describe('history compare', () => {
  async function twoVersions() {
    backend.bodies.set('s1', 'First draft.');
    const v1 = await backend.addVersion('snapshot', { title: 'one' });
    backend.bodies.set('s1', 'Second draft.');
    const v2 = await backend.addVersion('snapshot', { title: 'two' });
    history.setScope('project');
    await history.load();
    return { v1, v2 };
  }

  function holdChanges() {
    const calls: { id: string; gate: ReturnType<typeof deferred<VersionDoc[]>> }[] = [];
    vi.spyOn(ipc, 'historyChanges').mockImplementation((id: string) => {
      const gate = deferred<VersionDoc[]>();
      calls.push({ id, gate });
      return gate.promise;
    });
    return calls;
  }

  const doc = (id: string): VersionDoc => ({ id, title: id, path: `${id}.md`, then: null, now: null });

  it('v1 -> v2 -> v1: only the last request fills the changes', async () => {
    const { v1, v2 } = await twoVersions();
    const calls = holdChanges();
    const a = history.select(v1.id);
    await vi.waitFor(() => expect(calls).toHaveLength(1));
    const b = history.select(v2.id);
    await vi.waitFor(() => expect(calls).toHaveLength(2));
    const c = history.select(v1.id);
    await vi.waitFor(() => expect(calls).toHaveLength(3));

    calls[2].gate.resolve([doc('latest')]);
    await c;
    calls[1].gate.resolve([doc('from-v2')]);
    calls[0].gate.resolve([doc('first-v1')]);
    await Promise.all([a, b]);
    expect(history.selectedId).toBe(v1.id);
    expect(history.changes?.map((d) => d.id)).toEqual(['latest']);
    expect(history.docId).toBe('latest');
  });

  it('a failed request from before a scope switch does not toast', async () => {
    const { v1 } = await twoVersions();
    const calls = holdChanges();
    const selecting = history.select(v1.id);
    await vi.waitFor(() => expect(calls).toHaveLength(1));
    history.setScope('scene');
    calls[0].gate.reject(boom());
    await selecting;
    expect(errors()).toEqual([]);
    expect(history.changes).toBeNull();
  });

  it('a failed request from the previous project does not toast', async () => {
    const { v1 } = await twoVersions();
    const calls = holdChanges();
    const selecting = history.select(v1.id);
    await vi.waitFor(() => expect(calls).toHaveLength(1));
    history.reset();
    calls[0].gate.reject(boom());
    await selecting;
    expect(errors()).toEqual([]);
  });
});

describe('names reset', () => {
  it('a shortlist read from the previous project does not land in the next one', async () => {
    const gate = deferred<GeneratedName[]>();
    vi.spyOn(ipc, 'namesShortlist').mockImplementation(() => gate.promise);
    const generate = vi.spyOn(ipc, 'namesGenerate');
    const opening = names.open();
    await vi.waitFor(() => expect(ipc.namesShortlist).toHaveBeenCalled());
    names.reset();
    gate.resolve([BUDI]);
    await opening;
    expect(names.shortlist).toEqual([]);
    expect(names.rows).toEqual([]);
    expect(generate).not.toHaveBeenCalled();
  });

  it('a star answered after the project changed does not overwrite the new shortlist', async () => {
    const gate = deferred<GeneratedName[]>();
    vi.spyOn(ipc, 'namesShortlistToggle').mockImplementation(() => gate.promise);
    const starring = names.toggleStar(BUDI);
    expect(names.shortlist.map((n) => n.display)).toEqual(['Budi']);
    names.reset();
    gate.resolve([BUDI]);
    await starring;
    expect(names.shortlist).toEqual([]);
  });

  it('a generate that fails after a reset does not toast', async () => {
    const gate = deferred<GeneratedName[]>();
    vi.spyOn(ipc, 'namesGenerate').mockImplementation(() => gate.promise);
    const generating = names.generate();
    names.reset();
    expect(names.loading).toBe(false);
    gate.reject(boom());
    await generating;
    expect(errors()).toEqual([]);
    expect(names.loading).toBe(false);
  });
});

describe('codex mutators across a project change', () => {
  it('create, fromName, set, and setField answered after a reset leave the new project alone', async () => {
    const gates: { resolve: () => void }[] = [];
    const hold = <K extends 'codexCreate' | 'codexFromName' | 'codexSet' | 'docSetMeta' | 'codexFamilyLink' | 'codexFamilyUnlink' | 'nodeRename'>(name: K) => {
      const real = (ipc[name] as (...a: unknown[]) => Promise<unknown>).bind(ipc);
      vi.spyOn(ipc, name).mockImplementation((async (...args: unknown[]) => {
        const gate = deferred<undefined>();
        gates.push({ resolve: () => gate.resolve(undefined) });
        await gate.promise;
        return real(...args);
      }) as never);
    };
    const made = await codex.create('character', 'Mara Kisaragi');
    expect(made).not.toBeNull();
    for (const name of ['codexCreate', 'codexFromName', 'codexSet', 'docSetMeta', 'codexFamilyLink'] as const) hold(name);

    codex.filter = 'place';
    const pending = [
      codex.create('character', 'Tokio'),
      codex.fromName(BUDI),
      codex.set(made!, { summary: 'Changed' }),
      codex.setField(made!, 'age', 30),
      codex.familyLink(made!, 'parent', made!),
    ];
    await vi.waitFor(() => expect(gates).toHaveLength(5));
    codex.reset();
    gates.forEach((g) => g.resolve());
    expect(await Promise.all(pending)).toEqual([null, null, false, false, false]);
    expect(codex.entries).toEqual([]);
    expect(codex.filter).toBeNull();
  });

  it('a mutator that fails after a reset does not toast', async () => {
    const gate = deferred<never>();
    vi.spyOn(ipc, 'codexCreate').mockImplementation(() => gate.promise);
    const creating = codex.create('character', 'Tokio');
    codex.reset();
    gate.reject(boom());
    expect(await creating).toBeNull();
    expect(errors()).toEqual([]);
  });

  it('a trash answered after a reset does not touch the new project tree', async () => {
    const made = await codex.create('character', 'Mara Kisaragi');
    const gate = deferred<undefined>();
    const real = ipc.nodeTrash.bind(ipc);
    vi.spyOn(ipc, 'nodeTrash').mockImplementation(async (id: string) => {
      await gate.promise;
      return real(id);
    });
    const setTree = vi.spyOn(binder, 'setTree');
    const trashing = codex.trash(made!);
    await vi.waitFor(() => expect(ipc.nodeTrash).toHaveBeenCalled());
    codex.reset();
    gate.resolve(undefined);
    expect(await trashing).toBe(false);
    expect(setTree).not.toHaveBeenCalled();
  });
});
