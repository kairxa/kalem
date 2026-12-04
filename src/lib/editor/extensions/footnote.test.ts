import { afterEach, describe, expect, it } from 'vitest';
import type { EditorView } from '@codemirror/view';
import { openSpec } from '../../test/spec';
import { footnoteDecorations } from './footnote';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

function table(v: EditorView): [string, string][] {
  const out: [number, number, string, string][] = [];
  v.plugin(footnoteDecorations)!.decorations.between(0, v.state.doc.length, (from, to, deco) => {
    const spec = deco.spec;
    let tag: string;
    if (spec.widget) {
      const el = spec.widget.toDOM() as HTMLElement;
      tag = `${el.tagName.toLowerCase()}.${el.className}=${el.textContent}`;
    } else if (from === to) tag = `line.${spec.class}`;
    else tag = spec.class;
    out.push([from, to, v.state.sliceDoc(from, to), tag]);
  });
  return out.sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(([, , text, tag]) => [text, tag]);
}

const DOC = 'A[^1] b[^x] c[^1].\n\n[^1]: Note one.\nmore\n\nlast';

describe('the footnote layer (DoD #4)', () => {
  it('off the active line: defined references raised, a dangling one marked, the definition numbered', () => {
    view = openSpec(`${DOC}|`);
    expect(table(view)).toEqual([
      ['[^1]', 'sup.cm-footnote-ref=1'],
      ['[^x]', 'cm-footnote-dangling'],
      ['[^1]', 'sup.cm-footnote-ref=1'],
      ['', 'line.cm-footnote-def'],
      ['[^1]: ', 'span.cm-footnote-num=1'],
      ['', 'line.cm-footnote-def'],
    ]);
    expect(view.state.sliceDoc()).toBe(DOC);
  });

  it('active-line mode: a reference the caret touches shows as source, the others stay raised (U10)', () => {
    view = openSpec(`|${DOC}`);
    expect(table(view).slice(0, 3)).toEqual([
      ['[^1]', 'cm-footnote-src'],
      ['[^x]', 'cm-footnote-dangling'],
      ['[^1]', 'sup.cm-footnote-ref=1'],
    ]);
    view.dispatch({ selection: { anchor: DOC.indexOf('.') } });
    expect(table(view).slice(0, 3)).toEqual([
      ['[^1]', 'sup.cm-footnote-ref=1'],
      ['[^x]', 'cm-footnote-dangling'],
      ['[^1]', 'cm-footnote-src'],
    ]);
  });

  it('on a definition line in active-line mode: its `[^1]: ` shows as a mark', () => {
    view = openSpec(DOC.replace('Note one', 'Note| one'));
    expect(table(view).slice(3, 5)).toEqual([
      ['', 'line.cm-footnote-def'],
      ['[^1]: ', 'cm-footnote-mark cm-md-mark'],
    ]);
  });

  it('never mode: the active line hides too', () => {
    view = openSpec(`|${DOC}`, 'never');
    expect(table(view)[0]).toEqual(['[^1]', 'sup.cm-footnote-ref=1']);
    view.destroy();
    view = openSpec(DOC.replace('Note one', 'Note| one'), 'never');
    expect(table(view)[4]).toEqual(['[^1]: ', 'span.cm-footnote-num=1']);
  });

  it('numbers follow the first reference, never the labels', () => {
    view = openSpec('A[^b] B[^a] C[^b]\n\n[^a]: x\n\n[^b]: y\n\nz|');
    const sups = [...view.contentDOM.querySelectorAll('sup.cm-footnote-ref')] as HTMLElement[];
    expect(sups.map((s) => [s.dataset.label, s.dataset.number, s.textContent])).toEqual([
      ['b', '1', '1'],
      ['a', '2', '2'],
      ['b', '1', '1'],
    ]);
    expect([...view.contentDOM.querySelectorAll('.cm-footnote-num')].map((n) => n.textContent)).toEqual(['2', '1']);
  });

  it('the superscript is an anchor: data-note-id and an accessible name', () => {
    view = openSpec('Eighty-nine[^1].\n\n[^1]: Check.\n\nz|');
    const sup = view.contentDOM.querySelector('sup.cm-footnote-ref') as HTMLElement;
    expect(sup.dataset.noteId).toBe('footnote-1');
    expect(sup.getAttribute('aria-label')).toBe('Footnote 1');
    expect(view.contentDOM.querySelectorAll('.cm-line.cm-footnote-def').length).toBe(1);
  });

  it('nothing in code or inside a comment', () => {
    view = openSpec('`[^1]` {>>see [^1]<<} a[^1]\n\n[^1]: n\n\nz|');
    expect(table(view).filter(([, tag]) => tag.startsWith('sup')).length).toBe(1);
  });
});

describe('rebuilds (DoD #4)', () => {
  for (const mode of ['active-line', 'never'] as const) {
    it(`on a selection change only when what it reveals changes (${mode}, U10)`, () => {
      const v = (view = openSpec('a[^1] bcd efg\n\nh[^1] ij\n\n[^1]: note', mode));
      v.dispatch({ selection: { anchor: 8 } });
      const before = v.plugin(footnoteDecorations)!.decorations;
      v.dispatch({ selection: { anchor: 10 } });
      expect(v.plugin(footnoteDecorations)!.decorations).toBe(before);
      v.dispatch({ selection: { anchor: 2, head: 9 } });
      if (mode === 'never') expect(v.plugin(footnoteDecorations)!.decorations).toBe(before);
      else expect(v.plugin(footnoteDecorations)!.decorations).not.toBe(before);
      const on = v.plugin(footnoteDecorations)!.decorations;
      v.dispatch({ selection: { anchor: v.state.doc.line(3).from + 1 } });
      expect(v.plugin(footnoteDecorations)!.decorations).not.toBe(on);
    });
  }
});
