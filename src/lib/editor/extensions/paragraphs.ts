import { isolateHistory } from '@codemirror/commands';
import { insertNewlineContinueMarkupCommand } from '@codemirror/lang-markdown';
import { syntaxTree } from '@codemirror/language';
import { EditorSelection, Facet, RangeSet, RangeValue, type EditorState, type Range, type Text } from '@codemirror/state';
import { Decoration, EditorView, type Command, type DecorationSet, type KeyBinding } from '@codemirror/view';
import type { SyntaxNode, Tree } from '@lezer/common';
import type { ParagraphStyle } from '../../stores/settings.svelte';
import { imeSafeDecorations } from '../ime';
import { comicMode } from './comicMode';

const paragraphStyle = Facet.define<ParagraphStyle, ParagraphStyle>({
  combine: (values) => values[0] ?? 'book',
});

const BLANK = /^[ \t]*$/;
const isBlank = (doc: Text, n: number) => BLANK.test(doc.line(n).text);

const KEEP_ENTER = new Set(['ListItem', 'BulletList', 'OrderedList', 'Blockquote', 'FencedCode', 'CodeBlock', 'HTMLBlock', 'CommentBlock', 'Table']);

function inside(tree: Tree, pos: number, names: Set<string>): boolean {
  for (let n: SyntaxNode | null = tree.resolveInner(pos, -1); n; n = n.parent) if (names.has(n.name)) return true;
  return false;
}

const BREAK_SPEC = { scrollIntoView: true, userEvent: 'input', annotations: isolateHistory.of('after') };

const insertParagraph: Command = (view) => {
  const { state } = view;
  const tree = syntaxTree(state);
  if (state.selection.ranges.some((r) => inside(tree, r.from, KEEP_ENTER))) return false;
  const br = state.lineBreak;
  if (state.facet(comicMode)) {
    const tr = state.changeByRange((r) => ({
      changes: { from: r.from, to: r.to, insert: br },
      range: EditorSelection.cursor(r.from + state.toText(br).length),
    }));
    view.dispatch(state.update(tr, BREAK_SPEC));
    return true;
  }
  const tr = state.changeByRange((r) => {
    const line = state.doc.lineAt(r.from);
    const blank = BLANK.test(line.text);
    const insert = blank && r.empty ? br : br + br;
    const atStart = r.empty && !blank && r.from === line.from && line.number > 1 && isBlank(state.doc, line.number - 1);
    const caret = atStart ? r.from : r.from + state.toText(insert).length;
    return { changes: { from: r.from, to: r.to, insert }, range: EditorSelection.cursor(caret) };
  });
  view.dispatch(state.update(tr, BREAK_SPEC));
  return true;
};

const CODE = new Set(['FencedCode', 'CodeBlock', 'HTMLBlock', 'CommentBlock']);

