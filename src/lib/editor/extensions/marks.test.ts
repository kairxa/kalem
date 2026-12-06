import { afterEach, describe, expect, it } from 'vitest';
import { defaultKeymap, history, selectAll, undo } from '@codemirror/commands';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { forceParsing, LanguageSupport } from '@codemirror/language';
import { EditorSelection, EditorState, Transaction } from '@codemirror/state';
import { EditorView, keymap, runScopeHandlers } from '@codemirror/view';
import { makeView, setComposing } from '../../test/dom';
import { markdownHighlight } from './highlight';
import { liveStyling } from './live';
import { marksCommands as cmd, marksFor, visibleDeletion } from './marks';
import { joinHardBreak, paragraphKeymap, paragraphsFor } from './paragraphs';
import { criticDecorations } from './critic';
import { scanDialect } from '../dialect/scan';
import { openSpec, showSpec } from '../../test/spec';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

function parse(spec: string): { doc: string; anchor: number; head: number } {
  const caret = spec.indexOf('|');
  if (caret >= 0) return { doc: spec.replace('|', ''), anchor: caret, head: caret };
  const a = spec.indexOf('⟦');
  const b = spec.indexOf('⟧') - 1;
  return { doc: spec.replace('⟦', '').replace('⟧', ''), anchor: a, head: b };
}

function show(v: EditorView): string {
  const { from, to, empty } = v.state.selection.main;
  const doc = v.state.sliceDoc();
  return empty ? doc.slice(0, from) + '|' + doc.slice(from) : doc.slice(0, from) + '⟦' + doc.slice(from, to) + '⟧' + doc.slice(to);
}

function open(spec: string, mode: 'never' | 'active-line' = 'never'): EditorView {
  const { doc, anchor, head } = parse(spec);
  view = makeView(
    EditorState.create({
      doc,
      selection: EditorSelection.single(anchor, head),
      extensions: [new LanguageSupport(markdownLanguage), history(), markdownHighlight, liveStyling, paragraphsFor.book, marksFor[mode]],
    }),
  );
  forceParsing(view, doc.length, 5000);
  return view;
}

function stops(v: EditorView, run: (v: EditorView) => boolean, n: number): number[] {
  const out = [v.state.selection.main.head];
  for (let i = 0; i < n; i++) {
    run(v);
    out.push(v.state.selection.main.head);
  }
  return out;
}

function type(v: EditorView, text: string): void {
  v.dispatch(v.state.update(v.state.replaceSelection(text), { userEvent: 'input.type', scrollIntoView: true }));
}

