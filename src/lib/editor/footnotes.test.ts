import { afterEach, describe, expect, it, vi } from 'vitest';
import { redo, undo } from '@codemirror/commands';
import { EditorState, Transaction, type Extension, type TransactionSpec } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { openSpec, showSpec } from '../test/spec';
import { setComposing } from '../test/dom';
import { dialectFull, dialectOf } from './dialect/state';
import { deleteFootnote, footnoteNumbers, insertFootnote, nextLabel, setFootnoteText } from './footnotes';
import { editorExtensions } from './setup';
import { rejectSuggestion } from './suggestions';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});
const open = (spec: string, ...extra: Extension[]) => (view = openSpec(spec, 'active-line', extra));

const INSERT: [string, string, string][] = [
  ['at the end of a scene with a final newline', 'A.|\n', 'A.[^1]|\n\n[^1]: \n'],
  ['at the end of a scene with none', 'A.|', 'A.[^1]|\n\n[^1]: '],
  ['a scene ending in a blank line', 'A.|\n\n', 'A.[^1]|\n\n[^1]: \n'],
  ['after an existing one: its definition after the last', 'A[^1] B|.\n\n[^1]: x\n', 'A[^1] B[^2]|.\n\n[^1]: x\n\n[^2]: \n'],
  ['before an existing one: label 2, shown as 1, its definition first', 'A| B[^1].\n\n[^1]: x\n', 'A[^2]| B[^1].\n\n[^2]: \n\n[^1]: x\n'],
  ['between two: its definition between theirs', 'A[^1] B| C[^2].\n\n[^1]: x\n\n[^2]: y\n', 'A[^1] B[^3]| C[^2].\n\n[^1]: x\n\n[^3]: \n\n[^2]: y\n'],
  ['a non-numeric label is never reused or changed', 'A[^ferry] B|.\n\n[^ferry]: x\n', 'A[^ferry] B[^1]|.\n\n[^ferry]: x\n\n[^1]: \n'],
  ['the next label is the highest numeric + 1', 'A[^3] B|\n\n[^3]: x', 'A[^3] B[^4]|\n\n[^3]: x\n\n[^4]: '],
  ['an orphan definition counts for the label', 'A|\n\n[^2]: orphan', 'A[^3]|\n\n[^3]: \n\n[^2]: orphan'],
  ['a selection: the reference at its end', '⟦A word⟧ b\n', 'A word[^1]| b\n\n[^1]: \n'],
  ['a backwards selection: still at its end', 'x ⟦ab⟧ y'.replace('⟦ab⟧', '⟦ab⟧'), 'x ab[^1]| y\n\n[^1]: '],
  ['a CRLF doc stays CRLF', 'A.|\r\n', 'A.[^1]|\r\n\r\n[^1]: \r\n'],
  ['a CRLF doc with a definition', 'A[^1] B|.\r\n\r\n[^1]: x\r\n', 'A[^1] B[^2]|.\r\n\r\n[^1]: x\r\n\r\n[^2]: \r\n'],
  ['inside an insertion (a reference in a suggestion)', 'x {++a|b++} y', 'x {++a[^1]|b++} y\n\n[^1]: '],
  ['after a definition continued by an indented paragraph: after the continuation', 'A[^1] B|.\n\n[^1]: x\n\n    more of x\n', 'A[^1] B[^2]|.\n\n[^1]: x\n\n    more of x\n\n[^2]: \n'],
];

describe('insertFootnote (DoD #10)', () => {
  for (const [name, before, after] of INSERT) {
    it(name, () => {
      const v = open(before);
      const doc = v.state.sliceDoc();
      const r = insertFootnote(v);
      expect(showSpec(v.state)).toBe(after);
      if (r && 'label' in r) expect(v.state.doc.sliceString(r.textPos - r.label.length - 5, r.textPos)).toBe(`[^${r.label}]: `);
      undo(v);
      expect(v.state.sliceDoc()).toBe(doc);
    });
  }

  const REFUSED: [string, string][] = [
    ['inside inline code', 'a `co|de` b'],
    ['inside fenced code', '```\nco|de\n```'],
    ["inside a comment's text", 'a {>>x|y<<} b'],
    ['inside a definition', 'a[^1]\n\n[^1]: te|xt'],
    ['on a blank line', 'a\n\n|\n\nb'],
  ];
  for (const [name, spec] of REFUSED) {
    it(`refused ${name}`, () => {
      const v = open(spec);
      expect(insertFootnote(v)).toEqual({ refused: 'here' });
      expect(showSpec(v.state)).toBe(spec);
    });
  }

  it('one transaction (input.footnote); nothing while composing or read-only', () => {
    const trs: Transaction[] = [];
    const v = open('A.|', EditorView.updateListener.of((u) => void trs.push(...u.transactions.filter((t) => t.docChanged))));
    insertFootnote(v);
    expect(trs.map((t) => t.annotation(Transaction.userEvent))).toEqual(['input.footnote']);
    setComposing(v, true);
    expect(insertFootnote(v)).toBeNull();
    setComposing(v, false);
    v.destroy();
    const ro = open('A.|', EditorState.readOnly.of(true));
    expect(insertFootnote(ro)).toBeNull();
  });

  it('returns the label, its note id and the definition text position', () => {
    const v = open('A| B[^1].\n\n[^1]: x\n');
    const r = insertFootnote(v);
    expect(r).toMatchObject({ label: '2', id: 'footnote-2' });
    expect(footnoteNumbers(v.state)).toEqual(new Map([['2', 1], ['1', 2]]));
  });
});

