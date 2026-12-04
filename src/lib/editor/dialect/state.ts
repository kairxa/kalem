import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import type { EditorState, Text } from '@codemirror/state';
import type { Tree } from '@lezer/common';
import { proseParser } from './parser';
import { collectDialect } from './scan';
import type { CriticSpan, DialectScan, FootnoteDef, FootnoteRef } from './types';

export interface CommentInfo {
  id: string;
  k: number;
  comment: CriticSpan;
  highlight: CriticSpan | null;
  text: string;
  anchor: number;
  from: number;
  to: number;
}

export interface FootnoteInfo {
  id: string;
  label: string;
  number: number;
  refs: FootnoteRef[];
  def: FootnoteDef | null;
  text: string;
  continued: boolean;
}

export interface DialectIndex extends DialectScan {
  comments: CommentInfo[];
  commentAt: Map<number, CommentInfo>;
  footnotes: FootnoteInfo[];
  numbers: Map<string, number>;
  defs: FootnoteDef[];
  complete: boolean;
}

const commentId = (k: number) => `comment-${k}`;
export const footnoteId = (label: string) => `footnote-${label}`;

const CONTINUED = /^(?:\r?\n[ \t]*)*\r?\n(?: {4}|\t)[ \t]*\S/;

const cache = new WeakMap<Tree, { length: number; index: DialectIndex }>();

function indexTree(tree: Tree, slice: (from: number, to: number) => string, length: number): DialectIndex {
  const scan = collectDialect(tree, slice);
  const comments: CommentInfo[] = [];
  const commentAt = new Map<number, CommentInfo>();
  scan.critic.forEach((s, i) => {
    if (s.kind !== 'comment') return;
    const prev = scan.critic[i - 1];
    const highlight = prev && prev.kind === 'highlight' && prev.to === s.from ? prev : null;
    const k = comments.length + 1;
    const info: CommentInfo = {
      id: commentId(k),
      k,
      comment: s,
      highlight,
      text: slice(s.innerFrom, s.innerTo),
      anchor: highlight ? highlight.from : s.from,
      from: highlight ? highlight.from : s.from,
      to: s.to,
    };
    comments.push(info);
    commentAt.set(s.from, info);
    if (highlight) commentAt.set(highlight.from, info);
  });
  const defOf = new Map<string, FootnoteDef>();
  for (const d of scan.defs) if (!defOf.has(d.label)) defOf.set(d.label, d);
  const numbers = new Map<string, number>();
  const footnotes: FootnoteInfo[] = [];
  const byLabel = new Map<string, FootnoteInfo>();
  for (const r of scan.refs) {
    if (!r.defined) continue;
    let info = byLabel.get(r.label);
    if (!info) {
      const def = defOf.get(r.label)!;
      numbers.set(r.label, footnotes.length + 1);
      const tail = slice(def.to, Math.min(length, def.to + 400));
      info = { id: footnoteId(r.label), label: r.label, number: footnotes.length + 1, refs: [], def, text: slice(def.textFrom, def.textTo), continued: CONTINUED.test(tail) };
      byLabel.set(r.label, info);
      footnotes.push(info);
    }
    info.refs.push(r);
  }
  return { ...scan, comments, commentAt, footnotes, numbers, complete: tree.length >= length };
}

export function dialectOf(state: EditorState, parse = 0): DialectIndex {
  const len = state.doc.length;
  const tree = (parse > 0 && syntaxTree(state).length < len ? ensureSyntaxTree(state, len, parse) : null) ?? syntaxTree(state);
  const hit = cache.get(tree);
  if (hit && hit.length === len) return hit.index;
  const index = indexTree(tree, (a, b) => state.doc.sliceString(a, b), len);
  cache.set(tree, { length: len, index });
  return index;
}

const whole = new WeakMap<Text, DialectIndex>();

export function dialectFull(state: EditorState, parse = 50): DialectIndex {
  const index = dialectOf(state, parse);
  if (index.complete) return index;
  const hit = whole.get(state.doc);
  if (hit) return hit;
  const tree = proseParser.parse(state.doc.toString());
  const full = indexTree(tree, (a, b) => state.doc.sliceString(a, b), state.doc.length);
  whole.set(state.doc, full);
  return full;
}

export function commentAround(index: DialectIndex, pos: number): CommentInfo | null {
  return index.comments.find((c) => c.from <= pos && pos <= c.to) ?? null;
}
