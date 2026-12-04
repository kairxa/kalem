import { afterEach, describe, expect, it, vi } from 'vitest';
import { cellAt, dropMode, gridDrag, indicatorY, slotAt, type CellBox } from './gridDrag';

const box = (left: number, top: number, w: number, h: number) => ({ left, top, right: left + w, bottom: top + h, width: w, height: h, x: left, y: top }) as DOMRect;
const cell = (column: string, row: string, left: number, top: number, cards: { id: string; top: number; bottom: number }[] = []): CellBox => ({
  el: document.createElement('div'),
  column,
  row,
  left,
  top,
  right: left + 200,
  bottom: top + 300,
  cards,
});

describe('hit-testing (pure)', () => {
  const cells = [cell('c1', 'main', 0, 0), cell('c2', 'main', 200, 0), cell('c1', 'kai', 0, 300)];

  it('cellAt: the cell holding the point; none outside', () => {
    expect(cellAt(cells, 10, 10)?.column).toBe('c1');
    expect(cellAt(cells, 210, 10)?.column).toBe('c2');
    expect(cellAt(cells, 10, 310)?.row).toBe('kai');
    expect(cellAt(cells, 199.9, 299.9)?.column).toBe('c1');
    expect(cellAt(cells, 410, 10)).toBeNull();
    expect(cellAt(cells, -1, 10)).toBeNull();
  });

  it('slotAt: before the first card whose middle is below, else after the last; an empty stack is its end', () => {
    const cards = [
      { id: 'a', top: 10, bottom: 70 },
      { id: 'b', top: 80, bottom: 140 },
    ];
    expect(slotAt(cards, 5)).toEqual({ id: 'a', pos: 'before' });
    expect(slotAt(cards, 39)).toEqual({ id: 'a', pos: 'before' });
    expect(slotAt(cards, 41)).toEqual({ id: 'b', pos: 'before' });
    expect(slotAt(cards, 120)).toEqual({ id: 'b', pos: 'after' });
    expect(slotAt([], 50)).toBeNull();
  });

  it('indicatorY: between cards, after the last, at the top of an empty cell', () => {
    const c = cell('c1', 'main', 0, 100, [{ id: 'a', top: 110, bottom: 170 }]);
    expect(indicatorY(c, { id: 'a', pos: 'before' })).toBe(105);
    expect(indicatorY(c, { id: 'a', pos: 'after' })).toBe(173);
    expect(indicatorY(c, null)).toBe(110);
  });

  it('dropMode: Shift adds', () => {
    expect(dropMode(true)).toBe('add');
    expect(dropMode(false)).toBe('move');
  });
});

