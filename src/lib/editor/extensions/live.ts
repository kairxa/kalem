import { syntaxTree } from '@codemirror/language';
import { Facet, type EditorState, type Range } from '@codemirror/state';
import { Decoration, WidgetType, type DecorationSet, type EditorView } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { t } from '../../i18n';
import { imeSafeDecorations } from '../ime';
import { editorLocale } from '../locale';
import { comicMode, isComicShotCueLink, ROUGH_DIRECTIVE_RE } from './comicMode';

export type MarksMode = 'active-line' | 'never';
export const marksMode = Facet.define<MarksMode, MarksMode>({ combine: (values) => values[0] ?? 'active-line' });

export type LineSpans = readonly (readonly [number, number])[];

const spansCache = new WeakMap<EditorState, LineSpans>();

export function activeLines(state: EditorState): LineSpans {
  const cached = spansCache.get(state);
  if (cached) return cached;
  const spans = state.selection.ranges
    .map((r) => [state.doc.lineAt(r.from).number, state.doc.lineAt(r.to).number] as [number, number])
    .sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const s of spans) {
    const last = merged.at(-1);
    if (last && s[0] <= last[1] + 1) last[1] = Math.max(last[1], s[1]);
    else merged.push([s[0], s[1]]);
  }
  spansCache.set(state, merged);
  return merged;
}

export function touched(state: EditorState, from: number, to: number): boolean {
  const lo = from > 0 && state.doc.lineAt(from).from !== from ? from - 1 : from;
  const hi = to < state.doc.length && state.doc.lineAt(to).to !== to ? to + 1 : to;
  return state.selection.ranges.some((r) => r.from <= hi && r.to >= lo);
}

function touchedExactly(state: EditorState, from: number, to: number): boolean {
  return state.selection.ranges.some((r) => r.from <= to && r.to >= from);
}

const INLINE = new Set([
  'Emphasis',
  'StrongEmphasis',
  'Strikethrough',
  'InlineCode',
  'Link',
  'Autolink',
  'Image',
  'HardBreak',
  'FootnoteReference',
  'Furigana',
  'CriticInsert',
  'CriticDelete',
  'CriticSubstitute',
  'CriticHighlight',
  'CriticComment',
]);

function addressOf(state: EditorState, node: SyntaxNode): { from: number; to: number } | null {
  const marks = childrenNamed(node, 'LinkMark');
  if (marks.length < 4) return null;
  const open = marks[marks.length - 2];
  const close = marks[marks.length - 1];
  if (state.sliceDoc(open.from, open.to) !== '(' || state.sliceDoc(close.from, close.to) !== ')') return null;
  return { from: open.from, to: close.to };
}

const keyCache = new WeakMap<EditorState, string>();

export function revealKey(state: EditorState): string {
  const cached = keyCache.get(state);
  if (cached !== undefined) return cached;
  const parts: string[] = activeLines(state).map(([a, b]) => `${a}-${b}`);
  if (state.facet(marksMode) === 'never') {
    const key = parts.join(' ');
    keyCache.set(state, key);
    return key;
  }
  const tree = syntaxTree(state);
  const len = state.doc.length;
  for (const r of state.selection.ranges) {
    tree.iterate({
      from: Math.max(0, r.from - 1),
      to: Math.min(len, r.to + 1),
      enter(ref) {
        if (!INLINE.has(ref.name) || !touched(state, ref.from, ref.to)) return;
        parts.push(`${ref.name}@${ref.from}`);
        if (ref.name === 'Link' || ref.name === 'Image') {
          const addr = addressOf(state, ref.node);
          if (addr && touchedExactly(state, addr.from, addr.to)) parts.push(`addr@${addr.from}`);
        }
      },
    });
  }
  const key = parts.join(' ');
  keyCache.set(state, key);
  return key;
}

function touches(spans: LineSpans, first: number, last: number): boolean {
  return spans.some(([a, b]) => a <= last && b >= first);
}

