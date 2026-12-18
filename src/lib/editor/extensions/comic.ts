import { RangeSetBuilder, StateEffect, type EditorState, type Extension, type Text } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { t } from '../../i18n';
import { binder } from '../../stores/binder.svelte';
import { parseStoryboard, type StoryboardDoc } from '../../storyboard/index';
import { storyboardStore } from '../../storyboard/store.svelte';
import { openSketchFromScriptChip } from '../../storyboard/transitions';
import { comicMode, leadingShotCueRanges, ROUGH_DIRECTIVE_RE } from './comicMode';
import { imageDocId } from './images';

const PAGE_HEADING_RE = /^##\s+(Page|Spread|Blank)(?:\s+\[reveal\])?(?:\s*(?:—|--|-)\s*.*)?$/i;
const PANEL_HEADING_RE = /^###\s+Panel(?:\s+\d+)?(?:\s*(?:—|--|-)\s*.*)?$/i;
const SPEAKER_LINE_RE = /^(?:\[[^\]]+\]\s+)*([A-Z0-9][A-Z0-9 .'\-]{0,28}(?:\s*\([^)]+\))?)\s*[:\uFF1A]\s+/;

const sketchRefresh = StateEffect.define<void>();

interface RoughChipSpec {
  docId: string;
  rawPath: string;
  label: string;
  src: string | null;
  missing: boolean;
  sketchVersion: string;
  isUnderlay: boolean;
  isPrimarySketch: boolean;
  replaced: boolean;
}

class RoughChipWidget extends WidgetType {
  constructor(readonly spec: RoughChipSpec) {
    super();
  }

  eq(other: RoughChipWidget): boolean {
    const a = this.spec;
    const b = other.spec;
    return (
      a.docId === b.docId &&
      a.rawPath === b.rawPath &&
      a.label === b.label &&
      a.src === b.src &&
      a.missing === b.missing &&
      a.sketchVersion === b.sketchVersion &&
      a.isUnderlay === b.isUnderlay &&
      a.isPrimarySketch === b.isPrimarySketch &&
      a.replaced === b.replaced
    );
  }

  get interactive(): boolean {
    const s = this.spec;
    return Boolean(s.docId && s.isPrimarySketch && !s.missing && s.replaced);
  }

  toDOM(view: EditorView): HTMLElement {
    const s = this.spec;
    const wrap = document.createElement('span');
    wrap.className = s.missing
      ? 'cm-comic-rough-chip is-missing'
      : s.isUnderlay
        ? 'cm-comic-rough-chip is-underlay'
        : 'cm-comic-rough-chip';
    if (s.replaced) wrap.classList.add('is-replaced');
    if (this.interactive) wrap.classList.add('is-interactive');
    wrap.setAttribute(
      'data-testid',
      s.missing
        ? 'comic-rough-chip-missing'
        : s.isUnderlay
          ? 'comic-underlay-chip'
          : 'comic-rough-chip',
    );
    if (s.sketchVersion) wrap.setAttribute('data-sketch-version', s.sketchVersion);
    if (s.src && !s.missing) {
      const img = document.createElement('img');
      img.src = s.src;
      img.alt = s.isPrimarySketch ? t('storyboard.sketchChip') : s.label;
      img.className = 'cm-comic-rough-thumb';
      wrap.appendChild(img);
    }
    const text = document.createElement('span');
    text.textContent = s.missing
      ? `${t('storyboard.missingRough')} · ${s.label}`
      : s.isUnderlay
        ? `${t('storyboard.underlayChip')} · ${s.label}`
        : s.isPrimarySketch
          ? t('storyboard.sketchChip')
          : s.label;
    wrap.appendChild(text);
    if (this.interactive) {
      const action = document.createElement('span');
      action.className = 'cm-comic-rough-edit';
      action.textContent = t('storyboard.editSketchShort');
      wrap.appendChild(action);
      wrap.addEventListener('mousedown', (e) => {
        e.preventDefault();
        e.stopPropagation();
      });
      wrap.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        openSketchFromScriptChip(view, s.docId, s.rawPath, wrap);
      });
    }
    return wrap;
  }

  ignoreEvent(event: Event): boolean {
    if (!this.interactive) return false;
    return (
      event.type === 'pointerdown' ||
      event.type === 'pointerup' ||
      event.type === 'mousedown' ||
      event.type === 'mouseup' ||
      event.type === 'touchstart' ||
      event.type === 'touchend' ||
      event.type === 'click'
    );
  }
}

function roughRevealKey(state: EditorState): string {
  if (!state.facet(comicMode)) return '';
  const hit: number[] = [];
  for (const r of state.selection.ranges) {
    const first = state.doc.lineAt(r.from).number;
    const last = state.doc.lineAt(r.to).number;
    for (let n = first; n <= last; n++) {
      if (ROUGH_DIRECTIVE_RE.test(state.doc.line(n).text.trim())) hit.push(n);
    }
  }
  return hit.join(',');
}

