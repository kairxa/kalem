import { beforeEach, describe, expect, it, vi } from 'vitest';

import { createOpener } from './openers.svelte';

const { checkoutOpen, portalOpen } = vi.hoisted(() => ({ checkoutOpen: vi.fn(), portalOpen: vi.fn() }));
vi.mock('../ipc/sync', () => ({
  sync: { syncCheckoutOpen: checkoutOpen, syncPortalOpen: portalOpen },
}));

beforeEach(() => {
  document.body.innerHTML = '';
  vi.clearAllMocks();
});

function buttons(): { pressed: HTMLButtonElement; fallback: HTMLButtonElement } {
  const pressed = document.createElement('button');
  const fallback = document.createElement('button');
  document.body.append(pressed, fallback);
  pressed.focus();
  return { pressed, fallback };
}

describe('createOpener', () => {
  it('hidden re-reads the account and keeps the focus on the button that stays', async () => {
    const { pressed, fallback } = buttons();
    checkoutOpen.mockResolvedValue({ kind: 'hidden' });
    const refreshAccount = vi.fn(async () => {});
    const opener = createOpener('checkout', { refreshAccount, focusFallback: () => fallback });
    await opener.open();
    expect(opener.line).toBe('sync.billing.checkoutHidden');
    expect(refreshAccount).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(pressed);
  });

  it('hidden moves the focus to the fallback when the button unmounted', async () => {
    const { pressed, fallback } = buttons();
    checkoutOpen.mockResolvedValue({ kind: 'hidden' });
    const opener = createOpener('checkout', {
      refreshAccount: async () => pressed.remove(),
      focusFallback: () => fallback,
    });
    await opener.open();
    expect(document.activeElement).toBe(fallback);
  });

  it('one submit per press: a second open while busy sends nothing', async () => {
    const { fallback } = buttons();
    let release!: () => void;
    portalOpen.mockReturnValue(new Promise((resolve) => (release = () => resolve({ kind: 'opened' }))));
    const opener = createOpener('portal', { refreshAccount: async () => {}, focusFallback: () => fallback });
    const first = opener.open();
    await opener.open();
    expect(portalOpen).toHaveBeenCalledTimes(1);
    expect(opener.busy).toBe(true);
    release();
    await first;
    expect(opener.busy).toBe(false);
    expect(opener.announced).toBe('sync.openers.opened');
  });
});
