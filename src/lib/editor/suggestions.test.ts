import { afterEach, describe, expect, it } from 'vitest';
import { undo } from '@codemirror/commands';
import { EditorState, Transaction, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { openSpec, showSpec } from '../test/spec';
import { setComposing } from '../test/dom';
import { acceptAll, acceptSuggestion, rejectAll, rejectSuggestion, suggestionAt, suggestionsOf } from './suggestions';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});
const open = (spec: string, ...extra: Extension[]) => (view = openSpec(spec, 'active-line', extra));

const ONE: [string, string, string, string][] = [
  ['an insertion', 'a {++b|++} c', 'a b| c', 'a |c'],
  ['a deletion', 'a {--b|--} c', 'a |c', 'a b| c'],
  ['a substitution', 'a {~~o~>n|~~} c', 'a n| c', 'a o| c'],
  ['an insertion with a trailing space, rejected', 'a {++b |++}c', 'a b |c', 'a |c'],
  ['a deletion at a line start', '{--b|--} c', '|c', 'b| c'],
  ['a deletion at a line end', 'a {--b|--}', 'a|', 'a b|'],
  ['a deletion between letters', 'ab{--c|--}de', 'ab|de', 'abc|de'],
  ['a span holding emphasis', 'a {++**b**|++} c', 'a **b**| c', 'a |c'],
  ['the caret touching its start', 'a |{++b++} c', 'a |b c', 'a |c'],
  ['the caret touching its end', 'a {++b++}| c', 'a b| c', 'a |c'],
  ['an empty insertion', 'x {++|++} y', 'x |y', 'x |y'],
  ['a substitution with an empty new side', 'a {~~o~>|~~} c', 'a |c', 'a o| c'],
  ['across a soft line break', 'a {++b\nc|++} d', 'a b\nc| d', 'a |d'],
  ['in Indonesian', 'Dia {~~pergi~>berangkat|~~} ke pasar.', 'Dia berangkat| ke pasar.', 'Dia pergi| ke pasar.'],
];

describe('accept and reject one (DoD #12)', () => {
  for (const [name, before, accepted, rejected] of ONE) {
    it(`${name}: accept`, () => {
      const v = open(before);
      const doc = v.state.sliceDoc();
      expect(acceptSuggestion(v)).toBe(true);
      expect(showSpec(v.state)).toBe(accepted);
      undo(v);
      expect(v.state.sliceDoc()).toBe(doc);
    });
    it(`${name}: reject`, () => {
      const v = open(before);
      expect(rejectSuggestion(v)).toBe(true);
      expect(showSpec(v.state)).toBe(rejected);
    });
  }

  it('a rejected insertion holding the last footnote reference takes its definition', () => {
    const v = open('A {++x[^1]|++}.\n\n[^1]: n\n');
    rejectSuggestion(v);
    expect(v.state.sliceDoc()).toBe('A .\n');
  });

  it('nothing outside a suggestion, nothing on a comment or a highlight', () => {
    const v = open('a {==b|==}{>>c<<} d');
    expect(suggestionAt(v.state)).toBeNull();
    expect(acceptSuggestion(v)).toBe(false);
    expect(rejectSuggestion(v)).toBe(false);
    expect(v.state.sliceDoc()).toBe('a {==b==}{>>c<<} d');
  });

  it('suggestionAt finds the span the caret is in or touching', () => {
    const v = open('a {++b++} c {--d--}|');
    expect(suggestionAt(v.state)).toMatchObject({ kind: 'delete', from: 12, to: 19 });
    expect(suggestionAt(v.state, 2)).toMatchObject({ kind: 'insert' });
    expect(suggestionAt(v.state, 10)).toBeNull();
  });

  it('a CRLF doc stays CRLF', () => {
    const v = open('a {++b\r\nc|++} d\r\n');
    acceptSuggestion(v);
    expect(v.state.sliceDoc()).toBe('a b\r\nc d\r\n');
  });
});

describe('accept all, reject all (DoD #12)', () => {
  const SCENE = 'Paper lanterns, {~~hundreds~>dozens~~} of them, drifted in {--loose --}constellations.\n\n“Tokio says a lot of things{++, most of them wrong++}.” {==a colour==}{>>Decide<<} {--x--} {--y--}|';

  it('accept all: one transaction (input.suggestion), comments and highlights untouched', () => {
    const trs: Transaction[] = [];
    const v = open(SCENE, EditorView.updateListener.of((u) => void trs.push(...u.transactions.filter((t) => t.docChanged))));
    expect(acceptAll(v)).toBe(true);
    expect(v.state.sliceDoc()).toBe('Paper lanterns, dozens of them, drifted in constellations.\n\n“Tokio says a lot of things, most of them wrong.” {==a colour==}{>>Decide<<}');
    expect(trs.map((t) => t.annotation(Transaction.userEvent))).toEqual(['input.suggestion.accept']);
    expect(suggestionsOf(v.state)).toEqual([]);
    undo(v);
    expect(v.state.sliceDoc()).toBe(SCENE.replace('|', ''));
  });

  it('reject all', () => {
    const v = open(SCENE);
    expect(rejectAll(v)).toBe(true);
    expect(v.state.sliceDoc()).toBe('Paper lanterns, hundreds of them, drifted in loose constellations.\n\n“Tokio says a lot of things.” {==a colour==}{>>Decide<<} x y');
  });

  it('none left: nothing happens', () => {
    const v = open('plain| text');
    expect(acceptAll(v)).toBe(false);
    expect(rejectAll(v)).toBe(false);
  });

  it('nothing while composing or read-only', () => {
    const v = open('a {++b|++} c');
    setComposing(v, true);
    expect(acceptSuggestion(v)).toBe(false);
    expect(acceptAll(v)).toBe(false);
    setComposing(v, false);
    v.destroy();
    const ro = open('a {++b|++} c', EditorState.readOnly.of(true));
    expect(rejectAll(ro)).toBe(false);
    expect(ro.state.sliceDoc()).toBe('a {++b++} c');
  });
});