describe('stepping over hidden marks (DoD #5)', () => {
  it('ArrowRight stops at 0 1 2 5 6 7 8 11 12 on `x **bold** y`', () => {
    const v = open('|x **bold** y');
    expect(stops(v, cmd.right, 9)).toEqual([0, 1, 2, 5, 6, 7, 8, 11, 12, 12]);
  });

  it('ArrowLeft stops at 12 11 10 7 6 5 4 1 0', () => {
    const v = open('x **bold** y|');
    expect(stops(v, cmd.left, 9)).toEqual([12, 11, 10, 7, 6, 5, 4, 1, 0, 0]);
  });

  it('never rests strictly inside a hidden range', () => {
    const v = open('|a *b* ~~c~~ `d` [e](https://f.g) h');
    const hidden: [number, number][] = [];
    v.plugin(liveStyling)!.decorations.between(0, v.state.doc.length, (from, to, deco) => {
      if (deco.spec.live === 'hide') hidden.push([from, to]);
    });
    expect(hidden.length).toBeGreaterThan(6);
    const right = stops(v, cmd.right, 40);
    const left = stops(v, cmd.left, 40);
    for (const p of [...right, ...left]) for (const [a, b] of hidden) expect(p > a && p < b).toBe(false);
    expect(right.at(-1)).toBe(v.state.doc.length);
    expect(left.at(-1)).toBe(0);
  });

  it('Shift+arrows move the head by the same rule', () => {
    const v = open('|x **bold** y');
    for (let i = 0; i < 3; i++) cmd.shiftRight(v);
    expect(show(v)).toBe('⟦x **b⟧old** y');
    cmd.shiftLeft(v);
    expect(show(v)).toBe('⟦x **⟧bold** y');
    cmd.shiftLeft(v);
    expect(show(v)).toBe('⟦x⟧ **bold** y');
  });

  it('an arrow on a selection collapses it to that side', () => {
    const v = open('x **⟦bold⟧** y');
    cmd.right(v);
    expect(show(v)).toBe('x **bold|** y');
    v.dispatch({ selection: EditorSelection.single(4, 8) });
    cmd.left(v);
    expect(show(v)).toBe('x **|bold** y');
  });

  it('Ctrl+arrows step by visible words', () => {
    const v = open('|one **two** three');
    expect(stops(v, cmd.wordRight, 3)).toEqual([0, 3, 9, 17]);
    expect(stops(v, cmd.wordLeft, 3)).toEqual([17, 12, 6, 0]);
  });

  it('typing at a stop outside the marks writes plain text, inside formatted text', () => {
    const v = open('|x **bold** y');
    cmd.right(v);
    cmd.right(v);
    type(v, 'Z');
    expect(v.state.sliceDoc()).toBe('x Z**bold** y');
    const w = open('x **bold** y|');
    for (let i = 0; i < 2; i++) cmd.left(w);
    type(w, 'Q');
    expect(w.state.sliceDoc()).toBe('x **bold**Q y');
    const u = open('|x **bold** y');
    for (let i = 0; i < 6; i++) cmd.right(u);
    type(u, '!');
    expect(u.state.sliceDoc()).toBe('x **bold!** y');
  });

  it('line-start marks are never right of the caret', () => {
    const v = open('Above\n\n# Ti|tle');
    cmd.home(v);
    expect(show(v)).toBe('Above\n\n# |Title');
    cmd.left(v);
    expect(v.state.selection.main.head).toBe(5);
    cmd.right(v);
    expect(show(v)).toBe('Above\n\n# |Title');
    v.dispatch({ selection: EditorSelection.cursor(7), userEvent: 'select.pointer' });
    expect(show(v)).toBe('Above\n\n# |Title');
    type(v, 'A ');
    expect(v.state.sliceDoc()).toBe('Above\n\n# A Title');
  });

  it('a quote and a bullet keep their marks left of the caret', () => {
    const v = open('> quo|ted');
    cmd.home(v);
    expect(show(v)).toBe('> |quoted');
    const w = open('- ite|m');
    cmd.home(w);
    expect(show(w)).toBe('- |item');
  });

  it('End goes to the line end', () => {
    const v = open('|x **bold**');
    cmd.end(v);
    expect(v.state.selection.main.head).toBe(10);
  });
});

describe('Home and End pass hidden marks at the line edge', () => {
  function stubBoundary(v: EditorView, at: (forward: boolean) => number): void {
    v.moveToLineBoundary = (_start, forward) => EditorSelection.cursor(at(forward));
  }

  it.each([
    ['bold', 'x *|*bold**', 8, 'x **bold**|'],
    ['italic', 'x *|it*', 5, 'x *it*|'],
    ['nested', 'x ***b|i***', 7, 'x ***bi***|'],
    ['strike', 'x ~~go|ne~~', 8, 'x ~~gone~~|'],
  ])('End past a closing %s mark', (_name, spec, dom, after) => {
    const v = open(spec);
    stubBoundary(v, () => dom);
    cmd.end(v);
    expect(show(v)).toBe(after);
    type(v, 'Q');
    expect(v.state.sliceDoc()).toBe(after.replace('|', 'Q'));
  });

  it('Home before an opening mark, and after a heading prefix only', () => {
    const v = open('**bo|ld** y');
    stubBoundary(v, () => 2);
    cmd.home(v);
    expect(show(v)).toBe('|**bold** y');
    const w = open('# **Ti|tle** y');
    stubBoundary(w, () => 4);
    cmd.home(w);
    expect(show(w)).toBe('# |**Title** y');
  });

  it('a wrap point mid-line stays where the layout puts it (End and Home)', () => {
    const v = open('one **two** th|ree four');
    stubBoundary(v, (forward) => (forward ? 18 : 12));
    cmd.end(v);
    expect(v.state.selection.main.head).toBe(18);
    cmd.home(v);
    expect(v.state.selection.main.head).toBe(12);
  });

  it('Shift+End selects up to the true end', () => {
    const v = open('x **b|old**');
    stubBoundary(v, () => 8);
    cmd.shiftEnd(v);
    expect(show(v)).toBe('x **b⟦old**⟧');
  });

  it('active-line mode keeps CodeMirror’s own End (the marks show on the caret line)', () => {
    const v = open('x **b|old**', 'active-line');
    expect(runScopeHandlers(v, new KeyboardEvent('keydown', { key: 'End' }), 'editor')).toBe(false);
  });
});

