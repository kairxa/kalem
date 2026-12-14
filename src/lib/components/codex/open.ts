import { tick } from 'svelte';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { ui } from '../../stores/ui.svelte';

export async function openEntry(id: string, { focus = true } = {}): Promise<void> {
  if (focus) ui.closeNarrowContents();
  ui.codexReturn = ui.view === 'codex';
  if (ui.view !== 'write') ui.view = 'write';
  await editorSession.open(id, { holdInput: focus });
  if (!focus || editorSession.activeId !== id) return;
  await tick();
  editorSession.focus();
}

export async function openMention(doc: string, from: number, to: number): Promise<void> {
  binder.selectedId = doc;
  if (ui.view !== 'write') ui.view = 'write';
  await tick();
  await editorSession.select(doc, from, to);
}
