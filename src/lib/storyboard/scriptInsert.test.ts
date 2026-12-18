import { afterEach, describe, expect, it } from 'vitest';
import { history, undo } from '@codemirror/commands';
import { EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { makeView } from '../test/dom';
import { parseStoryboard } from './index';
import { buildScriptInsertPageSpec, buildScriptInsertPanelSpec, waitForCompositionEnd } from './scriptInsert';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

describe('mobile Script quick-insert helpers', () => {
  it('inserts a new Page with caret on the blank line under ### Panel and supports single-step Undo', () => {
    const initial = '## Page — One\n\n### Panel\nSORA: Hello.\n';
    view = makeView(EditorState.create({ doc: initial, extensions: [history()] }));
    const spec = buildScriptInsertPageSpec(view.state, 0);
    expect(spec).not.toBeNull();
    view.dispatch(spec!);

    const text = view.state.sliceDoc();
    const parsed = parseStoryboard(text);
    expect(parsed.blocks).toHaveLength(2);
    const caret = view.state.selection.main.head;
    expect(text.slice(0, caret).endsWith('### Panel\n')).toBe(true);

    undo(view);
    expect(view.state.sliceDoc()).toBe(initial);
  });

  it('inserts a first Page into an empty chapter', () => {
    const state = EditorState.create({ doc: '' });
    const spec = buildScriptInsertPageSpec(state, null);
    expect(spec).not.toBeNull();
    const next = state.update(spec!).state;
    expect(parseStoryboard(next.sliceDoc()).blocks).toHaveLength(1);
    expect(next.sliceDoc().slice(0, next.selection.main.head).endsWith('### Panel\n')).toBe(true);
  });

  it('inserts a new Panel with trailing newline at EOF and supports single-step Undo', () => {
    const initial = '## Page — One\n\n### Panel\nSORA: First.';
    view = makeView(EditorState.create({ doc: initial, extensions: [history()] }));
    const preState = view.state;
    const spec = buildScriptInsertPanelSpec(preState, 0);
    expect(spec).not.toBeNull();
    const changeSet = preState.changes(spec!.changes);
    let touchedFrom = preState.doc.length;
    changeSet.iterChangedRanges((fromA) => {
      if (fromA < touchedFrom) touchedFrom = fromA;
    });
    expect(touchedFrom).toBeGreaterThan(0);
    view.dispatch(spec!);

    const text = view.state.sliceDoc();
    expect(parseStoryboard(text).blocks[0].panels).toHaveLength(2);
    const caret = view.state.selection.main.head;
    expect(text.slice(0, caret).endsWith('### Panel\n')).toBe(true);

    undo(view);
    expect(view.state.sliceDoc()).toBe(initial);
  });

  it('refuses Panel insertion on a Blank block', () => {
    const state = EditorState.create({ doc: '## Blank\n' });
    expect(buildScriptInsertPanelSpec(state, 0)).toBeNull();
  });

  it('detects and rejects insertions swallowed by an unclosed code fence', () => {
    const fenced = '## Page — One\n\n### Panel\n~~~\nunclosed fence';
    const state = EditorState.create({ doc: fenced });
    let swallowedPage = false;
    expect(buildScriptInsertPageSpec(state, 0, () => (swallowedPage = true))).toBeNull();
    expect(swallowedPage).toBe(true);

    let swallowedPanel = false;
    expect(buildScriptInsertPanelSpec(state, 0, () => (swallowedPanel = true))).toBeNull();
    expect(swallowedPanel).toBe(true);
  });

  it('blocks insertion on conflict markers, unterminated HTML comments, and CriticMarkup boundaries', () => {
    const conflict = EditorState.create({ doc: '<<<<<<< a\n## Page\n=======\n## Page\n>>>>>>> b\n' });
    expect(buildScriptInsertPageSpec(conflict, 0)).toBeNull();

    const comment = EditorState.create({ doc: '## Page\n\n### Panel\n<!-- open\n' });
    expect(buildScriptInsertPanelSpec(comment, 0)).toBeNull();

    const critic = EditorState.create({ doc: '## Page\n\n### Panel\n{++open\n\n## Page\n\n### Panel\nclose++}\n' });
    expect(buildScriptInsertPanelSpec(critic, 0)).toBeNull();
  });

  it('waits cleanly for compositionend when view.composing is active', async () => {
    view = makeView(EditorState.create({ doc: '## Page\n' }));
    Object.defineProperty(view, 'composing', { value: true, configurable: true });
    let resolved = false;
    const p = waitForCompositionEnd(view).then(() => {
      resolved = true;
    });
    view.contentDOM.dispatchEvent(new Event('compositionend'));
    await p;
    expect(resolved).toBe(true);
  });
});
