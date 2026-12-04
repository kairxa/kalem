import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { history, undo } from '@codemirror/commands';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { forceParsing, LanguageSupport } from '@codemirror/language';
import { EditorSelection, EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { TestBackend } from '../test/mock-adapter';
import type { AssetInfo } from '../ipc/types/AssetInfo';
import { makeView } from '../test/dom';
import { assets } from '../stores/assets.svelte';
import { ui } from '../stores/ui.svelte';
import { imageDocId, images, setImageHost } from './extensions/images';
import { marksFor } from './extensions/marks';
import { addImageFiles, fileNameOf, imageInput, insertImageFromDialog, insertImages, isImageFile, pastedImages, toBase64 } from './insertImage';
import { lineSeparatorFor } from './setup';

const DOC = 'manuscript/part/scene.md';
const R = '../../_assets/x-0123456789ab.png';
const ASSET = '_assets/x-0123456789ab.png';

let view: EditorView | null = null;
let backend: TestBackend;
const firstAsset = async () => (await backend.call<AssetInfo[]>('assets_list'))[0].path;
const assetCount = async () => (await backend.call<AssetInfo[]>('assets_list')).length;
beforeEach(async () => {
  backend = new TestBackend().install();
  await backend.openSeed();
  assets.reset();
  setImageHost({ pathOf: () => DOC, asset: (p) => assets.get(p), src: (p) => `data:,${p}`, version: () => assets.version });
});
afterEach(() => {
  view?.destroy();
  view = null;
  setImageHost(null);
  clearMocks();
  ui.toasts = [];
});

function open(spec: string): EditorView {
  const caret = spec.indexOf('|');
  const doc = spec.replace('|', '');
  view = makeView(
    EditorState.create({
      doc,
      selection: EditorSelection.cursor(EditorState.create({ doc, extensions: lineSeparatorFor(doc) }).toText(doc.slice(0, caret)).length),
      extensions: [new LanguageSupport(markdownLanguage), history(), marksFor['active-line'], images, imageInput, imageDocId.of('s1'), lineSeparatorFor(doc)],
    }),
  );
  forceParsing(view, view.state.doc.length, 5000);
  return view;
}

const tick = () => new Promise((r) => setTimeout(r, 0));

function png(width: number, height: number, salt = 0): Uint8Array<ArrayBuffer> {
  const b = new Uint8Array(40);
  b.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]);
  new DataView(b.buffer).setUint32(16, width);
  new DataView(b.buffer).setUint32(20, height);
  b[39] = salt;
  return b;
}

describe('insertImages (exact bytes)', () => {
  const table: [string, string][] = [
    ['A|aa\n\nB', `Aaa\n\n![](${R})\n\nB`],
    ['A\n\n|', `A\n\n![](${R})`],
    ['A\n\n|\n\nB', `A\n\n![](${R})\n\nB`],
    ['A|', `A\n\n![](${R})`],
    ['A|\n', `A\n\n![](${R})\n`],
    ['|', `![](${R})`],
    ['A|\r\n\r\nB', `A\r\n\r\n![](${R})\r\n\r\nB`],
    ['A\n|\nB', `A\n\n![](${R})\n\nB`],
  ];
  for (const [spec, want] of table) {
    it(JSON.stringify(spec), () => {
      const v = open(spec);
      insertImages(v, DOC, [ASSET]);
      expect(v.state.sliceDoc()).toBe(want);
      const end = v.state.doc.lineAt(v.state.selection.main.head);
      expect(end.text).toBe(`![](${R})`);
      expect(v.state.selection.main.head).toBe(end.to);
      undo(v);
      expect(v.state.sliceDoc()).toBe(spec.replace('|', ''));
    });
  }

  it('two images at once: each its own paragraph, in order, one undo step', () => {
    const v = open('A|\n\nB');
    insertImages(v, DOC, ['_assets/one-000000000001.png', '_assets/two-000000000002.png']);
    expect(v.state.sliceDoc()).toBe('A\n\n![](../../_assets/one-000000000001.png)\n\n![](../../_assets/two-000000000002.png)\n\nB');
    undo(v);
    expect(v.state.sliceDoc()).toBe('A\n\nB');
  });

  it('the path is relative to the doc: one folder deep, two deep', () => {
    let v = open('|');
    insertImages(v, 'manuscript/scene.md', [ASSET]);
    expect(v.state.sliceDoc()).toBe('![](../_assets/x-0123456789ab.png)');
    v.destroy();
    v = open('|');
    insertImages(v, 'manuscript/a/b/scene.md', [ASSET]);
    expect(v.state.sliceDoc()).toBe('![](../../../_assets/x-0123456789ab.png)');
  });

  it('typing right before the insert is its own undo step', () => {
    const v = open('A|');
    v.dispatch({ changes: { from: 1, insert: 'b' }, selection: { anchor: 2 }, userEvent: 'input.type' });
    insertImages(v, DOC, [ASSET]);
    undo(v);
    expect(v.state.sliceDoc()).toBe('Ab');
  });
});

