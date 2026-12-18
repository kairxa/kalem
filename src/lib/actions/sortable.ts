import type { ActionReturn } from 'svelte/action';
import type { DropPosition } from '../stores/tree';
import { clearSelectionIn, holdNative } from './holdNative';

export interface SortableOptions {
  onDrop: (dragId: string, targetId: string, pos: DropPosition) => void;
  canDrop?: (dragId: string, targetId: string, pos: DropPosition) => boolean;
  threshold?: number;
  disabled?: boolean;
  layout?: 'list' | 'grid';
}

export interface DropTarget {
  id: string;
  pos: DropPosition;
  row: HTMLElement;
}

export const DRAG_THRESHOLD = 5;
const EDGE = 28;
const GHOST_OFFSET = 14;
const SLACK = 12;

type Box = Pick<DOMRect, 'left' | 'right' | 'top' | 'bottom'>;

function inside(area: Box, x: number, y: number): boolean {
  return x >= area.left && x < area.right && y >= area.top && y < area.bottom;
}

function rowAt(rows: HTMLElement[], y: number): HTMLElement | undefined {
  let lo = 0;
  let hi = rows.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const b = rows[mid].getBoundingClientRect();
    if (y < b.top) hi = mid - 1;
    else if (y >= b.bottom) lo = mid + 1;
    else return rows[mid];
  }
  return undefined;
}

export function hitTest(rows: HTMLElement[], y: number): DropTarget | null {
  if (rows.length === 0) return null;
  let row = rowAt(rows, y);
  let rel: number;
  if (row) {
    const b = row.getBoundingClientRect();
    rel = b.height > 0 ? (y - b.top) / b.height : 0.5;
  } else {
    const first = rows[0].getBoundingClientRect();
    row = y < first.top ? rows[0] : rows[rows.length - 1];
    rel = y < first.top ? 0 : 1;
  }
  const id = row.dataset.sortableId!;
  if (row.hasAttribute('data-sortable-folder')) {
    if (rel < 0.25) return { id, pos: 'before', row };
    if (rel <= 0.75) return { id, pos: 'inside', row };
    if (row.hasAttribute('data-sortable-expanded')) {
      const next = rows[rows.indexOf(row) + 1];
      if (next && Number(next.dataset.sortableDepth ?? 0) > Number(row.dataset.sortableDepth ?? 0)) {
        return { id: next.dataset.sortableId!, pos: 'before', row: next };
      }
    }
    return { id, pos: 'after', row };
  }
  return { id, pos: rel < 0.5 ? 'before' : 'after', row };
}

const GRID_GUTTER = 12;

export function gridHitTest(cards: HTMLElement[], x: number, y: number): DropTarget | null {
  if (cards.length === 0) return null;
  const boxes = cards.map((el) => ({ el, b: el.getBoundingClientRect() }));
  const dist = (b: DOMRect) => Math.hypot(Math.max(b.left - x, 0, x - b.right), Math.max(b.top - y, 0, y - b.bottom));
  const under = boxes.find(({ b }) => x >= b.left && x < b.right && y >= b.top && y < b.bottom);
  const sameRow = boxes.filter(({ b }) => y >= b.top && y < b.bottom);
  const pool = under ? [under] : sameRow.length ? sameRow : boxes;
  const hit = pool.reduce((best, cur) => (dist(cur.b) < dist(best.b) ? cur : best));
  const id = hit.el.dataset.sortableId!;
  if (hit.el.hasAttribute('data-sortable-inside')) return { id, pos: 'inside', row: hit.el };
  return { id, pos: x < hit.b.left + hit.b.width / 2 ? 'before' : 'after', row: hit.el };
}

interface SortableDrag {
  id: string;
  row: HTMLElement;
  pointerId: number;
  pointerType: string;
  captureEl?: Element;
  x: number;
  y: number;
  dx: number;
  dy: number;
  active: boolean;
  ghost?: HTMLElement;
  indicator?: HTMLElement;
  target: DropTarget | null;
}

