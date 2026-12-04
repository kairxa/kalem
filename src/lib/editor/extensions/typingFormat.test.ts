import { afterEach, describe, expect, it } from 'vitest';
import { undo } from '@codemirror/commands';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { forceParsing } from '@codemirror/language';
import { EditorSelection, EditorState } from '@codemirror/state';
import { EditorView, runScopeHandlers } from '@codemirror/view';
import { makeView, setComposing } from '../../test/dom';
import { activeFormats, toggleItalic } from '../format';
import { pendingField } from '../pendingFormats';
import { editorExtensions, lineSeparatorFor } from '../setup';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

function open(text: string): EditorView {
  const body = text.replace(/‸/g, '');
  const carets: number[] = [];
  for (let i = 0, n = 0; i < text.length; i++) {
    if (text[i] === '‸') carets.push(i - n++);
  }
  const pos = (p: number) => body.slice(0, p).replace(/\r\n/g, '\n').length;
  const state = EditorState.create({ doc: body, extensions: [editorExtensions(), lineSeparatorFor(body), EditorState.allowMultipleSelections.of(true)] });
  view = makeView(state);
  view.dispatch({ selection: EditorSelection.create(carets.map((c) => EditorSelection.cursor(pos(c)))) });
  forceParsing(view, view.state.doc.length, 5000);
  return view;
}

const KEYS = {
  b: { key: 'b', code: 'KeyB', ctrlKey: true, keyCode: 66 },
  i: { key: 'i', code: 'KeyI', ctrlKey: true, keyCode: 73 },
  x: { key: 'X', code: 'KeyX', ctrlKey: true, shiftKey: true, keyCode: 88 },
  enter: { key: 'Enter', code: 'Enter', keyCode: 13 },
};

function press(v: EditorView, name: keyof typeof KEYS): boolean {
  const init = KEYS[name];
  const event = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init });
  Object.defineProperty(event, 'keyCode', { value: init.keyCode });
  return runScopeHandlers(v, event, 'editor');
}

function type(v: EditorView, chars: string): void {
  for (const ch of chars) {
    const { from, to } = v.state.selection.main;
    const insert = () => v.state.update({ changes: { from, to, insert: ch }, selection: { anchor: from + ch.length }, userEvent: 'input.type' });
    if (!v.state.facet(EditorView.inputHandler).some((h) => h(v, from, to, ch, insert))) v.dispatch(insert());
    forceParsing(v, v.state.doc.length, 5000);
  }
}

function text(v: EditorView): string {
  let out = v.state.sliceDoc();
  const heads = v.state.selection.ranges.map((r) => v.state.sliceDoc(0, r.head).length).sort((a, b) => b - a);
  for (const h of heads) out = out.slice(0, h) + '‸' + out.slice(h);
  return out;
}

function spans(doc: string): string[] {
  const out: string[] = [];
  markdownLanguage.parser.parse(doc).iterate({
    enter(ref) {
      if (/^(Emphasis|StrongEmphasis|Strikethrough)$/.test(ref.name)) out.push(`${ref.name}:${doc.slice(ref.node.firstChild!.to, ref.node.lastChild!.from)}`);
      if (ref.name === 'HorizontalRule' || ref.name === 'FencedCode') out.push(ref.name);
    },
  });
  return out;
}

const typing = (v: EditorView) => v.dom.getAttribute('data-typing');

