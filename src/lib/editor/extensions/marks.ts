import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import {
  Annotation,
  CharCategory,
  EditorSelection,
  EditorState,
  Prec,
  RangeSet,
  Transaction,
  findClusterBreak,
  type ChangeSpec,
  type Extension,
  type Line,
  type SelectionRange,
} from '@codemirror/state';
import { Decoration, EditorView, type Command, type DecorationSet, type KeyBinding } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { contentStart } from '../format';
import { imeSafeKeymap } from '../ime';
import { criticDecorations } from './critic';
import { footnoteDecorations } from './footnote';
import { liveStyling, marksMode, type MarksMode } from './live';
import { hardBreakBefore } from './paragraphs';

const ownEdit = Annotation.define<boolean>();

const atomCache = new WeakMap<DecorationSet, { critic: DecorationSet; footnote: DecorationSet; set: RangeSet<Decoration> }>();

function hiddenSet(view: EditorView): RangeSet<Decoration> {
  const decos = view.plugin(liveStyling)?.decorations ?? Decoration.none;
  const critic = view.plugin(criticDecorations)?.decorations ?? Decoration.none;
  const footnote = view.plugin(footnoteDecorations)?.decorations ?? Decoration.none;
  const hit = atomCache.get(decos);
  if (hit && hit.critic === critic && hit.footnote === footnote) return hit.set;
  const ranges: ReturnType<Decoration['range']>[] = [];
  for (const source of [decos, critic, footnote]) {
    source.between(0, view.state.doc.length, (from, to, deco) => {
      if (to > from && deco.spec.live) ranges.push(deco.range(from, to));
    });
  }
  const set = Decoration.set(ranges, true);
  atomCache.set(decos, { critic, footnote, set });
  return set;
}

function hiddenAt(view: EditorView, pos: number, dir: 1 | -1): { from: number; to: number; widget: boolean } | null {
  let hit: { from: number; to: number; widget: boolean } | null = null;
  hiddenSet(view).between(pos, pos, (from, to, deco) => {
    if (dir > 0 ? from === pos : to === pos) {
      hit = { from, to, widget: deco.spec.live !== 'hide' };
      return false;
    }
  });
  return hit;
}

const DEF_START = /^ {0,3}\[\^[\p{L}\p{N}_-]+\]: ?/u;

function definitionTextStart(state: EditorState, line: Line, force = false): number | null {
  const m = DEF_START.exec(line.text);
  if (!m) return null;
  const tree = (force ? ensureSyntaxTree(state, line.to, 50) : null) ?? syntaxTree(state);
  for (let n: SyntaxNode | null = tree.resolveInner(line.from + m[0].length - 1, 1); n; n = n.parent) {
    if (n.name === 'FootnoteDefinition') return n.from === line.from + m[0].length - m[0].trimStart().length ? line.from + m[0].length : null;
  }
  return null;
}

export function prefixEnd(state: EditorState, line: Line, force = false): number {
  return definitionTextStart(state, line, force) ?? contentStart(state, line, { heading: true, ordered: false, force });
}

function isWholeDoc(state: EditorState, selection: EditorSelection): boolean {
  return selection.ranges.length === 1 && !selection.main.empty && selection.main.from === 0 && selection.main.to === state.doc.length;
}

export function clampSelectionPastPrefixes(state: EditorState, force = false): EditorSelection | null {
  if (state.facet(marksMode) !== 'never' || isWholeDoc(state, state.selection)) return null;
  let moved = false;
  const ranges = state.selection.ranges.map((r) => {
    const fix = (pos: number) => {
      const line = state.doc.lineAt(pos);
      const start = prefixEnd(state, line, force);
      if (pos >= line.from && pos < start) {
        moved = true;
        return start;
      }
      return pos;
    };
    return r.empty ? EditorSelection.cursor(fix(r.head), r.assoc) : EditorSelection.range(fix(r.anchor), fix(r.head));
  });
  return moved ? EditorSelection.create(ranges, state.selection.mainIndex) : null;
}

