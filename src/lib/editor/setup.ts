import { defaultKeymap, history, historyKeymap, redo } from '@codemirror/commands';
import { markdownKeymap } from '@codemirror/lang-markdown';
import { LanguageSupport } from '@codemirror/language';
import { Compartment, EditorState, Transaction, type Extension, type StateEffect } from '@codemirror/state';
import { drawSelection, EditorView, type KeyBinding } from '@codemirror/view';
import { getLocale, type Locale } from '../i18n';
import { focusDim } from './extensions/focus';
import { createTypewriterExtension } from './extensions/typewriter';
import { NO_VEIL, veilExtensionFor, type VeilScope } from './extensions/veil';
import { NO_LENS } from './extensions/lens';
import { mobile } from '../mobile/hooks.svelte';
import { imageDocId, imageSyncEffect, images } from './extensions/images';
import { COMIC_MODE_OFF, COMIC_MODE_ON, NO_PARAGRAPHS, pinnedRoughsField } from './extensions/comicMode';
import { markdownHighlight } from './extensions/highlight';
import { liveStyling, type MarksMode } from './extensions/live';
import { rubyWrap } from './extensions/rubyWrap';
import { deskMargins, focusMargins } from './extensions/margins';
import { dashInput } from './extensions/dashes';
import { quoteInput } from './extensions/quotes';
import { searchMarks } from './extensions/searchMarks';
import { readAloudMark } from './extensions/readAloudMark';
import { typingFormat } from './extensions/typingFormat';
import { clampSelectionPastPrefixes, marksFor } from './extensions/marks';
import { criticLayer } from './extensions/critic';
import { NO_REVISION } from './extensions/revision';
import { NO_GRAMMAR, writingTargetField } from './extensions/grammar';
import { footnoteDecorations } from './extensions/footnote';
import { footnoteCleanup } from './footnotes';
import { paragraphKeymap, paragraphsFor } from './extensions/paragraphs';
import type { ParagraphStyle } from '../stores/settings.svelte';
import { formatKeymap } from './formatKeys';
import { imeSafeKeymap, rebuildAfterComposition } from './ime';
import { imageInput } from './insertImage';
import { viewUpdates } from './viewUpdates';
import { proseLanguage } from './dialect/parser';
import { editorStrings } from './locale';

export const compartments = {
  dialect: new Compartment(),
  highlight: new Compartment(),
  live: new Compartment(),
  focus: new Compartment(),
  paragraphs: new Compartment(),
  codex: new Compartment(),
  marks: new Compartment(),
  critic: new Compartment(),
  footnote: new Compartment(),
  revision: new Compartment(),
  grammar: new Compartment(),
  theme: new Compartment(),
  spell: new Compartment(),
  strings: new Compartment(),
  mobileNotes: new Compartment(),
  comicMode: new Compartment(),
  comicExt: new Compartment(),
  veil: new Compartment(),
  lens: new Compartment(),
  typewriter: new Compartment(),
};

function revStyle(ink: string, line: string) {
  return {
    color: ink,
    textDecorationLine: 'underline',
    textDecorationStyle: 'dashed',
    textDecorationThickness: '1px',
    textDecorationColor: line,
    textUnderlineOffset: '5px',
  };
}

