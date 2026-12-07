import { t } from '../i18n';
import { ipc, KalemError, type ConflictArrival, type ConflictCompare, type ConflictDetail, type ConflictInfo, type ConflictList, type ConflictOutcome, type Resolution } from '../ipc';
import type { ConflictPresentation } from './conflictPresentation';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { ui } from './ui.svelte';

interface MergeSnapshot {
  mine: string | null;
  theirs: string;
  revision?: string;
}

interface SavedMergeDraft extends MergeSnapshot {
  text: string;
}

type RefusalReason = Extract<ConflictOutcome, { kind: 'refused' }>['reason'];

function refusalNotice(copy: ConflictPresentation, reason: RefusalReason): string {
  if (reason === 'unsafe_target') return copy.unsafe;
  if (reason === 'deferred') return copy.firstPending;
  return copy.failed;
}

function canChooseResolution(
  comparison: ConflictCompare,
  id: string,
  choice: Resolution,
  preparedOnly?: true,
): boolean {
  if (comparison.detail.info.id !== id) return false;
  if (comparison.cleanup_pending && JSON.stringify(comparison.pending_resolution) !== JSON.stringify(choice)) {
    return false;
  }
  if (
    !preparedOnly &&
    !comparison.cleanup_pending &&
    choice.kind !== 'mine' &&
    (comparison.saved_refusal || (choice.kind === 'merged' && comparison.folder))
  ) {
    return false;
  }
  return true;
}

class ConflictsStore {
  list = $state.raw<ConflictInfo[]>([]);
  selectedId = $state<string | null>(null);
  detail = $state.raw<ConflictDetail | null>(null);
  merging = $state<string | null>(null);
  error = $state<string | null>(null);
  confirmingMine = $state(false);
  busy = $state(false);
  presentation = $state.raw<ConflictPresentation | null>(null);
  comparison = $state.raw<ConflictCompare | null>(null);
  filter = $state<'all' | 'kalem-sync'>('all');
  notice = $state('');

  get guarded(): boolean {
    return this.presentation !== null && this.#instance !== undefined;
  }

  get visible(): ConflictInfo[] {
    return this.guarded && this.filter !== 'all' ? this.list.filter((row) => row.source === this.filter) : this.list;
  }

  setFilter(filter: 'all' | 'kalem-sync'): void {
    if (this.busy) return;
    this.filter = filter;
    if (!this.visible.some((row) => row.id === this.selectedId)) this.close();
  }
  #token = 0;
  #loadToken = 0;
  #instance = $state<string | undefined>(undefined);
  #sequence = -1;
  #arrivalSequences = new Set<number>();
  #announcedArrivals = new Set<string>();
  #opening = false;
  #early: ConflictArrival[] = [];
  #mergeDrafts = new Map<string, SavedMergeDraft>();
  #mergingAgainst: MergeSnapshot | null = null;

