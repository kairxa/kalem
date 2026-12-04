import { binder } from './binder.svelte';
import { codex } from './codex.svelte';
import { editorSession } from './editorSession.svelte';
import { research } from './research.svelte';
import { revision } from './revision.svelte';

export async function afterProjectRestore(): Promise<void> {
  await Promise.all([codex.refresh(), research.load(), revision.load()]);
  await editorSession.dropGone((id) => !!binder.find(id) || codex.isEntry(id) || research.isNote(id));
}