const themeSpec: Parameters<typeof EditorView.theme>[0] = {
  '&': { backgroundColor: 'transparent', color: 'var(--ink)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'var(--prose-font, var(--serif))', lineHeight: 'var(--prose-leading)', overflow: 'visible' },
  '.cm-content': {
    fontSize: 'var(--prose-size)',
    caretColor: 'var(--akari)',
    padding: '0 0 40vh',
    fontVariationSettings: 'var(--prose-opsz)',
  },
  '.cm-line': { padding: '0', transition: 'color 0.4s var(--ease)' },
  '.cm-activeLine': { backgroundColor: 'transparent' },
  '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--akari)', borderLeftWidth: '2px' },
  '.cm-search-hit': { backgroundColor: 'color-mix(in oklch, var(--akari) 18%, transparent)', borderRadius: '2px' },
  '.cm-search-current': {
    textDecorationLine: 'underline',
    textDecorationThickness: '1px',
    textDecorationColor: 'var(--akari)',
    textUnderlineOffset: '5px',
  },
  '.cm-selectionLayer .cm-selectionBackground': { background: 'color-mix(in oklch, var(--akari) 14%, transparent) !important' },
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
    background: 'var(--selection) !important',
  },
  '.cm-md-mark': { color: 'var(--ink-3)' },
  '.cm-md-addr': { color: 'var(--ink-3)', cursor: 'text' },
  '.cm-placeholder': { color: 'var(--ink-3)', fontStyle: 'italic' },
  '.cm-md-h1': { fontSize: '1.6em', lineHeight: '1.25' },
  '.cm-md-h2': { fontSize: '1.35em', lineHeight: '1.3' },
  '.cm-md-h3': { fontSize: '1.15em' },
  '.cm-md-h4': { fontWeight: '600' },
  '.cm-md-em': { fontStyle: 'italic' },
  '.cm-md-strong': { fontWeight: '600' },
  '.cm-md-strike': { textDecoration: 'line-through', textDecorationColor: 'var(--ink-3)' },
  '.cm-md-code, .cm-md-codeblock': {
    fontFamily: 'ui-monospace, "Cascadia Mono", "DejaVu Sans Mono", monospace',
    fontSize: '0.85em',
    color: 'var(--ink-2)',
  },
  '.cm-md-link': {
    color: 'var(--akari)',
    textDecoration: 'underline',
    textDecorationColor: 'color-mix(in oklch, var(--akari) 40%, transparent)',
    textUnderlineOffset: '4px',
    textDecorationThickness: '1px',
  },
  '.cm-md-url': { color: 'var(--ink-3)', textDecoration: 'none' },
  '.cm-md-quote': { color: 'var(--ink-2)', fontStyle: 'italic' },
  '.cm-md-bq': { borderLeft: '1px solid var(--line)', paddingLeft: '1.1em !important' },
  '.cm-md-bullet': { display: 'inline-block', width: '0.6em', color: 'var(--ink-3)' },
  '.cm-scene-break': {
    display: 'inline-block',
    width: '100%',
    textAlign: 'center',
    color: 'var(--ink-3)',
    letterSpacing: '0.3em',
    userSelect: 'none',
  },
  '&[data-paragraphs="spaced"] .cm-para-gap': {
    height: 'calc(var(--prose-leading) * 0.4em)',
    lineHeight: 'calc(var(--prose-leading) * 0.4em)',
    overflow: 'hidden',
  },
  '&[data-paragraphs="book"] .cm-para-gap': { height: '1px', lineHeight: '1px', overflow: 'hidden' },
  '&[data-paragraphs="book"] .cm-para-gap[data-gap="block"]': {
    height: 'calc(var(--prose-leading) * 0.4em)',
    lineHeight: 'calc(var(--prose-leading) * 0.4em)',
  },
  '.cm-para-indent': { textIndent: '1.6em' },
  '.cm-codex-mention': {
    textDecorationLine: 'underline',
    textDecorationStyle: 'dotted',
    textDecorationThickness: '1.5px',
    textUnderlineOffset: '5px',
    textDecorationColor: 'color-mix(in oklch, var(--cx, var(--kaki)) 70%, transparent)',
    borderRadius: '2px',
    transition: 'background-color 0.2s',
  },
  '.cm-codex-mention .cm-md-link': { textDecoration: 'none' },
  '.cm-codex-mention[data-kind="place"]': { '--cx': 'var(--koke)' },
  '.cm-codex-mention[data-kind="item"]': { '--cx': 'var(--seiji)' },
  '.cm-codex-mention.hot': {
    backgroundColor: 'color-mix(in oklch, var(--cx, var(--kaki)) 14%, transparent)',
  },
  '@media (hover: hover)': {
    '.cm-codex-mention:hover': {
      backgroundColor: 'color-mix(in oklch, var(--cx, var(--kaki)) 14%, transparent)',
    },
  },
  '.cm-tooltip.cm-tooltip-hover:has(.cm-codex-hover-host)': { background: 'transparent', border: 'none' },
  '.cm-critic-ins, .cm-critic-new': {
    backgroundColor: 'var(--ins-bg)',
    textDecorationLine: 'underline',
    textDecorationColor: 'var(--ins-line)',
    textDecorationThickness: '1px',
    textUnderlineOffset: '4px',
  },
  '.cm-critic-del, .cm-critic-old': {
    color: 'var(--del-ink)',
    textDecorationLine: 'line-through',
    textDecorationColor: 'var(--del-ink)',
    textDecorationThickness: '1px',
  },
  '.cm-critic-old:has(+ .cm-critic-gap), .cm-critic-old:has(+ .cm-widgetBuffer + .cm-critic-gap)': {
    marginInlineEnd: '0.28em',
  },
  '.cm-critic-gap': {
    userSelect: 'none',
  },
  '.cm-critic-highlight': {
    backgroundColor: 'color-mix(in srgb, var(--shu) 12%, transparent)',
    borderBottom: '1px solid color-mix(in srgb, var(--shu) 75%, transparent)',
    borderRadius: '1px',
  },
  '.cm-critic-highlight.hot': { backgroundColor: 'color-mix(in srgb, var(--shu) 24%, transparent)' },
  '.cm-critic-comment': { color: 'var(--shu)', fontFamily: 'var(--sans)', fontSize: '0.8em' },
  '.cm-critic-mark': { fontFamily: 'var(--sans)', fontSize: '0.8em', whiteSpace: 'nowrap' },
  '.cm-critic-point': {
    display: 'inline-block',
    width: '6px',
    height: '0.8em',
    margin: '0 2px',
    borderLeft: '2px solid var(--shu)',
    borderBottom: '1px solid var(--shu)',
    verticalAlign: 'baseline',
    cursor: 'default',
  },
  '.cm-critic-point.hot': { backgroundColor: 'color-mix(in srgb, var(--shu) 24%, transparent)' },
  'sup.cm-footnote-ref': {
    fontFamily: 'var(--sans)',
    fontSize: '12px',
    fontWeight: '500',
    color: 'var(--akari)',
    verticalAlign: '0.55em',
    lineHeight: '0',
    marginLeft: '1px',
    padding: '0 1px',
    borderRadius: '2px',
    cursor: 'pointer',
  },
  'sup.cm-footnote-ref.hot': { backgroundColor: 'color-mix(in srgb, var(--akari) 20%, transparent)' },
  '.cm-footnote-src': { color: 'var(--akari)', whiteSpace: 'nowrap' },
  '.cm-footnote-dangling': {
    color: 'var(--ink-3)',
    textDecorationLine: 'underline',
    textDecorationStyle: 'dashed',
    textDecorationColor: 'var(--ink-3)',
    textUnderlineOffset: '4px',
  },
  '.cm-line.cm-footnote-def': { fontSize: '0.86em', color: 'var(--ink-2)' },
  '.cm-footnote-num': {
    display: 'inline-block',
    minWidth: '1.6em',
    fontFamily: 'var(--serif)',
    fontVariantNumeric: 'lining-nums',
    color: 'var(--akari)',
  },
  '.cm-rev-1': revStyle('var(--rev-1)', 'color-mix(in oklch, var(--rev-1) 45%, transparent)'),
  '.cm-rev-2': revStyle('var(--rev-2)', 'color-mix(in oklch, var(--rev-2) 45%, transparent)'),
  '.cm-rev-3': revStyle('var(--rev-3)', 'color-mix(in oklch, var(--rev-3) 45%, transparent)'),
  '.cm-rev-4': revStyle('var(--rev-4)', 'color-mix(in oklch, var(--rev-4) 45%, transparent)'),
  '.cm-codex-mention .cm-rev, .cm-rev .cm-codex-mention': { textDecorationLine: 'none' },
  '.cm-writing-target': {
    backgroundColor: 'color-mix(in oklch, var(--akari) 14%, transparent)',
    borderRadius: '2px',
  },
  '.cm-grammar-target-spelling': {
    backgroundColor: 'color-mix(in oklch, var(--shu) 12%, transparent)',
    borderRadius: '2px',
  },
  '.cm-grammar-target-grammar': {
    backgroundColor: 'color-mix(in oklch, var(--ai) 12%, transparent)',
    borderRadius: '2px',
  },
  '.cm-grammar-target-style': {
    backgroundColor: 'color-mix(in oklch, var(--kuchiba) 14%, transparent)',
    borderRadius: '2px',
  },
  '.cm-grammar-mark': {
    textDecorationLine: 'underline',
    textDecorationStyle: 'wavy',
    textDecorationThickness: '1px',
    textUnderlineOffset: '3px',
  },
  '.cm-grammar-spelling': {
    textDecorationColor: 'color-mix(in oklch, var(--shu) 60%, transparent)',
  },
  '.cm-grammar-grammar': {
    textDecorationColor: 'color-mix(in oklch, var(--ai) 65%, transparent)',
  },
  '.cm-grammar-style': {
    textDecorationStyle: 'dashed',
    textUnderlineOffset: '5px',
    textDecorationColor: 'color-mix(in oklch, var(--kuchiba) 55%, transparent)',
  },
  '&[data-theme="light"] .cm-grammar-spelling': {
    textDecorationColor: 'color-mix(in oklch, var(--shu) 80%, transparent)',
  },
  '&[data-theme="light"] .cm-grammar-grammar': {
    textDecorationColor: 'color-mix(in oklch, var(--ai) 80%, transparent)',
  },
  '&[data-theme="light"] .cm-grammar-style': {
    textDecorationColor: 'color-mix(in oklch, var(--kuchiba) 75%, transparent)',
  },
  '&[data-focus-mode] .cm-grammar-mark, &[data-focus-mode] .cm-focus-dim .cm-grammar-mark': {
    textDecorationColor: 'transparent',
  },
  '&[data-focus-mode] .cm-codex-mention, &[data-focus-mode] .cm-focus-dim .cm-codex-mention': { textDecorationColor: 'transparent' },
  '&[data-focus-mode] .cm-codex-mention:hover, &[data-focus-mode] .cm-focus-dim .cm-codex-mention:hover': {
    textDecorationColor: 'color-mix(in oklch, var(--cx, var(--kaki)) 40%, transparent)',
    backgroundColor: 'transparent',
  },
  '.cm-focus-dim .cm-critic-ins, .cm-focus-dim .cm-critic-new, .cm-focus-dim .cm-critic-highlight': {
    backgroundColor: 'transparent',
    borderBottomColor: 'transparent',
  },
  '.cm-focus-dim sup.cm-footnote-ref, .cm-focus-dim .cm-footnote-num, .cm-focus-dim .cm-critic-point': {
    color: 'var(--ink-dim)',
    borderColor: 'var(--ink-dim)',
    backgroundColor: 'transparent',
  },
  '.cm-line.cm-focus-dim, .cm-line.cm-footnote-def.cm-focus-dim, .cm-focus-dim, .cm-focus-dim *': {
    color: 'var(--ink-dim)',
    textDecorationColor: 'currentColor',
  },
  '@media (prefers-reduced-motion: reduce)': {
    '.cm-line, .cm-codex-mention': { transition: 'none' },
  },
};

