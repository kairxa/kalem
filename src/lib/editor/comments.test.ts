import { afterEach, describe, expect, it } from 'vitest';
import { redo, undo } from '@codemirror/commands';
import { EditorSelection, EditorState, Transaction } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { openSpec, showSpec } from '../test/spec';
import { setComposing } from '../test/dom';
import { addComment, cleanCommentText, removeIfEmpty, resolveComment, setCommentText, type AddCommentResult } from './comments';
import { dialectOf } from './dialect/state';
import { NoteSession } from './noteSession';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

const open = (spec: string) => (view = openSpec(spec));

const ADD: [string, string, string, AddCommentResult][] = [
  ['a selection, trimmed of edge spaces', 'a ⟦bc ⟧d', 'a {==bc==}{>><<}| d', { id: 'comment-1' }],
  ['the word at the caret', 'a b|cd e', 'a {==bcd==}{>><<}| e', { id: 'comment-1' }],
  ['anak-anak is one word', 'anak-an|ak pergi', '{==anak-anak==}{>><<}| pergi', { id: 'comment-1' }],
  ["don't is one word", "I don|'t know", "I {==don't==}{>><<}| know", { id: 'comment-1' }],
  ['Kai’s is one word', 'Kai’|s boat', '{==Kai’s==}{>><<}| boat', { id: 'comment-1' }],
  ['a caret in blank space: a point comment', 'a | b', 'a {>><<}| b', { id: 'comment-1' }],
  ['a caret on an empty line: a point comment on a line of its own', 'a\n|\nb', 'a\n{>><<}|\n\nb', { id: 'comment-1' }],
  ['on an empty line in a CRLF doc', 'a\r\n|\r\nb', 'a\r\n{>><<}|\r\n\r\nb', { id: 'comment-1' }],
  ['on an empty line inside fenced code: nothing', '```\na\n|\nb\n```', '```\na\n|\nb\n```', { refused: 'here' }],
  ['a selection cutting emphasis widens to it', '**ab⟦c d**⟧ e', '{==**abc d**==}{>><<}| e', { id: 'comment-1' }],
  ['a selection cutting a link widens to it', 'see ⟦[the pier⟧](https://x.y) now', 'see {==[the pier](https://x.y)==}{>><<}| now', { id: 'comment-1' }],
  ['a selection cutting a code span widens to it', 'a `co⟦de` b⟧', 'a {==`code` b==}{>><<}|', { id: 'comment-1' }],
  ['a selection cutting a footnote reference widens to it', '⟦word[^⟧1] x\n\n[^1]: n', '{==word[^1]==}{>><<}| x\n\n[^1]: n', { id: 'comment-1' }],
  ['across a blank line: nothing', '⟦a\n\nb⟧', '⟦a\n\nb⟧', { refused: 'across' }],
  ['across a heading and its paragraph: nothing', '# ⟦T\nb⟧', '# ⟦T\nb⟧', { refused: 'across' }],
  ['over a suggestion: nothing', '⟦a {++b⟧++}', '⟦a {++b⟧++}', { refused: 'overlap' }],
  ['over a point comment: nothing', '⟦a {>>x<<} b⟧', '⟦a {>>x<<} b⟧', { refused: 'overlap' }],
  ['inside a commented highlight: that comment', '{==a⟦b⟧c==}{>>x<<}', '{==a⟦b⟧c==}{>>x<<}', { existing: 'comment-1' }],
  ['equal to a commented highlight: that comment', '{==⟦abc⟧==}{>>x<<}', '{==⟦abc⟧==}{>>x<<}', { existing: 'comment-1' }],
  ['the caret in a commented highlight: that comment', 'y {>>p<<} {==ab|c==}{>>x<<}', 'y {>>p<<} {==ab|c==}{>>x<<}', { existing: 'comment-2' }],
  ['the caret at a commented highlight’s start: that comment', 'burning |{==a colour==}{>>Decide<<} and', 'burning |{==a colour==}{>>Decide<<} and', { existing: 'comment-1' }],
  ['the caret right after a comment: that comment', 'burning {==a colour==}{>>Decide<<}| and', 'burning {==a colour==}{>>Decide<<}| and', { existing: 'comment-1' }],
  ['the caret right before a point comment: that comment', 'a |{>>p<<} b', 'a |{>>p<<} b', { existing: 'comment-1' }],
  ['the caret right after a point comment glued to a word: that comment', 'a {>>p<<}|word b', 'a {>>p<<}|word b', { existing: 'comment-1' }],
  ['a plain highlight gets the comment', '{==ab|c==} d', '{==abc==}{>><<}| d', { id: 'comment-1' }],
  ['comments are numbered in document order', '{>>x<<} a b|c', '{>>x<<} a {==bc==}{>><<}|', { id: 'comment-2' }],
  ['the caret in inline code: the whole code span', 'a `co|de` b', 'a {==`code`==}{>><<}| b', { id: 'comment-1' }],
  ['in fenced code: nothing', '```\nco|de\n```', '```\nco|de\n```', { refused: 'here' }],
  ['a CRLF doc stays CRLF', 'a\r\nb|c\r\n', 'a\r\n{==bc==}{>><<}|\r\n', { id: 'comment-1' }],
  ['in a footnote definition', 'a[^1]\n\n[^1]: the fer|ry', 'a[^1]\n\n[^1]: the {==ferry==}{>><<}|', { id: 'comment-1' }],
  ['a selection inside a quote, across its lines', '> a ⟦b\n> c⟧ d', '> a {==b\n> c==}{>><<}| d', { id: 'comment-1' }],
];

