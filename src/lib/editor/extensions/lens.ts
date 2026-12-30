import { Facet, type Extension, type Range } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';
import { imeSafeDecorations } from '../ime';

export type CraftLensId = 'dialogue' | 'repeats' | 'words';

export interface LensSpan {
  from: number;
  to: number;
  kind: 'dim' | 'mark';
}

export interface LensScanResult {
  spans: LensSpan[];
  noDialogue?: boolean;
}

export interface LensConfig {
  id: CraftLensId | null;
  dialogueInvert: boolean;
  words: readonly string[];
  codexWords: readonly string[];
  version: number;
}

export type LensScanner = (view: EditorView, config: LensConfig) => LensScanResult;

const EMPTY_LENS_CONFIG: LensConfig = {
  id: null,
  dialogueInvert: false,
  words: [],
  codexWords: [],
  version: 0,
};

export const NO_LENS: Extension = [];

const lensConfigFacet = Facet.define<LensConfig, LensConfig>({
  combine: (values) => values[0] ?? EMPTY_LENS_CONFIG,
});

const dimMark = Decoration.mark({ class: 'cm-lens-dim' });
const hitMark = Decoration.mark({ class: 'cm-lens-mark' });

const lensTheme: Extension = EditorView.theme({
  '.cm-lens-dim': {
    color: 'var(--ink-dim)',
    transition: 'color 180ms ease',
  },
  '.cm-lens-mark': {
    textDecorationLine: 'underline',
    textDecorationThickness: '1px',
    textDecorationColor: 'color-mix(in oklch, var(--ink) 45%, transparent)',
    textUnderlineOffset: '4px',
  },
  '@media (prefers-reduced-motion: reduce)': {
    '.cm-lens-dim': {
      transition: 'none',
    },
  },
  '&[data-lens="true"] .cm-grammar-mark, &[data-lens="true"] .cm-codex-mention, &[data-lens="true"] .cm-rev':
    {
      textDecorationColor: 'transparent',
      backgroundImage: 'none',
      borderBottomColor: 'transparent',
    },
  '&[data-lens="true"] .cm-lens-mark, &[data-lens="true"] .cm-grammar-mark .cm-lens-mark, &[data-lens="true"] .cm-codex-mention .cm-lens-mark, &[data-lens="true"] .cm-rev .cm-lens-mark':
    {
      textDecorationLine: 'underline',
      textDecorationThickness: '1px',
      textDecorationColor: 'color-mix(in oklch, var(--ink) 45%, transparent)',
      textUnderlineOffset: '4px',
    },
});

export function createLensExtension(
  config: LensConfig,
  scanner: LensScanner,
  onMeta?: (meta: { noDialogue: boolean }) => void,
): Extension {
  if (!config.id) return NO_LENS;
  const plugin = imeSafeDecorations(
    (view): DecorationSet => {
      const cfg = view.state.facet(lensConfigFacet);
      if (!cfg.id) return Decoration.none;
      const { spans, noDialogue } = scanner(view, cfg);
      if (onMeta) onMeta({ noDialogue: Boolean(noDialogue) });
      if (spans.length === 0) return Decoration.none;
      const docLen = view.state.doc.length;
      const ranges: Range<Decoration>[] = [];
      for (const s of spans) {
        const from = Math.max(0, Math.min(docLen, s.from));
        const to = Math.max(from, Math.min(docLen, s.to));
        if (to > from) {
          ranges.push((s.kind === 'dim' ? dimMark : hitMark).range(from, to));
        }
      }
      return Decoration.set(ranges, true);
    },
    {
      needsRebuild: (u) =>
        u.docChanged ||
        u.viewportChanged ||
        u.startState.facet(lensConfigFacet) !== u.state.facet(lensConfigFacet),
    },
  );
  return [
    lensConfigFacet.of(config),
    EditorView.editorAttributes.of({ 'data-lens': 'true' }),
    lensTheme,
    plugin,
  ];
}