export const editorThemes = {
  dark: [EditorView.theme(themeSpec, { dark: true }), EditorView.editorAttributes.of({ 'data-theme': 'dark' })],
  light: [EditorView.theme(themeSpec, { dark: false }), EditorView.editorAttributes.of({ 'data-theme': 'light' })],
} as const satisfies Record<string, Extension>;
export type EditorTheme = keyof typeof editorThemes;

export const footnoteLayer: Extension = [footnoteDecorations, footnoteCleanup];

export const focusMode: Extension = [focusDim, focusMargins, EditorView.editorAttributes.of({ 'data-focus-mode': 'true' })];
export const focusModeNoDim: Extension = [focusMargins, EditorView.editorAttributes.of({ 'data-focus-mode': 'true' })];

export const editorMode: {
  theme: EditorTheme;
  focus: boolean;
  locale: Locale;
  paragraphs: ParagraphStyle;
  marks: MarksMode;
  codex: Extension;
  revision: (state: EditorState) => Extension;
  grammar: Extension;
  mobileNotes: Extension;
  isComic: (id: string | null) => boolean;
  comicExt: Extension;
  veil: VeilScope | null;
  lens: Extension;
  typewriter: boolean;
} = {
  theme: 'dark',
  focus: false,
  locale: getLocale(),
  paragraphs: 'book',
  marks: 'never',
  codex: [],
  revision: () => NO_REVISION,
  grammar: NO_GRAMMAR,
  mobileNotes: [],
  isComic: () => false,
  comicExt: COMIC_MODE_OFF,
  veil: null,
  lens: NO_LENS,
  typewriter: false,
};

