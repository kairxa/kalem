import type { Component } from 'svelte';
import { isMobileOs } from '../platform';
import type { TabView } from '../stores/ui.svelte';

type MobileForm = 'phone' | 'phone-land' | 'tablet' | 'tablet-land';

interface MobileCodexCardState {
  entryId: string;
  x: number;
  y: number;
  from?: number;
  to?: number;
}

interface MobileCommentComposerState {
  draftId: string;
  kind: 'comment' | 'footnote';
  docId: string;
  quote: string;
  from: number;
  to: number;
  lo?: number;
  hi?: number;
  prefix?: string;
  suffix?: string;
}

export interface MobileCommentDraft extends MobileCommentComposerState {
  text: string;
}

interface MobileShellProps {
  syncPill: Component | null;
  onsettings: () => void;
  onfocus: () => void;
  onview: (view: TabView) => void;
  oncloseSearch: () => void;
  onescapeSearch: () => void;
}

interface MobileFocusBarProps {
  onexit: () => void;
}

function mobileFormOf(width: number, height: number): MobileForm {
  if (Math.min(width, height) < 600) {
    return width > height ? 'phone-land' : 'phone';
  }
  return width > 1180 ? 'tablet-land' : 'tablet';
}

let draftSeq = 1;

function nextDraftId(): string {
  draftSeq += 1;
  return `md-${Date.now()}-${draftSeq}`;
}

function storageKey(projectId: string): string {
  return `kalem.mobileDrafts.${projectId}`;
}

