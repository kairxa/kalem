import { syntaxTree } from '@codemirror/language';
import { EditorSelection, EditorState, RangeSet, type Range, type SelectionRange } from '@codemirror/state';
import { Decoration, EditorView, WidgetType, type DecorationSet } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { t, type MessageKey } from '../../i18n';
import { isMobileOs } from '../../platform';
import { CRITIC_KIND } from '../dialect/critic';
import { dialectOf, type DialectIndex } from '../dialect/state';
import { imeSafeDecorations } from '../ime';
import { editorLocale } from '../locale';
import { marksMode, revealKey, touched } from './live';
import { focusedNote, noteFocus } from './noteFocus';

class PointWidget extends WidgetType {
  constructor(
    readonly id: string,
    readonly label: string,
  ) {
    super();
  }
  eq(other: PointWidget): boolean {
    return other.id === this.id && other.label === this.label;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('span');
    el.className = 'cm-critic-point';
    el.dataset.noteId = this.id;
    el.setAttribute('role', 'img');
    el.setAttribute('aria-label', this.label);
    el.title = this.label;
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

class SubGapWidget extends WidgetType {
  eq(): boolean {
    return true;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('wbr');
    el.className = 'cm-critic-gap';
    el.setAttribute('aria-hidden', 'true');
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

const HIDE = Decoration.replace({ live: 'hide', critic: true });
const HIDE_ARROW = Decoration.replace({ widget: new SubGapWidget(), live: 'hide', critic: true });
const MARK = Decoration.mark({ class: 'cm-critic-mark cm-md-mark' });
const COMMENT_TEXT = Decoration.mark({ class: 'cm-critic-comment' });
const CLASS: Record<string, string> = {
  CriticInsert: 'cm-critic-ins',
  CriticDelete: 'cm-critic-del',
  CriticOld: 'cm-critic-old',
  CriticNew: 'cm-critic-new',
  CriticHighlight: 'cm-critic-highlight',
};
const TITLE: Record<string, MessageKey> = {
  CriticInsert: 'editor.suggestInsert',
  CriticNew: 'editor.suggestInsert',
  CriticDelete: 'editor.suggestDelete',
  CriticOld: 'editor.suggestDelete',
};
const texts = new Map<string, Decoration>();
function textMark(name: string): Decoration {
  const title = TITLE[name] ? t(TITLE[name]) : '';
  const key = `${name}|${title}`;
  let d = texts.get(key);
  if (!d) texts.set(key, (d = Decoration.mark({ class: CLASS[name], attributes: title ? { title } : undefined })));
  return d;
}
const anchored = new Map<string, Decoration>();
function highlightFor(id: string): Decoration {
  let d = anchored.get(id);
  if (!d) anchored.set(id, (d = Decoration.mark({ class: 'cm-critic-highlight', attributes: { 'data-note-id': id }, noteId: id })));
  return d;
}

function unitOf(node: SyntaxNode): { from: number; to: number } {
  if (node.name === 'CriticHighlight') {
    const next = node.nextSibling;
    if (next?.name === 'CriticComment' && next.from === node.to) return { from: node.from, to: next.to };
  } else if (node.name === 'CriticComment') {
    const prev = node.prevSibling;
    if (prev?.name === 'CriticHighlight' && prev.to === node.from) return { from: prev.from, to: node.to };
  }
  return { from: node.from, to: node.to };
}

export function buildCritic(view: EditorView): DecorationSet {
  const { state } = view;
  const doc = state.doc;
  const never = state.facet(marksMode) === 'never' || (isMobileOs() && !view.hasFocus);
  const lineOf = (pos: number) => doc.lineAt(pos).number;
  const out: Range<Decoration>[] = [];
  const seen = new Set<number>();
  let index: DialectIndex | null = null;
  const idx = () => (index ??= dialectOf(state));
  const writing = focusedNote(state);
  const quiet = writing ? idx().comments.find((c) => c.id === writing) : undefined;
  const reveal = (unit: { from: number; to: number }) =>
    !never && touched(state, unit.from, unit.to) && !(quiet && unit.from <= quiet.to && unit.to >= quiet.from);
  const mark = (from: number, to: number, unit: { from: number; to: number }) => {
    if (to <= from) return;
    if (!reveal(unit) && lineOf(from) === lineOf(to)) out.push(HIDE.range(from, to));
    else out.push(MARK.range(from, to));
  };
  const text = (deco: Decoration, from: number, to: number) => {
    if (to > from) out.push(deco.range(from, to));
  };

  const decorateSubstitute = (node: SyntaxNode, unit: { from: number; to: number }) => {
    const old = node.getChild('CriticOld');
    const arrow = node.getChild('CriticArrow');
    const neu = node.getChild('CriticNew');
    if (old) text(textMark('CriticOld'), old.from, old.to);
    if (neu) text(textMark('CriticNew'), neu.from, neu.to);
    if (!arrow) return;
    if (!reveal(unit) && lineOf(arrow.from) === lineOf(arrow.to)) out.push(HIDE_ARROW.range(arrow.from, arrow.to));
    else mark(arrow.from, arrow.to, unit);
  };

  const decorateComment = (node: SyntaxNode, openTo: number, closeFrom: number, unit: { from: number; to: number }): boolean => {
    const c = idx().commentAt.get(node.from);
    const oneLine = lineOf(node.from) === lineOf(node.to);
    const shown = reveal(unit);
    if (oneLine && (c || !shown)) {
      const point = () => Decoration.replace({ widget: new PointWidget(c!.id, t('editor.comment')), live: 'widget', critic: true, atom: true }).range(node.from, node.to);
      if (c?.highlight) out.push(shown ? point() : HIDE.range(node.from, node.to));
      else if (c) out.push(point());
      return true;
    }
    text(COMMENT_TEXT, openTo, closeFrom);
    return false;
  };

  const span = (node: SyntaxNode) => {
    const marks = node.getChildren('CriticMark');
    if (marks.length < 2) return;
    const [open, close] = [marks[0], marks[marks.length - 1]];
    const unit = unitOf(node);
    switch (node.name) {
      case 'CriticInsert':
      case 'CriticDelete':
        text(textMark(node.name), open.to, close.from);
        break;
      case 'CriticSubstitute':
        decorateSubstitute(node, unit);
        break;
      case 'CriticHighlight': {
        const c = idx().commentAt.get(node.from);
        text(c ? highlightFor(c.id) : textMark('CriticHighlight'), open.to, close.from);
        break;
      }
      case 'CriticComment':
        if (decorateComment(node, open.to, close.from, unit)) return;
        break;
    }
    mark(open.from, open.to, unit);
    mark(close.from, close.to, unit);
  };

  const tree = syntaxTree(state);
  for (const { from, to } of view.visibleRanges) {
    tree.iterate({
      from,
      to,
      enter(ref) {
        if (CRITIC_KIND[ref.name]) {
          if (!seen.has(ref.from)) {
            seen.add(ref.from);
            span(ref.node);
          }
          return ref.name !== 'CriticComment';
        }
        switch (ref.name) {
          case 'FencedCode':
          case 'CodeBlock':
          case 'HTMLBlock':
          case 'CommentBlock':
          case 'InlineCode':
            return false;
        }
      },
    });
  }
  return Decoration.set(out, true);
}

export const criticDecorations = imeSafeDecorations(buildCritic, {
  needsRebuild: (u) =>
    u.docChanged ||
    u.viewportChanged ||
    syntaxTree(u.startState) !== syntaxTree(u.state) ||
    (u.selectionSet && revealKey(u.startState) !== revealKey(u.state)) ||
    u.startState.facet(editorLocale) !== u.state.facet(editorLocale) ||
    u.startState.facet(marksMode) !== u.state.facet(marksMode) ||
    focusedNote(u.startState) !== focusedNote(u.state) ||
    (isMobileOs() && u.focusChanged),
});

function commentUnitAt(state: EditorState, pos: number): { from: number; to: number; anchored: boolean; lineEnd: boolean } | null {
  let comment: SyntaxNode | null = null;
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(pos, 1); n && !comment; n = n.parent) {
    if (n.name === 'CriticComment') comment = n;
    else if (n.name === 'CriticHighlight') {
      const next = n.nextSibling;
      if (next?.name !== 'CriticComment' || next.from !== n.to) return null;
      comment = next;
    }
  }
  if (!comment || comment.getChildren('CriticMark').length < 2) return null;
  const line = state.doc.lineAt(comment.from);
  if (comment.to > line.to) return null;
  const prev = comment.prevSibling;
  const close = prev?.name === 'CriticHighlight' && prev.to === comment.from ? prev.getChildren('CriticMark') : [];
  const anchored = close.length >= 2;
  return { from: anchored ? close[close.length - 1].from : comment.from, to: comment.to, anchored, lineEnd: comment.to === line.to };
}

function caretOutside(state: EditorState, pos: number, cursor: boolean): number {
  const unit = commentUnitAt(state, pos);
  if (!unit) return pos;
  if (pos > unit.from && pos < unit.to) return unit.to;
  if (cursor && pos === unit.from && unit.anchored && unit.lineEnd) return unit.to;
  return pos;
}

const commentCaret = EditorState.transactionFilter.of((tr) => {
  if (!tr.selection || tr.isUserEvent('input.type.compose') || tr.isUserEvent('select.all')) return tr;
  const state = tr.state;
  if (state.facet(marksMode) !== 'never') return tr;
  let moved = false;
  const fix = (pos: number, cursor: boolean) => {
    const to = caretOutside(state, pos, cursor);
    if (to !== pos) moved = true;
    return to;
  };
  const ranges = tr.selection.ranges.map((r: SelectionRange) =>
    r.empty ? EditorSelection.cursor(fix(r.head, true), -1) : EditorSelection.range(fix(r.anchor, false), fix(r.head, false)),
  );
  if (!moved) return tr;
  return [tr, { selection: EditorSelection.create(ranges, tr.selection.mainIndex), sequential: true }];
});

const atomCache = new WeakMap<DecorationSet, RangeSet<Decoration>>();
const commentAtoms = EditorView.atomicRanges.of((view) => {
  const decos = view.plugin(criticDecorations)?.decorations ?? Decoration.none;
  let atoms = atomCache.get(decos);
  if (!atoms) {
    const ranges: Range<Decoration>[] = [];
    decos.between(0, view.state.doc.length, (from, to, deco) => {
      if (deco.spec.atom) ranges.push(deco.range(from, to));
    });
    atomCache.set(decos, (atoms = Decoration.set(ranges, true)));
  }
  return atoms;
});

export const criticLayer = [noteFocus, criticDecorations, commentCaret, commentAtoms];
