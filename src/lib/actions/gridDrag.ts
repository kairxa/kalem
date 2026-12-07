import type { ActionReturn } from 'svelte/action';
import { DRAG_THRESHOLD } from './sortable';
import { clearSelectionIn, holdNative } from './holdNative';

export interface DragCard {
  id: string;
  row: string;
}

export interface DragTarget {
  column: string;
  row: string;
  at: { id: string; pos: 'before' | 'after' } | null;
}

export type DropMode = 'move' | 'add';

export interface GridDragOptions {
  onDrop: (card: DragCard, target: DragTarget, mode: DropMode) => void;
  onStart?: () => void;
  disabled?: boolean;
}

interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface CellBox extends Box {
  el: HTMLElement;
  column: string;
  row: string;
  cards: { id: string; top: number; bottom: number }[];
}

const EDGE = 40;
const STEP = 14;
const GHOST_OFFSET = 12;

export const dropMode = (shift: boolean): DropMode => (shift ? 'add' : 'move');

export function cellAt(cells: readonly CellBox[], x: number, y: number): CellBox | null {
  return cells.find((c) => x >= c.left && x < c.right && y >= c.top && y < c.bottom) ?? null;
}

export function slotAt(cards: CellBox['cards'], y: number): DragTarget['at'] {
  for (const c of cards) if (y < (c.top + c.bottom) / 2) return { id: c.id, pos: 'before' };
  const last = cards.at(-1);
  return last ? { id: last.id, pos: 'after' } : null;
}

export function indicatorY(cell: CellBox, at: DragTarget['at']): number {
  if (!at) return cell.top + 10;
  const card = cell.cards.find((c) => c.id === at.id);
  if (!card) return cell.top + 10;
  return at.pos === 'before' ? card.top - 5 : card.bottom + 3;
}

interface ActiveGridDrag {
  card: DragCard;
  el: HTMLElement;
  x: number;
  y: number;
  dx: number;
  dy: number;
  active: boolean;
  shift: boolean;
  cells: CellBox[];
  ghost?: HTMLElement;
  indicator?: HTMLElement;
  over: CellBox | null;
  target: DragTarget | null;
  lastX: number;
  lastY: number;
  armed: boolean;
}

function measureCellArea(scroller: HTMLElement): Box {
  const s = scroller.getBoundingClientRect();
  const box = { left: s.left, top: s.top, right: s.right, bottom: s.bottom };
  const left = scroller.querySelector<HTMLElement>('[data-drag-cover="left"]');
  const top = scroller.querySelector<HTMLElement>('[data-drag-cover="top"]');
  if (left) box.left = Math.max(box.left, left.getBoundingClientRect().right);
  if (top) box.top = Math.max(box.top, top.getBoundingClientRect().bottom);
  return box;
}

function measureGridCells(scroller: HTMLElement, skip: HTMLElement): CellBox[] {
  const s = scroller.getBoundingClientRect();
  const ox = scroller.scrollLeft - s.left;
  const oy = scroller.scrollTop - s.top;
  return Array.from(scroller.querySelectorAll<HTMLElement>('[data-grid-cell]')).map((el) => {
    const b = el.getBoundingClientRect();
    const cards = Array.from(el.querySelectorAll<HTMLElement>('[data-grid-card]'))
      .filter((c) => c !== skip)
      .map((c) => {
        const r = c.getBoundingClientRect();
        return { id: c.dataset.id!, top: r.top + oy, bottom: r.bottom + oy };
      });
    return { el, column: el.dataset.column!, row: el.dataset.plotline!, left: b.left + ox, right: b.right + ox, top: b.top + oy, bottom: b.bottom + oy, cards };
  });
}

function createGridGhost(el: HTMLElement): HTMLElement {
  const b = el.getBoundingClientRect();
  const ghost = el.cloneNode(true) as HTMLElement;
  for (const node of [ghost, ...ghost.querySelectorAll('*')]) {
    for (const attr of ['id', 'role', 'tabindex', 'data-testid', 'data-grid-card', 'data-flip-id', 'data-id', 'aria-label']) node.removeAttribute(attr);
  }
  ghost.setAttribute('aria-hidden', 'true');
  ghost.classList.add('grid-ghost');
  Object.assign(ghost.style, { position: 'fixed', left: '0', top: '0', width: `${b.width}px`, margin: '0', pointerEvents: 'none', zIndex: '1000' });
  document.body.append(ghost);
  return ghost;
}