class MobileStore {
  active = $state(false);
  form = $state<MobileForm>('phone');
  viewportWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 0);
  viewportHeight = $state(typeof window !== 'undefined' ? window.innerHeight : 0);
  imeFreeHeight = $state<number | null>(null);
  contentsOpen = $state(false);
  contentsTarget = $state<'manuscript' | 'codex' | null>(null);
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
  private projectId: string | null = null;
  private commentDrafts = new Map<string, MobileCommentDraft>();
  reanchoringDraftId = $state<string | null>(null);
  draftTick = $state(0);

  private persistDrafts(): void {
    if (!this.projectId || typeof localStorage === 'undefined') return;
    try {
      const list = Array.from(this.commentDrafts.values()).filter((d) => d.text.trim().length > 0);
      if (list.length > 0) {
        localStorage.setItem(storageKey(this.projectId), JSON.stringify(list));
      } else {
        localStorage.removeItem(storageKey(this.projectId));
      }
    } catch {
      return;
    }
  }

  syncProjectDrafts(projectId: string | null): void {
    if (this.projectId === projectId) return;
    this.projectId = projectId;
    this.reanchoringDraftId = null;
    this.commentDrafts = new Map();
    if (projectId && typeof localStorage !== 'undefined') {
      try {
        const raw = localStorage.getItem(storageKey(projectId));
        if (raw) {
          const parsed = JSON.parse(raw) as unknown;
          if (Array.isArray(parsed)) {
            for (const item of parsed) {
              if (
                item &&
                typeof item === 'object' &&
                typeof (item as MobileCommentDraft).draftId === 'string' &&
                typeof (item as MobileCommentDraft).docId === 'string' &&
                typeof (item as MobileCommentDraft).text === 'string' &&
                (item as MobileCommentDraft).text.trim().length > 0
              ) {
                const d = item as MobileCommentDraft;
                const from = Number.isFinite(d.from) ? d.from : 0;
                const to = Number.isFinite(d.to) ? d.to : 0;
                this.commentDrafts.set(d.draftId, {
                  draftId: d.draftId,
                  kind: d.kind === 'footnote' ? 'footnote' : 'comment',
                  docId: d.docId,
                  quote: typeof d.quote === 'string' ? d.quote : '',
                  from,
                  to,
                  lo: Number.isFinite(d.lo) ? d.lo : from,
                  hi: Number.isFinite(d.hi) ? d.hi : to,
                  prefix: typeof d.prefix === 'string' ? d.prefix : undefined,
                  suffix: typeof d.suffix === 'string' ? d.suffix : undefined,
                  text: d.text,
                });
              }
            }
          }
        }
      } catch {
        this.commentDrafts = new Map();
      }
    }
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
    if (prev && (prev.from !== from || prev.to !== to || prev.lo !== from || prev.hi !== to || prev.quote !== quote)) {
      this.commentDrafts.set(draftId, { ...prev, from, to, lo: from, hi: to, quote });
      this.persistDrafts();
      this.draftTick += 1;
    }
    if (this.commentComposer && this.commentComposer.draftId === draftId) {
      if (
        this.commentComposer.from !== from ||
        this.commentComposer.to !== to ||
        this.commentComposer.lo !== from ||
        this.commentComposer.hi !== to ||
        this.commentComposer.quote !== quote
      ) {
        this.commentComposer = { ...this.commentComposer, from, to, lo: from, hi: to, quote };
      }
    }
  }

  remapCommentDrafts(docId: string | null, mapPos: (pos: number, assoc?: number) => number): void {
    if (!docId) return;
    let changed = false;
    for (const [id, d] of this.commentDrafts) {
      if (d.docId !== docId) continue;
      const from = mapPos(d.from, 1);
      const to = Math.max(from, mapPos(d.to, -1));
      const prevLo = d.lo ?? d.from;
      const prevHi = d.hi ?? d.to;
      const lo = mapPos(prevLo, -1);
      const hi = Math.max(lo, mapPos(prevHi, 1));
      if (from !== d.from || to !== d.to || lo !== d.lo || hi !== d.hi) {
        this.commentDrafts.set(id, { ...d, from, to, lo, hi });
        changed = true;
      }
    }
    if (this.commentComposer && this.commentComposer.docId === docId) {
      const c = this.commentComposer;
      const from = mapPos(c.from, 1);
      const to = Math.max(from, mapPos(c.to, -1));
      const lo = mapPos(c.lo ?? c.from, -1);
      const hi = Math.max(lo, mapPos(c.hi ?? c.to, 1));
      if (from !== c.from || to !== c.to || lo !== c.lo || hi !== c.hi) {
        this.commentComposer = { ...c, from, to, lo, hi };
      }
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
    return this.active && this.form === 'tablet' && this.viewportWidth >= 820 && h > 0 && h <= 760;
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
    const heightShrank = width === this.lastIdleWidth && rawHeight < this.lastIdleHeight - 120;
    const activeEl = typeof document !== 'undefined' ? document.activeElement : null;
    const editingFocused =
      activeEl instanceof HTMLInputElement ||
      activeEl instanceof HTMLTextAreaElement ||
      (activeEl instanceof HTMLElement && activeEl.isContentEditable);
    const height =
      this.kbOpen || (heightShrank && editingFocused)
        ? this.imeFreeHeight && this.imeFreeHeight > 0
          ? this.imeFreeHeight
          : heightShrank
            ? this.lastIdleHeight
            : rawHeight
        : rawHeight;
    const next = mobileFormOf(width, height);
    this.viewportHeight = height;
    this.form = next;
    document.documentElement.dataset.mobileForm = next;
    if (next === 'tablet-land') {
      this.closeLayers();
    }
  }

  openContents(target: 'manuscript' | 'codex' | null = null): void {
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

  openMargin(noteId: string | null = null): void {
    this.contentsOpen = false;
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
    this.marginOpen = false;
    this.commentComposer = null;
    this.codexCard = { entryId, x, y, from, to };
  }

  closeCodexCard(): void {
    this.codexCard = null;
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
    this.marginOpen = false;
    this.codexCard = null;
    if (!draftId && this.reanchoringDraftId) {
      const pending = this.commentDrafts.get(this.reanchoringDraftId);
      this.reanchoringDraftId = null;
      if (pending && pending.docId === docId && pending.kind === kind) {
        const updated: MobileCommentDraft = { ...pending, quote, from, to, lo: from, hi: to, prefix, suffix };
        this.commentDrafts.set(pending.draftId, updated);
        this.persistDrafts();
        this.draftTick += 1;
        this.commentComposer = { draftId: pending.draftId, kind: pending.kind, docId, quote, from, to, lo: from, hi: to, prefix, suffix };
        return;
      }
    }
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