function visibleStep(view: EditorView, pos: number, forward: boolean): { pos: number; text: string } {
  const { state } = view;
  const line = state.doc.lineAt(pos);
  let p = pos;
  if (forward) {
    for (let h = hiddenAt(view, p, 1); h && !h.widget; h = hiddenAt(view, p, 1)) p = h.to;
    if (p >= line.to) return crossLine(view, line, true, pos);
    const w = hiddenAt(view, p, 1);
    const to = w ? w.to : line.from + findClusterBreak(line.text, p - line.from, true);
    return { pos: to, text: state.sliceDoc(p, to) };
  }
  for (let h = hiddenAt(view, p, -1); h && !h.widget; h = hiddenAt(view, p, -1)) p = h.from;
  if (p <= Math.max(line.from, prefixEnd(state, line))) return crossLine(view, line, false, pos);
  const w = hiddenAt(view, p, -1);
  const from = w ? w.from : line.from + findClusterBreak(line.text, p - line.from, false);
  return { pos: from, text: state.sliceDoc(from, p) };
}

function crossLine(view: EditorView, line: Line, forward: boolean, pos: number): { pos: number; text: string } {
  const { state } = view;
  if (forward ? line.number === state.doc.lines : line.number === 1) return { pos, text: '' };
  const moved = view.moveByChar(EditorSelection.cursor(forward ? line.to : line.from), forward).head;
  const target = state.doc.lineAt(moved);
  return { pos: forward ? Math.max(moved, prefixEnd(state, target)) : moved, text: '\n' };
}

function groupStep(view: EditorView, pos: number, forward: boolean): number {
  const categorize = view.state.charCategorizer(pos);
  let cat: CharCategory | null = null;
  let p = pos;
  for (let guard = 0; guard < 10_000; guard++) {
    const step = visibleStep(view, p, forward);
    if (step.pos === p) break;
    if (step.text === '\n') return cat === null ? step.pos : p;
    const next = categorize(step.text);
    if (cat === null || cat === CharCategory.Space) cat = next;
    else if (next !== cat) break;
    p = step.pos;
  }
  return p;
}

function moveBy(how: (view: EditorView, range: SelectionRange) => number, extend: boolean): Command {
  return (view) => {
    const { state } = view;
    const ranges = state.selection.ranges.map((r) => {
      const head = how(view, r);
      return extend ? EditorSelection.range(r.anchor, head) : EditorSelection.cursor(head, head < r.head ? 1 : -1);
    });
    const selection = EditorSelection.create(ranges, state.selection.mainIndex);
    if (selection.eq(state.selection)) return true;
    view.dispatch({ selection, scrollIntoView: true, userEvent: 'select' });
    return true;
  };
}

const charStep = (forward: boolean, extend: boolean) =>
  moveBy((view, r) => (!extend && !r.empty ? (forward ? r.to : r.from) : visibleStep(view, r.head, forward).pos), extend);

const wordStep = (forward: boolean, extend: boolean) => moveBy((view, r) => groupStep(view, r.head, forward), extend);

const lineEdge = (forward: boolean, extend: boolean) =>
  moveBy((view, r) => {
    const line = view.state.doc.lineAt(r.head);
    let head = forward ? line.to : line.from;
    try {
      head = view.moveToLineBoundary(EditorSelection.cursor(r.head), forward, true).head;
    } catch {
    }
    if (forward) {
      if (head < line.to && view.state.doc.lineAt(head).number === line.number && atLineEdge(view, head, line, true)) head = line.to;
    } else {
      const start = prefixEnd(view.state, line);
      if (head < start || view.state.doc.lineAt(head).number !== line.number || atLineEdge(view, head, line, false)) head = start;
    }
    return head;
  }, extend);

interface Pair {
  open: { from: number; to: number };
  close: { from: number; to: number };
  mid?: { from: number; to: number };
}

