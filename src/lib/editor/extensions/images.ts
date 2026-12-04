import { isolateHistory } from '@codemirror/commands';
import { syntaxTree } from '@codemirror/language';
import {
  EditorSelection,
  EditorState,
  Facet,
  Prec,
  RangeSet,
  RangeValue,
  StateEffect,
  StateField,
  type Extension,
  type Transaction,
  type Range,
} from '@codemirror/state';
import { Decoration, EditorView, WidgetType, type Command, type DecorationSet, type KeyBinding } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { resolveAsset } from '../../assets';
import { t } from '../../i18n';
import { imeRebuild, imeSafeKeymap } from '../ime';
import { activeLines, marksMode } from './live';
import { prefixEnd } from './marks';

export const imageDocId = Facet.define<string | null, string | null>({ combine: (values) => values[0] ?? null });

export interface ImageHost {
  pathOf(docId: string | null): string | null;
  asset(path: string): { width: number; height: number } | undefined;
  src(path: string): string;
  version(): number;
}

const NO_HOST: ImageHost = { pathOf: () => null, asset: () => undefined, src: (p) => p, version: () => 0 };
let host: ImageHost = NO_HOST;
const srcCache = new Map<string, string>();
const broken = new Set<string>();

export function setImageHost(next: ImageHost | null): void {
  host = next ?? NO_HOST;
  srcCache.clear();
  broken.clear();
}

interface Context {
  docPath: string | null;
  version: number;
}

const syncContext = StateEffect.define<Context>();

function wantedContext(state: EditorState): Context {
  return { docPath: host.pathOf(state.facet(imageDocId)), version: host.version() };
}

const contextField = StateField.define<Context>({
  create: wantedContext,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(syncContext)) value = e.value;
    return value;
  },
});

export function imageDocPath(state: EditorState): string | null {
  return state.field(contextField, false)?.docPath ?? null;
}

export function imageSyncEffect(state: EditorState): StateEffect<Context> | null {
  const ctx = state.field(contextField, false);
  if (!ctx) return null;
  const want = wantedContext(state);
  return want.docPath === ctx.docPath && want.version === ctx.version ? null : syncContext.of(want);
}

export interface ImageSpot {
  lineFrom: number;
  lineTo: number;
  from: number;
  to: number;
  altFrom: number;
  altTo: number;
  src: string;
}

function spotOf(state: EditorState, para: SyntaxNode): ImageSpot | null {
  const img = para.firstChild;
  if (!img || img.name !== 'Image' || img.nextSibling) return null;
  const doc = state.doc;
  const line = doc.lineAt(para.from);
  if (para.to > line.to) return null;
  if (line.text.slice(0, img.from - line.from).trim() || line.text.slice(img.to - line.from).trim()) return null;
  const marks: SyntaxNode[] = [];
  let url: SyntaxNode | null = null;
  for (let c = img.firstChild; c; c = c.nextSibling) {
    if (c.name === 'LinkMark') marks.push(c);
    else if (c.name === 'URL') url = c;
  }
  if (!url || marks.length < 2) return null;
  return { lineFrom: line.from, lineTo: line.to, from: img.from, to: img.to, altFrom: marks[0].to, altTo: marks[1].from, src: doc.sliceString(url.from, url.to) };
}

const spotsCache = new WeakMap<EditorState, ImageSpot[]>();

export function findImages(state: EditorState): ImageSpot[] {
  const cached = spotsCache.get(state);
  if (cached) return cached;
  const out: ImageSpot[] = [];
  const text = state.doc.toString();
  const tree = syntaxTree(state);
  for (let at = text.indexOf('!['); at >= 0; at = text.indexOf('![', at + 2)) {
    let k = at - 1;
    while (k >= 0 && (text[k] === ' ' || text[k] === '\t')) k--;
    if (k >= 0 && text[k] !== '\n') continue;
    let img: SyntaxNode | null = tree.resolveInner(at, 1);
    while (img && img.name !== 'Image' && img.from === at) img = img.parent;
    const para = img?.name === 'Image' ? img.parent : null;
    if (!para || para.name !== 'Paragraph' || para.parent?.name !== 'Document') continue;
    const spot = spotOf(state, para);
    if (spot && spot.from === at) out.push(spot);
  }
  spotsCache.set(state, out);
  return out;
}

