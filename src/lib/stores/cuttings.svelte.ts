import { Transaction } from '@codemirror/state';
import { t } from '../i18n';
import { ipc, onCuttingsChanged, type CuttingDetail, type CuttingItem, type CuttingsListing } from '../ipc';
import { describeSceneOpsError } from '../writing/sceneOpsErrors';
import { mobile } from '../mobile/hooks.svelte';
import { binder } from './binder.svelte';
import { deskDock } from './deskDock.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

type CuttingsFilter = 'scene' | 'all';

const CUTTINGS_PANE_WIDTH = 340;
const CUTTINGS_MIN_WIDTH = 420 + CUTTINGS_PANE_WIDTH + 48;

function isLiveProseDoc(id: string): { title: string } | null {
  const hit = binder.find(id);
  if (!hit || hit.inTrash || hit.node.kind !== 'doc') return null;
  if (hit.node.doc_type && hit.node.doc_type !== 'prose') return null;
  return { title: hit.node.title };
}

class CuttingsStore {
  open = $state(false);
  hiddenByDock = $state(false);
  #visibleTokens = new Set<symbol>();
  #visibleCount = $state(0);
  desktopDocked = $state(false);
  loading = $state(false);
  listing = $state<CuttingsListing>({
    items: [],
    skipped_invalid: 0,
    skipped_unreadable: 0,
    scan_truncated: false,
    quota_exceeded: false,
  });
  filter = $state<CuttingsFilter>('all');
  search = $state('');
  deskWidth = $state(0);

  #loadGen = 0;
  #unlisten: (() => void) | null = null;
  #listenPromise: Promise<void> | null = null;
  #deleteUndoToastId: number | null = null;

  constructor() {
    const hook = () => this.reset();
    if (typeof project?.onSession === 'function') project.onSession(hook);
    else queueMicrotask(() => project?.onSession?.(hook));
    deskDock.registerPeer(
      'cuttings',
      () => {
        if (this.open) {
          this.hiddenByDock = true;
          deskDock.releaseContentsFold('cuttings');
        }
      },
      () => {
        if (this.open && this.hiddenByDock) {
          this.hiddenByDock = false;
          this.#maybeHoldContentsFold();
        }
      },
      () => this.active,
    );
    deskDock.registerCuttingsClose(() => {
      if (!this.active || !this.visibleOnScreen) return false;
      this.close();
      return true;
    });
  }

  get active(): boolean {
    return this.open && !this.hiddenByDock;
  }

  get filteredItems(): CuttingItem[] {
    const activeSceneId = editorSession.activeId;
    const q = this.search.trim().toLowerCase();
    return this.listing.items.filter((item) => {
      if (this.filter === 'scene' && activeSceneId && item.source_scene_id !== activeSceneId) {
        return false;
      }
      if (!q) return true;
      return (
        item.title.toLowerCase().includes(q) ||
        item.preview.toLowerCase().includes(q) ||
        (item.source_title?.toLowerCase().includes(q) ?? false)
      );
    });
  }

  get unreadableCount(): number {
    return this.listing.skipped_invalid + this.listing.skipped_unreadable;
  }

