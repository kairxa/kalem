import type { ActionReturn } from 'svelte/action';

export function autosize(el: HTMLTextAreaElement, _value?: unknown): ActionReturn<unknown> {
  const fit = () => {
    el.style.height = 'auto';
    if (el.scrollHeight > 0) el.style.height = `${el.scrollHeight}px`;
  };
  el.addEventListener('input', fit);
  requestAnimationFrame(fit);
  let width = -1;
  let frame = 0;
  const ro =
    typeof ResizeObserver === 'function'
      ? new ResizeObserver((list) => {
          const w = list[list.length - 1].contentRect.width;
          if (w === width) return;
          const first = width < 0;
          width = w;
          if (first || frame) return;
          frame = requestAnimationFrame(() => {
            frame = 0;
            fit();
          });
        })
      : null;
  ro?.observe(el);
  return {
    update: () => requestAnimationFrame(fit),
    destroy: () => {
      el.removeEventListener('input', fit);
      ro?.disconnect();
      cancelAnimationFrame(frame);
    },
  };
}
