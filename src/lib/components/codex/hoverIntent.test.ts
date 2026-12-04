import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CaretMention } from '../../editor/extensions/codex';
import { HOVER_INTENT_MS, startHoverIntent } from './hoverIntent';

const mark = (entryId: string): CaretMention => ({ entryId, from: 10, to: 20, line: 3 });

describe('hover intent', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('pins the intent at 150 ms', () => {
    expect(HOVER_INTENT_MS).toBe(150);
  });

  it('a dwell under 150 ms keeps the card (moving on cancels the takeover)', () => {
    const onRest = vi.fn();
    const armed = startHoverIntent(mark('sumiksrg'), onRest);
    vi.advanceTimersByTime(149);
    armed.cancel();
    vi.advanceTimersByTime(10_000);
    expect(onRest).not.toHaveBeenCalled();
  });

  it('resting 150 ms switches to the new mark, once', () => {
    const onRest = vi.fn();
    const m = mark('sumiksrg');
    startHoverIntent(m, onRest);
    vi.advanceTimersByTime(149);
    expect(onRest).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(onRest).toHaveBeenCalledTimes(1);
    expect(onRest).toHaveBeenCalledWith(m);
    vi.advanceTimersByTime(10_000);
    expect(onRest).toHaveBeenCalledTimes(1);
  });

  it('100 ms of rest must not take over (a 30 ms intent fires here and fails)', () => {
    const onRest = vi.fn();
    startHoverIntent(mark('sumiksrg'), onRest);
    vi.advanceTimersByTime(100);
    expect(onRest).not.toHaveBeenCalled();
  });
});
