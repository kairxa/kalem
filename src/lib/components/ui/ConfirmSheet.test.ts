import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import type { ConfirmRequest } from '../../stores/ui.svelte';
import ConfirmSheet from './ConfirmSheet.svelte';

afterEach(cleanup);

function request(run = vi.fn()): ConfirmRequest {
  return {
    title: 'Empty the trash?',
    items: [
      { id: 'a', kind: 'doc', title: 'Platform', icon: 'doc', tint: 'trash' },
      { id: 'b', kind: 'folder', title: 'Chapter 2', icon: 'folder', tint: 'trash', detail: 'with 3 scenes' },
      { id: 'c', kind: 'entry', title: 'Mara', icon: 'person', tint: 'trash', detail: 'Character' },
    ],
    more: 4,
    note: "This can't be undone.",
    ok: 'Empty trash',
    run,
  };
}

function open(req: ConfirmRequest) {
  const opener = document.createElement('button');
  document.body.append(opener);
  opener.focus();
  const onclose = vi.fn();
  const view = render(ConfirmSheet, { request: req, onclose });
  flushSync();
  return { opener, onclose, view };
}

describe('ConfirmSheet', () => {
  it('an alertdialog with its title, list, more and note; focus on Cancel', () => {
    open(request());
    const sheet = screen.getByTestId('confirm-sheet');
    expect(sheet.getAttribute('role')).toBe('alertdialog');
    expect(sheet.getAttribute('aria-modal')).toBe('true');
    expect(document.getElementById(sheet.getAttribute('aria-labelledby')!)?.textContent).toBe('Empty the trash?');
    expect(document.getElementById(sheet.getAttribute('aria-describedby')!)?.getAttribute('data-testid')).toBe('confirm-note');
    const items = screen.getAllByTestId('confirm-item');
    expect(items.map((i) => i.dataset.kind)).toEqual(['doc', 'folder', 'entry']);
    expect(items[1].textContent).toContain('with 3 scenes');
    expect(items[2].querySelector('[data-icon]')?.getAttribute('data-icon')).toBe('person');
    expect(screen.getByTestId('confirm-more').textContent).toBe('and 4 more');
    expect(screen.getByTestId('confirm-note').textContent).toBe("This can't be undone.");
    expect(screen.getByTestId('confirm-ok').textContent).toBe('Empty trash');
    expect(document.activeElement).toBe(screen.getByTestId('confirm-cancel'));
  });

  it('Tab stays inside; Esc and Cancel close with nothing run; focus goes back to the opener', async () => {
    const run = vi.fn();
    const { opener, onclose, view } = open(request(run));
    const ok = screen.getByTestId('confirm-ok');
    const cancel = screen.getByTestId('confirm-cancel');
    ok.focus();
    await fireEvent.keyDown(ok, { key: 'Tab' });
    expect(document.activeElement).toBe(cancel);
    await fireEvent.keyDown(cancel, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(ok);
    await fireEvent.keyDown(cancel, { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
    await fireEvent.click(cancel);
    expect(onclose).toHaveBeenCalledTimes(2);
    expect(run).not.toHaveBeenCalled();
    view.unmount();
    expect(document.activeElement).toBe(opener);
  });

  it('Shift+Tab from the sheet itself wraps to the last control instead of leaving the sheet', async () => {
    open(request());
    const sheet = screen.getByTestId('confirm-sheet');
    sheet.focus();
    expect(document.activeElement).toBe(sheet);
    const back = new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true, cancelable: true });
    sheet.dispatchEvent(back);
    expect(back.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(screen.getByTestId('confirm-ok'));
    sheet.focus();
    const fwd = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
    sheet.dispatchEvent(fwd);
    expect(fwd.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(screen.getByTestId('confirm-cancel'));
  });

  it('OK closes, then runs the request once', async () => {
    const order: string[] = [];
    const run = vi.fn(() => order.push('run'));
    const req = request(run);
    const onclose = vi.fn(() => order.push('close'));
    render(ConfirmSheet, { request: req, onclose });
    flushSync();
    await fireEvent.click(screen.getByTestId('confirm-ok'));
    expect(order).toEqual(['close', 'run']);
  });

  it('afterRun, when given, places the focus once OK has run (P2: a removed theme card); Cancel still goes back to the opener', async () => {
    const target = document.createElement('button');
    document.body.append(target);
    let done!: () => void;
    const run = vi.fn(() => new Promise<void>((r) => (done = r)));
    const afterRun = vi.fn(() => target.focus());
    const { view } = open({ ...request(run), afterRun });
    await fireEvent.click(screen.getByTestId('confirm-ok'));
    view.unmount();
    await Promise.resolve();
    expect(afterRun, 'not before the run settled').not.toHaveBeenCalled();
    done();
    await vi.waitFor(() => expect(afterRun).toHaveBeenCalledTimes(1));
    expect(document.activeElement).toBe(target);

    const again = open({ ...request(), afterRun: vi.fn() });
    await fireEvent.click(screen.getByTestId('confirm-cancel'));
    again.view.unmount();
    expect(document.activeElement).toBe(again.opener);
    target.remove();
  });
});