describe('Home and End with CriticMarkup (never mode)', () => {
  const app = (spec: string) => (view = openSpec(spec, 'never'));
  function stubBoundary(v: EditorView, at: number): void {
    v.moveToLineBoundary = () => EditorSelection.cursor(at);
  }

  it.each([
    ['an insertion', 'x {++i|ns++}', 8, 'x {++ins++}|'],
    ['a deletion', 'x {--d|el--}', 8, 'x {--del--}|'],
    ['a plain highlight', 'x {==p|lain==}', 10, 'x {==plain==}|'],
    ['a substitution', 'x {~~o~>n|ew~~}', 11, 'x {~~o~>new~~}|'],
    ['a commented highlight', 'a {==h|l==}{>>c<<}', 7, 'a {==hl==}{>>c<<}|'],
  ])('End past %s', (_name, spec, dom, after) => {
    const v = app(spec);
    stubBoundary(v, dom);
    cmd.end(v);
    expect(showSpec(v.state)).toBe(after);
  });

  it('typing after End on a commented highlight goes after the comment, whole', () => {
    const v = app('a {==h|l==}{>>c<<}');
    stubBoundary(v, 7);
    cmd.end(v);
    type(v, ' ');
    expect(v.state.sliceDoc()).toBe('a {==hl==}{>>c<<} ');
  });

  it('Home before an insertion at the line start', () => {
    const v = app('{++i|ns++} y');
    stubBoundary(v, 3);
    cmd.home(v);
    expect(showSpec(v.state)).toBe('|{++ins++} y');
  });
});

const DELETES: [string, string, (v: EditorView) => boolean | void, string][] = [
  ['Backspace right after a bold word deletes its last letter', 'x **bold**| y', cmd.backspace, 'x **bol**| y'],
  ['Backspace inside the marks deletes the last letter', 'x **bold|** y', cmd.backspace, 'x **bol|** y'],
  ['deleting the last letter removes the empty pair', 'x **b**| y', cmd.backspace, 'x | y'],
  ['Backspace from inside the last letter removes the pair', 'x **b|** y', cmd.backspace, 'x | y'],
  ['Delete before a bold word deletes its first letter', 'x |**bold** y', cmd.delete, 'x |**old** y'],
  ['Delete of the only letter removes the pair', 'x |*b* y', cmd.delete, 'x | y'],
  ['Backspace at a link text end keeps the link', 'a [link](https://x.y)| b', cmd.backspace, 'a [lin](https://x.y)| b'],
  ['Backspace of a link’s only letter removes the link', 'a [l](https://x.y)| b', cmd.backspace, 'a | b'],
  ['Ctrl+Backspace deletes the visible word and its pair', 'x **bold**| y', cmd.wordBackspace, 'x | y'],
  ['Ctrl+Delete deletes the visible word and its pair', 'x |~~gone~~ y', cmd.wordDelete, 'x | y'],
  ['Backspace after a heading prefix removes it as one unit', '# |Title', cmd.backspace, '|Title'],
  ['Backspace after a quote prefix removes it', '> |quoted', cmd.backspace, '|quoted'],
  ['a second Backspace joins with the paragraph before', 'One\n\n|Two', cmd.backspace, 'One|Two'],
  ['Delete at a line end joins and drops the next line’s prefix', 'One|\n\n# Two', cmd.delete, 'One|Two'],
  ['nested emphasis: deleting the letter removes both pairs', 'x ***b***| y', cmd.backspace, 'x | y'],
  ['Backspace with nothing visible before on the line joins', 'One\n\n**|bold**', cmd.backspace, 'One|**bold**'],
  ['Backspace after a hard break takes its hidden `\\` too', 'one\\\n|two', cmd.backspace, 'one|two'],
  ['Delete at a line ending in a hard break takes its `\\` too', 'one\\|\ntwo', cmd.delete, 'one|two'],
  ['a trailing-spaces hard break goes whole as well', 'one  \n|two', cmd.backspace, 'one|two'],
];