function captureHandle(handle: Element | null, pointerId: number): Element | undefined {
  if (!handle || typeof handle.setPointerCapture !== 'function') return undefined;
  try {
    handle.setPointerCapture(pointerId);
    return handle;
  } catch {
    return undefined;
  }
}

function releaseHandle(captureEl: Element | undefined, pointerId: number) {
  if (!captureEl || typeof captureEl.releasePointerCapture !== 'function') return;
  try {
    captureEl.releasePointerCapture(pointerId);
  } catch {
    void 0;
  }
}

function createGhost(row: HTMLElement, layout: SortableOptions['layout']): HTMLElement {
  const b = row.getBoundingClientRect();
  const ghost = row.cloneNode(true) as HTMLElement;
  for (const el of [ghost, ...ghost.querySelectorAll('*')]) {
    for (const attr of ['id', 'role', 'tabindex', 'data-testid', 'data-sortable-id', 'data-node-id']) el.removeAttribute(attr);
  }
  ghost.setAttribute('aria-hidden', 'true');
  ghost.classList.add('sortable-ghost');
  const width = layout === 'grid' ? { width: `${b.width}px`, height: `${b.height}px` } : { width: 'max-content', maxWidth: `${b.width}px` };
  Object.assign(ghost.style, { position: 'fixed', left: '0', top: '0', ...width, margin: '0', pointerEvents: 'none', zIndex: '1000' });
  document.body.append(ghost);
  return ghost;
}

function createIndicator(container: HTMLElement, layout: SortableOptions['layout']): HTMLElement {
  const indicator = document.createElement('div');
  indicator.className = layout === 'grid' ? 'sortable-indicator grid' : 'sortable-indicator';
  indicator.setAttribute('data-testid', 'drop-indicator');
  Object.assign(indicator.style, { position: 'absolute', pointerEvents: 'none', display: 'none' });
  container.append(indicator);
  return indicator;
}

function positionIndicator(container: HTMLElement, ind: HTMLElement, target: DropTarget | null, layout: SortableOptions['layout']) {
  if (!target) {
    ind.style.display = 'none';
    return;
  }
  const c = container.getBoundingClientRect();
  const r = target.row.getBoundingClientRect();
  const top = r.top - c.top + container.scrollTop;
  ind.dataset.pos = target.pos;
  ind.style.display = 'block';
  if (layout === 'grid') {
    const edge = target.pos === 'before' ? r.left - GRID_GUTTER - 1 : r.right + GRID_GUTTER - 1;
    const whole = target.pos === 'inside';
    Object.assign(ind.style, {
      left: `${(whole ? r.left : edge) - c.left + container.scrollLeft}px`,
      top: `${top}px`,
      width: whole ? `${r.width}px` : '2px',
      height: `${r.height}px`,
    });
    return;
  }
  const indent = parseFloat(getComputedStyle(target.row).paddingLeft) || 0;
  ind.style.left = `${r.left - c.left + (target.pos === 'inside' ? 0 : indent)}px`;
  ind.style.width = `${r.width - (target.pos === 'inside' ? 0 : indent)}px`;
  if (target.pos === 'inside') {
    ind.style.top = `${top}px`;
    ind.style.height = `${r.height}px`;
  } else {
    ind.style.top = `${top + (target.pos === 'after' ? r.height : 0) - 1}px`;
    ind.style.height = '2px';
  }
}

function swallowClickOnce(container: HTMLElement) {
  const swallow = (ev: Event) => {
    ev.stopPropagation();
    ev.preventDefault();
  };
  container.addEventListener('click', swallow, { capture: true, once: true });
  setTimeout(() => container.removeEventListener('click', swallow, { capture: true }), 0);
}

