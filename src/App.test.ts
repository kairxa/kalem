import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import './lib/test/dom';
import './lib/test/resize-observer';
import { TestBackend } from './lib/test/mock-adapter';
import { binder } from './lib/stores/binder.svelte';
import { board } from './lib/stores/board.svelte';
import { plot } from './lib/stores/plot.svelte';
import { collections } from './lib/stores/collections.svelte';
import { editorSession } from './lib/stores/editorSession.svelte';
import { project } from './lib/stores/project.svelte';
import { search } from './lib/stores/search.svelte';
import { settings } from './lib/stores/settings.svelte';
import { ui } from './lib/stores/ui.svelte';
import App from './App.svelte';

const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
  await tick();
};
const key = async (init: KeyboardEventInit) => {
  window.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }));
  await settle();
};
let backend: TestBackend;
const view = () => document.querySelector('[data-testid="app"]')?.getAttribute('data-view');

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  render(App);
  await project.open('/home/me/lantern');
  await binder.select('s1');
  await settle();
});

afterEach(() => {
  cleanup();
  editorSession.reset();
  binder.reset();
  board.reset();
  collections.reset();
  project.info = null;
  ui.reset();
  clearMocks();
  vi.restoreAllMocks();
});

describe('view switching (DoD 14)', () => {
  it('Ctrl+1/2/3 switch Write, Corkboard, Outliner (also by key code), and the Spine room follows', async () => {
    await key({ key: '2', ctrlKey: true });
    expect(view()).toBe('corkboard');
    expect(document.querySelector('[data-testid="corkboard"]')?.getAttribute('data-scope')).toBe('folder:ch1');
    expect(document.querySelector('[data-testid="spine-board"]')?.getAttribute('aria-current')).toBe('page');
    await key({ key: '3', ctrlKey: true });
    expect(view()).toBe('outliner');
    expect(document.querySelector('[data-testid="outliner"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="spine-board"]')?.getAttribute('aria-current')).toBe('page');
    await key({ key: '&', code: 'Digit1', ctrlKey: true });
    expect(view()).toBe('write');
    expect(document.querySelector('[data-testid="write-view"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="spine-write"]')?.getAttribute('aria-current')).toBe('page');
  });

  it('ignores them while Settings is open and in focus mode', async () => {
    ui.settingsOpen = true;
    await key({ key: '2', ctrlKey: true });
    expect(view()).toBe('write');
    ui.settingsOpen = false;
    ui.setFocus(true);
    await key({ key: '3', ctrlKey: true });
    expect(view()).toBe('write');
  });

  it('Ctrl+. from a board goes back to Write in focus mode', async () => {
    await key({ key: '2', ctrlKey: true });
    await key({ key: '.', ctrlKey: true });
    expect(view()).toBe('write');
    expect(ui.focus).toBe(true);
  });
});

