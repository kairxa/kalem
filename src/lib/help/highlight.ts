export const SHOW_RING_ATTR = 'data-show-ring';

const RING_MS = 1200;
const RING_REDUCED_MS = 1500;

function reducedMotion(): boolean {
  return typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

export function waitForTarget(selector: string, timeoutMs = 2000): Promise<HTMLElement | null> {
  const found = document.querySelector<HTMLElement>(selector);
  if (found) return Promise.resolve(found);
  return new Promise((resolve) => {
    const done = (el: HTMLElement | null) => {
      observer.disconnect();
      clearTimeout(timer);
      resolve(el);
    };
    const observer = new MutationObserver(() => {
      const el = document.querySelector<HTMLElement>(selector);
      if (el) done(el);
    });
    observer.observe(document.body, { childList: true, subtree: true });
    const timer = setTimeout(() => done(document.querySelector<HTMLElement>(selector)), timeoutMs);
  });
}

export function waitForGone(selector: string, timeoutMs = 2000): Promise<void> {
  if (!document.querySelector(selector)) return Promise.resolve();
  return new Promise((resolve) => {
    const done = () => {
      observer.disconnect();
      clearTimeout(timer);
      resolve();
    };
    const observer = new MutationObserver(() => {
      if (!document.querySelector(selector)) done();
    });
    observer.observe(document.body, { childList: true, subtree: true });
    const timer = setTimeout(done, timeoutMs);
  });
}

export function highlight(el: HTMLElement, opts: { focus: boolean }): void {
  el.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  if (opts.focus) el.focus({ preventScroll: true });
  const was = el.getAttribute(SHOW_RING_ATTR);
  el.setAttribute(SHOW_RING_ATTR, '');
  if (was !== null) void el.offsetWidth;
  clearTimeout(ringTimers.get(el));
  ringTimers.set(
    el,
    setTimeout(
      () => {
        ringTimers.delete(el);
        if (document.contains(el)) el.removeAttribute(SHOW_RING_ATTR);
      },
      (reducedMotion() ? RING_REDUCED_MS : RING_MS) + 100,
    ),
  );
}

const ringTimers = new WeakMap<HTMLElement, ReturnType<typeof setTimeout>>();
