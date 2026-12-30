import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../test/mock-adapter';
import { ipc } from '../ipc';
import { binder } from './binder.svelte';
import { chapterFlow } from './chapterFlow.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';

describe('chapterFlow store', () => {
  beforeEach(async () => {
    new TestBackend().install();
    await project.open('/home/me/lantern');
  });

  afterEach(async () => {
    chapterFlow.close();
    await project.close();
    clearMocks();
    vi.restoreAllMocks();
  });

  it('respects folder-level compile exclusion and toggles showExcluded', async () => {
    const folder = binder.rows.find((r) => r.node.kind === 'folder')!.node;
    await binder.setCompile(folder.id, false);

    await chapterFlow.openFor(binder.tree!.manuscript.id);
    const childIds = new Set(folder.children.map((c) => c.id));
    expect(chapterFlow.scenes.some((s) => childIds.has(s.id))).toBe(false);

    chapterFlow.setShowExcluded(true);
    await vi.waitFor(() =>
      expect(chapterFlow.scenes.some((s) => childIds.has(s.id))).toBe(true),
    );
  });

  it('prefers live editorSession.bodyOf over docRead and cancels stale loads', async () => {
    const firstDoc = binder.rows.find((r) => r.node.kind === 'doc')!.node;
    await editorSession.open(firstDoc.id);
    vi.spyOn(editorSession, 'bodyOf').mockImplementation((id) =>
      id === firstDoc.id ? 'LIVE UNSAVED BUFFER' : undefined,
    );

    await chapterFlow.openFor(binder.tree!.manuscript.id);
    const hit = chapterFlow.scenes.find((s) => s.id === firstDoc.id);
    expect(hit?.body).toBe('LIVE UNSAVED BUFFER');

    const resolvers: ((v: Awaited<ReturnType<typeof ipc.docRead>>) => void)[] = [];
    vi.spyOn(editorSession, 'bodyOf').mockReturnValue(undefined);
    vi.spyOn(ipc, 'docRead').mockImplementation(
      () => new Promise((r) => {
        resolvers.push(r);
      }),
    );
    const pending = chapterFlow.reload();
    chapterFlow.close();
    const fakeDoc = {
      meta: { id: firstDoc.id, title: firstDoc.title, label: null, status: null, synopsis: null, keywords: [], target: null, meta: {}, trashed_from: null, compile: true },
      body: 'STALE',
      hash: 'h',
    } as Awaited<ReturnType<typeof ipc.docRead>>;
    for (const r of resolvers) r(fakeDoc);
    await pending;
    expect(chapterFlow.open).toBe(false);
  });
});
