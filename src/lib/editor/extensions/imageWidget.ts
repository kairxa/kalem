import { isolateHistory } from '@codemirror/commands';
import { EditorSelection, StateEffect } from '@codemirror/state';
import { EditorView, WidgetType } from '@codemirror/view';
import { t } from '../../i18n';
import { captionText, escapeCaption, imageOnLine } from './imageSpots';

export const selectImage = StateEffect.define<number | null>();
export const imageRefresh = StateEffect.define<null>();

const broken = new Set<string>();

export function clearBrokenImages(): void {
  broken.clear();
}

export function isBrokenImage(key: string): boolean {
  return broken.has(key);
}

type ImageState = 'loaded' | 'missing' | 'outside' | 'error';

export interface ImageInfo {
  asset: string | null;
  state: ImageState;
  url: string | null;
  width: number;
  height: number;
  caption: string;
  file: string;
  selected: boolean;
  version: number;
}

const sameInfo = (a: ImageInfo, b: ImageInfo) =>
  a.asset === b.asset &&
  a.state === b.state &&
  a.url === b.url &&
  a.width === b.width &&
  a.height === b.height &&
  a.caption === b.caption &&
  a.file === b.file &&
  a.selected === b.selected;

const COLUMN = 680;
const CAPTION_H = 40;

export class ImageWidget extends WidgetType {
  constructor(readonly info: ImageInfo) {
    super();
  }

  eq(other: WidgetType): boolean {
    return other instanceof ImageWidget && sameInfo(this.info, other.info);
  }

  get estimatedHeight(): number {
    const { width, height, state } = this.info;
    if (state !== 'loaded' || !width || !height) return 96;
    const h = height * Math.min(1, COLUMN / width);
    const cap = typeof window === 'undefined' ? h : Math.min(h, window.innerHeight * 0.6);
    return Math.round(cap + CAPTION_H);
  }

  toDOM(view: EditorView): HTMLElement {
    const fig = document.createElement('figure');
    fig.className = 'cm-image';
    fig.contentEditable = 'false';
    fig.dataset.testid = 'editor-image';
    fig.append(this._body(view), this._caption(view));
    this._attrs(fig);
    fig.addEventListener('mousedown', (e) => {
      if (e.button !== 0 || (e.target as Element).closest('figcaption')) return;
      e.preventDefault();
      const pos = posOf(view, fig);
      if (pos === null) return;
      view.dispatch({ effects: selectImage.of(view.state.doc.lineAt(pos).from) });
      view.focus();
    });
    return fig;
  }

  updateDOM(dom: HTMLElement, view: EditorView, from?: WidgetType): boolean {
    const old = from instanceof ImageWidget ? from.info : undefined;
    if (!old || old.state !== this.info.state || old.url !== this.info.url || old.asset !== this.info.asset) return false;
    this._attrs(dom);
    const img = dom.querySelector('img');
    if (img) img.alt = this.info.caption;
    if (old.caption !== this.info.caption && !dom.querySelector('input')) {
      dom.querySelector('figcaption')?.replaceChildren(this._captionButton(view));
    }
    return true;
  }

  private _attrs(fig: HTMLElement): void {
    fig.dataset.asset = this.info.asset ?? '';
    fig.dataset.state = this.info.state;
    fig.dataset.selected = String(this.info.selected);
  }

  private _body(view: EditorView): HTMLElement {
    const { state, url, width, height, caption } = this.info;
    if (state === 'loaded' && url) {
      const img = document.createElement('img');
      img.dataset.testid = 'editor-image-img';
      img.className = 'cm-image-img';
      if (width && height) {
        img.width = width;
        img.height = height;
      }
      img.alt = caption;
      img.draggable = false;
      img.decoding = 'async';
      const key = `${this.info.version}:${this.info.asset}`;
      img.addEventListener('error', () => {
        if (broken.has(key)) return;
        broken.add(key);
        if (view.dom.isConnected) view.dispatch({ effects: imageRefresh.of(null) });
      });
      img.src = url;
      return img;
    }
    const box = document.createElement('div');
    box.className = 'cm-image-missing';
    box.dataset.testid = 'editor-image-missing';
    const what = document.createElement('span');
    what.className = 'cm-image-what';
    what.textContent = t(state === 'outside' ? 'image.outside' : state === 'error' ? 'image.broken' : 'image.notFound');
    const file = document.createElement('span');
    file.className = 'cm-image-file';
    file.textContent = this.info.file;
    box.append(what, file);
    return box;
  }

