import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const setFullscreen = vi.fn(async (_on: boolean) => {});
vi.mock('../components/titlebar/window', () => ({ setFullscreen: (on: boolean) => setFullscreen(on) }));

const { ui } = await import('./ui.svelte');

beforeEach(() => setFullscreen.mockClear());
afterEach(() => ui.reset());

describe('focus mode', () => {
  it('goes fullscreen on enter and back on exit, once each', () => {
    ui.setFocus(true);
    ui.setFocus(true);
    expect(ui.focus).toBe(true);
    expect(setFullscreen.mock.calls).toEqual([[true]]);
    ui.setFocus(false);
    expect(ui.focus).toBe(false);
    expect(setFullscreen.mock.calls).toEqual([[true], [false]]);
  });

  it('reset leaves focus mode and closes Settings', () => {
    ui.setFocus(true);
    ui.settingsOpen = true;
    ui.reset();
    expect(ui.focus).toBe(false);
    expect(ui.settingsOpen).toBe(false);
    expect(setFullscreen.mock.calls.at(-1)).toEqual([false]);
  });
});

describe('M7a: the Plot tab', () => {
  it('is the fifth tab view, and Ctrl+5 is an app shortcut (by key and by code)', async () => {
    const { TAB_VIEWS } = await import('./ui.svelte');
    const { isAppShortcut } = await import('./shortcuts');
    expect(TAB_VIEWS).toEqual(['write', 'corkboard', 'outliner', 'history', 'plot']);
    const k = (init: KeyboardEventInit) => new KeyboardEvent('keydown', init);
    expect(isAppShortcut(k({ key: '5', ctrlKey: true }))).toBe(true);
    expect(isAppShortcut(k({ key: '%', code: 'Digit5', ctrlKey: true }))).toBe(true);
    expect(isAppShortcut(k({ key: '5' }))).toBe(false);
    expect(isAppShortcut(k({ key: '6', ctrlKey: true }))).toBe(false);
  });
});
