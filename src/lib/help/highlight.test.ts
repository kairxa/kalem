import { afterEach, describe, expect, it, vi } from 'vitest';

import { highlight, SHOW_RING_ATTR, waitForTarget } from './highlight';

afterEach(() => {
  vi.useRealTimers();
  document.body.innerHTML = '';
});

describe('waitForTarget', () => {
  it('resolves at once when the target is already there', async () => {
    document.body.innerHTML = '<button data-testid="x">X</button>';
    await expect(waitForTarget('[data-testid="x"]')).resolves.toBe(document.querySelector('[data-testid="x"]'));
  });

  it('waits for a target that renders late', async () => {
    const p = waitForTarget('[data-testid="late"]', 1000);
    document.body.innerHTML = '<button data-testid="late">L</button>';
    await expect(p).resolves.toBe(document.querySelector('[data-testid="late"]'));
  });

  it('resolves null when nothing renders in time', async () => {
    await expect(waitForTarget('[data-testid="missing"]', 20)).resolves.toBeNull();
  });
});

describe('highlight', () => {
  it('scrolls, focuses and rings, then clears the ring', () => {
    vi.useFakeTimers();
    document.body.innerHTML = '<button data-testid="x">X</button>';
    const el = document.querySelector<HTMLElement>('[data-testid="x"]')!;
    const scroll = vi.fn();
    el.scrollIntoView = scroll;
    highlight(el, { focus: true });
    expect(scroll).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(el);
    expect(el.getAttribute(SHOW_RING_ATTR)).toBe('');
    vi.advanceTimersByTime(2000);
    expect(el.hasAttribute(SHOW_RING_ATTR)).toBe(false);
  });

  it('under reduced motion the ring sits still for 1.5 s', () => {
    vi.useFakeTimers();
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    try {
      document.body.innerHTML = '<button data-testid="x">X</button>';
      const el = document.querySelector<HTMLElement>('[data-testid="x"]')!;
      highlight(el, { focus: false });
      vi.advanceTimersByTime(1400);
      expect(el.hasAttribute(SHOW_RING_ATTR)).toBe(true);
      vi.advanceTimersByTime(300);
      expect(el.hasAttribute(SHOW_RING_ATTR)).toBe(false);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('leaves the keys alone when the place says the target is not focusable', () => {
    vi.useFakeTimers();
    document.body.innerHTML = '<section data-testid="v">V</section><button data-testid="b">B</button>';
    const section = document.querySelector<HTMLElement>('[data-testid="v"]')!;
    const button = document.querySelector<HTMLElement>('[data-testid="b"]')!;
    button.focus();
    highlight(section, { focus: false });
    expect(document.activeElement).toBe(button);
    expect(section.getAttribute(SHOW_RING_ATTR)).toBe('');
  });
});