const REPLACES: [string, string, string, string][] = [
  ['inside-out: the closing mark stays', '**a⟦b** c⟧ d', '', '**a|** d'],
  ['outside-in: the opening mark stays', 'a ⟦b **c⟧d**', '', 'a |**d**'],
  ['across two spans', '**a⟦b** *c⟧d*', 'X', '**aX|***d*'],
  ['a whole span goes with its marks', 'x ⟦**bold**⟧ y', '', 'x | y'],
  ['a whole span typed over', 'x ⟦**bold**⟧ y', 'Z', 'x Z| y'],
  ['across paragraphs', '**on⟦e**\n\n*tw⟧o*', '', '**on|***o*'],
  ['a link’s text partly selected keeps `](url)`', '[li⟦nk](https://x.y) mo⟧re', '', '[li|](https://x.y)re'],
  ['a selection from a heading’s line start keeps `# `', '⟦# Tit⟧le', 'X', '# X|le'],
  ['a quote keeps `> `', '⟦> quo⟧ted', '', '> |ted'],
  ['the selected text of a span: the pair stays around the rest', '**a⟦bc⟧d**', 'X', '**aX|d**'],
  ['a heading’s whole text deleted takes its prefix (no empty heading stays)', '## ⟦A heading⟧\n\nNext line.', '', '|\n\nNext line.'],
  ['a quote’s whole text deleted takes its `> `', '> ⟦quoted⟧', '', '|'],
  ['a heading’s whole text typed over keeps its prefix', '## ⟦A heading⟧', 'B', '## B|'],
  ['part of a heading’s text keeps its prefix', '## ⟦A⟧ heading', 'B', '## B| heading'],
  ['a selection from mid-line to its end keeps the text before it', 'abc ⟦def⟧', '', 'abc |'],
  ['a whole bold heading’s text takes its prefix and its pair', '# ⟦**Bold**⟧', '', '|'],
];

