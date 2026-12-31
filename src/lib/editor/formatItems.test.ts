import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render } from '@testing-library/svelte';
import { forceParsing } from '@codemirror/language';
import { EditorSelection, EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import RowMenu from '../components/binder/RowMenu.svelte';
import { makeView } from '../test/dom';
import { setLocale } from '../i18n';
import { bubbleGroups, bubbleKey, formatItems, formatMenuItems, isBubbleEntryKey, registerFormatItem } from './formatItems';
import { editorExtensions } from './setup';
import { imageDocId } from './extensions/images';
import { runComment, runFootnote } from '../components/notes/run';

let view: EditorView | null = null;
let unregister: (() => void) | null = null;
afterEach(() => {
  cleanup();
  view?.destroy();
  view = null;
  unregister?.();
  unregister = null;
});

function menuIds(testid: string): string[] {
  view = makeView(EditorState.create({ doc: '{++a word++} b', selection: EditorSelection.single(5, 9), extensions: editorExtensions() }));
  forceParsing(view, 14, 5000);
  const { container } = render(RowMenu, { props: { items: formatMenuItems(() => view), label: 'Format', testid, onclose: () => {} } });
  return [...container.querySelectorAll(`[data-testid^="${testid}-"]`)].map((el) => el.getAttribute('data-testid')!.slice(testid.length + 1));
}

const BUBBLE = ['bold', 'italic', 'heading', 'quote', 'link', 'codex', 'comment', 'footnote'];
const REVIEW = ['accept', 'reject', 'accept-all', 'reject-all'];
const SHARE = ['quote-card', 'read-aloud-from-here'];
const INSERT_EXTRA = ['furigana', 'image', 'thesaurus', 'move-to-cuttings', 'copy-to-cuttings', 'split-scene'];
const MENU = ['bold', 'italic', 'strike', 'heading', 'quote', 'link', 'create-entry', 'comment', 'footnote', ...INSERT_EXTRA, ...REVIEW, ...SHARE];

describe('the format registry', () => {
  it('the bubble, the editor menu and the Format menu list the same items in the same order', () => {
    const ids = formatItems().map((i) => i.id);
    expect(bubbleGroups().flat().map((i) => i.id)).toEqual(BUBBLE);
    expect(ids.filter((id) => id !== 'strike' && !INSERT_EXTRA.includes(id) && !REVIEW.includes(id) && !SHARE.includes(id))).toEqual(BUBBLE);
    expect(formatItems().filter((i) => i.group === 'review').map((i) => i.id)).toEqual(REVIEW);
    expect(formatItems().filter((i) => i.group === 'share').map((i) => i.id)).toEqual(SHARE);
    expect(formatItems().find((i) => i.id === 'image')).toMatchObject({ group: 'insert', label: 'image.insert', icon: 'image', bubble: false });
    expect(menuIds('editor-menu')).toEqual(MENU);
    cleanup();
    expect(menuIds('format-menu')).toEqual(MENU);
    expect(formatItems().map((i) => i.menuId ?? i.id)).toEqual(MENU);
  });

  it('toggles are checkboxes with their state; Heading offers its levels as radios with shortcuts', () => {
    view = makeView(EditorState.create({ doc: '**a word** b', selection: EditorSelection.single(4, 8), extensions: editorExtensions() }));
    forceParsing(view, 12, 5000);
    const items = formatMenuItems(() => view);
    const bold = items.find((i) => i.id === 'bold')!;
    expect(bold).toMatchObject({ checked: true, keys: 'Ctrl B', ariaKeys: 'Control+B' });
    expect(items.find((i) => i.id === 'italic')).toMatchObject({ checked: false });
    const heading = items.find((i) => i.id === 'heading')!;
    expect(heading.kind).toBe('group');
    if (heading.kind !== 'group') return;
    expect(heading.choices.map((c) => [c.id, c.checked])).toEqual([
      ['1', false],
      ['2', false],
      ['3', false],
      ['0', true],
    ]);
  });

  it('§14 #38: with `groups`, a menu leaves out the other groups (the Format menu: no extension items)', () => {
    unregister = registerFormatItem({ id: 'ext', group: 'extension', text: () => 'Ext', bubble: true, run: () => true });
    expect(formatMenuItems(() => null).some((i) => i.id === 'ext')).toBe(true);
    const items = formatMenuItems(() => null, { groups: ['format', 'insert', 'review'] });
    expect(items.some((i) => i.id === 'ext')).toBe(false);
    expect(items.filter((i) => i.separator).map((i) => i.id)).toEqual(['create-entry', 'accept']);
  });

  it('a registered insert item shows in all three after a separator, before the review group', () => {
    unregister = registerFormatItem({ id: 'fake', group: 'insert', label: 'format.codex', bubble: true, run: () => true });
    expect(bubbleGroups().map((g) => g.map((i) => i.id))).toEqual([
      ['bold', 'italic', 'heading', 'quote', 'link'],
      ['codex', 'comment', 'footnote', 'fake'],
    ]);
    const items = formatMenuItems(() => null);
    expect(items.map((i) => i.id).slice(6)).toEqual(['create-entry', 'comment', 'footnote', ...INSERT_EXTRA, 'fake', ...REVIEW, ...SHARE]);
    expect(items.filter((i) => i.separator).map((i) => i.id)).toEqual(['create-entry', 'accept', 'quote-card']);
    for (const testid of ['editor-menu', 'format-menu']) {
      cleanup();
      expect(menuIds(testid).slice(6)).toEqual(['create-entry', 'comment', 'footnote', ...INSERT_EXTRA, 'fake', ...REVIEW, ...SHARE]);
      const seps = document.querySelectorAll(`[data-testid="${testid}"] [role="separator"]`);
      expect([...seps].map((sep) => sep.nextElementSibling?.getAttribute('data-testid'))).toEqual([`${testid}-create-entry`, `${testid}-accept`, `${testid}-quote-card`]);
    }
    unregister();
    unregister = null;
    expect(formatItems().map((i) => i.id)).not.toContain('fake');
  });

  it('M6a: items that cannot apply are disabled with a note saying why; alpha.2 (U7): review items are left out instead', () => {
    view = makeView(EditorState.create({ doc: 'a word\n\nb', selection: EditorSelection.single(2, 9), extensions: editorExtensions() }));
    forceParsing(view, 10, 5000);
    const items = formatMenuItems(() => view);
    const get = (id: string) => items.find((i) => i.id === id) as { disabled?: boolean; note?: string } | undefined;
    expect(get('comment')).toMatchObject({ disabled: true, note: "A comment can't span paragraphs." });
    for (const id of ['accept', 'reject', 'accept-all', 'reject-all']) expect(get(id)).toBeUndefined();
    expect(get('footnote')!.disabled).toBeUndefined();
    view.dispatch({ changes: { from: 0, insert: '{++x++} ' }, selection: { anchor: 4 } });
    forceParsing(view, view.state.doc.length, 5000);
    const again = formatMenuItems(() => view);
    expect(again.filter((i) => ['accept', 'reject', 'accept-all', 'reject-all'].includes(i.id)).map((i) => i.id)).toEqual(['accept', 'reject', 'accept-all', 'reject-all']);
    expect(again.find((i) => i.id === 'accept')).toMatchObject({ disabled: undefined, note: undefined, separator: true });
    view.dispatch({ selection: { anchor: view.state.doc.length } });
    const away = formatMenuItems(() => view);
    expect(away.map((i) => i.id).filter((id) => id.includes('accept') || id.includes('reject'))).toEqual(['accept-all', 'reject-all']);
    expect(away.find((i) => i.id === 'accept-all')).toMatchObject({ separator: true });
    render(RowMenu, { props: { items, label: 'Format', testid: 'editor-menu', onclose: () => {} } });
    const comment = document.querySelector('[data-testid="editor-menu-comment"]')!;
    expect(comment.getAttribute('aria-disabled')).toBe('true');
    expect(comment.textContent).toContain("A comment can't span paragraphs.");
    expect(document.querySelector('[data-testid="editor-menu-accept"]')).toBeNull();
  });

  it('review fix (M6b): no Comment or Footnote off a manuscript scene (a research note, a Codex entry): no notes layer there', () => {
    view = makeView(EditorState.create({ doc: 'The festival runs', selection: EditorSelection.single(0, 3), extensions: [editorExtensions(), imageDocId.of('note0001')] }));
    forceParsing(view, 20, 5000);
    const items = formatMenuItems(() => view);
    expect(items.find((i) => i.id === 'comment')).toMatchObject({ disabled: true, note: 'Not available here.' });
    expect(items.find((i) => i.id === 'footnote')).toMatchObject({ disabled: true, note: 'Not available here.' });
    expect(runComment(view)).toBe(true);
    expect(runFootnote(view)).toBe(true);
    expect(view.state.doc.toString()).toBe('The festival runs');
  });

  it('M6a: the review items work from the menus', () => {
    view = makeView(EditorState.create({ doc: 'a {++b++} {--c--} d', selection: EditorSelection.cursor(4), extensions: editorExtensions() }));
    forceParsing(view, 30, 5000);
    const run = (id: string) => {
      const item = formatMenuItems(() => view).find((i) => i.id === id)!;
      if (item.kind !== 'group' && item.kind !== 'heading') item.run();
    };
    run('accept');
    expect(view.state.sliceDoc()).toBe('a b {--c--} d');
    run('reject-all');
    expect(view.state.sliceDoc()).toBe('a b c d');
  });

  it('Insert image reads "Insert image" in the menus (Sisipkan gambar in Indonesian)', () => {
    const image = formatMenuItems(() => null).find((i) => i.id === 'image')!;
    expect(image.label).toBe('Insert image');
    setLocale('id');
    expect(formatMenuItems(() => null).find((i) => i.id === 'image')!.label).toBe('Sisipkan gambar');
    setLocale('en');
  });

  it('a menu item runs on the editor as it is when chosen', () => {
    view = makeView(EditorState.create({ doc: 'a word b', selection: EditorSelection.single(2, 6), extensions: editorExtensions() }));
    forceParsing(view, 8, 5000);
    let focused = 0;
    const items = formatMenuItems(() => view, { before: () => focused++ });
    const italic = items.find((i) => i.id === 'italic')!;
    if (italic.kind !== 'group' && italic.kind !== 'heading') italic.run();
    expect(view.state.sliceDoc()).toBe('a *word* b');
    expect(focused).toBe(1);
  });
});

describe('the bubble from the keyboard', () => {
  const key = (k: string, mods: Partial<Record<'shiftKey' | 'ctrlKey' | 'altKey' | 'metaKey' | 'isComposing', boolean>> & { keyCode?: number } = {}) => ({
    key: k,
    shiftKey: false,
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    ...mods,
  });
  const items = () => bubbleGroups().flat();

  it('every bubble item has its own letter: b i h q l e c f', () => {
    expect(items().map((i) => i.letter)).toEqual(['b', 'i', 'h', 'q', 'l', 'e', 'c', 'f']);
    expect(formatItems().filter((i) => !i.bubble && i.letter)).toEqual([]);
  });

  it('Tab alone and Alt+F10 go in; Shift+Tab, Ctrl+Tab, F10 and an IME key do not', () => {
    expect(isBubbleEntryKey(key('Tab'))).toBe(true);
    expect(isBubbleEntryKey(key('F10', { altKey: true }))).toBe(true);
    for (const e of [key('Tab', { shiftKey: true }), key('Tab', { ctrlKey: true }), key('Tab', { altKey: true }), key('F10'), key('F10', { shiftKey: true, altKey: true }), key('Tab', { isComposing: true }), key('Tab', { keyCode: 229 })]) {
      expect(isBubbleEntryKey(e), JSON.stringify(e)).toBe(false);
    }
  });

  it('arrows wrap, Home and End go to the ends', () => {
    const all = items();
    expect(bubbleKey(key('ArrowRight'), all, 0)).toEqual({ kind: 'move', to: 1 });
    expect(bubbleKey(key('ArrowRight'), all, all.length - 1)).toEqual({ kind: 'move', to: 0 });
    expect(bubbleKey(key('ArrowLeft'), all, 0)).toEqual({ kind: 'move', to: all.length - 1 });
    expect(bubbleKey(key('Home'), all, 4)).toEqual({ kind: 'move', to: 0 });
    expect(bubbleKey(key('End'), all, 0)).toEqual({ kind: 'move', to: all.length - 1 });
  });

  it('Enter and Space run the focused item; a letter (either case) runs its item', () => {
    const all = items();
    expect(bubbleKey(key('Enter'), all, 1)).toEqual({ kind: 'run', item: all[1] });
    expect(bubbleKey(key(' '), all, 2)).toEqual({ kind: 'run', item: all[2] });
    for (const [k, id] of [['b', 'bold'], ['I', 'italic'], ['h', 'heading'], ['q', 'quote'], ['l', 'link'], ['e', 'codex'], ['c', 'comment'], ['f', 'footnote']]) {
      const r = bubbleKey(key(k, { shiftKey: k !== k.toLowerCase() }), all, 0);
      expect(r && r.kind === 'run' && r.item.id, k).toBe(id);
    }
  });

  it('Esc, Tab and Shift+Tab leave; other keys, modified letters and IME keys are not the bubble’s', () => {
    const all = items();
    for (const e of [key('Escape'), key('Tab'), key('Tab', { shiftKey: true })]) expect(bubbleKey(e, all, 0)).toEqual({ kind: 'leave' });
    for (const e of [key('z'), key('b', { ctrlKey: true }), key('b', { altKey: true }), key('b', { metaKey: true }), key('b', { isComposing: true }), key('Enter', { keyCode: 229 }), key('ArrowDown'), key('F2')]) {
      expect(bubbleKey(e, all, 0), JSON.stringify(e)).toBeNull();
    }
  });
});
