import { isolateHistory } from '@codemirror/commands';
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { EditorSelection, type ChangeSpec, type EditorState, type Line, type SelectionRange } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { SyntaxNode, Tree } from '@lezer/common';
import { isComposing } from './ime';

export type InlineKind = 'bold' | 'italic' | 'strike';
export type HeadingLevel = 0 | 1 | 2 | 3;

export interface ActiveFormats {
  bold: boolean;
  italic: boolean;
  strike: boolean;
  heading: HeadingLevel;
  quote: boolean;
  link: boolean;
}

export const INLINE: Record<InlineKind, { node: string; mark: string; markNode: string }> = {
  bold: { node: 'StrongEmphasis', mark: '**', markNode: 'EmphasisMark' },
  italic: { node: 'Emphasis', mark: '*', markNode: 'EmphasisMark' },
  strike: { node: 'Strikethrough', mark: '~~', markNode: 'StrikethroughMark' },
};

export const INLINE_ORDER: readonly InlineKind[] = ['strike', 'bold', 'italic'];

export const isSpace = (c: string) => c === ' ' || c === '\t' || c === '\n' || c === '\r';

let parseBudget = 50;

export function treeOf(state: EditorState, upto: number): Tree {
  return (parseBudget ? ensureSyntaxTree(state, upto, parseBudget) : null) ?? syntaxTree(state);
}

export function withZeroParseBudget<T>(fn: () => T): T {
  const budget = parseBudget;
  parseBudget = 0;
  try {
    return fn();
  } finally {
    parseBudget = budget;
  }
}