describe('footnoteNumbers', () => {
  it('numbers by first reference, a label used twice numbered once, undefined ones not at all', () => {
    const v = open('A[^b] B[^a] C[^b] D[^none]\n\n[^a]: x\n\n[^b]: y|');
    expect([...footnoteNumbers(v.state)]).toEqual([
      ['b', 1],
      ['a', 2],
    ]);
  });
});

describe('setFootnoteText, deleteFootnote (DoD #10)', () => {
  const SET: [string, string, string, string][] = [
    ['rewrites only the text', 'A[^1]|\n\n[^1]: old\n', 'new text', 'A[^1]\n\n[^1]: new text\n'],
    ['keeps line breaks, never a blank line', 'A[^1]|\n\n[^1]: old\n', 'one\n\ntwo\n', 'A[^1]\n\n[^1]: one\ntwo\n'],
    ['a definition with no space gets one', 'A[^1]|\n\n[^1]:old', 'y', 'A[^1]\n\n[^1]: y'],
    ['an empty definition', 'A[^1]|\n\n[^1]: ', 'Check.', 'A[^1]\n\n[^1]: Check.'],
    ['CRLF stays CRLF', 'A[^1]|\r\n\r\n[^1]: old\r\n', 'a\nb', 'A[^1]\r\n\r\n[^1]: a\r\nb\r\n'],
    ['a multi-line definition', 'A[^1]|\n\n[^1]: first\nsecond\n\nAfter.', 'only', 'A[^1]\n\n[^1]: only\n\nAfter.'],
  ];
  for (const [name, before, text, after] of SET) {
    it(`setFootnoteText: ${name}`, () => {
      const v = open(before);
      expect(setFootnoteText(v, '1', text)).toBe(true);
      expect(v.state.sliceDoc()).toBe(after);
    });
  }

  const DELETE: [string, string, string, string][] = [
    ['the reference and the definition with the blank line before it', 'A[^1].\n\n[^1]: x\n', '1', 'A.\n'],
    ['every reference, the other footnotes untouched', 'A[^1] B[^2] C[^1].\n\n[^1]: x\n\n[^2]: y\n', '1', 'A B[^2] C.\n\n[^2]: y\n'],
    ['the last definition', 'A[^1] B[^2].\n\n[^1]: x\n\n[^2]: y', '2', 'A[^1] B.\n\n[^1]: x'],
    ['CRLF', 'A[^1].\r\n\r\n[^1]: x\r\n', '1', 'A.\r\n'],
    ['a definition continued by an indented paragraph', 'A[^1].\n\n[^1]: First para.\n\n    Second para of the note.\n', '1', 'A.\n'],
    ['…by several, a tab and a lazy line, the next footnote kept', 'A[^1] B[^2].\n\n[^1]: one\n\n    more\n    still\n\n\tand more\nlazy\n\n[^2]: two\n', '1', 'A B[^2].\n\n[^2]: two\n'],
    ['the first definition continued, the second kept', 'A[^1] B[^2].\n\n[^1]: one\n\n    more of one\n\n[^2]: two', '1', 'A B[^2].\n\n[^2]: two'],
  ];
  for (const [name, before, label, after] of DELETE) {
    it(`deleteFootnote: ${name}`, () => {
      const v = open(before);
      expect(deleteFootnote(v, label)).toBe(true);
      expect(v.state.sliceDoc()).toBe(after);
      undo(v);
      expect(v.state.sliceDoc()).toBe(before);
    });
  }
});

