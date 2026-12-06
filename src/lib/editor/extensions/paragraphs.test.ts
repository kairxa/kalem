import { afterEach, describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { forceParsing } from '@codemirror/language';
import {
  cursorCharLeft,
  cursorCharRight,
  cursorLineDown,
  cursorLineUp,
  deleteCharBackward,
  deleteCharForward,
  selectCharLeft,
  selectCharRight,
  undo,
} from '@codemirror/commands';
import { makeView } from '../../test/dom';
import { applyEditorMode, editorExtensions, editorMode, lineSeparatorFor } from '../setup';
import { gapClick, heldLines, paragraphDecorations, separatorRanges } from './paragraphs';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
  editorMode.paragraphs = 'book';
  editorMode.marks = 'never';
});

function open(text: string, crlf = false): EditorView {
  const at = text.indexOf('|');
  let body = at < 0 ? text : text.slice(0, at) + text.slice(at + 1);
  if (crlf) body = body.replace(/\n/g, '\r\n');
  const state = EditorState.create({ doc: body, extensions: [editorExtensions(), lineSeparatorFor(body)] });
  view = makeView(state);
  view.dispatch({ selection: { anchor: Math.max(0, at) } });
  forceParsing(view, view.state.doc.length, 5000);
  return view;
}

function text(v: EditorView): string {
  const head = v.state.selection.main.head;
  return v.state.sliceDoc(0, head) + '|' + v.state.sliceDoc(head);
}

function press(v: EditorView, key: string, init: KeyboardEventInit = {}): boolean {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init });
  v.contentDOM.dispatchEvent(event);
  return event.defaultPrevented;
}

const linesWith = (v: EditorView, cls: string) => {
  const out: number[] = [];
  v.plugin(paragraphDecorations)!.decorations.between(0, v.state.doc.length, (from, _to, deco) => {
    if (deco.spec.class === cls) out.push(v.state.doc.lineAt(from).number);
  });
  return out;
};

describe('Enter and Shift+Enter (DoD #1)', () => {
  it.each([
    ['A|', 'A\n\n|'],
    ['On|e', 'On\n\n|e'],
    ['First.\n\nSecond|', 'First.\n\nSecond\n\n|'],
    ['# T|', '# T\n\n|'],
    ['Title\n===|', 'Title\n===\n\n|'],
    ['A\n\n|', 'A\n\n\n|'],
  ])('Enter: %j → %j', (before, after) => {
    const v = open(before);
    expect(press(v, 'Enter')).toBe(true);
    expect(text(v)).toBe(after);
  });

  it('writes \\r\\n\\r\\n in a CRLF doc', () => {
    const v = open('One|\nTwo', true);
    press(v, 'Enter');
    expect(v.state.sliceDoc()).toBe('One\r\n\r\n\r\nTwo');
    expect(v.state.lineBreak).toBe('\r\n');
    press(v, 'Enter', { shiftKey: true });
    expect(v.state.sliceDoc()).toBe('One\r\n\r\n\\\r\n\r\nTwo');
  });

  it('Shift+Enter writes a hard break: a backslash before the line break', () => {
    const v = open('one|');
    press(v, 'Enter', { shiftKey: true });
    expect(text(v)).toBe('one\\\n|');
    for (const ch of 'two') v.dispatch(v.state.replaceSelection(ch));
    expect(v.state.sliceDoc()).toBe('one\\\ntwo');
  });

  it('replaces a selection', () => {
    const v = open('Hello world');
    v.dispatch({ selection: { anchor: 5, head: 6 } });
    press(v, 'Enter');
    expect(text(v)).toBe('Hello\n\n|world');
  });

  it.each([
    ['- a|', '- a\n- |'],
    ['1. a|', '1. a\n2. |'],
    ['- a\n- |', '- a\n|'],
    ['> q|', '> q\n> |'],
    ['```\n  code|\n```', '```\n  code\n  |\n```'],
  ])('Markdown keeps its own Enter: %j → %j', (before, after) => {
    const v = open(before);
    press(v, 'Enter');
    expect(text(v)).toBe(after);
  });

  it('each one is one undo step that gives back the exact bytes', () => {
    for (const [before, shift] of [
      ['A|', false],
      ['On|e', false],
      ['one|', true],
      ['- a|', false],
    ] as const) {
      const v = open(before);
      const bytes = v.state.sliceDoc();
      press(v, 'Enter', { shiftKey: shift });
      expect(v.state.sliceDoc()).not.toBe(bytes);
      expect(undo(v)).toBe(true);
      expect(v.state.sliceDoc()).toBe(bytes);
      expect(undo(v)).toBe(false);
      v.destroy();
      view = null;
    }
  });

  it('text typed right after Enter is a separate undo step', () => {
    const v = open('A|');
    v.dispatch(v.state.replaceSelection('b'), { userEvent: 'input.type' });
    press(v, 'Enter');
    v.dispatch(v.state.replaceSelection('C'), { userEvent: 'input.type' });
    undo(v);
    expect(v.state.sliceDoc()).toBe('Ab\n\n');
    undo(v);
    expect(v.state.sliceDoc()).toBe('Ab');
  });

  it('a composing IME’s Enter is never handled', () => {
    const v = open('かな|');
    expect(press(v, 'Enter', { isComposing: true })).toBe(false);
    expect(press(v, 'Enter', { keyCode: 229 })).toBe(false);
    expect(v.state.sliceDoc()).toBe('かな');
  });

  it('pasted text goes in as it is', () => {
    const v = open('x|');
    v.dispatch(v.state.replaceSelection('a\nb'), { userEvent: 'input.paste' });
    expect(v.state.sliceDoc()).toBe('xa\nb');
  });
});