interface PendingDeco {
  from: number;
  to: number;
  order: number;
  deco: Decoration;
}

function collectUnmaskedCueLines(doc: Text, rawText: string, parsed: StoryboardDoc): Set<number> {
  const lineNums = new Set<number>();
  const hasCrlf = parsed.newline === 'cr_lf';
  let scanIdx = 0;
  let crlfCount = 0;
  const toCmPos = (rawOffset: number): number => {
    if (!hasCrlf) return rawOffset;
    while (scanIdx < rawOffset) {
      if (rawText.charCodeAt(scanIdx) === 13 && rawText.charCodeAt(scanIdx + 1) === 10) crlfCount++;
      scanIdx++;
    }
    return rawOffset - crlfCount;
  };
  for (const blk of parsed.blocks) {
    if (blk.kind === 'blank') continue;
    for (const panel of blk.panels) {
      for (const ln of panel.lines) {
        if (ln.kind === 'masked' || ln.cues.length === 0) continue;
        const pos = Math.max(0, Math.min(doc.length, toCmPos(ln.from)));
        lineNums.add(doc.lineAt(pos).number);
      }
    }
  }
  return lineNums;
}

function pushRoughLineDecos(
  state: EditorState,
  docId: string,
  docPath: string,
  line: { from: number; to: number },
  roughMatch: RegExpExecArray,
  out: PendingDeco[],
): void {
  const alt = roughMatch[1];
  const rawPath = roughMatch[2].replace(/^<|>$/g, '');
  const hasFile = storyboardStore.hasRough(docPath, rawPath);
  const isSketch = storyboardStore.isSketchPath(rawPath);
  const src = isSketch
    ? storyboardStore.sketchPreviewUri(docPath, rawPath)
    : storyboardStore.roughImageSrc(docPath, rawPath);
  const sketchVer = isSketch ? storyboardStore.sketchVersionOf(docPath, rawPath) : '';
  const fileLabel = rawPath.split('/').pop() ?? rawPath;
  const isPrimarySketch = alt === 'rough' && isSketch;
  const onCaret = state.selection.ranges.some((r) => r.from <= line.to && r.to >= line.from);
  const spec: RoughChipSpec = {
    docId,
    rawPath,
    label: fileLabel,
    src,
    missing: !hasFile,
    sketchVersion: sketchVer,
    isUnderlay: alt === 'rough underlay',
    isPrimarySketch,
    replaced: !onCaret,
  };
  if (!onCaret) {
    out.push({ from: line.from, to: line.to, order: 1, deco: Decoration.replace({ widget: new RoughChipWidget(spec) }) });
  } else {
    out.push({ from: line.from, to: line.from, order: 0, deco: Decoration.line({ class: 'cm-comic-rough-line' }) });
    out.push({ from: line.to, to: line.to, order: 2, deco: Decoration.widget({ widget: new RoughChipWidget(spec), side: 1 }) });
  }
}

function pushBodyLineDecos(
  line: { from: number; to: number; text: string },
  trimmed: string,
  inPanel: boolean,
  out: PendingDeco[],
): void {
  if (inPanel) {
    for (const [a, b] of leadingShotCueRanges(line.text)) {
      out.push({ from: line.from + a, to: line.from + b, order: 1, deco: Decoration.mark({ class: 'cm-comic-cue' }) });
    }
  }
  const speakerMatch = SPEAKER_LINE_RE.exec(trimmed);
  if (speakerMatch) {
    const leadingOffset = line.text.length - line.text.trimStart().length;
    const speakerPos = line.text.indexOf(speakerMatch[1], leadingOffset);
    const start = line.from + speakerPos;
    if (speakerPos >= 0 && start >= line.from && start + speakerMatch[1].length <= line.to) {
      out.push({
        from: start,
        to: start + speakerMatch[1].length,
        order: 1,
        deco: Decoration.mark({ class: 'cm-comic-speaker' }),
      });
    }
  }
}

function buildComicDecorations(view: EditorView, cueLines: ReadonlySet<number>): DecorationSet {
  const { state } = view;
  if (!state.facet(comicMode)) return Decoration.none;
  const docId = state.facet(imageDocId) ?? '';
  const docPath = docId ? (binder.find(docId)?.node.path ?? '') : '';
  const out: PendingDeco[] = [];
  const { doc } = state;

  for (let i = 1; i <= doc.lines; i++) {
    const line = doc.line(i);
    const trimmed = line.text.trim();
    if (PAGE_HEADING_RE.test(trimmed)) {
      out.push({ from: line.from, to: line.from, order: 0, deco: Decoration.line({ class: 'cm-comic-page-head' }) });
      continue;
    }
    if (PANEL_HEADING_RE.test(trimmed)) {
      out.push({ from: line.from, to: line.from, order: 0, deco: Decoration.line({ class: 'cm-comic-panel-head' }) });
      continue;
    }
    const roughMatch = ROUGH_DIRECTIVE_RE.exec(trimmed);
    if (roughMatch) {
      pushRoughLineDecos(state, docId, docPath, line, roughMatch, out);
      continue;
    }
    pushBodyLineDecos(line, trimmed, cueLines.has(line.number), out);
  }

  out.sort((a, b) => a.from - b.from || a.order - b.order || a.to - b.to);
  const builder = new RangeSetBuilder<Decoration>();
  for (const item of out) {
    builder.add(item.from, item.to, item.deco);
  }
  return builder.finish();
}

const comicPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    #roughsVer = storyboardStore.roughsVersion;
    #cachedDoc: Text | null = null;
    #cachedCueLines: Set<number> = new Set();
    #offSketch: () => void;

    constructor(view: EditorView) {
      this.decorations = this.#rebuild(view);
      this.#offSketch = storyboardStore.onSketchPreviewChange(() => {
        if (!view.state.facet(comicMode)) return;
        view.dispatch({ effects: sketchRefresh.of(undefined) });
      });
    }

    #rebuild(view: EditorView): DecorationSet {
      if (!view.state.facet(comicMode)) return Decoration.none;
      const { doc } = view.state;
      if (this.#cachedDoc !== doc) {
        const raw = view.state.sliceDoc();
        const parsed = parseStoryboard(raw);
        this.#cachedDoc = doc;
        this.#cachedCueLines = collectUnmaskedCueLines(doc, raw, parsed);
      }
      return buildComicDecorations(view, this.#cachedCueLines);
    }

    update(update: ViewUpdate): void {
      const ver = storyboardStore.roughsVersion;
      const refreshed = update.transactions.some((tr) => tr.effects.some((e) => e.is(sketchRefresh)));
      const selectionChanged =
        update.selectionSet && roughRevealKey(update.startState) !== roughRevealKey(update.state);
      const comicChanged = update.startState.facet(comicMode) !== update.state.facet(comicMode);
      if (
        update.docChanged ||
        update.viewportChanged ||
        refreshed ||
        ver !== this.#roughsVer ||
        selectionChanged ||
        comicChanged
      ) {
        this.#roughsVer = ver;
        this.decorations = this.#rebuild(update.view);
      }
    }

    destroy(): void {
      this.#offSketch();
    }
  },
  { decorations: (v) => v.decorations },
);

const comicTheme = EditorView.baseTheme({
  '.cm-comic-page-head': {
    marginTop: '1.1em',
    paddingTop: '0.4em',
    borderTop: '1px solid var(--line)',
    fontFamily: 'var(--sans)',
    fontWeight: '600',
    letterSpacing: '0.01em',
  },
  '.cm-comic-panel-head': {
    marginTop: '0.6em',
    color: 'var(--ink-2)',
    fontFamily: 'var(--sans)',
    fontSize: '0.9em',
    fontWeight: '600',
  },
  '.cm-comic-speaker': {
    fontWeight: '700',
    letterSpacing: '0.03em',
  },
  '.cm-comic-cue': {
    fontFamily: 'ui-monospace, monospace',
    fontSize: '0.82em',
    color: 'var(--ink-2)',
    background: 'var(--bg-raise)',
    border: '1px solid var(--line-soft)',
    borderRadius: '3px',
    padding: '0 4px',
  },
  '.cm-comic-rough-line': {
    color: 'var(--ink-3)',
    fontSize: '0.88em',
  },
  '.cm-comic-rough-chip': {
    display: 'inline-flex',
    alignItems: 'center',
    gap: '6px',
    marginLeft: '8px',
    padding: '2px 8px',
    borderRadius: '4px',
    border: '1px solid var(--line)',
    background: 'var(--bg-raise)',
    color: 'var(--ink-2)',
    fontFamily: 'var(--sans)',
    fontSize: '0.78rem',
    verticalAlign: 'middle',
  },
  '.cm-comic-rough-chip.is-replaced': {
    marginLeft: '0',
  },
  '.cm-comic-rough-chip.is-interactive': {
    cursor: 'pointer',
    color: 'var(--ink)',
  },
  '.cm-comic-rough-chip.is-interactive:hover': {
    borderColor: 'color-mix(in oklch, var(--akari) 55%, var(--line))',
  },
  '.cm-comic-rough-edit': {
    color: 'var(--akari)',
    fontWeight: '500',
    marginLeft: '4px',
  },
  '.cm-comic-rough-chip.is-underlay': {
    borderStyle: 'dashed',
    opacity: '0.85',
  },
  '.cm-comic-rough-chip.is-missing': {
    borderColor: 'var(--shu)',
    color: 'var(--shu)',
  },
  '.cm-comic-rough-thumb': {
    width: '20px',
    height: '28px',
    objectFit: 'cover',
    borderRadius: '2px',
    border: '1px solid var(--line)',
    background: 'var(--bg-drawer)',
  },
  '&dark .cm-comic-rough-thumb': {
    filter: 'brightness(0.72) contrast(0.92) sepia(0.08)',
  },
});

export const comicEditorExtension: Extension = [comicPlugin, comicTheme];
