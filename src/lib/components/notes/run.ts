import type { EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { addComment } from '../../editor/comments';
import { imageDocId } from '../../editor/extensions/images';
import { insertFootnote } from '../../editor/footnotes';
import { binder } from '../../stores/binder.svelte';
import { deskRoom, hasWideMargin } from '../../stores/media.svelte';
import { notes } from '../../stores/notes.svelte';
import { ui } from '../../stores/ui.svelte';

export function marginShown(): boolean {
  return hasWideMargin() && !deskRoom.tight && !ui.focus;
}

export function notesHere(state: EditorState): boolean {
  const id = state.facet(imageDocId);
  if (!id) return true;
  const at = binder.find(id);
  return !!at && at.node.kind === 'doc' && !at.inTrash;
}

export function runComment(view: EditorView): boolean {
  if (!notesHere(view.state)) return true;
  const r = addComment(view);
  if (!r) return false;
  if ('refused' in r) return true;
  if (!marginShown()) return true;
  notes.requestFocus('id' in r ? r.id : r.existing, 'id' in r);
  notes.refresh(view);
  return true;
}

export function runFootnote(view: EditorView): boolean {
  if (!notesHere(view.state)) return true;
  const r = insertFootnote(view);
  if (!r) return false;
  if ('refused' in r) return true;
  if (marginShown()) {
    notes.requestFocus(r.id, true);
    notes.refresh(view);
  } else {
    view.dispatch({ selection: { anchor: r.textPos }, scrollIntoView: true, userEvent: 'select' });
    view.focus();
  }
  return true;
}
