import { afterEach, describe, expect, it } from 'vitest';
import { undo } from '@codemirror/commands';
import { EditorSelection } from '@codemirror/state';
import type { DecorationSet, EditorView } from '@codemirror/view';
import { openSpec, parseSpec, showSpec } from '../../test/spec';
import { scanDialect } from '../dialect/scan';
import { criticDecorations } from './critic';
import { marksCommands as cmd } from './marks';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

function table(v: EditorView, set: DecorationSet = v.plugin(criticDecorations)!.decorations): [string, string][] {
  const out: [number, number, string, string][] = [];
  set.between(0, v.state.doc.length, (from, to, deco) => {
    const spec = deco.spec;
    let tag: string;
    if (spec.live === 'hide') tag = 'hide';
    else if (spec.widget) tag = `widget.${(spec.widget.toDOM() as HTMLElement).className}#${(spec.widget.toDOM() as HTMLElement).dataset.noteId}`;
    else tag = `${spec.class}${spec.attributes?.['data-note-id'] ? '#' + spec.attributes['data-note-id'] : ''}`;
    out.push([from, to, v.state.sliceDoc(from, to), tag]);
  });
  return out.sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(([, , text, tag]) => [text, tag]);
}

const FIVE = 'a {++b++} c {--d--} e {~~f~>g~~} h {==i==}{>>j<<} k {>>l<<} m';

const HIDDEN: [string, string][] = [
  ['{++', 'hide'],
  ['b', 'cm-critic-ins'],
  ['++}', 'hide'],
  ['{--', 'hide'],
  ['d', 'cm-critic-del'],
  ['--}', 'hide'],
  ['{~~', 'hide'],
  ['f', 'cm-critic-old'],
  ['~>', 'hide'],
  ['g', 'cm-critic-new'],
  ['~~}', 'hide'],
  ['{==', 'hide'],
  ['i', 'cm-critic-highlight#comment-1'],
  ['==}', 'hide'],
  ['{>>j<<}', 'hide'],
  ['{>>l<<}', 'widget.cm-critic-point#comment-2'],
];

const MARK = 'cm-critic-mark cm-md-mark';
const showing = (rows: [number, number], shown: [string, string][]): [string, string][] => [...HIDDEN.slice(0, rows[0]), ...shown, ...HIDDEN.slice(rows[1])];
const POINT_1: [string, string] = ['{>>j<<}', 'widget.cm-critic-point#comment-1'];

