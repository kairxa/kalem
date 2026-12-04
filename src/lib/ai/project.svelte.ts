import { untrack } from 'svelte';
import { project } from '../stores/project.svelte';
import { aiStore } from './store.svelte';

export function watchProject(): () => void {
  return $effect.root(() => {
    $effect(() => {
      const id = project.info?.id ?? null;
      untrack(() => aiStore.projectChanged(id));
    });
  });
}
