import { syntaxTree } from '@codemirror/language';
import { Facet, type EditorState, type Range } from '@codemirror/state';
import { Decoration, WidgetType, type DecorationSet, type EditorView } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { t } from '../../i18n';
import { imeSafeDecorations } from '../ime';
import { editorLocale } from '../locale';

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

export function buildLive(view: EditorView): DecorationSet {
  const { state } = view;
  const doc = state.doc;
  const spans = activeLines(state);
  const revealed = state.facet(marksMode) === 'never' ? [] : spans;
  const lineOf = (pos: number) => doc.lineAt(pos).number;
  const never = state.facet(marksMode) === 'never';
  const hidden = (from: number, to: number) => !touches(revealed, lineOf(from), lineOf(to));
  const untouched = (node: { from: number; to: number }) => never || !touched(state, node.from, node.to);
  const address = (node: SyntaxNode) => {
    if (never) return;
    const addr = addressOf(state, node);
    if (!addr || touchedExactly(state, addr.from, addr.to) || lineOf(addr.from) !== lineOf(addr.to)) return;
    push(Decoration.replace({ widget: new AddressWidget(doc.sliceString(addr.from + 1, addr.to - 1).trim()) }).range(addr.from, addr.to));
  };
  const out: Range<Decoration>[] = [];
  const seen = new Set<string>();
  const push = (range: Range<Decoration>) => {
    const key = `${range.from}:${range.to}`;
    if (seen.has(key)) return;
    seen.add(key);
    out.push(range);
  };
  const hide = (from: number, to: number) => {
    if (to > from && lineOf(from) === lineOf(to)) push(HIDE.range(from, to));
  };
  const quoteLines = new Set<number>();
  const lines: Range<Decoration>[] = [];
  const tree = syntaxTree(state);

  for (const { from, to } of view.visibleRanges) {
    const [vFirst, vLast] = [lineOf(from), lineOf(to)];
    for (const [a, b] of spans) {
      for (let n = Math.max(a, vFirst); n <= Math.min(b, vLast); n++) lines.push(ACTIVE_LINE.range(doc.line(n).from));
    }
    tree.iterate({
      from,
      to,
      enter(ref) {
        const node = ref.node;
        switch (ref.name) {
          case 'HeaderMark': {
            const heading = node.parent!;
            if (heading.name.startsWith('Setext')) {
              const line = doc.lineAt(ref.from);
              if (hidden(heading.from, heading.to)) hide(line.from, line.to);
            } else if (hidden(ref.from, ref.to)) {
              if (node.prevSibling) {
                let start = ref.from;
                while (start > heading.from && /[ \t]/.test(doc.sliceString(start - 1, start))) start--;
                hide(start, ref.to);
              } else {
                let end = ref.to;
                while (end < heading.to && /[ \t]/.test(doc.sliceString(end, end + 1))) end++;
                hide(ref.from, end);
              }
            }
            return;
          }
          case 'EmphasisMark':
          case 'StrikethroughMark':
            if (untouched(node.parent ?? node)) hide(ref.from, ref.to);
            return;
          case 'HardBreak':
            if (doc.sliceString(ref.from, ref.from + 1) === '\\' && untouched({ from: ref.from, to: ref.from + 1 })) hide(ref.from, ref.from + 1);
            return;
          case 'CodeMark':
            if (node.parent?.name === 'InlineCode' && untouched(node.parent)) hide(ref.from, ref.to);
            return;
          case 'Link': {
            if (!untouched(node)) {
              address(node);
              return;
            }
            const marks = childrenNamed(node, 'LinkMark');
            if (marks.length < 2) return;
            hide(marks[0].from, marks[0].to);
            hide(marks[1].from, ref.to);
            return;
          }
          case 'Autolink': {
            const marks = childrenNamed(node, 'LinkMark');
            if (marks.length === 2 && untouched(node)) {
              hide(marks[0].from, marks[0].to);
              hide(marks[1].from, marks[1].to);
            }
            return false;
          }
          case 'Image':
            address(node);
            return false;
          case 'Blockquote': {
            const first = Math.max(lineOf(ref.from), lineOf(from));
            const last = Math.min(lineOf(ref.to), lineOf(to));
            for (let n = first; n <= last; n++) {
              if (quoteLines.has(n)) continue;
              quoteLines.add(n);
              lines.push(QUOTE_LINE.range(doc.line(n).from));
            }
            return;
          }
          case 'QuoteMark':
            if (hidden(ref.from, ref.to)) {
              const space = doc.sliceString(ref.to, ref.to + 1) === ' ' ? 1 : 0;
              hide(ref.from, ref.to + space);
            }
            return;
          case 'ListMark':
            if (node.parent?.parent?.name === 'BulletList' && hidden(ref.from, ref.to)) {
              push(BULLET.range(ref.from, ref.to));
            }
            return;
          case 'HorizontalRule':
            if (hidden(ref.from, ref.to)) push(sceneBreak().range(ref.from, ref.to));
            return false;
          case 'FencedCode':
          case 'CodeBlock':
          case 'HTMLBlock':
          case 'CommentBlock':
            return false;
        }
      },
    });
  }
  return Decoration.set([...lines, ...out], true);
}

export const liveStyling = imeSafeDecorations(buildLive, {
  needsRebuild: (u) =>
    u.docChanged ||
    u.viewportChanged ||
    syntaxTree(u.startState) !== syntaxTree(u.state) ||
    (u.selectionSet && revealKey(u.startState) !== revealKey(u.state)) ||
    u.startState.facet(editorLocale) !== u.state.facet(editorLocale) ||
    u.startState.facet(marksMode) !== u.state.facet(marksMode),
});