const CRITIC_PAIRED = new Set(['CriticInsert', 'CriticDelete', 'CriticHighlight', 'CriticSubstitute']);
const PAIRED = new Set(['Emphasis', 'StrongEmphasis', 'Strikethrough', 'InlineCode', 'Link', 'Autolink', 'Furigana', ...CRITIC_PAIRED]);
const MARK_OF: Record<string, string> = {
  Emphasis: 'EmphasisMark',
  StrongEmphasis: 'EmphasisMark',
  Strikethrough: 'StrikethroughMark',
  InlineCode: 'CodeMark',
  Autolink: 'LinkMark',
};

function furiganaPair(node: SyntaxNode): Pair | null {
  const marks: SyntaxNode[] = [];
  for (let c = node.firstChild; c; c = c.nextSibling) if (c.name === 'FuriganaMark') marks.push(c);
  if (marks.length < 3 || marks[0].from !== node.from) return null;
  return { open: { from: marks[0].from, to: marks[0].to }, close: { from: marks[1].from, to: node.to } };
}

function pairOf(node: SyntaxNode): Pair | null {
  if (CRITIC_PAIRED.has(node.name)) {
    const marks = node.getChildren('CriticMark');
    if (marks.length < 2) return null;
    const arrow = node.getChild('CriticArrow');
    const [open, close] = [marks[0], marks[marks.length - 1]];
    return { open: { from: open.from, to: open.to }, close: { from: close.from, to: close.to }, mid: arrow ? { from: arrow.from, to: arrow.to } : undefined };
  }
  if (node.name === 'Furigana') return furiganaPair(node);
  if (node.name === 'Link') {
    const marks: SyntaxNode[] = [];
    for (let c = node.firstChild; c; c = c.nextSibling) if (c.name === 'LinkMark') marks.push(c);
    if (marks.length < 2 || marks[0].from !== node.from) return null;
    return { open: { from: marks[0].from, to: marks[0].to }, close: { from: marks[1].from, to: node.to } };
  }
  const first = node.firstChild;
  const last = node.lastChild;
  const mark = MARK_OF[node.name];
  if (!first || !last || first === last || first.name !== mark || last.name !== mark) return null;
  if (first.from !== node.from || last.to !== node.to) return null;
  return { open: { from: first.from, to: first.to }, close: { from: last.from, to: last.to } };
}

function pairsAround(state: EditorState, from: number, to: number): Pair[] {
  const out: Pair[] = [];
  syntaxTree(state).iterate({
    from,
    to,
    enter(ref) {
      if (!PAIRED.has(ref.name) || ref.to < from || ref.from > to) return;
      const pair = pairOf(ref.node);
      if (pair) out.push(pair);
    },
  });
  return out.sort((a, b) => a.close.to - a.open.from - (b.close.to - b.open.from));
}

function commentsAround(state: EditorState, from: number, to: number): { from: number; to: number; highlight: Pair | null }[] {
  const out: { from: number; to: number; highlight: Pair | null }[] = [];
  syntaxTree(state).iterate({
    from,
    to,
    enter(ref) {
      if (ref.name !== 'CriticComment') return;
      const prev = ref.node.prevSibling;
      const highlight = prev && prev.name === 'CriticHighlight' && prev.to === ref.from ? pairOf(prev) : null;
      out.push({ from: ref.from, to: ref.to, highlight });
      return false;
    },
  });
  return out;
}

function setMaskRange(gone: Uint8Array, winFrom: number, winTo: number, r: { from: number; to: number }, val: 0 | 1) {
  for (let p = Math.max(r.from, winFrom); p < Math.min(r.to, winTo); p++) gone[p - winFrom] = val;
}

function setPairMask(
  gone: Uint8Array,
  winFrom: number,
  winTo: number,
  pair: ReturnType<typeof pairsAround>[number],
  val: 0 | 1,
) {
  setMaskRange(gone, winFrom, winTo, pair.open, val);
  setMaskRange(gone, winFrom, winTo, pair.close, val);
  if (pair.mid) setMaskRange(gone, winFrom, winTo, pair.mid, val);
}

