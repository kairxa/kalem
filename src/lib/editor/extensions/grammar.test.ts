import { EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { grammarField, grammarLayer, grammarLintAt, grammarLintsOf, setGrammarLints } from './grammar';

describe('grammar extension', () => {
  it('stores lints and exposes ranges when body matches', () => {
    const doc = 'It was an test.';
    let state = EditorState.create({ doc, extensions: [grammarLayer] });
    state = state.update({
      effects: setGrammarLints.of({
        doc: state.doc,
        lints: [
          { from: 7, to: 14, kind: 'grammar', rule: 'AnA', message: 'Use "a" here.', suggestions: ['a test'] },
        ],
      }),
    }).state;
    expect(grammarLintsOf(state)).toHaveLength(1);
    expect(grammarLintAt(state, 7)?.rule).toBe('AnA');
    expect(grammarLintAt(state, 10)?.rule).toBe('AnA');
    expect(grammarLintAt(state, 14)?.rule).toBe('AnA');
    expect(grammarLintAt(state, 2)).toBeNull();
  });

  it('ignores stale lint payloads from another doc version, even one with the same text', () => {
    const state = EditorState.create({ doc: 'Current text.', extensions: [grammarLayer] });
    const next = state.update({
      effects: setGrammarLints.of({
        doc: EditorState.create({ doc: 'Current text.' }).doc,
        lints: [{ from: 0, to: 5, kind: 'spelling', rule: 'SpellCheck', message: 'Typo', suggestions: ['Other'] }],
      }),
    }).state;
    expect(grammarLintsOf(next)).toEqual([]);
  });

  it('maps lint positions across edits and drops deleted ranges', () => {
    const doc = 'Hello teh world.';
    let state = EditorState.create({ doc, extensions: [grammarLayer] });
    state = state.update({
      effects: setGrammarLints.of({
        doc: state.doc,
        lints: [{ from: 6, to: 9, kind: 'spelling', rule: 'SpellCheck', message: 'Typo', suggestions: ['the'] }],
      }),
    }).state;

    state = state.update({ changes: { from: 0, insert: 'Well, ' } }).state;
    expect(grammarLintsOf(state)[0]).toMatchObject({ from: 12, to: 15 });
    expect(state.sliceDoc(12, 15)).toBe('teh');

    state = state.update({ changes: { from: 12, to: 15, insert: '' } }).state;
    expect(grammarLintsOf(state)).toEqual([]);
  });

  it('converts CRLF offsets cleanly into CodeMirror LF offsets', () => {
    const doc = 'Line one.\r\nAn test here.';
    let state = EditorState.create({
      doc,
      extensions: [EditorState.lineSeparator.of('\r\n'), grammarLayer],
    });
    const raw = state.sliceDoc();
    expect(raw).toBe(doc);
    const start = raw.indexOf('An test');
    state = state.update({
      effects: setGrammarLints.of({
        doc: state.doc,
        lints: [{ from: start, to: start + 7, kind: 'grammar', rule: 'AnA', message: 'Use a', suggestions: ['A test'] }],
      }),
    }).state;
    const lint = grammarLintsOf(state)[0];
    expect(lint).toBeDefined();
    expect(state.doc.sliceString(lint.from, lint.to)).toBe('An test');
    const deco = state.field(grammarField).deco;
    const ranges: [number, number][] = [];
    deco.between(0, state.doc.length, (from, to) => {
      ranges.push([from, to]);
    });
    expect(ranges).toEqual([[lint.from, lint.to]]);
  });
});