describe('deleting never breaks a mark (DoD #6)', () => {
  it('has at least 16 exact-bytes cases', () => expect(DELETES.length + REPLACES.length).toBeGreaterThanOrEqual(16));

  for (const [name, before, run, after] of DELETES) {
    it(name, () => {
      const v = open(before);
      run(v);
      expect(show(v)).toBe(after);
      noStrayMarks(v.state.sliceDoc());
      undo(v);
      expect(v.state.sliceDoc()).toBe(parse(before).doc);
    });
  }

  for (const [name, before, text, after] of REPLACES) {
    it(`${name} (${text ? 'typing' : 'delete'})`, () => {
      const v = open(before);
      if (text) type(v, text);
      else cmd.backspace(v);
      expect(show(v)).toBe(after);
      noStrayMarks(v.state.sliceDoc());
      undo(v);
      expect(v.state.sliceDoc()).toBe(parse(before).doc);
    });
  }

  it('cutting and pasting over a selection follow the same rule', () => {
    const v = open('**a⟦b** c⟧ d');
    v.dispatch(v.state.update(v.state.replaceSelection(''), { userEvent: 'delete.cut' }));
    expect(show(v)).toBe('**a|** d');
    const w = open('**a⟦b** c⟧ d');
    w.dispatch(w.state.update(w.state.replaceSelection('pasted'), { userEvent: 'input.paste' }));
    expect(show(w)).toBe('**apasted|** d');
  });

  it('a transaction made during composition is never touched', () => {
    const v = open('**a⟦b** c⟧ d');
    setComposing(v, true);
    v.dispatch(v.state.update(v.state.replaceSelection('日'), { userEvent: 'input.type.compose' }));
    expect(v.state.sliceDoc()).toBe('**a日 d');
  });

  it('Backspace and Delete do nothing special in active-line mode', () => {
    const press = (spec: string, mode: 'never' | 'active-line', key: string) => {
      const v = open(spec, mode);
      const keyed = makeView(
        EditorState.create({
          doc: v.state.sliceDoc(),
          selection: v.state.selection,
          extensions: [new LanguageSupport(markdownLanguage), history(), markdownHighlight, liveStyling, paragraphsFor.book, marksFor[mode], keymap.of(defaultKeymap)],
        }),
      );
      forceParsing(keyed, keyed.state.doc.length, 5000);
      runScopeHandlers(keyed, new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }), 'editor');
      const out = show(keyed);
      keyed.destroy();
      return out;
    };
    expect(press('x **bold**| y', 'active-line', 'Backspace')).toBe('x **bold*| y');
    expect(press('x |**bold** y', 'active-line', 'Delete')).toBe('x |*bold** y');
    expect(press('x **bold**| y', 'never', 'Backspace')).toBe('x **bol**| y');
    expect(press('x |**bold** y', 'never', 'Delete')).toBe('x |**old** y');
    const w = open('**a⟦b** c⟧ d', 'active-line');
    w.dispatch(w.state.update(w.state.replaceSelection(''), { userEvent: 'delete.cut' }));
    expect(w.state.sliceDoc()).toBe('**a d');
  });

  it('active-line mode: Backspace/Delete across a hard break take its `\\` too (paragraph keymap)', () => {
    for (const [spec, forward, after] of [
      ['one\\\n|two', false, 'one|two'],
      ['one\\|\ntwo', true, 'one|two'],
      ['one  \n|two', false, 'one|two'],
    ] as const) {
      const v = open(spec, 'active-line');
      expect(joinHardBreak(forward)(v)).toBe(true);
      expect(show(v)).toBe(after);
      undo(v);
      expect(v.state.sliceDoc()).toBe(parse(spec).doc);
    }
    expect(joinHardBreak(false)(open('one\n|two', 'active-line'))).toBe(false);
    expect(paragraphKeymap.some((b) => b.key === 'Backspace')).toBe(true);
  });

  it('copying or cutting a line’s whole text carries its hidden prefix; part of a line does not', () => {
    const copied = (v: EditorView) => {
      const { from, to } = v.state.selection.main;
      return v.state.facet(EditorView.clipboardOutputFilter).reduce((text, f) => f(text, v.state), v.state.sliceDoc(from, to));
    };
    expect(copied(open('## ⟦A heading⟧\n\nNext line.'))).toBe('## A heading');
    expect(copied(open('> ⟦quoted⟧'))).toBe('> quoted');
    expect(copied(open('## ⟦A⟧ heading'))).toBe('A');
    expect(copied(open('⟦plain⟧ text'))).toBe('plain');
    expect(copied(open('## ⟦A heading⟧', 'active-line'))).toBe('A heading');
    const v = open('## ⟦A heading⟧\n\nNext line.');
    const text = copied(v);
    v.dispatch(v.state.update(v.state.replaceSelection(''), { userEvent: 'delete.cut' }));
    expect(show(v)).toBe('|\n\nNext line.');
    const end = v.state.doc.length;
    v.dispatch({ selection: EditorSelection.cursor(end) });
    v.dispatch(v.state.update(v.state.replaceSelection('\n\n'), { userEvent: 'input.type' }));
    v.dispatch(v.state.update(v.state.replaceSelection(text), { userEvent: 'input.paste' }));
    expect(v.state.sliceDoc()).toBe('\n\nNext line.\n\n## A heading');
  });

  it('visibleDeletion keeps a CRLF doc CRLF', () => {
    const state = EditorState.create({ doc: '**ab**\r\n\r\nc', extensions: [EditorState.lineSeparator.of('\r\n'), new LanguageSupport(markdownLanguage)] });
    const changes = visibleDeletion(state, 3, 4, 'Z');
    expect(state.update({ changes }).state.sliceDoc()).toBe('**aZ**\r\n\r\nc');
  });

  it('a replacement is one transaction that keeps its user event', () => {
    const { doc, anchor, head } = parse('**a⟦b** c⟧ d');
    const seen: Transaction[] = [];
    view = makeView(
      EditorState.create({
        doc,
        selection: EditorSelection.single(anchor, head),
        extensions: [
          new LanguageSupport(markdownLanguage),
          history(),
          liveStyling,
          marksFor.never,
          EditorView.updateListener.of((u) => seen.push(...u.transactions)),
        ],
      }),
    );
    forceParsing(view, doc.length, 5000);
    type(view, 'X');
    expect(view.state.sliceDoc()).toBe('**aX** d');
    expect(seen.filter((tr) => tr.docChanged)).toHaveLength(1);
    expect(seen.find((tr) => tr.docChanged)!.isUserEvent('input.type')).toBe(true);
  });

  it('Ctrl+A (selectAll) on a heading keeps the whole document selected from 0 to end', () => {
    const v = open('## |Harbour\n\nStill water.');
    expect(selectAll(v)).toBe(true);
    expect(v.state.selection.main.from).toBe(0);
    expect(v.state.selection.main.to).toBe(v.state.doc.length);
  });
});

