import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';

const fake = {
  minimize: vi.fn(async () => {}),
  toggleMaximize: vi.fn(async () => {}),
  close: vi.fn(async () => {}),
  maximized: false,
  isMaximized: vi.fn(async () => fake.maximized),
  resized: null as null | (() => void),
  unlisten: vi.fn(),
  onResized: vi.fn(async (cb: () => void) => {
    fake.resized = cb;
    return fake.unlisten;
  }),
};
let hasWindow = true;
vi.mock('./window', () => ({
  appWindow: () => (hasWindow ? fake : null),
  hasWindowApi: () => hasWindow,
  setFullscreen: async () => {},
}));

const { default: Titlebar } = await import('./Titlebar.svelte');
const { ui } = await import('../../stores/ui.svelte');
const { setLocale } = await import('../../i18n');
import type { SyncSnapshot } from '../../ipc/types/SyncSnapshot';

const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
  await tick();
};

beforeEach(() => {
  hasWindow = true;
  fake.maximized = false;
  vi.clearAllMocks();
});
afterEach(() => {
  cleanup();
  ui.reset();
  setLocale('en');
});

describe('Titlebar', () => {
  it('the bar is a drag region; its buttons are not', () => {
    render(Titlebar);
    const bar = screen.getByTestId('titlebar');
    expect(bar.getAttribute('data-tauri-drag-region')).toBe('deep');
    for (const b of bar.querySelectorAll('button')) expect(b.hasAttribute('data-tauri-drag-region')).toBe(false);
  });

  it('minimise, maximise and close call the window API', async () => {
    render(Titlebar);
    await fireEvent.click(screen.getByTestId('window-min'));
    await fireEvent.click(screen.getByTestId('window-max'));
    await fireEvent.click(screen.getByTestId('window-close'));
    expect(fake.minimize).toHaveBeenCalledOnce();
    expect(fake.toggleMaximize).toHaveBeenCalledOnce();
    expect(fake.close).toHaveBeenCalledOnce();
  });

  it('swaps the maximise icon and label when the window is maximised (onResized + isMaximized)', async () => {
    const { unmount } = render(Titlebar);
    await settle();
    const max = screen.getByTestId('window-max');
    expect(max.dataset.maximized).toBe('false');
    expect(max.getAttribute('aria-label')).toBe('Maximise');

    fake.maximized = true;
    fake.resized!();
    await settle();
    expect(max.dataset.maximized).toBe('true');
    expect(max.getAttribute('aria-label')).toBe('Restore');
    expect(max.querySelector('path')).not.toBeNull();

    setLocale('id');
    await tick();
    expect(max.getAttribute('aria-label')).toBe('Pulihkan');

    unmount();
    expect(fake.unlisten).toHaveBeenCalledOnce();
  });

  it('alpha.4: the gear asks for Settings directly (the tab used last), for About while an update is ready, and closes an open sheet; window buttons hide without a window', async () => {
    hasWindow = false;
    const { update } = await import('../../update/update.svelte');
    const onsettings = vi.fn();
    render(Titlebar, { onsettings });
    expect(screen.queryByTestId('window-min')).toBeNull();
    const gear = screen.getByTestId('settings-open');
    expect(gear.getAttribute('aria-haspopup')).toBe('dialog');
    await fireEvent.click(gear);
    expect(onsettings).toHaveBeenLastCalledWith(undefined);
    expect(screen.queryByTestId('settings-menu')).toBeNull();
    update.status = { state: 'ready', offer: { version: '0.1.0-alpha.4', notes: '', pub_date: null }, failure: null } as unknown as typeof update.status;
    await tick();
    expect(gear.dataset.update).toBe('ready');
    await fireEvent.click(gear);
    expect(onsettings).toHaveBeenLastCalledWith('about');
    ui.settingsOpen = true;
    await tick();
    await fireEvent.click(gear);
    expect(onsettings).toHaveBeenLastCalledWith(undefined);
    ui.settingsOpen = false;
    update.status = null;
  });

  it('five view tabs (M7a: Plot after History), each with its Ctrl+n; a click asks for its view', async () => {
    const onview = vi.fn();
    const { project } = await import('../../stores/project.svelte');
    project.info = { id: 'p1', title: 'T', root: '/p' } as typeof project.info;
    render(Titlebar, { onview });
    const tabs = [...screen.getByTestId('view-tabs').querySelectorAll<HTMLElement>('[role="tab"]')];
    expect(tabs.map((x) => x.dataset.testid)).toEqual(['view-tab-write', 'view-tab-corkboard', 'view-tab-outliner', 'view-tab-history', 'view-tab-plot']);
    expect(tabs.map((x) => x.getAttribute('aria-keyshortcuts'))).toEqual(['Control+1', 'Control+2', 'Control+3', 'Control+4', 'Control+5']);
    expect(tabs.map((x) => x.title)).toEqual(['Write (Ctrl 1)', 'Corkboard (Ctrl 2)', 'Outliner (Ctrl 3)', 'History (Ctrl 4)', 'Plot (Ctrl 5)']);
    expect(tabs[4].textContent).toBe('PlotCtrl 5');
    await fireEvent.click(tabs[4]);
    expect(onview).toHaveBeenCalledWith('plot');
    ui.view = 'plot';
    await tick();
    expect(tabs[4].getAttribute('aria-selected')).toBe('true');
    expect(tabs[4].tabIndex).toBe(0);
    ui.view = 'plan';
    await tick();
    expect(tabs.map((x) => x.getAttribute('aria-selected'))).toEqual(['false', 'false', 'false', 'false', 'true']);
    expect(tabs[4].tabIndex).toBe(0);
    ui.view = 'plot';
    await tick();
    setLocale('id');
    await tick();
    expect(tabs[4].textContent).toBe('AlurCtrl 5');
    project.info = null;
  });

  it('in focus mode everything but the window buttons is inert', async () => {
    render(Titlebar);
    ui.focus = true;
    await tick();
    const inert = (el: Element | null) => !!el && (el.hasAttribute('inert') || (el as { inert?: boolean }).inert === true);
    expect(inert(screen.getByTestId('settings-open').closest('.lead'))).toBe(true);
    for (let el: Element | null = screen.getByTestId('window-close'); el; el = el.parentElement) expect(inert(el)).toBe(false);
  });
});