describe('a bare caret arms a format for the next letter', () => {
  it.each([
    ['b', '**Bold‸**', 'StrongEmphasis:Bold'],
    ['i', '*Bold‸*', 'Emphasis:Bold'],
    ['x', '~~Bold‸~~', 'Strikethrough:Bold'],
  ] as const)('an empty paragraph + Ctrl+%s writes nothing; typing "Bold" gives %j', (key, after, node) => {
    const v = open('One\n\n‸');
    expect(press(v, key)).toBe(true);
    expect(text(v)).toBe('One\n\n‸');
    type(v, 'Bold');
    expect(text(v)).toBe('One\n\n' + after);
    expect(spans(v.state.sliceDoc())).toEqual([node]);
  });

  it('after a space', () => {
    const v = open('She said ‸');
    press(v, 'i');
    type(v, 'soft');
    expect(text(v)).toBe('She said *soft‸*');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:soft']);
  });

  it('alpha.2 U11 (review fix): a quote typed at an armed caret curls too', () => {
    const v = open('She said ‸');
    press(v, 'i');
    type(v, '"soft"');
    expect(text(v)).toBe('She said *“soft”‸*');
  });

  it('at the end of a word: the word stays as it is', () => {
    const v = open('She‸');
    press(v, 'i');
    expect(text(v)).toBe('She‸');
    type(v, 's');
    expect(text(v)).toBe('She*s‸*');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:s']);
  });

  it('at the start of a word', () => {
    const v = open('‸She');
    press(v, 'b');
    type(v, 'x');
    expect(text(v)).toBe('**x‸**She');
    expect(spans(v.state.sliceDoc())).toEqual(['StrongEmphasis:x']);
  });

  it('strictly inside a word the key still formats the word', () => {
    const v = open('so‸ft');
    press(v, 'i');
    expect(text(v)).toBe('*so‸ft*');
  });

  it('Ctrl+B then Ctrl+I: ***x***', () => {
    const v = open('‸');
    press(v, 'b');
    press(v, 'i');
    expect(typing(v)).toBe('bold italic');
    type(v, 'x');
    expect(text(v)).toBe('***x‸***');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:**x**', 'StrongEmphasis:x']);
  });

  it('all three nest strike › bold › italic', () => {
    const v = open('‸');
    press(v, 'i');
    press(v, 'x');
    press(v, 'b');
    type(v, 'x');
    expect(text(v)).toBe('~~***x‸***~~');
  });

  it('pressed twice: disarmed, nothing written', () => {
    const v = open('a ‸');
    press(v, 'i');
    expect(typing(v)).toBe('italic');
    press(v, 'i');
    expect(typing(v)).toBeNull();
    type(v, 'b');
    expect(text(v)).toBe('a b‸');
  });

  it('spaces typed first go in and the format waits for the letter', () => {
    const v = open('a‸');
    press(v, 'i');
    type(v, '  x');
    expect(text(v)).toBe('a  *x‸*');
  });

  it('moving the caret disarms', () => {
    const v = open('a b ‸');
    press(v, 'i');
    v.dispatch({ selection: { anchor: 1 } });
    v.dispatch({ selection: { anchor: 4 } });
    type(v, 'c');
    expect(text(v)).toBe('a b c‸');
  });

  it('paste never uses the armed format', () => {
    const v = open('a ‸');
    press(v, 'i');
    v.dispatch({ changes: { from: 2, insert: 'pasted' }, selection: { anchor: 8 }, userEvent: 'input.paste' });
    expect(v.state.field(pendingField)).toBeNull();
    type(v, 'x');
    expect(text(v)).toBe('a pastedx‸');
  });

  it('one undo takes the typed word and its marks back: the exact bytes', () => {
    const v = open('One ‸two');
    press(v, 'b');
    type(v, 'hi');
    expect(text(v)).toBe('One **hi‸**two');
    undo(v);
    expect(v.state.sliceDoc()).toBe('One two');
  });

  it('a CRLF doc stays CRLF', () => {
    const v = open('One\r\n\r\n‸');
    press(v, 'b');
    type(v, 'x');
    expect(v.state.sliceDoc()).toBe('One\r\n\r\n**x**');
  });

  it('nothing while an IME composes: the text goes in as typed and the format drops', () => {
    const v = open('a ‸');
    press(v, 'i');
    setComposing(v, true);
    type(v, 'x');
    setComposing(v, false);
    expect(text(v)).toBe('a x‸');
    expect(v.state.field(pendingField)).toBeNull();
  });

  it('several carets: nothing is armed and nothing written', () => {
    const v = open('a ‸ b ‸');
    expect(toggleItalic(v)).toBe(true);
    expect(v.state.field(pendingField)).toBeNull();
    expect(text(v)).toBe('a ‸ b ‸');
  });

  it('read-only: the key does nothing', () => {
    const ro = makeView(EditorState.create({ doc: 'a ', selection: { anchor: 2 }, extensions: [editorExtensions(), EditorState.readOnly.of(true)] }));
    try {
      expect(toggleItalic(ro)).toBe(false);
      expect(ro.state.field(pendingField)).toBeNull();
    } finally {
      ro.destroy();
    }
  });

  it('the armed format shows in activeFormats (the menus) and on the caret', () => {
    const v = open('a ‸');
    expect(activeFormats(v.state).italic).toBe(false);
    press(v, 'i');
    expect(activeFormats(v.state).italic).toBe(true);
    expect(typing(v)).toBe('italic');
    press(v, 'b');
    expect(typing(v)).toBe('bold italic');
  });
});

