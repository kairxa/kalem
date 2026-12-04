import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { createBackController, isBackLayerOpen } from '../mobile/back';
import { ui } from '../stores/ui.svelte';
import { sync } from '../ipc/sync';
import type { SyncSignin } from '../ipc/types/SyncSignin';
import { keysHold } from './keysHold.svelte';
import BookSheet from './components/sheets/BookSheet.svelte';
import DeviceLimitSheet from './components/sheets/DeviceLimitSheet.svelte';
import KeysSheet from './components/sheets/KeysSheet.svelte';
import PasswordSheet from './components/sheets/PasswordSheet.svelte';

function makeVisible(el: HTMLElement): void {
  vi.spyOn(el, 'getBoundingClientRect').mockReturnValue({
    x: 20,
    y: 40,
    width: 360,
    height: 480,
    top: 40,
    right: 380,
    bottom: 520,
    left: 20,
    toJSON: () => ({}),
  });
}

describe('Sync modal sheets viewModal and lock isolation', () => {
  let back: ReturnType<typeof createBackController>;

  beforeEach(() => {
    ui.reset();
    back = createBackController();
  });

  afterEach(() => {
    back.destroy();
    cleanup();
    ui.reset();
    vi.restoreAllMocks();
  });

  it('KeysSheet registers as a locked viewModal and swallows Android Back without closing Settings', async () => {
    ui.settingsOpen = true;
    const { unmount } = render(KeysSheet, { flow: 'signin', ondone: vi.fn() });
    await tick();

    const dialog = screen.getByTestId('sync-keys-sheet');
    expect(ui.hasViewModal).toBe(true);
    expect(ui.hasLockedViewModal).toBe(true);
    expect(dialog.dataset.modalLocked).toBe('true');
    expect(isBackLayerOpen()).toBe(true);

    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.settingsOpen).toBe(true);
    expect(screen.getByTestId('sync-keys-sheet')).toBeTruthy();

    makeVisible(dialog);
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.settingsOpen).toBe(true);
    expect(screen.getByTestId('sync-keys-sheet')).toBeTruthy();

    unmount();
    await tick();
    expect(ui.hasViewModal).toBe(false);
    expect(ui.hasLockedViewModal).toBe(false);
  });

  it('PasswordSheet tracks busy lock reactively and guards Android Back only while busy', async () => {
    ui.settingsOpen = true;
    const onclose = vi.fn();
    const { rerender, unmount } = render(PasswordSheet, {
      testid: 'sync-password-sheet',
      title: 'Change password',
      lines: ['Confirm your password.'],
      mode: 'single',
      fieldLabel: 'Password',
      action: 'Save',
      tone: 'plain',
      busy: false,
      busyText: 'Saving…',
      line: null,
      onsubmit: vi.fn(),
      onclose,
    });
    await tick();

    const dialog = screen.getByTestId('sync-password-sheet');
    makeVisible(dialog);
    expect(ui.hasViewModal).toBe(true);
    expect(ui.hasLockedViewModal).toBe(false);
    expect(dialog.dataset.modalLocked).toBeUndefined();

    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(onclose).toHaveBeenCalledOnce();
    expect(ui.settingsOpen).toBe(true);

    onclose.mockClear();
    await rerender({
      testid: 'sync-password-sheet',
      title: 'Change password',
      lines: ['Confirm your password.'],
      mode: 'single',
      fieldLabel: 'Password',
      action: 'Save',
      tone: 'plain',
      busy: true,
      busyText: 'Saving…',
      line: null,
      onsubmit: vi.fn(),
      onclose,
    });
    await tick();

    expect(ui.hasViewModal).toBe(true);
    expect(ui.hasLockedViewModal).toBe(true);
    expect(dialog.dataset.modalLocked).toBe('true');
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(onclose).not.toHaveBeenCalled();
    expect(ui.settingsOpen).toBe(true);

    await rerender({
      testid: 'sync-password-sheet',
      title: 'Change password',
      lines: ['Confirm your password.'],
      mode: 'single',
      fieldLabel: 'Password',
      action: 'Save',
      tone: 'plain',
      busy: false,
      busyText: 'Saving…',
      line: null,
      onsubmit: vi.fn(),
      onclose,
    });
    await tick();

    expect(ui.hasLockedViewModal).toBe(false);
    expect(dialog.dataset.modalLocked).toBeUndefined();
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(onclose).toHaveBeenCalledOnce();
    expect(ui.settingsOpen).toBe(true);

    unmount();
    await tick();
    expect(ui.hasViewModal).toBe(false);
    expect(ui.hasLockedViewModal).toBe(false);
  });

  it('BookSheet respects busy and dismissWhileBusy for lock state and Android Back', async () => {
    ui.settingsOpen = true;
    const oncancel = vi.fn();
    const { rerender, unmount } = render(BookSheet, {
      testid: 'sync-book-test-sheet',
      title: 'Sync this book',
      body: 'Details.',
      action: 'Turn on',
      busy: true,
      dismissWhileBusy: false,
      oncancel,
      returnFocus: vi.fn(),
    });
    await tick();

    const dialog = screen.getByTestId('sync-book-test-sheet');
    makeVisible(dialog);
    expect(ui.hasViewModal).toBe(true);
    expect(ui.hasLockedViewModal).toBe(true);
    expect(dialog.dataset.modalLocked).toBe('true');

    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(oncancel).not.toHaveBeenCalled();
    expect(ui.settingsOpen).toBe(true);

    await rerender({
      testid: 'sync-book-test-sheet',
      title: 'Sync this book',
      body: 'Details.',
      action: 'Turn on',
      busy: true,
      dismissWhileBusy: true,
      oncancel,
      returnFocus: vi.fn(),
    });
    await tick();

    expect(ui.hasLockedViewModal).toBe(false);
    expect(dialog.dataset.modalLocked).toBeUndefined();
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(oncancel).toHaveBeenCalledOnce();
    expect(ui.settingsOpen).toBe(true);

    unmount();
    await tick();
    expect(ui.hasViewModal).toBe(false);
    expect(ui.hasLockedViewModal).toBe(false);
  });

  it('DeviceLimitSheet locks viewModal while replacement is in flight', async () => {
    ui.settingsOpen = true;
    let finish!: (reply: SyncSignin) => void;
    vi.spyOn(sync, 'syncSigninReplace').mockImplementation(
      () => new Promise<SyncSignin>((resolve) => {
        finish = resolve;
      }),
    );

    const onclose = vi.fn();
    const ondone = vi.fn();
    const { unmount } = render(DeviceLimitSheet, {
      devices: [{ id: 'dev-1', platform: 'linux', added_day: '2026-12-01', seen_day: '2026-12-04' }],
      detail: (row) => `${row.platform} · ${row.seen_day}`,
      onclose,
      onrefresh: vi.fn(),
      ondone,
    });
    await tick();

    const dialog = screen.getByTestId('sync-limit-sheet');
    makeVisible(dialog);
    expect(ui.hasViewModal).toBe(true);
    expect(ui.hasLockedViewModal).toBe(false);

    await fireEvent.click(screen.getByTestId('sync-limit-pick'));
    await fireEvent.click(screen.getByTestId('sync-limit-replace'));
    await tick();

    expect(ui.hasLockedViewModal).toBe(true);
    expect(dialog.dataset.modalLocked).toBe('true');
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(onclose).not.toHaveBeenCalled();
    expect(ui.settingsOpen).toBe(true);

    finish({ kind: 'keys_not_saved' });
    await tick();
    await tick();
    expect(ondone).toHaveBeenCalledWith('keys');

    unmount();
    await tick();
    expect(ui.hasViewModal).toBe(false);
    expect(ui.hasLockedViewModal).toBe(false);
  });

  it('guards Report toast actions while a locked Sync sheet is active and preserves opener across DeviceLimit -> KeysSheet handoff', async () => {
    const opener = document.createElement('button');
    document.body.append(opener);
    ui.settingsOpen = true;
    ui.report(new Error('unexpected failure'));
    const earlyToast = ui.toasts.find((x) => x.action);
    expect(earlyToast?.action).toBeDefined();

    keysHold.raise('signin', vi.fn(), opener);
    const { unmount } = render(KeysSheet, {
      flow: 'signin',
      opener: keysHold.opener,
      ondone: () => {
        keysHold.take();
      },
    });
    await tick();

    expect(ui.hasLockedViewModal).toBe(true);
    earlyToast!.action!.run();
    expect(ui.settingsOpen).toBe(true);
    expect(ui.reportOpen).toBe(false);

    ui.report(new Error('second failure during lock'));
    expect(ui.toasts.at(-1)?.action).toBeUndefined();

    unmount();
    keysHold.reset();
    await tick();
    await tick();
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });
});
