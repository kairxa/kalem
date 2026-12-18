import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../../test/dom';
import { TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { settings } from '../../stores/settings.svelte';
import { ui } from '../../stores/ui.svelte';
import { setLocale } from '../../i18n';
import Binder from './Binder.svelte';

let backend: TestBackend;

const row = (id: string) => document.querySelector<HTMLElement>(`[role="treeitem"][data-node-id="${id}"]`)!;
const order = () => screen.getAllByTestId('binder-node').map((el) => el.dataset.nodeId);
const settle = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
  await tick();
};

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  settings.fileNamesFollowTitles = true;
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('Binder keyboard', () => {
  it('Alt+↓ / Alt+↑ move the focused node with node_move', async () => {
    render(Binder);
    expect(order()).toEqual(['ch1', 's1', 's2', 'ch2', 's3', 's4']);

    await fireEvent.keyDown(row('s1'), { key: 'ArrowDown', altKey: true });
    await settle();
    expect(backend.callsOf('node_move')).toEqual([{ id: 's1', parent: 'ch1', index: 1 }]);
    expect(order()).toEqual(['ch1', 's2', 's1', 'ch2', 's3', 's4']);
    expect(document.activeElement).toBe(row('s1'));

    await fireEvent.keyDown(row('s1'), { key: 'ArrowUp', altKey: true });
    await settle();
    expect(backend.callsOf('node_move').at(-1)).toEqual({ id: 's1', parent: 'ch1', index: 0 });
    expect(order()).toEqual(['ch1', 's1', 's2', 'ch2', 's3', 's4']);
  });

  it('ignores Alt+↓ while an IME is composing', async () => {
    render(Binder);
    await fireEvent.keyDown(row('s1'), { key: 'ArrowDown', altKey: true, keyCode: 229 });
    await settle();
    expect(backend.callsOf('node_move')).toHaveLength(0);
  });

  it('arrow keys move the selection and open scenes', async () => {
    render(Binder);
    await fireEvent.keyDown(row('ch1'), { key: 'ArrowDown' });
    await settle();
    expect(binder.selectedId).toBe('s1');
    expect(editorSession.activeId).toBe('s1');
    expect(row('s1').getAttribute('tabindex')).toBe('0');
  });

  it('Delete trashes and lands on the next row (skipping nothing), selected and focused', async () => {
    render(Binder);
    row('s1').focus();
    await fireEvent.keyDown(row('s1'), { key: 'Delete' });
    await settle();
    await settle();
    expect(order()).toEqual(['ch1', 's2', 'ch2', 's3', 's4']);
    expect(document.activeElement).toBe(row('s2'));
    expect(binder.selectedId).toBe('s2');
    expect(row('s2').getAttribute('tabindex')).toBe('0');

    await fireEvent.keyDown(row('ch1'), { key: 'Delete' });
    await settle();
    expect(ui.confirm).not.toBeNull();
    expect(order()).toEqual(['ch1', 's2', 'ch2', 's3', 's4']);
    const pending = ui.confirm!;
    ui.confirm = null;
    await pending.run();
    pending.afterRun?.();
    await settle();
    await settle();
    expect(order()).toEqual(['ch2', 's3', 's4']);
    expect(document.activeElement).toBe(row('ch2'));
  });

  it('the actions menu opens from the keyboard (ContextMenu, Shift+F10)', async () => {
    render(Binder);
    settings.fileNamesFollowTitles = false;
    await binder.rename('s2', 'Lanterns on the Water');
    await fireEvent.keyDown(row('s2'), { key: 'ContextMenu' });
    await settle();
    expect(screen.getByRole('menu')).toBeTruthy();
    expect(screen.getByTestId('binder-menu-rename-file')).toBeTruthy();
    await fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
    await settle();
    expect(screen.queryByRole('menu')).toBeNull();
    await fireEvent.keyDown(row('s2'), { key: 'F10', shiftKey: true });
    await settle();
    expect(screen.getByRole('menu')).toBeTruthy();
  });

  it('marks rows whose text is not saved', async () => {
    render(Binder);
    backend.writeQueue = [{ error: { kind: 'io', message: 'disk full (os error 28)' } }];
    await binder.select('s1');
    editorSession.markDirty('s1');
    await editorSession.flush('s1');
    await settle();
    expect(row('s1').querySelector('[data-testid="binder-unsaved"]')).not.toBeNull();
    expect(row('s2').querySelector('[data-testid="binder-unsaved"]')).toBeNull();
  });

  it('F2 renames inline; Enter commits', async () => {
    render(Binder);
    await fireEvent.keyDown(row('s2'), { key: 'F2' });
    await tick();
    const input = screen.getByTestId<HTMLInputElement>('binder-rename-input');
    input.value = 'Lanterns on the Water';
    await fireEvent.keyDown(input, { key: 'Enter' });
    await settle();
    expect(backend.callsOf('node_rename')).toEqual([{ id: 's2', title: 'Lanterns on the Water' }]);
    expect(screen.queryByTestId('binder-rename-input')).toBeNull();
  });

  it('the New scene button selects the row and gives the editor focus', async () => {
    render(Binder);
    const focus = vi.spyOn(editorSession, 'focus');
    await fireEvent.click(screen.getByTestId('new-scene'));
    await settle();
    expect(backend.callsOf('node_create')).toHaveLength(1);
    const selected = screen.getByRole('treeitem', { selected: true });
    expect(selected.dataset.nodeId).toBe(editorSession.activeId);
    expect(selected.getAttribute('tabindex')).toBe('0');
    expect(focus).toHaveBeenCalledOnce();
    expect(screen.queryByTestId('binder-rename-input')).toBeNull();
  });

  it('row menu: rename file, trash and restore', async () => {
    render(Binder);
    settings.fileNamesFollowTitles = false;
    await binder.rename('s4', 'Epilogue II');
    const wrap = row('s4').parentElement!;
    await fireEvent.click(wrap.querySelector('[data-testid="binder-node-menu"]')!);
    await fireEvent.click(screen.getByTestId('binder-menu-rename-file'));
    await settle();
    expect(backend.callsOf('node_rename_file')).toEqual([{ id: 's4' }]);
    await fireEvent.click(row('s4').parentElement!.querySelector('[data-testid="binder-node-menu"]')!);
    await settle();
    expect(screen.queryByTestId('binder-menu-rename-file')).toBeNull();
    await fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
    await settle();

    await fireEvent.click(row('s4').parentElement!.querySelector('[data-testid="binder-node-menu"]')!);
    await fireEvent.click(screen.getByTestId('binder-menu-trash'));
    await settle();
    expect(order()).not.toContain('s4');
    expect(screen.getAllByTestId('binder-trash-node').map((el) => el.dataset.nodeId)).toEqual(['s4']);

    await fireEvent.click(screen.getByTestId('binder-restore'));
    await settle();
    expect(order()).toContain('s4');
  });
});

