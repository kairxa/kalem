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
  type Line,
  type Range,
  type SelectionRange,
  type Transaction,
} from '@codemirror/state';
import { Decoration, EditorView, type Command, type DecorationSet, type KeyBinding } from '@codemirror/view';
import { resolveAsset } from '../../assets';
import { comicMode } from './comicMode';
import { imeRebuild, imeSafeKeymap } from '../ime';
import {
  BLANK,
  captionText,
  deleteImageRange,
  escapeCaption,
  fileOf,
  findImages,
  imageNextTo,
  imageOnLine,
  type ImageSpot,
} from './imageSpots';
import {
  ImageWidget,
  clearBrokenImages,
  imageRefresh,
  imageTheme,
  isBrokenImage,
  openCaptionAt,
  selectImage,
  type ImageInfo,
} from './imageWidget';
import { activeLines, marksMode } from './live';
import { prefixEnd } from './marks';

export { captionText, escapeCaption, findImages, openCaptionAt };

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

export function setImageHost(next: ImageHost | null): void {
  host = next ?? NO_HOST;
  srcCache.clear();
  clearBrokenImages();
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
  if (isBrokenImage(key)) return { ...base, state: 'error' };
  const known = host.asset(asset);
  if (!known) return { ...base, state: 'missing' };
  let url = srcCache.get(key);
  if (url === undefined) {
    url = host.src(asset);
    srcCache.set(key, url);
  }
  return { ...base, state: 'loaded', url, width: known.width, height: known.height };
}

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
  if (a.facet(comicMode) !== b.facet(comicMode)) return true;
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

function nextComposing(value: Images, tr: Transaction): { composing: boolean; rebuild: boolean; compose: boolean } {
  let composing = value.composing;
  for (const e of tr.effects) if (e.is(imageComposing)) composing = e.value;
  const rebuild = tr.effects.some((e) => e.is(imeRebuild));
  const compose = tr.isUserEvent('input.type.compose');
  if (rebuild || (!compose && ENDS_COMPOSITION.some((ev) => tr.isUserEvent(ev)))) composing = false;
  return { composing, rebuild, compose };
}

function isQuietTyping(tr: Transaction, value: Images): boolean {
  return tr.docChanged && plainTyping(tr) && !touchesImage(tr, value.atoms) && !touchesImage(tr, value.lines);
}

const imagesField = StateField.define<Images>({
  create: buildImages,
  update(value, tr) {
    const { composing, rebuild, compose } = nextComposing(value, tr);
    if (composing || compose) {
      const pending = value.pending || needsRebuild(tr);
      if (!tr.docChanged && composing === value.composing && pending === value.pending) return value;
      return { ...mapped(value, tr), composing: true, pending };
    }
    if (value.pending || rebuild || needsRebuild(tr, isQuietTyping(tr, value))) {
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
  const changes = state.changes(deleteImageRange(state.doc, spot));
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

function stayedOnLine(movedHead: number, rangeHead: number, line: Line, forward: boolean): boolean {
  return forward ? movedHead <= line.to && movedHead >= rangeHead : movedHead >= line.from && movedHead <= rangeHead;
}

function destinationLineAfterImages(state: EditorState, spot: ImageSpot, dir: 1 | -1): Line | null {
  let target = spot;
  for (let next = imageNextTo(state, state.doc.lineAt(target.lineFrom).number, dir); next; ) {
    target = next;
    next = imageNextTo(state, state.doc.lineAt(target.lineFrom).number, dir);
  }
  let k = state.doc.lineAt(target.lineFrom).number + dir;
  while (k >= 1 && k <= state.doc.lines && BLANK.test(state.doc.line(k).text)) k += dir;
  return k < 1 || k > state.doc.lines ? null : state.doc.line(k);
}

function aimAtLine(view: EditorView, range: SelectionRange, dest: Line, forward: boolean): { head: number; goal: number | undefined } {
  let head = forward ? dest.from : dest.to;
  const start = view.coordsAtPos(range.head, range.assoc || 1);
  const aim = view.coordsAtPos(head, forward ? 1 : -1);
  const left = view.contentDOM.getBoundingClientRect().left;
  const goal = range.goalColumn ?? (start ? start.left - left : undefined);
  if (aim && goal !== undefined && aim.bottom > aim.top) {
    const pos = view.posAtCoords({ x: left + goal, y: (aim.top + aim.bottom) / 2 }, false);
    head = Math.min(dest.to, Math.max(dest.from, pos));
  }
  return { head, goal };
}

function passImages(forward: boolean): Command {
  return (view) => {
    const { state } = view;
    if (state.selection.ranges.length > 1) return false;
    const range = state.selection.main;
    if (!range.empty) return false;
    const line = state.doc.lineAt(range.head);
    const dir: 1 | -1 = forward ? 1 : -1;
    const spot = imageNextTo(state, line.number, dir);
    if (!spot) return false;
    let moved: SelectionRange;
    try {
      moved = view.moveVertically(range, forward);
    } catch {
      return false;
    }
    if (stayedOnLine(moved.head, range.head, line, forward)) return false;
    if (state.facet(marksMode) !== 'never') {
      const head = forward ? spot.lineFrom : spot.lineTo;
      view.dispatch({ selection: EditorSelection.cursor(head, dir), scrollIntoView: true, userEvent: 'select' });
      return true;
    }
    const dest = destinationLineAfterImages(state, spot, dir);
    if (!dest) return false;
    const { head, goal } = aimAtLine(view, range, dest, forward);
    view.dispatch({ selection: EditorSelection.cursor(head, dir, undefined, goal), scrollIntoView: true, userEvent: 'select' });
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
