export const SAMPLE_CAP = 300;

export function percentile(values: readonly number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const rank = Math.ceil((p / 100) * sorted.length) - 1;
  return sorted[Math.min(sorted.length - 1, Math.max(0, rank))];
}

export interface FrameStats {
  n: number;
  p50: number;
  p95: number;
  max: number;
  last: number;
}

export class FrameProbe {
  samples: number[] = [];

  add(ms: number): void {
    this.samples.push(ms);
    if (this.samples.length > SAMPLE_CAP) this.samples.splice(0, this.samples.length - SAMPLE_CAP);
  }

  stats(): FrameStats {
    const s = this.samples;
    return {
      n: s.length,
      p50: percentile(s, 50),
      p95: percentile(s, 95),
      max: s.length ? Math.max(...s) : 0,
      last: s.at(-1) ?? 0,
    };
  }

  clear(): void {
    this.samples = [];
  }

  record(t0: number): void {
    const dt = performance.now() - t0;
    this.add(dt);
    try {
      performance.measure('kalem:key→frame', { start: t0, duration: dt });
      performance.clearMeasures('kalem:key→frame');
    } catch {
    }
  }

  start(target: Window = window, raf: (cb: () => void) => unknown = (cb) => requestAnimationFrame(cb)): () => void {
    const channel = new MessageChannel();
    channel.port1.onmessage = (e: MessageEvent<number>) => this.record(e.data);
    const onKey = () => {
      const t0 = performance.now();
      raf(() => channel.port2.postMessage(t0));
    };
    target.addEventListener('keydown', onKey, true);
    return () => {
      target.removeEventListener('keydown', onKey, true);
      channel.port1.close();
    };
  }
}

export const frameProbe = new FrameProbe();
