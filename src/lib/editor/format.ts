import { isolateHistory } from '@codemirror/commands';
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { EditorSelection, type ChangeSpec, type EditorState, type Line, type SelectionRange, type TransactionSpec } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { SyntaxNode, Tree } from '@lezer/common';
import { isComposing } from './ime';
import { pendingField, pendingKinds, setPending, toggled, type Pending } from './pendingFormats';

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

const MARK_NODES = new Set(['EmphasisMark', 'StrikethroughMark', 'CodeMark', 'LinkMark', 'LinkTitle', 'LinkLabel', 'HardBreak']);

const isSpace = (c: string) => c === ' ' || c === '\t' || c === '\n' || c === '\r';

let parseBudget = 50;

function treeOf(state: EditorState, upto: number): Tree {
  return (parseBudget ? ensureSyntaxTree(state, upto, parseBudget) : null) ?? syntaxTree(state);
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

export function contentStart(state: EditorState, line: Line, { heading = true, ordered = true, force = true } = {}): number {
  const tree = force ? treeOf(state, line.to) : syntaxTree(state);
  let p = line.from;
  for (let guard = 0; guard < 16; guard++) {
    let q = p;
    while (q < line.to && (state.doc.sliceString(q, q + 1) === ' ' || state.doc.sliceString(q, q + 1) === '\t')) q++;
    if (q >= line.to) return p;
    const node = tree.resolveInner(q, 1);
    const spaceAfter = (to: number, many: boolean) => {
      let end = to;
      while (end < line.to && /[ \t]/.test(state.doc.sliceString(end, end + 1))) {
        end++;
        if (!many) break;
      }
      return end;
    };
    if (node.name === 'QuoteMark' && node.from === q) p = spaceAfter(node.to, false);
    else if (node.name === 'ListMark' && node.from === q && (ordered || node.parent?.parent?.name === 'BulletList')) p = spaceAfter(node.to, false);
    else if (heading && node.name === 'HeaderMark' && node.from === q && /^ATXHeading/.test(node.parent?.name ?? '') && node.parent!.from === q)
      return spaceAfter(node.to, true);
    else return p;
  }
  return p;
}

function contentEnd(state: EditorState, line: Line, start: number): number {
  let text = state.doc.sliceString(start, line.to);
  if (isAtxLine(state, line)) text = text.replace(/[ \t]+#+[ \t]*$/, '').replace(/^#+[ \t]*$/, '');
  text = text.replace(/\\$/, '').replace(/[ \t]+$/, '');
  return start + text.length;
}

function isAtxLine(state: EditorState, line: Line): boolean {
  return /^ATXHeading/.test(headingNodeAt(state, line)?.name ?? '');
}

const isBlank = (line: Line) => /^[ \t]*$/.test(line.text);

function blockOf(tree: Tree, pos: number): number {
  for (let n: SyntaxNode | null = tree.resolveInner(pos, 1); n; n = n.parent) {
    if (n.name === 'Paragraph' || /Heading\d$/.test(n.name) || n.name === 'TableCell') return n.from;
  }
  return -1;
}

function segments(state: EditorState, from: number, to: number): { from: number; to: number }[] {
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

interface Span {
  from: number;
  to: number;
  open: { from: number; to: number };
  close: { from: number; to: number };
  mark: string;
}

function spanOf(state: EditorState, node: SyntaxNode, markNode: string): Span | null {
  const first = node.firstChild;
  const last = node.lastChild;
  if (!first || !last || first === last || first.name !== markNode || last.name !== markNode) return null;
  if (first.from !== node.from || last.to !== node.to) return null;
  return {
    from: node.from,
    to: node.to,
    open: { from: first.from, to: first.to },
    close: { from: last.from, to: last.to },
    mark: state.sliceDoc(first.from, first.to),
  };
}

function spansOf(state: EditorState, kind: InlineKind, from: number, to: number): Span[] {
  const { node: name, markNode } = INLINE[kind];
  const out: Span[] = [];
  treeOf(state, to).iterate({
    from,
    to,
    enter(ref) {
      if (ref.name !== name || ref.to < from || ref.from > to) return;
      const span = spanOf(state, ref.node, markNode);
      if (span) out.push(span);
    },
  });
  return out.sort((a, b) => a.from - b.from);
}

function spanAt(state: EditorState, kind: InlineKind, pos: number): Span | null {
  return spansOf(state, kind, pos, pos).find((s) => s.from <= pos && pos <= s.to) ?? null;
}

function inSpanText(state: EditorState, kind: InlineKind, pos: number): boolean {
  return spansOf(state, kind, pos, pos).some((s) => s.open.to <= pos && pos <= s.close.from);
}

export interface RunStep {
  kind: InlineKind;
  span: Span;
}

export function closeRun(state: EditorState, pos: number): RunStep[] {
  const out: RunStep[] = [];
  for (let p = pos; ; ) {
    const step = nextStep(out, (kind) => spansOf(state, kind, p, p).find((s) => s.close.from === p && s.open.to <= pos));
    if (!step) return out;
    out.push(step);
    p = step.span.close.to;
  }
}

export function openRun(state: EditorState, pos: number): RunStep[] {
  const out: RunStep[] = [];
  for (let p = pos; ; ) {
    const step = nextStep(out, (kind) => spansOf(state, kind, p, p).find((s) => s.open.to === p && s.close.from >= pos));
    if (!step) return out;
    out.push(step);
    p = step.span.open.from;
  }
}

function nextStep(seen: RunStep[], find: (kind: InlineKind) => Span | undefined): RunStep | null {
  for (const kind of INLINE_ORDER) {
    if (seen.some((s) => s.kind === kind)) continue;
    const span = find(kind);
    if (span) return { kind, span };
  }
  return null;
}

function markRanges(state: EditorState, from: number, to: number): [number, number][] {
  const out: [number, number][] = [];
  treeOf(state, to).iterate({
    from,
    to,
    enter(ref) {
      if (MARK_NODES.has(ref.name) || (ref.name === 'URL' && ref.node.parent?.name === 'Link')) out.push([ref.from, ref.to]);
    },
  });
  return out.sort((a, b) => a[0] - b[0]);
}

function textPositions(state: EditorState, from: number, to: number): number[] {
  const marks = markRanges(state, from, to);
  const text = state.sliceDoc(from, to);
  const out: number[] = [];
  let m = 0;
  for (let i = 0; i < text.length; i++) {
    const pos = from + i;
    while (m < marks.length && marks[m][1] <= pos) m++;
    if (m < marks.length && marks[m][0] <= pos) continue;
    if (!isSpace(text[i])) out.push(pos);
  }
  return out;
}

const hasText = (state: EditorState, from: number, to: number) => from < to && textPositions(state, from, to).length > 0;

function fullyMarked(state: EditorState, kind: InlineKind, from: number, to: number): boolean {
  const spans = spansOf(state, kind, from, to);
  const text = textPositions(state, from, to);
  if (!text.length) return spans.some((s) => s.open.to <= from && to <= s.close.from);
  return text.every((p) => spans.some((s) => s.open.to <= p && p < s.close.from));
}

class Edits {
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

type Target = Pick<EditorView, 'state' | 'dispatch'> & Partial<Pick<EditorView, 'composing' | 'compositionStarted'>>;

function blocked(view: Target): boolean {
  return view.state.readOnly || isComposing(view as EditorView);
}

function commit(view: Target, name: string, edits: Edits): boolean {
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

function applyInline(state: EditorState, edits: Edits, kind: InlineKind, from: number, to: number): void {
  const spans = spansOf(state, kind, from, to);
  const mark = INLINE[kind].mark;
  let open = from;
  let close = to;
  for (const s of spans) {
    edits.del(s.open);
    edits.del(s.close);
    if (s.from < open) open = s.from;
    if (s.to > close) close = s.to;
  }
  edits.ins(open, mark);
  edits.ins(close, mark);
}

function removeInline(state: EditorState, edits: Edits, kind: InlineKind, from: number, to: number): void {
  for (const s of spansOf(state, kind, from, to)) {
    if (s.close.from <= from || s.open.to >= to) continue;
    if (hasText(state, s.open.to, Math.min(from, s.close.from))) {
      let end = from;
      while (end > s.open.to && isSpace(state.sliceDoc(end - 1, end))) end--;
      edits.ins(end, s.mark);
    } else edits.del(s.open);
    if (hasText(state, Math.max(to, s.open.to), s.close.from)) {
      let start = to;
      while (start < s.close.from && isSpace(state.sliceDoc(start, start + 1))) start++;
      edits.ins(start, s.mark);
    } else edits.del(s.close);
  }
}

function emptyPairAt(state: EditorState, kind: InlineKind, pos: number): boolean {
  const mark = INLINE[kind].mark;
  const ch = mark[0];
  const run = (dir: -1 | 1) => {
    let n = 0;
    while (state.sliceDoc(dir < 0 ? pos - n - 1 : pos + n, dir < 0 ? pos - n : pos + n + 1) === ch) n++;
    return n;
  };
  return run(-1) === mark.length && run(1) === mark.length;
}

function typingStep(state: EditorState, kind: InlineKind, pos: number): TransactionSpec | null {
  const arm = (p: Pending | null): TransactionSpec => ({ effects: setPending.of(p) });
  const leave = (at: number, again: InlineKind[]): TransactionSpec => ({
    selection: EditorSelection.cursor(at),
    effects: setPending.of(again.length ? { pos: at, fresh: again, rejoin: null } : null),
    userEvent: `select.format.${kind}`,
  });
  const pending = state.field(pendingField);
  if (pending && pending.pos === pos) return arm(toggled(pending, kind));
  const close = closeRun(state, pos);
  const c = close.findIndex((s) => s.kind === kind);
  if (c >= 0) return leave(close[c].span.close.to, close.slice(0, c).map((s) => s.kind));
  const open = openRun(state, pos);
  const o = open.findIndex((s) => s.kind === kind);
  if (o >= 0) return leave(open[o].span.open.from, open.slice(0, o).map((s) => s.kind));
  const span = spanAt(state, kind, pos);
  if (span) {
    if (span.close.to === pos) return arm({ pos, fresh: [], rejoin: { ...span.close, kinds: [kind], side: 'close' } });
    if (span.open.from === pos) return arm({ pos, fresh: [], rejoin: { ...span.open, kinds: [kind], side: 'open' } });
    return null;
  }
  if (emptyPairAt(state, kind, pos)) return null;
  const word = wordAt(state, pos);
  if (word && word.from < pos && pos < word.to) return null;
  return arm({ pos, fresh: [kind], rejoin: null });
}

function toggleInline(kind: InlineKind) {
  return (view: Target): boolean => {
    if (blocked(view)) return false;
    const { state } = view;
    const main = state.selection.main;
    if (state.selection.ranges.length === 1 && main.empty && state.field(pendingField, false) !== undefined) {
      const step = typingStep(state, kind, main.head);
      if (step) {
        view.dispatch(step);
        return true;
      }
    }
    const edits = new Edits(state);
    const mark = INLINE[kind].mark;
    state.selection.ranges.forEach((r, i) => {
      if (r.empty) {
        const pos = r.head;
        const span = spanAt(state, kind, pos);
        if (span) {
          edits.del(span.open);
          edits.del(span.close);
        } else if (emptyPairAt(state, kind, pos)) {
          edits.del({ from: pos - mark.length, to: pos + mark.length });
        } else {
          const word = wordAt(state, pos);
          if (word && word.from < pos && pos < word.to) {
            applyInline(state, edits, kind, word.from, word.to);
            edits.assoc.set(i, -1);
          }
        }
        return;
      }
      const segs = segments(state, r.from, r.to);
      const on = segs.length > 0 && segs.every((s) => fullyMarked(state, kind, s.from, s.to));
      for (const s of segs) (on ? removeInline : applyInline)(state, edits, kind, s.from, s.to);
    });
    return commit(view, kind, edits);
  };
}

export const toggleBold = toggleInline('bold');
export const toggleItalic = toggleInline('italic');
export const toggleStrike = toggleInline('strike');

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

const levelOf = (node: SyntaxNode | null): number => (node ? Number(node.name.slice(-1)) : 0);

function touchedLines(state: EditorState, ranges: readonly SelectionRange[]): Line[] {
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

function headingLines(state: EditorState, ranges: readonly SelectionRange[] = state.selection.ranges): { line: Line; node: SyntaxNode | null }[] {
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

export function toggleHeading(level: HeadingLevel) {
  return (view: Target): boolean => {
    if (blocked(view)) return false;
    const { state } = view;
    const lines = headingLines(state);
    if (!lines.length) return true;
    const target = level && lines.every((l) => levelOf(l.node) === level) ? 0 : level;
    const edits = new Edits(state);
    const hashes = '#'.repeat(target);
    for (const { line, node } of lines) {
      if (node?.name.startsWith('ATX')) {
        const mark = node.firstChild!;
        if (target === 0) {
          edits.del({ from: mark.from, to: contentStart(state, line) });
          const close = line.text.match(/[ \t]+#+[ \t]*$/);
          if (close && node.lastChild !== mark) edits.del({ from: line.to - close[0].length, to: line.to });
        } else edits.replace(mark.from, mark.to, hashes);
      } else if (node?.name.startsWith('Setext')) {
        const underline = state.doc.lineAt(node.to);
        const lastText = state.doc.line(underline.number - 1);
        edits.del({ from: lastText.to, to: underline.to });
        if (target) edits.ins(contentStart(state, line), hashes + ' ');
      } else if (target) {
        edits.ins(contentStart(state, line), hashes + ' ');
      }
    }
    state.selection.ranges.forEach((r, i) => r.empty && edits.assoc.set(i, 1));
    return commit(view, `heading${target}`, edits);
  };
}

const QUOTED = /^[ \t]{0,3}>/;

export function toggleQuote(view: Target): boolean {
  if (blocked(view)) return false;
  const { state } = view;
  const lines = touchedLines(state, state.selection.ranges).filter((l) => !isBlank(l));
  if (!lines.length) return true;
  const all = lines.every((l) => QUOTED.test(l.text));
  const edits = new Edits(state);
  for (const line of lines) {
    if (all) {
      const m = line.text.match(/^[ \t]{0,3}>[ \t]?/)!;
      edits.del({ from: line.from + m[0].indexOf('>'), to: line.from + m[0].length });
    } else if (!QUOTED.test(line.text)) edits.ins(line.from, '> ');
  }
  state.selection.ranges.forEach((r, i) => r.empty && edits.assoc.set(i, 1));
  return commit(view, 'quote', edits);
}

export interface LinkInfo {
  from: number;
  to: number;
  textFrom: number;
  textTo: number;
  url: string;
  urlFrom: number;
  urlTo: number;
}

export function linkAt(state: EditorState, from: number, to = from): LinkInfo | null {
  let node: SyntaxNode | null = treeOf(state, to).resolveInner(from, 1);
  for (; node; node = node.parent) if (node.name === 'Link') break;
  if (!node || to > node.to) {
    node = treeOf(state, to).resolveInner(from, -1);
    for (; node; node = node.parent) if (node.name === 'Link') break;
    if (!node || to > node.to || from < node.from) return null;
  }
  const marks: SyntaxNode[] = [];
  let url: SyntaxNode | null = null;
  for (let c = node.firstChild; c; c = c.nextSibling) {
    if (c.name === 'LinkMark') marks.push(c);
    else if (c.name === 'URL') url = c;
  }
  if (marks.length < 2 || !url || state.sliceDoc(marks[1].from, marks[1].to) !== ']') return null;
  return {
    from: node.from,
    to: node.to,
    textFrom: marks[0].to,
    textTo: marks[1].from,
    url: state.sliceDoc(url.from, url.to),
    urlFrom: url.from,
    urlTo: url.to,
  };
}

export function normalizeUrl(raw: string): string {
  let url = raw.trim();
  if (!url) return '';
  if (url.startsWith('//')) url = 'https:' + url;
  else if (!/^[a-z][a-z0-9+.-]*:/i.test(url) && !/^[#/?]/.test(url)) {
    if (/^[^\s@/]+@[^\s@/]+\.[^\s@/]+$/.test(url)) url = 'mailto:' + url;
    else url = 'https://' + url;
  }
  return url.replace(/ /g, '%20').replace(/\(/g, '%28').replace(/\)/g, '%29').replace(/</g, '%3C').replace(/>/g, '%3E');
}

export function setLink(url: string) {
  return (view: Target): boolean => {
    if (blocked(view)) return false;
    const href = normalizeUrl(url);
    if (!href) return removeLink(view);
    const { state } = view;
    const edits = new Edits(state);
    state.selection.ranges.forEach((r, i) => {
      const link = linkAt(state, r.from, r.to);
      if (link) return edits.replace(link.urlFrom, link.urlTo, href);
      if (!r.empty) {
        for (const s of segments(state, r.from, r.to)) {
          edits.ins(s.from, '[');
          edits.ins(s.to, `](${href})`);
        }
        return;
      }
      const word = wordAt(state, r.head);
      if (word) {
        edits.ins(word.from, '[');
        edits.ins(word.to, `](${href})`);
        edits.assoc.set(i, r.head === word.from ? 1 : -1);
      } else {
        const text = url.trim().replace(/[[\]]/g, '');
        edits.ins(r.head, `[${text}](${href})`);
        edits.caret.set(i, { pos: r.head, shift: text.length + href.length + 4 });
      }
    });
    return commit(view, 'link', edits);
  };
}

export function removeLink(view: Target): boolean {
  if (blocked(view)) return false;
  const { state } = view;
  const edits = new Edits(state);
  for (const r of state.selection.ranges) {
    const link = linkAt(state, r.from, r.to);
    if (!link) continue;
    edits.del({ from: link.from, to: link.textFrom });
    edits.del({ from: link.textTo, to: link.to });
  }
  return commit(view, 'unlink', edits);
}

const activeCache = new WeakMap<EditorState, ActiveFormats>();

export function activeFormats(state: EditorState): ActiveFormats {
  const cached = activeCache.get(state);
  if (cached) return cached;
  const budget = parseBudget;
  parseBudget = 0;
  try {
    const out = computeActive(state);
    activeCache.set(state, out);
    return out;
  } finally {
    parseBudget = budget;
  }
}

export function typingKinds(state: EditorState): InlineKind[] {
  if (!state.selection.main.empty) return [];
  const budget = parseBudget;
  parseBudget = 0;
  try {
    return caretKinds(state);
  } finally {
    parseBudget = budget;
  }
}

function caretKinds(state: EditorState): InlineKind[] {
  const pos = state.selection.main.head;
  const armed = state.selection.ranges.length === 1 ? pendingKinds(state.field(pendingField, false) ?? null) : [];
  return INLINE_ORDER.filter((k) => armed.includes(k) || inSpanText(state, k, pos));
}

function computeActive(state: EditorState): ActiveFormats {
  const r = state.selection.main;
  const typing = r.empty ? caretKinds(state) : [];
  const inline = (kind: InlineKind) => {
    if (r.empty) return typing.includes(kind);
    const segs = segments(state, r.from, r.to);
    return segs.length > 0 && segs.every((s) => fullyMarked(state, kind, s.from, s.to));
  };
  const lines = headingLines(state, [r]);
  const levels = lines.map((l) => levelOf(l.node));
  const level = levels.length && levels.every((l) => l === levels[0]) && levels[0] <= 3 ? (levels[0] as HeadingLevel) : 0;
  const quoteLines = touchedLines(state, [r]).filter((l) => !isBlank(l));
  const out: ActiveFormats = {
    bold: inline('bold'),
    italic: inline('italic'),
    strike: inline('strike'),
    heading: level,
    quote: quoteLines.length > 0 && quoteLines.every((l) => QUOTED.test(l.text)),
    link: !!linkAt(state, r.from, r.to),
  };
  return out;
}

