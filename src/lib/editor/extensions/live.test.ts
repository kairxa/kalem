import { afterEach, describe, expect, it } from 'vitest';
import { EditorSelection, EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { LanguageSupport, forceParsing } from '@codemirror/language';
import { makeView } from '../../test/dom';
import { setLocale } from '../../i18n';
import { markdownHighlight } from './highlight';
import { activeLines, buildLive, liveStyling, marksMode } from './live';
import { marksFor } from './marks';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
  setLocale('en');
});

const LINES = [
  '# Lanterns #',
  '',
  'Setext title',
  '===',
  '',
  'Some *em* and _soft_ and **strong** and ~~gone~~ words.',
  'Code `x = 1` and [the map](https://example.com "Map") and <https://kalem.app>.',
  '',
  '> A quote with **bold**',
  '> > nested',
  '',
  '- one',
  '* two',
  '',
  '1. first',
  '',
  '* * *',
  '',
  '***',
  '',
  '---',
  '',
  'Sub',
  '---',
  '',
  'The end.',
];
const DOC = LINES.join('\n');
const lineStart = (n: number) => LINES.slice(0, n - 1).reduce((sum, l) => sum + l.length + 1, 0);
const lastLine = LINES.length;

function open(doc: string, selection?: EditorSelection, never = false) {
  view = makeView(
    EditorState.create({
      doc,
      selection,
      extensions: [
        new LanguageSupport(markdownLanguage),
        markdownHighlight,
        liveStyling,
        EditorState.allowMultipleSelections.of(true),
        never ? marksMode.of('never') : [],
      ],
    }),
  );
  forceParsing(view, doc.length, 5000);
  return view;
}

function hidden(v: EditorView): [number, string, string][] {
  const out: [number, string, string][] = [];
  v.plugin(liveStyling)!.decorations.between(0, v.state.doc.length, (from, to, deco) => {
    const kind = deco.spec.live as string | undefined;
    if (kind) out.push([v.state.doc.lineAt(from).number, v.state.sliceDoc(from, to), kind]);
  });
  return out;
}

function addresses(v: EditorView): [string, string][] {
  const out: [string, string][] = [];
  v.plugin(liveStyling)!.decorations.between(0, v.state.doc.length, (from, to, deco) => {
    const w = deco.spec.widget as { address?: string } | undefined;
    if (w?.address !== undefined) out.push([v.state.sliceDoc(from, to), w.address]);
  });
  return out;
}

function lineClasses(v: EditorView): number[] {
  const out: number[] = [];
  v.plugin(liveStyling)!.decorations.between(0, v.state.doc.length, (from, _to, deco) => {
    if (deco.spec.class === 'cm-md-bq') out.push(v.state.doc.lineAt(from).number);
  });
  return out;
}

const caretOn = (n: number) => EditorSelection.single(lineStart(n) + 1 > DOC.length ? DOC.length : lineStart(n));

const ALL: [number, string, string][] = [
  [1, '# ', 'hide'],
  [1, ' #', 'hide'],
  [4, '===', 'hide'],
  [6, '*', 'hide'],
  [6, '*', 'hide'],
  [6, '_', 'hide'],
  [6, '_', 'hide'],
  [6, '**', 'hide'],
  [6, '**', 'hide'],
  [6, '~~', 'hide'],
  [6, '~~', 'hide'],
  [7, '`', 'hide'],
  [7, '`', 'hide'],
  [7, '[', 'hide'],
  [7, '](https://example.com "Map")', 'hide'],
  [7, '<', 'hide'],
  [7, '>', 'hide'],
  [9, '> ', 'hide'],
  [9, '**', 'hide'],
  [9, '**', 'hide'],
  [10, '> ', 'hide'],
  [10, '> ', 'hide'],
  [12, '-', 'bullet'],
  [13, '*', 'bullet'],
  [17, '* * *', 'break'],
  [19, '***', 'break'],
  [21, '---', 'break'],
  [24, '---', 'hide'],
];