function noStrayMarks(doc: string): void {
  const marks = new Set<number>();
  markdownLanguage.parser.parse(doc).iterate({
    enter(ref) {
      if (['EmphasisMark', 'StrikethroughMark', 'LinkMark', 'HeaderMark', 'QuoteMark', 'URL', 'CodeMark'].includes(ref.name)) {
        for (let p = ref.from; p < ref.to; p++) marks.add(p);
      }
    },
  });
  for (let i = 0; i < doc.length; i++) if ('*_~['.includes(doc[i])) expect(marks.has(i), `stray ${doc[i]} at ${i} in ${JSON.stringify(doc)}`).toBe(true);
}

function noStrayOpeners(doc: string): void {
  const starts = new Set(scanDialect(doc).critic.map((s) => s.from));
  const inner = scanDialect(doc).critic.filter((s) => s.kind === 'comment').map((s) => [s.innerFrom, s.innerTo]);
  for (const m of doc.matchAll(/\{(\+\+|--|~~|==|>>)/g)) {
    if (inner.some(([a, b]) => m.index >= a && m.index < b)) continue;
    expect(starts.has(m.index), `stray ${m[0]} at ${m.index} in ${JSON.stringify(doc)}`).toBe(true);
  }
}

describe('never mode: CriticMarkup marks and footnotes are units (M6a #5)', () => {
  const app = (spec: string) => (view = openSpec(spec, 'never'));

  it('ArrowRight on `x {++ab++} y`: 0 1 2 6 7 11 12; ArrowLeft back: 12 11 10 6 5 1 0', () => {
    expect(stops(app('|x {++ab++} y'), cmd.right, 6)).toEqual([0, 1, 2, 6, 7, 11, 12]);
    view!.destroy();
    expect(stops(app('x {++ab++} y|'), cmd.left, 6)).toEqual([12, 11, 10, 6, 5, 1, 0]);
  });

  it('`a {==b==}{>>c<<} d`: the closing `==}` and the hidden comment are one stop', () => {
    expect(stops(app('|a {==b==}{>>c<<} d'), cmd.right, 5)).toEqual([0, 1, 2, 6, 17, 18]);
    view!.destroy();
    expect(stops(app('a {==b==}{>>c<<} d|'), cmd.left, 5)).toEqual([18, 17, 16, 5, 1, 0]);
  });

  it('a deletion and a substitution step like an insertion', () => {
    expect(stops(app('|a {--bc--} d'), cmd.right, 6)).toEqual([0, 1, 2, 6, 7, 11, 12]);
    view!.destroy();
    expect(stops(app('|{~~o~>n~~}'), cmd.right, 3)).toEqual([0, 4, 7, 7]);
  });

  it('a footnote superscript and a point comment are one stop each', () => {
    expect(stops(app('|a[^1] b\n\n[^1]: n'), cmd.right, 4)).toEqual([0, 1, 5, 6, 7]);
    view!.destroy();
    expect(stops(app('|a {>>c<<} b'), cmd.right, 5)).toEqual([0, 1, 2, 9, 10, 11]);
    view!.destroy();
    expect(stops(app('a {>>c<<} b|'), cmd.left, 5)).toEqual([11, 10, 9, 2, 1, 0]);
  });

  it('the caret never rests inside a hidden mark or comment', () => {
    const v = app('|a {++b++} {==c==}{>>d<<} {~~e~>f~~}[^1] {>>g<<}\n\n[^1]: n');
    const hidden: [number, number][] = [];
    v.plugin(criticDecorations)!.decorations.between(0, v.state.doc.length, (from, to, deco) => {
      if (deco.spec.live) hidden.push([from, to]);
    });
    for (const p of stops(v, cmd.right, 30)) expect(hidden.some(([a, b]) => p > a && p < b), `rests at ${p}`).toBe(false);
  });

  const CASES: [string, string, (v: EditorView) => void, string][] = [
    ['Backspace after a reference deletes it and its definition', 'a[^1]| b\n\n[^1]: n', cmd.backspace, 'a| b'],
    ['…but not a definition another reference still needs', 'a[^1]| b[^1]\n\n[^1]: n', cmd.backspace, 'a| b[^1]\n\n[^1]: n'],
    ['Delete before a reference deletes it and its definition', 'a|[^1] b\n\n[^1]: n\n', cmd.delete, 'a| b\n'],
    ['Backspace at an insertion’s end deletes its last letter', 'x {++ab|++} y', cmd.backspace, 'x {++a|++} y'],
    ['emptying an insertion removes its marks', 'x {++a|++} y', cmd.backspace, 'x | y'],
    ['emptying a deletion removes its marks', 'x {--a|--} y', cmd.backspace, 'x | y'],
    ['emptying a plain highlight removes its marks', 'x {==a|==} y', cmd.backspace, 'x | y'],
    ['emptying a commented highlight leaves the point comment', 'x {==a|==}{>>c<<} y', cmd.backspace, 'x |{>>c<<} y'],
    ['Delete emptying an insertion from its start', 'x {++|a++} y', cmd.delete, 'x | y'],
    ['Delete at an insertion’s text deletes one letter', 'x {++a|b++} y', cmd.delete, 'x {++a|++} y'],
    ['Backspace after a hidden comment deletes the highlight’s last letter', 'a {==bc==}{>>c<<}| d', cmd.backspace, 'a {==b==}{>>c<<}| d'],
    ['Delete before a hidden comment steps over it', 'a {==bc|==}{>>x<<} d', cmd.delete, 'a {==bc|==}{>>x<<}d'],
    ['Backspace after a point comment deletes it as one character', 'a {>>c<<}| b', cmd.backspace, 'a | b'],
    ['Backspace in a substitution’s new side', 'x {~~o~>nm|~~} y', cmd.backspace, 'x {~~o~>n|~~} y'],
    ['emptying one side of a substitution keeps it', 'x {~~o~>n|~~} y', cmd.backspace, 'x {~~o~>|~~} y'],
    ['emptying the last side removes the substitution', 'x {~~o~>|~~} y', cmd.backspace, 'x | y'],
    ['Ctrl+Backspace deletes an inserted word and its marks', 'x {++word++}| y', cmd.wordBackspace, 'x | y'],
    ['Backspace at a definition’s text start keeps its number', 'a[^1]\n\n[^1]: |n', cmd.backspace, 'a[^1]\n\n[^1]: |n'],
  ];
  for (const [name, before, run, after] of CASES) {
    it(name, () => {
      const v = app(before);
      const doc = v.state.sliceDoc();
      run(v);
      expect(showSpec(v.state)).toBe(after);
      noStrayOpeners(v.state.sliceDoc());
      if (v.state.sliceDoc() !== doc) {
        undo(v);
        expect(v.state.sliceDoc()).toBe(doc);
      }
    });
  }

  const REPLACE: [string, string, string, string, string][] = [
    ['typing across an insertion’s end keeps its marks', 'x {++a⟦b++} y⟧z', 'input.type', 'Q', 'x {++aQ|++}z'],
    ['typing across a deletion’s start keeps its opener', '⟦a {--b⟧c--} d', 'input.type', 'Q', 'Q|{--c--} d'],
    ['cutting a whole commented highlight takes the comment', 'a ⟦{==b==}{>>c<<}⟧ d', 'delete.cut', '', 'a | d'],
    ['deleting the highlighted text only leaves the point comment', 'a {==⟦b⟧==}{>>c<<} d', 'delete.selection', '', 'a |{>>c<<} d'],
    ['pasting over a point comment takes it with the text', 'a ⟦x {>>c<<} y⟧ b', 'input.paste', 'Z', 'a Z| b'],
    ['pasting over an insertion’s whole text keeps its marks', 'x {++⟦ab⟧++} y', 'input.paste', 'cd', 'x {++cd|++} y'],
    ['typing over a bold word’s whole text keeps it bold (M5a rule, now pinned)', 'x **⟦bold⟧** y', 'input.type', 'Z', 'x **Z|** y'],
    ['typing over a reference deletes its definition', 'a⟦[^1]⟧ b\n\n[^1]: n', 'input.type', 'Q', 'aQ| b'],
    ['cutting over a bold end holding the last reference keeps the closing `**`', 'A **bold ⟦text[^1]** more⟧ end.\n\n[^1]: note\n', 'delete.cut', '', 'A **bold |** end.\n'],
    ['cutting over an insertion’s end holding the last reference keeps its closer', 'A {++bold ⟦text[^1]++} more⟧ end.\n\n[^1]: note\n', 'delete.cut', '', 'A {++bold |++} end.\n'],
    ['typing over a bold end holding the last reference', 'A **bold ⟦text[^1]** more⟧ end.\n\n[^1]: note\n', 'input.type', 'Q', 'A **bold Q|** end.\n'],
    ['pasting over an insertion’s end holding the last reference', 'A {++bold ⟦text[^1]++} more⟧ end.\n\n[^1]: note\n', 'input.paste', 'Z', 'A {++bold Z|++} end.\n'],
    ['cutting a commented highlight’s end holding the last reference: the comment stays with it', 'A {==bold ⟦text[^1]==}{>>c<<} more⟧ end.\n\n[^1]: note\n', 'delete.cut', '', 'A {==bold |==}{>>c<<} end.\n'],
    ['cutting a deletion’s start holding the last reference keeps its opener', 'A ⟦x[^1] {--bold⟧ text--} end.\n\n[^1]: note\n', 'delete.cut', '', 'A |{-- text--} end.\n'],
  ];
  for (const [name, before, event, text, after] of REPLACE) {
    it(name, () => {
      const v = app(before);
      const doc = v.state.sliceDoc();
      v.dispatch(v.state.update(v.state.replaceSelection(text), { userEvent: event }));
      expect(showSpec(v.state)).toBe(after);
      noStrayOpeners(v.state.sliceDoc());
      undo(v);
      expect(v.state.sliceDoc()).toBe(doc);
    });
  }
});
