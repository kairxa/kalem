import { binder } from './binder.svelte';
import { codex } from './codex.svelte';
import { editorSession } from './editorSession.svelte';
import { research } from './research.svelte';
import { revision } from './revision.svelte';

const restoreHooks = new Set<() => Promise<void> | void>();

export function registerProjectRestoreHook(fn: () => Promise<void> | void): () => void {
  restoreHooks.add(fn);
  return () => {
    restoreHooks.delete(fn);
  };
}

export async function afterProjectRestore(): Promise<void> {
  await Promise.all([codex.refresh(), research.load(), revision.load()]);
  await editorSession.dropGone((id) => !!binder.find(id) || codex.isEntry(id) || research.isNote(id));
  await Promise.all([...restoreHooks].map((fn) => fn()));
}
