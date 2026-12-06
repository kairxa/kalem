import { afterEach, describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { makeView } from '../test/dom';
import { setLocale } from '../i18n';
import { liveStyling } from './extensions/live';
import { marksFor } from './extensions/marks';
import { paragraphsFor } from './extensions/paragraphs';
import {
  applyEditorMode,
  compartments,
  editorExtensions,
  editorMode,
  editorThemes,
  focusMode,
  registerView,
  setFormattingMarks,
  setParagraphStyle,
} from './setup';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
  editorMode.theme = 'dark';
  editorMode.focus = false;
  editorMode.locale = 'en';
  editorMode.paragraphs = 'book';
  editorMode.marks = 'never';
  setLocale('en');
});

describe('editor mode', () => {
  it('live styling is always on; focus and theme follow editorMode', () => {
    view = makeView(EditorState.create({ doc: 'a', extensions: editorExtensions() }));
    expect(compartments.live.get(view.state)).toBe(liveStyling);
    expect(compartments.focus.get(view.state)).toEqual([]);
    expect(compartments.theme.get(view.state)).toBe(editorThemes.dark);

    editorMode.theme = 'light';
    editorMode.focus = true;
    applyEditorMode(view);
    expect(compartments.theme.get(view.state)).toBe(editorThemes.light);
    expect(view.dom.dataset.theme).toBe('light');
    expect(compartments.focus.get(view.state)).toBe(focusMode);
    expect(view.dom.querySelectorAll('.cm-focus-dim').length).toBe(0);

    const fresh = EditorState.create({ doc: 'b', extensions: editorExtensions() });
    expect(compartments.focus.get(fresh)).toBe(focusMode);
    const before = view.state;
    applyEditorMode(view);
    expect(view.state).toBe(before);
  });

  it('a cached state swapped in is brought up to date', () => {
    const cached = EditorState.create({ doc: 'one\n\ntwo', extensions: editorExtensions() });
    view = makeView(EditorState.create({ doc: 'x', extensions: editorExtensions() }));
    editorMode.focus = true;
    view.setState(cached);
    applyEditorMode(view);
    expect(compartments.focus.get(view.state)).toBe(focusMode);
    expect(view.state.sliceDoc()).toBe('one\n\ntwo');
  });
});

describe('paragraph style (P1 #3)', () => {
  it('book by default; setParagraphStyle reaches every mounted view, and a swapped-in state on apply', () => {
    view = makeView(EditorState.create({ doc: 'One.\n\nTwo.', extensions: editorExtensions() }));
    const unregister = registerView(view);
    expect(compartments.paragraphs.get(view.state)).toBe(paragraphsFor.book);
    expect(view.dom.dataset.paragraphs).toBe('book');
    const cached = EditorState.create({ doc: 'x', extensions: editorExtensions() });

    setParagraphStyle('spaced');
    expect(editorMode.paragraphs).toBe('spaced');
    expect(view.dom.dataset.paragraphs).toBe('spaced');
    expect(view.dom.querySelectorAll('.cm-para-indent').length).toBe(0);
    expect(view.state.sliceDoc()).toBe('One.\n\nTwo.');

    expect(compartments.paragraphs.get(cached)).toBe(paragraphsFor.book);
    view.setState(cached);
    applyEditorMode(view);
    expect(view.dom.dataset.paragraphs).toBe('spaced');
    unregister();
    setParagraphStyle('book');
    expect(view.dom.dataset.paragraphs).toBe('spaced');
  });

  it('the theme draws a spaced gap under half a line, a book gap of 1 px and a 1.6em indent', () => {
    view = makeView(EditorState.create({ doc: 'One.\n\nTwo.', extensions: editorExtensions() }));
    const css = [...document.querySelectorAll('style')].map((s) => s.textContent).join('\n');
    expect(css).toMatch(/\[data-paragraphs="spaced"\] \.cm-para-gap\s*\{[^}]*height: calc\(var\(--prose-leading\) \* 0\.4em\)/);
    expect(css).toMatch(/\[data-paragraphs="book"\] \.cm-para-gap\s*\{[^}]*height: 1px/);
    expect(css).toMatch(/\[data-paragraphs="book"\] \.cm-para-gap\[data-gap="block"\]\s*\{[^}]*height: calc\(var\(--prose-leading\) \* 0\.4em\)/);
    expect(css).toMatch(/\.cm-para-indent\s*\{[^}]*text-indent: 1\.6em/);
    expect(css).toMatch(/\.cm-scroller\s*\{[^}]*font-family: var\(--prose-font, var\(--serif\)\)/);
  });
});

