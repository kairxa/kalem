import { afterEach, describe, expect, it, vi } from 'vitest';
import { forceParsing } from '@codemirror/language';
import { EditorSelection, EditorState } from '@codemirror/state';
import { runScopeHandlers, type EditorView } from '@codemirror/view';
import { makeView } from '../test/dom';
import { formatHooks } from './formatKeys';
import { editorExtensions } from './setup';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
  formatHooks.link = () => false;
  formatHooks.menu = () => false;
});

function open(doc: string, from: number, to = from): EditorView {
  view = makeView(EditorState.create({ doc, selection: EditorSelection.single(from, to), extensions: editorExtensions() }));
  forceParsing(view, doc.length, 5000);
  return view;
}

function press(v: EditorView, init: KeyboardEventInit & { keyCode?: number }): boolean {
  const event = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init });
  if (init.keyCode !== undefined) Object.defineProperty(event, 'keyCode', { value: init.keyCode });
  return runScopeHandlers(v, event, 'editor');
}

function keydown(v: EditorView, init: KeyboardEventInit & { keyCode?: number }): KeyboardEvent {
  const event = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init });
  if (init.keyCode !== undefined) Object.defineProperty(event, 'keyCode', { value: init.keyCode });
  v.contentDOM.dispatchEvent(event);
  return event;
}

const CASES: [string, KeyboardEventInit & { keyCode?: number }, string][] = [
  ['Ctrl+B', { key: 'b', code: 'KeyB', ctrlKey: true, keyCode: 66 }, 'a **word** b'],
  ['Ctrl+I (not selectParentSyntax)', { key: 'i', code: 'KeyI', ctrlKey: true, keyCode: 73 }, 'a *word* b'],
  ['Ctrl+Shift+X', { key: 'X', code: 'KeyX', ctrlKey: true, shiftKey: true, keyCode: 88 }, 'a ~~word~~ b'],
  ['Ctrl+Alt+1', { key: '1', code: 'Digit1', ctrlKey: true, altKey: true, keyCode: 49 }, '# a word b'],
  ['Ctrl+Alt+2', { key: '2', code: 'Digit2', ctrlKey: true, altKey: true, keyCode: 50 }, '## a word b'],
  ['Ctrl+Alt+3', { key: '3', code: 'Digit3', ctrlKey: true, altKey: true, keyCode: 51 }, '### a word b'],
  ['Ctrl+Shift+> (key ">")', { key: '>', code: 'Period', ctrlKey: true, shiftKey: true, keyCode: 190 }, '> a word b'],
  ['Ctrl+Shift+. (a layout where Shift+. is not ">")', { key: ':', code: 'Period', ctrlKey: true, shiftKey: true, keyCode: 190 }, '> a word b'],
  ['Ctrl+Alt+M', { key: 'm', code: 'KeyM', ctrlKey: true, altKey: true, keyCode: 77 }, 'a {==word==}{>><<} b'],
  ['Ctrl+Alt+F', { key: 'f', code: 'KeyF', ctrlKey: true, altKey: true, keyCode: 70 }, 'a word[^1] b\n\n[^1]: '],
];

describe('formatting keys (DoD #2)', () => {
  for (const [name, init, after] of CASES) {
    it(`${name} formats`, () => {
      const v = open('a word b', 2, 6);
      expect(press(v, init)).toBe(true);
      expect(v.state.sliceDoc()).toBe(after);
    });

    it(`${name} is not handled while an IME composes (isComposing, keyCode 229)`, () => {
      const v = open('a word b', 2, 6);
      keydown(v, { ...init, isComposing: true });
      expect(v.state.sliceDoc()).toBe('a word b');
      keydown(v, { ...init, keyCode: 229 });
      expect(v.state.sliceDoc()).toBe('a word b');
    });
  }

  it('the same key on the content DOM formats (the full keydown path)', () => {
    const v = open('a word b', 2, 6);
    const event = keydown(v, { key: 'b', code: 'KeyB', ctrlKey: true, keyCode: 66 });
    expect(v.state.sliceDoc()).toBe('a **word** b');
    expect(event.defaultPrevented).toBe(true);
  });

  it('Ctrl+K opens the link popover; Shift+F10 and the ContextMenu key the editor menu', () => {
    const link = vi.fn(() => true);
    const menu = vi.fn(() => true);
    formatHooks.link = link;
    formatHooks.menu = menu;
    const v = open('a word b', 2, 6);
    expect(press(v, { key: 'k', code: 'KeyK', ctrlKey: true, keyCode: 75 })).toBe(true);
    expect(link).toHaveBeenCalledWith(v);
    expect(press(v, { key: 'F10', code: 'F10', shiftKey: true, keyCode: 121 })).toBe(true);
    expect(press(v, { key: 'ContextMenu', code: 'ContextMenu', keyCode: 93 })).toBe(true);
    expect(menu).toHaveBeenCalledTimes(2);
    expect(v.state.sliceDoc()).toBe('a word b');
  });

  it('Ctrl+1 is not an editor key (the view switch stays the window’s)', () => {
    const v = open('a word b', 2, 6);
    expect(press(v, { key: '1', code: 'Digit1', ctrlKey: true, keyCode: 49 })).toBe(false);
    expect(v.state.sliceDoc()).toBe('a word b');
  });
});
