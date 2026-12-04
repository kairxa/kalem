import { untrack } from 'svelte';
import { aiStore } from './store.svelte';

export function whileModel(register: () => () => void): () => void {
  let off: (() => void) | null = null;
  const stop = $effect.root(() => {
    $effect(() => {
      const on = !!aiStore.model;
      untrack(() => {
        if (on && !off) off = register();
        else if (!on && off) {
          off();
          off = null;
        }
      });
    });
  });
  return () => {
    stop();
    off?.();
    off = null;
  };
}