const WORD = /[\p{L}\p{N}\p{M}]+(?:['’-][\p{L}\p{N}\p{M}]+)*/gu;

export function wordAt(state: EditorState, pos: number): { from: number; to: number } | null {
  const line = state.doc.lineAt(pos);
  for (const m of line.text.matchAll(WORD)) {
    const from = line.from + m.index;
    const to = from + m[0].length;
    if (from <= pos && pos <= to) return { from, to };
    if (from > pos) break;
  }
  return null;
}

function skipHorizontalSpaces(state: EditorState, pos: number, lineTo: number, many: boolean): number {
  let end = pos;
  while (end < lineTo) {
    const ch = state.doc.sliceString(end, end + 1);
    if (ch !== ' ' && ch !== '\t') break;
    end++;
    if (!many) break;
  }
  return end;
}

function stepBlockPrefix(
  state: EditorState,
  tree: Tree,
  q: number,
  lineTo: number,
  heading: boolean,
  ordered: boolean,
): { next: number; done: boolean } | null {
  const node = tree.resolveInner(q, 1);
  if (node.from !== q) return null;
  if (node.name === 'QuoteMark') return { next: skipHorizontalSpaces(state, node.to, lineTo, false), done: false };
  if (node.name === 'ListMark' && (ordered || node.parent?.parent?.name === 'BulletList')) {
    return { next: skipHorizontalSpaces(state, node.to, lineTo, false), done: false };
  }
  if (heading && node.name === 'HeaderMark' && /^ATXHeading/.test(node.parent?.name ?? '') && node.parent!.from === q) {
    return { next: skipHorizontalSpaces(state, node.to, lineTo, true), done: true };
  }
  return null;
}

export function contentStart(state: EditorState, line: Line, { heading = true, ordered = true, force = true } = {}): number {
  const tree = force ? treeOf(state, line.to) : syntaxTree(state);
  let p = line.from;
  for (let guard = 0; guard < 16; guard++) {
    const q = skipHorizontalSpaces(state, p, line.to, true);
    if (q >= line.to) return p;
    const step = stepBlockPrefix(state, tree, q, line.to, heading, ordered);
    if (!step) return p;
    if (step.done) return step.next;
    p = step.next;
  }
  return p;
}

function headingNodeAt(state: EditorState, line: Line): SyntaxNode | null {
  let found: SyntaxNode | null = null;
  treeOf(state, line.to).iterate({
    from: line.from,
    to: line.to,
    enter(ref) {
      if (found) return false;
      if (/^(ATX|Setext)Heading\d$/.test(ref.name) && ref.from <= line.to && ref.to >= line.from) {
        found = ref.node;
        return false;
      }
    },
  });
  return found;
}

export const levelOf = (node: SyntaxNode | null): number => (node ? Number(node.name.slice(-1)) : 0);

function isAtxLine(state: EditorState, line: Line): boolean {
  return /^ATXHeading/.test(headingNodeAt(state, line)?.name ?? '');
}

function contentEnd(state: EditorState, line: Line, start: number): number {
  let text = state.doc.sliceString(start, line.to);
  if (isAtxLine(state, line)) text = text.replace(/[ \t]+#+[ \t]*$/, '').replace(/^#+[ \t]*$/, '');
  text = text.replace(/\\$/, '').replace(/[ \t]+$/, '');
  return start + text.length;
}

export const isBlank = (line: Line) => /^[ \t]*$/.test(line.text);

function blockOf(tree: Tree, pos: number): number {
  for (let n: SyntaxNode | null = tree.resolveInner(pos, 1); n; n = n.parent) {
    if (n.name === 'Paragraph' || /Heading\d$/.test(n.name) || n.name === 'TableCell') return n.from;
  }
  return -1;
}

export function segments(state: EditorState, from: number, to: number): { from: number; to: number }[] {
  const doc = state.doc;
  const tree = treeOf(state, to);
  const out: { from: number; to: number; block: number; line: number }[] = [];
  const first = doc.lineAt(from).number;
  let last = doc.lineAt(to).number;
  if (to > from && doc.line(last).from === to && last > first) last--;
  for (let n = first; n <= last; n++) {
    const line = doc.line(n);
    if (isBlank(line)) continue;
    const cs = contentStart(state, line);
    const s = Math.max(from, cs);
    const e = Math.min(to, contentEnd(state, line, cs));
    if (s >= e) continue;
    const block = blockOf(tree, cs);
    const prev = out.at(-1);
    if (prev && prev.line === n - 1 && block >= 0 && prev.block === block) {
      prev.to = e;
      prev.line = n;
    } else out.push({ from: s, to: e, block, line: n });
  }
  return out
    .map(({ from: s, to: e }) => {
      while (s < e && isSpace(doc.sliceString(s, s + 1))) s++;
      while (e > s && isSpace(doc.sliceString(e - 1, e))) e--;
      return { from: s, to: e };
    })
    .filter((s) => s.to > s.from);
}

export function touchedLines(state: EditorState, ranges: readonly SelectionRange[]): Line[] {
  const seen = new Set<number>();
  const out: Line[] = [];
  for (const r of ranges) {
    const first = state.doc.lineAt(r.from).number;
    let last = state.doc.lineAt(r.to).number;
    if (!r.empty && last > first && state.doc.line(last).from === r.to) last--;
    for (let n = first; n <= last; n++) {
      if (seen.has(n)) continue;
      seen.add(n);
      out.push(state.doc.line(n));
    }
  }
  return out.sort((a, b) => a.number - b.number);
}

export function headingLines(state: EditorState, ranges: readonly SelectionRange[] = state.selection.ranges): { line: Line; node: SyntaxNode | null }[] {
  const out: { line: Line; node: SyntaxNode | null }[] = [];
  for (const line of touchedLines(state, ranges)) {
    if (isBlank(line)) continue;
    const node = headingNodeAt(state, line);
    if (node?.name.startsWith('Setext') && state.doc.lineAt(node.from).number !== line.number) {
      if (!out.some((x) => x.node && x.node.from === node.from)) out.push({ line: state.doc.lineAt(node.from), node });
      continue;
    }
    out.push({ line, node });
  }
  return out;
}

export class Edits {
  list: { from: number; to: number; insert: string }[] = [];
  caret = new Map<number, { pos: number; shift: number }>();
  assoc = new Map<number, 1 | -1>();
  constructor(readonly state: EditorState) {}

  del(r: { from: number; to: number }): void {
    if (r.to > r.from) this.list.push({ from: r.from, to: r.to, insert: '' });
  }
  ins(pos: number, text: string): void {
    this.list.push({ from: pos, to: pos, insert: text });
  }
  replace(from: number, to: number, text: string): void {
    if (this.state.sliceDoc(from, to) !== text) this.list.push({ from, to, insert: text });
  }

  specs(): ChangeSpec[] {
    const seen = new Set<string>();
    const unique = this.list.filter((e) => {
      const key = `${e.from}:${e.to}:${e.insert}`;
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
    const dels = unique.filter((e) => e.to > e.from).sort((a, b) => a.from - b.from);
    const out: { from: number; to: number; insert: string }[] = [];
    const inserts = unique.filter((e) => e.to === e.from);
    for (const d of dels) out.push({ ...d });
    for (const ins of inserts) {
      const d = out.find((x) => x.to > x.from && x.insert === '' && (x.from === ins.from || x.to === ins.from));
      if (d) d.insert = d.from === ins.from ? ins.insert + d.insert : d.insert + ins.insert;
      else out.push({ ...ins });
    }
    return out.filter((e) => e.insert !== this.state.sliceDoc(e.from, e.to)).sort((a, b) => a.from - b.from || a.to - b.to);
  }
}

export type Target = Pick<EditorView, 'state' | 'dispatch'> & Partial<Pick<EditorView, 'composing' | 'compositionStarted'>>;

export function blocked(view: Target): boolean {
  return view.state.readOnly || isComposing(view as EditorView);
}

export function commit(view: Target, name: string, edits: Edits): boolean {
  const { state } = view;
  const specs = edits.specs();
  if (!specs.length) return true;
  const changes = state.changes(specs);
  const ranges = state.selection.ranges.map((r, i) => {
    const caret = edits.caret.get(i);
    if (caret) return EditorSelection.cursor(changes.mapPos(caret.pos, -1) + caret.shift);
    if (r.empty) return EditorSelection.cursor(changes.mapPos(r.head, edits.assoc.get(i) ?? -1));
    const from = changes.mapPos(r.from, 1);
    const to = Math.max(from, changes.mapPos(r.to, -1));
    return r.anchor <= r.head ? EditorSelection.range(from, to) : EditorSelection.range(to, from);
  });
  view.dispatch({
    changes,
    selection: EditorSelection.create(ranges, state.selection.mainIndex),
    userEvent: `input.format.${name}`,
    annotations: isolateHistory.of('full'),
  });
  return true;
}