describe('editor strings follow the UI language live', () => {
  it('the content aria-label and the scene-break name switch without reopening the doc', () => {
    view = makeView(EditorState.create({ doc: 'One.\n\n* * *\n\nTwo.', extensions: editorExtensions() }));
    const label = () => view!.contentDOM.getAttribute('aria-label');
    const sep = () => view!.dom.querySelector('.cm-scene-break')?.getAttribute('aria-label');
    expect([label(), sep()]).toEqual(['Manuscript text', 'Scene break']);
    setLocale('id');
    editorMode.locale = 'id';
    applyEditorMode(view);
    expect(label()).not.toBe('Manuscript text');
    expect(sep()).not.toBe('Scene break');
    expect(label()).toBeTruthy();
    expect(sep()).toBeTruthy();
  });
});

describe('scroll margins', () => {
  it('focus mode keeps the caret line between 22 % and 72 % of the scroller; the desk keeps it off the meter', () => {
    view = makeView(EditorState.create({ doc: 'a', extensions: editorExtensions() }));
    const margins = () =>
      view!.state.facet(EditorView.scrollMargins).map((f) => f(view!)).filter(Boolean) as { top?: number; bottom?: number }[];
    const h = window.innerHeight;
    expect(Math.max(...margins().map((m) => m.bottom ?? 0))).toBe(Math.max(96, h * 0.12));
    editorMode.focus = true;
    applyEditorMode(view);
    expect(Math.max(...margins().map((m) => m.top ?? 0))).toBeCloseTo(h * 0.22);
    expect(Math.max(...margins().map((m) => m.bottom ?? 0))).toBeCloseTo(h * 0.28);
  });
});

describe('highlight', () => {
  it('strikes the words of ~~text~~ but not the ~~ marks (active-line shows them on the caret line)', () => {
    editorMode.marks = 'active-line';
    view = makeView(EditorState.create({ doc: 'a ~~gone~~ b', extensions: editorExtensions() }));
    view.dispatch({ selection: { anchor: 4 } });
    const struck = [...view.dom.querySelectorAll('.cm-md-strike')].map((e) => e.textContent);
    expect(struck).toEqual(['gone']);
    const marks = [...view.dom.querySelectorAll('.cm-md-mark')].map((e) => e.textContent);
    expect(marks).toEqual(['~~', '~~']);
    for (const m of view.dom.querySelectorAll('.cm-md-mark')) expect(m.closest('.cm-md-strike')).toBeNull();
  });
});

describe('formatting marks (M5a #3)', () => {
  it('never by default (#20); setFormattingMarks reaches every mounted view, and a cached state when shown', () => {
    expect(editorMode.marks).toBe('never');
    view = makeView(EditorState.create({ doc: 'x **bold** y', extensions: editorExtensions() }));
    const unregister = registerView(view);
    expect(compartments.marks.get(view.state)).toBe(marksFor.never);
    expect(view.dom.dataset.marks).toBe('never');
    const cached = EditorState.create({ doc: 'other', extensions: editorExtensions() });
    setFormattingMarks('active-line');
    expect(compartments.marks.get(view.state)).toBe(marksFor['active-line']);
    expect(view.dom.dataset.marks).toBe('active-line');
    view.setState(cached);
    applyEditorMode(view);
    expect(compartments.marks.get(view.state)).toBe(marksFor['active-line']);
    expect(view.state.sliceDoc()).toBe('other');
    expect(compartments.marks.get(EditorState.create({ extensions: editorExtensions() }))).toBe(marksFor['active-line']);
    setFormattingMarks('never');
    expect(compartments.marks.get(view.state)).toBe(marksFor.never);
    expect(view.dom.dataset.marks).toBe('never');
    unregister();
  });
});
