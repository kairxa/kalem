import { syntaxTree } from '@codemirror/language';
import { Prec, type Extension, type Range } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';
import { imeSafeDecorations } from '../ime';
import { comicMode } from './comicMode';
import { marksMode, revealKey, touched } from './live';

const RUBY_MARK = Decoration.mark({ tagName: 'ruby', class: 'cm-ruby', inclusiveEnd: true });

export type FuriganaOpenHandler = (view: EditorView, from: number, to: number) => void;

let openHandler: FuriganaOpenHandler | null = null;

export function registerFuriganaOpenHandler(fn: FuriganaOpenHandler | null): () => void {
  openHandler = fn;
  return () => {
    if (openHandler === fn) openHandler = null;
  };
}

function buildRubyWrap(view: EditorView): DecorationSet {
  const { state } = view;
  if (state.facet(comicMode)) return Decoration.none;
  const never = state.facet(marksMode) === 'never';
  const out: Range<Decoration>[] = [];
  const tree = syntaxTree(state);
  for (const { from, to } of view.visibleRanges) {
    tree.iterate({
      from,
      to,
      enter(ref) {
        if (ref.name !== 'Furigana') return;
        if (!never && touched(state, ref.from, ref.to)) return false;
        out.push(RUBY_MARK.range(ref.from, ref.to));
        return false;
      },
    });
  }
  return Decoration.set(out, true);
}

const rubyWrapPlugin = imeSafeDecorations(buildRubyWrap, {
  needsRebuild: (u) =>
    u.docChanged ||
    u.viewportChanged ||
    syntaxTree(u.startState) !== syntaxTree(u.state) ||
    (u.selectionSet && revealKey(u.startState) !== revealKey(u.state)) ||
    u.startState.facet(marksMode) !== u.state.facet(marksMode) ||
    u.startState.facet(comicMode) !== u.state.facet(comicMode),
});

function findFuriganaAround(view: EditorView, target: HTMLElement): { from: number; to: number } | null {
  const rt = target.closest('.cm-ruby-rt') as HTMLElement | null;
  if (!rt) return null;
  const pos = view.posAtDOM(rt);
  const tree = syntaxTree(view.state);
  for (const side of [-1, 1] as const) {
    for (let n: ReturnType<typeof tree.resolveInner> | null = tree.resolveInner(pos, side); n; n = n.parent) {
      if (n.name === 'Furigana') return { from: n.from, to: n.to };
    }
  }
  const ruby = rt.closest('ruby.cm-ruby') as HTMLElement | null;
  if (ruby) {
    const rPos = view.posAtDOM(ruby);
    for (let n: ReturnType<typeof tree.resolveInner> | null = tree.resolveInner(rPos, 1); n; n = n.parent) {
      if (n.name === 'Furigana') return { from: n.from, to: n.to };
    }
  }
  return null;
}

const rubyClickHandlers = EditorView.domEventHandlers({
  mousedown(e, view) {
    if (!(e.target instanceof HTMLElement) || !e.target.closest('.cm-ruby-rt')) return false;
    const hit = findFuriganaAround(view, e.target);
    if (!hit) return false;
    e.preventDefault();
    return true;
  },
  click(e, view) {
    if (!(e.target instanceof HTMLElement) || !e.target.closest('.cm-ruby-rt')) return false;
    const hit = findFuriganaAround(view, e.target);
    if (!hit || !openHandler) return false;
    e.preventDefault();
    openHandler(view, hit.from, hit.to);
    return true;
  },
});

const rubyBaseTheme = EditorView.baseTheme({
  'ruby.cm-ruby': {
    rubyPosition: 'over',
    rubyAlign: 'center',
  },
  'rt.cm-ruby-rt': {
    fontSize: '0.55em',
    lineHeight: '1',
    color: 'var(--ink-2)',
    cursor: 'pointer',
    userSelect: 'none',
  },
});

export const rubyWrap: Extension = [Prec.lowest(rubyWrapPlugin), rubyClickHandlers, rubyBaseTheme];