describe('the critic layer (DoD #4)', () => {
  it('off the active line: marks hidden, an anchored comment hidden whole, a point comment a widget', () => {
    view = openSpec(`${FIVE}\n\nnext|`);
    expect(table(view)).toEqual(HIDDEN);
    expect(view.state.sliceDoc()).toBe(`${FIVE}\n\nnext`);
  });

  it('U10: on the line but touching nothing (its start): hidden as elsewhere', () => {
    view = openSpec(`|${FIVE}\n\nnext`);
    expect(table(view)).toEqual(HIDDEN);
  });

  it.each([
    ['in the insertion', FIVE.indexOf('b'), showing([0, 3], [['{++', MARK], ['b', 'cm-critic-ins'], ['++}', MARK]])],
    ['one character before the insertion', FIVE.indexOf('{++') - 1, showing([0, 3], [['{++', MARK], ['b', 'cm-critic-ins'], ['++}', MARK]])],
    ['in the deletion', FIVE.indexOf('d'), showing([3, 6], [['{--', MARK], ['d', 'cm-critic-del'], ['--}', MARK]])],
    ['in the substitution', FIVE.indexOf('g'), showing([6, 11], [['{~~', MARK], ['f', 'cm-critic-old'], ['~>', MARK], ['g', 'cm-critic-new'], ['~~}', MARK]])],
    ['in the commented highlight', FIVE.indexOf('i'), showing([11, 15], [['{==', MARK], ['i', 'cm-critic-highlight#comment-1'], ['==}', MARK], POINT_1])],
    ['right after the comment', FIVE.indexOf('<<}') + 3, showing([11, 15], [['{==', MARK], ['i', 'cm-critic-highlight#comment-1'], ['==}', MARK], POINT_1])],
    ['at the point comment', FIVE.indexOf('{>>l'), HIDDEN],
  ])('U10: the caret %s shows that span only', (_where, at, expected) => {
    view = openSpec(`${FIVE}\n\nnext|`);
    view.dispatch({ selection: { anchor: at as number } });
    expect(table(view)).toEqual(expected);
  });

  it('U10: a selection over the whole line shows every span; comment text never shows', () => {
    view = openSpec(`${FIVE}\n\nnext|`);
    view.dispatch({ selection: { anchor: 0, head: FIVE.length } });
    expect(table(view).filter(([, tag]) => tag === 'hide')).toEqual([]);
    expect(table(view).filter(([, tag]) => tag === 'cm-critic-comment')).toEqual([]);
    expect(table(view).filter(([, tag]) => tag.startsWith('widget'))).toEqual([POINT_1, ['{>>l<<}', 'widget.cm-critic-point#comment-2']]);
  });

  it('on the active line in never mode: hidden exactly as elsewhere', () => {
    view = openSpec(`|${FIVE}\n\nnext`, 'never');
    expect(table(view)).toEqual(HIDDEN);
    view.destroy();
    view = openSpec(`${FIVE}\n\nnext|`, 'never');
    expect(table(view)).toEqual(HIDDEN);
  });

  it('the caret moving onto a span reveals it, and off it hides it again', () => {
    view = openSpec(`${FIVE}\n\nnext|`);
    view.dispatch({ selection: { anchor: 5 } });
    expect(table(view).slice(0, 3)).toEqual([['{++', MARK], ['b', 'cm-critic-ins'], ['++}', MARK]]);
    view.dispatch({ selection: { anchor: view.state.doc.length } });
    expect(table(view)).toEqual(HIDDEN);
  });

  it('a span across a soft line break: touched, both its marks show', () => {
    view = openSpec('x {++a\nb++} y\n\nz|');
    expect(table(view)).toEqual([
      ['{++', 'hide'],
      ['a\nb', 'cm-critic-ins'],
      ['++}', 'hide'],
    ]);
    view.dispatch({ selection: { anchor: 1 } });
    expect(table(view)).toEqual([
      ['{++', MARK],
      ['a\nb', 'cm-critic-ins'],
      ['++}', MARK],
    ]);
  });

  it('a comment across lines shows (a plugin never hides a line break)', () => {
    view = openSpec('x {==a==}{>>b\nc<<} y\n\nz|');
    expect(table(view)).toEqual([
      ['{==', 'hide'],
      ['a', 'cm-critic-highlight#comment-1'],
      ['==}', 'hide'],
      ['{>>', 'hide'],
      ['b\nc', 'cm-critic-comment'],
      ['<<}', 'hide'],
    ]);
  });

  it('comments are numbered in document order; a plain highlight has no note id', () => {
    view = openSpec('{>>p<<} {==plain==} {==x==}{>>q<<}\n\nz|');
    expect(table(view)).toEqual([
      ['{>>p<<}', 'widget.cm-critic-point#comment-1'],
      ['{==', 'hide'],
      ['plain', 'cm-critic-highlight'],
      ['==}', 'hide'],
      ['{==', 'hide'],
      ['x', 'cm-critic-highlight#comment-2'],
      ['==}', 'hide'],
      ['{>>q<<}', 'hide'],
    ]);
  });

  it('nothing in code, and the editor shows the classes in the page', () => {
    view = openSpec('`{++x++}` and\n\n```\n{--y--}\n```\n\n{==w==}{>>c<<}\n\nz|');
    expect(table(view).map((r) => r[0])).toEqual(['{==', 'w', '==}', '{>>c<<}']);
    const hl = view.contentDOM.querySelector('.cm-critic-highlight[data-note-id="comment-1"]');
    expect(hl?.textContent).toBe('w');
    expect(view.contentDOM.textContent).not.toContain('{>>');
  });

  it('a point comment widget is a labelled anchor', () => {
    view = openSpec('a {>>note<<} b\n\nz|');
    const point = view.contentDOM.querySelector('.cm-critic-point') as HTMLElement;
    expect(point.dataset.noteId).toBe('comment-1');
    expect(point.getAttribute('aria-label')).toBe('Commented text');
  });

  it('an empty insertion, highlight and comment: no empty marks, marks still hidden', () => {
    view = openSpec('a {++++} {====}{>><<} b\n\nz|');
    expect(table(view)).toEqual([
      ['{++', 'hide'],
      ['++}', 'hide'],
      ['{==', 'hide'],
      ['==}', 'hide'],
      ['{>><<}', 'hide'],
    ]);
  });
});

