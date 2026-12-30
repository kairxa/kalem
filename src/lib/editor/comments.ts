import { isolateHistory } from '@codemirror/commands';
import { syntaxTree } from '@codemirror/language';
import { EditorSelection, type ChangeSpec, type EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { commentAround, dialectOf, type CommentInfo } from './dialect/state';
import { wordAt } from './format';
import { isComposing } from './ime';
import type { NoteSession } from './noteSession';

export type CommentRefusal = 'across' | 'overlap' | 'here';

export type CommentTarget =
  | {
      kind: 'add';
      from: number;
      to: number;
      point: boolean;
      highlight?: boolean;
      ownLine?: boolean;
    }
  | { kind: 'existing'; comment: CommentInfo }
  | { kind: 'refused'; reason: CommentRefusal };

export type AddCommentResult = { id: string } | { existing: string } | { refused: CommentRefusal };

const BLOCKS = /^(Paragraph|ATXHeading\d|SetextHeading\d|FootnoteDefinition|TableCell)$/;
const VERBATIM_BLOCKS = new Set(['FencedCode', 'CodeBlock', 'HTMLBlock', 'CommentBlock']);
const VERBATIM_INLINE = new Set(['InlineCode', 'Comment', 'HTMLTag', 'URL', 'LinkTitle', 'Autolink']);
const WHOLE = new Set(['Emphasis', 'StrongEmphasis', 'Strikethrough', 'InlineCode', 'Link', 'Autolink', 'Image', 'FootnoteReference', 'Furigana', 'Superscript', 'Subscript', 'HTMLTag', 'Comment']);

const isSpace = (c: string) => c === ' ' || c === '\t' || c === '\n' || c === '\r';

export function blockAt(state: EditorState, pos: number, side: -1 | 1): SyntaxNode | null {
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(pos, side); n; n = n.parent) {
    if (VERBATIM_BLOCKS.has(n.name)) return null;
    if (BLOCKS.test(n.name)) return n;
  }
  return null;
}

function inVerbatimBlock(state: EditorState, pos: number): boolean {
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(pos, 1); n; n = n.parent) if (VERBATIM_BLOCKS.has(n.name)) return true;
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(pos, -1); n; n = n.parent) if (VERBATIM_BLOCKS.has(n.name)) return true;
  return false;
}

export function inVerbatim(state: EditorState, pos: number): boolean {
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(pos, 1); n; n = n.parent) {
    if (VERBATIM_INLINE.has(n.name) && n.from < pos && pos < n.to) return true;
  }
  return false;
}

function widen(state: EditorState, from: number, to: number): { from: number; to: number } {
  for (let changed = true; changed; ) {
    changed = false;
    syntaxTree(state).iterate({
      from,
      to,
      enter(n) {
        if (!WHOLE.has(n.name)) return;
        if ((n.from < from && from < n.to) || (n.from < to && to < n.to)) {
          from = Math.min(from, n.from);
          to = Math.max(to, n.to);
          changed = true;
        }
      },
    });
  }
  return { from, to };
}

function pointCommentTarget(state: EditorState, index: ReturnType<typeof dialectOf>, pos: number): CommentTarget | { word: { from: number; to: number } } {
  const c = index.comments.find((x) => x.from <= pos && pos <= x.to);
  if (c) return { kind: 'existing', comment: c };
  const s = index.critic.find((x) => x.from < pos && pos < x.to);
  if (s?.kind === 'highlight') return { kind: 'add', from: s.from, to: s.to, point: false, highlight: true };
  if (s) return { kind: 'refused', reason: 'overlap' };
  if (!blockAt(state, pos, -1) && !blockAt(state, pos, 1)) {
    const line = state.doc.lineAt(pos);
    if (/^[ \t]*$/.test(line.text) && !inVerbatimBlock(state, pos)) return { kind: 'add', from: pos, to: pos, point: true, ownLine: true };
    return { kind: 'refused', reason: 'here' };
  }
  const word = wordAt(state, pos);
  return word ? { word } : { kind: 'add', from: pos, to: pos, point: true };
}

function checkCriticOverlap(index: ReturnType<typeof dialectOf>, from: number, to: number): CommentTarget | null {
  for (const s of index.critic) {
    if (s.to <= from || s.from >= to) continue;
    if (s.kind === 'highlight' && s.from <= from && to <= s.to) {
      const c = index.commentAt.get(s.from);
      if (c) return { kind: 'existing', comment: c };
      return { kind: 'add', from: s.from, to: s.to, point: false, highlight: true };
    }
    if (s.kind === 'comment') {
      const c = commentAround(index, s.from);
      if (c?.highlight && c.highlight.from <= from && to <= c.highlight.to) return { kind: 'existing', comment: c };
    }
    return { kind: 'refused', reason: 'overlap' };
  }
  return null;
}

