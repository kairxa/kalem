import { t } from '../i18n';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { parseStoryboard, type BlockKind, type PageBlock, type StoryboardDoc } from './index';
import type { UpdateBlockOutcome } from './mutations';
import {
  blockSiblingAnchor,
  buildUpdateLeadingNotesSpec,
  buildUpdatePanelSpec,
  extractLeadingNotesText,
  extractPanelBodyText,
  panelTextIssue,
  type PanelTextIssue,
} from './mutationsPanel';

export type PanelDraftKey = number | 'leading';

interface PanelDraftEntry {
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
  invalidReason: PanelTextIssue | null;
  toastedIssue: PanelTextIssue | null;
  onCommit?: () => void;
}

const DEBOUNCE_MS = 300;

function draftKey(docId: string, blockIndex: number, blockKind: BlockKind, panelKey: PanelDraftKey): string {
  return `${docId}:${blockIndex}:${blockKind}:${panelKey}`;
}

export function issueMessageFor(issue: PanelTextIssue): string {
  if (issue === 'block_header') return t('storyboard.errBodyBlockHeader');
  if (issue === 'panel_header') return t('storyboard.errPanelHeader');
  return t('storyboard.errBodyUnclosed');
}

function toastOnce(entry: PanelDraftEntry, issue: PanelTextIssue): void {
  if (entry.toastedIssue === issue) return;
  entry.toastedIssue = issue;
  ui.toast(issueMessageFor(issue), 'warn');
}

function readLivePart(src: string, parsed: StoryboardDoc, blockIndex: number, panelKey: PanelDraftKey): string {
  return panelKey === 'leading'
    ? extractLeadingNotesText(src, parsed, blockIndex)
    : extractPanelBodyText(src, parsed, blockIndex, panelKey);
}

function isTailSlot(parsed: StoryboardDoc, blockIndex: number, panelKey: PanelDraftKey): boolean {
  const blk = parsed.blocks[blockIndex];
  if (!blk || blockIndex !== parsed.blocks.length - 1) return false;
  return panelKey === 'leading' ? blk.panels.length === 0 : panelKey === blk.panels.length - 1;
}

function anchorMatchesLive(entry: PanelDraftEntry, src: string, parsed: StoryboardDoc): boolean {
  const blk = parsed.blocks[entry.blockIndex];
  if (!blk || blk.kind !== entry.blockKind) return false;
  if (typeof entry.panelKey === 'number' && !blk.panels[entry.panelKey]) return false;
  return blockSiblingAnchor(src, parsed, entry.blockIndex, entry.panelKey) === entry.siblingAnchor;
}

function normalizeDraft(draft: string, panelKey: PanelDraftKey): string {
  const lf = draft.replace(/\r\n|\r/g, '\n');
  return panelKey === 'leading' ? lf.trimEnd() : lf.replace(/\n+$/, '');
}

function buildDraftEntry(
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
    invalidReason: null,
    toastedIssue: dirty ? (existing?.toastedIssue ?? null) : null,
    onCommit: onCommit ?? existing?.onCommit,
  };
}

class PanelDraftStore {
  version = $state(0);
  forceSyncRev = $state(0);

  #entries = new Map<string, PanelDraftEntry>();
  #timers = new Map<string, ReturnType<typeof setTimeout>>();
  #inFlight = new Map<string, Promise<boolean>>();
  #focusedKey: string | null = null;
  #session = -1;