describe('Insert image (the dialog)', () => {
  it('the dialog with the image filter, then asset_import, then the image after the caret paragraph; the caption opens', async () => {
    backend.hostFile('/home/me/Pictures/Harbour Lights.png', png(800, 600));
    backend.openAnswers.push('/home/me/Pictures/Harbour Lights.png');
    const v = open('One| two.\n\nThree.');
    await insertImageFromDialog(v);
    const opts = backend.callsOf('plugin:dialog|open')[0].options as { multiple: boolean; directory: boolean; filters: { name: string; extensions: string[] }[] };
    expect(opts).toMatchObject({ multiple: false, directory: false });
    expect(opts.filters).toEqual([{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'tif', 'tiff'] }]);
    expect(backend.callsOf('asset_import')).toEqual([{ path: '/home/me/Pictures/Harbour Lights.png' }]);
    const path = await firstAsset();
    expect(path).toMatch(/^_assets\/harbour-lights-[0-9a-f]{12}\.png$/);
    expect(v.state.sliceDoc()).toBe(`One two.\n\n![](../../${path})\n\nThree.`);
    expect(assets.get(path)).toMatchObject({ width: 800, height: 600 });
    expect(v.contentDOM.querySelector('[data-testid="editor-image"]')?.getAttribute('data-state')).toBe('loaded');
    expect(document.activeElement?.getAttribute('data-testid')).toBe('editor-image-caption-input');
  });

  it('a cancelled dialog does nothing; an invalid file is one error toast and inserts nothing', async () => {
    const v = open('A|');
    await insertImageFromDialog(v);
    expect(backend.callsOf('asset_import')).toEqual([]);
    expect(v.state.sliceDoc()).toBe('A');

    backend.hostFile('/x/notes.png', new TextEncoder().encode('plain text'));
    backend.openAnswers.push('/x/notes.png');
    await insertImageFromDialog(v);
    expect(v.state.sliceDoc()).toBe('A');
    expect(ui.toasts.map((t) => [t.kind, t.text])).toEqual([['error', "Kalem can't use this image: it isn't a PNG, JPEG, GIF, WebP, BMP, or TIFF image."]]);
  });

  it('the refusal reason is in the UI language, never the backend\'s English', async () => {
    const { setLocale } = await import('../i18n');
    const v = open('A|');
    backend.hostFile('/x/notes.png', new TextEncoder().encode('plain text'));
    backend.openAnswers.push('/x/notes.png');
    setLocale('id');
    try {
      await insertImageFromDialog(v);
    } finally {
      setLocale('en');
    }
    expect(ui.toasts.map((t) => t.text)).toEqual(['Kalem tidak bisa memakai gambar ini: ini bukan gambar PNG, JPEG, GIF, WebP, BMP, atau TIFF.']);
  });

  it('typing goes on while the dialog and the import run: the image lands after the paragraph it was asked for', async () => {
    backend.hostFile('/p/a.png', png(10, 10));
    backend.openAnswers.push('/p/a.png');
    let release!: () => void;
    backend.assetGate = new Promise((r) => (release = r));
    const v = open('First|.\n\nSecond.');
    const done = insertImageFromDialog(v);
    await tick();
    v.dispatch({ changes: { from: 0, insert: 'Now ' }, userEvent: 'input.type' });
    release();
    await done;
    const path = await firstAsset();
    expect(v.state.sliceDoc()).toBe(`Now First.\n\n![](../../${path})\n\nSecond.`);
  });
});