const typewriterExt = createTypewriterExtension(() => mobile.kbOpen);
const NO_TYPEWRITER: Extension = [];

export function applyEditorMode(view: EditorView): void {
  const isComic = editorMode.isComic(view.state.facet(imageDocId));
  const lensExt = isComic ? NO_LENS : editorMode.lens;
  const focusExt = editorMode.focus ? (lensExt !== NO_LENS ? focusModeNoDim : focusMode) : [];
  const pairs: readonly [Compartment, Extension][] = [
    [compartments.theme, editorThemes[editorMode.theme]],
    [compartments.focus, focusExt],
    [compartments.veil, editorMode.focus ? veilExtensionFor(editorMode.veil) : NO_VEIL],
    [compartments.lens, lensExt],
    [compartments.typewriter, editorMode.typewriter ? typewriterExt : NO_TYPEWRITER],
    [compartments.strings, editorStrings(editorMode.locale)],
    [compartments.paragraphs, isComic ? NO_PARAGRAPHS : paragraphsFor[editorMode.paragraphs]],
    [compartments.comicMode, isComic ? COMIC_MODE_ON : COMIC_MODE_OFF],
    [compartments.comicExt, isComic ? editorMode.comicExt : COMIC_MODE_OFF],
    [compartments.marks, marksFor[editorMode.marks]],
    [compartments.codex, editorMode.codex],
    [compartments.revision, editorMode.revision(view.state)],
    [compartments.grammar, editorMode.grammar],
    [compartments.mobileNotes, editorMode.mobileNotes],
  ];
  const effects: StateEffect<unknown>[] = [];
  for (const [comp, next] of pairs) {
    if (comp.get(view.state) !== next) effects.push(comp.reconfigure(next));
  }
  const imageSync = imageSyncEffect(view.state);
  if (imageSync) effects.push(imageSync);
  if (effects.length) view.dispatch({ effects });
  const selection = clampSelectionPastPrefixes(view.state, true);
  if (selection) view.dispatch({ selection, annotations: Transaction.addToHistory.of(false) });
}

