import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ipc, type VibrancyResult } from '../ipc';
import { engineOf, glass, REFRACT_ID, resetGlassForTests, syncGlass } from './glass.svelte';

const root = document.documentElement;
let answer: VibrancyResult | Error;
let calls: [string, boolean][];
let reducedNow = false;
const listeners = new Set<() => void>();

function setReduced(on: boolean) {
  reducedNow = on;
  for (const l of listeners) l();
}

beforeEach(() => {
  resetGlassForTests();
  calls = [];
  answer = { applied: 'mica', reason: null };
  reducedNow = false;
  listeners.clear();
  vi.spyOn(ipc, 'windowVibrancySet').mockImplementation(async (effect, dark) => {
    calls.push([effect, dark]);
    if (effect === 'none') return { applied: 'none', reason: null };
    if (answer instanceof Error) throw answer;
    return answer;
  });
  vi.stubGlobal('matchMedia', (q: string) => ({
    media: q,
    get matches() {
      return q.includes('reduced-transparency') && reducedNow;
    },
    addEventListener: (_: string, l: () => void) => listeners.add(l),
    removeEventListener: (_: string, l: () => void) => listeners.delete(l),
  }));
  root.dataset.engine = 'chromium';
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  resetGlassForTests();
});

describe('syncGlass', () => {
  it('a glass theme asks Rust for Mica once and goes live', async () => {
    await syncGlass(true, true);
    expect(calls).toEqual([['mica', true]]);
    expect(root.dataset.glass).toBe('on');
    expect(glass).toEqual({ wanted: true, live: true, reason: null });
    await syncGlass(true, true);
    expect(calls).toHaveLength(1);
    expect(root.dataset.glass).toBe('on');
  });

  it('is solid while Rust hasn\'t answered', async () => {
    const p = syncGlass(true, true);
    expect(root.dataset.glass).toBe('off');
    expect(glass.live).toBe(false);
    await p;
    expect(root.dataset.glass).toBe('on');
  });

  it('another tint asks again, once', async () => {
    await syncGlass(true, true);
    await syncGlass(true, false);
    await syncGlass(true, false);
    expect(calls).toEqual([
      ['mica', true],
      ['mica', false],
    ]);
  });

  it('leaving glass clears the window once and removes data-glass', async () => {
    await syncGlass(true, true);
    await syncGlass(false, true);
    expect(calls).toEqual([
      ['mica', true],
      ['none', true],
    ]);
    expect(root.hasAttribute('data-glass')).toBe(false);
    expect(glass).toEqual({ wanted: false, live: false, reason: null });
    await syncGlass(false, false);
    expect(calls).toHaveLength(2);
  });

  it('a theme without glass never calls Rust', async () => {
    await syncGlass(false, true);
    await syncGlass(false, false);
    expect(calls).toEqual([]);
    expect(root.hasAttribute('data-glass')).toBe(false);
  });

  for (const [result, reason] of [
    [{ applied: 'none', reason: 'unsupported' }, 'unsupported'],
    [{ applied: 'none', reason: 'transparency_off' }, 'transparency_off'],
    [{ applied: 'none', reason: 'failed: DwmSetWindowAttribute' }, 'failed'],
    [new Error('ipc down'), 'failed'],
  ] as const) {
    it(`solid with reason ${reason} for ${result instanceof Error ? 'a rejection' : JSON.stringify(result)}`, async () => {
      answer = result as VibrancyResult | Error;
      await syncGlass(true, true);
      expect(root.dataset.glass).toBe('off');
      expect(glass).toEqual({ wanted: true, live: false, reason });
    });
  }

  it('acrylic and macOS vibrancy count as live', async () => {
    for (const applied of ['acrylic', 'vibrancy'] as const) {
      resetGlassForTests();
      answer = { applied, reason: null };
      await syncGlass(true, true);
      expect(root.dataset.glass).toBe('on');
    }
  });

  it('prefers-reduced-transparency: solid with reason reduced, live again when cleared, no IPC', async () => {
    reducedNow = true;
    await syncGlass(true, true);
    expect(root.dataset.glass).toBe('off');
    expect(glass.reason).toBe('reduced');
    setReduced(false);
    expect(root.dataset.glass).toBe('on');
    expect(glass).toEqual({ wanted: true, live: true, reason: null });
    setReduced(true);
    expect(root.dataset.glass).toBe('off');
    expect(calls).toHaveLength(1);
  });

  it('a late answer for a theme already left is dropped', async () => {
    let release!: (r: VibrancyResult) => void;
    vi.mocked(ipc.windowVibrancySet).mockImplementationOnce(async (effect, dark) => {
      calls.push([effect, dark]);
      return new Promise<VibrancyResult>((r) => (release = r));
    });
    const first = syncGlass(true, true);
    await syncGlass(false, true);
    release({ applied: 'mica', reason: null });
    await first;
    expect(root.hasAttribute('data-glass')).toBe(false);
    expect(glass.live).toBe(false);
    expect(calls).toEqual([
      ['mica', true],
      ['none', true],
    ]);
  });

  it('never throws, even when the IPC wrapper throws at once', async () => {
    vi.mocked(ipc.windowVibrancySet).mockImplementation(() => {
      throw new Error('boom');
    });
    await expect(syncGlass(true, true)).resolves.toBeUndefined();
    expect(glass.reason).toBe('failed');
    await expect(syncGlass(false, true)).resolves.toBeUndefined();
  });
});

describe('the refraction rim', () => {
  it('injects its SVG filter once, hidden and zero-size, on Chromium only', async () => {
    await syncGlass(true, true);
    const filter = document.getElementById(REFRACT_ID)!;
    expect(filter.tagName.toLowerCase()).toBe('filter');
    const svg = filter.closest('svg')!;
    expect(svg.getAttribute('aria-hidden')).toBe('true');
    expect(svg.getAttribute('width')).toBe('0');
    await syncGlass(true, false);
    expect(document.querySelectorAll(`#${REFRACT_ID}`)).toHaveLength(1);

    resetGlassForTests();
    root.dataset.engine = 'webkit';
    await syncGlass(true, true);
    expect(root.dataset.glass).toBe('on');
    expect(document.getElementById(REFRACT_ID)).toBeNull();
  });

  it('engineOf: WebView2 and Chrome are chromium; WebKitGTK and Safari webkit', () => {
    expect(engineOf('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36 Edg/141.0.0.0')).toBe('chromium');
    expect(engineOf('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15')).toBe('webkit');
    expect(engineOf('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)')).toBe('webkit');
  });
});
