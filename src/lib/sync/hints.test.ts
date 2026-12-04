import { afterEach, describe, expect, it, vi } from 'vitest';

import type { SyncHint } from '../ipc/types/SyncHint';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import stateFixtures from '../../dev/sync-state-fixtures.json';
import { startHints, type WatchScene } from './hints';
import { syncStatus } from './status.svelte';

const states = stateFixtures as Record<string, SyncSnapshot>;

afterEach(() => {
  syncStatus.reset();
  vi.restoreAllMocks();
});

function rig(snapshot: SyncSnapshot | null): { seen: SyncHint[]; scene: (id: string | null) => void; stop: () => void } {
  syncStatus.snapshot = snapshot ? structuredClone(snapshot) : null;
  const seen: SyncHint[] = [];
  let cb: ((id: string | null) => void) | null = null;
  const watch: WatchScene = (c) => {
    cb = c;
    return () => (cb = null);
  };
  const stop = startHints({ hint: (h) => seen.push(h), focus: () => {} }, watch);
  return { seen, scene: (id) => cb?.(id), stop };
}

function hidden(value: boolean): void {
  Object.defineProperty(document, 'hidden', { value, configurable: true });
}

describe('hints', () => {
  it('hide, wake, close, and focus each send their one call, with no book', () => {
    const { seen, stop } = rig(null);
    hidden(true);
    document.dispatchEvent(new Event('visibilitychange'));
    hidden(false);
    document.dispatchEvent(new Event('visibilitychange'));
    window.dispatchEvent(new Event('pagehide'));
    window.dispatchEvent(new Event('focus'));
    expect(seen).toEqual([{ kind: 'hidden' }, { kind: 'open' }, { kind: 'close' }]);
    stop();
    hidden(false);
  });

  it('a hidden window sends online without focus and removes the listener on stop', () => {
    const focus = vi.fn();
    const hint = vi.fn();
    const stop = startHints({ hint, focus }, () => () => {});
    hidden(true);
    try {
      window.dispatchEvent(new Event('online'));
      expect(hint).toHaveBeenCalledExactlyOnceWith({ kind: 'online' });
      expect(focus).not.toHaveBeenCalled();
    } finally {
      stop();
      hidden(false);
    }
    window.dispatchEvent(new Event('online'));
    expect(hint).toHaveBeenCalledTimes(1);
  });

  it('focus sends sync_focus', () => {
    let focused = 0;
    const stop = startHints({ hint: () => {}, focus: () => focused++ }, () => () => {});
    window.dispatchEvent(new Event('focus'));
    expect(focused).toBe(1);
    stop();
  });

  it('close sends once per page (the request and pagehide both fire)', () => {
    const { seen, stop } = rig(cloneSynced());
    window.dispatchEvent(new Event('pagehide'));
    window.dispatchEvent(new Event('pagehide'));
    expect(seen).toEqual([{ kind: 'close' }]);
    stop();
  });

  it('scene_switch sends only with a synced book open', () => {
    const withBook = rig(cloneSynced());
    withBook.scene('wn8dj6kh');
    expect(withBook.seen).toEqual([{ kind: 'scene_switch', node_id: 'wn8dj6kh' }]);
    withBook.stop();
    for (const snapshot of [null, { ...cloneSynced(), book: null }]) {
      const r = rig(snapshot);
      r.scene('wn8dj6kh');
      r.scene(null);
      expect(r.seen, snapshot === null ? 'no snapshot' : 'no book').toEqual([]);
      r.stop();
    }
    const nameless = rig(cloneSynced());
    nameless.scene(null);
    expect(nameless.seen).toEqual([]);
    nameless.stop();
  });

  it('the close hook sends one close, and stop unsubscribes it', () => {
    syncStatus.snapshot = cloneSynced();
    const seen: SyncHint[] = [];
    let hook: (() => void) | null = null;
    const stop = startHints(
      { hint: (h) => seen.push(h), focus: () => {} },
      () => () => {},
      (h) => {
        hook = h;
        return () => (hook = null);
      },
    );
    hook!();
    hook!();
    window.dispatchEvent(new Event('pagehide'));
    expect(seen).toEqual([{ kind: 'close' }]);
    stop();
    expect(hook).toBeNull();
  });

  it('stop cancels everything', () => {
    const { seen, scene, stop } = rig(cloneSynced());
    stop();
    hidden(true);
    document.dispatchEvent(new Event('visibilitychange'));
    window.dispatchEvent(new Event('pagehide'));
    scene('wn8dj6kh');
    expect(seen).toEqual([]);
    hidden(false);
  });
});

function cloneSynced(): SyncSnapshot {
  return structuredClone(states['synced']);
}