describe('addComment (DoD #7)', () => {
  for (const [name, before, after, result] of ADD) {
    it(name, () => {
      const v = open(before);
      const doc = v.state.sliceDoc();
      expect(addComment(v)).toEqual(result);
      expect(showSpec(v.state)).toBe(after);
      if ('id' in result) {
        undo(v);
        expect(v.state.sliceDoc()).toBe(doc);
      }
    });
  }

  it('several ranges: the main one only', () => {
    const v = open('one two three');
    v.dispatch({ selection: EditorSelection.create([EditorSelection.range(0, 3), EditorSelection.range(8, 13)], 1) });
    addComment(v);
    expect(v.state.sliceDoc()).toBe('one two {==three==}{>><<}');
  });

  it('one transaction, input.comment', () => {
    const trs: Transaction[] = [];
    const v = (view = openSpec('a b|c d', 'active-line', EditorView.updateListener.of((u) => void trs.push(...u.transactions.filter((t) => t.docChanged)))));
    addComment(v);
    expect(trs.map((t) => t.annotation(Transaction.userEvent))).toEqual(['input.comment']);
  });

  it('nothing while composing or read-only', () => {
    const v = open('a b|c d');
    setComposing(v, true);
    expect(addComment(v)).toBeNull();
    setComposing(v, false);
    v.destroy();
    view = null;
    const ro = openSpec('a b|c d', 'active-line', EditorState.readOnly.of(true));
    view = ro;
    expect(addComment(ro)).toBeNull();
    expect(ro.state.sliceDoc()).toBe('a bc d');
  });
});

describe('setCommentText, resolveComment (DoD #7)', () => {
  it('rewrites only the comment text: one line, never its closer', () => {
    const v = open('a {==b==}{>><<} c {>>other<<}|');
    setCommentText(v, 'comment-1', 'Check\nthis\tnow');
    expect(v.state.sliceDoc()).toBe('a {==b==}{>>Check this now<<} c {>>other<<}');
    setCommentText(v, 'comment-1', 'a <<} b\r\nc');
    expect(v.state.sliceDoc()).toBe('a {==b==}{>>a << } b c<<} c {>>other<<}');
    expect(cleanCommentText('x<<}<<}')).toBe('x<< }<< }');
  });

  it('a note session is one undo step', () => {
    const v = open('a b|c d');
    const before = v.state.sliceDoc();
    const added = addComment(v) as { id: string };
    const session = new NoteSession(v, 'input.comment');
    for (const text of ['C', 'Ch', 'Che', 'Check']) setCommentText(v, added.id, text, session);
    expect(v.state.sliceDoc()).toBe('a {==bc==}{>>Check<<} d');
    session.commit();
    expect(v.state.sliceDoc()).toBe('a {==bc==}{>>Check<<} d');
    undo(v);
    expect(v.state.sliceDoc()).toBe('a {==bc==}{>><<} d');
    undo(v);
    expect(v.state.sliceDoc()).toBe(before);
    redo(v);
    redo(v);
    expect(v.state.sliceDoc()).toBe('a {==bc==}{>>Check<<} d');
  });

  const RESOLVE: [string, string, string][] = [
    ['a commented highlight keeps its text', 'a {==bc==}{>>x<<} d', 'a bc d'],
    ['a point comment between words: one space stays', 'a {>>x<<} d', 'a d'],
    ['a point comment at a line start: no space left', '{>>x<<} a', 'a'],
    ['a point comment at a line end: no space left', 'a {>>x<<}', 'a'],
    ['a point comment between letters', 'ab{>>x<<}cd', 'abcd'],
  ];
  for (const [name, before, after] of RESOLVE) {
    it(`resolve: ${name}`, () => {
      const v = open(before);
      expect(resolveComment(v, 'comment-1')).toBe(true);
      expect(v.state.sliceDoc()).toBe(after);
      undo(v);
      expect(v.state.sliceDoc()).toBe(before);
    });
  }

  it('adding, writing and resolving gives the input back byte for byte', () => {
    for (const spec of ['a ⟦bc⟧ d', 'Dia pergi ke pasar|.', 'a —|— b', '**ab⟦c d**⟧ e', 'a\r\nb|c\r\n']) {
      const v = open(spec);
      const doc = v.state.sliceDoc();
      const r = addComment(v) as { id: string };
      setCommentText(v, r.id, 'A note');
      expect(dialectOf(v.state).comments[0].text).toBe('A note');
      resolveComment(v, r.id);
      expect(v.state.sliceDoc()).toBe(doc);
      v.destroy();
      view = null;
    }
  });

  it('removeIfEmpty: an empty note goes, a written one stays', () => {
    const v = open('a {==bc==}{>><<} d {==e==}{>>x<<}');
    expect(removeIfEmpty(v, 'comment-2')).toBe(false);
    expect(removeIfEmpty(v, 'comment-1')).toBe(true);
    expect(v.state.sliceDoc()).toBe('a bc d {==e==}{>>x<<}');
  });
});