describe('rebuilds (DoD #4)', () => {
  for (const mode of ['active-line', 'never'] as const) {
    it(`on a selection change only when the active lines change (${mode})`, () => {
      const v = (view = openSpec('a {++bc++} d {--ef--} g\n\nh {==ij==}{>>k<<} l', mode));
      v.dispatch({ selection: { anchor: 1 } });
      const before = v.plugin(criticDecorations)!.decorations;
      v.dispatch({ selection: { anchor: 7 } });
      expect(v.plugin(criticDecorations)!.decorations).toBe(before);
      v.dispatch({ selection: { anchor: 2, head: 9 } });
      expect(v.plugin(criticDecorations)!.decorations).toBe(before);
      v.dispatch({ selection: { anchor: v.state.doc.line(3).from + 1 } });
      expect(v.plugin(criticDecorations)!.decorations).not.toBe(before);
    });
  }
});

describe('never mode: the caret at a comment is outside its marks (critic.ts › commentCaret)', () => {
  function at(spec: string, mode: 'never' | 'active-line' = 'never'): EditorView {
    const { doc, anchor, head } = parseSpec(spec);
    const v = (view = openSpec(`${doc}\n\nz|`, mode));
    v.dispatch({ selection: EditorSelection.single(anchor, head), userEvent: 'select' });
    return v;
  }
  const type = (v: EditorView, text: string) => v.dispatch(v.state.update(v.state.replaceSelection(text), { userEvent: 'input.type' }));
  const tail = '\n\nz';
  const show = (v: EditorView) => showSpec(v.state).replace(/\n\nz$/, '');
  const spans = (doc: string) => scanDialect(doc).critic.map((s) => `${s.kind}:${doc.slice(s.from, s.to)}`);

  const PLACES: [string, string, string][] = [
    ['between `==}` and `{>>` at a line end (End, a click past the end): after `<<}`', 'six {==hl==}|{>>c<<}', 'six {==hl==}{>>c<<}|'],
    ['inside a hidden comment: after `<<}`', 'six {==hl==}{>>c|<<}', 'six {==hl==}{>>c<<}|'],
    ['inside the closing `==}`: after `<<}`', 'six {==hl=|=}{>>c<<}', 'six {==hl==}{>>c<<}|'],
    ['the highlighted text’s end at a line end: only the outside stop', 'six {==hl|==}{>>c<<}', 'six {==hl==}{>>c<<}|'],
    ['an empty highlight at a line end', 'six {==|==}{>>c<<}', 'six {====}{>>c<<}|'],
    ['between `==}` and `{>>` mid-line: after `<<}`', 'a {==b==}|{>>c<<} d', 'a {==b==}{>>c<<}| d'],
    ['the highlighted text’s end mid-line stays (M6a #5’s inside stop)', 'a {==b|==}{>>c<<} d', 'a {==b|==}{>>c<<} d'],
    ['the highlighted text stays', 'six {==h|l==}{>>c<<}', 'six {==h|l==}{>>c<<}'],
    ['inside a point comment: after it', 'a {>|>c<<} d', 'a {>>c<<}| d'],
    ['a point comment’s start is a stop', 'a |{>>c<<} d', 'a |{>>c<<} d'],
    ['a point comment ending a line: its start is a stop', 'five |{>>p<<}', 'five |{>>p<<}'],
    ['a plain highlight’s end at a line end stays (a highlight is not a comment)', 'seven {==plain|==}', 'seven {==plain|==}'],
    ['an insertion’s end at a line end stays (M5a’s inside stop)', 'one {++ab|++}', 'one {++ab|++}'],
    ['a selection ending inside a hidden comment ends after it', 'a ⟦b {==hl==}{>>c⟧<<} d', 'a ⟦b {==hl==}{>>c<<}⟧ d'],
    ['a comment across a soft line break shows its text: left alone', 'x {==a==}{>>b|\nc<<} y', 'x {==a==}{>>b|\nc<<} y'],
  ];
  for (const [name, put, want] of PLACES) {
    it(name, () => {
      const v = at(put);
      expect(show(v)).toBe(want);
      expect(v.state.sliceDoc().endsWith(tail)).toBe(true);
    });
  }

  it('active-line mode is unchanged: the caret may stand anywhere on the shown marks', () => {
    for (const put of ['six {==hl==}|{>>c<<}', 'six {==hl==}{>>c|<<}', 'six {==hl|==}{>>c<<}']) {
      const v = at(put, 'active-line');
      expect(show(v)).toBe(put);
      v.destroy();
      view = null;
    }
  });

  const STEPS: [string, string, (v: EditorView) => void, string][] = [
    ['End then Space on a line ending in a comment types after the comment', 'six {==h|l==}{>>c<<}', (v) => (cmd.end(v), type(v, ' ')), 'six {==hl==}{>>c<<} |'],
    ['ArrowRight to the line end then Space types after the comment', 'six {==h|l==}{>>c<<}', (v) => (cmd.right(v), type(v, ' ')), 'six {==hl==}{>>c<<} |'],
    ['ArrowRight at the line end goes on to the next line, never into the comment', 'six {==hl==}{>>c<<}|', (v) => cmd.right(v), 'six {==hl==}{>>c<<}\n\n|z'],
    ['Backspace at the line end deletes the highlight’s last letter, the marks skipped', 'six {==hl==}{>>c<<}|', (v) => cmd.backspace(v), 'six {==h==}{>>c<<}|'],
    ['Backspace emptying the highlight leaves the point comment, the caret after it', 'six {==h==}{>>c<<}|', (v) => cmd.backspace(v), 'six {>>c<<}|'],
    ['Delete before the last letter: the caret goes after the comment', 'six {==h|l==}{>>c<<}', (v) => cmd.delete(v), 'six {==h==}{>>c<<}|'],
    ['typing after a comment mid-line goes after its `<<}`', 'a {==b==}{>>c<<}| d', (v) => type(v, ','), 'a {==b==}{>>c<<},| d'],
    ['Backspace after a comment mid-line deletes the highlight’s last letter', 'a {==bc==}{>>c<<}| d', (v) => cmd.backspace(v), 'a {==b==}{>>c<<}| d'],
  ];
  for (const [name, before, keys, after] of STEPS) {
    it(name, () => {
      const v = at(before);
      const doc = v.state.sliceDoc();
      const count = spans(doc).filter((s) => s.startsWith('comment')).length;
      keys(v);
      expect(show(v)).toBe(after);
      expect(spans(v.state.sliceDoc()).filter((s) => s.startsWith('comment')).length).toBe(count);
      if (v.state.sliceDoc() !== doc) {
        undo(v);
        expect(v.state.sliceDoc()).toBe(doc);
      }
    });
  }
});
