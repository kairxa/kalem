import { EditorSelection, type EditorState, type TransactionSpec } from '@codemirror/state';
import type { SyntaxNode } from '@lezer/common';
import {
  blocked,
  commit,
  contentStart,
  Edits,
  headingLines,
  INLINE,
  INLINE_ORDER,
  isBlank,
  isSpace,
  levelOf,
  segments,
  touchedLines,
  treeOf,
  withZeroParseBudget,
  wordAt,
  type ActiveFormats,
  type HeadingLevel,
  type InlineKind,
  type Target,
} from './formatCore';
import { checkRubyFlank, widenOutsideFurigana, type LineOp } from './formatRuby';
import { t } from '../i18n';
import { ui } from '../stores/ui.svelte';
import { pendingField, pendingKinds, setPending, toggled, type Pending } from './pendingFormats';

export { contentStart, INLINE, INLINE_ORDER, wordAt, type ActiveFormats, type HeadingLevel, type InlineKind };

const MARK_NODES = new Set(['EmphasisMark', 'StrikethroughMark', 'CodeMark', 'LinkMark', 'LinkTitle', 'LinkLabel', 'HardBreak', 'FuriganaMark', 'FuriganaReading']);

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

function applyInline(state: EditorState, edits: Edits, kind: InlineKind, from: number, to: number): boolean {
  const widened = widenOutsideFurigana(state, from, to);
  from = widened.from;
  to = widened.to;
  const spans = spansOf(state, kind, from, to);
  const mark = INLINE[kind].mark;
  let open = from;
  let close = to;
  for (const s of spans) {
    if (s.from < open) open = s.from;
    if (s.to > close) close = s.to;
  }
  const ops: LineOp[] = [];
  for (const s of spans) {
    ops.push({ from: s.open.from, to: s.open.to, insert: '' });
    ops.push({ from: s.close.from, to: s.close.to, insert: '' });
  }
  ops.push({ from: open, to: open, insert: mark });
  ops.push({ from: close, to: close, insert: mark });
  if (!checkRubyFlank(state, kind, open, ops, [{ from: open, to: close }])) {
    return false;
  }
  for (const s of spans) {
    edits.del(s.open);
    edits.del(s.close);
  }
  edits.ins(open, mark);
  edits.ins(close, mark);
  return true;
}

function removeInline(state: EditorState, edits: Edits, kind: InlineKind, from: number, to: number): boolean {
  const widened = widenOutsideFurigana(state, from, to);
  from = widened.from;
  to = widened.to;
  const ops: LineOp[] = [];
  const mustCover: { from: number; to: number }[] = [];
  const pendingDels: { from: number; to: number }[] = [];
  const pendingIns: { at: number; text: string }[] = [];
  for (const s of spansOf(state, kind, from, to)) {
    if (s.close.from <= from || s.open.to >= to) continue;
    if (hasText(state, s.open.to, Math.min(from, s.close.from))) {
      let end = from;
      while (end > s.open.to && isSpace(state.sliceDoc(end - 1, end))) end--;
      pendingIns.push({ at: end, text: s.mark });
      ops.push({ from: end, to: end, insert: s.mark });
      mustCover.push({ from: s.open.to, to: end });
    } else {
      pendingDels.push(s.open);
      ops.push({ from: s.open.from, to: s.open.to, insert: '' });
    }
    if (hasText(state, Math.max(to, s.open.to), s.close.from)) {
      let start = to;
      while (start < s.close.from && isSpace(state.sliceDoc(start, start + 1))) start++;
      pendingIns.push({ at: start, text: s.mark });
      ops.push({ from: start, to: start, insert: s.mark });
      mustCover.push({ from: start, to: s.close.from });
    } else {
      pendingDels.push(s.close);
      ops.push({ from: s.close.from, to: s.close.to, insert: '' });
    }
  }
  if (!checkRubyFlank(state, kind, from, ops, mustCover)) {
    return false;
  }
  for (const d of pendingDels) edits.del(d);
  for (const ins of pendingIns) edits.ins(ins.at, ins.text);
  return true;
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
    let refusedRubyFlank = false;
    let anyApplied = false;
    state.selection.ranges.forEach((r, i) => {
      if (r.empty) {
        const pos = r.head;
        const span = spanAt(state, kind, pos);
        if (span) {
          edits.del(span.open);
          edits.del(span.close);
          anyApplied = true;
        } else if (emptyPairAt(state, kind, pos)) {
          edits.del({ from: pos - mark.length, to: pos + mark.length });
          anyApplied = true;
        } else {
          const word = wordAt(state, pos);
          if (word && word.from < pos && pos < word.to) {
            if (applyInline(state, edits, kind, word.from, word.to)) {
              edits.assoc.set(i, -1);
              anyApplied = true;
            } else {
              refusedRubyFlank = true;
            }
          }
        }
        return;
      }
      const segs = segments(state, r.from, r.to);
      const on = segs.length > 0 && segs.every((s) => fullyMarked(state, kind, s.from, s.to));
      for (const s of segs) {
        if (on) {
          if (removeInline(state, edits, kind, s.from, s.to)) {
            anyApplied = true;
          } else {
            refusedRubyFlank = true;
          }
        } else if (applyInline(state, edits, kind, s.from, s.to)) {
          anyApplied = true;
        } else {
          refusedRubyFlank = true;
        }
      }
    });
    if (refusedRubyFlank && !anyApplied) {
      ui.toast(t('furigana.formatFlankingRefused'), 'info', { key: 'furigana-format' });
      return false;
    }
    return commit(view, kind, edits);
  };
}

export const toggleBold = toggleInline('bold');
export const toggleItalic = toggleInline('italic');
export const toggleStrike = toggleInline('strike');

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
  return withZeroParseBudget(() => {
    const out = computeActive(state);
    activeCache.set(state, out);
    return out;
  });
}

export function typingKinds(state: EditorState): InlineKind[] {
  if (!state.selection.main.empty) return [];
  return withZeroParseBudget(() => caretKinds(state));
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
  return {
    bold: inline('bold'),
    italic: inline('italic'),
    strike: inline('strike'),
    heading: level,
    quote: quoteLines.length > 0 && quoteLines.every((l) => QUOTED.test(l.text)),
    link: !!linkAt(state, r.from, r.to),
  };
}