const COMIC_CONT_LINE_RE = /^(?:[ \t]{2,3}\S|[^\s#>-][^:\uFF1A\n]{0,40}[:\uFF1A]\s|\s*SFX[:\uFF1A]\s|\s*CAP[:\uFF1A]\s|\s*CAPTION[:\uFF1A]\s|\s*\[[^\]]+\]\s+\S+[:\uFF1A]\s)/;

const insertHardBreak: Command = (view) => {
  const { state } = view;
  const tree = syntaxTree(state);
  if (state.selection.ranges.some((r) => inside(tree, r.from, CODE))) return false;
  if (state.facet(comicMode)) {
    const br = state.lineBreak;
    const tr = state.changeByRange((r) => {
      const line = state.doc.lineAt(r.from);
      const insert = COMIC_CONT_LINE_RE.test(line.text) ? `${br}  ` : br;
      return {
        changes: { from: r.from, to: r.to, insert },
        range: EditorSelection.cursor(r.from + state.toText(insert).length),
      };
    });
    view.dispatch(state.update(tr, BREAK_SPEC));
    return true;
  }
  const insert = '\\' + state.lineBreak;
  const tr = state.changeByRange((r) => ({
    changes: { from: r.from, to: r.to, insert },
    range: EditorSelection.cursor(r.from + state.toText(insert).length),
  }));
  view.dispatch(state.update(tr, BREAK_SPEC));
  return true;
};

const continueMarkup: Command = insertNewlineContinueMarkupCommand({ nonTightLists: false });

function crossVertically(forward: boolean, extend: boolean): Command {
  return (view) => {
    const { state } = view;
    if (state.selection.ranges.length > 1) return false;
    const range = state.selection.main;
    if (!extend && !range.empty) return false;
    const moved = view.moveVertically(range, forward);
    let crossed: { from: number; to: number } | null = null;
    separatorsOf(view).between(Math.min(range.head, moved.head), Math.max(range.head, moved.head), (from, to) => {
      if (forward ? range.head <= from && moved.head === to : range.head >= to && moved.head === from) crossed = { from, to };
    });
    if (!crossed) return false;
    const { from, to } = crossed;
    const start = view.coordsAtPos(range.head, range.assoc || (forward ? 1 : -1));
    const aim = forward ? view.coordsAtPos(to, 1) : view.coordsAtPos(from, -1);
    if (!start || !aim) return false;
    const left = view.contentDOM.getBoundingClientRect().left;
    const goal = range.goalColumn ?? start.left - left;
    const pos = view.posAtCoords({ x: left + goal, y: (aim.top + aim.bottom) / 2 }, false);
    const head = forward ? Math.max(pos, to) : Math.min(pos, from);
    const sel = extend ? EditorSelection.range(range.anchor, head, goal) : EditorSelection.cursor(head, forward ? 1 : -1, undefined, goal);
    view.dispatch({ selection: sel, scrollIntoView: true, userEvent: 'select' });
    return true;
  };
}

function trimRun(forward: boolean): Command {
  return (view) => {
    const { state } = view;
    if (state.selection.ranges.length > 1 || !state.selection.main.empty) return false;
    const head = state.selection.main.head;
    let run: { from: number; to: number } | null = null;
    separatorsOf(view).between(head, head, (from, to) => {
      if (forward ? from === head : to === head) run = { from, to };
    });
    if (!run) return false;
    const { from, to } = run;
    const doc = state.doc;
    const first = doc.lineAt(from + 1);
    const last = doc.lineAt(to - 1);
    if (first.number === last.number) return false;
    view.dispatch({
      changes: { from: first.to, to: last.to },
      scrollIntoView: true,
      userEvent: forward ? 'delete.forward' : 'delete.backward',
    });
    return true;
  };
}

export function hardBreakBefore(state: EditorState, lineEnd: number): number | null {
  let start: number | null = null;
  syntaxTree(state).iterate({
    from: Math.max(0, lineEnd - 1),
    to: lineEnd,
    enter: (n) => {
      if (n.name === 'HardBreak' && n.from < lineEnd && n.to > lineEnd) start = n.from;
    },
  });
  return start;
}

export function joinHardBreak(forward: boolean): Command {
  return (view) => {
    const { state } = view;
    if (state.readOnly || state.selection.ranges.length > 1 || !state.selection.main.empty) return false;
    const head = state.selection.main.head;
    const line = state.doc.lineAt(head);
    if (forward ? head !== line.to || line.number === state.doc.lines : head !== line.from || line.number === 1) return false;
    const end = forward ? line.to : state.doc.line(line.number - 1).to;
    const start = hardBreakBefore(state, end);
    if (start === null) return false;
    view.dispatch({
      changes: { from: start, to: end + 1 },
      selection: EditorSelection.cursor(start),
      scrollIntoView: true,
      userEvent: forward ? 'delete.forward' : 'delete.backward',
    });
    return true;
  };
}

export const paragraphKeymap: readonly KeyBinding[] = [
  { key: 'Enter', run: insertParagraph, shift: insertHardBreak },
  { key: 'Enter', run: continueMarkup },
  { key: 'Backspace', run: trimRun(false) },
  { key: 'Delete', run: trimRun(true) },
  { key: 'Backspace', run: joinHardBreak(false) },
  { key: 'Delete', run: joinHardBreak(true) },
  { key: 'ArrowDown', run: crossVertically(true, false), shift: crossVertically(true, true) },
  { key: 'ArrowUp', run: crossVertically(false, false), shift: crossVertically(false, true) },
];

export function heldLines(state: EditorState): number[] {
  const out = new Set<number>();
  for (const r of state.selection.ranges) {
    for (const pos of r.empty ? [r.head] : [r.anchor, r.head]) {
      const line = state.doc.lineAt(pos);
      if (BLANK.test(line.text)) out.add(line.number);
    }
  }
  return [...out].sort((a, b) => a - b);
}

function pendingLine(doc: Text): number | null {
  const n = doc.lines;
  return n >= 3 && isBlank(doc, n) && isBlank(doc, n - 1) ? n : null;
}

const sameLines = (a: number[], b: number[]) => a.length === b.length && a.every((n, i) => n === b[i]);

const GAP = Decoration.line({ class: 'cm-para-gap' });
const GAP_BLOCK = Decoration.line({ class: 'cm-para-gap', attributes: { 'data-gap': 'block' } });
const INDENT = Decoration.line({ class: 'cm-para-indent' });

interface Separator {
  first: number;
  last: number;
}

function separatorAt(state: EditorState, tree: Tree, n: number, held: Set<number>): Separator | null {
  const doc = state.doc;
  const gapLine = (k: number) => k >= 1 && k <= doc.lines && !held.has(k) && isBlank(doc, k);
  if (!gapLine(n)) return null;
  let first = n;
  let last = n;
  while (gapLine(first - 1)) first--;
  while (gapLine(last + 1)) last++;
  if (first === 1 || last === doc.lines) return null;
  if (tree.resolveInner(doc.line(first).from, 1).name !== 'Document') return null;
  if (tree.resolveInner(doc.line(last).to, -1).name !== 'Document') return null;
  return { first, last };
}

const heldBlank = (doc: Text, held: Set<number>, k: number) => held.has(k) && k >= 1 && k <= doc.lines && isBlank(doc, k);

function blockName(node: SyntaxNode | null | undefined): string | undefined {
  if (!node) return undefined;
  if (node.name !== 'Paragraph') return node.name;
  const img = node.firstChild;
  return img && img.name === 'Image' && !img.nextSibling && img.from === node.from && img.to === node.to ? 'Image' : 'Paragraph';
}

function blockAbove(state: EditorState, tree: Tree, sep: Separator, held: Set<number>): string | undefined {
  if (heldBlank(state.doc, held, sep.first - 1)) return 'Paragraph';
  return blockName(tree.topNode.childBefore(state.doc.line(sep.first).from));
}

function blockBelow(state: EditorState, tree: Tree, sep: Separator, held: Set<number>): string | undefined {
  if (heldBlank(state.doc, held, sep.last + 1)) return 'Paragraph';
  return blockName(tree.topNode.childAfter(state.doc.line(sep.last).to));
}

function addBookIndents(doc: EditorState['doc'], tree: Tree, visibleRanges: EditorView['visibleRanges'], out: Range<Decoration>[]) {
  const top = tree.topNode;
  const indented = new Set<number>();
  for (const { from, to } of visibleRanges) {
    for (let node = top.childBefore(from) ?? top.firstChild; node && node.from <= to; node = node.nextSibling) {
      if (node.to < from || blockName(node) !== 'Paragraph' || blockName(node.prevSibling) !== 'Paragraph') continue;
      if (indented.has(node.from)) continue;
      indented.add(node.from);
      out.push(INDENT.range(doc.lineAt(node.from).from));
    }
  }
}

export function buildParagraphs(view: EditorView): DecorationSet {
  const { state } = view;
  const doc = state.doc;
  const tree = syntaxTree(state);
  const held = new Set(heldLines(state));
  const pending = pendingLine(doc);
  if (pending) held.add(pending);
  const out: Range<Decoration>[] = [];
  const done = new Set<number>();
  const book = state.facet(paragraphStyle) === 'book';

  for (const { from, to } of view.visibleRanges) {
    const last = doc.lineAt(to).number;
    for (let n = doc.lineAt(from).number; n <= last; n++) {
      if (done.has(n)) continue;
      const sep = separatorAt(state, tree, n, held);
      if (!sep) continue;
      const afterParagraph = blockAbove(state, tree, sep, held) === 'Paragraph';
      const deco = afterParagraph && blockBelow(state, tree, sep, held) === 'Paragraph' ? GAP : GAP_BLOCK;
      for (let k = sep.first; k <= sep.last; k++) {
        done.add(k);
        out.push(deco.range(doc.line(k).from));
      }
      if (book && afterParagraph && heldBlank(doc, held, sep.last + 1)) out.push(INDENT.range(doc.line(sep.last + 1).from));
      n = sep.last;
    }
  }

  if (book) addBookIndents(doc, tree, view.visibleRanges, out);
  return Decoration.set(out, true);
}

export const paragraphDecorations = imeSafeDecorations(buildParagraphs, {
  needsRebuild: (u) =>
    u.docChanged ||
    u.viewportChanged ||
    syntaxTree(u.startState) !== syntaxTree(u.state) ||
    u.startState.facet(paragraphStyle) !== u.state.facet(paragraphStyle) ||
    (u.selectionSet && !sameLines(heldLines(u.startState), heldLines(u.state))),
});

class Atom extends RangeValue {}
const ATOM = new Atom();
const atomCache = new WeakMap<DecorationSet, RangeSet<Atom>>();

export function separatorRanges(state: EditorState, decorations: DecorationSet): RangeSet<Atom> {
  const cached = atomCache.get(decorations);
  if (cached) return cached;
  const doc = state.doc;
  const ranges: Range<Atom>[] = [];
  let runFrom = -1;
  let prev = -1;
  const close = () => {
    if (runFrom >= 0) ranges.push(ATOM.range(doc.line(runFrom).from - 1, doc.line(prev).to + 1));
  };
  decorations.between(0, doc.length, (from, _to, deco) => {
    if (deco.spec.class !== 'cm-para-gap') return;
    const n = doc.lineAt(from).number;
    if (n !== prev + 1) {
      close();
      runFrom = n;
    }
    prev = n;
  });
  close();
  const set = RangeSet.of(ranges, true);
  atomCache.set(decorations, set);
  return set;
}

function separatorsOf(view: EditorView): RangeSet<Atom> {
  const plugin = view.plugin(paragraphDecorations);
  return plugin ? separatorRanges(view.state, plugin.decorations) : RangeSet.empty;
}

export function gapClick(range: { from: number; to: number }, y: number, top: number, bottom: number): number {
  return y < (top + bottom) / 2 ? range.from : range.to;
}

const gapMouse = EditorView.domEventHandlers({
  mousedown(event, view) {
    if (event.button !== 0 || event.ctrlKey || event.metaKey || event.altKey || event.detail > 1) return false;
    const pos = view.posAtCoords({ x: event.clientX, y: event.clientY }, false);
    let hit: { from: number; to: number } | null = null;
    separatorsOf(view).between(pos, pos, (from, to) => {
      if (pos > from && pos < to) hit = { from, to };
    });
    if (!hit) return false;
    const { from, to } = hit;
    const top = view.lineBlockAt(from + 1).top;
    const bottom = view.lineBlockAt(to - 1).bottom;
    const target = gapClick(hit, event.clientY - view.documentTop, top, bottom);
    const anchor = event.shiftKey ? view.state.selection.main.anchor : target;
    view.dispatch({ selection: EditorSelection.range(anchor, target), userEvent: 'select.pointer' });
    view.focus();
    event.preventDefault();
    return true;
  },
});

const extensions = (style: ParagraphStyle) => [
  paragraphStyle.of(style),
  EditorView.editorAttributes.of({ 'data-paragraphs': style }),
  paragraphDecorations,
  EditorView.atomicRanges.of(separatorsOf),
  gapMouse,
];

export const paragraphsFor: Record<ParagraphStyle, ReturnType<typeof extensions>> = {
  spaced: extensions('spaced'),
  book: extensions('book'),
};
