import { afterEach, describe, expect, it, vi } from 'vitest';

const seen = vi.hoisted(() => ({ evaluations: 0, starts: 0, settings: 0, books: 0, bookJobs: 0, bookSheet: 0, join: 0, askJobs: 0, askSheet: 0, openNotices: 0, conflictCopy: 0, onlineHistoryTab: 0, onlineHistoryStore: 0 }));
vi.mock('./runtime.svelte', async (original) => {
  seen.evaluations++;
  await original();
  return {
    start: () => seen.starts++,
    stop: () => {},
  };
});

vi.mock('./components/SyncSettings.svelte', async (original) => {
  seen.settings++;
  return original();
});
vi.mock('./bookJobs.svelte', async (original) => {
  seen.bookJobs++;
  return original();
});
vi.mock('./components/Books.svelte', async (original) => {
  seen.books++;
  return original();
});
vi.mock('./components/sheets/JoinSheet.svelte', async (original) => {
  seen.join++;
  return original();
});
vi.mock('./components/sheets/BookSheet.svelte', () => {
  seen.bookSheet++;
  return { default: () => {} };
});

vi.mock('./askJobs.svelte', async (original) => {
  seen.askJobs++;
  return original();
});
vi.mock('./components/sheets/AskSheet.svelte', async (original) => {
  seen.askSheet++;
  return original();
});
vi.mock('./openNotices.svelte', async (original) => {
  seen.openNotices++;
  return original();
});
vi.mock('./conflictCopy', async (original) => {
  seen.conflictCopy++;
  return original();
});
vi.mock('./components/OnlineHistoryTab.svelte', () => {
  seen.onlineHistoryTab++;
  return { default: () => {} };
});
vi.mock('./onlineHistory.svelte', () => {
  seen.onlineHistoryStore++;
  return { onlineHistory: {} };
});

const { ipc } = await import('../ipc');
const { capabilities } = await import('./capabilities.svelte');
const { syncHooks } = await import('./hooks');

afterEach(() => {
  capabilities.reset();
  vi.restoreAllMocks();
  seen.evaluations = 0;
  seen.starts = 0;
  seen.settings = 0;
  seen.books = 0;
  seen.bookJobs = 0;
  seen.bookSheet = 0;
  seen.join = 0;
  seen.askJobs = seen.askSheet = seen.openNotices = seen.conflictCopy = seen.onlineHistoryTab = seen.onlineHistoryStore = 0;
});

describe('the runtime import gate', () => {
  it('without the bit: the runtime module is never evaluated', async () => {
    vi.spyOn(ipc, 'appCapabilities').mockResolvedValue({ sync: false, publish: false });
    await syncHooks.start();
    expect(syncHooks.settingsSection()).toBeNull();
    expect(syncHooks.onlineHistorySection()).toBeNull();
    expect(syncHooks.onlineHistoryAvailable).toBe(false);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(seen.evaluations).toBe(0);
    expect(seen.starts).toBe(0);
    expect(seen.settings).toBe(0);
    expect(seen.books).toBe(0);
    expect(seen.bookJobs).toBe(0);
    expect(seen.bookSheet).toBe(0);
    expect(seen.join).toBe(0);
    expect(seen.askJobs).toBe(0);
    expect(seen.askSheet).toBe(0);
    expect(seen.openNotices).toBe(0);
    expect(seen.conflictCopy).toBe(0);
    expect(seen.onlineHistoryTab).toBe(0);
    expect(seen.onlineHistoryStore).toBe(0);
  });

  it('with the bit: the runtime module loads once and starts', async () => {
    vi.spyOn(ipc, 'appCapabilities').mockResolvedValue({ sync: true, publish: false });
    await syncHooks.start();
    await vi.waitFor(() => expect(seen.starts).toBe(1), { timeout: 10_000 });
    expect(seen.evaluations).toBe(1);
    expect(seen.askJobs).toBe(1);
    expect(seen.openNotices).toBe(1);
    expect(seen.conflictCopy).toBe(1);
    await syncHooks.settingsSection();
    expect(seen.settings).toBe(1);
    expect(seen.books).toBe(1);
    expect(seen.bookJobs).toBe(1);
    expect(seen.bookSheet).toBe(1);
    expect(seen.join).toBe(1);
    expect(seen.onlineHistoryTab).toBe(0);
    await syncHooks.onlineHistorySection();
    expect(seen.onlineHistoryTab).toBe(1);
    expect(seen.askSheet).toBe(1);
  }, 15_000);
});
