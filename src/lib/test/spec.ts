import { forceParsing } from '@codemirror/language';
import { EditorSelection, EditorState, type Extension } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { MarksMode } from '../editor/extensions/live';
import { marksFor } from '../editor/extensions/marks';
import { compartments, editorExtensions, lineSeparatorFor } from '../editor/setup';
import { makeView } from './dom';

export function parseSpec(spec: string): { doc: string; anchor: number; head: number } {
  const caret = spec.indexOf('|');
  if (caret >= 0) return { doc: spec.replace('|', ''), anchor: caret, head: caret };
  const a = spec.indexOf('⟦');
  if (a < 0) return { doc: spec, anchor: 0, head: 0 };
  const b = spec.indexOf('⟧') - 1;
  return { doc: spec.replace('⟦', '').replace('⟧', ''), anchor: a, head: b };
}

export function showSpec(state: EditorState): string {
  const { from, to, empty } = state.selection.main;
  const doc = state.sliceDoc();
  const off = (pos: number) => state.sliceDoc(0, pos).length;
  const [f, t] = [off(from), off(to)];
  return empty ? doc.slice(0, f) + '|' + doc.slice(f) : doc.slice(0, f) + '⟦' + doc.slice(f, t) + '⟧' + doc.slice(t);
}

export function openSpec(spec: string, mode: MarksMode = 'active-line', extra: Extension = []): EditorView {
  const { doc, anchor, head } = parseSpec(spec);
  const pos = (i: number) => doc.slice(0, i).replace(/\r\n/g, '\n').length;
  const view = makeView(
    EditorState.create({
      doc,
      selection: EditorSelection.single(pos(anchor), pos(head)),
      extensions: [editorExtensions(), lineSeparatorFor(doc), extra],
    }),
  );
  view.dispatch({ effects: compartments.marks.reconfigure(marksFor[mode]) });
  forceParsing(view, view.state.doc.length, 5000);
  return view;
}