describe('live styling', () => {
  it('hides every construct’s markup off the caret line', () => {
    const v = open(DOC, caretOn(lastLine));
    expect(hidden(v)).toEqual(ALL);
    expect(lineClasses(v)).toEqual([9, 10]);
    expect(hidden(v).some(([line]) => line === 15)).toBe(false);
  });

  it.each([1, 3, 4, 10, 12, 13, 17, 19, 21, 23, 24])('shows the line’s own markup on line %i when the caret is there', (n) => {
    const v = open(DOC, caretOn(n));
    const lines = n === 3 || n === 4 ? [3, 4] : n === 23 || n === 24 ? [23, 24] : [n];
    expect(hidden(v)).toEqual(ALL.filter(([line]) => !lines.includes(line)));
  });

  it('U10: a caret on a line shows its own marks, not its inline constructs’ (the quote’s > but not **)', () => {
    const v = open(DOC, caretOn(9));
    expect(hidden(v)).toEqual(ALL.filter((h) => !(h[0] === 9 && h[1] === '> ')));
    const plain = open(DOC, caretOn(6));
    expect(hidden(plain)).toEqual(ALL);
  });

  it.each([
    [4, true],
    [5, true],
    [7, true],
    [9, true],
    [10, true],
    [3, false],
    [11, false],
  ])('U10: the caret at %i on line 6 shows *em*’s marks: %s (touching it, widened by one)', (at, shows) => {
    const v = open(DOC, EditorSelection.single(lineStart(6) + at));
    const line6 = hidden(v).filter(([line]) => line === 6);
    expect(line6).toHaveLength(shows ? 6 : 8);
    if (shows) expect(line6.map(([, text]) => text)).toEqual(['_', '_', '**', '**', '~~', '~~']);
  });

  it('U10: the widening never crosses a line break (a caret at the next line’s start)', () => {
    const v = open(DOC, caretOn(10));
    expect(hidden(v).filter(([line]) => line === 9)).toEqual([
      [9, '> ', 'hide'],
      [9, '**', 'hide'],
      [9, '**', 'hide'],
    ]);
  });

  it('U10: nor in a CRLF doc (review fix: a CRLF sliceDoc over a break is "\\r\\n")', () => {
    const crlf = 'a *x*\r\n**y** b';
    view = makeView(
      EditorState.create({ doc: crlf, selection: EditorSelection.single(6), extensions: [new LanguageSupport(markdownLanguage), liveStyling, EditorState.lineSeparator.of('\r\n')] }),
    );
    forceParsing(view, crlf.length, 5000);
    expect(hidden(view).map(([line, text]) => `${line}:${text}`)).toEqual(['1:*', '1:*']);
  });

  it('U10: a selection over several constructs shows each of them', () => {
    const v = open(DOC, EditorSelection.single(lineStart(6) + 6, lineStart(6) + 30));
    expect(hidden(v).filter(([line]) => line === 6).map(([, text]) => text)).toEqual(['~~', '~~']);
  });

  it('U10: a link shows its marks when touched, its address as (…) until the caret is at it', () => {
    const text = LINES[6];
    const inText = open(DOC, EditorSelection.single(lineStart(7) + text.indexOf('the map') + 2));
    expect(hidden(inText).filter(([line]) => line === 7).map(([, t]) => t)).toEqual(['`', '`', '<', '>']);
    expect(addresses(inText)).toEqual([['(https://example.com "Map")', 'https://example.com "Map"']]);
    const inAddr = open(DOC, EditorSelection.single(lineStart(7) + text.indexOf('example')));
    expect(addresses(inAddr)).toEqual([]);
    expect(hidden(inAddr).filter(([line]) => line === 7).map(([, t]) => t)).toEqual(['`', '`', '<', '>']);
    const atEdge = open(DOC, EditorSelection.single(lineStart(7) + text.indexOf('](') + 1));
    expect(addresses(atEdge)).toEqual([]);
  });

  it('U10: an image keeps its source, the address folded until the caret is at it; never mode leaves it', () => {
    const doc = 'A ![map](assets/map.png) inline.\n\nend';
    const away = open(doc, EditorSelection.single(doc.length));
    expect(addresses(away)).toEqual([['(assets/map.png)', 'assets/map.png']]);
    expect(hidden(away)).toEqual([]);
    const at = open(doc, EditorSelection.single(doc.indexOf('assets') + 2));
    expect(addresses(at)).toEqual([]);
    const never = open(doc, EditorSelection.single(doc.length), true);
    expect(addresses(never)).toEqual([]);
  });

  it('a caret at the very end of a line still counts as on it', () => {
    const v = open(DOC, EditorSelection.single(lineStart(1) + LINES[0].length));
    expect(hidden(v).some(([line]) => line === 1)).toBe(false);
    const end7 = open(DOC, EditorSelection.single(lineStart(7) + LINES[6].length));
    expect(hidden(end7).filter(([line]) => line === 7).map(([, t]) => t)).toEqual(['`', '`', '[', '](https://example.com "Map")']);
  });

  it('every line touched by any selection range shows its own markup (multi-cursor, multi-line)', () => {
    const sel = EditorSelection.create([
      EditorSelection.range(lineStart(1) + 2, lineStart(4) + 1),
      EditorSelection.cursor(lineStart(12)),
      EditorSelection.cursor(lineStart(17) + 2),
    ]);
    const v = open(DOC, sel);
    expect(activeLines(v.state)).toEqual([
      [1, 4],
      [12, 12],
      [17, 17],
    ]);
    expect(hidden(v)).toEqual(ALL.filter(([line]) => ![1, 3, 4, 12, 17].includes(line)));
  });

  it('rebuilds on a selection change only when what it reveals changes (U10)', () => {
    const v = open(DOC, caretOn(6));
    const before = v.plugin(liveStyling)!.decorations;
    v.dispatch({ selection: { anchor: lineStart(6) + 2 } });
    expect(v.plugin(liveStyling)!.decorations).toBe(before);
    v.dispatch({ selection: { anchor: lineStart(6) + 6 } });
    const onEm = v.plugin(liveStyling)!.decorations;
    expect(onEm).not.toBe(before);
    expect(hidden(v).filter(([line]) => line === 6)).toHaveLength(6);
    v.dispatch({ selection: { anchor: lineStart(6) + 7 } });
    expect(v.plugin(liveStyling)!.decorations).toBe(onEm);
    v.dispatch({ selection: { anchor: lineStart(7) + 3 } });
    expect(hidden(v).filter(([line]) => line === 6)).toHaveLength(8);
  });

  it('typing **x** on a new line and moving away hides the marks; the doc never changes', () => {
    const v = open(DOC, caretOn(lastLine));
    const end = v.state.doc.length;
    v.dispatch({ changes: { from: end, insert: '\n**x**' }, selection: { anchor: end + 6 } });
    expect(hidden(v).filter(([line]) => line === lastLine + 1)).toEqual([]);
    v.dispatch({ selection: { anchor: 0 } });
    expect(hidden(v).filter(([line]) => line === lastLine + 1)).toEqual([
      [lastLine + 1, '**', 'hide'],
      [lastLine + 1, '**', 'hide'],
    ]);
    expect(v.state.sliceDoc()).toBe(`${DOC}\n**x**`);
  });

  it('never changes the doc string (CRLF included)', () => {
    const crlf = DOC.replace(/\n/g, '\r\n');
    view = makeView(
      EditorState.create({
        doc: crlf,
        extensions: [new LanguageSupport(markdownLanguage), liveStyling, EditorState.lineSeparator.of('\r\n')],
      }),
    );
    expect(view.state.sliceDoc()).toBe(crlf);
    expect(buildLive(view).size).toBeGreaterThan(0);
    expect(view.state.sliceDoc()).toBe(crlf);
  });

  it('the scene break widget has an accessible name from i18n', () => {
    setLocale('id');
    const v = open(DOC, caretOn(lastLine));
    let label = '';
    v.plugin(liveStyling)!.decorations.between(0, v.state.doc.length, (_f, _t, deco) => {
      if (deco.spec.live === 'break') label = (deco.spec.widget.toDOM() as HTMLElement).getAttribute('aria-label')!;
    });
    expect(label).toBe('Pemisah adegan');
  });

  it('keeps link markup that spans a line break as source (a plugin may not hide one)', () => {
    const v = open('[map](https://x.y\n"Title")\n\nend', EditorSelection.single(28));
    expect(hidden(v)).toEqual([[1, '[', 'hide']]);
  });

  it('hides a hard break’s backslash unless the caret is at it, and shows it (cm-md-mark) there (P1 #3, U10)', () => {
    const doc = 'line one\\\nline two  \nthree\n\nThe end.';
    const off = open(doc, EditorSelection.single(doc.length));
    expect(hidden(off)).toEqual([[1, '\\', 'hide']]);
    off.destroy();
    const sameLine = open(doc, EditorSelection.single(3));
    expect(hidden(sameLine)).toEqual([[1, '\\', 'hide']]);
    sameLine.destroy();
    const below = open(doc, EditorSelection.single(10));
    expect(hidden(below)).toEqual([[1, '\\', 'hide']]);
    below.destroy();
    const on = open(doc, EditorSelection.single(9));
    expect(hidden(on)).toEqual([]);
    const marks: string[] = [];
    on.plugin(markdownHighlight)!.decorations.between(0, doc.length, (from, to, deco) => {
      if (deco.spec.class === 'cm-md-mark') marks.push(on.state.sliceDoc(from, to));
    });
    expect(marks).toEqual(['\\']);
  });

  it('leaves images (but the folded address) and fenced code alone', () => {
    const v = open('![alt](a.png)\n\n```\n**not bold**\n```\n\nend', EditorSelection.single(40));
    expect(hidden(v)).toEqual([]);
    expect(addresses(v)).toEqual([['(a.png)', 'a.png']]);
  });
});

