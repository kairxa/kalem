import type { SyncHint } from '../ipc/types/SyncHint';
import { onAppClose } from '../stores/backend';
import { syncStatus } from './status.svelte';

export interface HintCalls {
  hint: (hint: SyncHint) => void;
  focus: () => void;
}

export type WatchScene = (cb: (id: string | null) => void) => () => void;

export function startHints(calls: HintCalls, watchScene: WatchScene, subscribeClose: (hook: () => void) => () => void = onAppClose): () => void {
  const offs: (() => void)[] = [];
  let closeSent = false;
  const close = () => {
    if (closeSent) return;
    closeSent = true;
    calls.hint({ kind: 'close' });
  };
  const onVisibility = () => calls.hint(document.hidden ? { kind: 'hidden' } : { kind: 'open' });
  const onFocus = () => calls.focus();
  const onOnline = () => calls.hint({ kind: 'online' });
  document.addEventListener('visibilitychange', onVisibility);
  window.addEventListener('focus', onFocus);
  window.addEventListener('online', onOnline);
  window.addEventListener('pagehide', close);
  offs.push(
    () => document.removeEventListener('visibilitychange', onVisibility),
    () => window.removeEventListener('focus', onFocus),
    () => window.removeEventListener('online', onOnline),
    () => window.removeEventListener('pagehide', close),
  );
  offs.push(subscribeClose(close));
  offs.push(
    watchScene((id) => {
      if (id !== null && syncStatus.snapshot?.book != null) calls.hint({ kind: 'scene_switch', node_id: id });
    }),
  );
  return () => offs.forEach((off) => off());
}
