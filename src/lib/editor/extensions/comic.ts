import { RangeSetBuilder, type Extension } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { t } from '../../i18n';
import { binder } from '../../stores/binder.svelte';
import { storyboardStore } from '../../storyboard/store.svelte';
import { comicMode } from './comicMode';
import { imageDocId } from './images';

const PAGE_HEADING_RE = /^##\s+(Page|Spread|Blank)(?:\s+\[reveal\])?(?:\s*(?:—|--|-)\s*.*)?$/i;
const PANEL_HEADING_RE = /^###\s+Panel(?:\s+\d+)?(?:\s*(?:—|--|-)\s*.*)?$/i;
const ROUGH_DIRECTIVE_RE = /^!\[(rough|prior rough \((leading|trailing)\))\]\(([^)\n]+)\)\s*$/i;
const SPEAKER_LINE_RE = /^(?:\[[^\]]+\]\s+)?([A-Z0-9][A-Z0-9 .'\-]{0,28}(?:\s*\([^)]+\))?)\s*[:\uFF1A]\s+/;

class RoughChipWidget extends WidgetType {
  constructor(
    readonly label: string,
    readonly src: string | null,
    readonly missing: boolean,
  ) {
    super();
  }

  eq(other: RoughChipWidget): boolean {
    return this.label === other.label && this.src === other.src && this.missing === other.missing;
  }

  toDOM(): HTMLElement {
    const wrap = document.createElement('span');
    wrap.className = this.missing ? 'cm-comic-rough-chip is-missing' : 'cm-comic-rough-chip';
    wrap.setAttribute('data-testid', this.missing ? 'comic-rough-chip-missing' : 'comic-rough-chip');
    if (this.src && !this.missing) {
      const img = document.createElement('img');
      img.src = this.src;
      img.alt = this.label;
      img.className = 'cm-comic-rough-thumb';
      wrap.appendChild(img);
    }
    const text = document.createElement('span');
    text.textContent = this.missing ? `${t('storyboard.missingRough')} · ${this.label}` : this.label;
    wrap.appendChild(text);
    return wrap;
  }

  ignoreEvent(): boolean {
    return false;
  }
}

function buildComicDecorations(view: EditorView): DecorationSet {
  const { state } = view;
  if (!state.facet(comicMode)) return Decoration.none;
  const docId = state.facet(imageDocId);
  const docPath = docId ? (binder.find(docId)?.node.path ?? '') : '';
  const builder = new RangeSetBuilder<Decoration>();
  const { doc } = state;

  for (let i = 1; i <= doc.lines; i++) {
    const line = doc.line(i);
    const trimmed = line.text.trim();
    if (PAGE_HEADING_RE.test(trimmed)) {
      builder.add(line.from, line.from, Decoration.line({ class: 'cm-comic-page-head' }));
      continue;
    }
    if (PANEL_HEADING_RE.test(trimmed)) {
      builder.add(line.from, line.from, Decoration.line({ class: 'cm-comic-panel-head' }));
      continue;
    }
    const roughMatch = ROUGH_DIRECTIVE_RE.exec(trimmed);
    if (roughMatch) {
      const rawPath = roughMatch[3];
      const hasFile = storyboardStore.hasRough(docPath, rawPath);
      const src = storyboardStore.roughSrc(docPath, rawPath);
      const fileLabel = rawPath.split('/').pop() ?? rawPath;
      builder.add(
        line.from,
        line.from,
        Decoration.line({ class: 'cm-comic-rough-line' }),
      );
      builder.add(
        line.to,
        line.to,
        Decoration.widget({
          widget: new RoughChipWidget(fileLabel, src, !hasFile),
          side: 1,
        }),
      );
      continue;
    }
    const speakerMatch = SPEAKER_LINE_RE.exec(trimmed);
    if (speakerMatch) {
      const start = line.from + line.text.indexOf(speakerMatch[1]);
      if (start >= line.from && start + speakerMatch[1].length <= line.to) {
        builder.add(
          start,
          start + speakerMatch[1].length,
          Decoration.mark({ class: 'cm-comic-speaker' }),
        );
      }
    }
  }
  return builder.finish();
}

const comicPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    #roughsVer = storyboardStore.roughsVersion;

    constructor(view: EditorView) {
      this.decorations = buildComicDecorations(view);
    }

    update(update: ViewUpdate): void {
      const ver = storyboardStore.roughsVersion;
      if (update.docChanged || update.viewportChanged || ver !== this.#roughsVer) {
        this.#roughsVer = ver;
        this.decorations = buildComicDecorations(update.view);
      }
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
  '.cm-comic-rough-line': {
    color: 'var(--ink-3)',
    fontSize: '0.88em',
  },
  '.cm-comic-rough-chip': {
    display: 'inline-flex',
    alignItems: 'center',
    gap: '6px',
    marginLeft: '8px',
    padding: '1px 7px',
    borderRadius: '4px',
    border: '1px solid var(--line)',
    background: 'var(--bg-raise)',
    color: 'var(--ink-2)',
    fontFamily: 'var(--sans)',
    fontSize: '0.78rem',
    verticalAlign: 'middle',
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
  },
});

export const comicEditorExtension: Extension = [comicPlugin, comicTheme];