describe('paste and drop', () => {
  it('names: a nameless clipboard image is pasted-image.<ext>; image files by type or extension', () => {
    expect(fileNameOf(new File([], '', { type: 'image/jpeg' }))).toBe('pasted-image.jpg');
    expect(fileNameOf(new File([], '', { type: 'image/png' }))).toBe('pasted-image.png');
    expect(fileNameOf(new File([], 'Kapal.webp', { type: 'image/webp' }))).toBe('Kapal.webp');
    expect(isImageFile(new File([], 'a.txt', { type: 'text/plain' }))).toBe(false);
    expect(isImageFile(new File([], 'a.TIFF'))).toBe(true);
    expect(toBase64(new Uint8Array([0, 1, 2, 250]))).toBe(btoa(String.fromCharCode(0, 1, 2, 250)));
  });

  it('a clipboard with text and a picture of it (Excel, OneNote, LibreOffice) pastes the text, not the picture', () => {
    const clip = (data: Record<string, string>, files: File[]) => ({ files, getData: (k: string) => data[k] ?? '' }) as unknown as DataTransfer;
    const pic = new File([png(4, 4)], 'image.png', { type: 'image/png' });
    expect(pastedImages(clip({}, [pic]))).toEqual([pic]);
    expect(pastedImages(clip({ 'text/plain': 'Three paragraphs\n\nof prose' }, [pic]))).toEqual([]);
    expect(pastedImages(clip({ 'text/plain': 'Cells', 'text/html': '<table><tr><td>Cells</td></tr></table>' }, [pic]))).toEqual([]);
    expect(pastedImages(clip({ 'text/html': '<p>Only <b>HTML</b> text</p>' }, [pic]))).toEqual([]);
    expect(pastedImages(clip({ 'text/plain': ' \n ' }, [pic]))).toEqual([pic]);
    expect(pastedImages(clip({ 'text/plain': 'https://example.com/a.png', 'text/html': '<meta charset="utf-8"><img src="https://example.com/a.png">' }, [pic]))).toEqual([pic]);
    expect(pastedImages(clip({ 'text/plain': 'x' }, [new File(['x'], 'a.txt', { type: 'text/plain' })]))).toEqual([]);
    expect(pastedImages(null)).toEqual([]);
  });

  it('one asset_add per image, in order, inserted together as one undo step; the same file twice is one file', async () => {
    const v = open('A|\n\nB');
    const bytes = png(1600, 900);
    await addImageFiles(v, [new File([bytes], 'lanterns.png', { type: 'image/png' }), new File([bytes], 'lanterns.png', { type: 'image/png' })], 1);
    const calls = backend.callsOf('asset_add');
    expect(calls.map((c) => c.name)).toEqual(['lanterns.png', 'lanterns.png']);
    expect(calls[0].data).toBe(toBase64(bytes));
    expect(await assetCount()).toBe(1);
    const path = await firstAsset();
    expect(v.state.sliceDoc()).toBe(`A\n\n![](../../${path})\n\n![](../../${path})\n\nB`);
    undo(v);
    expect(v.state.sliceDoc()).toBe('A\n\nB');
  });

  it('while asset_add is held, typing goes on and the image lands at the mapped paste point; the caret stays with the typing', async () => {
    let release!: () => void;
    backend.assetGate = new Promise((r) => (release = r));
    const v = open('Pasted here|.\n\nLater.');
    const done = addImageFiles(v, [new File([png(10, 10)], 'a.png', { type: 'image/png' })], v.state.selection.main.head);
    await tick();
    const end = v.state.doc.length;
    v.dispatch({ changes: { from: end, insert: ' More.' }, selection: { anchor: end + 6 }, userEvent: 'input.type' });
    v.dispatch({ changes: { from: 0, insert: 'Then ' }, selection: { anchor: end + 11 }, userEvent: 'input.type' });
    release();
    await done;
    const path = await firstAsset();
    expect(v.state.sliceDoc()).toBe(`Then Pasted here.\n\n![](../../${path})\n\nLater. More.`);
    expect(v.state.selection.main.head).toBe(v.state.doc.length);
    expect(document.activeElement?.getAttribute('data-testid')).not.toBe('editor-image-caption-input');
  });

  it('a refused image is one error toast and leaves the text alone', async () => {
    const v = open('A|');
    await addImageFiles(v, [new File(['<svg/>'], 'x.svg', { type: 'image/svg+xml' })], 1);
    expect(v.state.sliceDoc()).toBe('A');
    expect(ui.toasts.filter((t) => t.kind === 'error')).toHaveLength(1);
  });

  it('a drop of files: images inserted, a non-image skipped with one info toast, the default (text) drop never runs', async () => {
    const v = open('A|\n\nB');
    const event = new Event('drop', { bubbles: true, cancelable: true }) as DragEvent;
    const files = [new File([png(10, 10)], 'a.png', { type: 'image/png' }), new File(['hi'], 'notes.txt', { type: 'text/plain' })];
    Object.defineProperty(event, 'dataTransfer', { value: { files, types: ['Files'] } });
    Object.defineProperty(event, 'clientX', { value: 0 });
    Object.defineProperty(event, 'clientY', { value: 0 });
    v.contentDOM.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    for (let i = 0; i < 5 && !(await assetCount()); i++) await tick();
    await tick();
    expect(backend.callsOf('asset_add').map((c) => c.name)).toEqual(['a.png']);
    expect(ui.toasts.map((t) => [t.kind, t.text])).toEqual([['info', 'Only images can be dropped into the text.']]);
    expect(v.state.sliceDoc()).toMatch(/!\[\]\(\.\.\/\.\.\/_assets\/a-[0-9a-f]{12}\.png\)/);
    expect(v.state.sliceDoc()).not.toContain('hi');
  });
});