export function refreshImageViews(): void {
  for (const view of liveViews) {
    const effect = imageSyncEffect(view.state);
    if (effect) view.dispatch({ effects: effect });
  }
}

export function withCodex(state: EditorState): EditorState {
  if (compartments.codex.get(state) === undefined || compartments.codex.get(state) === editorMode.codex) return state;
  return state.update({ effects: compartments.codex.reconfigure(editorMode.codex) }).state;
}

const liveViews = new Set<EditorView>();

export function registerView(view: EditorView): () => void {
  liveViews.add(view);
  return () => liveViews.delete(view);
}

export function setCodexExtension(ext: Extension): void {
  editorMode.codex = ext;
  for (const view of liveViews) applyEditorMode(view);
}

export function setRevisionMode(fn: (state: EditorState) => Extension): void {
  editorMode.revision = fn;
  for (const view of liveViews) applyEditorMode(view);
}

export function setGrammarExtension(ext: Extension): void {
  if (editorMode.grammar === ext) return;
  editorMode.grammar = ext;
  for (const view of liveViews) applyEditorMode(view);
}

export function setMobileNotesExtension(ext: Extension): void {
  if (editorMode.mobileNotes === ext) return;
  editorMode.mobileNotes = ext;
  for (const view of liveViews) applyEditorMode(view);
}

