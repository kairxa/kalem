import { open } from '../ipc/dialog';
import { isolateHistory } from '@codemirror/commands';
import { EditorSelection, StateEffect, StateField, type EditorState, type Extension } from '@codemirror/state';
import { dropCursor, EditorView } from '@codemirror/view';
import { refusalCode, relativeAsset } from '../assets';
import { t } from '../i18n';
import { ipc, KalemError, type AssetAdded } from '../ipc';
import { assets } from '../stores/assets.svelte';
import { ui } from '../stores/ui.svelte';
import { imageDocId, imageDocPath, openCaptionAt } from './extensions/images';
import { isComposing } from './ime';

const IMAGE_DIALOG_EXTS = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'tif', 'tiff'];

const BLANK = /^[ \t]*$/;

export function insertImages(
  view: EditorView,
  docPath: string | null,
  assetPaths: readonly string[],
  at?: number,
  opts: { caption?: boolean; keepSelection?: boolean } = {},
): number | null {
  if (!assetPaths.length) return null;
  const { state } = view;
  const doc = state.doc;
  const br = state.lineBreak;
  const pos = Math.min(Math.max(0, at ?? state.selection.main.head), doc.length);
  const line = doc.lineAt(pos);
  const sources = assetPaths.map((p) => `![](${relativeAsset(docPath ?? '', p)})`);
  const body = sources.join(br + br);
  if (BLANK.test(line.text)) {
    const before = line.number > 1 && !BLANK.test(doc.line(line.number - 1).text);
    const after = line.number < doc.lines && !BLANK.test(doc.line(line.number + 1).text);
    const insert = (before ? br : '') + body + (after ? br : '');
    const changes = state.changes({ from: line.from, to: line.to, insert });
    return dispatchInsert(view, changes, line.from + (before ? 1 : 0), sources, opts);
  }
  let end = line.number;
  while (end < doc.lines && !BLANK.test(doc.line(end + 1).text)) end++;
  const from = doc.line(end).to;
  const changes = state.changes({ from, insert: br + br + body });
  return dispatchInsert(view, changes, from + 2, sources, opts);
}

function dispatchInsert(
  view: EditorView,
  changes: ReturnType<EditorState['changes']>,
  first: number,
  sources: string[],
  opts: { caption?: boolean; keepSelection?: boolean },
): number {
  let last = first;
  for (let i = 0; i < sources.length - 1; i++) last += sources[i].length + 2;
  const lastEnd = last + sources[sources.length - 1].length;
  view.dispatch({
    changes,
    selection: opts.keepSelection ? undefined : EditorSelection.cursor(lastEnd),
    scrollIntoView: !opts.keepSelection,
    userEvent: 'input.image',
    annotations: isolateHistory.of('full'),
  });
  if (opts.caption && sources.length === 1) openCaptionAt(view, last);
  return last;
}

const addPending = StateEffect.define<{ id: number; pos: number }>();
const dropPending = StateEffect.define<number>();

const pendingField = StateField.define<ReadonlyMap<number, number>>({
  create: () => new Map(),
  update(value, tr) {
    let next: Map<number, number> | null = null;
    if (tr.docChanged && value.size) {
      next = new Map();
      for (const [id, pos] of value) next.set(id, tr.changes.mapPos(pos, -1));
    }
    for (const e of tr.effects) {
      if (e.is(addPending)) (next ??= new Map(value)).set(e.value.id, e.value.pos);
      else if (e.is(dropPending)) (next ??= new Map(value)).delete(e.value);
    }
    return next ?? value;
  },
});

let nextPending = 1;

function holdPlace(view: EditorView, pos: number): number {
  const id = nextPending++;
  view.dispatch({ effects: addPending.of({ id, pos }) });
  return id;
}

function takePlace(view: EditorView, id: number): number | null {
  const pos = view.state.field(pendingField, false)?.get(id);
  if (pos === undefined) return null;
  view.dispatch({ effects: dropPending.of(id) });
  return pos;
}

function reportAssetError(e: unknown): void {
  if (e instanceof KalemError && e.kind === 'invalid') {
    const message = e.message.startsWith(`${e.cmd}: `) ? e.message.slice(e.cmd.length + 2) : e.message;
    const code = refusalCode(message);
    ui.toast(t('image.unsupported', { reason: t(code ? `image.reason.${code}` : 'image.reason.other') }), 'error', { key: 'image-invalid' });
  } else ui.report(e);
}

