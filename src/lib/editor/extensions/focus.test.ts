import { afterEach, describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { makeView } from '../../test/dom';
import { activeParagraph, focusDim } from './focus';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

const DOC = 'Rain on the roof.\nMara checks the timetable.\n\nThe ferry.\n\nKai.\nAsano.\nReturns.';
const start = (n: number) => DOC.split('\n').slice(0, n - 1).reduce((s, l) => s + l.length + 1, 0);

function dimmed(v: EditorView): number[] {
  const out: number[] = [];
  v.plugin(focusDim)!.decorations.between(0, v.state.doc.length, (from, _to, deco) => {
    if (deco.spec.class === 'cm-focus-dim') out.push(v.state.doc.lineAt(from).number);
  });
  return out;
}

describe('focus dim', () => {
  it('finds the paragraph around the caret', () => {
    const at = (n: number) => activeParagraph(EditorState.create({ doc: DOC, selection: { anchor: start(n) } }));
    expect(at(1)).toEqual([1, 2]);
    expect(at(2)).toEqual([1, 2]);
    expect(at(3)).toEqual([1, 3]);
    expect(at(5)).toEqual([4, 5]);
    expect(activeParagraph(EditorState.create({ doc: '\n\nText' }))).toEqual([1, 1]);
    expect(at(7)).toEqual([6, 8]);
  });

  it('dims the inactive lines only, and follows the caret', () => {
    view = makeView(EditorState.create({ doc: DOC, selection: { anchor: start(4) }, extensions: [focusDim] }));
    expect(dimmed(view)).toEqual([1, 2, 3, 5, 6, 7, 8]);
    view.dispatch({ selection: { anchor: start(7) + 2 } });
    expect(dimmed(view)).toEqual([1, 2, 3, 4, 5]);
    view.dispatch({ selection: { anchor: start(1) } });
    expect(dimmed(view)).toEqual([3, 4, 5, 6, 7, 8]);
  });

  it('keeps the set when the caret moves inside the lit paragraph', () => {
    view = makeView(EditorState.create({ doc: DOC, selection: { anchor: start(6) }, extensions: [focusDim] }));
    const before = view.plugin(focusDim)!.decorations;
    view.dispatch({ selection: { anchor: start(8) + 3 } });
    expect(view.plugin(focusDim)!.decorations).toBe(before);
  });

  it('typing a blank line splits the paragraph and re-lights', () => {
    view = makeView(EditorState.create({ doc: DOC, selection: { anchor: start(2) }, extensions: [focusDim] }));
    view.dispatch({ changes: { from: start(2) - 1, insert: '\n' }, selection: { anchor: start(2) + 1 } });
    expect(dimmed(view)).not.toContain(3);
    expect(dimmed(view)).toContain(1);
  });
});
