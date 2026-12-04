import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FRESH_IDLE_MS, KeepFresh } from './keepFresh';
import type { AiModelRef } from './ipc';

const MODEL: AiModelRef = { provider: 'ollama', model: 'llama3.2' };

let ready: AiModelRef | 'wait' | null;
let run: ReturnType<typeof vi.fn<(m: AiModelRef) => Promise<void>>>;
let fresh: KeepFresh;

const flush = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
};

beforeEach(() => {
  vi.useFakeTimers();
  ready = MODEL;
  run = vi.fn(async () => {});
  fresh = new KeepFresh({
    ready: async () => ready,
    run,
    setTimeout: (fn, ms) => setTimeout(fn, ms) as unknown as number,
    clearTimeout: (id) => clearTimeout(id),
  });
});

afterEach(() => {
  fresh.stop();
  vi.useRealTimers();
});

describe('keep-fresh', () => {
  it('builds once, a minute after a save', async () => {
    await fresh.saved();
    await vi.advanceTimersByTimeAsync(FRESH_IDLE_MS - 1000);
    expect(run).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1000);
    expect(run).toHaveBeenCalledTimes(1);
    expect(run).toHaveBeenCalledWith(MODEL);
    await vi.advanceTimersByTimeAsync(FRESH_IDLE_MS * 3);
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('a key press restarts the wait (never while typing)', async () => {
    await fresh.saved();
    await vi.advanceTimersByTimeAsync(30_000);
    fresh.key();
    await vi.advanceTimersByTimeAsync(59_000);
    expect(run).not.toHaveBeenCalled();
    fresh.key();
    for (let i = 0; i < 10; i++) {
      await vi.advanceTimersByTimeAsync(10_000);
      fresh.key();
    }
    expect(run).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(FRESH_IDLE_MS);
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('a key press without a save starts nothing', async () => {
    fresh.key();
    await vi.advanceTimersByTimeAsync(FRESH_IDLE_MS * 2);
    expect(fresh.pending).toBe(false);
    expect(run).not.toHaveBeenCalled();
  });

  it('another save restarts the wait', async () => {
    await fresh.saved();
    await vi.advanceTimersByTimeAsync(50_000);
    await fresh.saved();
    await vi.advanceTimersByTimeAsync(50_000);
    expect(run).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('nothing when it may not run (off, no model, consent needed, a build running)', async () => {
    ready = null;
    await fresh.saved();
    expect(fresh.pending).toBe(false);
    await vi.advanceTimersByTimeAsync(FRESH_IDLE_MS * 2);
    expect(run).not.toHaveBeenCalled();
  });

  it('asks again when the minute is up (turned off meanwhile → nothing)', async () => {
    await fresh.saved();
    ready = null;
    await vi.advanceTimersByTimeAsync(FRESH_IDLE_MS);
    await flush();
    expect(run).not.toHaveBeenCalled();
  });

  it("'wait' (a build runs, the sheet is open) arms, and at the minute waits another minute", async () => {
    ready = 'wait';
    await fresh.saved();
    expect(fresh.pending).toBe(true);
    await vi.advanceTimersByTimeAsync(FRESH_IDLE_MS);
    expect(run).not.toHaveBeenCalled();
    expect(fresh.pending, 'armed again').toBe(true);
    ready = MODEL;
    await vi.advanceTimersByTimeAsync(FRESH_IDLE_MS);
    expect(run).toHaveBeenCalledTimes(1);
    expect(fresh.pending).toBe(false);
  });

  it('a failing check waits for the next save', async () => {
    const broken = new KeepFresh({
      ready: () => Promise.reject(new Error('no')),
      run,
      setTimeout: (fn, ms) => setTimeout(fn, ms) as unknown as number,
      clearTimeout: (id) => clearTimeout(id),
    });
    await broken.saved();
    expect(broken.pending).toBe(false);
  });
});
