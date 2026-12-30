import { clearMocks } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import '../test/dom';
import { TestBackend } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { deskDock } from './deskDock.svelte';
import { editorSession } from './editorSession.svelte';
import { keepBeside } from './keepBeside.svelte';
import { project } from './project.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

describe('keepBeside & deskDock', () => {
  beforeEach(async () => {
    vi.spyOn(console, 'debug').mockImplementation(() => {});
    new TestBackend().install();
    deskDock.resetForTests();
    keepBeside.reset();
    settings.hold('contentsOpen', true);
    await project.create('/books/kb-test', 'KB Test');
  });

  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
  });

  it('swaps active scene with pinned scene and preserves dirty editor buffers', async () => {
    const id1 = await binder.create('doc');
    const id2 = await binder.create('doc');
    expect(id1 && id2).toBeTruthy();
    await binder.select(id1!);
    expect(editorSession.activeId).toBe(id1);
    editorSession.update(id1!, { changes: { from: 0, to: 0, insert: 'Unsaved draft sentence.' } });
    editorSession.markDirty(id1!);
    expect(editorSession.docs[id1!]?.dirty).toBe(true);

    keepBeside.pinScene(id2!);
    expect(keepBeside.target).toEqual({ kind: 'scene', id: id2 });

    const swapped = await keepBeside.swap();
    expect(swapped).toBe(true);
    expect(editorSession.activeId).toBe(id2);
    expect(keepBeside.target).toEqual({ kind: 'scene', id: id1 });
    expect(editorSession.bodyOf(id1!)).toBe('Unsaved draft sentence.');
    expect(editorSession.stateOf(id1!)).toBeDefined();
  });

  it('refuses swap when active === pinned, clears pin when target is trashed, and discards stale doc reads across switch', async () => {
    const id1 = await binder.create('doc');
    await binder.select(id1!);
    keepBeside.pinScene(id1!);
    expect(keepBeside.canSwap).toBe(false);
    expect(await keepBeside.swap()).toBe(false);
    expect(keepBeside.target).toEqual({ kind: 'scene', id: id1 });

    const stale = await keepBeside.readUnopenedDoc(id1!, 'wrong-instance');
    expect(stale).toBeNull();

    await binder.trash(id1!);
    expect(keepBeside.clearIfGone()).toBe(true);
    expect(keepBeside.target).toBeNull();
  });

  it('restores yielded Keep Beside when AI dock closes and preserves Contents fold atomically across handoff', async () => {
    const id1 = await binder.create('doc');
    const aiYield = vi.fn();
    const unregAi = deskDock.registerPeer('ai', aiYield);
    try {
      settings.hold('contentsOpen', true);
      const holdSpy = vi.spyOn(settings, 'hold');
      const toastSpy = vi.spyOn(ui, 'toast');
      keepBeside.deskWidth = 700;
      keepBeside.pinScene(id1!);
      expect(settings.contentsOpen).toBe(false);
      expect(keepBeside.active).toBe(true);
      expect(toastSpy).not.toHaveBeenCalled();
      holdSpy.mockClear();

      const aiHoldFold = settings.contentsOpen || deskDock.hasFoldedContents;
      expect(aiHoldFold).toBe(true);
      deskDock.claim('ai', { holdFold: aiHoldFold });
      expect(keepBeside.active).toBe(false);
      expect(keepBeside.hiddenByDock).toBe(true);
      expect(settings.contentsOpen).toBe(false);
      expect(holdSpy).not.toHaveBeenCalledWith('contentsOpen', true);

      deskDock.release('ai');
      expect(keepBeside.active).toBe(true);
      expect(keepBeside.hiddenByDock).toBe(false);
      expect(settings.contentsOpen).toBe(false);
      expect(holdSpy).not.toHaveBeenCalledWith('contentsOpen', true);

      keepBeside.close();
      expect(settings.contentsOpen).toBe(true);
    } finally {
      unregAi();
    }
  });
});