describe('the definition goes with its last reference (DoD #10)', () => {
  const cut = (v: EditorView, from: number, to: number, event = 'delete.cut', insert = '') =>
    v.dispatch({ changes: { from, to, insert }, userEvent: event, selection: { anchor: from + insert.length } });

  it('cutting the last reference removes the definition, one undo step restores both, redo removes both', () => {
    const v = open('A[^1] b.\n\n[^1]: x\n|');
    cut(v, 1, 5);
    expect(v.state.sliceDoc()).toBe('A b.\n');
    undo(v);
    expect(v.state.sliceDoc()).toBe('A[^1] b.\n\n[^1]: x\n');
    redo(v);
    expect(v.state.sliceDoc()).toBe('A b.\n');
  });

  it('another reference left: the definition stays', () => {
    const v = open('A[^1] b[^1].\n\n[^1]: x|');
    cut(v, 1, 5);
    expect(v.state.sliceDoc()).toBe('A b[^1].\n\n[^1]: x');
  });

  it('a reference pasted back in the same edit: the definition stays', () => {
    const v = open('A[^1] b.\n\n[^1]: x|');
    cut(v, 0, 5, 'input.paste', 'Z[^1]');
    expect(v.state.sliceDoc()).toBe('Z[^1] b.\n\n[^1]: x');
  });

  it('half a reference deleted: the definition stays (only a whole reference counts)', () => {
    const v = open('A[^1] b.\n\n[^1]: x|');
    cut(v, 4, 5, 'delete.backward');
    expect(v.state.sliceDoc()).toBe('A[^1 b.\n\n[^1]: x');
  });

  it('a rejected insertion holding the last reference takes its definition', () => {
    const v = open('A{++ more[^1]|++}.\n\n[^1]: x\n');
    rejectSuggestion(v);
    expect(v.state.sliceDoc()).toBe('A.\n');
    undo(v);
    expect(v.state.sliceDoc()).toBe('A{++ more[^1]++}.\n\n[^1]: x\n');
  });

  it('the last reference deleted takes the indented paragraphs that continue its definition', () => {
    const v = open('A[^1].\n\n[^1]: First para.\n\n    Second para of the note.\n|');
    cut(v, 1, 5, 'delete.backward');
    expect(v.state.sliceDoc()).toBe('A.\n');
    undo(v);
    expect(v.state.sliceDoc()).toBe('A[^1].\n\n[^1]: First para.\n\n    Second para of the note.\n');
  });

  it('the margin note knows a definition is continued', () => {
    const v = open('A[^1] B[^2].\n\n[^1]: one\n\n    more\n\n[^2]: two\n|');
    expect(dialectOf(v.state).footnotes.map((f) => [f.label, f.continued])).toEqual([
      ['1', true],
      ['2', false],
    ]);
  });

  it('cut and paste moves a sentence with its footnote: the definition comes back (one step each)', () => {
    const before = 'He said[^1] it.\n\nNext para.\n\n[^1]: Check the 1989 timetable.\n';
    const v = open(before + '|');
    cut(v, 0, 15);
    expect(v.state.sliceDoc()).toBe('\n\nNext para.\n');
    const at = v.state.sliceDoc().indexOf('Next para.') + 10;
    cut(v, at, at, 'input.paste', ' He said[^1] it.');
    expect(v.state.sliceDoc()).toBe('\n\nNext para. He said[^1] it.\n\n[^1]: Check the 1989 timetable.\n');
    expect(dialectOf(v.state, 100).refs.map((r) => r.defined)).toEqual([true]);
    undo(v);
    expect(v.state.sliceDoc()).toBe('\n\nNext para.\n');
    undo(v);
    expect(v.state.sliceDoc()).toBe(before);
  });

  it('a cut footnote pasted back between others goes in display order; a paste into a scene that defines the label adds nothing', () => {
    const v = open('A[^1] B[^2] C[^3].\n\n[^1]: one\n\n[^2]: two\n\n[^3]: three\n|');
    cut(v, 7, 11);
    expect(v.state.sliceDoc()).toBe('A[^1] B C[^3].\n\n[^1]: one\n\n[^3]: three\n');
    cut(v, 7, 7, 'input.paste', '[^2]');
    expect(v.state.sliceDoc()).toBe('A[^1] B[^2] C[^3].\n\n[^1]: one\n\n[^2]: two\n\n[^3]: three\n');
    cut(v, 0, 0, 'input.paste', '[^2]');
    expect(v.state.sliceDoc()).toBe('[^2]A[^1] B[^2] C[^3].\n\n[^1]: one\n\n[^2]: two\n\n[^3]: three\n');
  });

  it('never during composition, never for an edit without a user event (a reload from disk)', () => {
    const v = open('A[^1] b.\n\n[^1]: x|');
    cut(v, 1, 5, 'input.type.compose');
    expect(v.state.sliceDoc()).toBe('A b.\n\n[^1]: x');
    v.dispatch({ changes: { from: 0, insert: '[^1]' } });
    v.dispatch({ changes: { from: 0, to: 4 } });
    expect(v.state.sliceDoc()).toBe('A b.\n\n[^1]: x');
  });
});

