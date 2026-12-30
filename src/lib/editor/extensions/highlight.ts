import { syntaxTree } from '@codemirror/language';
import { Decoration, type DecorationSet, type EditorView } from '@codemirror/view';
import type { Range } from '@codemirror/state';
import { imeSafeDecorations } from '../ime';
import { comicMode, isComicShotCueLink } from './comicMode';

const MD_CLASSES: Record<string, string> = {
  ATXHeading1: 'cm-md-h1',
  ATXHeading2: 'cm-md-h2',
  ATXHeading3: 'cm-md-h3',
  ATXHeading4: 'cm-md-h4',
  ATXHeading5: 'cm-md-h4',
  ATXHeading6: 'cm-md-h4',
  SetextHeading1: 'cm-md-h1',
  SetextHeading2: 'cm-md-h2',
  Emphasis: 'cm-md-em',
  StrongEmphasis: 'cm-md-strong',
  Strikethrough: 'cm-md-strike',
  InlineCode: 'cm-md-code',
  FencedCode: 'cm-md-codeblock',
  CodeBlock: 'cm-md-codeblock',
  Link: 'cm-md-link',
  URL: 'cm-md-url',
  Blockquote: 'cm-md-quote',
  HeaderMark: 'cm-md-mark',
  EmphasisMark: 'cm-md-mark',
  StrikethroughMark: 'cm-md-mark',
  CodeMark: 'cm-md-mark',
  CodeInfo: 'cm-md-mark',
  LinkMark: 'cm-md-mark',
  QuoteMark: 'cm-md-mark',
  ListMark: 'cm-md-mark',
  HorizontalRule: 'cm-md-mark',
  FuriganaMark: 'cm-md-mark',
};

const marks = new Map(Object.values(MD_CLASSES).map((cls) => [cls, Decoration.mark({ class: cls })]));

export function buildHighlight(view: EditorView): DecorationSet {
  const out: Range<Decoration>[] = [];
  const seen = new Set<string>();
  const push = (a: number, b: number, cls: string) => {
    const key = `${a}:${b}:${cls}`;
    if (seen.has(key)) return;
    seen.add(key);
    out.push(marks.get(cls)!.range(a, b));
  };
  const tree = syntaxTree(view.state);
  for (const { from, to } of view.visibleRanges) {
    tree.iterate({
      from,
      to,
      enter(node) {
        if (node.name === 'Link' && isComicShotCueLink(view.state, node.node)) {
          return false;
        }
        if (node.name === 'HardBreak') {
          if (view.state.sliceDoc(node.from, node.from + 1) === '\\') push(node.from, node.from + 1, 'cm-md-mark');
          return;
        }
        const cls = MD_CLASSES[node.name];
        if (!cls || node.to <= node.from) return;
        let { from: a, to: b } = node;
        if (node.name === 'Strikethrough') {
          const ends = node.node.getChildren('StrikethroughMark');
          if (ends.length) a = ends[0].to;
          if (ends.length > 1) b = ends[ends.length - 1].from;
          if (b <= a) return;
        }
        push(a, b, cls);
      },
    });
  }
  return Decoration.set(out, true);
}

export const markdownHighlight = imeSafeDecorations(buildHighlight, {
  needsRebuild: (u) =>
    u.docChanged ||
    u.viewportChanged ||
    syntaxTree(u.startState) !== syntaxTree(u.state) ||
    u.startState.facet(comicMode) !== u.state.facet(comicMode),
});