describe('moving around a separator (DoD #2)', () => {
  it('ArrowRight / ArrowLeft cross it in one press', () => {
    const v = open('A|\n\nB');
    expect(cursorCharRight(v)).toBe(true);
    expect(text(v)).toBe('A\n\n|B');
    expect(cursorCharLeft(v)).toBe(true);
    expect(text(v)).toBe('A|\n\nB');
  });

  it('crosses a run of blank lines too, and CRLF', () => {
    const v = open('A|\n\n\n\nB', true);
    cursorCharRight(v);
    expect(text(v)).toBe('A\r\n\r\n\r\n\r\n|B');
    cursorCharLeft(v);
    expect(text(v)).toBe('A|\r\n\r\n\r\n\r\nB');
  });

  it('ArrowDown / ArrowUp never stop on it', () => {
    const v = open('First|\n\nSecond');
    cursorLineDown(v);
    expect(v.state.doc.lineAt(v.state.selection.main.head).number).toBe(3);
    cursorLineUp(v);
    expect(v.state.doc.lineAt(v.state.selection.main.head).number).toBe(1);
  });

  it('the ArrowDown / ArrowUp keys cross it too (the column-keeping handler), Shift extends', () => {
    const v = open('First|\n\nSecond');
    press(v, 'ArrowDown');
    expect(v.state.doc.lineAt(v.state.selection.main.head).number).toBe(3);
    press(v, 'ArrowUp');
    expect(v.state.doc.lineAt(v.state.selection.main.head).number).toBe(1);
    const before = v.state.selection.main.head;
    press(v, 'ArrowDown', { shiftKey: true });
    expect(v.state.selection.main.anchor).toBe(before);
    expect(v.state.doc.lineAt(v.state.selection.main.head).number).toBe(3);
  });

  it('Shift+arrows extend the selection across it', () => {
    const v = open('A|\n\nB');
    selectCharRight(v);
    expect(v.state.selection.main).toMatchObject({ anchor: 1, head: 3 });
    selectCharLeft(v);
    expect(v.state.selection.main).toMatchObject({ anchor: 1, head: 1 });
  });

  it('Backspace at a paragraph start and Delete at a paragraph end remove the whole separator, one undo step', () => {
    const v = open('A\n\n|B');
    expect(deleteCharBackward(v)).toBe(true);
    expect(text(v)).toBe('A|B');
    undo(v);
    expect(v.state.sliceDoc()).toBe('A\n\nB');

    v.dispatch({ selection: { anchor: 1 } });
    expect(deleteCharForward(v)).toBe(true);
    expect(text(v)).toBe('A|B');
    undo(v);
    expect(v.state.sliceDoc()).toBe('A\n\nB');
  });

  it('Enter at a paragraph start opens an empty paragraph above, caret in it; Backspace takes it back', () => {
    for (const crlf of [false, true]) {
      const v = open('A\n\n|B', crlf);
      const bytes = v.state.sliceDoc();
      press(v, 'Enter');
      expect(v.state.sliceDoc()).toBe(crlf ? 'A\r\n\r\n\r\n\r\nB' : 'A\n\n\n\nB');
      expect(v.state.doc.lineAt(v.state.selection.main.head).number).toBe(3);
      expect(heldLines(v.state)).toEqual([3]);
      expect(linesWith(v, 'cm-para-gap')).toEqual([2, 4]);
      expect(linesWith(v, 'cm-para-indent')).toEqual([3, 5]);
      press(v, 'Backspace');
      expect(v.state.sliceDoc()).toBe(bytes);
      undo(v);
      undo(v);
      expect(v.state.sliceDoc()).toBe(bytes);
      v.destroy();
      view = null;
    }
    const v = open('A\n\n|B');
    press(v, 'Enter');
    v.dispatch(v.state.replaceSelection('N'));
    expect(text(v)).toBe('A\n\nN|\n\nB');
  });

  it.each(['never', 'active-line'] as const)('Backspace / Delete next to a run of blank lines trims it to one first, then joins (%s)', (marks) => {
    editorMode.marks = marks;
    const v = open('A\n\n\n\n|B');
    expect(press(v, 'Backspace')).toBe(true);
    expect(text(v)).toBe('A\n\n|B');
    press(v, 'Backspace');
    expect(text(v)).toBe('A|B');
    const w = open('A|\n\n\nB', true);
    w.dispatch({ selection: { anchor: 1 } });
    expect(press(w, 'Delete')).toBe(true);
    expect(w.state.sliceDoc()).toBe('A\r\n\r\nB');
    expect(w.state.selection.main.head).toBe(1);
    undo(w);
    expect(w.state.sliceDoc()).toBe('A\r\n\r\n\r\nB');
  });

  it('Backspace on the empty paragraph Enter just made takes the break back', () => {
    const v = open('A|');
    press(v, 'Enter');
    expect(text(v)).toBe('A\n\n|');
    press(v, 'Backspace');
    expect(text(v)).toBe('A|');
  });

  it('a click in the gap goes to the nearer paragraph edge', () => {
    const range = { from: 1, to: 3 };
    expect(gapClick(range, 100, 100, 110)).toBe(1);
    expect(gapClick(range, 104.9, 100, 110)).toBe(1);
    expect(gapClick(range, 105, 100, 110)).toBe(3);
    expect(gapClick(range, 110, 100, 110)).toBe(3);
  });

  it('a separator holding the caret is a normal line until the caret leaves', () => {
    const v = open('A|\n\nB');
    v.dispatch({ selection: { anchor: 2 } });
    expect(heldLines(v.state)).toEqual([2]);
    expect(linesWith(v, 'cm-para-gap')).toEqual([]);
    v.dispatch({ selection: { anchor: 0 } });
    expect(linesWith(v, 'cm-para-gap')).toEqual([2]);
  });
});