describe('M7a: the Plot view', () => {
  const q = (sel: string) => document.querySelector<HTMLElement>(sel);
  const all = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
  const shown = async () => {
    for (let i = 0; i < 500 && !q('[data-testid="plot-grid"]'); i++) await new Promise((r) => setTimeout(r, 10));
    await settle();
  };

  beforeEach(async () => {
    plot.reset();
    await backend.seedPlot({ plotlines: [{ id: 'main', name: 'Main plot' }] });
  });
  afterEach(() => settings.set('plotOrders', {}));

  it('Ctrl+5 (and Digit5) opens it: the Plot Spine room is current, its own view, no binder_tree or doc_read', async () => {
    const reads = backend.callsOf('doc_read').length;
    await key({ key: '5', ctrlKey: true });
    expect(view()).toBe('plot');
    await shown();
    expect(q('[data-testid="spine-plot"]')?.getAttribute('aria-current')).toBe('page');
    expect(q('[data-testid="spine-plot"]')?.getAttribute('aria-keyshortcuts')).toBe('Control+5');
    const main = q('[data-testid="plot-view"]')!;
    expect(main.tagName).toBe('SECTION');
    expect(main.dataset.page).toBe('plot');
    expect(main.dataset.order).toBe('manuscript');
    expect(document.querySelector('[data-testid="write-view"]')).not.toBeNull();
    await key({ key: '1', ctrlKey: true });
    expect(view()).toBe('write');
    await key({ key: '%', code: 'Digit5', ctrlKey: true });
    expect(view()).toBe('plot');
    expect(backend.callsOf('binder_tree')).toEqual([]);
    expect(backend.callsOf('doc_read').length).toBe(reads);
  });

  it('is ignored behind Settings and in focus mode', async () => {
    ui.settingsOpen = true;
    await key({ key: '5', ctrlKey: true });
    expect(view()).toBe('write');
    ui.settingsOpen = false;
    ui.setFocus(true);
    await key({ key: '5', ctrlKey: true });
    expect(view()).toBe('write');
  });

  it('shows rows, columns and cards with their selectors; one tab stop', async () => {
    await key({ key: '5', ctrlKey: true });
    await shown();
    expect(all('[data-testid="plot-column"]').map((c) => `${c.dataset.column}:${c.dataset.kind}`)).toEqual(['root:loose', 'ch1:chapter', 'ch2:chapter']);
    expect(all('[data-testid="plot-row"]').map((r) => r.dataset.plotline)).toEqual(['']);
    const grid = q('[data-testid="plot-grid"]')!;
    expect(grid.getAttribute('role')).toBe('grid');
    expect(grid.getAttribute('aria-colcount')).toBe('4');
    expect(grid.getAttribute('aria-rowcount')).toBe('2');
    const cards = all('[data-testid="plot-card"]');
    expect(cards.map((c) => c.dataset.id)).toEqual(['s4', 's1', 's2', 's3']);
    expect(cards[1].dataset.stub).toBe('false');
    expect(cards[1].getAttribute('aria-label')).toMatch(/^Platform, Draft, \d+ words?$/);
    expect(grid.querySelectorAll('[tabindex="0"]')).toHaveLength(1);
    expect(document.activeElement).toBe(cards[0]);
  });

  it('typing in an empty cell makes a stub there; Esc and an empty Enter send nothing', async () => {
    backend.editMetaOnDisk('s1', { meta: { plotlines: ['main'] } });
    await project.open('/home/me/lantern');
    await key({ key: '5', ctrlKey: true });
    await shown();
    const cell = () => q('[data-testid="plot-cell"][data-column="ch2"][data-plotline="main"]')!;
    expect(cell().dataset.empty).toBe('true');
    cell().focus();
    cell().dispatchEvent(new KeyboardEvent('keydown', { key: 'M', bubbles: true, cancelable: true }));
    const input = q('[data-testid="plot-cell-input"]') as HTMLInputElement;
    expect(input.value).toBe('M');
    expect(document.activeElement).toBe(input);
    expect(input.getAttribute('aria-label')).toBe('New scene in Chapter 2, Main plot');
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await settle();
    expect(q('[data-testid="plot-cell-input"]')).toBeNull();
    cell().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    const again = q('[data-testid="plot-cell-input"]') as HTMLInputElement;
    expect(again.value).toBe('');
    again.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await settle();
    expect(backend.callsOf('node_create')).toEqual([]);
    cell().dispatchEvent(new KeyboardEvent('keydown', { key: 'M', bubbles: true, cancelable: true }));
    const typing = q('[data-testid="plot-cell-input"]') as HTMLInputElement;
    const paste = Object.assign(new Event('paste', { bubbles: true, cancelable: true }), { clipboardData: { getData: () => 'ara finds\r\nthe letter' } });
    typing.dispatchEvent(paste);
    expect(typing.value).toBe('Mara finds the letter');
    typing.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true }));
    expect(backend.callsOf('node_create')).toEqual([]);
    typing.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await plot.settle();
    await settle();
    expect(backend.callsOf('node_create')).toEqual([
      { parent: 'ch2', kind: 'doc', title: 'Mara finds the letter', index: null, template: null, meta: { status: 'idea', meta: { plotlines: ['main'] } } },
    ]);
    const stub = q('[data-testid="plot-card"][data-stub="true"]')!;
    expect(stub.querySelector('[data-testid="plot-card-status"]')?.textContent).toBe('Idea');
    expect(stub.querySelector('[data-testid="plot-card-count"]')?.textContent).toBe('Not written yet');
    expect(document.activeElement).toBe(stub);
    expect(q('[data-testid="plot-announce"]')?.textContent).toBe('Added “Mara finds the letter” to Chapter 2');
  });

  it('Enter on a card inspects it, Enter again opens it in Write; Ctrl+5 comes back with the keys on that card', async () => {
    await key({ key: '5', ctrlKey: true });
    await shown();
    const card = () => q('[data-testid="plot-card"][data-id="s3"]')!;
    const enter = () => card().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    card().focus();
    enter();
    await settle();
    expect(view()).toBe('plot');
    expect(card().getAttribute('aria-current')).toBe('true');
    expect(q('[data-testid="plot-inspector"]')).not.toBeNull();
    enter();
    await settle();
    expect(view()).toBe('write');
    expect(editorSession.activeId).toBe('s3');
    await key({ key: '5', ctrlKey: true });
    await shown();
    expect(document.activeElement).toBe(card());
  });

  it('arrows move the one stop; Alt+← moves the card (node_move) and keeps the keys on it', async () => {
    await key({ key: '5', ctrlKey: true });
    await shown();
    const card = (id: string) => q(`[data-testid="plot-card"][data-id="${id}"]`)!;
    card('s1').focus();
    card('s1').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }));
    await settle();
    expect(document.activeElement).toBe(card('s2'));
    card('s2').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true }));
    await settle();
    expect(document.activeElement).toBe(card('s3'));
    card('s3').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', altKey: true, bubbles: true, cancelable: true }));
    await plot.settle();
    await settle();
    expect(backend.callsOf('node_move')).toEqual([{ id: 's3', parent: 'ch1', index: 2 }]);
    expect(document.activeElement).toBe(card('s3'));
    expect(card('s3').closest('[data-testid="plot-cell"]')?.getAttribute('data-column')).toBe('ch1');
    expect(q('[data-testid="plot-announce"]')?.textContent).toBe('Moved “Postmark” to Chapter 1');
  });
});

