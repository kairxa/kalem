export interface LongPressOptions {
  onPress: () => void;
  enabled?: boolean;
  delayMs?: number;
}

const DEFAULT_DELAY_MS = 450;
const MOVE_SLOP_PX = 10;
const CLICK_SUPPRESS_MS = 600;
const IGNORE_TARGET = 'input, textarea, [contenteditable], [role="menu"], [data-sortable-handle], [data-no-longpress]';

export function longPress(node: HTMLElement, initial: LongPressOptions) {
  let opts = initial;
  let timer: ReturnType<typeof setTimeout> | null = null;
  let activeId: number | null = null;
  let startX = 0;
  let startY = 0;
  let suppressUntil = 0;

  function clear(): void {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    activeId = null;
  }

  function onPointerDown(e: PointerEvent): void {
    if (opts.enabled === false) return;
    if (e.pointerType !== 'touch' || !e.isPrimary) return;
    const target = e.target as Element | null;
    if (target?.closest(IGNORE_TARGET)) return;
    clear();
    activeId = e.pointerId;
    startX = e.clientX;
    startY = e.clientY;
    const delay = opts.delayMs ?? DEFAULT_DELAY_MS;
    timer = setTimeout(() => {
      timer = null;
      activeId = null;
      suppressUntil = Date.now() + CLICK_SUPPRESS_MS;
      opts.onPress();
    }, delay);
  }

  function onPointerMove(e: PointerEvent): void {
    if (activeId === null || e.pointerId !== activeId) return;
    if (Math.hypot(e.clientX - startX, e.clientY - startY) > MOVE_SLOP_PX) clear();
  }

  function onPointerEnd(e: PointerEvent): void {
    if (activeId !== null && e.pointerId === activeId) clear();
  }

  function onScroll(): void {
    clear();
  }

  function onClickCapture(e: MouseEvent): void {
    if (Date.now() < suppressUntil) {
      const target = e.target as Element | null;
      if (target?.closest(IGNORE_TARGET)) {
        suppressUntil = 0;
        return;
      }
      suppressUntil = 0;
      e.preventDefault();
      e.stopPropagation();
    }
  }

  function onContextMenu(e: MouseEvent): void {
    if (activeId !== null || Date.now() < suppressUntil) {
      e.preventDefault();
    }
  }

  node.addEventListener('pointerdown', onPointerDown);
  node.addEventListener('pointermove', onPointerMove);
  node.addEventListener('pointerup', onPointerEnd);
  node.addEventListener('pointercancel', onPointerEnd);
  node.addEventListener('click', onClickCapture, true);
  node.addEventListener('contextmenu', onContextMenu);
  window.addEventListener('scroll', onScroll, true);

  return {
    update(next: LongPressOptions) {
      opts = next;
      if (opts.enabled === false) clear();
    },
    destroy() {
      clear();
      node.removeEventListener('pointerdown', onPointerDown);
      node.removeEventListener('pointermove', onPointerMove);
      node.removeEventListener('pointerup', onPointerEnd);
      node.removeEventListener('pointercancel', onPointerEnd);
      node.removeEventListener('click', onClickCapture, true);
      node.removeEventListener('contextmenu', onContextMenu);
      window.removeEventListener('scroll', onScroll, true);
    },
  };
}