describe('Binder drag and drop (pointer events)', () => {
  function layout() {
    const box = (top: number, height: number) =>
      ({ top, bottom: top + height, left: 0, right: 280, width: 280, height, x: 0, y: top, toJSON() {} }) as DOMRect;
    const wraps = Array.from(document.querySelectorAll<HTMLElement>('[data-sortable-id]'));
    wraps.forEach((el, i) => (el.getBoundingClientRect = () => box(i * 26, 26)));
    screen.getByTestId('binder-tree').getBoundingClientRect = () => box(0, wraps.length * 26);
  }

  it('drags s4 into ch1 (threshold → ghost → indicator → node_move)', async () => {
    render(Binder);
    layout();
    const s4 = row('s4');
    await fireEvent.pointerDown(s4, { button: 0, clientX: 20, clientY: 5 * 26 + 10, pointerId: 1 });
    await fireEvent.pointerMove(window, { buttons: 1, clientX: 22, clientY: 5 * 26 + 11, pointerId: 1 });
    expect(document.querySelector('.sortable-ghost')).toBeNull();
    await fireEvent.pointerMove(window, { buttons: 1, clientX: 20, clientY: 13, pointerId: 1 });
    expect(document.querySelector('.sortable-ghost')).not.toBeNull();
    expect(screen.getByTestId('drop-indicator').dataset.pos).toBe('inside');
    await fireEvent.pointerUp(window, { clientX: 20, clientY: 13, pointerId: 1 });
    await settle();
    expect(document.querySelector('.sortable-ghost')).toBeNull();
    expect(backend.callsOf('node_move')).toEqual([{ id: 's4', parent: 'ch1', index: 2 }]);
    expect(order()).toEqual(['ch1', 's1', 's2', 's4', 'ch2', 's3']);
  });

  it('refuses dropping a folder into its own child and cancels on Escape', async () => {
    render(Binder);
    layout();
    await fireEvent.pointerDown(row('ch1'), { button: 0, clientX: 20, clientY: 10, pointerId: 1 });
    await fireEvent.pointerMove(window, { buttons: 1, clientX: 20, clientY: 26 + 20, pointerId: 1 });
    expect(screen.getByTestId('drop-indicator').style.display).toBe('none');
    await fireEvent.pointerUp(window, { clientX: 20, clientY: 46, pointerId: 1 });
    await settle();
    expect(backend.callsOf('node_move')).toHaveLength(0);

    await fireEvent.pointerDown(row('s4'), { button: 0, clientX: 20, clientY: 140, pointerId: 1 });
    await fireEvent.pointerMove(window, { buttons: 1, clientX: 20, clientY: 13, pointerId: 1 });
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(document.querySelector('.sortable-ghost')).toBeNull();
    await fireEvent.pointerUp(window, { clientX: 20, clientY: 13, pointerId: 1 });
    await settle();
    expect(backend.callsOf('node_move')).toHaveLength(0);
  });

  it('drops nothing when released outside the list (over the editor)', async () => {
    render(Binder);
    layout();
    await fireEvent.pointerDown(row('s4'), { button: 0, clientX: 20, clientY: 140, pointerId: 1 });
    await fireEvent.pointerMove(window, { buttons: 1, clientX: 20, clientY: 13, pointerId: 1 });
    expect(screen.getByTestId('drop-indicator').style.display).toBe('block');
    await fireEvent.pointerMove(window, { buttons: 1, clientX: 900, clientY: 13, pointerId: 1 });
    expect(screen.getByTestId('drop-indicator').style.display).toBe('none');
    await fireEvent.pointerUp(window, { clientX: 900, clientY: 13, pointerId: 1 });
    await settle();
    expect(backend.callsOf('node_move')).toHaveLength(0);
  });

  it('cancels on window blur and when the button was released unseen', async () => {
    render(Binder);
    layout();
    await fireEvent.pointerDown(row('s4'), { button: 0, clientX: 20, clientY: 140, pointerId: 1 });
    await fireEvent.pointerMove(window, { buttons: 1, clientX: 20, clientY: 13, pointerId: 1 });
    await fireEvent.blur(window);
    expect(document.querySelector('.sortable-ghost')).toBeNull();
    await fireEvent.pointerUp(window, { clientX: 20, clientY: 13, pointerId: 1 });

    await fireEvent.pointerDown(row('s4'), { button: 0, clientX: 20, clientY: 140, pointerId: 1 });
    await fireEvent.pointerMove(window, { buttons: 1, clientX: 20, clientY: 13, pointerId: 1 });
    await fireEvent.pointerMove(window, { buttons: 0, clientX: 20, clientY: 14, pointerId: 1 });
    expect(document.querySelector('.sortable-ghost')).toBeNull();
    await fireEvent.pointerUp(window, { clientX: 20, clientY: 13, pointerId: 1 });
    await settle();
    expect(backend.callsOf('node_move')).toHaveLength(0);
  });
});