  #matchesSnapshot(snap: MergeSnapshot, detail: ConflictDetail, revision?: string): boolean {
    return snap.mine === detail.mine && snap.theirs === detail.theirs && snap.revision === revision;
  }

  #stashMergeDraft(): void {
    if (!this.selectedId || this.merging === null || !this.#mergingAgainst) return;
    this.#mergeDrafts.set(this.selectedId, {
      text: this.merging,
      ...this.#mergingAgainst,
    });
  }

  #validMergeDraft(id: string, detail: ConflictDetail, revision?: string): string | null {
    const draft = this.#mergeDrafts.get(id);
    if (!draft) return null;
    if (!this.#matchesSnapshot(draft, detail, revision)) {
      this.#mergeDrafts.delete(id);
      return null;
    }
    return draft.text;
  }
  arrivals = $state.raw<ConflictInfo[]>([]);

  beginOpen(): void {
    this.#opening = true;
    this.#early = [];
  }

  endOpen(): void {
    this.#opening = false;
    this.#early = [];
  }

  adoptOpen(instance?: string): void {
    const early = this.#early;
    this.reset();
    this.#instance = instance;
    for (const event of early) this.arrive(event);
  }

  arrive(event: ConflictArrival): void {
    if (event.list.instance !== this.#instance) {
      if (this.#opening) this.#early.push(event);
      return;
    }
    if (this.#arrivalSequences.has(event.list.sequence)) return;
    this.#arrivalSequences.add(event.list.sequence);
    this.#replaceScoped(event.list);
    this.#updateArrivals(event.fresh);
  }

  #updateArrivals(fresh: ConflictInfo[] = []): void {
    const waiting = new Set(this.list.map((row) => row.id));
    const current = new Map(this.arrivals.map((row) => [row.id, row]));
    for (const row of fresh) {
      if (!waiting.has(row.id) || this.#announcedArrivals.has(row.id)) continue;
      this.#announcedArrivals.add(row.id);
      current.set(row.id, row);
    }
    this.arrivals = [...current.values()].filter((row) => waiting.has(row.id));
  }

  #replaceScoped(list: ConflictList, explicitRead = false): void {
    if (list.instance !== this.#instance || list.sequence < this.#sequence ||
        (!explicitRead && list.sequence === this.#sequence)) return;
    this.#sequence = list.sequence;
    this.replace(list.conflicts);
  }

  legacyArrival(list: ConflictInfo[]): void {
    if (this.#instance === undefined && !this.#opening) this.replace(list);
  }

  get count(): number {
    return this.list.length;
  }

  async load(): Promise<void> {
    const token = ++this.#loadToken;
    try {
      const instance = this.#instance;
      if (instance !== undefined) {
        const list = await ipc.conflictsOpen(instance);
        if (token === this.#loadToken) this.#replaceScoped(list, true);
      } else {
        const list = await ipc.conflictsList();
        if (token === this.#loadToken) this.replace(list);
      }
    } catch (e) {
      console.warn('[kalem] conflicts_list', e);
    }
  }

  replace(list: ConflictInfo[]): void {
    this.list = list;
    this.#updateArrivals();
    if (this.selectedId && !list.some((c) => c.id === this.selectedId)) this.#close();
  }

  async acknowledge(id: string, instance: string): Promise<void> {
    if (instance !== this.#instance) return;
    try {
      this.#replaceScoped(await ipc.conflictAcknowledge(instance, id));
    } catch (e) {
      if (instance === this.#instance) ui.report(e);
    }
  }

  #resetOpenSelection(id: string): void {
    this.#stashMergeDraft();
    this.detail = null;
    this.comparison = null;
    this.selectedId = id;
    this.merging = null;
    this.#mergingAgainst = null;
    this.error = null;
    this.notice = '';
    this.confirmingMine = false;
  }

  #syncMergeDraftOnOpen(id: string, detail: ConflictDetail, revision: string | undefined, refresh: boolean): void {
    if (this.merging !== null) {
      if (!this.#mergingAgainst || !this.#matchesSnapshot(this.#mergingAgainst, detail, revision)) {
        this.#mergeDrafts.delete(id);
        this.merging = null;
        this.#mergingAgainst = null;
      }
      return;
    }
    if (refresh) return;
    const draft = this.#validMergeDraft(id, detail, revision);
    if (draft !== null) {
      this.merging = draft;
      this.#mergingAgainst =
        revision === undefined
          ? { mine: detail.mine, theirs: detail.theirs }
          : { mine: detail.mine, theirs: detail.theirs, revision };
    }
  }

  async #loadOpenDetail(
    id: string,
    instance: string | undefined,
    token: number,
    refresh: boolean,
  ): Promise<boolean> {
    if (this.guarded && instance !== undefined) {
      const comparison = await ipc.conflictCompare(instance, id, 'word');
      if (token !== this.#token || comparison.instance !== this.#instance || this.selectedId !== id) return false;
      this.comparison = comparison;
      this.detail = comparison.detail;
      this.#syncMergeDraftOnOpen(id, comparison.detail, comparison.revision, refresh);
      return true;
    }
    const detail = await ipc.conflictRead(id, 'word', instance);
    if (token !== this.#token || this.selectedId !== id) return false;
    this.detail = detail;
    this.#syncMergeDraftOnOpen(id, detail, undefined, refresh);
    return true;
  }

  async #handleOpenError(instance: string | undefined, e: unknown): Promise<void> {
    if (this.guarded && this.presentation) {
      if (e instanceof KalemError && e.kind === 'not_found') {
        await this.load();
        if (instance === this.#instance) this.notice = this.presentation.gone;
      } else {
        this.notice = t('theme.problem.unreadable');
      }
      return;
    }
    ui.report(e);
  }

  async open(id: string, { refresh = false } = {}): Promise<boolean> {
    if (this.busy && !refresh) return false;
    const info = this.list.find((c) => c.id === id);
    if (!info) return false;
    if (!refresh) this.#resetOpenSelection(id);
    const instance = this.#instance;
    const token = ++this.#token;
    if (info.doc_id && editorSession.isOpen(info.doc_id)) await editorSession.flush(info.doc_id);
    if (token !== this.#token) return false;
    try {
      if (!(await this.#loadOpenDetail(id, instance, token, refresh))) return false;
      if (!refresh && instance !== undefined && info.notice_unread) void this.acknowledge(id, instance);
      return true;
    } catch (e) {
      if (token !== this.#token) return false;
      await this.#handleOpenError(instance, e);
      return false;
    }
  }

  startMerge(): void {
    if (!this.detail) return;
    const saved = this.selectedId ? this.#validMergeDraft(this.selectedId, this.detail, this.comparison?.revision) : null;
    const prepared = this.comparison?.pending_resolution;
    this.merging = saved ?? (prepared?.kind === 'merged' ? prepared.text : this.detail.mine ?? this.detail.theirs);
    this.#mergingAgainst = { mine: this.detail.mine, theirs: this.detail.theirs, revision: this.comparison?.revision };
    this.error = null;
  }

  cancelMerge(): void {
    if (this.selectedId) this.#mergeDrafts.delete(this.selectedId);
    this.merging = null;
    this.#mergingAgainst = null;
    this.error = null;
  }

  async resolve(resolution: Resolution, preparedOnly?: true): Promise<boolean> {
    const id = this.selectedId;
    if (!id || this.busy) return false;
    if (this.guarded) return this.#choose(id, resolution, preparedOnly);
    const instance = this.#instance;
    const token = this.#token;
    this.busy = true;
    this.error = null;
    try {
      const res = await editorSession.rewriting(async () => {
        if (token !== this.#token) return null;
        const res = await ipc.conflictResolve(id, resolution, instance);
        if (token !== this.#token) return null;
        await editorSession.applyChanges(res.changed);
        if (token !== this.#token) return null;
        binder.setTree(res.tree);
        return res;
      });
      if (!res) return false;
      this.#mergeDrafts.delete(id);
      this.#close();
      if (!res.list_incomplete && res.instance !== undefined && res.sequence !== undefined) {
        this.#replaceScoped({ instance: res.instance, sequence: res.sequence, conflicts: res.conflicts });
      } else if (instance === undefined) {
        this.replace(res.conflicts);
      } else {
        await this.load();
      }
      const key = resolution.kind === 'mine' ? 'conflict.keptMine' : resolution.kind === 'theirs' ? 'conflict.tookTheirs' : 'conflict.merged';
      ui.toast(t(key), 'info', { ms: 0 });
      return true;
    } catch (e) {
      if (token !== this.#token) return false;
      if (e instanceof KalemError && e.kind === 'invalid') this.error = t('conflict.invalid');
      else ui.report(e);
      return false;
    } finally {
      if (instance === this.#instance) this.busy = false;
    }
  }

  async discardPrepared(choice: Resolution): Promise<boolean> {
    const old = this.comparison;
    const copy = this.presentation;
    if (!old || !copy || this.busy || old.cleanup_pending || this.merging !== null || old.detail.info.id !== this.selectedId) return false;
    const { instance, revision, detail } = old;
    this.busy = true;
    this.notice = '';
    try {
      const next = await ipc.conflictDiscard(instance, detail.info.id, revision, choice);
      if (this.comparison !== old || this.#instance !== instance || next.instance !== instance) return false;
      this.comparison = next;
      this.detail = next.detail;
      this.confirmingMine = false;
      return true;
    } catch {
      if (this.comparison !== old || this.#instance !== instance) return false;
      await this.open(detail.info.id, { refresh: true });
      if (this.#instance === instance && this.selectedId === detail.info.id) this.notice = copy.failed;
      return false;
    } finally {
      if (this.#instance === instance) this.busy = false;
    }
  }

  #runChooseIpc(
    instance: string,
    id: string,
    revision: string,
    choice: Resolution,
    preparedOnly?: true,
  ): Promise<ConflictOutcome | null> {
    return editorSession.rewriting(async () => {
      if (this.#instance !== instance || this.selectedId !== id) return null;
      const reply = await ipc.conflictChoose(instance, id, revision, choice, preparedOnly);
      const origin = reply.kind === 'refused' ? reply.instance : reply.list.instance;
      if (origin !== instance || this.#instance !== instance) return null;
      if (reply.kind !== 'refused') {
        await editorSession.applyChanges(reply.result.changed);
        if (this.#instance !== instance) return null;
        binder.setTree(reply.result.tree);
      }
      return reply;
    });
  }

  async #applyChooseRefusal(
    id: string,
    comparison: ConflictCompare,
    copy: ConflictPresentation,
    reason: RefusalReason,
  ): Promise<void> {
    const { instance } = comparison;
    if (reason === 'stale') {
      this.comparison = null;
      await this.open(id, { refresh: true });
      if (instance === this.#instance && this.selectedId === id) {
        this.confirmingMine = false;
        this.notice = copy.stale;
      }
    } else {
      if (this.comparison === comparison && (reason === 'unsafe_target' || reason === 'deferred')) {
        this.confirmingMine = false;
        this.comparison = { ...comparison, saved_refusal: reason };
      }
      if (reason === 'retry') await this.open(id, { refresh: true });
      if (instance !== this.#instance || this.selectedId !== id) return;
      this.notice = refusalNotice(copy, reason);
    }
    if (instance === this.#instance && this.merging !== null) {
      this.error = reason === 'invalid' ? t('conflict.invalid') : this.notice;
    }
  }

  async #choose(id: string, choice: Resolution, preparedOnly?: true): Promise<boolean> {
    const comparison = this.comparison;
    const copy = this.presentation;
    if (!comparison || !copy || !canChooseResolution(comparison, id, choice, preparedOnly)) return false;
    const { instance, revision } = comparison;
    const labels = copy.labels(comparison.detail.info, comparison.saved_refusal !== null);
    this.busy = true;
    this.error = null;
    this.notice = '';
    try {
      const outcome = await this.#runChooseIpc(instance, id, revision, choice, preparedOnly);
      if (!outcome) return false;
      if (outcome.kind === 'refused') {
        await this.#applyChooseRefusal(id, comparison, copy, outcome.reason);
        return false;
      }
      if (!outcome.result.list_incomplete) this.#replaceScoped(outcome.list);
      else await this.load();
      if (instance !== this.#instance) return false;
      if (outcome.kind === 'cleanup_pending') {
        if (this.selectedId === id) this.comparison = { ...comparison, cleanup_pending: true, pending_finishable: false, pending_resolution: choice };
        await this.open(id, { refresh: true });
        if (instance !== this.#instance) return false;
        this.notice = copy.cleanup;
        return false;
      }
      this.#mergeDrafts.delete(id);
      this.#close();
      const result = choice.kind === 'mine' ? labels.kept : choice.kind === 'theirs' ? labels.taken : t('conflict.merged');
      ui.toast(result, 'info', { ms: 0 });
      return true;
    } catch {
      if (instance !== this.#instance) return false;
      this.notice = copy.failed;
      if (this.merging !== null) this.error = this.notice;
      return false;
    } finally {
      if (instance === this.#instance) this.busy = false;
    }
  }

  close(): void {
    if (this.busy) return;
    this.#stashMergeDraft();
    this.#close();
  }

  #close(): void {
    this.confirmingMine = false;
    this.selectedId = null;
    this.detail = null;
    this.comparison = null;
    this.merging = null;
    this.#mergingAgainst = null;
    this.error = null;
  }

  reset(): void {
    this.#token++;
    this.#loadToken++;
    this.#instance = undefined;
    this.#sequence = -1;
    this.filter = 'all';
    this.notice = '';
    this.#arrivalSequences.clear();
    this.#announcedArrivals.clear();
    this.endOpen();
    this.arrivals = [];
    this.#mergeDrafts.clear();
    this.#close();
    this.list = [];
    this.busy = false;
  }
}

export const conflicts = new ConflictsStore();