describe('M7b: the Plan view and the family panel', () => {
  const q = (sel: string) => document.querySelector<HTMLElement>(sel);
  const until = async (sel: string) => {
    for (let i = 0; i < 500 && !q(sel); i++) await new Promise((r) => setTimeout(r, 10));
    await settle();
  };

  it('the Plot toolbar\'s Plan opens its chunk: the Plot tab stays selected; Ctrl+5 goes back to the grid; no IPC', async () => {
    await key({ key: '5', ctrlKey: true });
    await until('[data-testid="plot-plan"]');
    const mark = backend.calls.length;
    q('[data-testid="plot-plan"]')!.click();
    await settle();
    expect(view()).toBe('plan');
    await until('[data-testid="plan-view"]');
    const main = q('[data-testid="plan-view"]')!;
    expect(main.tagName).toBe('SECTION');
    expect(main.dataset.page).toBe('plan');
    expect(main.dataset.step).toBe('1');
    expect(q('[data-testid="spine-plot"]')?.getAttribute('aria-current')).toBe('page');
    expect(backend.calls.slice(mark).map((c) => c.cmd)).toEqual([]);
    await key({ key: '5', ctrlKey: true });
    expect(view()).toBe('plot');
    ui.view = 'plan';
    await until('[data-testid="plan-close"]');
    q('[data-testid="plan-close"]')!.click();
    await settle();
    expect(view()).toBe('plot');
    ui.view = 'plan';
    await settle();
    await key({ key: '1', ctrlKey: true });
    expect(view()).toBe('write');
  });

  it('the family panel is its own chunk; Esc closes it and the focus goes back to the opener; it is modal', async () => {
    const opener = document.createElement('button');
    document.body.append(opener);
    ui.familyPanel = { person: { display: 'Ann Hale', culture: 'en', order: 'given-family', gender: 'u', parts: [] }, entry: null, opener };
    await until('[data-testid="family-panel"]');
    expect(q('[data-testid="family-panel"]')?.getAttribute('aria-modal')).toBe('true');
    await key({ key: '2', ctrlKey: true });
    expect(view()).toBe('write');
    q('[data-testid="family-panel"]')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await settle();
    expect(ui.familyPanel).toBeNull();
    expect(q('[data-testid="family-panel"]')).toBeNull();
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });
});

describe('M3 shortcuts', () => {
  it('Ctrl+4 shows History (the editor stays mounted); ignored behind Settings and in focus mode', async () => {
    await key({ key: '4', ctrlKey: true });
    expect(view()).toBe('history');
    for (let i = 0; i < 500 && !document.querySelector('[data-testid="history-view"]'); i++) await new Promise((r) => setTimeout(r, 10));
    expect(document.querySelector('[data-testid="history-view"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="write-view"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="spine-history"]')?.getAttribute('aria-current')).toBe('page');
    await key({ key: '1', ctrlKey: true });
    expect(view()).toBe('write');
    ui.settingsOpen = true;
    await key({ key: '$', code: 'Digit4', ctrlKey: true });
    expect(view()).toBe('write');
    ui.settingsOpen = false;
    ui.setFocus(true);
    await key({ key: '4', ctrlKey: true });
    expect(view()).toBe('write');
  });

  it('Ctrl+Shift+S opens the snapshot sheet (Ctrl+S alone only saves); views stay put behind it', async () => {
    await key({ key: 's', ctrlKey: true });
    expect(ui.snapshotOpen).toBe(false);
    await key({ key: 'S', code: 'KeyS', ctrlKey: true, shiftKey: true });
    expect(ui.snapshotOpen).toBe(true);
    expect(document.querySelector('[data-testid="snapshot-sheet"]')).not.toBeNull();
    await key({ key: '4', ctrlKey: true });
    expect(view()).toBe('write');
    await key({ key: ',', ctrlKey: true });
    expect(ui.settingsOpen).toBe(false);
  });

  it('Ctrl+Shift+F swaps Contents for the search panel and focuses the find field', async () => {
    await key({ key: 'F', code: 'KeyF', ctrlKey: true, shiftKey: true });
    const panel = document.querySelector('[data-testid="search-panel"]')!;
    expect(panel.closest('[inert]')).toBeNull();
    expect(document.querySelector('[data-testid="binder"]')?.closest('[inert]') ?? document.querySelector('.drawer-in.away')).not.toBeNull();
    await settle();
    expect(document.activeElement?.getAttribute('data-testid')).toBe('search-input');
  });
});