describe('separators and indents (DoD #3)', () => {
  const DOC = [
    'First paragraph.',
    '',
    'Second paragraph,\\',
    'with a hard break.',
    '',
    '# Heading',
    '',
    'After the heading.',
    '',
    'An indented one.',
    '',
    '* * *',
    '',
    'After the break.',
    '',
    '- a',
    '',
    '- b',
    '',
    'After the list.',
    '',
    '```',
    'code',
    '',
    '```',
    '',
    'Three.',
    '',
    '',
    '',
    'Last.',
    '',
  ].join('\n');
  const GAPS = [2, 5, 7, 9, 11, 13, 15, 19, 21, 26, 28, 29, 30];

  it('book: gaps between blocks, indents only on a paragraph after a paragraph', () => {
    const v = open(DOC);
    expect(v.visibleRanges).toEqual([{ from: 0, to: DOC.length }]);
    v.dispatch({ selection: { anchor: v.state.doc.line(31).to } });
    expect(v.dom.getAttribute('data-paragraphs')).toBe('book');
    expect(linesWith(v, 'cm-para-gap')).toEqual(GAPS);
    expect(linesWith(v, 'cm-para-indent')).toEqual([3, 10, 31]);
    const atoms: [number, number][] = [];
    separatorRanges(v.state, v.plugin(paragraphDecorations)!.decorations).between(0, v.state.doc.length, (f, t) => {
      atoms.push([v.state.doc.lineAt(f).number, v.state.doc.lineAt(t).number]);
    });
    expect(atoms).toContainEqual([27, 31]);
    expect(atoms).toHaveLength(11);
  });

  it('book: a separator next to a heading, break, list, quote or code is marked data-gap=block', () => {
    const v = open(DOC);
    v.dispatch({ selection: { anchor: v.state.doc.line(31).to } });
    const block: number[] = [];
    v.plugin(paragraphDecorations)!.decorations.between(0, v.state.doc.length, (from, _to, deco) => {
      if (deco.spec.attributes?.['data-gap'] === 'block') block.push(v.state.doc.lineAt(from).number);
    });
    expect(block).toEqual([5, 7, 11, 13, 15, 19, 21, 26]);
    const dom = [...v.contentDOM.querySelectorAll('.cm-line[data-gap="block"]')];
    expect(dom.length).toBeGreaterThan(0);
  });

  it('book: an image on its own line is a block (M5b): block gaps around it, no indent after it', () => {
    const doc = ['Before.', '', '![A caption](../_assets/a-000000000000.png)', '', 'After the image.', '', 'Then ![inline](x.png) text.', '', 'Last.'].join('\n');
    const v = open(doc);
    v.dispatch({ selection: { anchor: v.state.doc.line(9).to } });
    const block: number[] = [];
    v.plugin(paragraphDecorations)!.decorations.between(0, v.state.doc.length, (from, _to, deco) => {
      if (deco.spec.attributes?.['data-gap'] === 'block') block.push(v.state.doc.lineAt(from).number);
    });
    expect(block).toEqual([2, 4]);
    expect(linesWith(v, 'cm-para-indent')).toEqual([7, 9]);
  });

  it('spaced: the same gaps, no indents; switching is live on the view', () => {
    const v = open(DOC);
    editorMode.paragraphs = 'spaced';
    applyEditorMode(v);
    expect(v.dom.getAttribute('data-paragraphs')).toBe('spaced');
    expect(linesWith(v, 'cm-para-gap')).toEqual(GAPS);
    expect(linesWith(v, 'cm-para-indent')).toEqual([]);
    editorMode.paragraphs = 'book';
    applyEditorMode(v);
    expect(linesWith(v, 'cm-para-indent')).toEqual([3, 10, 31]);
  });

  it('no indent after a blockquote; a blank line inside one is not a separator', () => {
    const v = open('Intro.\n\n> one\n>\n> two\n\nAfter the quote.\n\nNext.|');
    expect(linesWith(v, 'cm-para-gap')).toEqual([2, 6, 8]);
    expect(linesWith(v, 'cm-para-indent')).toEqual([9]);
  });

  it('the empty paragraph Enter made stays a line, already a paragraph: the first letter changes no decoration', () => {
    for (const [doc, gap, indent] of [
      ['A|', 2, 3],
      ['A|\n\n# H', 2, 3],
      ['A\n\nB|\n\n> q', 4, 5],
    ] as const) {
      const v = open(doc);
      press(v, 'Enter');
      const decos = () => {
        const out: string[] = [];
        v.plugin(paragraphDecorations)!.decorations.between(0, v.state.doc.length, (from, _to, d) => {
          out.push(`${v.state.doc.lineAt(from).number}:${d.spec.class}:${d.spec.attributes?.['data-gap'] ?? ''}`);
        });
        return out.join(' ');
      };
      const before = decos();
      expect(before).toContain(`${gap}:cm-para-gap: `);
      expect(before).toContain(`${indent}:cm-para-indent:`);
      v.dispatch(v.state.replaceSelection('N'));
      expect(decos()).toBe(before);
      v.destroy();
      view = null;
    }
    const v = open('# H|');
    press(v, 'Enter');
    expect(linesWith(v, 'cm-para-indent')).toEqual([]);
    v.dispatch(v.state.replaceSelection('N'));
    expect(linesWith(v, 'cm-para-indent')).toEqual([]);
  });

  it('the empty paragraph at the end keeps its gap and indent wherever the caret is', () => {
    for (const style of ['book', 'spaced'] as const) {
      editorMode.paragraphs = style;
      const v = open('One sentence|');
      applyEditorMode(v);
      press(v, 'Enter');
      expect(text(v)).toBe('One sentence\n\n|');
      const decos = () => `${linesWith(v, 'cm-para-gap')} / ${linesWith(v, 'cm-para-indent')}`;
      const held = decos();
      expect(held).toBe(style === 'book' ? '2 / 3' : '2 / ');
      v.dispatch({ selection: { anchor: 4, head: 12 } });
      expect(decos()).toBe(held);
      const atoms: [number, number][] = [];
      separatorRanges(v.state, v.plugin(paragraphDecorations)!.decorations).between(0, v.state.doc.length, (f, t) => {
        atoms.push([f, t]);
      });
      expect(atoms).toEqual([[12, 14]]);
      v.destroy();
      view = null;
    }
    editorMode.paragraphs = 'book';
    const v = open('One.\n\nTwo.\n');
    expect(linesWith(v, 'cm-para-gap')).toEqual([2]);
    expect(linesWith(v, 'cm-para-indent')).toEqual([3]);
  });

  it('the line decorations land on .cm-line elements', () => {
    const v = open('One.\n\nTwo.|');
    const lines = [...v.contentDOM.querySelectorAll('.cm-line')];
    expect(lines.map((l) => l.className.includes('cm-para-gap'))).toEqual([false, true, false]);
    expect(lines[2].classList.contains('cm-para-indent')).toBe(true);
  });
});

describe('no normalising (DoD #4)', () => {
  const FIXTURE = 'Single newline\nparagraphs here.\n\n\n\nThree blanks above.  \nTrailing-space break.\n';

  it.each([false, true])('opening, moving and closing leaves every byte (crlf: %s)', (crlf) => {
    const body = crlf ? FIXTURE.replace(/\n/g, '\r\n') : FIXTURE;
    const v = open(FIXTURE, crlf);
    for (let i = 0; i < 20; i++) cursorCharRight(v);
    for (let i = 0; i < 5; i++) cursorLineDown(v);
    for (const style of ['spaced', 'book'] as const) {
      editorMode.paragraphs = style;
      applyEditorMode(v);
    }
    expect(v.state.sliceDoc()).toBe(body);
  });

  it('typing one character changes exactly one line', () => {
    const v = open('Single newline\nparagraphs here.\n\n\n\nThree| blanks above.  \nTrailing-space break.\n');
    const before = v.state.sliceDoc().split('\n');
    v.dispatch(v.state.replaceSelection('x'));
    const after = v.state.sliceDoc().split('\n');
    expect(after).toHaveLength(before.length);
    expect(after.filter((l, i) => l !== before[i])).toEqual(['Threex blanks above.  ']);
  });
});