function dropEmptiedPrefix(gone: Uint8Array, winFrom: number, winTo: number, firstFrom: number, from: number) {
  for (let p = from; p < winTo; p++) if (!gone[p - winFrom]) return;
  setMaskRange(gone, winFrom, winTo, { from: firstFrom, to: from }, 1);
}

function isPairEmptied(
  pair: ReturnType<typeof pairsAround>[number],
  gone: Uint8Array,
  winFrom: number,
  from: number,
  insert: string,
): boolean {
  if (pair.open.to >= pair.close.from || (insert && pair.open.to <= from && from <= pair.close.from)) return false;
  for (let p = pair.open.to; p < pair.close.from; p++) {
    if (pair.mid && p >= pair.mid.from && p < pair.mid.to) continue;
    if (!gone[p - winFrom]) return false;
  }
  return true;
}

function maskToChanges(gone: Uint8Array, winFrom: number, winTo: number, from: number, insert: string): ChangeSpec[] {
  const changes: { from: number; to: number; insert: string }[] = [];
  for (let p = winFrom; p < winTo; p++) {
    if (!gone[p - winFrom]) continue;
    const start = p;
    while (p < winTo && gone[p - winFrom]) p++;
    changes.push({ from: start, to: p, insert: '' });
  }
  if (insert) {
    const at = changes.find((c) => c.from === from);
    if (at) at.insert = insert;
    else changes.push({ from, to: from, insert });
  }
  return changes.sort((a, b) => a.from - b.from);
}

export function visibleDeletion(state: EditorState, from: number, to: number, insert = '', emptied = false): ChangeSpec[] {
  const first = state.doc.lineAt(from);
  const pre = prefixEnd(state, first);
  from = Math.min(to, Math.max(from, pre));
  const winFrom = first.from;
  const winTo = state.doc.lineAt(to).to;
  const pairs = pairsAround(state, winFrom, winTo).filter((p) => p.open.from <= winTo && p.close.to >= winFrom);
  const gone = new Uint8Array(winTo - winFrom);
  for (let p = from; p < to; p++) gone[p - winFrom] = 1;
  const inside = (r: { from: number; to: number }) => r.from >= from && r.to <= to;
  for (const pair of pairs) {
    if (!(inside(pair.open) && inside(pair.close))) setPairMask(gone, winFrom, winTo, pair, 0);
  }
  for (const c of commentsAround(state, winFrom, winTo)) {
    const dropComment = inside(c) && (!c.highlight || (inside(c.highlight.open) && inside(c.highlight.close)));
    setMaskRange(gone, winFrom, winTo, c, dropComment ? 1 : 0);
  }
  for (const pair of pairs) {
    if (isPairEmptied(pair, gone, winFrom, from, insert)) setPairMask(gone, winFrom, winTo, pair, 1);
  }
  if (emptied && !insert && pre > first.from && from === pre) dropEmptiedPrefix(gone, winFrom, winTo, first.from, from);
  return maskToChanges(gone, winFrom, winTo, from, insert);
}

function apply(view: EditorView, changes: ChangeSpec[], userEvent: string, caretAt?: (map: (pos: number) => number) => number): boolean {
  const { state } = view;
  const set = state.changes(changes);
  if (set.empty) return true;
  const head = caretAt ? caretAt((p) => set.mapPos(p, -1)) : set.mapPos(state.selection.main.head, -1);
  view.dispatch({
    changes: set,
    selection: EditorSelection.cursor(head),
    scrollIntoView: true,
    userEvent,
    annotations: ownEdit.of(true),
  });
  return true;
}

function blankRun(state: EditorState, n: number, dir: 1 | -1): number {
  let k = 0;
  for (let m = n + dir; m >= 1 && m <= state.doc.lines && /^[ \t]*$/.test(state.doc.line(m).text); m += dir) k++;
  return k;
}