describe('the gesture', () => {
  let scroller: HTMLElement;
  afterEach(() => {
    scroller?.remove();
    document.querySelectorAll('.grid-ghost').forEach((g) => g.remove());
  });

  function layout() {
    scroller = document.createElement('div');
    scroller.innerHTML = `<div data-grid-sheet>
      <div data-grid-cell data-column="c1" data-plotline="main"><div data-grid-card data-id="a"></div><div data-grid-card data-id="b"></div></div>
      <div data-grid-cell data-column="c2" data-plotline="main"><div data-grid-card data-id="c"><button data-no-drag>⋯</button></div></div>
    </div>`;
    document.body.append(scroller);
    const q = (s: string) => scroller.querySelector<HTMLElement>(s)!;
    scroller.getBoundingClientRect = () => box(0, 0, 600, 400);
    q('[data-grid-sheet]').getBoundingClientRect = () => box(0, 0, 600, 400);
    q('[data-column="c1"]').getBoundingClientRect = () => box(0, 0, 200, 300);
    q('[data-column="c2"]').getBoundingClientRect = () => box(200, 0, 200, 300);
    q('[data-id="a"]').getBoundingClientRect = () => box(10, 10, 180, 60);
    q('[data-id="b"]').getBoundingClientRect = () => box(10, 80, 180, 60);
    q('[data-id="c"]').getBoundingClientRect = () => box(210, 10, 180, 60);
    return q;
  }
  const down = (el: Element, x: number, y: number, init: MouseEventInit = {}) => el.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, button: 0, clientX: x, clientY: y, ...init }));
  const move = (x: number, y: number, init: MouseEventInit = {}) => window.dispatchEvent(new MouseEvent('pointermove', { buttons: 1, clientX: x, clientY: y, ...init }));
  const up = (x: number, y: number, init: MouseEventInit = {}) => window.dispatchEvent(new MouseEvent('pointerup', { clientX: x, clientY: y, ...init }));

  it('marks the source and the target cell, shows the indicator, and drops with the slot', () => {
    const q = layout();
    const onDrop = vi.fn();
    const action = gridDrag(scroller, { onDrop });
    down(q('[data-id="a"]'), 50, 30);
    move(52, 32);
    expect(q('[data-id="a"]').hasAttribute('data-dragging')).toBe(false);
    move(250, 100);
    expect(q('[data-id="a"]').getAttribute('data-dragging')).toBe('true');
    const target = q('[data-column="c2"]');
    expect(target.getAttribute('data-drop')).toBe('true');
    expect(target.getAttribute('data-drop-mode')).toBe('move');
    const ind = scroller.querySelector<HTMLElement>('[data-testid="plot-drop-indicator"]')!;
    expect(ind.style.display).toBe('block');
    expect(ind.style.top).toBe('73px');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Shift', shiftKey: true }));
    expect(target.getAttribute('data-drop-mode')).toBe('add');
    window.dispatchEvent(new KeyboardEvent('keyup', { key: 'Shift' }));
    expect(target.getAttribute('data-drop-mode')).toBe('move');
    move(250, 20);
    up(250, 20, { shiftKey: true });
    expect(onDrop).toHaveBeenCalledWith({ id: 'a', row: 'main' }, { column: 'c2', row: 'main', at: { id: 'c', pos: 'before' } }, 'add');
    expect(q('[data-id="a"]').hasAttribute('data-dragging')).toBe(false);
    expect(target.hasAttribute('data-drop')).toBe(false);
    expect(scroller.querySelector('[data-testid="plot-drop-indicator"]')).toBeNull();
    action.destroy?.();
  });

  it('Escape mid-drag, a drop outside and a lost pointerup drop nothing', () => {
    const q = layout();
    const onDrop = vi.fn();
    const action = gridDrag(scroller, { onDrop });
    down(q('[data-id="a"]'), 50, 30);
    move(250, 100);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    up(250, 100);
    down(q('[data-id="a"]'), 50, 30);
    move(250, 100);
    move(900, 100);
    expect(scroller.querySelector('[data-drop]')).toBeNull();
    up(900, 100);
    down(q('[data-id="b"]'), 50, 100);
    move(250, 100);
    move(260, 100, { buttons: 0 });
    up(260, 100);
    expect(onDrop).not.toHaveBeenCalled();
    action.destroy?.();
  });

  it('alpha.2: from the press to the release, no native text selection or drag (WebKit on macOS rubber-banded the page)', () => {
    const q = layout();
    const action = gridDrag(scroller, { onDrop: vi.fn() });
    const native = (type: string) => !q('[data-id="b"]').dispatchEvent(new Event(type, { bubbles: true, cancelable: true }));
    expect(native('selectstart')).toBe(false);
    down(q('[data-id="a"]'), 50, 30);
    expect(native('selectstart')).toBe(true);
    expect(native('dragstart')).toBe(true);
    getSelection()!.selectAllChildren(q('[data-id="b"]'));
    move(250, 100);
    expect(getSelection()!.rangeCount).toBe(0);
    up(250, 100);
    expect(native('selectstart')).toBe(false);
    expect(native('dragstart')).toBe(false);
    down(q('[data-id="a"]'), 50, 30);
    move(250, 100);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(native('selectstart')).toBe(false);
    down(q('[data-id="a"]'), 50, 30);
    action.destroy?.();
    expect(native('selectstart')).toBe(false);
  });

  it('buttons inside a card, and a disabled grid, never start a drag', () => {
    const q = layout();
    const onDrop = vi.fn();
    const action = gridDrag(scroller, { onDrop });
    down(q('[data-id="c"] button'), 250, 30);
    move(50, 30);
    up(50, 30);
    action.update!({ onDrop, disabled: true });
    down(q('[data-id="a"]'), 50, 30);
    move(250, 30);
    up(250, 30);
    expect(onDrop).not.toHaveBeenCalled();
    action.destroy?.();
  });

  it('over a sticky row header or the header row nothing is a target, and the bar stays out from under them (review fix)', () => {
    const q = layout();
    const rh = document.createElement('div');
    rh.dataset.dragCover = 'left';
    rh.getBoundingClientRect = () => box(0, 40, 120, 300);
    const head = document.createElement('div');
    head.dataset.dragCover = 'top';
    head.getBoundingClientRect = () => box(0, 0, 600, 40);
    q('[data-grid-sheet]').append(rh, head);
    const onDrop = vi.fn();
    const action = gridDrag(scroller, { onDrop });
    down(q('[data-id="c"]'), 250, 30);
    move(60, 200);
    expect(scroller.querySelector('[data-drop]')).toBeNull();
    const ind = scroller.querySelector<HTMLElement>('[data-testid="plot-drop-indicator"]')!;
    expect(ind.style.display).toBe('none');
    move(150, 20);
    expect(scroller.querySelector('[data-drop]')).toBeNull();
    move(150, 200);
    expect(q('[data-column="c1"]').getAttribute('data-drop')).toBe('true');
    expect(ind.style.left).toBe('120px');
    expect(ind.style.width).toBe('70px');
    move(60, 200);
    up(60, 200);
    expect(onDrop).not.toHaveBeenCalled();
    action.destroy?.();
  });

  it('auto-scrolls on both axes near the edges', () => {
    const q = layout();
    Object.defineProperty(scroller, 'scrollLeft', { value: 100, writable: true });
    Object.defineProperty(scroller, 'scrollTop', { value: 100, writable: true });
    const action = gridDrag(scroller, { onDrop: () => {} });
    down(q('[data-id="a"]'), 10, 395);
    move(10, 380);
    expect([scroller.scrollLeft, scroller.scrollTop]).toEqual([100, 100]);
    move(300, 200);
    move(590, 395);
    expect([scroller.scrollLeft, scroller.scrollTop]).toEqual([114, 114]);
    move(5, 5);
    expect([scroller.scrollLeft, scroller.scrollTop]).toEqual([100, 100]);
    up(5, 5);
    action.destroy?.();
  });
});