describe('the Sync pill slot (Sync E4 3a-1, A2)', () => {
  afterEach(async () => {
    const { capabilities } = await import('../../sync/capabilities.svelte');
    capabilities.reset();
    const { syncStatus } = await import('../../sync/status.svelte');
    syncStatus.reset();
    const { project } = await import('../../stores/project.svelte');
    project.info = null;
    const { ui } = await import('../../stores/ui.svelte');
    ui.syncPill = null;
  });

  it('renders nothing until the runtime sets the pill', async () => {
    const { capabilities } = await import('../../sync/capabilities.svelte');
    const { project } = await import('../../stores/project.svelte');
    capabilities.sync = true;
    project.info = { id: 'p1', title: 'T', root: '/p' } as typeof project.info;
    render(Titlebar);
    expect(screen.queryByTestId('sync-state')).toBeNull();
    expect(screen.queryByTestId('sync-announce')).toBeNull();
  });

  it("the runtime's pill renders nothing without a synced book (A3), and the button with one", async () => {
    const { capabilities } = await import('../../sync/capabilities.svelte');
    const { default: SyncPill } = await import('../../sync/components/SyncPill.svelte');
    const { syncStatus } = await import('../../sync/status.svelte');
    const { project } = await import('../../stores/project.svelte');
    const { ui } = await import('../../stores/ui.svelte');
    const statesMod = await import('../../../dev/sync-state-fixtures.json');
    const states = statesMod.default as Record<string, SyncSnapshot | null>;
    capabilities.sync = true;
    capabilities.pill = SyncPill;
    project.info = { id: 'p1', title: 'T', root: '/p' } as typeof project.info;
    render(Titlebar);
    expect(screen.getByTestId('sync-announce')).not.toBeNull();
    expect(screen.queryByTestId('sync-state')).toBeNull();
    expect(ui.syncPill).toBeNull();
    const synced = structuredClone(states['synced'])!;
    synced.book!.last_settled = Date.now() - 30_000;
    syncStatus.snapshot = synced;
    await settle();
    const pill = screen.getByTestId('sync-state');
    expect(pill.closest('[data-testid="crumb"]')).not.toBeNull();
    expect(pill.tagName).toBe('BUTTON');
    expect(pill.textContent).toBe('Synced · just now');
    expect(ui.syncPill).toBe(pill);
    syncStatus.snapshot = structuredClone(states['window-off'])!;
    await settle();
    expect(screen.getByTestId('sync-state').textContent).toBe('Sync off');
    expect(ui.syncPill).toBe(screen.getByTestId('sync-state'));
    syncStatus.snapshot = { ...structuredClone(states['window-off'])!, bound: false };
    await settle();
    expect(screen.queryByTestId('sync-state')).toBeNull();
    expect(ui.syncPill).toBeNull();
  });

  it('keeps focus inside Settings across all three window controls and marks Titlebar inert during view-local modals', async () => {
    const { project } = await import('../../stores/project.svelte');
    project.info = { id: 'p1', title: 'T', root: '/p' } as typeof project.info;
    render(Titlebar);
    await settle();

    ui.settingsOpen = true;
    await tick();
    for (const id of ['window-min', 'window-max', 'window-close']) {
      const btn = screen.getByTestId(id);
      expect(btn.getAttribute('tabindex')).toBe('-1');
      const down = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
      btn.dispatchEvent(down);
      expect(down.defaultPrevented).toBe(true);
    }
    ui.settingsOpen = false;
    await tick();
    for (const id of ['window-min', 'window-max', 'window-close']) {
      expect(screen.getByTestId(id).getAttribute('tabindex')).toBeNull();
    }

    const release = ui.acquireViewModal();
    await tick();
    expect(screen.getByTestId('view-tabs').inert).toBe(true);
    expect(screen.getByTestId('compile-open').inert).toBe(true);
    expect(screen.getByTestId('settings-open').inert).toBe(true);
    for (const id of ['window-min', 'window-max', 'window-close']) {
      const btn = screen.getByTestId(id);
      expect(btn.getAttribute('tabindex')).toBe('-1');
      const down = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
      btn.dispatchEvent(down);
      expect(down.defaultPrevented).toBe(true);
    }
    release();
    await tick();
    expect(screen.getByTestId('view-tabs').inert).toBe(false);
    expect(screen.getByTestId('compile-open').inert).toBe(false);
    expect(screen.getByTestId('settings-open').inert).toBe(false);
    for (const id of ['window-min', 'window-max', 'window-close']) {
      expect(screen.getByTestId(id).getAttribute('tabindex')).toBeNull();
    }

    const stale = ui.acquireViewModal();
    ui.reset();
    const fresh = ui.acquireViewModal();
    stale();
    expect(ui.hasViewModal).toBe(true);
    expect(ui.viewModalCount).toBe(1);
    fresh();
    expect(ui.hasViewModal).toBe(false);
  });

  it('keeps settings-open inert when a locked view modal is open over Settings', async () => {
    const { project } = await import('../../stores/project.svelte');
    project.info = { id: 'p1', title: 'T', root: '/p' } as typeof project.info;
    const closeSettings = vi.fn(async () => {});
    const onsettings = vi.fn();
    render(Titlebar, { closeSettings, onsettings });
    await settle();

    ui.settingsOpen = true;
    const releaseModal = ui.acquireViewModal();
    await tick();
    expect(screen.getByTestId('view-tabs').inert).toBe(true);
    expect(screen.getByTestId('compile-open').inert).toBe(true);
    expect(screen.getByTestId('settings-open').inert).toBe(false);

    const releaseLock = ui.acquireViewModalLock();
    await tick();
    expect(screen.getByTestId('settings-open').inert).toBe(true);
    await fireEvent.click(screen.getByTestId('settings-open'));
    expect(closeSettings).not.toHaveBeenCalled();
    expect(onsettings).not.toHaveBeenCalled();

    releaseLock();
    await tick();
    expect(screen.getByTestId('settings-open').inert).toBe(false);
    await fireEvent.click(screen.getByTestId('settings-open'));
    expect(closeSettings).toHaveBeenCalledOnce();

    releaseModal();
    const staleLock = ui.acquireViewModalLock();
    ui.reset();
    const freshLock = ui.acquireViewModalLock();
    staleLock();
    expect(ui.hasLockedViewModal).toBe(true);
    expect(ui.viewModalLockedCount).toBe(1);
    freshLock();
    expect(ui.hasLockedViewModal).toBe(false);
  });
});