export function commentTarget(state: EditorState): CommentTarget {
  const index = dialectOf(state, 50);
  const sel = state.selection.main;
  let from = sel.from;
  let to = sel.to;
  while (from < to && isSpace(state.sliceDoc(from, from + 1))) from++;
  while (to > from && isSpace(state.sliceDoc(to - 1, to))) to--;
  if (from === to) {
    const point = pointCommentTarget(state, index, sel.empty ? sel.head : from);
    if (!('word' in point)) return point;
    from = point.word.from;
    to = point.word.to;
  }
  ({ from, to } = widen(state, from, to));
  const a = blockAt(state, from, 1);
  const b = blockAt(state, to, -1);
  if (!a || !b) return { kind: 'refused', reason: a || b ? 'across' : 'here' };
  if (a.from !== b.from || a.name !== b.name || /\n[ \t]*\r?\n/.test(state.sliceDoc(from, to))) return { kind: 'refused', reason: 'across' };
  return checkCriticOverlap(index, from, to) ?? { kind: 'add', from, to, point: false };
}

function blocked(view: EditorView): boolean {
  return view.state.readOnly || isComposing(view);
}

export function addComment(view: EditorView): AddCommentResult | null {
  if (blocked(view)) return null;
  const target = commentTarget(view.state);
  if (target.kind === 'refused') return { refused: target.reason };
  if (target.kind === 'existing') return { existing: target.comment.id };
  const state = view.state;
  const changes: ChangeSpec[] = target.point
    ? [{ from: target.from, insert: target.ownLine ? '{>><<}' + state.lineBreak : '{>><<}' }]
    : target.highlight
      ? [{ from: target.to, insert: '{>><<}' }]
      : [
          { from: target.from, insert: '{==' },
          { from: target.to, insert: '==}{>><<}' },
        ];
  const set = state.changes(changes);
  const end = target.ownLine ? target.from + '{>><<}'.length : set.mapPos(target.to, 1);
  view.dispatch({ changes: set, selection: EditorSelection.cursor(end), userEvent: 'input.comment', annotations: isolateHistory.of('full') });
  const index = dialectOf(view.state, 50);
  const c = index.comments.find((x) => x.to === end);
  return c ? { id: c.id } : { refused: 'here' };
}

export function cleanCommentText(text: string): string {
  let out = text.replace(/\r\n|[\r\n\t]/g, ' ');
  while (out.includes('<<}')) out = out.replace('<<}', '<< }');
  return out;
}

export function commentById(state: EditorState, id: string): CommentInfo | null {
  return dialectOf(state, 50).comments.find((c) => c.id === id) ?? null;
}

export function setCommentText(view: EditorView, id: string, text: string, session?: NoteSession): boolean {
  if (blocked(view)) return false;
  const c = commentById(view.state, id);
  if (!c) return false;
  const insert = cleanCommentText(text);
  if (insert === c.text) return true;
  const change = { from: c.comment.innerFrom, to: c.comment.innerTo, insert };
  if (session) session.edit(change);
  else view.dispatch({ changes: change, userEvent: 'input.comment', annotations: isolateHistory.of('full') });
  return true;
}

function tidyRemoval(state: EditorState, from: number, to: number): { from: number; to: number } {
  const first = state.doc.lineAt(from);
  const last = state.doc.lineAt(to);
  const before = from > first.from ? state.sliceDoc(from - 1, from) : '';
  const after = to < last.to ? state.sliceDoc(to, to + 1) : '';
  const sp = (c: string) => c === ' ' || c === '\t';
  if ((sp(before) || !before) && sp(after)) return { from, to: to + 1 };
  if (!after && sp(before)) return { from: from - 1, to };
  return { from, to };
}

function unwrap(state: EditorState, c: CommentInfo): ChangeSpec[] {
  if (c.highlight) return [{ from: c.highlight.from, to: c.highlight.innerFrom }, { from: c.highlight.innerTo, to: c.comment.to }];
  return [tidyRemoval(state, c.comment.from, c.comment.to)];
}

export function resolveComment(view: EditorView, id: string): boolean {
  if (blocked(view)) return false;
  const c = commentById(view.state, id);
  if (!c) return false;
  const set = view.state.changes(unwrap(view.state, c));
  view.dispatch({
    changes: set,
    selection: EditorSelection.cursor(set.mapPos(c.to, -1)),
    userEvent: 'input.comment.resolve',
    annotations: isolateHistory.of('full'),
  });
  return true;
}

export function removeIfEmpty(view: EditorView, id: string): boolean {
  const c = commentById(view.state, id);
  if (!c || c.text.trim() !== '') return false;
  return resolveComment(view, id);
}
