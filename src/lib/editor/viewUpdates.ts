import { EditorView, type ViewUpdate } from '@codemirror/view';

const listeners = new Set<(update: ViewUpdate) => void>();

export function onViewUpdate(fn: (update: ViewUpdate) => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

export const viewUpdates = EditorView.updateListener.of((update) => {
  for (const fn of listeners) fn(update);
});
