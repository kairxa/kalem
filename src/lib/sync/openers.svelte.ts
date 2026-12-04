import { sync } from '../ipc/sync';
import type { SyncMessageKey } from './i18n';

export type OpenerKind = 'portal' | 'checkout';

export interface Opener {
  readonly busy: boolean;
  readonly line: SyncMessageKey | null;
  readonly announced: SyncMessageKey | null;
  open(): Promise<void>;
}

export function createOpener(
  kind: OpenerKind,
  opts: { refreshAccount: () => Promise<void>; focusFallback: () => HTMLElement | null },
): Opener {
  let busy = $state(false);
  let line = $state<SyncMessageKey | null>(null);
  let announced = $state<SyncMessageKey | null>(null);
  return {
    get busy() {
      return busy;
    },
    get line() {
      return line;
    },
    get announced() {
      return announced;
    },
    async open() {
      if (busy) return;
      busy = true;
      line = null;
      announced = null;
      try {
        const answer = kind === 'portal' ? await sync.syncPortalOpen() : await sync.syncCheckoutOpen();
        if (answer.kind === 'opened') announced = 'sync.openers.opened';
        else if (answer.kind === 'no_customer') line = 'sync.billing.noCustomer';
        else if (answer.kind === 'hidden') {
          line = 'sync.billing.checkoutHidden';
          const pressed = document.activeElement instanceof HTMLElement ? document.activeElement : null;
          await opts.refreshAccount();
          if (pressed && !pressed.isConnected) opts.focusFallback()?.focus();
        } else if (answer.kind === 'refused') line = 'sync.openers.refused';
        else if (answer.kind === 'keys_unavailable') line = 'sync.keys.unavailable';
      } catch {
        line = 'sync.generic.unreachable';
      } finally {
        busy = false;
      }
    },
  };
}