  #shouldFoldContentsFor(fullW: number): boolean {
    return fullW > 0 && fullW < CUTTINGS_MIN_WIDTH && (settings.contentsOpen || deskDock.hasFoldedContents);
  }

  #maybeHoldContentsFold(): void {
    if (this.#shouldFoldContentsFor(this.deskWidth)) {
      deskDock.holdContentsFold('cuttings');
    }
  }

  get visibleOnScreen(): boolean {
    return this.#visibleCount > 0;
  }

  setDeskWidth(w: number): void {
    this.deskWidth = w;
  }

  acquireVisibleOnScreen(): () => void {
    const token = Symbol();
    this.#visibleTokens.add(token);
    this.#visibleCount = this.#visibleTokens.size;
    return () => {
      if (this.#visibleTokens.delete(token)) {
        this.#visibleCount = this.#visibleTokens.size;
      }
    };
  }

  async ensureListener(): Promise<void> {
    if (this.#unlisten) return;
    if (this.#listenPromise) return this.#listenPromise;
    this.#listenPromise = onCuttingsChanged(() => {
      if (this.open) void this.refresh();
    })
      .then((unlisten) => {
        this.#unlisten = unlisten;
      })
      .finally(() => {
        this.#listenPromise = null;
      });
    return this.#listenPromise;
  }

  async openDrawer(filter?: CuttingsFilter, opts: { compact?: boolean } = {}): Promise<void> {
    if (filter) this.filter = filter;
    const willFold = !opts.compact && this.#shouldFoldContentsFor(this.deskWidth);
    this.open = true;
    this.hiddenByDock = false;
    deskDock.claim('cuttings', { holdFold: willFold });
    await this.ensureListener();
    await this.refresh();
  }

  close(): void {
    this.open = false;
    this.hiddenByDock = false;
    deskDock.release('cuttings');
  }

  toggle(compact = false): void {
    if (this.active && this.visibleOnScreen) this.close();
    else void this.openDrawer(undefined, { compact });
  }

  async refresh(): Promise<void> {
    if (!project.info) return;
    const gen = ++this.#loadGen;
    this.loading = true;
    try {
      const next = await ipc.cuttingsList();
      if (gen !== this.#loadGen) return;
      this.listing = next;
    } catch (e) {
      if (gen === this.#loadGen) ui.toast(describeSceneOpsError(e), 'error');
    } finally {
      if (gen === this.#loadGen) this.loading = false;
    }
  }

  async saveSelection(mode: 'move' | 'copy'): Promise<boolean> {
    if (deskDock.isChapterFlowOpen()) return false;
    const id = editorSession.activeId;
    const view = editorSession.view;
    const instance = project.openContext?.instance;
    if (!id || !view || !instance) return false;
    const prose = isLiveProseDoc(id);
    if (!prose) {
      ui.toast(t('sceneOps.proseOnly'));
      return false;
    }
    const sel = view.state.selection.main;
    if (sel.empty) return false;
    const docRef = view.state.doc;
    let extracted;
    let mergeRangesFn: (ranges: { from: number; to: number }[]) => { from: number; to: number }[];
    try {
      const fnMod = await import('../writing/cuttingFootnotes');
      mergeRangesFn = fnMod.mergeRanges;
      extracted = fnMod.extractCuttingWithFootnotes(docRef.toString(), sel.from, sel.to);
    } catch (e) {
      ui.toast(describeSceneOpsError(e), 'error');
      return false;
    }
    const session = project.session;
    let created: CuttingItem;
    try {
      created = await ipc.cuttingCreate(instance, {
        kind: 'cutting',
        title: null,
        body: extracted.cuttingBody,
        source_scene_id: id,
        source_title: prose.title,
      });
    } catch (e) {
      ui.toast(describeSceneOpsError(e), 'error');
      return false;
    }
    if (session !== project.session) return true;
    if (this.open) void this.refresh();
    this.#finishSaveSelection(
      mode,
      id,
      docRef,
      sel.from,
      sel.to,
      extracted.orphanedDefRanges,
      mergeRangesFn,
      Boolean(created.durability_warning),
    );
    return true;
  }

  #finishSaveSelection(
    mode: 'move' | 'copy',
    id: string,
    docRef: unknown,
    from: number,
    to: number,
    orphanedDefRanges: { from: number; to: number }[],
    mergeRangesFn: (ranges: { from: number; to: number }[]) => { from: number; to: number }[],
    durabilityWarning: boolean,
  ): void {
    const openAction = {
      label: t('cuttings.openAction'),
      run: () => void this.openDrawer(undefined, { compact: mobile.isCompact }),
    };
    if (mode === 'copy') {
      ui.toast(
        durabilityWarning ? t('sceneOps.durabilityWarning') : t('cuttings.copiedToast'),
        'info',
        { action: openAction },
      );
      return;
    }
    if (durabilityWarning) {
      ui.toast(t('cuttings.durabilitySavedCopy'), 'info', { action: openAction });
      return;
    }
    const curView = editorSession.view;
    const stillMatches =
      editorSession.activeId === id && curView && curView.state.doc === docRef && !curView.composing;
    if (!stillMatches) {
      ui.toast(t('cuttings.savedCopyChanged'), 'info', { action: openAction });
      return;
    }
    const merged = mergeRangesFn([{ from, to }, ...orphanedDefRanges]);
    const changes = merged.map((r) => ({ from: r.from, to: r.to, insert: '' }));
    curView.dispatch({ changes, annotations: Transaction.userEvent.of('delete.cut') });
    ui.toast(t('cuttings.movedToast'), 'info', { action: openAction });
  }

  async insertAtCursor(
    cuttingId: string,
    disabledReason?: string,
    opts: { compact?: boolean } = {},
  ): Promise<boolean> {
    if (disabledReason) {
      ui.toast(disabledReason);
      return false;
    }
    const id = editorSession.activeId;
    if (!id || !editorSession.view || !isLiveProseDoc(id)) return false;
    const session = project.session;
    let detail: CuttingDetail;
    let fnMod;
    try {
      [detail, fnMod] = await Promise.all([
        ipc.cuttingRead(cuttingId),
        import('../writing/cuttingFootnotes'),
      ]);
    } catch (e) {
      ui.toast(describeSceneOpsError(e), 'error');
      return false;
    }
    const curView = editorSession.view;
    if (
      session !== project.session ||
      editorSession.activeId !== id ||
      !curView ||
      curView.composing ||
      !isLiveProseDoc(id)
    ) {
      return false;
    }
    const targetText = curView.state.doc.toString();
    let prepared;
    try {
      prepared = fnMod.prepareCuttingInsert(targetText, detail.body);
    } catch (e) {
      ui.toast(describeSceneOpsError(e), 'error');
      return false;
    }
    const sel = curView.state.selection.main;
    const changes: { from: number; to?: number; insert: string }[] = [
      ...prepared.targetEdits.filter((ed) => ed.to <= sel.from || ed.from >= sel.to),
      { from: sel.from, to: sel.to, insert: prepared.proseToInsert },
    ];
    if (prepared.defsToAppend) {
      const end = curView.state.doc.length;
      const sep = end === 0 || targetText.endsWith('\n\n') ? '' : targetText.endsWith('\n') ? '\n' : '\n\n';
      changes.push({ from: end, insert: `${sep}${prepared.defsToAppend}` });
    }
    changes.sort((a, b) => a.from - b.from);
    curView.dispatch({ changes, annotations: Transaction.userEvent.of('input.paste') });
    if (opts.compact) {
      this.close();
      ui.toast(t('cuttings.insertedToast'));
    } else {
      curView.focus();
    }
    return true;
  }

  async renameCutting(id: string, title: string): Promise<boolean> {
    const instance = project.openContext?.instance;
    if (!instance) return false;
    const session = project.session;
    try {
      const updated = await ipc.cuttingRename(instance, id, title);
      if (session !== project.session) return false;
      this.listing = {
        ...this.listing,
        items: this.listing.items.map((item) => (item.id === id ? updated : item)),
      };
      return true;
    } catch (e) {
      ui.toast(describeSceneOpsError(e), 'error');
      return false;
    }
  }

  #dismissDeleteToast(): void {
    if (this.#deleteUndoToastId !== null) {
      ui.dismiss(this.#deleteUndoToastId);
      this.#deleteUndoToastId = null;
    }
  }

  async deleteCutting(id: string): Promise<boolean> {
    const instance = project.openContext?.instance;
    if (!instance) return false;
    const session = project.session;
    try {
      const deleted = await ipc.cuttingDelete(instance, id);
      if (session !== project.session) return false;
      this.listing = {
        ...this.listing,
        items: this.listing.items.filter((item) => item.id !== id),
      };
      this.#dismissDeleteToast();
      this.#deleteUndoToastId = ui.toast(t('cuttings.deletedToast'), 'info', {
        ms: 8000,
        action: {
          label: t('common.undo'),
          run: () => void this.restoreCutting(deleted, session, instance),
        },
      });
      return true;
    } catch (e) {
      ui.toast(describeSceneOpsError(e), 'error');
      return false;
    }
  }

  async restoreCutting(
    detail: CuttingDetail,
    expectedSession?: number,
    expectedInstance?: string,
  ): Promise<boolean> {
    const instance = project.openContext?.instance;
    if (!instance) return false;
    if (expectedSession !== undefined && project.session !== expectedSession) return false;
    if (expectedInstance !== undefined && instance !== expectedInstance) return false;
    const session = project.session;
    try {
      await ipc.cuttingRestore(instance, detail);
      if (session !== project.session) return false;
      await this.refresh();
      return true;
    } catch (e) {
      ui.toast(describeSceneOpsError(e), 'error');
      return false;
    }
  }

  reset(): void {
    this.#loadGen++;
    this.#dismissDeleteToast();
    this.open = false;
    this.hiddenByDock = false;
    this.#visibleTokens.clear();
    this.#visibleCount = 0;
    this.desktopDocked = false;
    this.loading = false;
    this.search = '';
    this.listing = {
      items: [],
      skipped_invalid: 0,
      skipped_unreadable: 0,
      scan_truncated: false,
      quota_exceeded: false,
    };
    deskDock.release('cuttings');
  }
}

export const cuttings = new CuttingsStore();
