import { afterEach, describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { makeView } from '../../test/dom';
import { editorExtensions } from '../setup';
import { setSearchMarks } from './searchMarks';

let view: EditorView | null = null;
afterEach(() => {
  setSearchMarks(null);
  view?.destroy();
  view = null;
});

const open = (doc: string) => (view = makeView(EditorState.create({ doc, extensions: editorExtensions() })));
const marks = (v: EditorView) => [...v.contentDOM.querySelectorAll('.cm-search-hit')].map((e) => e.textContent);
const q = (text: string, o: Partial<{ regex: boolean; matchCase: boolean; wholeWord: boolean }> = {}) => ({ query: { text, regex: false, matchCase: false, wholeWord: false, ...o } });

describe('search marks', () => {
  it('marks every match, following the flags, and clears', () => {
    const v = open('The ferry left. A Ferry came. ferryman');
    setSearchMarks(q('ferry'));
    expect(marks(v)).toEqual(['ferry', 'Ferry', 'ferry']);
    setSearchMarks(q('ferry', { matchCase: true }));
    expect(marks(v)).toEqual(['ferry', 'ferry']);
    setSearchMarks(q('ferry', { wholeWord: true }));
    expect(marks(v)).toEqual(['ferry', 'Ferry']);
    setSearchMarks(null);
    expect(marks(v)).toEqual([]);
  });

  it('typing a new match marks it', () => {
    const v = open('one boat');
    setSearchMarks(q('boat'));
    v.dispatch({ changes: { from: v.state.doc.length, insert: ', two boats' } });
    expect(marks(v)).toEqual(['boat', 'boat']);
  });

  it('a regex: the ranges Rust found, mapped through typing; replaced when set again', () => {
    const v = open('The ferry left. A Ferry came.');
    setSearchMarks({ ranges: [{ from: 4, to: 9 }] });
    expect(marks(v)).toEqual(['ferry']);
    v.dispatch({ changes: { from: 0, insert: 'Oh. ' } });
    expect(marks(v)).toEqual(['ferry']);
    setSearchMarks({ ranges: [{ from: 22, to: 27 }] });
    expect(marks(v)).toEqual(['Ferry']);
    setSearchMarks(null);
    expect(marks(v)).toEqual([]);
  });

  it('the selected match is the current one (underlined)', () => {
    const v = open('a boat, a boat');
    setSearchMarks(q('boat'));
    v.dispatch({ selection: { anchor: 10, head: 14 } });
    const cur = [...v.contentDOM.querySelectorAll('.cm-search-current')].map((e) => e.textContent);
    expect(cur).toEqual(['boat']);
    expect(v.contentDOM.querySelectorAll('.cm-search-current')[0].previousSibling?.textContent).toBe(', a ');
  });
});
