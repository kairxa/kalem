import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import '../../test/dom';
import RowMenu, { type MenuItem } from './RowMenu.svelte';

const rect = (x: number, y: number, width: number, height: number): DOMRect => ({
  x,
  y,
  width,
  height,
  top: y,
  left: x,
  right: x + width,
  bottom: y + height,
  toJSON: () => ({}),
});

const ITEMS: MenuItem[] = [
  { id: 'rename', label: 'Rename', run: vi.fn() },
  {
    kind: 'group',
    id: 'status',
    label: 'Status',
    choices: [
      { id: 'draft', label: 'Draft', checked: true, run: vi.fn() },
      { id: 'revised', label: 'Revised', checked: false, run: vi.fn() },
    ],
  },
];

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function makeClipHost(): { scroller: HTMLDivElement; anchor: HTMLDivElement } {
  const scroller = document.createElement('div');
  scroller.style.overflowY = 'auto';
  const anchor = document.createElement('div');
  anchor.style.position = 'relative';
  scroller.append(anchor);
  document.body.append(scroller);
  return { scroller, anchor };
}

function restoreProp(name: 'showPopover' | 'hidePopover', orig: PropertyDescriptor | undefined): void {
  if (orig) Object.defineProperty(HTMLElement.prototype, name, orig);
  else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[name];
}

