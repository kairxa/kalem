import { describe, expect, it } from 'vitest';
import { matchGlobalShortcut } from './shortcuts';

function keyEvent(init: KeyboardEventInit): KeyboardEvent {
  return new KeyboardEvent('keydown', init);
}

describe('matchGlobalShortcut', () => {
  it('matches view digits, codex, snapshot, search, timeline, contents, focus, and settings shortcuts', () => {
    expect(matchGlobalShortcut(keyEvent({ key: '1', ctrlKey: true }), false)).toMatchObject({ kind: 'view', modalBlocked: true });
    expect(matchGlobalShortcut(keyEvent({ key: '6', ctrlKey: true }), false)).toMatchObject({ kind: 'codex', modalBlocked: true });
    expect(matchGlobalShortcut(keyEvent({ key: 'S', ctrlKey: true, shiftKey: true }), false)).toMatchObject({ kind: 'snapshot', modalBlocked: true });
    expect(matchGlobalShortcut(keyEvent({ key: 'F', metaKey: true, shiftKey: true }), false)).toMatchObject({ kind: 'search', modalBlocked: true });
    expect(matchGlobalShortcut(keyEvent({ key: 'T', ctrlKey: true, shiftKey: true }), false)).toMatchObject({ kind: 'timeline', modalBlocked: true });
    expect(matchGlobalShortcut(keyEvent({ key: '\\', ctrlKey: true }), false)).toMatchObject({ kind: 'contents', modalBlocked: true, settingsBlocked: true });
    expect(matchGlobalShortcut(keyEvent({ key: '|', code: 'Backslash', ctrlKey: true, shiftKey: true }), false)).toMatchObject({ kind: 'contents', settingsBlocked: true });
    expect(matchGlobalShortcut(keyEvent({ key: '.', ctrlKey: true }), false)).toMatchObject({ kind: 'focus', settingsBlocked: true });
    expect(matchGlobalShortcut(keyEvent({ key: ',', ctrlKey: true }), false)).toMatchObject({ kind: 'settings', modalBlocked: true });
    expect(matchGlobalShortcut(keyEvent({ key: ',', code: 'Backslash', ctrlKey: true }), false)).toMatchObject({ kind: 'contents', modalBlocked: true, settingsBlocked: true });
  });

  it('matches save, escape, and debug-only perf overlay shortcuts without modalBlocked', () => {
    expect(matchGlobalShortcut(keyEvent({ key: 's', ctrlKey: true }), false)).toEqual({ kind: 'save' });
    expect(matchGlobalShortcut(keyEvent({ key: 'Escape' }), false)).toEqual({ kind: 'escape' });
    expect(matchGlobalShortcut(keyEvent({ key: 'p', ctrlKey: true, altKey: true }), false)).toBeNull();
    expect(matchGlobalShortcut(keyEvent({ key: 'p', ctrlKey: true, altKey: true }), true)).toEqual({ kind: 'perf' });
  });

  it('ignores Alt-modified primary shortcuts', () => {
    expect(matchGlobalShortcut(keyEvent({ key: '1', ctrlKey: true, altKey: true }), false)).toBeNull();
    expect(matchGlobalShortcut(keyEvent({ key: 's', ctrlKey: true, altKey: true }), false)).toBeNull();
    expect(matchGlobalShortcut(keyEvent({ key: '\\', ctrlKey: true, altKey: true }), false)).toBeNull();
    expect(matchGlobalShortcut(keyEvent({ key: 'f', ctrlKey: true, altKey: true }), false)).toBeNull();
    expect(matchGlobalShortcut(keyEvent({ key: 'f', metaKey: true, altKey: true }), false)).toBeNull();
  });

  it('matches in-scene find, non-Mac replace, and F3 navigation without clashing with project search', () => {
    expect(matchGlobalShortcut(keyEvent({ key: 'f', ctrlKey: true }), false)).toEqual({
      kind: 'sceneFind',
      replace: false,
      modalBlocked: true,
      settingsBlocked: true,
    });
    expect(matchGlobalShortcut(keyEvent({ key: 'h', ctrlKey: true }), false)).toEqual({
      kind: 'sceneFind',
      replace: true,
      modalBlocked: true,
      settingsBlocked: true,
    });
    expect(matchGlobalShortcut(keyEvent({ key: 'f', metaKey: true }), false)).toBeNull();
    expect(matchGlobalShortcut(keyEvent({ key: 'F', ctrlKey: true, shiftKey: true }), false)).toMatchObject({ kind: 'search' });
    expect(matchGlobalShortcut(keyEvent({ key: 'F3' }), false)).toEqual({
      kind: 'sceneFindNav',
      dir: 1,
      modalBlocked: true,
      settingsBlocked: true,
    });
    expect(matchGlobalShortcut(keyEvent({ key: 'F3', shiftKey: true }), false)).toEqual({
      kind: 'sceneFindNav',
      dir: -1,
      modalBlocked: true,
      settingsBlocked: true,
    });
  });
});
