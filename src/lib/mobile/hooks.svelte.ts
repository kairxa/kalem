import type { Component } from 'svelte';
import { isMobileOs } from '../platform';
import type { Room } from '../stores/spine';
import type { SettingsPage } from '../stores/ui.svelte';
import {
  anchorChanged,
  loadProjectDrafts,
  remapAnchorRange,
  saveProjectDrafts,
  type MobileCommentComposerState,
  type MobileCommentDraft,
} from './drafts';

export type { MobileCommentDraft };

type MobileForm = 'phone' | 'phone-land' | 'tablet' | 'tablet-land';

interface MobileCodexCardState {
  entryId: string;
  x: number;
  y: number;
  from?: number;
  to?: number;
}

interface MobileShellProps {
  syncPill: Component | null;
  onsettings: (page?: SettingsPage) => void;
  onfocus: () => void;
  onroom: (room: Room) => void;
  oncloseSearch: () => void;
  onescapeSearch: () => void;
}

interface MobileFocusBarProps {
  onexit: () => void;
}

function isEditingFieldFocused(): boolean {
  const activeEl = typeof document !== 'undefined' ? document.activeElement : null;
  return (
    activeEl instanceof HTMLInputElement ||
    activeEl instanceof HTMLTextAreaElement ||
    (activeEl instanceof HTMLElement && activeEl.isContentEditable)
  );
}

function mobileFormOf(width: number, height: number): MobileForm {
  if (Math.min(width, height) < 600) {
    return width > height ? 'phone-land' : 'phone';
  }
  return width >= 1180 && width > height ? 'tablet-land' : 'tablet';
}

let draftSeq = 1;

function nextDraftId(): string {
  draftSeq += 1;
  return `md-${Date.now()}-${draftSeq}`;
}

