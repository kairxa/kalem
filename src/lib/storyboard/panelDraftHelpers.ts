import { t } from '../i18n';
import { ui } from '../stores/ui.svelte';
import { type BlockKind, type PageBlock, type StoryboardDoc } from './index';
import {
  blockSiblingAnchor,
  extractLeadingNotesText,
  extractPanelBodyText,
  type PanelTextIssue,
} from './mutationsPanel';

export type PanelDraftKey = number | 'leading';

export interface PanelDraftEntry {
  docId: string;
  blockIndex: number;
  blockKind: BlockKind;
  panelKey: PanelDraftKey;
  siblingAnchor: string;
  baseBody: string;
  draft: string;
  dirty: boolean;
  stale: boolean;
  anchorLost: boolean;
  blocked: boolean;
  invalidReason: PanelTextIssue | null;
  toastedIssue: PanelTextIssue | null;
  onCommit?: () => void;
}

export interface UnresolvedPanelDraft {
  docId: string;
  blockIndex: number;
  blockKind: BlockKind;
  panelKey: PanelDraftKey;
  reason: 'invalid' | 'stale' | 'blocked';
  invalidReason: PanelTextIssue | null;
}

export function draftKey(docId: string, blockIndex: number, blockKind: BlockKind, panelKey: PanelDraftKey): string {
  return `${docId}:${blockIndex}:${blockKind}:${panelKey}`;
}

export function issueMessageFor(issue: PanelTextIssue): string {
  if (issue === 'block_header') return t('storyboard.errBodyBlockHeader');
  if (issue === 'panel_header') return t('storyboard.errPanelHeader');
  return t('storyboard.errBodyUnclosed');
}

export function toastOnce(entry: PanelDraftEntry, issue: PanelTextIssue): void {
  if (entry.toastedIssue === issue) return;
  entry.toastedIssue = issue;
  ui.toast(issueMessageFor(issue), 'warn');
}

export function readLivePart(src: string, parsed: StoryboardDoc, blockIndex: number, panelKey: PanelDraftKey): string {
  return panelKey === 'leading'
    ? extractLeadingNotesText(src, parsed, blockIndex)
    : extractPanelBodyText(src, parsed, blockIndex, panelKey);
}

export function isTailSlot(parsed: StoryboardDoc, blockIndex: number, panelKey: PanelDraftKey): boolean {
  const blk = parsed.blocks[blockIndex];
  if (!blk || blockIndex !== parsed.blocks.length - 1) return false;
  return panelKey === 'leading' ? blk.panels.length === 0 : panelKey === blk.panels.length - 1;
}

export function anchorMatchesLive(entry: PanelDraftEntry, src: string, parsed: StoryboardDoc): boolean {
  const blk = parsed.blocks[entry.blockIndex];
  if (!blk || blk.kind !== entry.blockKind) return false;
  if (typeof entry.panelKey === 'number' && !blk.panels[entry.panelKey]) return false;
  return blockSiblingAnchor(src, parsed, entry.blockIndex, entry.panelKey) === entry.siblingAnchor;
}

export function normalizeDraft(draft: string, panelKey: PanelDraftKey): string {
  const lf = draft.replace(/\r\n|\r/g, '\n');
  return panelKey === 'leading' ? lf.trimEnd() : lf.replace(/\n+$/, '');
}

export function buildDraftEntry(
  docId: string,
  block: PageBlock,
  panelKey: PanelDraftKey,
  siblingAnchor: string,
  baseBody: string,
  draft: string,
  dirty: boolean,
  existing?: PanelDraftEntry,
  onCommit?: () => void,
): PanelDraftEntry {
  return {
    docId,
    blockIndex: block.index,
    blockKind: block.kind,
    panelKey,
    siblingAnchor,
    baseBody,
    draft,
    dirty,
    stale: dirty ? (existing?.stale ?? false) : false,
    anchorLost: dirty ? (existing?.anchorLost ?? false) : false,
    blocked: false,
    invalidReason: null,
    toastedIssue: dirty ? (existing?.toastedIssue ?? null) : null,
    onCommit: onCommit ?? existing?.onCommit,
  };
}

export function findFirstUnresolved(
  entries: Iterable<PanelDraftEntry>,
  docId: string,
  preferredBlockIndex?: number | null,
): UnresolvedPanelDraft | null {
  let fallback: UnresolvedPanelDraft | null = null;
  for (const e of entries) {
    if (e.docId !== docId) continue;
    if (!e.stale && e.invalidReason === null && !e.blocked) continue;
    const item: UnresolvedPanelDraft = {
      docId: e.docId,
      blockIndex: e.blockIndex,
      blockKind: e.blockKind,
      panelKey: e.panelKey,
      reason: e.stale ? 'stale' : e.invalidReason !== null ? 'invalid' : 'blocked',
      invalidReason: e.invalidReason,
    };
    if (preferredBlockIndex !== undefined && preferredBlockIndex !== null && e.blockIndex === preferredBlockIndex) {
      return item;
    }
    if (!fallback) fallback = item;
  }
  return fallback;
}

export function findOrphanedDrafts(
  entries: Iterable<PanelDraftEntry>,
  docId: string,
  parsed: StoryboardDoc,
  blockIndex?: number | null,
): PanelDraftEntry[] {
  const out: PanelDraftEntry[] = [];
  for (const e of entries) {
    if (e.docId !== docId) continue;
    if (!e.stale && e.invalidReason === null && !e.blocked && !e.dirty) continue;
    const liveBlk = parsed.blocks[e.blockIndex];
    const blockMissing = !liveBlk || liveBlk.kind !== e.blockKind || liveBlk.kind === 'blank';
    if (blockMissing) {
      out.push(e);
      continue;
    }
    const panelMissing = typeof e.panelKey === 'number' && e.panelKey >= liveBlk.panels.length;
    if (panelMissing && (blockIndex === undefined || blockIndex === null || e.blockIndex === blockIndex)) {
      out.push(e);
    }
  }
  return out;
}

export function toastUnresolvedDraft(u: UnresolvedPanelDraft): void {
  if (u.reason === 'invalid' && u.invalidReason) {
    ui.toast(issueMessageFor(u.invalidReason), 'warn');
  } else if (u.reason === 'stale') {
    ui.toast(t('storyboard.panelChangedElsewhere'), 'warn');
  } else {
    ui.toast(t('storyboard.conflictNotice'), 'warn');
  }
}
