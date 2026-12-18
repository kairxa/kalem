import { editorView } from '../editor/codemirror';
import { activeFormats } from '../editor/format';
import { itemEnabled, type FormatItem } from '../editor/formatItems';
import type { IconName } from '../components/ui/Icon.svelte';
import type { MessageKey } from '../i18n';
import { editorSession } from '../stores/editorSession.svelte';
import type { Room } from '../stores/spine';
import { openThesaurusPopover } from '../components/format/open';
import { mobile } from './hooks.svelte';

export const ROOM_META: Record<Room, { icon: IconName; label: MessageKey }> = {
  write: { icon: 'pen', label: 'nav.write' },
  board: { icon: 'grid', label: 'nav.board' },
  plot: { icon: 'plan', label: 'nav.plot' },
  codex: { icon: 'codex', label: 'nav.codex' },
  history: { icon: 'history', label: 'nav.history' },
};

export const DISMISS_RESERVE = 46;

export const SAVE_LABEL: Record<string, MessageKey> = {
  saved: 'save.saved',
  dirty: 'save.dirty',
  saving: 'save.saving',
  unsaved: 'save.unsaved',
};

export const TABLET_VIEWS: { id: Room; label: MessageKey }[] = [
  { id: 'write', label: 'nav.write' },
  { id: 'board', label: 'nav.board' },
  { id: 'plot', label: 'nav.plot' },
  { id: 'codex', label: 'nav.codex' },
  { id: 'history', label: 'nav.history' },
];

const OVERFLOW_PRIORITY = ['link', 'codex', 'quote', 'heading'] as const;

function isNoteFormatId(id: string): boolean {
  return id === 'codex' || id === 'comment' || id === 'footnote';
}

export function formatBarWidth(items: readonly FormatItem[], hasMore: boolean): number {
  const count = items.length + (hasMore ? 1 : 0);
  if (count === 0) return 0;
  const hasNote = items.some((item) => isNoteFormatId(item.id));
  const hasMark = items.some((item) => !isNoteFormatId(item.id));
  return count * 44 + Math.max(0, count - 1) * 2 + (hasNote && hasMark ? 3 : 0);
}

export function computeOverflowFormatIds(
  allItems: readonly FormatItem[],
  availWidth: number,
  hasExtraOverflow: boolean,
  reserveWidth = DISMISS_RESERVE,
): Set<string> {
  const moved = new Set<string>();
  const budget = Math.max(0, availWidth - reserveWidth);
  if (budget <= 0) return moved;
  for (const id of OVERFLOW_PRIORITY) {
    const kept = allItems.filter((item) => !moved.has(item.id));
    const hasMore = moved.size > 0 || hasExtraOverflow;
    if (formatBarWidth(kept, hasMore) <= budget) break;
    if (allItems.some((item) => item.id === id)) moved.add(id);
  }
  return moved;
}

export function splitFormatBarItems(
  allItems: readonly FormatItem[],
  thesaurusItem: FormatItem | undefined,
  availWidth: number,
  hasExtraOverflow = false,
  extraOverflowItems: readonly FormatItem[] = [],
): { primary: FormatItem[]; overflow: FormatItem[]; firstNoteIdx: number } {
  const extraCount = (thesaurusItem ? 1 : 0) + extraOverflowItems.length;
  const moved = computeOverflowFormatIds(allItems, availWidth, extraCount > 0 || hasExtraOverflow);
  const primary = allItems.filter((item) => !moved.has(item.id));
  const overflow = [
    ...allItems.filter((item) => moved.has(item.id)),
    ...(thesaurusItem ? [thesaurusItem] : []),
    ...extraOverflowItems,
  ];
  const firstNoteIdx = primary.findIndex((item) => isNoteFormatId(item.id));
  return { primary, overflow, firstNoteIdx };
}

export function trimSelectionRange(raw: string, selFrom: number, selTo: number): { from: number; to: number } {
  const leadWs = raw.length - raw.trimStart().length;
  const trailWs = raw.length - raw.trimEnd().length;
  const from = Math.min(selTo, selFrom + leadWs);
  const to = Math.max(from, selTo - trailWs);
  return { from, to };
}

export function computeViewsFade(scrollWidth: number, clientWidth: number, scrollLeft: number): { left: boolean; right: boolean } {
  const maxScroll = scrollWidth - clientWidth;
  return {
    left: maxScroll > 2 && scrollLeft > 2,
    right: maxScroll > 2 && scrollLeft < maxScroll - 2,
  };
}

export function isActiveFormatItem(item: FormatItem, _tick: number): boolean {
  const view = editorView();
  if (!view || !item.active) return false;
  return item.active(activeFormats(view.state));
}

export function isEnabledFormatItem(item: FormatItem, _tick: number): boolean {
  return itemEnabled(item, editorView()?.state).ok;
}

export function runSpineFormat(
  item: FormatItem,
  opts: { moreBtn?: HTMLButtonElement; onTick: () => void },
): void {
  const wasMore = mobile.formatMoreOpen;
  mobile.formatMoreOpen = false;
  const view = editorView();
  if (!view) return;
  if (item.id === 'comment' || item.id === 'footnote') {
    const sel = view.state.selection.main;
    const docLen = view.state.doc.length;
    const raw = view.state.sliceDoc(sel.from, sel.to);
    const { from, to } = trimSelectionRange(raw, sel.from, sel.to);
    const quote = view.state.sliceDoc(from, to);
    const prefix = view.state.sliceDoc(Math.max(0, from - 24), from);
    const suffix = view.state.sliceDoc(to, Math.min(docLen, to + 24));
    mobile.openCommentComposer(quote, from, to, editorSession.activeId ?? '', item.id, undefined, prefix, suffix);
    return;
  }
  const status = itemEnabled(item, view.state);
  if (!status.ok) return;
  if (item.id === 'thesaurus') {
    openThesaurusPopover(view, false);
    opts.onTick();
    return;
  }
  item.run(view);
  opts.onTick();
  if (!item.opens) view.focus();
  else if (wasMore && item.id !== 'quote-card') opts.moreBtn?.focus({ preventScroll: true });
}

export function observeDuoRail(onChange: (active: boolean, top: number) => void): () => void {
  const sync = () => {
    const root = document.documentElement;
    const v = root.dataset.duoRail;
    const active = root.dataset.platform === 'ios' && (v === 'trailing' || v === 'leading');
    const parsed = parseFloat(getComputedStyle(root).getPropertyValue('--duo-rail-top'));
    onChange(active, Number.isFinite(parsed) && parsed > 0 ? parsed : 174);
  };
  sync();
  const mo = typeof MutationObserver !== 'undefined' ? new MutationObserver(sync) : null;
  mo?.observe(document.documentElement, { attributes: true, attributeFilter: ['data-duo-rail', 'data-platform', 'style'] });
  return () => mo?.disconnect();
}
