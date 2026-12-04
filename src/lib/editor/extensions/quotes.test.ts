import { afterEach, describe, expect, it } from 'vitest';
import { redo, undo } from '@codemirror/commands';
import { forceParsing } from '@codemirror/language';
import { EditorSelection, EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { makeView, setComposing } from '../../test/dom';
import { editorExtensions, lineSeparatorFor } from '../setup';
import { smartDashes } from './dashes';
import { smartQuotes } from './quotes';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
  smartQuotes.on = true;
  smartDashes.on = true;
});

function open(text: string): EditorView {
  const sel = text.indexOf('⟦');
  const body = text.replace(/[‸⟦⟧]/g, '');
  const at = sel >= 0 ? sel : text.indexOf('‸');
  const end = sel >= 0 ? text.indexOf('⟧') - 1 : at;
  const state = EditorState.create({ doc: body, extensions: [editorExtensions(), lineSeparatorFor(body)] });
  view = makeView(state);
  view.dispatch({ selection: EditorSelection.range(Math.max(0, at), Math.max(0, end)) });
  forceParsing(view, view.state.doc.length, 5000);
  return view;
}

function type(v: EditorView, chars: string): void {
  for (const ch of chars) {
    const { from, to } = v.state.selection.main;
    const insert = () => v.state.update({ changes: { from, to, insert: ch }, selection: { anchor: from + ch.length }, userEvent: 'input.type' });
    if (!v.state.facet(EditorView.inputHandler).some((h) => h(v, from, to, ch, insert))) v.dispatch(insert());
    forceParsing(v, v.state.doc.length, 5000);
  }
}

const text = (v: EditorView) => {
  const head = v.state.selection.main.head;
  return v.state.sliceDoc(0, head) + '‸' + v.state.sliceDoc(head);
};

describe('curly quotes', () => {
  it.each([
    ['‸', '"Hello," she said.', '“Hello,” she said.‸'],
    ['He said ‸', '"go."', 'He said “go.”‸'],
    ['‸', "don't", 'don’t‸'],
    ['‸', "'Tis", '‘Tis‸'],
    ['‸', `"She said 'no.'"`, '“She said ‘no.’”‸'],
    ['(‸', '"aside")', '(“aside”)‸'],
    ['‸', '*"Hi"*', '*“Hi”*‸'],
    ['‸', '"I was going to--"', '“I was going to—”‸'],
    ['He stopped—‸', '"Go!"', 'He stopped—“Go!”‸'],
    ['x ⟦word⟧', '"', 'x “‸'],
    ['Kai‸', "'s", 'Kai’s‸'],
    ['> ‸', '"Quoted"', '> “Quoted”‸'],
    ['‸', "'Don't go--'", '‘Don’t go—’‸'],
    ['a {==‸', '"b"', 'a {==“b”‸'],
    ['a {>>‸', '"Why?"', 'a {>>“Why?”‸'],
    ['a {~~b~>‸', '"c"', 'a {~~b~>“c”‸'],
  ])('%j + %j → %j', (before, typed, after) => {
    const v = open(before);
    type(v, typed);
    expect(text(v)).toBe(after);
  });

  it.each([
    ['Run `echo ‸`', '"a"', 'Run `echo "a"‸`'],
    ['Run ‸', '`echo "a"', 'Run `echo "a"‸'],
    ['```\necho ‸\n```', "'a'", "```\necho 'a'‸\n```"],
    ['    print(‸)', '"a"', '    print("a"‸)'],
    ['See [it](https://a.b/?q=‸)', '"', 'See [it](https://a.b/?q="‸)'],
    ['See [it](https://a.b ‸', '"Title"', 'See [it](https://a.b "Title"‸'],
    ['See [it](https://a.b ‸', `"Kai's place"`, `See [it](https://a.b "Kai's place"‸`],
    ['A <span title=‸>', '"x"', 'A <span title="x"‸>'],
    ['An escaped \\‸', '"', 'An escaped \\"‸'],
  ])('Markdown keeps its quotes: %j + %j → %j', (before, typed, after) => {
    const v = open(before);
    type(v, typed);
    expect(text(v)).toBe(after);
  });

  it('one undo gives the straight quote back, the next takes the typing; redo curls it again', () => {
    const v = open('Say ‸');
    type(v, '"');
    expect(text(v)).toBe('Say “‸');
    undo(v);
    expect(text(v)).toBe('Say "‸');
    redo(v);
    expect(text(v)).toBe('Say “‸');
    undo(v);
    undo(v);
    expect(v.state.sliceDoc()).toBe('Say ');
  });

  it('off in Settings: quotes stay straight', () => {
    smartQuotes.on = false;
    const v = open('‸');
    type(v, `"don't"`);
    expect(text(v)).toBe(`"don't"‸`);
  });

  it('nothing while composing', () => {
    const v = open('Wait ‸');
    setComposing(v, true);
    type(v, '"');
    setComposing(v, false);
    expect(text(v)).toBe('Wait "‸');
  });

  it('works beside smart dashes in one line', () => {
    const v = open('‸');
    type(v, `"Wait--it's you."`);
    expect(text(v)).toBe('“Wait—it’s you.”‸');
  });
});
