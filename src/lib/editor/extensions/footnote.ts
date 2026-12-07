import { syntaxTree } from '@codemirror/language';
import type { Range } from '@codemirror/state';
import { Decoration, WidgetType, type DecorationSet, type EditorView } from '@codemirror/view';
import { t } from '../../i18n';
import { isMobileOs } from '../../platform';
import { dialectOf, footnoteId, type DialectIndex } from '../dialect/state';
import { imeSafeDecorations } from '../ime';
import { editorLocale } from '../locale';
import { activeLines, marksMode, revealKey, touched, type LineSpans } from './live';

class RefWidget extends WidgetType {
  constructor(
    readonly label: string,
    readonly n: number,
    readonly aria: string,
  ) {
    super();
  }
  eq(other: RefWidget): boolean {
    return other.label === this.label && other.n === this.n && other.aria === this.aria;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('sup');
    el.className = 'cm-footnote-ref';
    el.dataset.label = this.label;
    el.dataset.number = String(this.n);
    el.dataset.noteId = footnoteId(this.label);
    el.setAttribute('role', 'doc-noteref');
    el.setAttribute('aria-label', this.aria);
    el.textContent = String(this.n);
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

class NumWidget extends WidgetType {
  constructor(
    readonly label: string,
    readonly text: string,
  ) {
    super();
  }
  eq(other: NumWidget): boolean {
    return other.label === this.label && other.text === this.text;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('span');
    el.className = 'cm-footnote-num';
    el.dataset.label = this.label;
    el.textContent = this.text;
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

const DEF_LINE = Decoration.line({ class: 'cm-footnote-def' });
const SOURCE = Decoration.mark({ class: 'cm-footnote-src' });
const MARK = Decoration.mark({ class: 'cm-footnote-mark cm-md-mark' });

const touches = (spans: LineSpans, first: number, last: number) => spans.some(([a, b]) => a <= last && b >= first);

export function buildFootnotes(view: EditorView): DecorationSet {
  const { state } = view;
  const doc = state.doc;
  const unfocusedAndroid = isMobileOs() && !view.hasFocus;
  const never = state.facet(marksMode) === 'never' || unfocusedAndroid;
  const revealed = never ? [] : activeLines(state);
  const lineOf = (pos: number) => doc.lineAt(pos).number;
  const shown = (from: number, to: number) => touches(revealed, lineOf(from), lineOf(to));
  const out: Range<Decoration>[] = [];
  const lines = new Set<number>();
  const seen = new Set<number>();
  let index: DialectIndex | null = null;
  const idx = () => (index ??= dialectOf(state));
  const tree = syntaxTree(state);

  const addRef = (refFrom: number, refTo: number) => {
    if (seen.has(refFrom)) return;
    seen.add(refFrom);
    const label = state.sliceDoc(refFrom + 2, refTo - 1);
    const n = idx().numbers.get(label);
    if (n === undefined) {
      const defined = idx().defs.some((d) => d.label === label);
      if (!defined && idx().complete) out.push(Decoration.mark({ class: 'cm-footnote-dangling', attributes: { title: t('editor.footnoteMissing', { label }) } }).range(refFrom, refTo));
    } else if (!never && touched(state, refFrom, refTo)) {
      out.push(SOURCE.range(refFrom, refTo));
    } else {
      out.push(Decoration.replace({ widget: new RefWidget(label, n, t('editor.footnoteRef', { n })), live: 'widget', footnote: true }).range(refFrom, refTo));
    }
  };

  const addDef = (refFrom: number, refTo: number, node: { getChild: (n: string) => { from: number; to: number } | null; getChildren: (n: string) => { from: number; to: number }[] }, rangeFrom: number, rangeTo: number) => {
    if (!seen.has(refFrom)) {
      seen.add(refFrom);
      const label = node.getChild('FootnoteLabel');
      const marks = node.getChildren('FootnoteMark');
      if (label && marks.length >= 2) {
        const name = state.sliceDoc(label.from, label.to);
        let end = marks[1].to;
        if (state.sliceDoc(end, end + 1) === ' ') end++;
        if (shown(refFrom, end)) {
          out.push(MARK.range(refFrom, end));
        } else {
          const n = idx().numbers.get(name);
          out.push(Decoration.replace({ widget: new NumWidget(name, n ? String(n) : name), live: 'widget', footnote: true, prefix: true }).range(refFrom, end));
        }
      }
    }
    const first = Math.max(lineOf(refFrom), lineOf(rangeFrom));
    const last = Math.min(lineOf(refTo), lineOf(rangeTo));
    for (let n = first; n <= last; n++) {
      if (lines.has(n)) continue;
      lines.add(n);
      out.push(DEF_LINE.range(doc.line(n).from));
    }
  };

  for (const { from, to } of view.visibleRanges) {
    tree.iterate({
      from,
      to,
      enter(ref) {
        switch (ref.name) {
          case 'FootnoteReference':
            addRef(ref.from, ref.to);
            return false;
          case 'FootnoteDefinition':
            addDef(ref.from, ref.to, ref.node, from, to);
            return;
          case 'FencedCode':
          case 'CodeBlock':
          case 'HTMLBlock':
          case 'CommentBlock':
          case 'InlineCode':
          case 'CriticComment':
            return false;
        }
      },
    });
  }
  return Decoration.set(out, true);
}

export const footnoteDecorations = imeSafeDecorations(buildFootnotes, {
  needsRebuild: (u) =>
    u.docChanged ||
    u.viewportChanged ||
    syntaxTree(u.startState) !== syntaxTree(u.state) ||
    (u.selectionSet && revealKey(u.startState) !== revealKey(u.state)) ||
    u.startState.facet(editorLocale) !== u.state.facet(editorLocale) ||
    u.startState.facet(marksMode) !== u.state.facet(marksMode) ||
    (isMobileOs() && u.focusChanged),
});