  #ensureSession(): void {
    if (project.session !== this.#session) {
      this.#clearAllTimers();
      this.#entries.clear();
      this.#inFlight.clear();
      this.#focusedKey = null;
      this.#session = project.session;
    }
  }

  #clearTimer(key: string): void {
    const tm = this.#timers.get(key);
    if (tm) {
      clearTimeout(tm);
      this.#timers.delete(key);
    }
  }

  #clearAllTimers(): void {
    for (const tm of this.#timers.values()) clearTimeout(tm);
    this.#timers.clear();
  }

  #refreshSiblingAnchors(
    docId: string,
    blockIndex: number,
    blockKind: BlockKind,
    preSrc: string,
    preParsed: StoryboardDoc,
    postSrc: string,
    postParsed: StoryboardDoc,
  ): void {
    for (const other of this.#entries.values()) {
      if (other.stale || other.docId !== docId || other.blockIndex !== blockIndex || other.blockKind !== blockKind) continue;
      if (other.siblingAnchor !== blockSiblingAnchor(preSrc, preParsed, blockIndex, other.panelKey)) continue;
      other.siblingAnchor = blockSiblingAnchor(postSrc, postParsed, blockIndex, other.panelKey);
    }
  }

  get(
    docId: string,
    blockIndex: number,
    blockKind: BlockKind,
    panelKey: PanelDraftKey,
  ): PanelDraftEntry | undefined {
    this.#ensureSession();
    void this.version;
    return this.#entries.get(draftKey(docId, blockIndex, blockKind, panelKey));
  }

  setFocused(docId: string, blockIndex: number, blockKind: BlockKind, panelKey: PanelDraftKey): void {
    this.#ensureSession();
    this.#focusedKey = draftKey(docId, blockIndex, blockKind, panelKey);
  }

  async blur(docId: string, blockIndex: number, blockKind: BlockKind, panelKey: PanelDraftKey): Promise<boolean> {
    this.#ensureSession();
    const key = draftKey(docId, blockIndex, blockKind, panelKey);
    if (this.#focusedKey === key) this.#focusedKey = null;
    const entry = this.#entries.get(key);
    if (!entry || entry.stale) return false;
    if (!entry.dirty) {
      this.#clearTimer(key);
      if (this.#entries.delete(key)) this.version++;
      return true;
    }
    return this.flushOne(docId, blockIndex, blockKind, panelKey);
  }

  clearCommitCallbacks(docId: string): void {
    this.#ensureSession();
    for (const entry of this.#entries.values()) {
      if (entry.docId === docId) entry.onCommit = undefined;
    }
  }

  #scheduleCommit(key: string): void {
    this.#clearTimer(key);
    this.#timers.set(
      key,
      setTimeout(() => {
        this.#timers.delete(key);
        void this.#commitEntry(key, false);
      }, DEBOUNCE_MS),
    );
  }

  #resolveAnchor(docId: string, blockIndex: number, panelKey: PanelDraftKey, existing?: PanelDraftEntry): string {
    if (existing) return existing.siblingAnchor;
    const src = editorSession.bodyOf(docId) ?? '';
    return blockSiblingAnchor(src, parseStoryboard(src), blockIndex, panelKey);
  }

  edit(args: {
    docId: string;
    block: PageBlock;
    panelKey: PanelDraftKey;
    baseBody: string;
    draft: string;
    onCommit?: () => void;
  }): void {
    this.#ensureSession();
    const { docId, block, panelKey, baseBody, draft, onCommit } = args;
    const key = draftKey(docId, block.index, block.kind, panelKey);
    const existing = this.#entries.get(key);
    const effectiveBase = existing ? existing.baseBody : baseBody;
    const normalized = normalizeDraft(draft, panelKey);
    const siblingAnchor = this.#resolveAnchor(docId, block.index, panelKey, existing);

    if (!existing?.stale && normalized === effectiveBase) {
      this.#clearTimer(key);
      if (this.#focusedKey === key && draft !== effectiveBase) {
        this.#entries.set(
          key,
          buildDraftEntry(docId, block, panelKey, siblingAnchor, effectiveBase, draft, false, existing, onCommit),
        );
        this.version++;
      } else if (this.#entries.delete(key)) {
        this.version++;
      }
      return;
    }

    const entry = buildDraftEntry(docId, block, panelKey, siblingAnchor, effectiveBase, draft, true, existing, onCommit);
    this.#entries.set(key, entry);
    this.version++;
    if (!entry.stale) this.#scheduleCommit(key);
  }

  async flushOne(
    docId: string,
    blockIndex: number,
    blockKind: BlockKind,
    panelKey: PanelDraftKey,
  ): Promise<boolean> {
    this.#ensureSession();
    const key = draftKey(docId, blockIndex, blockKind, panelKey);
    this.#clearTimer(key);
    const entry = this.#entries.get(key);
    if (!entry) return true;
    if (entry.stale) return false;
    if (!entry.dirty) return true;
    return this.#commitEntry(key, false);
  }

  async flushDoc(docId: string): Promise<boolean> {
    this.#ensureSession();
    const keys: string[] = [];
    for (const [k, e] of this.#entries) {
      if (e.docId === docId && !e.stale) keys.push(k);
    }
    let allOk = true;
    for (const k of keys) {
      this.#clearTimer(k);
      const entry = this.#entries.get(k);
      if (!entry || entry.stale) continue;
      if (!entry.dirty) continue;
      const ok = await this.#commitEntry(k, false);
      if (!ok) allOk = false;
    }
    return allOk;
  }

  async keepMine(
    docId: string,
    blockIndex: number,
    blockKind: BlockKind,
    panelKey: PanelDraftKey,
    onCommit?: () => void,
  ): Promise<boolean> {
    this.#ensureSession();
    const key = draftKey(docId, blockIndex, blockKind, panelKey);
    const entry = this.#entries.get(key);
    if (!entry || entry.anchorLost) return false;
    const src = editorSession.bodyOf(docId) ?? '';
    const parsed = parseStoryboard(src);
    if (!anchorMatchesLive(entry, src, parsed)) {
      entry.stale = true;
      entry.anchorLost = true;
      this.version++;
      return false;
    }
    entry.baseBody = readLivePart(src, parsed, blockIndex, panelKey);
    entry.stale = false;
    entry.dirty = true;
    if (onCommit) entry.onCommit = onCommit;
    this.version++;
    return this.#commitEntry(key, true);
  }

  useLatest(docId: string, blockIndex: number, blockKind: BlockKind, panelKey: PanelDraftKey): void {
    this.#ensureSession();
    const key = draftKey(docId, blockIndex, blockKind, panelKey);
    this.#clearTimer(key);
    if (this.#entries.delete(key)) {
      this.forceSyncRev++;
      this.version++;
    }
  }

  bumpForceSync(): void {
    this.forceSyncRev++;
  }

  remapBlocks(docId: string, mapIndex: (idx: number) => number | null): void {
    this.#ensureSession();
    const moved: { oldKey: string; entry: PanelDraftEntry }[] = [];
    for (const [key, entry] of this.#entries) {
      if (entry.docId !== docId) continue;
      this.#clearTimer(key);
      this.#entries.delete(key);
      const nextIdx = mapIndex(entry.blockIndex);
      if (nextIdx !== null && nextIdx >= 0) {
        moved.push({ oldKey: key, entry: { ...entry, blockIndex: nextIdx } });
      } else if (this.#focusedKey === key) {
        this.#focusedKey = null;
      }
    }
    for (const { oldKey, entry } of moved) {
      const nextKey = draftKey(entry.docId, entry.blockIndex, entry.blockKind, entry.panelKey);
      this.#entries.set(nextKey, entry);
      if (this.#focusedKey === oldKey) this.#focusedKey = nextKey;
    }
    this.version++;
  }

  remapPanels(
    docId: string,
    blockIndex: number,
    blockKind: BlockKind,
    mapPanel: (idx: number) => number | null,
  ): void {
    this.#ensureSession();
    const moved: { oldKey: string; entry: PanelDraftEntry }[] = [];
    for (const [key, entry] of this.#entries) {
      if (entry.docId !== docId || entry.blockIndex !== blockIndex || entry.blockKind !== blockKind) continue;
      if (typeof entry.panelKey !== 'number') continue;
      this.#clearTimer(key);
      this.#entries.delete(key);
      const nextIdx = mapPanel(entry.panelKey);
      if (nextIdx !== null && nextIdx >= 0) {
        moved.push({ oldKey: key, entry: { ...entry, panelKey: nextIdx } });
      } else if (this.#focusedKey === key) {
        this.#focusedKey = null;
      }
    }
    for (const { oldKey, entry } of moved) {
      const nextKey = draftKey(entry.docId, entry.blockIndex, entry.blockKind, entry.panelKey);
      this.#entries.set(nextKey, entry);
      if (this.#focusedKey === oldKey) this.#focusedKey = nextKey;
    }
    this.version++;
  }

  reset(): void {
    this.#clearAllTimers();
    this.#entries.clear();
    this.#inFlight.clear();
    this.#focusedKey = null;
    this.#session = -1;
    this.version++;
  }

  async #commitEntry(key: string, forceKeep: boolean): Promise<boolean> {
    while (this.#inFlight.has(key)) {
      await this.#inFlight.get(key);
      const after = this.#entries.get(key);
      if (!after || after.stale || !after.dirty) return !after || (!after.stale && !after.invalidReason);
    }
    const p = this.#commitEntryNow(key, forceKeep);
    this.#inFlight.set(key, p);
    try {
      return await p;
    } finally {
      if (this.#inFlight.get(key) === p) this.#inFlight.delete(key);
    }
  }

  async #commitEntryNow(key: string, forceKeep: boolean): Promise<boolean> {
    const entry = this.#entries.get(key);
    if (!entry) return true;
    const expectedSession = project.session;
    const draftSnap = entry.draft;
    const baseSnap = entry.baseBody;

    const preSrc = editorSession.bodyOf(entry.docId) ?? '';
    const preParsed = parseStoryboard(preSrc);
    const tailSlot = isTailSlot(preParsed, entry.blockIndex, entry.panelKey);
    const issue = panelTextIssue(draftSnap, tailSlot);
    if (issue) {
      entry.invalidReason = issue;
      toastOnce(entry, issue);
      this.version++;
      return false;
    }

    let outcome: UpdateBlockOutcome | null = null;
    const ok = await editorSession.edit(
      entry.docId,
      (state) => {
        const opts = {
          bodyText: draftSnap,
          expectedBodyText: forceKeep ? undefined : baseSnap,
          onOutcome: (o: UpdateBlockOutcome) => {
            outcome = o;
          },
        };
        return entry.panelKey === 'leading'
          ? buildUpdateLeadingNotesSpec(state, entry.blockIndex, opts)
          : buildUpdatePanelSpec(state, entry.blockIndex, entry.panelKey, opts);
      },
      () => project.session === expectedSession,
    );

    const live = this.#entries.get(key);
    if (!live) return ok;
    if (outcome === 'applied' || outcome === 'noop') {
      const postSrc = editorSession.bodyOf(live.docId) ?? '';
      const postParsed = parseStoryboard(postSrc);
      const actualSaved = readLivePart(postSrc, postParsed, live.blockIndex, live.panelKey);
      live.baseBody = actualSaved;
      live.stale = false;
      live.anchorLost = false;
      live.invalidReason = null;
      live.toastedIssue = null;
      this.#refreshSiblingAnchors(live.docId, live.blockIndex, live.blockKind, preSrc, preParsed, postSrc, postParsed);
      if (live.draft === draftSnap) {
        live.dirty = false;
        if (this.#focusedKey !== key || live.draft === actualSaved) {
          this.#entries.delete(key);
        }
      }
      if (outcome === 'applied') live.onCommit?.();
      this.version++;
      return true;
    }
    if (outcome === 'invalid') {
      const postSrc = editorSession.bodyOf(live.docId) ?? '';
      const postParsed = parseStoryboard(postSrc);
      const nextIssue =
        panelTextIssue(live.draft, isTailSlot(postParsed, live.blockIndex, live.panelKey)) ?? 'unclosed_block';
      live.invalidReason = nextIssue;
      toastOnce(live, nextIssue);
      this.version++;
      return false;
    }
    if (outcome === 'stale') {
      const postSrc = editorSession.bodyOf(live.docId) ?? '';
      const postParsed = parseStoryboard(postSrc);
      live.stale = true;
      live.anchorLost = !anchorMatchesLive(live, postSrc, postParsed);
      this.version++;
      return false;
    }
    return false;
  }
}

export const panelDrafts = new PanelDraftStore();
