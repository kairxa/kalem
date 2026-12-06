import { afterEach, describe, expect, it, vi } from 'vitest';

import { portal, sheetKeys, trapSheetTab } from './sheet';

afterEach(() => {
  document.body.innerHTML = '';
});

function sheet(): HTMLElement {
  const root = document.createElement('div');
  root.innerHTML = '<button id="a">a</button><button id="b">b</button>';
  document.body.append(root);
  return root;
}

function key(key: string, shift = false): KeyboardEvent {
  return new KeyboardEvent('keydown', { key, shiftKey: shift, bubbles: true, cancelable: true });
}

describe('sheetKeys', () => {
  it('Tab cycles inside the root, Shift+Tab back', () => {
    const root = sheet();
    const close = vi.fn();
    const a = root.querySelector<HTMLElement>('#a')!;
    const b = root.querySelector<HTMLElement>('#b')!;
    b.focus();
    const tab = key('Tab');
    sheetKeys(tab, root, close);
    expect(tab.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(a);
    expect(close).not.toHaveBeenCalled();
    const back = key('Tab', true);
    sheetKeys(back, root, close);
    expect(back.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(b);
  });

  it('Tab from outside the root enters it (first, else last)', () => {
    const root = sheet();
    const close = vi.fn();
    const a = root.querySelector<HTMLElement>('#a')!;
    const b = root.querySelector<HTMLElement>('#b')!;
    document.body.focus?.();
    (document.activeElement as HTMLElement | null)?.blur?.();
    sheetKeys(key('Tab'), root, close);
    expect(document.activeElement).toBe(a);
    (document.activeElement as HTMLElement | null)?.blur?.();
    sheetKeys(key('Tab', true), root, close);
    expect(document.activeElement).toBe(b);
  });

  it('Shift+Tab with the sheet root focused wraps to the last control, Tab to the first', () => {
    const root = sheet();
    root.tabIndex = -1;
    const a = root.querySelector<HTMLElement>('#a')!;
    const b = root.querySelector<HTMLElement>('#b')!;
    root.focus();
    expect(document.activeElement).toBe(root);
    const back = key('Tab', true);
    trapSheetTab(back, root, [a, b]);
    expect(back.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(b);
    root.focus();
    const fwd = key('Tab');
    trapSheetTab(fwd, root, [a, b]);
    expect(fwd.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(a);
  });

  it('Esc closes; other keys pass through to nothing', () => {
    const root = sheet();
    const close = vi.fn();
    const esc = key('Escape');
    sheetKeys(esc, root, close);
    expect(esc.defaultPrevented).toBe(true);
    expect(close).toHaveBeenCalledTimes(1);
    sheetKeys(key('Enter'), root, close);
    expect(close).toHaveBeenCalledTimes(1);
  });

  it('nothing reaches the app: propagation always stops', () => {
    const root = sheet();
    const heard: string[] = [];
    document.body.addEventListener('keydown', (e) => heard.push(e.key));
    root.addEventListener('keydown', (e) => sheetKeys(e as KeyboardEvent, root, () => {}));
    root.querySelector('#a')!.dispatchEvent(key('Tab'));
    root.querySelector('#a')!.dispatchEvent(key('Escape'));
    expect(heard).toEqual([]);
  });
});

describe('portal', () => {
  it('moves the node to <body> and removes it on release', () => {
    const wrap = document.createElement('div');
    const node = document.createElement('div');
    wrap.append(node);
    document.body.append(wrap);
    const release = portal(node);
    expect(node.parentElement).toBe(document.body);
    release();
    expect(node.isConnected).toBe(false);
  });
});
