import type { EditorState, Range } from '@codemirror/state';
import { Decoration, type DecorationSet, type EditorView } from '@codemirror/view';
import { imeSafeDecorations } from '../ime';

const blank = (state: EditorState, n: number) => /^\s*$/.test(state.doc.line(n).text);

export function activeParagraph(state: EditorState): [number, number] {
  const doc = state.doc;
  const at = doc.lineAt(state.selection.main.head).number;
  let last = at;
  let first = at;
  if (blank(state, at)) {
    let above = at - 1;
    while (above >= 1 && blank(state, above)) above--;
    if (above < 1) return [at, at];
    first = above;
  } else {
    while (last < doc.lines && !blank(state, last + 1)) last++;
  }
  while (first > 1 && !blank(state, first - 1)) first--;
  return [first, last];
}

const DIM = Decoration.line({ class: 'cm-focus-dim' });

export function buildFocus(view: EditorView): DecorationSet {
  const { doc } = view.state;
  const [first, last] = activeParagraph(view.state);
  const out: Range<Decoration>[] = [];
  let prev = 0;
  for (const { from, to } of view.visibleRanges) {
    for (let n = Math.max(doc.lineAt(from).number, prev + 1); n <= doc.lineAt(to).number; n++) {
      prev = n;
      if (n < first || n > last) out.push(DIM.range(doc.line(n).from));
    }
  }
  return Decoration.set(out);
}

export const focusDim = imeSafeDecorations(buildFocus, {
  needsRebuild: (u) => {
    if (u.docChanged || u.viewportChanged) return true;
    if (!u.selectionSet) return false;
    const a = activeParagraph(u.startState);
    const b = activeParagraph(u.state);
    return a[0] !== b[0] || a[1] !== b[1];
  },
});
