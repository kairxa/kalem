import { redo, redoDepth, undo, undoDepth } from '@codemirror/commands';
import { editorView } from '../editor/codemirror';

function activeEditableView() {
  const view = editorView();
  if (!view || !view.dom.isConnected || view.state.readOnly) return null;
  return view;
}

export function isEditorProseFocused(): boolean {
  const view = activeEditableView();
  if (!view || typeof document === 'undefined') return false;
  const activeEl = document.activeElement;
  if (!(activeEl instanceof Element)) return false;
  if (activeEl === view.contentDOM) return true;
  return (
    view.contentDOM.contains(activeEl) &&
    !activeEl.closest('input, textarea, select, button, [contenteditable="false"]')
  );
}

export function canEditorUndo(_rev: number): boolean {
  const view = activeEditableView();
  if (!view || view.composing) return false;
  return undoDepth(view.state) > 0;
}

export function canEditorRedo(_rev: number): boolean {
  const view = activeEditableView();
  if (!view || view.composing) return false;
  return redoDepth(view.state) > 0;
}

export function runEditorUndo(onTick?: () => void): boolean {
  const view = activeEditableView();
  if (!view || view.composing || !isEditorProseFocused()) return false;
  const ok = undo(view);
  view.focus();
  onTick?.();
  return ok;
}

export function runEditorRedo(onTick?: () => void): boolean {
  const view = activeEditableView();
  if (!view || view.composing || !isEditorProseFocused()) return false;
  const ok = redo(view);
  view.focus();
  onTick?.();
  return ok;
}

export function collapseEditorSelection(): void {
  const view = editorView();
  if (!view) return;
  const head = view.state.selection.main.head;
  view.dispatch({ selection: { anchor: head } });
  view.focus();
}
