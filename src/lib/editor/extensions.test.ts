import { afterEach, describe, expect, it } from 'vitest';
import { undo } from '@codemirror/commands';
import type { EditorState, Transaction } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { openSpec, showSpec } from '../test/spec';
import bar from '../components/format/SuggestionBar.svelte?raw';
import { compileChecks, noteTag, onSuggestionResolve, registerCompileCheck, registerNoteTag, resolveListeners, type Resolve } from './extensions';
import { formatMenuItems } from './formatItems';
import type { MenuAction } from '../components/binder/RowMenu.svelte';
import { acceptAll, acceptSuggestion, rejectAll, rejectSuggestion } from './suggestions';

let view: EditorView | null = null;
const offs: (() => void)[] = [];
afterEach(() => {
  view?.destroy();
  view = null;
  for (const off of offs.splice(0)) off();
});

describe('note tags', () => {
  it('a registered tag gives its label and the text after the prefix', () => {
    offs.push(registerNoteTag('x', { label: () => 'X note' }));
    const tag = noteTag('@x: tighten this');
    expect(tag?.tag).toBe('x');
    expect(tag?.def?.label()).toBe('X note');
    expect(tag?.rest).toBe('tighten this');
  });

  it('an unregistered tag is a tag with no registration (its note renders as plain text)', () => {
    expect(noteTag('@y: hello')).toEqual({ tag: 'y', def: undefined, rest: 'hello' });
  });

  it('only lowercase ASCII letters, 1–16 of them, at the very start, then a colon', () => {
    offs.push(registerNoteTag('x', { label: () => 'X note' }));
    for (const text of ['@X: shout', ' @x: late', 'x: no at', '@x no colon', '@: empty', '@x1: digit', '@é: accent', `@${'a'.repeat(17)}: long`, 'see @x: inside']) {
      expect(noteTag(text), text).toBeNull();
    }
    expect(noteTag(`@${'a'.repeat(16)}:`)?.tag).toBe('a'.repeat(16));
  });

  it('the removal unregisters', () => {
    const off = registerNoteTag('x', { label: () => 'X note' });
    off();
    expect(noteTag('@x: a')?.def).toBeUndefined();
  });
});

describe('suggestion-resolve listeners (every path)', () => {
  type Call = { accept: boolean; spans: number; followers: (string | null)[]; before: string; after: string };

  function listen(): { calls: Call[]; trs: Transaction[] } {
    const calls: Call[] = [];
    const trs: Transaction[] = [];
    let pending: Resolve | null = null;
    offs.push(
      onSuggestionResolve({
        changes: (r) => {
          pending = r;
          return r.spans.flatMap((s) => (s.follower && noteTag(s.follower.text)?.tag === 'x' ? [{ from: s.follower.comment.from, to: s.follower.comment.to }] : []));
        },
        after: (r, state: EditorState) => {
          expect(r).toBe(pending);
          calls.push({ accept: r.accept, spans: r.spans.length, followers: r.spans.map((s) => s.follower?.text ?? null), before: r.state.sliceDoc(), after: state.sliceDoc() });
        },
      }),
    );
    return { calls, trs };
  }

  const open = (spec: string, trs: Transaction[]) =>
    (view = openSpec(
      spec,
      'active-line',
      EditorView.updateListener.of((u) => {
        for (const tr of u.transactions) if (tr.docChanged) trs.push(tr);
      }),
    ));

  const menuRun = (id: string) => (formatMenuItems(() => view).find((i) => i.id === id) as MenuAction).run();

  const PATHS: [string, boolean, (v: EditorView) => void][] = [
    ['the bar (Accept)', true, (v) => acceptSuggestion(v)],
    ['the bar (Reject)', false, (v) => rejectSuggestion(v)],
    ['the editor and Format menus (Accept suggestion)', true, () => menuRun('accept')],
    ['the editor and Format menus (Reject suggestion)', false, () => menuRun('reject')],
    ['Accept all', true, () => menuRun('accept-all')],
    ['Reject all', false, () => menuRun('reject-all')],
  ];

  for (const [name, accept, run] of PATHS) {
    it(`${name}: once, with its follower, the follower gone in the same transaction`, () => {
      const { calls, trs } = listen();
      const v = open('a {~~old|~>new~~}{>>@x: why<<} b', trs);
      run(v);
      expect(calls).toHaveLength(1);
      expect(calls[0]).toMatchObject({ accept, spans: 1, followers: ['@x: why'], before: 'a {~~old~>new~~}{>>@x: why<<} b' });
      expect(v.state.sliceDoc()).toBe(accept ? 'a new b' : 'a old b');
      expect(calls[0].after).toBe(v.state.sliceDoc());
      expect(trs).toHaveLength(1);
      undo(v);
      expect(v.state.sliceDoc()).toBe('a {~~old~>new~~}{>>@x: why<<} b');
    });
  }

  it('a listener may keep the resolve out of the undo history (undoable: false)', () => {
    const trs: Transaction[] = [];
    offs.push(
      onSuggestionResolve({
        changes: (r) => {
          r.undoable = false;
          return [];
        },
      }),
    );
    const v = open('a {~~old|~>new~~} b', trs);
    acceptSuggestion(v);
    expect(v.state.sliceDoc()).toBe('a new b');
    undo(v);
    expect(v.state.sliceDoc()).toBe('a new b');
  });

  it('the bar calls exactly these two commands (SuggestionBar.svelte › act)', () => {
    expect(bar).toMatch(/if \(accept\) acceptSuggestion\(view\);\s*else rejectSuggestion\(view\);/);
  });

  it('Accept all is one call with every span; a follower is a tagged point comment right after (no gap)', () => {
    const { calls, trs } = listen();
    const v = open('|{++a++}{>>@x: one<<} {--b--} {++c++} {>>@x: gap<<} {++d++}{==h==}{>>@x: anchored<<} {++e++}{>>plain<<}', trs);
    acceptAll(v);
    expect(calls).toHaveLength(1);
    expect(calls[0].followers).toEqual(['@x: one', null, null, null, null]);
    expect(trs).toHaveLength(1);
    expect(showSpec(v.state)).toBe('|a c {>>@x: gap<<} d{==h==}{>>@x: anchored<<} e{>>plain<<}');
  });

  it('a listener without changes leaves the transaction as it was', () => {
    const calls: boolean[] = [];
    offs.push(onSuggestionResolve({ after: (r) => void calls.push(r.accept) }));
    const v = open('a {++b|++}{>>@x: why<<} c', []);
    rejectAll(v);
    expect(calls).toEqual([false]);
    expect(v.state.sliceDoc()).toBe('a {>>@x: why<<} c');
  });

  it('nothing to resolve: no call; the removal unregisters', () => {
    const { calls } = listen();
    const v = open('a |b c', []);
    expect(acceptSuggestion(v)).toBe(false);
    expect(calls).toHaveLength(0);
    for (const off of offs.splice(0)) off();
    expect(resolveListeners.size).toBe(0);
  });
});

describe('compile checks', () => {
  it('register and unregister', async () => {
    const off = registerCompileCheck(async (scope) => (scope.kind === 'manuscript' ? ['2 things'] : []));
    expect(compileChecks.size).toBe(1);
    expect(await Promise.all([...compileChecks].map((c) => c({ kind: 'manuscript' })))).toEqual([['2 things']]);
    off();
    expect(compileChecks.size).toBe(0);
  });
});