class MobileStore {
  active = $state(false);
  form = $state<MobileForm>('phone');
  viewportWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 0);
  viewportHeight = $state(typeof window !== 'undefined' ? window.innerHeight : 0);
  imeFreeHeight = $state<number | null>(null);
  contentsOpen = $state(false);
  contentsTarget = $state<'manuscript' | 'codex' | null>(null);
  roomMenuOpen = $state(false);
  marginOpen = $state(false);
  marginHighlightId = $state<string | null>(null);
  codexCard = $state.raw<MobileCodexCardState | null>(null);
  commentComposer = $state.raw<MobileCommentComposerState | null>(null);
  notYetView = $state<string | null>(null);
  hasSelection = $state(false);
  formatMoreOpen = $state(false);
  kbOpen = $state(false);
  kbPx = $state(0);
  kbOffsetPx = $state(0);
  imeScrollAt = 0;
  imeScrollTick = $state(0);
  backArmed = $state(false);
  settingsFromContents = false;
  Shell = $state.raw<Component<MobileShellProps> | null>(null);
  FocusBar = $state.raw<Component<MobileFocusBarProps> | null>(null);
  private lastIdleWidth = 0;
  private lastIdleHeight = 0;
  private kbClosedAt = 0;
  private kbSettleTimer: ReturnType<typeof setTimeout> | null = null;
  private projectId: string | null = null;
  private commentDrafts = new Map<string, MobileCommentDraft>();
  reanchoringDraftId = $state<string | null>(null);
  draftTick = $state(0);

  private persistDrafts(): void {
    saveProjectDrafts(this.projectId, this.commentDrafts);
  }

  syncProjectDrafts(projectId: string | null): void {
    if (this.projectId === projectId) return;
    this.projectId = projectId;
    this.reanchoringDraftId = null;
    this.commentDrafts = loadProjectDrafts(projectId);
    this.draftTick += 1;
  }

  findDraftFor(docId: string, kind: 'comment' | 'footnote', from: number, to: number): MobileCommentDraft | null {
    for (const draft of this.commentDrafts.values()) {
      if (draft.docId === docId && draft.kind === kind && draft.from === from && draft.to === to) {
        return draft;
      }
    }
    return null;
  }

  getCommentDraft(req: MobileCommentComposerState): string {
    return this.commentDrafts.get(req.draftId)?.text ?? '';
  }

  getDraftById(draftId: string | null): MobileCommentDraft | null {
    void this.draftTick;
    if (!draftId) return null;
    return this.commentDrafts.get(draftId) ?? null;
  }

  getSceneDrafts(docId: string | null): MobileCommentDraft[] {
    void this.draftTick;
    if (!docId) return [];
    const out: MobileCommentDraft[] = [];
    for (const draft of this.commentDrafts.values()) {
      if (draft.docId === docId && draft.text.trim().length > 0) out.push(draft);
    }
    return out;
  }

  setCommentDraft(req: MobileCommentComposerState, value: string): void {
    if (value) {
      this.commentDrafts.set(req.draftId, { ...req, text: value });
    } else {
      this.commentDrafts.delete(req.draftId);
    }
    this.persistDrafts();
    this.draftTick += 1;
  }

  clearCommentDraft(req: MobileCommentComposerState): void {
    if (this.reanchoringDraftId === req.draftId) this.reanchoringDraftId = null;
    if (this.commentDrafts.delete(req.draftId)) {
      this.persistDrafts();
      this.draftTick += 1;
    }
  }

  updateDraftAnchor(draftId: string, from: number, to: number, quote: string): void {
    const prev = this.commentDrafts.get(draftId);
    if (prev && anchorChanged(prev, from, to, quote)) {
      this.commentDrafts.set(draftId, { ...prev, from, to, lo: from, hi: to, quote });
      this.persistDrafts();
      this.draftTick += 1;
    }
    if (this.commentComposer?.draftId === draftId && anchorChanged(this.commentComposer, from, to, quote)) {
      this.commentComposer = { ...this.commentComposer, from, to, lo: from, hi: to, quote };
    }
  }

  remapCommentDrafts(docId: string | null, mapPos: (pos: number, assoc?: number) => number): void {
    if (!docId) return;
    let changed = false;
    for (const [id, d] of this.commentDrafts) {
      if (d.docId !== docId) continue;
      const next = remapAnchorRange(d, mapPos);
      if (next) {
        this.commentDrafts.set(id, next);
        changed = true;
      }
    }
    if (this.commentComposer?.docId === docId) {
      const next = remapAnchorRange(this.commentComposer, mapPos);
      if (next) this.commentComposer = next;
    }
    if (changed) {
      this.persistDrafts();
      this.draftTick += 1;
    }
  }

  get isPhone(): boolean {
    return this.active && (this.form === 'phone' || this.form === 'phone-land');
  }

  get isTabletPortrait(): boolean {
    return this.active && this.form === 'tablet';
  }

  get isTabletLandscape(): boolean {
    return this.active && this.form === 'tablet-land';
  }

  get isCompact(): boolean {
    return this.active && this.form !== 'tablet-land';
  }

  get marginDocked(): boolean {
    const h = this.imeFreeHeight && this.imeFreeHeight > 0 ? this.imeFreeHeight : this.viewportHeight;
    return this.active && this.form === 'tablet' && this.viewportWidth >= 820 && h > 0 && this.viewportWidth > h;
  }

  get isModalMargin(): boolean {
    return this.marginOpen && !this.marginDocked;
  }
  markKbClosed(): void {
    this.kbClosedAt = performance.now();
    if (this.kbSettleTimer) clearTimeout(this.kbSettleTimer);
    this.kbSettleTimer = setTimeout(() => {
      this.kbSettleTimer = null;
      this.syncViewport();
    }, 520);
  }

  private effectiveHeight(width: number, rawHeight: number): number {
    const heightShrank = width === this.lastIdleWidth && rawHeight < this.lastIdleHeight - 120;
    const recentKbClose = this.kbClosedAt > 0 && performance.now() - this.kbClosedAt < 500;
    const preserve = this.kbOpen || (heightShrank && (isEditingFieldFocused() || recentKbClose));
    if (!preserve) return rawHeight;
    if (this.imeFreeHeight && this.imeFreeHeight > 0) return this.imeFreeHeight;
    return heightShrank ? this.lastIdleHeight : rawHeight;
  }

  syncViewport(): void {
    if (!isMobileOs() || typeof window === 'undefined') return;
    const width = window.innerWidth;
    const rawHeight = window.innerHeight;
    this.viewportWidth = width;
    if (width !== this.lastIdleWidth) {
      this.lastIdleWidth = width;
      this.lastIdleHeight = rawHeight;
      this.imeFreeHeight = null;
    } else if (!this.kbOpen && rawHeight >= this.lastIdleHeight) {
      this.lastIdleHeight = rawHeight;
    }
    const height = this.effectiveHeight(width, rawHeight);
    const next = mobileFormOf(width, height);
    this.viewportHeight = height;
    this.form = next;
    document.documentElement.dataset.mobileForm = next;
    if (next === 'tablet-land') {
      this.closeLayers();
    }
  }

  openContents(target: 'manuscript' | 'codex' | null = null): void {
    this.roomMenuOpen = false;
    this.marginOpen = false;
    this.codexCard = null;
    this.commentComposer = null;
    this.contentsTarget = target;
    this.contentsOpen = true;
  }

  closeContents(): void {
    this.contentsOpen = false;
    this.contentsTarget = null;
  }

  openRoomMenu(): void {
    this.contentsOpen = false;
    this.contentsTarget = null;
    this.marginOpen = false;
    this.codexCard = null;
    this.commentComposer = null;
    this.roomMenuOpen = true;
  }

  closeRoomMenu(): void {
    this.roomMenuOpen = false;
  }

  openMargin(noteId: string | null = null): void {
    this.contentsOpen = false;
    this.roomMenuOpen = false;
    this.codexCard = null;
    this.commentComposer = null;
    this.marginHighlightId = noteId;
    this.marginOpen = true;
  }

  closeMargin(): void {
    this.marginOpen = false;
    this.marginHighlightId = null;
  }

  openCodexCard(entryId: string, x: number, y: number, from?: number, to?: number): void {
    this.contentsOpen = false;
    this.roomMenuOpen = false;
    this.marginOpen = false;
    this.commentComposer = null;
    this.codexCard = { entryId, x, y, from, to };
  }

  closeCodexCard(): void {
    this.codexCard = null;
  }

  private tryConsumeReanchor(
    quote: string,
    from: number,
    to: number,
    docId: string,
    kind: 'comment' | 'footnote',
    prefix?: string,
    suffix?: string,
  ): boolean {
    if (!this.reanchoringDraftId) return false;
    const pending = this.commentDrafts.get(this.reanchoringDraftId);
    this.reanchoringDraftId = null;
    if (!pending || pending.docId !== docId || pending.kind !== kind) return false;
    const updated: MobileCommentDraft = { ...pending, quote, from, to, lo: from, hi: to, prefix, suffix };
    this.commentDrafts.set(pending.draftId, updated);
    this.persistDrafts();
    this.draftTick += 1;
    this.commentComposer = { draftId: pending.draftId, kind: pending.kind, docId, quote, from, to, lo: from, hi: to, prefix, suffix };
    return true;
  }

  openCommentComposer(
    quote: string,
    from: number,
    to: number,
    docId = '',
    kind: 'comment' | 'footnote' = 'comment',
    draftId?: string,
    prefix?: string,
    suffix?: string,
  ): void {
    this.contentsOpen = false;
    this.roomMenuOpen = false;
    this.marginOpen = false;
    this.codexCard = null;
    if (!draftId && this.tryConsumeReanchor(quote, from, to, docId, kind, prefix, suffix)) return;
    const existing = draftId
      ? this.commentDrafts.get(draftId)
      : this.findDraftFor(docId, kind, from, to);
    const id = existing?.draftId ?? draftId ?? nextDraftId();
    this.commentComposer = {
      draftId: id,
      kind,
      docId,
      quote,
      from,
      to,
      lo: existing?.lo ?? from,
      hi: existing?.hi ?? to,
      prefix: prefix ?? existing?.prefix,
      suffix: suffix ?? existing?.suffix,
    };
  }

  closeCommentComposer(): void {
    this.commentComposer = null;
  }

  openNotYet(view: string): void {
    this.contentsOpen = false;
    this.roomMenuOpen = false;
    this.marginOpen = false;
    this.codexCard = null;
    this.commentComposer = null;
    this.notYetView = view;
  }

  closeNotYet(): void {
    this.notYetView = null;
  }

  closeLayers(): void {
    this.contentsOpen = false;
    this.contentsTarget = null;
    this.roomMenuOpen = false;
    this.marginOpen = false;
    this.marginHighlightId = null;
    this.codexCard = null;
    this.commentComposer = null;
    this.reanchoringDraftId = null;
    this.notYetView = null;
    this.hasSelection = false;
    this.formatMoreOpen = false;
    this.settingsFromContents = false;
  }
}

export const mobile = new MobileStore();