describe('unified spine & Help shortcuts (§14 #74)', () => {
  const ROOMS = ['write', 'board', 'plot', 'codex', 'history'];
  const roomTile = (r: string) => document.querySelector<HTMLElement>(`[data-testid="spine-${r}"]`)!;
  const jumpBtn = (s: string) => document.querySelector<HTMLElement>(`[data-testid="contents-jump-${s}"]`)!;
  const currentRooms = () => ROOMS.filter((r) => roomTile(r).getAttribute('aria-current') === 'page');

  afterEach(() => {
    search.hide();
    settings.contentsOpen = true;
    ui.settingsOpen = false;
  });

  it('exactly one Spine room carries aria-current="page"; Contents quick-jump tracks book sections', async () => {
    expect(currentRooms()).toEqual(['write']);
    await key({ key: '4', ctrlKey: true });
    expect(currentRooms()).toEqual(['history']);
    await key({ key: 'F', code: 'KeyF', ctrlKey: true, shiftKey: true });
    expect(currentRooms()).toEqual(['history']);
    expect(document.querySelector('[data-testid="spine-search"]')?.getAttribute('aria-pressed')).toBe('true');
    await key({ key: '1', ctrlKey: true });
    expect(currentRooms()).toEqual(['write']);
    search.hide();
    await settle();
    jumpBtn('trash').click();
    await settle();
    expect(jumpBtn('trash').getAttribute('aria-current')).toBe('true');
    jumpBtn('collections').click();
    await settle();
    expect(jumpBtn('collections').getAttribute('aria-current')).toBe('true');
    await key({ key: '\\', code: 'Backslash', ctrlKey: true });
    expect(settings.contentsOpen).toBe(false);
    expect(currentRooms()).toEqual(['write']);
  });

  it('F1 opens Help directly; ? opens Help on Write but yields in Plot and editable fields', async () => {
    await key({ key: 'F1' });
    expect(ui.settingsOpen).toBe(true);
    expect(ui.settingsPage).toBe('help');
    ui.settingsOpen = false;
    await settle();

    await key({ key: '?' });
    expect(ui.settingsOpen).toBe(true);
    expect(ui.settingsPage).toBe('help');
    ui.settingsOpen = false;
    await settle();

    const inp = document.createElement('input');
    document.body.append(inp);
    inp.focus();
    inp.dispatchEvent(new KeyboardEvent('keydown', { key: '?', bubbles: true, cancelable: true }));
    await settle();
    expect(ui.settingsOpen).toBe(false);
    inp.remove();

    await key({ key: '5', ctrlKey: true });
    for (let i = 0; i < 500 && !document.querySelector('[data-testid="plot-view"]'); i++) await new Promise((r) => setTimeout(r, 10));
    await settle();
    await key({ key: '?' });
    expect(ui.settingsOpen).toBe(false);
    expect(plot.guide).toBe(true);
    plot.guide = false;
    await settle();
    await key({ key: 'F1' });
    expect(ui.settingsOpen).toBe(true);
    expect(ui.settingsPage).toBe('help');
  });

  it('the bookmark unfolds Contents, steps past search and focuses the open scene\'s row, with no IPC', async () => {
    binder.toggle('ch1', false);
    settings.contentsOpen = false;
    search.show();
    await settle();
    backend.calls.length = 0;
    const mark = document.querySelector<HTMLElement>('[data-testid="spine-bookmark"]')!;
    expect(mark.getAttribute('aria-label')).toMatch(/^Platform: \d+ % into the manuscript$/);
    mark.click();
    await settle();
    expect(settings.contentsOpen).toBe(true);
    expect(search.open).toBe(false);
    const row = document.querySelector('[data-testid="binder-node"][data-node-id="s1"]');
    expect(row).not.toBeNull();
    expect(document.activeElement).toBe(row);
    expect(jumpBtn('manuscript').getAttribute('aria-current')).toBe('true');
    expect(backend.calls).toEqual([]);
  });
});