function join(view: EditorView, line: Line, forward: boolean, event: string): boolean {
  const { state } = view;
  const doc = state.doc;
  const blanks = blankRun(state, line.number, forward ? 1 : -1);
  if (forward ? line.number + blanks >= doc.lines : line.number - blanks <= 1) return false;
  if (blanks >= 2) {
    const a = doc.line(line.number + (forward ? 1 : -blanks));
    const b = doc.line(line.number + (forward ? blanks : -1));
    return apply(view, [{ from: a.to, to: b.to }], event, (map) => map(forward ? line.to : line.from));
  }
  const other = doc.line(line.number + (forward ? blanks + 1 : -(blanks + 1)));
  const upper = forward ? line.to : other.to;
  const from = hardBreakBefore(state, upper) ?? upper;
  if (forward) return apply(view, [{ from, to: prefixEnd(state, other) }], event, () => from);
  return apply(view, [{ from, to: line.from }], event, () => from);
}

function atLineEdge(view: EditorView, pos: number, line: Line, forward: boolean): boolean {
  let p = pos;
  if (forward) {
    for (let h = hiddenAt(view, p, 1); h && !h.widget; h = hiddenAt(view, p, 1)) p = h.to;
    return p >= line.to;
  }
  for (let h = hiddenAt(view, p, -1); h && !h.widget; h = hiddenAt(view, p, -1)) p = h.from;
  return p <= Math.max(line.from, prefixEnd(view.state, line));
}

const deleteChar =
  (forward: boolean, byGroup: boolean): Command =>
  (view) => {
    const { state } = view;
    if (state.readOnly || state.selection.ranges.length > 1) return false;
    const event = forward ? 'delete.forward' : 'delete.backward';
    const r = state.selection.main;
    if (!r.empty) return apply(view, visibleDeletion(state, r.from, r.to, '', true), 'delete.selection', (map) => map(r.from));
    const line = state.doc.lineAt(r.head);
    const start = prefixEnd(state, line);
    if (!forward && start > line.from && r.head === start) {
      if (definitionTextStart(state, line) === start) return true;
      return apply(view, [{ from: line.from, to: start }], event, () => line.from);
    }
    if (atLineEdge(view, r.head, line, forward)) return join(view, line, forward, event);
    const target = byGroup ? groupStep(view, r.head, forward) : visibleStep(view, r.head, forward).pos;
    const [from, to] = forward ? [r.head, Math.min(target, line.to)] : [Math.max(target, start), r.head];
    return apply(view, visibleDeletion(state, from, to), event, (map) => map(r.head));
  };

const keepPrefixes = EditorState.transactionFilter.of((tr) => {
  if (!tr.selection || tr.isUserEvent('input.type.compose') || tr.isUserEvent('select.all')) return tr;
  const state = tr.state;
  if (isWholeDoc(state, tr.selection)) return tr;
  let moved = false;
  const ranges = tr.selection.ranges.map((r) => {
    const fix = (pos: number) => {
      const line = state.doc.lineAt(pos);
      const start = prefixEnd(state, line);
      if (pos >= line.from && pos < start) {
        moved = true;
        return start;
      }
      return pos;
    };
    return r.empty ? EditorSelection.cursor(fix(r.head), r.assoc) : EditorSelection.range(fix(r.anchor), fix(r.head));
  });
  if (!moved) return tr;
  return [tr, { selection: EditorSelection.create(ranges, tr.selection.mainIndex), sequential: true }];
});