describe('Binder status, label and counts (M1b)', () => {
  const menuOf = async (id: string) => {
    await fireEvent.click(row(id).parentElement!.querySelector('[data-testid="binder-node-menu"]')!);
    await tick();
  };

  it('rows carry data-status / data-label, a tinted tile and a count', async () => {
    backend.editOnDisk('s1', 'word '.repeat(1840).trim());
    backend.editOnDisk('s2', 'word '.repeat(160).trim());
    await binder.refresh();
    render(Binder);
    expect(row('s1').dataset.status).toBe('draft');
    expect(row('s1').querySelector('.ico')?.classList).toContain('c-ai');
    expect(row('ch1').querySelector('.ico')?.classList).toContain('c-folder');
    expect(row('s1').querySelector('[data-testid="binder-count"]')?.textContent).toBe('1,840');
    expect(row('ch1').querySelector('[data-testid="binder-count"]')?.textContent).toBe('2,000');
    expect(row('s1').querySelector('[data-testid="binder-label-mark"]')).toBeNull();
    expect(row('s1').title).toBe('Draft\nmanuscript/Chapter 1/Platform.md');
  });

  it('Status ▸ Done and Label ▸ Chapter call doc_set_meta and update the row in place', async () => {
    render(Binder);
    await menuOf('s2');
    const group = screen.getByTestId('binder-menu-status');
    expect(group.getAttribute('aria-expanded')).toBe('false');
    await fireEvent.click(group);
    await tick();
    const draft = screen.getByTestId('binder-menu-status-draft');
    expect(draft.getAttribute('role')).toBe('menuitemradio');
    expect(draft.getAttribute('aria-checked')).toBe('true');
    await fireEvent.click(screen.getByTestId('binder-menu-status-done'));
    await settle();
    expect(backend.callsOf('doc_set_meta')).toEqual([{ id: 's2', patch: { status: 'done' } }]);
    expect(backend.callsOf('binder_tree')).toHaveLength(0);
    expect(row('s2').dataset.status).toBe('done');
    expect(row('s2').querySelector('.ico')?.classList).toContain('c-koke');

    await menuOf('s2');
    await fireEvent.click(screen.getByTestId('binder-menu-label'));
    await tick();
    await fireEvent.click(screen.getByTestId('binder-menu-label-chapter'));
    await settle();
    expect(row('s2').dataset.label).toBe('chapter');
    const mark = row('s2').querySelector<HTMLElement>('[data-testid="binder-label-mark"]')!;
    expect(mark.classList).toContain('c-kuchiba');
    expect(row('s2').title).toBe('Done · Chapter\nmanuscript/Chapter 1/Lanterns.md');

    await menuOf('s2');
    await fireEvent.click(screen.getByTestId('binder-menu-status'));
    await tick();
    await fireEvent.click(screen.getByTestId('binder-menu-status-none'));
    await settle();
    expect(backend.callsOf('doc_set_meta').at(-1)).toEqual({ id: 's2', patch: { status: null } });
    expect(row('s2').dataset.status).toBeUndefined();
  });

  it('clicking ⋯ again closes the menu (pointerdown does not close it first)', async () => {
    render(Binder);
    const more = row('s1').parentElement!.querySelector<HTMLElement>('[data-testid="binder-node-menu"]')!;
    await fireEvent.pointerDown(more);
    await fireEvent.click(more);
    await tick();
    expect(screen.getByRole('menu')).toBeTruthy();
    await fireEvent.pointerDown(more);
    await fireEvent.click(more);
    await tick();
    expect(screen.queryByRole('menu')).toBeNull();
    await fireEvent.pointerDown(more);
    await fireEvent.click(more);
    await tick();
    await fireEvent.pointerDown(document.body);
    await tick();
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('the menu is keyboard operable: → opens a group on the checked choice, ← folds it', async () => {
    render(Binder);
    await menuOf('s1');
    const group = screen.getByTestId('binder-menu-status');
    expect(document.activeElement).toBe(group);
    await fireEvent.keyDown(group, { key: 'ArrowRight' });
    await settle();
    expect(document.activeElement).toBe(screen.getByTestId('binder-menu-status-draft'));
    await fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(screen.getByTestId('binder-menu-status-revised'));
    await fireEvent.keyDown(document.activeElement!, { key: 'ArrowLeft' });
    await settle();
    expect(screen.queryByTestId('binder-menu-status-draft')).toBeNull();
    expect(document.activeElement).toBe(screen.getByTestId('binder-menu-status'));
  });

  it('folders get Label but not Status; an unlisted status shows as its id', async () => {
    render(Binder);
    await menuOf('ch1');
    expect(screen.queryByTestId('binder-menu-status')).toBeNull();
    expect(screen.getByTestId('binder-menu-label')).toBeTruthy();
    await fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
    await tick();

    await binder.setMeta('s3', { status: 'polish' });
    await settle();
    expect(row('s3').dataset.status).toBe('polish');
    expect(row('s3').querySelector('.ico')?.classList).toContain('c-nezumi');
    await menuOf('s3');
    await fireEvent.click(screen.getByTestId('binder-menu-status'));
    await tick();
    expect(screen.getByTestId('binder-menu-status-polish').getAttribute('aria-checked')).toBe('true');
  });

  it('a hand-typed `Draft` matches the defined `draft`: tinted ai, listed once, checked', async () => {
    render(Binder);
    await binder.setMeta('s3', { status: 'Draft' });
    await settle();
    expect(row('s3').querySelector('.ico')?.classList).toContain('c-ai');
    await menuOf('s3');
    await fireEvent.click(screen.getByTestId('binder-menu-status'));
    await tick();
    const radios = screen.getAllByRole('menuitemradio').map((r) => r.textContent?.trim());
    expect(radios.filter((r) => r === 'Draft')).toHaveLength(1);
    expect(screen.getByTestId('binder-menu-status-draft').getAttribute('aria-checked')).toBe('true');
  });

  it('switching the language re-renders names and number grouping live', async () => {
    backend.editOnDisk('s1', 'word '.repeat(1840).trim());
    await binder.refresh();
    render(Binder);
    expect(screen.getByRole('heading', { level: 2 }).textContent).toBe('Contents');
    setLocale('id');
    await tick();
    expect(screen.getByRole('heading', { level: 2 }).textContent).toBe('Daftar Isi');
    expect(row('s1').querySelector('[data-testid="binder-count"]')?.textContent).toBe('1.840');
    setLocale('en');
  });

  it('creating a scene or comic chapter from another view navigates to Write, invokes onopen, and arms comic board focus', async () => {
    const onopen = vi.fn();
    render(Binder, { onopen });
    ui.view = 'corkboard';
    await fireEvent.click(screen.getByTestId('new-scene'));
    await settle();
    expect(ui.view).toBe('write');
    expect(onopen).toHaveBeenCalledTimes(1);
    expect(ui.pendingComicBoardFocus).toBeNull();

    ui.view = 'corkboard';
    await fireEvent.click(screen.getByTestId('binder-new-comic-chapter'));
    await settle();
    expect(ui.view).toBe('write');
    expect(onopen).toHaveBeenCalledTimes(1);
    expect(ui.pendingComicBoardFocus).toBe(binder.selectedId);
    expect(binder.find(binder.selectedId!)?.node.doc_type).toBe('comic');
  });
});