function adopt(added: AssetAdded, name: string): string {
  assets.upsert(added.asset);
  if (added.large) ui.toast(t('image.large', { file: name }), 'info', { key: `image-large:${added.asset.path}` });
  return added.asset.path;
}

const MIME_EXT: Record<string, string> = {
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/gif': 'gif',
  'image/webp': 'webp',
  'image/bmp': 'bmp',
  'image/tiff': 'tif',
};

export function isImageFile(file: File): boolean {
  if (file.type) return file.type.startsWith('image/');
  const ext = file.name.split('.').pop()?.toLowerCase() ?? '';
  return IMAGE_DIALOG_EXTS.includes(ext);
}

export function fileNameOf(file: File): string {
  return file.name || `pasted-image.${MIME_EXT[file.type] ?? 'png'}`;
}

export function toBase64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

export async function addImageFiles(view: EditorView, files: readonly File[], pos: number): Promise<void> {
  if (!files.length) return;
  const docBefore = view.state.doc;
  const docId = view.state.facet(imageDocId);
  const place = holdPlace(view, pos);
  const paths: string[] = [];
  for (const file of files) {
    const name = fileNameOf(file);
    try {
      const data = toBase64(new Uint8Array(await file.arrayBuffer()));
      paths.push(adopt(await ipc.assetAdd(name, data), name));
    } catch (e) {
      reportAssetError(e);
    }
  }
  const at = takePlace(view, place);
  if (at === null || view.state.facet(imageDocId) !== docId || !paths.length) return;
  const untouched = view.state.doc === docBefore;
  insertImages(view, imageDocPath(view.state), paths, at, { caption: untouched, keepSelection: !untouched });
}

export async function insertImageFromDialog(view: EditorView): Promise<void> {
  const docId = view.state.facet(imageDocId);
  const place = holdPlace(view, view.state.selection.main.head);
  try {
    let picked: string | string[] | null;
    try {
      picked = await open({ multiple: false, directory: false, filters: [{ name: t('image.filterName'), extensions: IMAGE_DIALOG_EXTS }] });
    } catch (e) {
      ui.report(e);
      return;
    }
    if (typeof picked !== 'string') return;
    let path: string;
    try {
      path = adopt(await ipc.assetImport(picked), picked.split(/[\\/]/).pop() ?? picked);
    } catch (e) {
      reportAssetError(e);
      return;
    }
    const at = view.state.field(pendingField, false)?.get(place);
    if (at === undefined || view.state.facet(imageDocId) !== docId) return;
    insertImages(view, imageDocPath(view.state), [path], at, { caption: true });
  } finally {
    takePlace(view, place);
  }
}

const hasFiles = (e: DragEvent) => !!e.dataTransfer && [...e.dataTransfer.types].includes('Files');

function onlyImagesHtml(html: string): boolean {
  if (!html.trim()) return false;
  const doc = new DOMParser().parseFromString(html, 'text/html');
  return !doc.body.textContent?.trim() && doc.body.querySelector('img') !== null;
}

export function pastedImages(data: DataTransfer | null | undefined): File[] {
  if (!data) return [];
  const files = [...data.files].filter((f) => f.type.startsWith('image/'));
  if (!files.length) return [];
  const html = data.getData('text/html');
  if (onlyImagesHtml(html)) return files;
  if (data.getData('text/plain').trim()) return [];
  if (html.trim() && new DOMParser().parseFromString(html, 'text/html').body.textContent?.trim()) return [];
  return files;
}

const handlers = EditorView.domEventHandlers({
  paste(event, view) {
    const files = pastedImages(event.clipboardData);
    if (!files.length || view.state.readOnly || isComposing(view)) return false;
    event.preventDefault();
    void addImageFiles(view, files, view.state.selection.main.head);
    return true;
  },
  dragover(event) {
    if (!hasFiles(event)) return false;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy';
    return false;
  },
  drop(event, view) {
    const files = [...(event.dataTransfer?.files ?? [])];
    if (!files.length) return false;
    event.preventDefault();
    if (view.state.readOnly) return true;
    const images = files.filter(isImageFile);
    if (images.length < files.length) ui.toast(t('image.dropSkipped'), 'info', { key: 'image-drop-skipped' });
    const pos = view.posAtCoords({ x: event.clientX, y: event.clientY }) ?? view.state.selection.main.head;
    void addImageFiles(view, images, pos);
    return true;
  },
});

export const imageInput: Extension = [pendingField, dropCursor(), handlers];