class RubyReadingWidget extends WidgetType {
  constructor(readonly reading: string) {
    super();
  }
  eq(other: RubyReadingWidget): boolean {
    return other.reading === this.reading;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('rt');
    el.className = 'cm-ruby-rt';
    el.textContent = this.reading;
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

class BulletWidget extends WidgetType {
  eq(): boolean {
    return true;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('span');
    el.className = 'cm-md-bullet';
    el.setAttribute('aria-hidden', 'true');
    el.textContent = '•';
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

class AddressWidget extends WidgetType {
  constructor(readonly address: string) {
    super();
  }
  eq(other: AddressWidget): boolean {
    return other.address === this.address;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('span');
    el.className = 'cm-md-addr';
    el.title = this.address;
    el.textContent = '(…)';
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

class SceneBreakWidget extends WidgetType {
  constructor(readonly label: string) {
    super();
  }
  eq(other: SceneBreakWidget): boolean {
    return other.label === this.label;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('span');
    el.className = 'cm-scene-break';
    el.setAttribute('role', 'separator');
    el.setAttribute('aria-label', this.label);
    el.title = this.label;
    el.textContent = '⁂';
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

const HIDE = Decoration.replace({ live: 'hide' });
const BULLET = Decoration.replace({ widget: new BulletWidget(), live: 'bullet' });
const QUOTE_LINE = Decoration.line({ class: 'cm-md-bq' });
const ACTIVE_LINE = Decoration.line({ class: 'cm-activeLine' });
const breaks = new Map<string, Decoration>();
function sceneBreak(): Decoration {
  const label = t('editor.sceneBreak');
  let deco = breaks.get(label);
  if (!deco) breaks.set(label, (deco = Decoration.replace({ widget: new SceneBreakWidget(label), live: 'break' })));
  return deco;
}

function childrenNamed(node: SyntaxNode, name: string): SyntaxNode[] {
  const out: SyntaxNode[] = [];
  for (let c = node.firstChild; c; c = c.nextSibling) if (c.name === name) out.push(c);
  return out;
}

interface LiveCtx {
  state: EditorState;
  doc: EditorState['doc'];
  lineOf: (pos: number) => number;
  hidden: (from: number, to: number) => boolean;
  untouched: (node: { from: number; to: number }) => boolean;
  address: (node: SyntaxNode) => void;
  push: (range: Range<Decoration>) => void;
  hide: (from: number, to: number) => void;
  quoteLines: Set<number>;
  lines: Range<Decoration>[];
}

function visitHeaderMark(ctx: LiveCtx, node: SyntaxNode): void {
  const heading = node.parent!;
  if (heading.name.startsWith('Setext')) {
    const line = ctx.doc.lineAt(node.from);
    if (ctx.hidden(heading.from, heading.to)) ctx.hide(line.from, line.to);
    return;
  }
  if (!ctx.hidden(node.from, node.to)) return;
  if (node.prevSibling) {
    let start = node.from;
    while (start > heading.from && /[ \t]/.test(ctx.doc.sliceString(start - 1, start))) start--;
    ctx.hide(start, node.to);
  } else {
    let end = node.to;
    while (end < heading.to && /[ \t]/.test(ctx.doc.sliceString(end, end + 1))) end++;
    ctx.hide(node.from, end);
  }
}

function visitLink(ctx: LiveCtx, node: SyntaxNode): void {
  if (isComicShotCueLink(ctx.state, node)) return;
  if (!ctx.untouched(node)) {
    ctx.address(node);
    return;
  }
  const marks = childrenNamed(node, 'LinkMark');
  if (marks.length < 2) return;
  ctx.hide(marks[0].from, marks[0].to);
  ctx.hide(marks[1].from, node.to);
}

function visitAutolink(ctx: LiveCtx, node: SyntaxNode): false {
  const marks = childrenNamed(node, 'LinkMark');
  if (marks.length === 2 && ctx.untouched(node)) {
    ctx.hide(marks[0].from, marks[0].to);
    ctx.hide(marks[1].from, marks[1].to);
  }
  return false;
}

function visitBlockquote(ctx: LiveCtx, node: SyntaxNode, rangeFrom: number, rangeTo: number): void {
  const first = Math.max(ctx.lineOf(node.from), ctx.lineOf(rangeFrom));
  const last = Math.min(ctx.lineOf(node.to), ctx.lineOf(rangeTo));
  for (let n = first; n <= last; n++) {
    if (ctx.quoteLines.has(n)) continue;
    ctx.quoteLines.add(n);
    ctx.lines.push(QUOTE_LINE.range(ctx.doc.line(n).from));
  }
}

const SKIP_NODES = new Set(['FencedCode', 'CodeBlock', 'HTMLBlock', 'CommentBlock']);

function visitFurigana(ctx: LiveCtx, node: SyntaxNode): boolean {
  if (ctx.state.facet(comicMode) || !ctx.untouched(node)) return false;
  const marks = childrenNamed(node, 'FuriganaMark');
  const readingNode = node.getChild('FuriganaReading');
  if (marks.length < 3 || !readingNode) return false;
  const reading = ctx.doc.sliceString(readingNode.from, readingNode.to);
  ctx.hide(marks[0].from, marks[0].to);
  ctx.push(Decoration.replace({ widget: new RubyReadingWidget(reading), live: 'hide' }).range(marks[1].from, node.to));
  return false;
}

function visitInlineLive(ctx: LiveCtx, name: string, node: SyntaxNode): boolean | undefined {
  if (name === 'EmphasisMark' || name === 'StrikethroughMark') {
    if (ctx.untouched(node.parent ?? node)) ctx.hide(node.from, node.to);
    return true;
  }
  if (name === 'HardBreak') {
    if (ctx.doc.sliceString(node.from, node.from + 1) === '\\' && ctx.untouched({ from: node.from, to: node.from + 1 })) {
      ctx.hide(node.from, node.from + 1);
    }
    return true;
  }
  if (name === 'CodeMark') {
    if (node.parent?.name === 'InlineCode' && ctx.untouched(node.parent)) ctx.hide(node.from, node.to);
    return true;
  }
  if (name === 'Furigana') return visitFurigana(ctx, node);
  if (name === 'Link') {
    visitLink(ctx, node);
    return true;
  }
  if (name === 'Autolink') return visitAutolink(ctx, node);
  if (name === 'Image') {
    if (ctx.state.facet(comicMode) && ROUGH_DIRECTIVE_RE.test(ctx.doc.lineAt(node.from).text.trim())) {
      return false;
    }
    ctx.address(node);
    return false;
  }
  return undefined;
}

function visitLiveNode(ctx: LiveCtx, name: string, node: SyntaxNode, rangeFrom: number, rangeTo: number): boolean | void {
  if (SKIP_NODES.has(name)) return false;
  const inline = visitInlineLive(ctx, name, node);
  if (inline !== undefined) return inline ? undefined : false;
  if (name === 'HeaderMark') return visitHeaderMark(ctx, node);
  if (name === 'Blockquote') return visitBlockquote(ctx, node, rangeFrom, rangeTo);
  if (name === 'QuoteMark') {
    if (ctx.hidden(node.from, node.to)) {
      const space = ctx.doc.sliceString(node.to, node.to + 1) === ' ' ? 1 : 0;
      ctx.hide(node.from, node.to + space);
    }
    return;
  }
  if (name === 'ListMark') {
    if (node.parent?.parent?.name === 'BulletList' && ctx.hidden(node.from, node.to)) {
      ctx.push(BULLET.range(node.from, node.to));
    }
    return;
  }
  if (name === 'HorizontalRule') {
    if (ctx.hidden(node.from, node.to)) ctx.push(sceneBreak().range(node.from, node.to));
    return false;
  }
}

export function buildLive(view: EditorView): DecorationSet {
  const { state } = view;
  const doc = state.doc;
  const spans = activeLines(state);
  const revealed = state.facet(marksMode) === 'never' ? [] : spans;
  const lineOf = (pos: number) => doc.lineAt(pos).number;
  const never = state.facet(marksMode) === 'never';
  const out: Range<Decoration>[] = [];
  const seen = new Set<string>();
  const push = (range: Range<Decoration>) => {
    const key = `${range.from}:${range.to}`;
    if (seen.has(key)) return;
    seen.add(key);
    out.push(range);
  };
  const ctx: LiveCtx = {
    state,
    doc,
    lineOf,
    hidden: (from, to) => !touches(revealed, lineOf(from), lineOf(to)),
    untouched: (node) => never || !touched(state, node.from, node.to),
    address: (node) => {
      if (never) return;
      const addr = addressOf(state, node);
      if (!addr || touchedExactly(state, addr.from, addr.to) || lineOf(addr.from) !== lineOf(addr.to)) return;
      push(Decoration.replace({ widget: new AddressWidget(doc.sliceString(addr.from + 1, addr.to - 1).trim()) }).range(addr.from, addr.to));
    },
    push,
    hide: (from, to) => {
      if (to > from && lineOf(from) === lineOf(to)) push(HIDE.range(from, to));
    },
    quoteLines: new Set<number>(),
    lines: [],
  };
  const tree = syntaxTree(state);

  for (const { from, to } of view.visibleRanges) {
    const [vFirst, vLast] = [lineOf(from), lineOf(to)];
    for (const [a, b] of spans) {
      for (let n = Math.max(a, vFirst); n <= Math.min(b, vLast); n++) ctx.lines.push(ACTIVE_LINE.range(doc.line(n).from));
    }
    tree.iterate({
      from,
      to,
      enter: (ref) => visitLiveNode(ctx, ref.name, ref.node, from, to),
    });
  }
  return Decoration.set([...ctx.lines, ...out], true);
}

export const liveStyling = imeSafeDecorations(buildLive, {
  needsRebuild: (u) =>
    u.docChanged ||
    u.viewportChanged ||
    syntaxTree(u.startState) !== syntaxTree(u.state) ||
    (u.selectionSet && revealKey(u.startState) !== revealKey(u.state)) ||
    u.startState.facet(editorLocale) !== u.state.facet(editorLocale) ||
    u.startState.facet(marksMode) !== u.state.facet(marksMode) ||
    u.startState.facet(comicMode) !== u.state.facet(comicMode),
});