const replaceVisible = EditorState.transactionFilter.of((tr) => {
  if (!tr.docChanged || tr.annotation(ownEdit) || tr.isUserEvent('input.type.compose')) return tr;
  if (!(tr.isUserEvent('input.type') || tr.isUserEvent('input.paste') || tr.isUserEvent('delete.cut') || tr.isUserEvent('delete.selection'))) return tr;
  const start = tr.startState;
  if (start.selection.ranges.length !== 1 || start.selection.main.empty) return tr;
  const { from, to } = start.selection.main;
  let within = true;
  tr.changes.iterChangedRanges((a, b) => {
    if (a < from || b > to) within = false;
  });
  if (!within) return tr;
  const inserted = tr.newDoc.sliceString(tr.changes.mapPos(from, -1), tr.changes.mapPos(to, 1), start.lineBreak);
  const changes = visibleDeletion(start, from, to, inserted, true);
  const set = start.changes(changes);
  if (set.desc.newLength === tr.changes.desc.newLength && start.update({ changes: set }).newDoc.eq(tr.newDoc)) return tr;
  const caret = set.mapPos(Math.max(from, prefixEnd(start, start.doc.lineAt(from))), -1) + start.toText(inserted).length;
  return {
    changes: set,
    selection: EditorSelection.cursor(caret),
    scrollIntoView: true,
    userEvent: tr.annotation(Transaction.userEvent),
    annotations: ownEdit.of(true),
  };
});

const copyPrefix = EditorView.clipboardOutputFilter.of((text, state) => {
  const { ranges, main } = state.selection;
  if (ranges.length !== 1 || main.empty) return text;
  const line = state.doc.lineAt(main.from);
  const start = prefixEnd(state, line);
  if (start === line.from || main.from !== start || main.to < line.to || text !== state.sliceDoc(main.from, main.to)) return text;
  return state.sliceDoc(line.from, start) + text;
});

const neverKeys: readonly KeyBinding[] = [
  { key: 'ArrowRight', run: charStep(true, false), shift: charStep(true, true) },
  { key: 'ArrowLeft', run: charStep(false, false), shift: charStep(false, true) },
  { key: 'Mod-ArrowRight', mac: 'Alt-ArrowRight', run: wordStep(true, false), shift: wordStep(true, true) },
  { key: 'Mod-ArrowLeft', mac: 'Alt-ArrowLeft', run: wordStep(false, false), shift: wordStep(false, true) },
  { mac: 'Mod-ArrowRight', run: lineEdge(true, false), shift: lineEdge(true, true) },
  { mac: 'Mod-ArrowLeft', run: lineEdge(false, false), shift: lineEdge(false, true) },
  { key: 'Home', run: lineEdge(false, false), shift: lineEdge(false, true) },
  { key: 'End', run: lineEdge(true, false), shift: lineEdge(true, true) },
  { key: 'Backspace', run: deleteChar(false, false) },
  { key: 'Delete', run: deleteChar(true, false) },
  { key: 'Mod-Backspace', mac: 'Alt-Backspace', run: deleteChar(false, true) },
  { key: 'Mod-Delete', mac: 'Alt-Delete', run: deleteChar(true, true) },
];

export const marksCommands = {
  right: charStep(true, false),
  left: charStep(false, false),
  shiftRight: charStep(true, true),
  shiftLeft: charStep(false, true),
  wordRight: wordStep(true, false),
  wordLeft: wordStep(false, false),
  home: lineEdge(false, false),
  end: lineEdge(true, false),
  shiftHome: lineEdge(false, true),
  shiftEnd: lineEdge(true, true),
  backspace: deleteChar(false, false),
  delete: deleteChar(true, false),
  wordBackspace: deleteChar(false, true),
  wordDelete: deleteChar(true, true),
};

const extensions = (mode: MarksMode): Extension => [
  marksMode.of(mode),
  EditorView.editorAttributes.of({ 'data-marks': mode }),
  mode === 'never'
    ? [Prec.high(imeSafeKeymap(neverKeys)), EditorView.atomicRanges.of(hiddenSet), keepPrefixes, replaceVisible, copyPrefix]
    : [],
];

export const marksFor: Record<MarksMode, Extension> = {
  'active-line': extensions('active-line'),
  never: extensions('never'),
};
