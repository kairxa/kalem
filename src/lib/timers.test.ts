import { afterEach, describe, expect, it, vi } from 'vitest';

async function load(mode: string) {
  vi.resetModules();
  vi.stubEnv('MODE', mode);
  return import('./timers');
}

afterEach(() => {
  vi.unstubAllEnvs();
  vi.useRealTimers();
});

describe('later / timerHolds', () => {
  it('a mock build: a held timer waits for release, then runs once', async () => {
    vi.useFakeTimers();
    const { later, timerHolds } = await load('mock');
    const fn = vi.fn();
    timerHolds.hold('update.scheduler');
    later('update.scheduler', 10_000, fn);
    vi.advanceTimersByTime(3 * 3600 * 1000);
    expect(fn).not.toHaveBeenCalled();
    timerHolds.release('update.scheduler');
    expect(fn).toHaveBeenCalledTimes(1);
    timerHolds.release('update.scheduler');
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it('a mock build: cancelled while held stays cancelled; unheld runs on time', async () => {
    vi.useFakeTimers();
    const { later, timerHolds } = await load('mock');
    const held = vi.fn();
    timerHolds.hold('update.scheduler');
    const cancel = later('update.scheduler', 10, held);
    vi.advanceTimersByTime(10);
    cancel();
    timerHolds.release('update.scheduler');
    expect(held).not.toHaveBeenCalled();
    const free = vi.fn();
    later('update.scheduler', 10, free);
    vi.advanceTimersByTime(9);
    expect(free).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(free).toHaveBeenCalledTimes(1);
  });

  it('a mock build: flush runs a name now, held or not, and pending counts what is armed', async () => {
    vi.useFakeTimers();
    const { later, timerHolds } = await load('mock');
    const a = vi.fn();
    const b = vi.fn();
    later('editor.autosave', 1000, a);
    timerHolds.hold('editor.autosave');
    later('editor.autosave', 10, b);
    vi.advanceTimersByTime(10);
    expect(timerHolds.pending('editor.autosave')).toBe(2);
    expect(timerHolds.pending('stats.refresh')).toBe(0);
    expect(timerHolds.flush('editor.autosave')).toBe(2);
    expect([a.mock.calls.length, b.mock.calls.length]).toEqual([1, 1]);
    expect(timerHolds.pending('editor.autosave')).toBe(0);
    vi.advanceTimersByTime(2000);
    expect(a).toHaveBeenCalledTimes(1);
    expect(timerHolds.held()).toContain('editor.autosave');
  });

  it('a mock build: a debounce re-armed while held collapses to one run', async () => {
    vi.useFakeTimers();
    const { later, timerHolds } = await load('mock');
    timerHolds.hold('search.debounce');
    const fn = vi.fn();
    let cancel = later('search.debounce', 250, fn);
    for (let i = 0; i < 5; i++) {
      vi.advanceTimersByTime(400);
      cancel();
      cancel = later('search.debounce', 250, fn);
    }
    expect(timerHolds.pending('search.debounce')).toBe(1);
    timerHolds.flush('search.debounce');
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it('any other build: a hold does nothing (later is setTimeout)', async () => {
    vi.useFakeTimers();
    const { later, timerHolds } = await load('production');
    const fn = vi.fn();
    timerHolds.hold('update.scheduler');
    later('update.scheduler', 10_000, fn);
    vi.advanceTimersByTime(10_000);
    expect(fn).toHaveBeenCalledTimes(1);
  });
});