export function setParagraphStyle(style: ParagraphStyle): void {
  if (editorMode.paragraphs === style) return;
  editorMode.paragraphs = style;
  for (const view of liveViews) applyEditorMode(view);
}

export function setFormattingMarks(mode: MarksMode): void {
  if (editorMode.marks === mode) return;
  editorMode.marks = mode;
  for (const view of liveViews) applyEditorMode(view);
}

export function setComicExtension(ext: Extension): void {
  if (editorMode.comicExt === ext) return;
  editorMode.comicExt = ext;
  for (const view of liveViews) applyEditorMode(view);
}

export function setVeilMode(scope: VeilScope | null): void {
  if (editorMode.veil === scope) return;
  editorMode.veil = scope;
  for (const view of liveViews) applyEditorMode(view);
}

export function setLensExtension(ext: Extension): void {
  if (editorMode.lens === ext) return;
  editorMode.lens = ext;
  for (const view of liveViews) applyEditorMode(view);
}

export function setTypewriterScroll(on: boolean): void {
  if (editorMode.typewriter === on) return;
  editorMode.typewriter = on;
  for (const view of liveViews) applyEditorMode(view);
}

export function proseDialect(): Extension {
  return new LanguageSupport(proseLanguage);
}

function spellAttributes(lang: string): Extension {
  return EditorView.contentAttributes.of({ spellcheck: 'true', lang, autocorrect: 'off', autocapitalize: 'sentences' });
}

export interface EditorOptions {
  lang?: string;
  keys?: readonly KeyBinding[];
}

export function editorExtensions(opts: EditorOptions = {}): Extension[] {
  return [
    history(),
    drawSelection(),
    EditorView.lineWrapping,
    imeSafeKeymap([
      ...(opts.keys ?? []),
      { key: 'Mod-Shift-z', run: redo, preventDefault: true },
      ...formatKeymap,
      ...paragraphKeymap,
      ...markdownKeymap,
      ...historyKeymap,
      ...defaultKeymap,
    ]),
    compartments.dialect.of(proseDialect()),
    compartments.highlight.of(markdownHighlight),
    compartments.live.of(liveStyling),
    compartments.focus.of(editorMode.focus ? (editorMode.lens !== NO_LENS ? focusModeNoDim : focusMode) : []),
    compartments.veil.of(editorMode.focus ? veilExtensionFor(editorMode.veil) : NO_VEIL),
    compartments.lens.of(editorMode.lens),
    compartments.typewriter.of(editorMode.typewriter ? typewriterExt : NO_TYPEWRITER),
    compartments.paragraphs.of(paragraphsFor[editorMode.paragraphs]),
    compartments.codex.of(editorMode.codex),
    rubyWrap,
    compartments.marks.of(marksFor[editorMode.marks]),
    compartments.critic.of(criticLayer),
    compartments.footnote.of(footnoteLayer),
    compartments.mobileNotes.of(editorMode.mobileNotes),
    compartments.comicMode.of(COMIC_MODE_OFF),
    compartments.comicExt.of(COMIC_MODE_OFF),
    pinnedRoughsField,
    compartments.revision.of(NO_REVISION),
    compartments.grammar.of(editorMode.grammar),
    writingTargetField,
    images,
    imageInput,
    typingFormat,
    dashInput,
    quoteInput,
    searchMarks,
    readAloudMark,
    compartments.theme.of(editorThemes[editorMode.theme]),
    compartments.spell.of(spellAttributes(opts.lang ?? 'en')),
    compartments.strings.of(editorStrings(editorMode.locale)),
    deskMargins,
    rebuildAfterComposition,
    viewUpdates,
  ];
}

export function lineBreakOf(body: string): '\r\n' | '\n' {
  return body.includes('\r\n') && !/(^|[^\r])\n/.test(body) ? '\r\n' : '\n';
}

// adr:frontend-and-tooling-quirks
export function lineSeparatorFor(body: string): Extension {
  return lineBreakOf(body) === '\r\n' ? EditorState.lineSeparator.of('\r\n') : [];
}

export function emptyState(): EditorState {
  return EditorState.create({ extensions: [EditorState.readOnly.of(true), EditorView.editable.of(false)] });
}