function createGridIndicator(host: HTMLElement): HTMLElement {
  const indicator = document.createElement('div');
  indicator.className = 'grid-drop-indicator';
  indicator.setAttribute('data-testid', 'plot-drop-indicator');
  indicator.setAttribute('aria-hidden', 'true');
  Object.assign(indicator.style, { position: 'absolute', pointerEvents: 'none', display: 'none' });
  host.append(indicator);
  return indicator;
}

function positionGridIndicator(scroller: HTMLElement, host: HTMLElement, ind: HTMLElement, cell: CellBox, target: DragTarget, shift: boolean) {
  cell.el.setAttribute('data-drop', 'true');
  cell.el.setAttribute('data-drop-mode', dropMode(shift));
  ind.dataset.mode = dropMode(shift);
  const hs = host.getBoundingClientRect();
  const s = scroller.getBoundingClientRect();
  const offX = hs.left - s.left + scroller.scrollLeft;
  const offY = hs.top - s.top + scroller.scrollTop;
  const a = measureCellArea(scroller);
  const minX = a.left - s.left + scroller.scrollLeft;
  const minY = a.top - s.top + scroller.scrollTop;
  const left = Math.max(cell.left + 10, minX);
  const width = cell.right - 10 - left;
  const y = indicatorY(cell, target.at);
  if (width <= 0 || y < minY) {
    ind.style.display = 'none';
    return;
  }
  Object.assign(ind.style, {
    display: 'block',
    left: `${left - offX}px`,
    width: `${width}px`,
    top: `${y - offY}px`,
    height: '2px',
  });
}

function autoScrollGrid(scroller: HTMLElement, drag: ActiveGridDrag, x: number, y: number) {
  const b = measureCellArea(scroller);
  const inEdge = y < b.top + EDGE || y > b.bottom - EDGE || x < b.left + EDGE || x > b.right - EDGE;
  if (!drag.armed) {
    drag.armed = !inEdge;
    return;
  }
  if (y < b.top + EDGE) scroller.scrollTop -= STEP;
  else if (y > b.bottom - EDGE) scroller.scrollTop += STEP;
  if (x < b.left + EDGE) scroller.scrollLeft -= STEP;
  else if (x > b.right - EDGE) scroller.scrollLeft += STEP;
}

function swallowClickOnce(scroller: HTMLElement) {
  const swallow = (ev: Event) => {
    ev.stopPropagation();
    ev.preventDefault();
  };
  scroller.addEventListener('click', swallow, { capture: true, once: true });
  setTimeout(() => scroller.removeEventListener('click', swallow, { capture: true }), 0);
}

function createPendingGridDrag(e: PointerEvent, scroller: HTMLElement): ActiveGridDrag | null {
  const t = e.target as Element;
  const handle = t.closest('[data-sortable-handle]');
  if (e.pointerType === 'touch' && !handle) return null;
  if (!handle && t.closest('[data-no-drag], input, textarea, button')) return null;
  const el = t.closest<HTMLElement>('[data-grid-card]');
  const cell = el?.closest<HTMLElement>('[data-grid-cell]');
  if (!el || !cell || !scroller.contains(el)) return null;
  const b = el.getBoundingClientRect();
  return {
    card: { id: el.dataset.id!, row: cell.dataset.plotline! },
    el,
    x: e.clientX,
    y: e.clientY,
    dx: e.clientX - b.left,
    dy: e.clientY - b.top,
    active: false,
    shift: e.shiftKey,
    cells: [],
    over: null,
    target: null,
    lastX: e.clientX,
    lastY: e.clientY,
    armed: false,
  };
}

function resolveGridTarget(scroller: HTMLElement, drag: ActiveGridDrag): { cell: CellBox | null; target: DragTarget | null } {
  const a = measureCellArea(scroller);
  const inArea = drag.lastX >= a.left && drag.lastX < a.right && drag.lastY >= a.top && drag.lastY < a.bottom;
  const s = scroller.getBoundingClientRect();
  const px = drag.lastX - s.left + scroller.scrollLeft;
  const py = drag.lastY - s.top + scroller.scrollTop;
  const cell = inArea ? cellAt(drag.cells, px, py) : null;
  return { cell, target: cell ? { column: cell.column, row: cell.row, at: slotAt(cell.cards, py) } : null };
}

