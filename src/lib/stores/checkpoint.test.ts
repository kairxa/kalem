import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BLUR_CHECKPOINT_MS, BlurCheckpoint } from './checkpoint';

let run: ReturnType<typeof vi.fn<() => Promise<unknown>>>;
let open: boolean;
let cp: BlurCheckpoint;

beforeEach(() => {
  vi.useFakeTimers();
  run = vi.fn<() => Promise<unknown>>(() => Promise.resolve(null));
  open = true;
  cp = new BlurCheckpoint(() => open, BLUR_CHECKPOINT_MS, run);
});

afterEach(() => {
  cp.cancel();
  vi.useRealTimers();
});

describe('blur checkpoint', () => {
  it('asks for one checkpoint 60 s after the window blurs', () => {
    cp.blur();
    vi.advanceTimersByTime(BLUR_CHECKPOINT_MS - 1);
    expect(run).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(run).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(BLUR_CHECKPOINT_MS * 3);
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('focus coming back cancels it', () => {
    cp.blur();
    vi.advanceTimersByTime(30_000);
    cp.cancel();
    vi.advanceTimersByTime(BLUR_CHECKPOINT_MS);
    expect(run).not.toHaveBeenCalled();
  });

  it('a second blur restarts the countdown', () => {
    cp.blur();
    vi.advanceTimersByTime(40_000);
    cp.blur();
    vi.advanceTimersByTime(40_000);
    expect(run).not.toHaveBeenCalled();
    vi.advanceTimersByTime(20_000);
    expect(run).toHaveBeenCalledTimes(1);
  });

  it('does nothing without a project, or when it closed meanwhile', () => {
    open = false;
    cp.blur();
    expect(cp.pending).toBe(false);
    open = true;
    cp.blur();
    open = false;
    vi.advanceTimersByTime(BLUR_CHECKPOINT_MS);
    expect(run).not.toHaveBeenCalled();
  });

  it('a failing checkpoint only logs', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    run.mockImplementation(() => Promise.reject(new Error('no history')));
    cp.blur();
    await vi.advanceTimersByTimeAsync(BLUR_CHECKPOINT_MS);
    expect(warn).toHaveBeenCalled();
    warn.mockRestore();
  });
});