describe('labels are never renumbered (property, 200 sequences)', () => {
  function rng(seed: number): () => number {
    return () => {
      seed |= 0;
      seed = (seed + 0x6d2b79f5) | 0;
      let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }

  it('the labels present are the ones inserted, each reference has its definition, numbers are 1…n', () => {
    const base = 'The ferry stopped running in eighty-nine, he said, and nobody asked why.\n\nShe waited anyway.';
    for (let seq = 0; seq < 200; seq++) {
      const rand = rng(seq + 1);
      const v = (view = openSpec(base));
      const inserted = new Set<string>();
      const texts = new Map<string, string>();
      for (let step = 0; step < 8; step++) {
        const index = dialectOf(v.state, 100);
        const refs = index.refs;
        const r = rand();
        if (r < 0.55 || !refs.length) {
          const proseEnd = index.defs.length ? v.state.doc.lineAt(index.defs[0].from).from - 2 : v.state.doc.length;
          const pos = Math.floor(rand() * Math.max(1, proseEnd));
          v.dispatch({ selection: { anchor: pos } });
          const res = insertFootnote(v);
          if (res && 'label' in res) {
            inserted.add(res.label);
            setFootnoteText(v, res.label, `id-${seq}-${step}`);
            texts.set(res.label, `id-${seq}-${step}`);
          }
        } else if (r < 0.85) {
          const ref = refs[Math.floor(rand() * refs.length)];
          v.dispatch({ changes: { from: ref.from, to: ref.to }, userEvent: 'delete.backward' });
        } else {
          deleteFootnote(v, refs[Math.floor(rand() * refs.length)].label);
        }
        const after = dialectOf(v.state, 100);
        const labels = new Set([...after.refs.map((x) => x.label), ...after.defs.map((d) => d.label)]);
        for (const l of labels) expect(inserted.has(l), `seq ${seq}: ${l} was never inserted`).toBe(true);
        for (const ref of after.refs) expect(ref.defined, `seq ${seq}: [^${ref.label}] has no definition`).toBe(true);
        for (const d of after.defs) expect(after.refs.some((x) => x.label === d.label), `seq ${seq}: orphan [^${d.label}]`).toBe(true);
        for (const d of after.defs) expect(v.state.sliceDoc(d.textFrom, d.textTo), `seq ${seq}: [^${d.label}] relabelled`).toBe(texts.get(d.label));
        const seen: string[] = [];
        for (const ref of after.refs) if (!seen.includes(ref.label)) seen.push(ref.label);
        expect([...footnoteNumbers(v.state)]).toEqual(seen.map((l, i) => [l, i + 1]));
      }
      v.destroy();
      view = null;
    }
  }, 20_000);
});

describe('a long scene: the commands read the whole doc (dialectFull)', () => {
  const filler = 'The ferry stopped running in eighty-nine, he said, and nobody asked why.\n\n'.repeat(8000);
  const LONG = 'First[^1] line.\n\n' + filler + 'Late[^2] line.\n\n[^1]: one\n\n[^2]: two\n';

  it('dialectFull sees the definitions past the parsed tree', () => {
    const state = EditorState.create({ doc: LONG, extensions: editorExtensions() });
    expect(dialectOf(state).complete).toBe(false);
    const full = dialectFull(state, 0);
    expect(full.complete).toBe(true);
    expect(full.defs.map((d) => d.label)).toEqual(['1', '2']);
    expect(nextLabel(full)).toBe('3');
    expect(dialectFull(state, 0)).toBe(full);
  });

  it('Insert footnote at the top never reuses a label used at the end (a slow machine: the parse budget runs out)', () => {
    let t = 0;
    const clock = vi.spyOn(Date, 'now').mockImplementation(() => (t += 1000));
    try {
      const stub = {
        state: EditorState.create({ doc: LONG, selection: { anchor: 5 }, extensions: editorExtensions() }),
        composing: false,
        compositionStarted: false,
        dispatch(spec: TransactionSpec) {
          stub.state = stub.state.update(spec).state;
        },
      };
      expect(dialectOf(stub.state, 50).complete).toBe(false);
      const r = insertFootnote(stub as unknown as EditorView);
      expect(r).toMatchObject({ label: '3' });
      const doc = stub.state.sliceDoc();
      expect(doc.match(/^\[\^2\]:/gm)).toHaveLength(1);
      expect(doc.startsWith('First[^3][^1] line.')).toBe(true);
      expect(doc.endsWith('[^3]: \n\n[^1]: one\n\n[^2]: two\n')).toBe(true);
    } finally {
      clock.mockRestore();
    }
  });
});