function clearGridDragDom(drag: ActiveGridDrag | null) {
  if (drag) {
    drag.ghost?.remove();
    drag.indicator?.remove();
    drag.el.removeAttribute('data-dragging');
    drag.over?.el.removeAttribute('data-drop');
    drag.over?.el.removeAttribute('data-drop-mode');
  }
  document.body.classList.remove('is-sorting');
}

export function gridDrag(scroller: HTMLElement, options: GridDragOptions): ActionReturn<GridDragOptions> {
  let opts = options;
  let drag: ActiveGridDrag | null = null;
  let release: (() => void) | null = null;

  const sheet = () => scroller.querySelector<HTMLElement>('[data-grid-sheet]') ?? scroller;

  function onPointerDown(e: PointerEvent) {
    if (e.button !== 0 || opts.disabled || drag) return;
    const pending = createPendingGridDrag(e, scroller);
    if (!pending) return;
    release = holdNative();
    drag = pending;
    window.addEventListener('pointermove', onPointerMove);
    window.addEventListener('pointerup', onPointerUp);
    window.addEventListener('pointercancel', cancel);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onKey, true);
    window.addEventListener('blur', cancel);
  }

  function begin() {
    if (!drag) return;
    drag.active = true;
    clearSelectionIn(scroller);
    opts.onStart?.();
    drag.ghost = createGridGhost(drag.el);
    drag.indicator = createGridIndicator(sheet());
    drag.el.setAttribute('data-dragging', 'true');
    drag.cells = measureGridCells(scroller, drag.el);
    document.body.classList.add('is-sorting');
  }

  function onPointerMove(e: PointerEvent) {
    if (!drag) return;
    if (e.pointerType !== 'touch' && (e.buttons & 1) === 0) return cancel();
    if (!drag.active) {
      if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < DRAG_THRESHOLD) return;
      begin();
    }
    e.preventDefault();
    drag.lastX = e.clientX;
    drag.lastY = e.clientY;
    drag.shift = e.shiftKey;
    drag.ghost!.style.transform = `translate(${e.clientX - drag.dx + GHOST_OFFSET}px, ${e.clientY - drag.dy + GHOST_OFFSET}px)`;
    autoScrollGrid(scroller, drag, e.clientX, e.clientY);
    track();
  }

  function track() {
    if (!drag?.active) return;
    const { cell, target } = resolveGridTarget(scroller, drag);
    mark(cell, target);
  }

  function mark(cell: CellBox | null, target: DragTarget | null) {
    if (!drag) return;
    if (drag.over && drag.over !== cell) {
      drag.over.el.removeAttribute('data-drop');
      drag.over.el.removeAttribute('data-drop-mode');
    }
    drag.over = cell;
    drag.target = target;
    if (!cell || !target) {
      drag.indicator!.style.display = 'none';
      return;
    }
    positionGridIndicator(scroller, sheet(), drag.indicator!, cell, target, drag.shift);
  }

  function onScroll() {
    if (!drag?.active) return;
    drag.cells = measureGridCells(scroller, drag.el);
    track();
  }

  function onPointerUp(e: PointerEvent) {
    if (!drag) return;
    const { active, target, card } = drag;
    const mode = dropMode(e.shiftKey);
    cleanup();
    if (!active) return;
    swallowClickOnce(scroller);
    if (target) opts.onDrop(card, target, mode);
  }

  function onKey(e: KeyboardEvent) {
    if (!drag?.active) return;
    if (e.key === 'Escape' && e.type === 'keydown') {
      e.preventDefault();
      e.stopPropagation();
      cancel();
    } else if (e.key === 'Shift') {
      drag.shift = e.type === 'keydown';
      if (drag.over) mark(drag.over, drag.target);
    }
  }

  function cancel() {
    cleanup();
  }

  function cleanup() {
    window.removeEventListener('pointermove', onPointerMove);
    window.removeEventListener('pointerup', onPointerUp);
    window.removeEventListener('pointercancel', cancel);
    window.removeEventListener('keydown', onKey, true);
    window.removeEventListener('keyup', onKey, true);
    window.removeEventListener('blur', cancel);
    release?.();
    release = null;
    clearGridDragDom(drag);
    drag = null;
  }

  scroller.addEventListener('pointerdown', onPointerDown);
  scroller.addEventListener('scroll', onScroll, { passive: true });
  return {
    update(next) {
      opts = next;
    },
    destroy() {
      cleanup();
      scroller.removeEventListener('pointerdown', onPointerDown);
      scroller.removeEventListener('scroll', onScroll);
    },
  };
}
