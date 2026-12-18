import { afterEach, describe, expect, it, vi } from 'vitest';

import type { SyncHint } from '../ipc/types/SyncHint';

type CloseListener = (event: { preventDefault: () => void }) => unknown;

const fake = vi.hoisted(() => {
  const listeners: CloseListener[] = [];
  const order: string[] = [];
  return {
    listeners,
    order,
    reset() {
      listeners.length = 0;
      order.length = 0;
    },
    async requestClose() {
      for (const fn of [...listeners]) {
        let prevented = false;
        await fn({ preventDefault: () => (prevented = true) });
        if (!prevented) order.push('destroyed');
      }
    },
    window: {
      onCloseRequested: async (fn: CloseListener): Promise<() => void> => {
        listeners.push(fn);
        return () => {
          const at = listeners.indexOf(fn);
          if (at >= 0) listeners.splice(at, 1);
        };
      },
      destroy: async (): Promise<void> => {
        order.push('destroyed');
      },
    },
  };
});

vi.mock('@tauri-apps/api/core', async (importOriginal) => ({ ...(await importOriginal()), isTauri: () => true }));
vi.mock('@tauri-apps/api/window', async (importOriginal) => ({ ...(await importOriginal()), getCurrentWindow: () => fake.window }));

const { connectBackend } = await import('../stores/backend');
const { editorSession } = await import('../stores/editorSession.svelte');
const { startHints } = await import('./hints');
const { syncStatus } = await import('./status.svelte');

afterEach(() => {
  syncStatus.reset();
  vi.restoreAllMocks();
  fake.reset();
});

describe('the close hint on the app close path', () => {
  it('registers no second listener: destroy runs only after the save, and the hint fires once', async () => {
    const offBackend = await connectBackend();
    const seen: SyncHint[] = [];
    const stop = startHints({ hint: (h) => seen.push(h), focus: () => {} }, () => () => {});
    try {
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(fake.listeners).toHaveLength(1);
      let save!: (ok: boolean) => void;
      let markSaveStarted!: () => void;
      const saveStarted = new Promise<void>((resolve) => {
        markSaveStarted = resolve;
      });
      vi.spyOn(editorSession, 'closeAll').mockImplementation(
        () =>
          new Promise<boolean>((resolve) => {
            save = (ok) => {
              fake.order.push('saved');
              resolve(ok);
            };
            markSaveStarted();
          }),
      );
      const closing = fake.requestClose();
      await saveStarted;
      expect(fake.order).toEqual([]);
      save(true);
      await closing;
      expect(fake.order).toEqual(['saved', 'destroyed']);
      expect(seen).toEqual([{ kind: 'close' }]);
    } finally {
      stop();
      offBackend();
    }
  });

  it('a refused save sends no hint and destroys nothing', async () => {
    const { handleCloseRequest } = await import('../stores/backend');
    const seen: SyncHint[] = [];
    const stop = startHints({ hint: (h) => seen.push(h), focus: () => {} }, () => () => {});
    try {
      vi.spyOn(editorSession, 'closeAll').mockResolvedValue(false);
      await handleCloseRequest(fake.window);
      expect(fake.order).toEqual([]);
      expect(seen).toEqual([]);
    } finally {
      stop();
    }
  });

  it('a close hook that throws never keeps the window open', async () => {
    const { handleCloseRequest, onAppClose } = await import('../stores/backend');
    const off = onAppClose(() => {
      throw new Error('hint failed');
    });
    try {
      vi.spyOn(editorSession, 'closeAll').mockResolvedValue(true);
      await handleCloseRequest(fake.window);
      expect(fake.order).toEqual(['destroyed']);
    } finally {
      off();
    }
  });
});
