import type { EditorView } from '@codemirror/view';
import { editorSession } from '../../stores/editorSession.svelte';
import { ui } from '../../stores/ui.svelte';

function selectionName(view: EditorView): { name: string; error: 'multiline' | 'blank' | null } {
  const { from, to } = view.state.selection.main;
  const doc = view.state.doc;
  if (doc.lineAt(from).number !== doc.lineAt(to).number) return { name: '', error: 'multiline' };
  const name = view.state.sliceDoc(from, to).replace(/\s+/g, ' ').trim();
  return { name, error: name ? null : 'blank' };
}

export function openCodexCreate(view: EditorView): boolean {
  if (!editorSession.activeId || ui.codexCreate) return false;
  const { from } = view.state.selection.main;
  const at = view.coordsAtPos(from, 1) ?? view.coordsAtPos(from, -1);
  const box = view.contentDOM.getBoundingClientRect();
  const { name, error } = selectionName(view);
  ui.codexCreate = {
    name,
    error,
    left: at?.left ?? box.left,
    top: at?.top ?? box.top,
    bottom: at?.bottom ?? box.top + 24,
  };
  return true;
}