  private _caption(view: EditorView): HTMLElement {
    const cap = document.createElement('figcaption');
    cap.className = 'cm-image-caption';
    cap.append(this._captionButton(view));
    return cap;
  }

  private _captionButton(view: EditorView): HTMLButtonElement {
    const button = document.createElement('button');
    button.type = 'button';
    button.dataset.testid = 'editor-image-caption';
    button.className = this.info.caption ? 'cm-image-cap' : 'cm-image-cap empty';
    button.textContent = this.info.caption || t('image.addCaption');
    button.title = t('image.editCaption');
    button.addEventListener('click', (e) => {
      e.preventDefault();
      const fig = button.closest('figure');
      if (fig) editCaption(view, fig as HTMLElement);
    });
    return button;
  }

  ignoreEvent(event: Event): boolean {
    return !event.type.startsWith('drag') && event.type !== 'drop';
  }
}

function posOf(view: EditorView, fig: HTMLElement): number | null {
  try {
    return fig.isConnected ? view.posAtDOM(fig) : null;
  } catch {
    return null;
  }
}

function editCaption(view: EditorView, fig: HTMLElement): HTMLInputElement | null {
  const cap = fig.querySelector('figcaption');
  const button = cap?.querySelector('button');
  if (!cap || !button) return cap?.querySelector('input') ?? null;
  const pos = posOf(view, fig);
  const spot = pos === null ? null : imageOnLine(view.state, view.state.doc.lineAt(pos).from);
  if (!spot) return null;
  const input = document.createElement('input');
  input.type = 'text';
  input.className = 'cm-image-input';
  input.dataset.testid = 'editor-image-caption-input';
  input.setAttribute('aria-label', t('image.captionLabel'));
  input.spellcheck = true;
  input.value = captionText(view.state.sliceDoc(spot.altFrom, spot.altTo));
  button.replaceWith(input);
  let done = false;
  const finish = (commit: boolean, refocus: boolean) => {
    if (done) return;
    done = true;
    const text = input.value;
    if (input.isConnected) input.replaceWith(button);
    const end = commit ? writeCaption(view, fig, text) : lineEndOf(view, fig);
    if (refocus && end !== null) {
      view.dispatch({ selection: EditorSelection.cursor(end), scrollIntoView: true, userEvent: 'select' });
      view.focus();
    }
  };
  input.addEventListener('keydown', (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      finish(true, true);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      finish(false, true);
    }
  });
  input.addEventListener('blur', () => finish(true, false));
  input.focus();
  input.select();
  return input;
}

function lineEndOf(view: EditorView, fig: HTMLElement): number | null {
  const pos = posOf(view, fig);
  return pos === null ? null : view.state.doc.lineAt(pos).to;
}

function writeCaption(view: EditorView, fig: HTMLElement, text: string): number | null {
  const pos = posOf(view, fig);
  if (pos === null) return null;
  const spot = imageOnLine(view.state, view.state.doc.lineAt(pos).from);
  if (!spot) return null;
  const alt = view.state.sliceDoc(spot.altFrom, spot.altTo);
  if (text === captionText(alt)) return spot.lineTo;
  const insert = escapeCaption(text.replace(/[\r\n]+/g, ' ').trim());
  if (insert === alt) return spot.lineTo;
  view.dispatch({
    changes: { from: spot.altFrom, to: spot.altTo, insert },
    userEvent: 'input.caption',
    annotations: isolateHistory.of('full'),
  });
  return view.state.doc.lineAt(spot.altFrom).to;
}

