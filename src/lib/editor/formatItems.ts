import { ariaKeys, isMobileOs } from '../platform';
import type { EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { MenuItem } from '../components/binder/RowMenu.svelte';
import type { IconName } from '../components/ui/icons';
import { openCodexCreate } from '../components/codex/create';
import { t, type MessageKey } from '../i18n';
import { activeFormats, toggleBold, toggleHeading, toggleItalic, toggleQuote, toggleStrike, type ActiveFormats, type HeadingLevel } from './format';
import { formatHooks } from './formatKeys';
import { insertImageFromDialog } from './insertImage';
import { commentTarget, type CommentRefusal } from './comments';
import { footnoteTarget } from './footnotes';
import { acceptAll, acceptSuggestion, rejectAll, rejectSuggestion, suggestionAt, suggestionsOf } from './suggestions';
import { notesHere, runComment, runFootnote } from '../components/notes/run';
import type { GlyphName } from '../components/format/glyphs';
import { wordAtPos } from '../writing/word';
import { extractQuoteText } from '../quoteCard/extract';
import { editorMode } from './setup';
import { editorSession } from '../stores/editorSession.svelte';
import { ui } from '../stores/ui.svelte';

export type FormatGroup = 'format' | 'insert' | 'review' | 'share' | 'extension';
const GROUPS: FormatGroup[] = ['format', 'insert', 'review', 'share', 'extension'];

export interface FormatItem {
  id: string;
  menuId?: string;
  group: FormatGroup;
  label?: MessageKey;
  text?: () => string;
  keys?: MessageKey | (() => string);
  aria?: string;
  icon?: IconName;
  glyph?: GlyphName;
  bubble: boolean;
  letter?: string;
  opens?: boolean;
  levels?: boolean;
  run: (view: EditorView) => boolean;
  active?: (f: ActiveFormats) => boolean;
  enabled?: (state: EditorState) => true | { note: string };
  hideWhenOff?: boolean;
}

const REFUSAL: Record<CommentRefusal, MessageKey> = { across: 'format.commentAcross', overlap: 'format.commentOverlap', here: 'format.notHere' };

function commentEnabled(state: EditorState): true | { note: string } {
  if (!notesHere(state)) return { note: t('format.notHere') };
  const target = commentTarget(state);
  return target.kind === 'refused' ? { note: t(REFUSAL[target.reason]) } : true;
}

const footnoteEnabled = (state: EditorState): true | { note: string } => (!notesHere(state) || 'refused' in footnoteTarget(state) ? { note: t('format.notHere') } : true);
const atSuggestion = (state: EditorState): true | { note: string } => (suggestionAt(state) ? true : { note: t('suggest.notHere') });
const anySuggestion = (state: EditorState): true | { note: string } => (suggestionsOf(state, true).length ? true : { note: t('suggest.none') });
const hasWord = (state: EditorState): true | { note: string } => {
  const sel = state.selection.main;
  const line = state.doc.lineAt(sel.from);
  if (sel.to > line.to) return { note: t('thesaurus.noWord') };
  return wordAtPos(line.text, sel.from - line.from, sel.to - line.from) ? true : { note: t('thesaurus.noWord') };
};
const quoteCardEnabled = (state: EditorState): true | { note: string } => {
  if (editorMode.isComic(editorSession.activeId)) return { note: t('quoteCard.proseOnly') };
  const sel = state.selection.main;
  if (sel.empty) return { note: t('quoteCard.selectPassage') };
  return extractQuoteText(state, sel.from, sel.to).length > 0 ? true : { note: t('quoteCard.selectPassage') };
};
const openQuoteCardFromView = (view: EditorView): boolean => {
  const sel = view.state.selection.main;
  const text = extractQuoteText(view.state, sel.from, sel.to);
  if (!text) return false;
  ui.openQuoteCard(text, view.contentDOM, editorSession.activeId);
  return true;
};
function isActiveLiveProse(): boolean {
  return !editorMode.isComic(editorSession.activeId) && formatHooks.isLiveProse();
}
const cuttingSelectionEnabled = (state: EditorState): true | { note: string } => {
  if (!isActiveLiveProse()) return { note: t('sceneOps.proseOnly') };
  return state.selection.main.empty ? { note: t('quoteCard.selectPassage') } : true;
};
const splitSceneEnabled = (state: EditorState): true | { note: string } => {
  if (!isActiveLiveProse()) return { note: t('sceneOps.proseOnly') };
  const pos = state.selection.main.from;
  const text = state.doc.toString();
  return text.slice(0, pos).trim() && text.slice(pos).trim() ? true : { note: t('sceneOps.moveCursorBetween') };
};
const readAloudEnabled = (): true | { note: string } => {
  if (isMobileOs() || !isActiveLiveProse()) return { note: t('sceneOps.proseOnly') };
  return true;
};
const furiganaEnabled = (): true | { note: string } => {
  if (!isActiveLiveProse()) return { note: t('furigana.proseOnly') };
  return true;
};

export const shown = (k: MessageKey | (() => string)): string => (typeof k === 'function' ? k() : t(k));
export const itemLabel = (item: FormatItem): string => shown(item.text ?? item.label!);

export function itemEnabled(item: FormatItem, state: EditorState | null | undefined): { ok: boolean; note?: string } {
  if (!item.enabled || !state) return { ok: true };
  const r = item.enabled(state);
  return r === true ? { ok: true } : { ok: false, note: r.note };
}

const LEVELS: { level: HeadingLevel; label: MessageKey; keys?: MessageKey; aria?: string }[] = [
  { level: 1, label: 'format.heading1', keys: 'format.heading1Key', aria: ariaKeys('Control+Alt+1') },
  { level: 2, label: 'format.heading2', keys: 'format.heading2Key', aria: ariaKeys('Control+Alt+2') },
  { level: 3, label: 'format.heading3', keys: 'format.heading3Key', aria: ariaKeys('Control+Alt+3') },
  { level: 0, label: 'format.normal' },
];

const BUILT_IN: FormatItem[] = [
  { id: 'bold', group: 'format', label: 'format.bold', keys: 'format.boldKey', aria: ariaKeys('Control+B'), icon: 'bold', bubble: true, letter: 'b', run: toggleBold, active: (f) => f.bold },
  { id: 'italic', group: 'format', label: 'format.italic', keys: 'format.italicKey', aria: ariaKeys('Control+I'), icon: 'italic', bubble: true, letter: 'i', run: toggleItalic, active: (f) => f.italic },
  { id: 'strike', group: 'format', label: 'format.strike', keys: 'format.strikeKey', aria: ariaKeys('Control+Shift+X'), bubble: false, run: toggleStrike, active: (f) => f.strike },
  {
    id: 'heading',
    group: 'format',
    label: 'format.heading',
    keys: 'format.heading2Key',
    aria: ariaKeys('Control+Alt+2'),
    icon: 'heading',
    bubble: true,
    letter: 'h',
    levels: true,
    run: (view) => toggleHeading(activeFormats(view.state).heading ? 0 : 2)(view),
    active: (f) => f.heading > 0,
  },
  { id: 'quote', group: 'format', label: 'format.quote', keys: 'format.quoteKey', aria: ariaKeys('Control+Shift+>'), icon: 'quote', bubble: true, letter: 'q', run: toggleQuote, active: (f) => f.quote },
  { id: 'link', group: 'format', label: 'format.link', keys: 'format.linkKey', aria: ariaKeys('Control+K'), icon: 'link', bubble: true, letter: 'l', opens: true, run: (view) => formatHooks.link(view), active: (f) => f.link },
  { id: 'codex', menuId: 'create-entry', group: 'insert', label: 'format.codex', keys: 'codex.createKey', aria: ariaKeys('Control+Shift+E'), icon: 'codex', bubble: true, letter: 'e', opens: true, run: openCodexCreate },
  { id: 'comment', group: 'insert', label: 'format.comment', keys: 'format.commentKey', aria: ariaKeys('Control+Alt+M'), glyph: 'comment', bubble: true, letter: 'c', opens: true, run: runComment, enabled: commentEnabled },
  { id: 'footnote', group: 'insert', label: 'format.footnote', keys: 'format.footnoteKey', aria: ariaKeys('Control+Alt+F'), glyph: 'footnote', bubble: true, letter: 'f', opens: true, run: runFootnote, enabled: footnoteEnabled },
  {
    id: 'furigana',
    group: 'insert',
    label: 'furigana.menuAction',
    keys: 'furigana.key',
    aria: ariaKeys('Control+Alt+R'),
    icon: 'furigana',
    bubble: false,
    opens: true,
    run: (view) => formatHooks.furigana(view),
    enabled: furiganaEnabled,
    hideWhenOff: true,
  },
  {
    id: 'image',
    group: 'insert',
    label: 'image.insert',
    icon: 'image',
    bubble: false,
    run: (view) => {
      void insertImageFromDialog(view);
      return true;
    },
  },
  {
    id: 'thesaurus',
    group: 'insert',
    label: 'format.thesaurus',
    keys: 'format.thesaurusKey',
    aria: 'Shift+F7',
    icon: 'book',
    bubble: false,
    opens: true,
    run: (view) => formatHooks.thesaurus(view),
    enabled: hasWord,
  },
  { id: 'accept', group: 'review', label: 'suggest.acceptOne', bubble: false, run: (view) => acceptSuggestion(view), enabled: atSuggestion, hideWhenOff: true },
  { id: 'reject', group: 'review', label: 'suggest.rejectOne', bubble: false, run: (view) => rejectSuggestion(view), enabled: atSuggestion, hideWhenOff: true },
  { id: 'accept-all', group: 'review', label: 'suggest.acceptAll', bubble: false, run: acceptAll, enabled: anySuggestion, hideWhenOff: true },
  { id: 'reject-all', group: 'review', label: 'suggest.rejectAll', bubble: false, run: rejectAll, enabled: anySuggestion, hideWhenOff: true },
  {
    id: 'quote-card',
    group: 'share',
    label: 'quoteCard.menuAction',
    icon: 'quote',
    bubble: false,
    opens: true,
    run: openQuoteCardFromView,
    enabled: quoteCardEnabled,
    hideWhenOff: true,
  },
  {
    id: 'move-to-cuttings',
    group: 'insert',
    label: 'cuttings.moveAction',
    icon: 'scissors',
    bubble: false,
    run: () => formatHooks.saveCutting('move'),
    enabled: cuttingSelectionEnabled,
    hideWhenOff: true,
  },
  {
    id: 'copy-to-cuttings',
    group: 'insert',
    label: 'cuttings.copyAction',
    icon: 'copy',
    bubble: false,
    run: () => formatHooks.saveCutting('copy'),
    enabled: cuttingSelectionEnabled,
    hideWhenOff: true,
  },
  {
    id: 'split-scene',
    group: 'insert',
    label: 'sceneOps.splitAction',
    icon: 'split',
    bubble: false,
    opens: true,
    run: () => formatHooks.splitScene(),
    enabled: splitSceneEnabled,
    hideWhenOff: true,
  },
  {
    id: 'read-aloud-from-here',
    group: 'share',
    label: 'readAloud.fromHere',
    icon: 'volume',
    bubble: false,
    run: () => formatHooks.readAloudFromHere(),
    enabled: readAloudEnabled,
    hideWhenOff: true,
  },
];

let items: FormatItem[] = [...BUILT_IN];

export function formatItems(): readonly FormatItem[] {
  return GROUPS.flatMap((g) => items.filter((i) => i.group === g));
}

export function bubbleGroups(): FormatItem[][] {
  return GROUPS.map((g) => items.filter((i) => i.bubble && i.group === g)).filter((g) => g.length);
}

export interface BubbleKeyEvent {
  key: string;
  shiftKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  isComposing?: boolean;
  keyCode?: number;
}

const composing = (e: BubbleKeyEvent) => !!e.isComposing || e.keyCode === 229;

export function isBubbleEntryKey(e: BubbleKeyEvent): boolean {
  if (composing(e) || e.ctrlKey || e.metaKey || e.shiftKey) return false;
  return (e.key === 'Tab' && !e.altKey) || (e.key === 'F10' && e.altKey);
}

export type BubbleKey = { kind: 'move'; to: number } | { kind: 'run'; item: FormatItem } | { kind: 'leave' } | null;

export function bubbleKey(e: BubbleKeyEvent, items: readonly FormatItem[], at: number): BubbleKey {
  const n = items.length;
  if (!n || composing(e)) return null;
  const mod = e.ctrlKey || e.altKey || e.metaKey;
  if (e.key === 'Escape' || (e.key === 'Tab' && !mod)) return { kind: 'leave' };
  if (mod) return null;
  if (e.key === 'ArrowRight') return { kind: 'move', to: (at + 1) % n };
  if (e.key === 'ArrowLeft') return { kind: 'move', to: (at - 1 + n) % n };
  if (e.key === 'Home') return { kind: 'move', to: 0 };
  if (e.key === 'End') return { kind: 'move', to: n - 1 };
  if (e.key === 'Enter' || e.key === ' ') return items[at] ? { kind: 'run', item: items[at] } : null;
  if ([...e.key].length !== 1) return null;
  const letter = e.key.toLowerCase();
  const item = items.find((i) => i.letter === letter);
  return item ? { kind: 'run', item } : null;
}

export function registerFormatItem(item: FormatItem): () => void {
  items = [...items, item];
  return () => {
    items = items.filter((i) => i !== item);
  };
}

export function formatMenuItems(view: () => EditorView | null, opts: { before?: (view: EditorView) => void; groups?: readonly FormatGroup[] } = {}): MenuItem[] {
  const v = view();
  const f = v ? activeFormats(v.state) : null;
  const run = (fn: (view: EditorView) => boolean) => () => {
    const target = view();
    if (!target) return;
    opts.before?.(target);
    fn(target);
  };
  let group: FormatGroup | null = null;
  const items = (opts.groups ? formatItems().filter((i) => opts.groups!.includes(i.group)) : formatItems()).filter(
    (i) => !i.hideWhenOff || v === null || itemEnabled(i, v.state).ok,
  );
  return items.map((item): MenuItem => {
    const separator = group !== null && item.group !== group;
    group = item.group;
    const id = item.menuId ?? item.id;
    if (item.levels) {
      return {
        kind: 'group',
        id,
        label: itemLabel(item),
        separator,
        choices: LEVELS.map((l) => ({
          id: String(l.level),
          label: t(l.label),
          keys: l.keys && t(l.keys),
          ariaKeys: l.aria,
          checked: (f?.heading ?? 0) === l.level,
          run: run(toggleHeading(l.level)),
        })),
      };
    }
    const can = itemEnabled(item, v?.state);
    return {
      id,
      label: itemLabel(item),
      keys: item.keys && shown(item.keys),
      ariaKeys: item.aria,
      checked: item.active ? !!f && item.active(f) : undefined,
      separator,
      disabled: !can.ok || undefined,
      note: can.note,
      run: run(item.run),
    };
  });
}