describe('leaving and continuing a span', () => {
  it('Ctrl+I at the end of italic text stops it: *She* said', () => {
    const v = open('‸');
    press(v, 'i');
    type(v, 'She');
    expect(typing(v)).toBe('italic');
    press(v, 'i');
    expect(text(v)).toBe('*She*‸');
    expect(typing(v)).toBeNull();
    type(v, ' said');
    expect(text(v)).toBe('*She* said‸');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:She']);
  });

  it('a space at the end of a span goes after its marks; the next letter brings them past it', () => {
    const v = open('‸');
    press(v, 'i');
    type(v, 'She ');
    expect(text(v)).toBe('*She* ‸');
    expect(typing(v)).toBe('italic');
    type(v, 'sang');
    expect(text(v)).toBe('*She sang‸*');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:She sang']);
  });

  it('a space, then Ctrl+I: the span stays closed before the space', () => {
    const v = open('‸');
    press(v, 'i');
    type(v, 'She ');
    press(v, 'i');
    type(v, 'said');
    expect(text(v)).toBe('*She* said‸');
  });

  it('two spaces at the end, then a letter: both go inside', () => {
    const v = open('*She‸*');
    type(v, '  x');
    expect(text(v)).toBe('*She  x‸*');
  });

  it('Ctrl+I just after a span continues it', () => {
    const v = open('*x*‸ end');
    press(v, 'i');
    expect(text(v)).toBe('*x*‸ end');
    type(v, 'y');
    expect(text(v)).toBe('*xy‸* end');
  });

  it('Ctrl+I just before a span continues it from the front', () => {
    const v = open('start ‸*x*');
    press(v, 'i');
    type(v, 'y');
    expect(text(v)).toBe('start *y‸x*');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:yx']);
  });

  it('Ctrl+I at the start of italic text: the caret goes before the mark', () => {
    const v = open('a *‸x*');
    press(v, 'i');
    expect(text(v)).toBe('a ‸*x*');
    type(v, 'b');
    expect(text(v)).toBe('a b‸*x*');
  });

  it('bold-italic, Ctrl+B at the end: bold stops, italic goes on', () => {
    const v = open('***x‸***');
    press(v, 'b');
    expect(text(v)).toBe('***x**‸*');
    type(v, 'y');
    expect(text(v)).toBe('***x**y‸*');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:**x**y', 'StrongEmphasis:x']);
  });

  it('bold-italic, Ctrl+I at the end: italic stops, bold goes on', () => {
    const v = open('***x‸***');
    press(v, 'i');
    expect(text(v)).toBe('***x***‸');
    expect(typing(v)).toBe('bold');
    type(v, 'y');
    expect(text(v)).toBe('***x*****y‸**');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:**x**', 'StrongEmphasis:x', 'StrongEmphasis:y']);
  });

  it('bold armed inside italic text nests: *x**y***', () => {
    const v = open('*x‸*');
    press(v, 'b');
    expect(text(v)).toBe('*x‸*');
    type(v, 'y');
    expect(text(v)).toBe('*x**y‸***');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:x**y**', 'StrongEmphasis:y']);
  });

  it('strictly inside a span the key still removes it', () => {
    const v = open('*so‸ft*');
    press(v, 'i');
    expect(text(v)).toBe('so‸ft');
  });

  it('Enter at the end of a span leaves it first: the break never splits the marks', () => {
    const v = open('*She‸*');
    expect(press(v, 'enter')).toBe(true);
    expect(v.state.sliceDoc()).toBe('*She*\n\n');
    expect(spans(v.state.sliceDoc())).toEqual(['Emphasis:She']);
  });

  it('Enter at the start of a span leaves it first', () => {
    const v = open('a\n\n**‸x**');
    press(v, 'enter');
    expect(v.state.sliceDoc()).toBe('a\n\n\n\n**x**');
  });
});