export function openCaptionAt(view: EditorView, lineFrom: number, tries = 4): void {
  for (const fig of view.contentDOM.querySelectorAll<HTMLElement>('figure.cm-image')) {
    const pos = posOf(view, fig);
    if (pos !== null && view.state.doc.lineAt(pos).from === lineFrom) {
      editCaption(view, fig);
      return;
    }
  }
  if (tries <= 0 || typeof requestAnimationFrame === 'undefined') return;
  if (tries === 4) view.dispatch({ effects: EditorView.scrollIntoView(lineFrom, { y: 'nearest' }) });
  requestAnimationFrame(() => {
    if (view.dom.isConnected && lineFrom <= view.state.doc.length) openCaptionAt(view, lineFrom, tries - 1);
  });
}

export const imageTheme = EditorView.baseTheme({
  '.cm-image-source': { textIndent: '0 !important' },
  '.cm-image-src': {
    fontFamily: 'ui-monospace, "Cascadia Mono", "DejaVu Sans Mono", monospace',
    fontSize: '0.75em',
    color: 'var(--ink-3)',
  },
  '.cm-image': {
    display: 'block',
    margin: '0',
    padding: '0.7em 0 0.35em',
    textAlign: 'center',
    textIndent: '0',
    cursor: 'default',
    userSelect: 'none',
  },
  '.cm-image-img': {
    display: 'block',
    margin: '0 auto',
    width: 'auto',
    maxWidth: '100%',
    height: 'auto',
    maxHeight: '60vh',
    objectFit: 'contain',
    borderRadius: '2px',
    boxShadow: '0 0 0 1px var(--line-soft)',
  },
  '.cm-image-missing': {
    display: 'flex',
    flexDirection: 'column',
    alignItems: 'center',
    justifyContent: 'center',
    gap: '4px',
    minHeight: '96px',
    margin: '0 auto',
    padding: '18px 16px',
    border: '1px solid var(--line-soft)',
    borderRadius: '4px',
    fontFamily: 'var(--sans, system-ui), sans-serif',
    fontSize: '13px',
    lineHeight: '1.4',
    color: 'var(--ink-3)',
  },
  '.cm-image-file': { fontSize: '12px', overflowWrap: 'anywhere' },
  '.cm-image[data-selected="true"] .cm-image-img, .cm-image[data-selected="true"] .cm-image-missing': {
    outline: 'calc(var(--focus-ring-width) + 1px) solid var(--focus-ring)',
    outlineOffset: '3px',
  },
  '.cm-image-caption': { margin: '0.45em 0 0', lineHeight: '1.4' },
  '.cm-image-cap': {
    maxWidth: '100%',
    padding: '1px 6px',
    borderRadius: '4px',
    fontFamily: 'inherit',
    fontSize: '0.78em',
    fontStyle: 'italic',
    color: 'var(--ink-2)',
    background: 'transparent',
    overflowWrap: 'anywhere',
    cursor: 'text',
  },
  '.cm-image-cap.empty': { color: 'var(--ink-3)' },
  '.cm-image-cap:hover': { background: 'var(--bg-raise)' },
  '.cm-image-cap:focus-visible': { outline: 'var(--focus-ring-width) solid var(--focus-ring)' },
  '.cm-image-input': {
    width: 'min(100%, 420px)',
    padding: '2px 8px',
    background: 'var(--bg)',
    border: '1px solid color-mix(in oklch, var(--akari) 55%, var(--line))',
    borderRadius: '4px',
    outline: 'none',
    color: 'var(--ink)',
    fontFamily: 'inherit',
    fontSize: '0.78em',
    fontStyle: 'italic',
    textAlign: 'center',
  },
  '.cm-content .cm-image-input:focus::selection': {
    backgroundColor: 'var(--selection) !important',
  },
});
