import { afterEach, describe, expect, it, vi } from 'vitest';

import { ipc } from '../ipc';
import { capabilities } from './capabilities.svelte';
import { syncHooks } from './hooks';
import { stop as stopRuntime } from './runtime.svelte';
import { syncStatus } from './status.svelte';

afterEach(() => {
  capabilities.reset();
  syncStatus.reset();
  stopRuntime();
  vi.restoreAllMocks();
});

describe('capabilities', () => {
  it('asks once and remembers the bit', async () => {
    const ask = vi.spyOn(ipc, 'appCapabilities').mockResolvedValue({ sync: true, publish: false });
    expect(capabilities.sync).toBe(false);
    await syncHooks.start();
    expect(capabilities.sync).toBe(true);
    await syncHooks.start();
    expect(ask).toHaveBeenCalledTimes(1);
  });

  it('a failure leaves the bit off, never loud', async () => {
    vi.spyOn(ipc, 'appCapabilities').mockRejectedValue(new Error('ipc down'));
    await syncHooks.start();
    expect(capabilities.sync).toBe(false);
  });
});

describe('syncHooks', () => {
  it('without the bit: no label, no section (the chunk stays idle)', () => {
    expect(syncHooks.settingsLabel).toBeNull();
    expect(syncHooks.settingsSection()).toBeNull();
  });

  it('with the bit: the Sync label and the lazy section', async () => {
    vi.spyOn(ipc, 'appCapabilities').mockResolvedValue({ sync: true, publish: false });
    await syncHooks.start();
    expect(syncHooks.settingsLabel).toBe('Sync');
    const section = syncHooks.settingsSection();
    expect(section).not.toBeNull();
    expect(typeof await section!).toBe('function');
  }, 15_000);

  it('with the bit: the runtime loads and sets the pill', async () => {
    vi.spyOn(ipc, 'appCapabilities').mockResolvedValue({ sync: true, publish: false });
    await syncHooks.start();
    await vi.waitFor(() => expect(capabilities.pill).not.toBeNull(), { timeout: 10_000 });
  }, 15_000);

  it('without the bit: the runtime never loads (the pill stays null)', async () => {
    vi.spyOn(ipc, 'appCapabilities').mockResolvedValue({ sync: false, publish: false });
    await syncHooks.start();
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(capabilities.pill).toBeNull();
    expect(syncStatus.snapshot).toBeNull();
  });
});