describe('active lines', () => {
  it('marks the lines being edited .cm-activeLine (and only those)', () => {
    const v = open(DOC, EditorSelection.create([EditorSelection.range(lineStart(6), lineStart(7) + 2), EditorSelection.cursor(lineStart(12))]));
    const active: number[] = [];
    v.plugin(liveStyling)!.decorations.between(0, v.state.doc.length, (from, _to, deco) => {
      if (deco.spec.class === 'cm-activeLine') active.push(v.state.doc.lineAt(from).number);
    });
    expect(active).toEqual([6, 7, 12]);
  });
});

describe('never show marks (M5a #4)', () => {
  it.each([1, 3, 4, 6, 7, 9, 10, 12, 13, 17, 19, 21, 23, 24, lastLine])('hides line %i’s markup with the caret on it, as everywhere else', (n) => {
    const v = open(DOC, caretOn(n), true);
    expect(hidden(v)).toEqual(ALL);
    expect(v.state.sliceDoc()).toBe(DOC);
  });

  it('a multi-line, multi-range selection reveals nothing either', () => {
    const sel = EditorSelection.create([EditorSelection.range(lineStart(1) + 2, lineStart(9) + 1), EditorSelection.cursor(lineStart(12))]);
    const v = open(DOC, sel, true);
    expect(hidden(v)).toEqual(ALL);
  });

  it('switching the compartment live hides and shows the active line’s markup', async () => {
    const { Compartment } = await import('@codemirror/state');
    const marks = new Compartment();
    view = makeView(
      EditorState.create({
        doc: DOC,
        selection: caretOn(6),
        extensions: [new LanguageSupport(markdownLanguage), markdownHighlight, liveStyling, marks.of(marksFor['active-line'])],
      }),
    );
    forceParsing(view, DOC.length, 5000);
    view.dispatch({ selection: { anchor: lineStart(6) + 6 } });
    expect(hidden(view).filter(([line]) => line === 6)).toHaveLength(6);
    view.dispatch({ effects: marks.reconfigure(marksFor.never) });
    expect(hidden(view)).toEqual(ALL);
    expect(view.dom.dataset.marks).toBe('never');
    view.dispatch({ effects: marks.reconfigure(marksFor['active-line']) });
    expect(hidden(view).filter(([line]) => line === 6)).toHaveLength(6);
    expect(view.dom.dataset.marks).toBe('active-line');
  });
});