export function sortable(container: HTMLElement, options: SortableOptions): ActionReturn<SortableOptions> {
  let opts = options;
  let drag: SortableDrag | null = null;
  let release: (() => void) | null = null;

  const rows = () => Array.from(container.querySelectorAll<HTMLElement>('[data-sortable-id]'));
  const scroller = () => container.closest<HTMLElement>('[data-sortable-scroll]') ?? container;
  const dropArea = (): Box => {
    const s = scroller().getBoundingClientRect();
    const c = container.getBoundingClientRect();
    return { left: s.left, right: s.right, top: Math.max(s.top, c.top - SLACK), bottom: Math.min(s.bottom, c.bottom + SLACK) };
  };

  function onPointerDown(e: PointerEvent) {
    if (e.button !== 0 || opts.disabled || drag) return;
    if (e.shiftKey || e.ctrlKey || e.metaKey) return;
    const el = e.target as Element;
    const handle = el.closest('[data-sortable-handle]');
    if (e.pointerType === 'touch' && !handle) return;
    if (!handle && el.closest('[data-no-drag], input, textarea')) return;
    const row = el.closest<HTMLElement>('[data-sortable-id]');
    if (!row || !container.contains(row) || row.dataset.dragDisabled === 'true') return;
    const b = row.getBoundingClientRect();
    drag = {
      id: row.dataset.sortableId!,
      row,
      pointerId: e.pointerId,
      pointerType: e.pointerType,
      captureEl: captureHandle(handle, e.pointerId),
      x: e.clientX,
      y: e.clientY,
      dx: e.clientX - b.left,
      dy: e.clientY - b.top,
      active: false,
      target: null,
    };
    release = holdNative();
    window.addEventListener('pointermove', onPointerMove);
    window.addEventListener('pointerup', onPointerUp);
    window.addEventListener('pointercancel', onPointerCancel);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('blur', cancel);
  }

  function begin() {
    if (!drag) return;
    drag.active = true;
    clearSelectionIn(container);
    drag.ghost = createGhost(drag.row, opts.layout);
    drag.indicator = createIndicator(container, opts.layout);
    drag.row.classList.add('sortable-source');
    document.body.classList.add('is-sorting');
  }

  function onPointerMove(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointerId) return;
    if (drag.pointerType !== 'touch' && (e.buttons & 1) === 0) return cancel();
    if (!drag.active) {
      if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < (opts.threshold ?? DRAG_THRESHOLD)) return;
      begin();
    }
    e.preventDefault();
    drag.ghost!.style.transform = `translate(${e.clientX - drag.dx + GHOST_OFFSET}px, ${e.clientY - drag.dy + GHOST_OFFSET}px)`;
    const s = scroller();
    const b = s.getBoundingClientRect();
    if (e.clientY < b.top + EDGE) s.scrollTop -= 8;
    else if (e.clientY > b.bottom - EDGE) s.scrollTop += 8;

    const within = inside(dropArea(), e.clientX, e.clientY);
    const hit = !within ? null : opts.layout === 'grid' ? gridHitTest(rows(), e.clientX, e.clientY) : hitTest(rows(), e.clientY);
    const ok = hit && hit.id !== drag.id && (opts.canDrop?.(drag.id, hit.id, hit.pos) ?? true);
    drag.target = ok ? hit : null;
    if (drag.indicator) positionIndicator(container, drag.indicator, drag.target, opts.layout);
  }

  function onPointerUp(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointerId) return;
    const { active, target, id } = drag;
    cleanup();
    if (!active) return;
    swallowClickOnce(container);
    if (target) opts.onDrop(id, target.id, target.pos);
  }

  function onPointerCancel(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointerId) return;
    cleanup();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && drag?.active) {
      e.preventDefault();
      e.stopPropagation();
      cancel();
    }
  }

  function cancel() {
    cleanup();
  }

  function cleanup() {
    window.removeEventListener('pointermove', onPointerMove);
    window.removeEventListener('pointerup', onPointerUp);
    window.removeEventListener('pointercancel', onPointerCancel);
    window.removeEventListener('keydown', onKey, true);
    window.removeEventListener('blur', cancel);
    release?.();
    release = null;
    if (drag) {
      releaseHandle(drag.captureEl, drag.pointerId);
      drag.ghost?.remove();
      drag.indicator?.remove();
      drag.row.classList.remove('sortable-source');
    }
    document.body.classList.remove('is-sorting');
    drag = null;
  }

  container.addEventListener('pointerdown', onPointerDown);
  return {
    update(next) {
      opts = next;
    },
    destroy() {
      cleanup();
      container.removeEventListener('pointerdown', onPointerDown);
    },
  };
}
