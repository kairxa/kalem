import type { TransitionConfig } from 'svelte/transition';

const EASE_CSS = 'cubic-bezier(0.2, 0.7, 0.2, 1)';
const VIEW_FADE_MS = 350;
const SETTLE_MS = 260;

export function reducedMotion(): boolean {
  return typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
}

export function cubicBezier(x1: number, y1: number, x2: number, y2: number): (t: number) => number {
  const at = (a: number, b: number, s: number) => 3 * a * s * (1 - s) ** 2 + 3 * b * s * s * (1 - s) + s ** 3;
  const slope = (a: number, b: number, s: number) => 3 * a * (1 - s) ** 2 + 6 * (b - a) * s * (1 - s) + 3 * (1 - b) * s * s;
  return (t) => {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    let s = t;
    for (let i = 0; i < 8; i++) {
      const dx = at(x1, x2, s) - t;
      if (Math.abs(dx) < 1e-6) return at(y1, y2, s);
      const d = slope(x1, x2, s);
      if (Math.abs(d) < 1e-6) break;
      s -= dx / d;
    }
    let lo = 0;
    let hi = 1;
    s = t;
    for (let i = 0; i < 30; i++) {
      const x = at(x1, x2, s);
      if (Math.abs(x - t) < 1e-6) break;
      if (x < t) lo = s;
      else hi = s;
      s = (lo + hi) / 2;
    }
    return at(y1, y2, s);
  };
}

export const ease = cubicBezier(0.2, 0.7, 0.2, 1);

export function viewFade(
  _node: Element,
  { duration = VIEW_FADE_MS }: { duration?: number } = {},
  options: { direction?: 'in' | 'out' | 'both' } = {},
): TransitionConfig {
  if (reducedMotion() || typeof _node.animate !== 'function') return { duration: 0 };
  const out = options.direction === 'out';
  return { duration, easing: ease, css: (t) => `opacity: ${t}${out ? '; pointer-events: none' : ''}` };
}

export function captureRects(root: ParentNode | null | undefined): Map<string, DOMRect> {
  const rects = new Map<string, DOMRect>();
  root?.querySelectorAll<HTMLElement>('[data-flip-id]').forEach((el) => rects.set(el.dataset.flipId!, el.getBoundingClientRect()));
  return rects;
}

export function playFlip(root: ParentNode | null | undefined, before: Map<string, DOMRect>, duration = SETTLE_MS): Animation[] {
  if (!root || reducedMotion()) return [];
  const played: Animation[] = [];
  root.querySelectorAll<HTMLElement>('[data-flip-id]').forEach((el) => {
    const old = before.get(el.dataset.flipId!);
    if (!old || typeof el.animate !== 'function') return;
    const now = el.getBoundingClientRect();
    const dx = old.left - now.left;
    const dy = old.top - now.top;
    if (Math.abs(dx) < 1 && Math.abs(dy) < 1) return;
    played.push(el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration, easing: EASE_CSS }));
  });
  return played;
}

export const UNFOLD_MS = 220;

export function unfold(node: HTMLElement, { duration = UNFOLD_MS }: { duration?: number } = {}): TransitionConfig {
  if (reducedMotion() || typeof node.animate !== 'function') return { duration: 0 };
  const h = node.offsetHeight;
  return { duration, easing: ease, css: (t) => `overflow: hidden; height: ${t * h}px; opacity: ${t}` };
}