describe('RowMenu layout and popover fallbacks', () => {
  it('stays unpromoted and open under jsdom zero-rect measurements including submenu unfold', async () => {
    const { scroller, anchor } = makeClipHost();
    const onclose = vi.fn();
    try {
      render(RowMenu, {
        target: anchor,
        props: { items: ITEMS, onclose, label: 'Row actions', testid: 'row-menu' },
      });
      await tick();

      const menu = screen.getByTestId('row-menu');
      expect(menu.classList.contains('promoted')).toBe(false);
      expect(menu.style.position).toBe('');
      expect(menu.hasAttribute('popover')).toBe(false);
      expect(onclose).not.toHaveBeenCalled();

      await fireEvent.click(screen.getByTestId('row-menu-status'));
      await tick();

      expect(screen.getByTestId('row-menu-status-draft')).toBeTruthy();
      expect(menu.classList.contains('promoted')).toBe(false);
      expect(menu.style.position).toBe('');
      expect(onclose).not.toHaveBeenCalled();
    } finally {
      cleanup();
      scroller.remove();
    }
  });

  it('promotes clipped menus to .menu.promoted fixed positioning when showPopover is unavailable', async () => {
    const { scroller, anchor } = makeClipHost();
    const onclose = vi.fn();
    vi.spyOn(window, 'innerHeight', 'get').mockReturnValue(600);
    vi.spyOn(window, 'innerWidth', 'get').mockReturnValue(800);
    const origGetRect = HTMLElement.prototype.getBoundingClientRect;
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === scroller) return rect(0, 100, 260, 220);
      if (this === anchor) return rect(180, 280, 32, 24);
      if (this.dataset.testid === 'row-menu') return rect(100, 306, 220, 200);
      return origGetRect.call(this);
    });
    const origShowPopover = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'showPopover');
    if (origShowPopover) {
      Object.defineProperty(HTMLElement.prototype, 'showPopover', { value: undefined, configurable: true, writable: true });
    }
    try {
      render(RowMenu, {
        target: anchor,
        props: { items: ITEMS, onclose, label: 'Row actions', testid: 'row-menu' },
      });
      await tick();

      const menu = screen.getByTestId('row-menu');
      expect(menu.classList.contains('promoted')).toBe(true);
      expect(menu.hasAttribute('popover')).toBe(false);
      expect(menu.style.position).toBe('fixed');
      expect(menu.style.zIndex).toBe('70');
      expect(parseInt(menu.style.top, 10)).toBeGreaterThanOrEqual(8);
      expect(parseInt(menu.style.maxHeight, 10)).toBeGreaterThan(0);
      expect(onclose).not.toHaveBeenCalled();
    } finally {
      cleanup();
      restoreProp('showPopover', origShowPopover);
      scroller.remove();
    }
  });

  it('retains popover="manual" when showPopover succeeds and hides popover on unmount', async () => {
    const { scroller, anchor } = makeClipHost();
    const onclose = vi.fn();
    vi.spyOn(window, 'innerHeight', 'get').mockReturnValue(600);
    vi.spyOn(window, 'innerWidth', 'get').mockReturnValue(800);
    const origGetRect = HTMLElement.prototype.getBoundingClientRect;
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === scroller) return rect(0, 100, 260, 220);
      if (this === anchor) return rect(180, 280, 32, 24);
      if (this.dataset.testid === 'row-menu') return rect(100, 306, 220, 200);
      return origGetRect.call(this);
    });
    let popoverOpen = false;
    const showPopoverSpy = vi.fn(() => {
      popoverOpen = true;
    });
    const hidePopoverSpy = vi.fn(() => {
      popoverOpen = false;
    });
    const origShowPopover = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'showPopover');
    const origHidePopover = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'hidePopover');
    Object.defineProperty(HTMLElement.prototype, 'showPopover', { value: showPopoverSpy, configurable: true, writable: true });
    Object.defineProperty(HTMLElement.prototype, 'hidePopover', { value: hidePopoverSpy, configurable: true, writable: true });
    const origMatches = Element.prototype.matches;
    vi.spyOn(Element.prototype, 'matches').mockImplementation(function (this: Element, sel: string) {
      if (sel === ':popover-open') return popoverOpen;
      return origMatches.call(this, sel);
    });
    try {
      const view = render(RowMenu, {
        target: anchor,
        props: { items: ITEMS, onclose, label: 'Row actions', testid: 'row-menu' },
      });
      await tick();

      const menu = screen.getByTestId('row-menu');
      expect(showPopoverSpy).toHaveBeenCalledTimes(1);
      expect(menu.classList.contains('promoted')).toBe(true);
      expect(menu.getAttribute('popover')).toBe('manual');
      expect(menu.style.position).toBe('fixed');

      view.unmount();
      expect(hidePopoverSpy).toHaveBeenCalledTimes(1);
    } finally {
      cleanup();
      restoreProp('showPopover', origShowPopover);
      restoreProp('hidePopover', origHidePopover);
      scroller.remove();
    }
  });

  it('cleans up the popover attribute and keeps .menu.promoted when showPopover throws', async () => {
    const { scroller, anchor } = makeClipHost();
    const onclose = vi.fn();
    vi.spyOn(window, 'innerHeight', 'get').mockReturnValue(600);
    vi.spyOn(window, 'innerWidth', 'get').mockReturnValue(800);
    const origGetRect = HTMLElement.prototype.getBoundingClientRect;
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === scroller) return rect(0, 100, 260, 220);
      if (this === anchor) return rect(180, 280, 32, 24);
      if (this.dataset.testid === 'row-menu') return rect(100, 306, 220, 200);
      return origGetRect.call(this);
    });
    const showPopoverSpy = vi.fn(() => {
      throw new DOMException('Not supported', 'NotSupportedError');
    });
    const origShowPopover = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'showPopover');
    Object.defineProperty(HTMLElement.prototype, 'showPopover', { value: showPopoverSpy, configurable: true, writable: true });
    try {
      render(RowMenu, {
        target: anchor,
        props: { items: ITEMS, onclose, label: 'Row actions', testid: 'row-menu' },
      });
      await tick();

      const menu = screen.getByTestId('row-menu');
      expect(showPopoverSpy).toHaveBeenCalledTimes(1);
      expect(menu.classList.contains('promoted')).toBe(true);
      expect(menu.hasAttribute('popover')).toBe(false);
      expect(menu.style.position).toBe('fixed');
      expect(onclose).not.toHaveBeenCalled();
    } finally {
      cleanup();
      restoreProp('showPopover', origShowPopover);
      scroller.remove();
    }
  });

  it('promotes into .menu.promoted when unfolding a submenu overflows its clipping ancestor', async () => {
    const { scroller, anchor } = makeClipHost();
    const onclose = vi.fn();
    vi.spyOn(window, 'innerHeight', 'get').mockReturnValue(600);
    vi.spyOn(window, 'innerWidth', 'get').mockReturnValue(800);
    let expanded = false;
    const origGetRect = HTMLElement.prototype.getBoundingClientRect;
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      if (this === scroller) return rect(0, 100, 300, 260);
      if (this === anchor) return rect(200, 200, 32, 24);
      if (this.dataset.testid === 'row-menu') return expanded ? rect(40, 226, 220, 240) : rect(40, 226, 220, 90);
      return origGetRect.call(this);
    });
    const origShowPopover = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'showPopover');
    if (origShowPopover) {
      Object.defineProperty(HTMLElement.prototype, 'showPopover', { value: undefined, configurable: true, writable: true });
    }
    try {
      render(RowMenu, {
        target: anchor,
        props: { items: ITEMS, onclose, label: 'Row actions', testid: 'row-menu' },
      });
      await tick();

      const menu = screen.getByTestId('row-menu');
      expect(menu.classList.contains('promoted')).toBe(false);

      expanded = true;
      await fireEvent.click(screen.getByTestId('row-menu-status'));
      await tick();

      expect(screen.getByTestId('row-menu-status-draft')).toBeTruthy();
      expect(menu.classList.contains('promoted')).toBe(true);
      expect(menu.style.position).toBe('fixed');
      expect(onclose).not.toHaveBeenCalled();
    } finally {
      cleanup();
      restoreProp('showPopover', origShowPopover);
      scroller.remove();
    }
  });
});