function imageOnLine(state: EditorState, lineFrom: number): ImageSpot | null {
  return findImages(state).find((s) => s.lineFrom === lineFrom) ?? null;
}

export function captionText(alt: string): string {
  return alt.replace(/\\([!-/:-@[-`{-~])/g, '$1');
}

export function escapeCaption(text: string): string {
  return text.replace(/[\\[\]]/g, '\\$&');
}

const selectImage = StateEffect.define<number | null>();

const selectedField = StateField.define<number | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(selectImage)) return e.value;
    if (value === null) return null;
    if (tr.docChanged || tr.selection || tr.isUserEvent('select.pointer')) return null;
    return value;
  },
});

export function selectedImage(state: EditorState): number | null {
  return state.field(selectedField, false) ?? null;
}

type ImageState = 'loaded' | 'missing' | 'outside' | 'error';

interface ImageInfo {
  asset: string | null;
  state: ImageState;
  url: string | null;
  width: number;
  height: number;
  caption: string;
  file: string;
  selected: boolean;
  version: number;
}

const sameInfo = (a: ImageInfo, b: ImageInfo) =>
  a.asset === b.asset && a.state === b.state && a.url === b.url && a.width === b.width && a.height === b.height && a.caption === b.caption && a.file === b.file && a.selected === b.selected;

const COLUMN = 680;
const CAPTION_H = 40;

function fileOf(src: string, asset: string | null): string {
  const raw = (asset ?? src.replace(/^<|>$/g, '').split(/[?#]/)[0]).split('/').pop() ?? '';
  try {
    return decodeURIComponent(raw);
  } catch {
    return raw;
  }
}

class ImageWidget extends WidgetType {
  constructor(readonly info: ImageInfo) {
    super();
  }

  eq(other: WidgetType): boolean {
    return other instanceof ImageWidget && sameInfo(this.info, other.info);
  }

  get estimatedHeight(): number {
    const { width, height, state } = this.info;
    if (state !== 'loaded' || !width || !height) return 96;
    const h = height * Math.min(1, COLUMN / width);
    const cap = typeof window === 'undefined' ? h : Math.min(h, window.innerHeight * 0.6);
    return Math.round(cap + CAPTION_H);
  }

  toDOM(view: EditorView): HTMLElement {
    const fig = document.createElement('figure');
    fig.className = 'cm-image';
    fig.contentEditable = 'false';
    fig.dataset.testid = 'editor-image';
    fig.append(this._body(view), this._caption(view));
    this._attrs(fig);
    fig.addEventListener('mousedown', (e) => {
      if (e.button !== 0 || (e.target as Element).closest('figcaption')) return;
      e.preventDefault();
      const pos = posOf(view, fig);
      if (pos === null) return;
      view.dispatch({ effects: selectImage.of(view.state.doc.lineAt(pos).from) });
      view.focus();
    });
    return fig;
  }

  updateDOM(dom: HTMLElement, view: EditorView, from?: WidgetType): boolean {
    const old = from instanceof ImageWidget ? from.info : undefined;
    if (!old || old.state !== this.info.state || old.url !== this.info.url || old.asset !== this.info.asset) return false;
    this._attrs(dom);
    const img = dom.querySelector('img');
    if (img) img.alt = this.info.caption;
    if (old.caption !== this.info.caption && !dom.querySelector('input')) {
      dom.querySelector('figcaption')?.replaceChildren(this._captionButton(view));
    }
    return true;
  }

  private _attrs(fig: HTMLElement): void {
    fig.dataset.asset = this.info.asset ?? '';
    fig.dataset.state = this.info.state;
    fig.dataset.selected = String(this.info.selected);
  }

  private _body(view: EditorView): HTMLElement {
    const { state, url, width, height, caption } = this.info;
    if (state === 'loaded' && url) {
      const img = document.createElement('img');
      img.dataset.testid = 'editor-image-img';
      img.className = 'cm-image-img';
      if (width && height) {
        img.width = width;
        img.height = height;
      }
      img.alt = caption;
      img.draggable = false;
      img.decoding = 'async';
      const key = `${this.info.version}:${this.info.asset}`;
      img.addEventListener('error', () => {
        if (broken.has(key)) return;
        broken.add(key);
        if (view.dom.isConnected) view.dispatch({ effects: imageRefresh.of(null) });
      });
      img.src = url;
      return img;
    }
    const box = document.createElement('div');
    box.className = 'cm-image-missing';
    box.dataset.testid = 'editor-image-missing';
    const what = document.createElement('span');
    what.className = 'cm-image-what';
    what.textContent = t(state === 'outside' ? 'image.outside' : state === 'error' ? 'image.broken' : 'image.notFound');
    const file = document.createElement('span');
    file.className = 'cm-image-file';
    file.textContent = this.info.file;
    box.append(what, file);
    return box;
  }

  private _caption(view: EditorView): HTMLElement {
    const cap = document.createElement('figcaption');
    cap.className = 'cm-image-caption';
    cap.append(this._captionButton(view));
    return cap;
  }

  private _captionButton(view: EditorView): HTMLButtonElement {
    const button = document.createElement('button');
    button.type = 'button';
    button.dataset.testid = 'editor-image-caption';
    button.className = this.info.caption ? 'cm-image-cap' : 'cm-image-cap empty';
    button.textContent = this.info.caption || t('image.addCaption');
    button.title = t('image.editCaption');
    button.addEventListener('click', (e) => {
      e.preventDefault();
      const fig = button.closest('figure');
      if (fig) editCaption(view, fig as HTMLElement);
    });
    return button;
  }

  ignoreEvent(event: Event): boolean {
    return !event.type.startsWith('drag') && event.type !== 'drop';
  }
}

function posOf(view: EditorView, fig: HTMLElement): number | null {
  try {
    return fig.isConnected ? view.posAtDOM(fig) : null;
  } catch {
    return null;
  }
}

function editCaption(view: EditorView, fig: HTMLElement): HTMLInputElement | null {
  const cap = fig.querySelector('figcaption');
  const button = cap?.querySelector('button');
  if (!cap || !button) return cap?.querySelector('input') ?? null;
  const pos = posOf(view, fig);
  const spot = pos === null ? null : imageOnLine(view.state, view.state.doc.lineAt(pos).from);
  if (!spot) return null;
  const input = document.createElement('input');
  input.type = 'text';
  input.className = 'cm-image-input';
  input.dataset.testid = 'editor-image-caption-input';
  input.setAttribute('aria-label', t('image.captionLabel'));
  input.spellcheck = true;
  input.value = captionText(view.state.sliceDoc(spot.altFrom, spot.altTo));
  button.replaceWith(input);
  let done = false;
  const finish = (commit: boolean, refocus: boolean) => {
    if (done) return;
    done = true;
    const text = input.value;
    if (input.isConnected) input.replaceWith(button);
    const end = commit ? writeCaption(view, fig, text) : lineEndOf(view, fig);
    if (refocus && end !== null) {
      view.dispatch({ selection: EditorSelection.cursor(end), scrollIntoView: true, userEvent: 'select' });
      view.focus();
    }
  };
  input.addEventListener('keydown', (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      finish(true, true);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      finish(false, true);
    }
  });
  input.addEventListener('blur', () => finish(true, false));
  input.focus();
  input.select();
  return input;
}

function lineEndOf(view: EditorView, fig: HTMLElement): number | null {
  const pos = posOf(view, fig);
  return pos === null ? null : view.state.doc.lineAt(pos).to;
}

function writeCaption(view: EditorView, fig: HTMLElement, text: string): number | null {
  const pos = posOf(view, fig);
  if (pos === null) return null;
  const spot = imageOnLine(view.state, view.state.doc.lineAt(pos).from);
  if (!spot) return null;
  const alt = view.state.sliceDoc(spot.altFrom, spot.altTo);
  if (text === captionText(alt)) return spot.lineTo;
  const insert = escapeCaption(text.replace(/[\r\n]+/g, ' ').trim());
  if (insert === alt) return spot.lineTo;
  view.dispatch({
    changes: { from: spot.altFrom, to: spot.altTo, insert },
    userEvent: 'input.caption',
    annotations: isolateHistory.of('full'),
  });
  return view.state.doc.lineAt(spot.altFrom).to;
}

export function openCaptionAt(view: EditorView, lineFrom: number, tries = 4): void {
  for (const fig of view.contentDOM.querySelectorAll<HTMLElement>('figure.cm-image')) {
    const pos = posOf(view, fig);
    if (pos !== null && view.state.doc.lineAt(pos).from === lineFrom) {
      editCaption(view, fig);
      return;
    }
  }
  if (tries <= 0 || typeof requestAnimationFrame === 'undefined') return;
  if (tries === 4) view.dispatch({ effects: EditorView.scrollIntoView(lineFrom, { y: 'nearest' }) });
  requestAnimationFrame(() => {
    if (view.dom.isConnected && lineFrom <= view.state.doc.length) openCaptionAt(view, lineFrom, tries - 1);
  });
}

const imageRefresh = StateEffect.define<null>();
const imageComposing = StateEffect.define<boolean>();

class Atom extends RangeValue {
  startSide = 1;
  endSide = -1;
}
const ATOM = new Atom();

interface Images {
  deco: DecorationSet;
  atoms: RangeSet<Atom>;
  lines: RangeSet<Atom>;
  composing: boolean;
  pending: boolean;
}

function infoOf(spot: ImageSpot, state: EditorState, ctx: Context, selected: number | null): ImageInfo {
  const asset = resolveAsset(ctx.docPath ?? '', spot.src);
  const caption = captionText(state.sliceDoc(spot.altFrom, spot.altTo));
  const base = { asset, url: null, width: 0, height: 0, caption, file: fileOf(spot.src, asset), selected: selected === spot.lineFrom, version: ctx.version };
  if (asset === null) return { ...base, state: 'outside' };
  const key = `${ctx.version}:${asset}`;
  if (broken.has(key)) return { ...base, state: 'error' };
  const known = host.asset(asset);
  if (!known) return { ...base, state: 'missing' };
  let url = srcCache.get(key);
  if (url === undefined) {
    url = host.src(asset);
    srcCache.set(key, url);
  }
  return { ...base, state: 'loaded', url, width: known.width, height: known.height };
}

const BLANK = /^[ \t]*$/;
const SOURCE_LINE = Decoration.line({ class: 'cm-image-source' });
const SOURCE = Decoration.mark({ class: 'cm-image-src' });

function buildImages(state: EditorState): Images {
  const doc = state.doc;
  const ctx = state.field(contextField);
  const selected = state.field(selectedField);
  const never = state.facet(marksMode) === 'never';
  const spans = activeLines(state);
  const deco: Range<Decoration>[] = [];
  const atoms: Range<Atom>[] = [];
  const lines: Range<Atom>[] = [];
  for (const spot of findImages(state)) {
    lines.push(ATOM.range(spot.lineFrom, spot.lineTo));
    const widget = new ImageWidget(infoOf(spot, state, ctx, selected));
    const n = doc.lineAt(spot.lineFrom).number;
    const onCaret = spans.some(([a, b]) => a <= n && b >= n);
    if (never || !onCaret) deco.push(Decoration.replace({ widget, block: true }).range(spot.lineFrom, spot.lineTo));
    else {
      deco.push(SOURCE_LINE.range(spot.lineFrom), SOURCE.range(spot.from, spot.to));
      deco.push(Decoration.widget({ widget, block: true, side: 1 }).range(spot.lineTo));
    }
    let above = n - 1;
    while (above >= 1 && BLANK.test(doc.line(above).text)) above--;
    let below = n + 1;
    while (below <= doc.lines && BLANK.test(doc.line(below).text)) below++;
    const from = above >= 1 ? doc.line(above).to : 0;
    const to = below <= doc.lines ? doc.line(below).from : doc.length;
    if (to > from) atoms.push(ATOM.range(from, to));
  }
  return { deco: Decoration.set(deco, true), atoms: RangeSet.of(atoms, true), lines: RangeSet.of(lines, true), composing: false, pending: false };
}

const IMAGE_CHARS = /[![\]()<>\\\r\n`~]/;

function plainTyping(tr: Transaction): boolean {
  let plain = true;
  tr.changes.iterChanges((fromA, toA, _fromB, _toB, inserted) => {
    if (toA > fromA || IMAGE_CHARS.test(inserted.toString())) plain = false;
  });
  return plain;
}

function touchesImage(tr: Transaction, lines: RangeSet<Atom>): boolean {
  let hit = false;
  tr.changes.iterChangedRanges((fromA, toA) => {
    lines.between(fromA, toA, () => {
      hit = true;
      return false;
    });
  });
  return hit;
}

function needsRebuild(tr: Transaction, quiet = false): boolean {
  const a = tr.startState;
  const b = tr.state;
  if (!quiet && (tr.docChanged || syntaxTree(a) !== syntaxTree(b))) return true;
  if (a.facet(marksMode) !== b.facet(marksMode)) return true;
  if (a.field(contextField) !== b.field(contextField) || a.field(selectedField) !== b.field(selectedField)) return true;
  if (tr.effects.some((e) => e.is(imageRefresh))) return true;
  if (tr.selection && b.facet(marksMode) !== 'never') {
    const before = activeLines(a);
    const after = activeLines(b);
    if (before.length !== after.length || before.some((s, i) => s[0] !== after[i][0] || s[1] !== after[i][1])) {
      return findImages(b).length > 0;
    }
  }
  return false;
}

const ENDS_COMPOSITION = ['input.type', 'input.paste', 'input.drop', 'delete', 'undo', 'redo', 'select.pointer'];

function mapped(value: Images, tr: Transaction): Images {
  return { ...value, deco: value.deco.map(tr.changes), atoms: value.atoms.map(tr.changes), lines: value.lines.map(tr.changes) };
}

const imagesField = StateField.define<Images>({
  create: buildImages,
  update(value, tr) {
    let composing = value.composing;
    for (const e of tr.effects) if (e.is(imageComposing)) composing = e.value;
    const rebuild = tr.effects.some((e) => e.is(imeRebuild));
    const compose = tr.isUserEvent('input.type.compose');
    if (rebuild || (!compose && ENDS_COMPOSITION.some((ev) => tr.isUserEvent(ev)))) composing = false;
    if (composing || compose) {
      const pending = value.pending || needsRebuild(tr);
      if (!tr.docChanged && composing === value.composing && pending === value.pending) return value;
      return { ...mapped(value, tr), composing: true, pending };
    }
    const quiet = tr.docChanged && plainTyping(tr) && !touchesImage(tr, value.atoms) && !touchesImage(tr, value.lines);
    if (value.pending || rebuild || needsRebuild(tr, quiet)) {
      const next = buildImages(tr.state);
      return next.deco.size === 0 && value.deco.size === 0 && !value.pending && !value.composing ? value : next;
    }
    if (tr.docChanged && value.deco.size) return { ...mapped(value, tr), composing };
    return composing === value.composing ? value : { ...value, composing };
  },
  provide: (f) => [
    EditorView.decorations.from(f, (v) => v.deco),
    EditorView.atomicRanges.of((view) => (view.state.facet(marksMode) === 'never' ? view.state.field(f).atoms : RangeSet.empty)),
  ],
});

export function imageDecorations(state: EditorState): DecorationSet {
  return state.field(imagesField, false)?.deco ?? Decoration.none;
}

function removeImage(view: EditorView, lineFrom: number, caret?: number): boolean {
  const { state } = view;
  const spot = imageOnLine(state, lineFrom);
  if (!spot) return false;
  const doc = state.doc;
  const n = doc.lineAt(spot.lineFrom).number;
  const blank = (k: number) => k >= 1 && k <= doc.lines && BLANK.test(doc.line(k).text);
  let from: number;
  let to: number;
  if (blank(n + 1) && n + 2 <= doc.lines) {
    from = spot.lineFrom;
    to = doc.line(n + 2).from;
  } else if (blank(n - 1)) {
    from = n - 1 > 1 ? doc.line(n - 1).from - 1 : doc.line(n - 1).from;
    to = spot.lineTo;
  } else if (n < doc.lines) {
    from = spot.lineFrom;
    to = doc.line(n + 1).from;
  } else {
    from = n > 1 ? spot.lineFrom - 1 : spot.lineFrom;
    to = spot.lineTo;
  }
  const changes = state.changes({ from, to });
  const head = changes.mapPos(caret ?? state.selection.main.head, -1);
  view.dispatch({
    changes,
    selection: EditorSelection.cursor(head),
    effects: selectImage.of(null),
    scrollIntoView: true,
    userEvent: 'delete.image',
    annotations: isolateHistory.of('full'),
  });
  return true;
}

function imageNextTo(state: EditorState, n: number, dir: 1 | -1): ImageSpot | null {
  const doc = state.doc;
  let k = n + dir;
  while (k >= 1 && k <= doc.lines && BLANK.test(doc.line(k).text)) k += dir;
  if (k < 1 || k > doc.lines) return null;
  return imageOnLine(state, doc.line(k).from);
}

function deleteKey(forward: boolean): Command {
  return (view) => {
    const { state } = view;
    if (state.readOnly) return false;
    const selected = state.field(selectedField, false);
    if (selected !== null && selected !== undefined) return removeImage(view, selected);
    if (state.facet(marksMode) !== 'never' || state.selection.ranges.length > 1 || !state.selection.main.empty) return false;
    const head = state.selection.main.head;
    const line = state.doc.lineAt(head);
    if (BLANK.test(line.text)) return false;
    const atEdge = forward ? head === line.to : head === line.from || head === prefixEnd(state, line);
    if (!atEdge) return false;
    const spot = imageNextTo(state, line.number, forward ? 1 : -1);
    if (!spot) return false;
    view.dispatch({ effects: selectImage.of(spot.lineFrom) });
    return true;
  };
}

function passImages(forward: boolean): Command {
  return (view) => {
    const { state } = view;
    if (state.selection.ranges.length > 1) return false;
    const range = state.selection.main;
    if (!range.empty) return false;
    const line = state.doc.lineAt(range.head);
    const spot = imageNextTo(state, line.number, forward ? 1 : -1);
    if (!spot) return false;
    let moved;
    try {
      moved = view.moveVertically(range, forward);
    } catch {
      return false;
    }
    if (forward ? moved.head <= line.to && moved.head >= range.head : moved.head >= line.from && moved.head <= range.head) return false;
    if (state.facet(marksMode) !== 'never') {
      const head = forward ? spot.lineFrom : spot.lineTo;
      view.dispatch({ selection: EditorSelection.cursor(head, forward ? 1 : -1), scrollIntoView: true, userEvent: 'select' });
      return true;
    }
    let target = spot;
    for (let next = imageNextTo(state, state.doc.lineAt(target.lineFrom).number, forward ? 1 : -1); next; ) {
      target = next;
      next = imageNextTo(state, state.doc.lineAt(target.lineFrom).number, forward ? 1 : -1);
    }
    const n = state.doc.lineAt(target.lineFrom).number;
    let k = n + (forward ? 1 : -1);
    while (k >= 1 && k <= state.doc.lines && BLANK.test(state.doc.line(k).text)) k += forward ? 1 : -1;
    if (k < 1 || k > state.doc.lines) return false;
    const dest = state.doc.line(k);
    let head = forward ? dest.from : dest.to;
    const start = view.coordsAtPos(range.head, range.assoc || 1);
    const aim = view.coordsAtPos(head, forward ? 1 : -1);
    const left = view.contentDOM.getBoundingClientRect().left;
    const goal = range.goalColumn ?? (start ? start.left - left : undefined);
    if (aim && goal !== undefined && aim.bottom > aim.top) {
      const pos = view.posAtCoords({ x: left + goal, y: (aim.top + aim.bottom) / 2 }, false);
      head = Math.min(dest.to, Math.max(dest.from, pos));
    }
    view.dispatch({ selection: EditorSelection.cursor(head, forward ? 1 : -1, undefined, goal), scrollIntoView: true, userEvent: 'select' });
    return true;
  };
}

const deselect: Command = (view) => {
  if (view.state.field(selectedField, false) == null) return false;
  view.dispatch({ effects: selectImage.of(null) });
  return true;
};

export const imageCommands = { backspace: deleteKey(false), delete: deleteKey(true), down: passImages(true), up: passImages(false), escape: deselect };

const imageKeys: readonly KeyBinding[] = [
  { key: 'Backspace', run: imageCommands.backspace },
  { key: 'Delete', run: imageCommands.delete },
  { key: 'ArrowDown', run: imageCommands.down },
  { key: 'ArrowUp', run: imageCommands.up },
  { key: 'Escape', run: imageCommands.escape },
];

const imageTheme = EditorView.baseTheme({
  '.cm-image-source': { textIndent: '0 !important' },
  '.cm-image-src': {
    fontFamily: 'ui-monospace, "Cascadia Mono", "DejaVu Sans Mono", monospace',
    fontSize: '0.75em',
    color: 'var(--ink-3)',
  },
  '.cm-image': {
    display: 'block',
    margin: '0',
    padding: '0.7em 0 0.35em',
    textAlign: 'center',
    textIndent: '0',
    cursor: 'default',
    userSelect: 'none',
  },
  '.cm-image-img': {
    display: 'block',
    margin: '0 auto',
    width: 'auto',
    maxWidth: '100%',
    height: 'auto',
    maxHeight: '60vh',
    objectFit: 'contain',
    borderRadius: '2px',
    boxShadow: '0 0 0 1px var(--line-soft)',
  },
  '.cm-image-missing': {
    display: 'flex',
    flexDirection: 'column',
    alignItems: 'center',
    justifyContent: 'center',
    gap: '4px',
    minHeight: '96px',
    margin: '0 auto',
    padding: '18px 16px',
    border: '1px solid var(--line-soft)',
    borderRadius: '4px',
    fontFamily: 'var(--sans, system-ui), sans-serif',
    fontSize: '13px',
    lineHeight: '1.4',
    color: 'var(--ink-3)',
  },
  '.cm-image-file': { fontSize: '12px', overflowWrap: 'anywhere' },
  '.cm-image[data-selected="true"] .cm-image-img, .cm-image[data-selected="true"] .cm-image-missing': {
    outline: 'calc(var(--focus-ring-width) + 1px) solid var(--focus-ring)',
    outlineOffset: '3px',
  },
  '.cm-image-caption': { margin: '0.45em 0 0', lineHeight: '1.4' },
  '.cm-image-cap': {
    maxWidth: '100%',
    padding: '1px 6px',
    borderRadius: '4px',
    fontFamily: 'inherit',
    fontSize: '0.78em',
    fontStyle: 'italic',
    color: 'var(--ink-2)',
    background: 'transparent',
    overflowWrap: 'anywhere',
    cursor: 'text',
  },
  '.cm-image-cap.empty': { color: 'var(--ink-3)' },
  '.cm-image-cap:hover': { background: 'var(--bg-raise)' },
  '.cm-image-cap:focus-visible': { outline: 'var(--focus-ring-width) solid var(--focus-ring)' },
  '.cm-image-input': {
    width: 'min(100%, 420px)',
    padding: '2px 8px',
    background: 'var(--bg)',
    border: '1px solid color-mix(in oklch, var(--akari) 55%, var(--line))',
    borderRadius: '4px',
    outline: 'none',
    color: 'var(--ink)',
    fontFamily: 'inherit',
    fontSize: '0.78em',
    fontStyle: 'italic',
    textAlign: 'center',
  },
  '.cm-content .cm-image-input:focus::selection': {
    backgroundColor: 'var(--selection) !important',
  },
});

export const images: Extension = [
  contextField,
  selectedField,
  imagesField,
  Prec.highest(imeSafeKeymap(imageKeys)),
  EditorView.domEventHandlers({
    compositionstart(_e, view) {
      if (!view.state.field(imagesField).composing) view.dispatch({ effects: imageComposing.of(true) });
      return false;
    },
    mousedown(e, view) {
      if (view.state.field(selectedField, false) == null) return false;
      if (e.target instanceof Element && e.target.closest('figure.cm-image')) return false;
      view.dispatch({ effects: selectImage.of(null) });
      return false;
    },
    focusout(e, view) {
      if (view.state.field(selectedField, false) == null) return false;
      if (e.relatedTarget instanceof Node && view.dom.contains(e.relatedTarget)) return false;
      view.dispatch({ effects: selectImage.of(null) });
      return false;
    },
  }),
  imageTheme,
];
