import type { EditorState } from '@codemirror/state';
import { proseParser } from './dialect/parser';
import { INLINE, treeOf, type InlineKind } from './formatCore';

export interface LineOp {
  from: number;
  to: number;
  insert: string;
}

export function widenOutsideFurigana(state: EditorState, from: number, to: number): { from: number; to: number } {
  let lo = from;
  let hi = to;
  treeOf(state, hi).iterate({
    from: Math.max(0, lo - 1),
    to: Math.min(state.doc.length, hi + 1),
    enter(ref) {
      if (ref.name !== 'Furigana') return;
      if (ref.from < hi && ref.to > lo) {
        if (ref.from < lo) lo = ref.from;
        if (ref.to > hi) hi = ref.to;
      }
      return false;
    },
  });
  return { from: lo, to: hi };
}

function applyLineOps(
  lineText: string,
  lineFrom: number,
  ops: readonly LineOp[],
): { candidate: string; mapPos: (docPos: number, assoc: -1 | 1) => number } {
  const sorted = ops
    .map((o) => ({ from: o.from - lineFrom, to: o.to - lineFrom, insert: o.insert }))
    .sort((a, b) => a.from - b.from || a.to - b.to);
  let out = '';
  let cur = 0;
  for (const op of sorted) {
    if (op.from > cur) out += lineText.slice(cur, op.from);
    out += op.insert;
    cur = Math.max(cur, op.to);
  }
  out += lineText.slice(cur);
  const mapPos = (docPos: number, assoc: -1 | 1): number => {
    const rel = docPos - lineFrom;
    let delta = 0;
    for (const op of sorted) {
      const removed = op.to - op.from;
      if (op.to < rel || (op.from === op.to && (op.from < rel || (op.from === rel && assoc > 0)))) {
        delta += op.insert.length - removed;
      } else if (op.from < rel && rel <= op.to) {
        return op.from + delta + (assoc > 0 ? op.insert.length : 0);
      }
    }
    return rel + delta;
  };
  return { candidate: out, mapPos };
}

export function checkRubyFlank(
  state: EditorState,
  kind: InlineKind,
  lineFrom: number,
  ops: readonly LineOp[],
  mustCover: readonly { from: number; to: number }[],
): boolean {
  if (kind !== 'bold' && kind !== 'italic') return true;
  if (!mustCover.length) return true;
  const line = state.doc.lineAt(lineFrom);
  if (!line.text.includes('{')) return true;
  if (ops.some((o) => o.from < line.from || o.to > line.to)) return true;
  const { candidate, mapPos } = applyLineOps(line.text, line.from, ops);
  const wantNode = INLINE[kind].node;
  const tree = proseParser.parse(candidate);
  for (const r of mustCover) {
    const wantFrom = mapPos(r.from, 1);
    const wantTo = mapPos(r.to, -1);
    if (wantFrom >= wantTo) continue;
    let covered = false;
    tree.iterate({
      enter(ref) {
        if (ref.name === wantNode && ref.from <= wantFrom && ref.to >= wantTo) {
          covered = true;
          return false;
        }
      },
    });
    if (!covered) return false;
  }
  return true;
}
