import { describe, expect, it, vi } from 'vitest';
import { FrameProbe, SAMPLE_CAP, percentile } from './perf';

describe('frame probe', () => {
  it('computes nearest-rank percentiles', () => {
    const values = Array.from({ length: 100 }, (_, i) => i + 1);
    expect(percentile(values, 95)).toBe(95);
    expect(percentile(values, 50)).toBe(50);
    expect(percentile([], 95)).toBe(0);
    expect(percentile([7], 95)).toBe(7);
  });

  it('keeps a capped window of samples', () => {
    const probe = new FrameProbe();
    for (let i = 0; i < SAMPLE_CAP + 10; i++) probe.add(i % 20);
    const s = probe.stats();
    expect(s.n).toBe(SAMPLE_CAP);
    expect(s.max).toBe(19);
    expect(s.p95).toBe(18);
  });

  it('stops the clock after the frame, not inside rAF (rendering runs after rAF callbacks)', async () => {
    const probe = new FrameProbe();
    const frames: Array<() => void> = [];
    const target = new EventTarget() as Window;
    const stop = probe.start(target, (cb) => frames.push(cb));
    let now = 100;
    const clock = vi.spyOn(performance, 'now').mockImplementation(() => now);
    target.dispatchEvent(new Event('keydown'));
    now = 103;
    frames.shift()!();
    expect(probe.samples).toEqual([]);
    now = 140;
    await new Promise((r) => setTimeout(r, 0));
    await vi.waitFor(() => expect(probe.samples).toEqual([40]));
    stop();
    clock.mockRestore();
  });
});
