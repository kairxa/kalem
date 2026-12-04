import { afterEach, describe, expect, it } from 'vitest';
import { redo, undo } from '@codemirror/commands';
import { forceParsing } from '@codemirror/language';
import { EditorSelection, EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { makeView, setComposing } from '../../test/dom';
import { editorExtensions, lineSeparatorFor } from '../setup';
import { smartDashes } from './dashes';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
  smartDashes.on = true;
});

function open(text: string): EditorView {
  const sel = text.indexOf('⟦');
  let body = text.replace(/[‸⟦⟧]/g, '');
  const at = sel >= 0 ? sel : text.indexOf('‸');
  const end = sel >= 0 ? text.indexOf('⟧') - 1 : at;
  const state = EditorState.create({ doc: body, extensions: [editorExtensions(), lineSeparatorFor(body)] });
  view = makeView(state);
  view.dispatch({ selection: EditorSelection.range(Math.max(0, at), Math.max(0, end)) });
  forceParsing(view, view.state.doc.length, 5000);
  body = '';
  return view;
}

function type(v: EditorView, chars: string): void {
  for (const ch of chars) {
    const { from, to } = v.state.selection.main;
    const insert = () => v.state.update({ changes: { from, to, insert: ch }, selection: { anchor: from + ch.length }, userEvent: 'input.type' });
    if (!v.state.facet(EditorView.inputHandler).some((h) => h(v, from, to, ch, insert))) v.dispatch(insert());
  }
}

const text = (v: EditorView) => {
  const head = v.state.selection.main.head;
  return v.state.sliceDoc(0, head) + '‸' + v.state.sliceDoc(head);
};

describe('smart dashes', () => {
  it.each([
    ['She paused‸', '--', 'She paused—‸'],
    ['She paused ‸', '-- then', 'She paused — then‸'],
    ['a‸', '---', 'a—-‸'],
    ['two‸', '----', 'two——‸'],
    ['x a-⟦bc⟧', '-', 'x a—‸'],
    ['Kata‸', '--kata', 'Kata—kata‸'],
  ])('%j + %j → %j', (before, typed, after) => {
    const v = open(before);
    type(v, typed);
    expect(text(v)).toBe(after);
  });

  it.each([
    ['‸', '---', '---‸'],
    ['Title\n‸', '--', 'Title\n--‸'],
    ['> ‸', '---', '> ---‸'],
    ['| a | b |\n|‸', '---|:--', '| a | b |\n|---|:--‸'],
    ['  ‸', '--', '  --‸'],
    ['Run `ls -‸`', '-', 'Run `ls --‸`'],
    ['```\nls -‸\n```', '-', '```\nls --‸\n```'],
    ['    ls -‸', '-', '    ls --‸'],
    ['See [it](https://a.b/x-‸)', '-', 'See [it](https://a.b/x--‸)'],
    ['See <https://a.b/x-‸>', '-', 'See <https://a.b/x--‸>'],
    ['Note <!‸', '--', 'Note <!--‸'],
    ['Note <!-- aside -‸', '->', 'Note <!-- aside -->‸'],
    ['Cut {‸', '--', 'Cut {--‸'],
    ['Cut {--this -‸', '-}', 'Cut {--this --}‸'],
  ])('Markdown keeps its dashes: %j + %j → %j', (before, typed, after) => {
    const v = open(before);
    type(v, typed);
    expect(text(v)).toBe(after);
  });

  it('one undo gives "--" back, the next takes the typing; redo brings the em dash back', () => {
    const v = open('Wait‸');
    type(v, '--');
    expect(text(v)).toBe('Wait—‸');
    undo(v);
    expect(text(v)).toBe('Wait--‸');
    redo(v);
    expect(text(v)).toBe('Wait—‸');
    undo(v);
    undo(v);
    expect(v.state.sliceDoc()).toBe('Wait');
  });

  it('text typed after the em dash is its own undo step', () => {
    const v = open('Wait‸');
    type(v, '-- no');
    undo(v);
    expect(text(v)).toBe('Wait—‸');
    undo(v);
    expect(text(v)).toBe('Wait--‸');
  });

  it('off in Settings: "--" stays', () => {
    smartDashes.on = false;
    const v = open('Wait‸');
    type(v, '--');
    expect(text(v)).toBe('Wait--‸');
  });

  it('nothing while composing', () => {
    const v = open('Wait-‸');
    setComposing(v, true);
    type(v, '-');
    setComposing(v, false);
    expect(text(v)).toBe('Wait--‸');
  });

  it('a CRLF doc keeps its line breaks', () => {
    const v = open('One\r\nTwo');
    v.dispatch({ selection: { anchor: v.state.doc.length } });
    type(v, '--');
    expect(v.state.sliceDoc()).toBe('One\r\nTwo—');
  });
});
