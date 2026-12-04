import { afterEach, describe, expect, it } from 'vitest';
import { EditorSelection, EditorState, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { makeView } from '../../test/dom';
import { compartments, proseDialect } from '../setup';
import { NO_REVISION, revisionDecorations, revisionLayer, revisionRanges, setRevisionMarks, slotOf, type RevisionMarkRange } from './revision';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

function open(doc: string, layer: Extension, extra: Extension[] = []): EditorView {
  view = makeView(EditorState.create({ doc, extensions: [proseDialect(), compartments.revision.of(layer), ...extra] }));
  return view;
}

function marks(v: EditorView): [string, number][] {
  return revisionRanges(v.state).map((m) => [v.state.sliceDoc(m.from, m.to), m.round]);
}

function answer(v: EditorView, list: RevisionMarkRange[], current: number | null = 2, text = v.state.sliceDoc()) {
  v.dispatch({ effects: setRevisionMarks.of({ text, marks: list, current }) });
}

const at = (v: EditorView, s: string, from = 0) => v.state.sliceDoc().indexOf(s, from);
const type = (v: EditorView, pos: number, insert: string) => v.dispatch({ changes: { from: pos, insert }, userEvent: 'input.type' });

const DOC = 'He chewed it like it owed him money.\n\nThe tide was out.';
function revised(): EditorView {
  const v = open(DOC, revisionLayer(2));
  answer(v, [
    { from: 3, to: 9, round: 1 },
    { from: 13, to: 35, round: 2 },
  ]);
  return v;
}

describe('revision marks (DoD M6b #4)', () => {
  it('an answer sets one mark per range: cm-rev, cm-rev-<slot>, data-round and the title', () => {
    const v = revised();
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it owed him money', 2],
    ]);
    const spans = [...v.contentDOM.querySelectorAll<HTMLElement>('.cm-rev')];
    expect(spans.map((s) => [s.textContent, s.dataset.round, s.className, s.title])).toEqual([
      ['chewed', '1', 'cm-rev cm-rev-1', 'Added in revision 1'],
      ['like it owed him money', '2', 'cm-rev cm-rev-2', 'Added in revision 2'],
    ]);
    expect(v.state.sliceDoc()).toBe(DOC);
  });

  it('slots repeat every four rounds', () => {
    expect([1, 2, 3, 4, 5, 6, 8, 9].map(slotOf)).toEqual([1, 2, 3, 4, 1, 2, 4, 1]);
  });

  it('drops an answer whose text is not the editor’s (a newer call follows)', () => {
    const v = revised();
    const before = revisionDecorations(v.state);
    answer(v, [{ from: 0, to: 2, round: 2 }], 2, DOC + 'x');
    expect(revisionDecorations(v.state)).toBe(before);
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it owed him money', 2],
    ]);
  });

  it('typing mid-mark of the current round keeps one run', () => {
    const v = revised();
    type(v, at(v, 'owed'), 'really ');
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it really owed him money', 2],
    ]);
  });

  it('typing mid-mark of an older round splits it around the new text', () => {
    const v = revised();
    type(v, at(v, 'wed'), 'XY');
    expect(marks(v)).toEqual([
      ['che', 1],
      ['XY', 2],
      ['wed', 1],
      ['like it owed him money', 2],
    ]);
    expect(v.state.sliceDoc().slice(3, 11)).toBe('cheXYwed');
  });

  it('typing at a mark’s edges: the old range stays where it was', () => {
    const v = revised();
    type(v, at(v, 'chewed'), 'had ');
    type(v, at(v, 'chewed') + 'chewed'.length, ' on');
    expect(marks(v)).toEqual([
      ['had ', 2],
      ['chewed', 1],
      [' on', 2],
      ['like it owed him money', 2],
    ]);
  });

  it('typing right after a current-round mark joins its run', () => {
    const v = revised();
    type(v, at(v, 'money') + 5, ', slowly');
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it owed him money, slowly', 2],
    ]);
  });

  it('typing in plain text colours exactly the typed text', () => {
    const v = revised();
    const end = v.state.doc.length;
    type(v, end, ' Slowly.');
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it owed him money', 2],
      [' Slowly.', 2],
    ]);
  });

  it('a paste of two paragraphs colours their text, never the blank line between them', () => {
    const v = revised();
    v.dispatch({ changes: { from: v.state.doc.length, insert: '\n\nOne line.\n\nTwo lines\nhere.' }, userEvent: 'input.paste' });
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it owed him money', 2],
      ['One line.', 2],
      ['Two lines\nhere.', 2],
    ]);
  });

  it('Enter inside a mark splits it at the new separator, which stays plain', () => {
    const v = revised();
    v.dispatch({ changes: { from: at(v, 'owed'), insert: '\n\n' }, userEvent: 'input' });
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it ', 2],
      ['owed him money', 2],
    ]);
  });

  it('Backspace across a mark’s end only maps', () => {
    const v = revised();
    const end = at(v, 'money') + 5;
    v.dispatch({ changes: { from: end - 2, to: end + 1 }, userEvent: 'delete.backward' });
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it owed him mon', 2],
    ]);
  });

  it('an undo of new text takes its mark with it', () => {
    const v = revised();
    const end = v.state.doc.length;
    type(v, end, ' Slowly.');
    v.dispatch({ changes: { from: end, to: end + 8 }, userEvent: 'undo' });
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it owed him money', 2],
    ]);
  });

  it('review fix: undo, redo and a drag-move only map (old text brought back is not coloured until the answer)', () => {
    const v = revised();
    const tide = at(v, 'The tide');
    v.dispatch({ changes: { from: tide, to: tide + 17 }, userEvent: 'delete.selection' });
    v.dispatch({ changes: { from: tide, insert: 'The tide was out.' }, userEvent: 'undo' });
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it owed him money', 2],
    ]);
    v.dispatch({ changes: { from: tide, to: tide + 17 }, userEvent: 'undo' });
    v.dispatch({ changes: { from: tide, insert: 'The tide was out.' }, userEvent: 'redo' });
    expect(marks(v)).toHaveLength(2);
    v.dispatch({ changes: [{ from: 0, insert: 'The tide was out. ' }, { from: tide, to: tide + 17 }], userEvent: 'move.drop' });
    expect(marks(v).map(([, r]) => r)).toEqual([1, 2]);
    type(v, v.state.doc.length, ' Slowly.');
    expect(marks(v).at(-1)).toEqual([' Slowly.', 2]);
  });

  it('text typed inside a comment is never coloured', () => {
    const v = open('Mara waited.{>>why?<<}', revisionLayer(1));
    type(v, at(v, '?'), ' not');
    expect(marks(v)).toEqual([]);
  });

  it('a comment added to old text colours nothing: its highlight marks are cut out like Rust (step 3)', () => {
    const v = open('The lamp burned.', revisionLayer(1));
    v.dispatch({
      changes: [
        { from: 4, insert: '{==' },
        { from: 8, insert: '==}{>>check<<}' },
      ],
      userEvent: 'input',
    });
    expect(v.state.sliceDoc()).toBe('The {==lamp==}{>>check<<} burned.');
    expect(marks(v)).toEqual([]);
    v.dispatch({ changes: { from: v.state.doc.length, insert: ' New {==word==}{>>c<<} here' }, userEvent: 'input.paste' });
    expect(marks(v)).toEqual([
      [' New ', 1],
      ['word', 1],
      [' here', 1],
    ]);
  });

  it('a caret move keeps the same DecorationSet (never rebuilt)', () => {
    const v = revised();
    const before = revisionDecorations(v.state);
    v.dispatch({ selection: EditorSelection.cursor(20) });
    v.dispatch({ selection: EditorSelection.range(2, 30) });
    expect(revisionDecorations(v.state)).toBe(before);
  });

  it('is empty with the colours off or no round, and the answer then changes nothing', () => {
    const v = open(DOC, NO_REVISION);
    answer(v, [{ from: 0, to: 2, round: 2 }]);
    type(v, 0, 'x');
    expect(revisionRanges(v.state)).toEqual([]);
    expect(v.contentDOM.querySelector('.cm-rev')).toBeNull();
    v.dispatch({ effects: compartments.revision.reconfigure(revisionLayer(3)) });
    expect(marks(v)).toEqual([]);
    type(v, 1, 'y');
    expect(marks(v)).toEqual([['y', 3]]);
    v.dispatch({ effects: compartments.revision.reconfigure(NO_REVISION) });
    expect(v.contentDOM.querySelector('.cm-rev')).toBeNull();
  });

  it('an answer with no current round colours nothing new', () => {
    const v = open(DOC, revisionLayer(2));
    answer(v, [{ from: 3, to: 9, round: 1 }], null);
    type(v, 0, 'x');
    expect(marks(v)).toEqual([['chewed', 1]]);
  });

  it('a new round from the compartment takes over for new text, the marks stay', () => {
    const v = revised();
    v.dispatch({ effects: compartments.revision.reconfigure(revisionLayer(3)) });
    expect(marks(v)).toEqual([
      ['chewed', 1],
      ['like it owed him money', 2],
    ]);
    type(v, 0, 'So ');
    expect(marks(v)[0]).toEqual(['So ', 3]);
  });

  it('CRLF bodies: offsets count \\r\\n as two units', () => {
    const body = 'One.\r\n\r\nTwo new.\r\n\r\nThree new.';
    const v = open(body, revisionLayer(1), [EditorState.lineSeparator.of('\r\n')]);
    expect(v.state.sliceDoc()).toBe(body);
    answer(v, [
      { from: body.indexOf('new'), to: body.indexOf('new') + 3, round: 1 },
      { from: body.lastIndexOf('new'), to: body.lastIndexOf('new') + 3, round: 1 },
    ], 1);
    expect(marks(v)).toEqual([
      ['new', 1],
      ['new', 1],
    ]);
  });

  it('UTF-16 offsets after an emoji', () => {
    const doc = 'A 🏮 lantern, lit.';
    const v = open(doc, revisionLayer(1));
    answer(v, [{ from: doc.indexOf('lit'), to: doc.indexOf('lit') + 3, round: 1 }], 1);
    expect(marks(v)).toEqual([['lit', 1]]);
  });
});
