import { describe, expect, it } from 'vitest';
import { gridHitTest, hitTest, sortable } from './sortable';

function rowEl(id: string, i: number, attrs: Record<string, string> = {}) {
  const el = document.createElement('div');
  el.dataset.sortableId = id;
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  el.getBoundingClientRect = () => ({ top: i * 20, bottom: i * 20 + 20, height: 20 }) as DOMRect;
  return el;
}

describe('hitTest', () => {
  const folder = rowEl('ch1', 0, { 'data-sortable-folder': '', 'data-sortable-expanded': '', 'data-sortable-depth': '0' });
  const child = rowEl('s1', 1, { 'data-sortable-depth': '1' });
  const doc = rowEl('s4', 2, { 'data-sortable-depth': '0' });
  const rows = [folder, child, doc];

  it('splits doc rows in halves', () => {
    expect(hitTest(rows, 42)).toMatchObject({ id: 's4', pos: 'before' });
    expect(hitTest(rows, 55)).toMatchObject({ id: 's4', pos: 'after' });
  });

  it('gives folders a middle "inside" zone', () => {
    expect(hitTest(rows, 2)).toMatchObject({ id: 'ch1', pos: 'before' });
    expect(hitTest(rows, 10)).toMatchObject({ id: 'ch1', pos: 'inside' });
  });

  it('maps the bottom edge of an open folder to "before its first child"', () => {
    expect(hitTest(rows, 18)).toMatchObject({ id: 's1', pos: 'before' });
  });

  it('finds the row in a long list reading only a few boxes (P1 scale)', () => {
    let reads = 0;
    const many = Array.from({ length: 2000 }, (_, i) => {
      const el = rowEl(`r${i}`, i);
      const box = el.getBoundingClientRect;
      el.getBoundingClientRect = () => (reads++, box());
      return el;
    });
    expect(hitTest(many, 1234 * 20 + 3)).toMatchObject({ id: 'r1234', pos: 'before' });
    expect(reads).toBeLessThanOrEqual(13);
    expect(hitTest(many, 1999 * 20 + 15)).toMatchObject({ id: 'r1999', pos: 'after' });
  });

  it('clamps above and below the list', () => {
    expect(hitTest(rows, -50)).toMatchObject({ id: 'ch1', pos: 'before' });
    expect(hitTest(rows, 500)).toMatchObject({ id: 's4', pos: 'after' });
    expect(hitTest([], 0)).toBeNull();
  });
});

function cardEl(id: string, c: number, r: number, attrs: Record<string, string> = {}) {
  const el = document.createElement('div');
  el.dataset.sortableId = id;
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  const left = c * 120;
  const top = r * 100;
  el.getBoundingClientRect = () => ({ left, right: left + 100, top, bottom: top + 80, width: 100, height: 80 }) as DOMRect;
  return el;
}

describe('gridHitTest', () => {
  const cards = [cardEl('a', 0, 0), cardEl('b', 1, 0), cardEl('c', 2, 0), cardEl('d', 0, 1), cardEl('new', 1, 1, { 'data-sortable-inside': '' })];

  it('picks the card under the pointer, before/after by its x midpoint', () => {
    expect(gridHitTest(cards, 130, 40)).toMatchObject({ id: 'b', pos: 'before' });
    expect(gridHitTest(cards, 170, 40)).toMatchObject({ id: 'b', pos: 'after' });
    expect(gridHitTest(cards, 10, 150)).toMatchObject({ id: 'd', pos: 'before' });
  });

  it('in a gap, takes the nearest card of the same row, else the nearest at all', () => {
    expect(gridHitTest(cards, 110, 40)).toMatchObject({ id: 'a', pos: 'after' });
    expect(gridHitTest(cards, 116, 40)).toMatchObject({ id: 'b', pos: 'before' });
    expect(gridHitTest(cards, 400, 40)).toMatchObject({ id: 'c', pos: 'after' });
    expect(gridHitTest(cards, 50, 90)).toMatchObject({ id: 'a' });
  });

  it('gives "inside" to an inside target and null for no cards', () => {
    expect(gridHitTest(cards, 125, 150)).toMatchObject({ id: 'new', pos: 'inside' });
    expect(gridHitTest([], 0, 0)).toBeNull();
  });
});

describe('alpha.2: the press holds the webview off', () => {
  it('no native text selection or drag from pointerdown to pointerup (WebKit on macOS rubber-banded the corkboard)', () => {
    const list = document.createElement('div');
    list.innerHTML = '<div data-sortable-id="a">Platform at Dusk</div><div data-sortable-id="b">Kai Returns</div><button data-no-drag>x</button>';
    document.body.append(list);
    const [a, b] = list.querySelectorAll<HTMLElement>('[data-sortable-id]');
    a.getBoundingClientRect = () => ({ left: 0, right: 100, top: 0, bottom: 20, width: 100, height: 20 }) as DOMRect;
    b.getBoundingClientRect = () => ({ left: 0, right: 100, top: 20, bottom: 40, width: 100, height: 20 }) as DOMRect;
    const action = sortable(list, { onDrop: () => {} });
    const native = (type: string) => !b.dispatchEvent(new Event(type, { bubbles: true, cancelable: true }));
    const down = (el: Element) => el.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, button: 0, clientX: 10, clientY: 10 }));
    const up = () => window.dispatchEvent(new MouseEvent('pointerup', { clientX: 10, clientY: 30 }));
    down(a);
    expect(native('selectstart')).toBe(true);
    expect(native('dragstart')).toBe(true);
    getSelection()!.selectAllChildren(b);
    window.dispatchEvent(new MouseEvent('pointermove', { buttons: 1, clientX: 10, clientY: 30 }));
    expect(getSelection()!.rangeCount).toBe(0);
    up();
    expect(native('selectstart')).toBe(false);
    expect(native('dragstart')).toBe(false);
    down(list.querySelector('button')!);
    expect(native('selectstart')).toBe(false);
    down(a);
    action.destroy?.();
    expect(native('selectstart')).toBe(false);
    list.remove();
  });
});

describe('alpha.2: clearSelectionIn', () => {
  it('clears a selection that touches the list, even one starting outside it, and leaves one elsewhere', async () => {
    const { clearSelectionIn } = await import('./holdNative');
    document.body.innerHTML = '<p id="before">Before</p><div id="list"><div>Card</div></div><p id="after">After</p>';
    const [before, list, after] = ['before', 'list', 'after'].map((id) => document.getElementById(id)!);
    const sel = getSelection()!;
    const select = (from: Node, to: Node) => {
      const r = document.createRange();
      r.setStart(from, 0);
      r.setEnd(to, to.childNodes.length);
      sel.removeAllRanges();
      sel.addRange(r);
    };
    select(before.firstChild!, list.firstChild!);
    clearSelectionIn(list);
    expect(sel.rangeCount).toBe(0);
    select(after.firstChild!, after.firstChild!);
    clearSelectionIn(list);
    expect(sel.rangeCount).toBe(1);
    document.body.innerHTML = '';
  });
});
