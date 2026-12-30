import { SvelteSet } from 'svelte/reactivity';

import type { CompareLayout } from '../stores/history.svelte';
import { sync } from '../ipc/sync';
import type { DiffGranularity } from '../ipc/types/DiffGranularity';
import type { SyncOnlineBrowseFail } from '../ipc/types/SyncOnlineBrowseFail';
import type { SyncOnlineHistoryCompare } from '../ipc/types/SyncOnlineHistoryCompare';
import type { SyncOnlineHistoryList } from '../ipc/types/SyncOnlineHistoryList';
import type { SyncOnlineHistorySnapshot } from '../ipc/types/SyncOnlineHistorySnapshot';
import type { SyncOnlineRestoreFail } from '../ipc/types/SyncOnlineRestoreFail';
import type { SyncOnlineRestoreMode } from '../ipc/types/SyncOnlineRestoreMode';
import { mobile } from '../mobile/hooks.svelte';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { ts } from './i18n';
import {
  browseFailMessage,
  entryKey,
  mergeOnlineEntries,
  onlineEntryLabel,
  restoreFailMessage,
} from './onlineHistoryHelpers';
import { syncStatus } from './status.svelte';
import { openBookBinding } from './storage';

export {
  browseFailMessage,
  entryKey,
  isSnapshotEntry,
  mergeOnlineEntries,
  omissionReasonLabel,
  onlineEntryLabel,
  onlineFileKindLabel,
} from './onlineHistoryHelpers';

interface BindingCtx {
  nonce: string;
  instance: string;
  epoch: number;
}

class OnlineHistoryStore {
  loading = $state(false);
  loadingMore = $state(false);
  inspecting = $state(false);
  comparing = $state(false);
  restoring = $state(false);
  waitingRefresh = $state(false);
  list = $state.raw<SyncOnlineHistoryList | null>(null);
  listError = $state<SyncOnlineBrowseFail | null>(null);
  cursorExpired = $state(false);
  deviceFilter = $state<string | null>(null);
  selectedKey = $state<string | null>(null);
  snapshot = $state.raw<SyncOnlineHistorySnapshot | null>(null);
  snapshotError = $state<SyncOnlineBrowseFail | null>(null);
  selectedPath = $state<string | null>(null);
  compare = $state.raw<SyncOnlineHistoryCompare | null>(null);
  compareError = $state<SyncOnlineBrowseFail | null>(null);
  confirmMode = $state<SyncOnlineRestoreMode | null>(null);
  preferSaveAsNew = $state(false);
  layout = $state<CompareLayout>('inline');
  granularity = $state<DiffGranularity>('word');
  openFolds = new SvelteSet<string>();

  #listToken = 0;
  #inspectToken = 0;
  #compareToken = 0;
  #restoreToken = 0;

  binding(): BindingCtx | null {
    const snap = syncStatus.snapshot;
    const instance = project.openContext?.instance ?? null;
    if (!snap || !instance) return null;
    const nonce = openBookBinding(snap.book, instance);
    if (!nonce) return null;
    return { nonce, instance, epoch: syncStatus.accountEpoch };
  }

  #sameContext(ctx: BindingCtx): boolean {
    const cur = this.binding();
    return cur !== null && cur.nonce === ctx.nonce && cur.instance === ctx.instance && cur.epoch === ctx.epoch;
  }

  reset(): void {
    this.#listToken++;
    this.#inspectToken++;
    this.#compareToken++;
    this.#restoreToken++;
    this.loading = false;
    this.loadingMore = false;
    this.inspecting = false;
    this.comparing = false;
    this.restoring = false;
    this.waitingRefresh = false;
    this.list = null;
    this.listError = null;
    this.cursorExpired = false;
    this.deviceFilter = null;
    this.selectedKey = null;
    this.snapshot = null;
    this.snapshotError = null;
    this.selectedPath = null;
    this.compare = null;
    this.compareError = null;
    this.confirmMode = null;
    this.preferSaveAsNew = false;
    this.openFolds.clear();
  }

  clearSelection(): void {
    if (this.restoring) return;
    this.#inspectToken++;
    this.#compareToken++;
    this.selectedKey = null;
    this.snapshot = null;
    this.snapshotError = null;
    this.selectedPath = null;
    this.compare = null;
    this.compareError = null;
    this.confirmMode = null;
    this.preferSaveAsNew = false;
    this.inspecting = false;
    this.comparing = false;
  }

  toggleFold(key: string): void {
    if (this.openFolds.has(key)) this.openFolds.delete(key);
    else this.openFolds.add(key);
  }

  async load(opts?: { reset?: boolean }): Promise<void> {
    if (this.restoring) return;
    const ctx = this.binding();
    if (!ctx) return;
    const token = ++this.#listToken;
    if (opts?.reset) {
      this.clearSelection();
      this.list = null;
      this.deviceFilter = null;
      this.openFolds.clear();
    }
    this.loading = true;
    this.loadingMore = false;
    this.listError = null;
    this.cursorExpired = false;
    try {
      const res = await sync.syncHistoryList(ctx.nonce, null, 25, this.deviceFilter);
      if (token !== this.#listToken || !this.#sameContext(ctx)) return;
      if (res.kind === 'ok') {
        this.list = res;
        if (res.freshness === 'complete' || res.freshness === 'none') {
          this.waitingRefresh = false;
        }
      } else {
        this.listError = res.reason;
        if (this.list) ui.toast(browseFailMessage(res.reason), 'info');
      }
    } catch {
      if (token === this.#listToken) {
        this.listError = 'offline';
        if (this.list) ui.toast(ts('sync.onlineHistory.errorOffline'), 'info');
      }
    } finally {
      if (token === this.#listToken) this.loading = false;
    }
  }

  async loadMore(): Promise<void> {
    if (this.restoring) return;
    const ctx = this.binding();
    const cur = this.list;
    if (!ctx || !cur?.next_cursor || this.loadingMore) return;
    const token = ++this.#listToken;
    this.loading = false;
    this.loadingMore = true;
    this.cursorExpired = false;
    try {
      const res = await sync.syncHistoryList(ctx.nonce, cur.next_cursor, 25, this.deviceFilter);
      if (token !== this.#listToken || !this.#sameContext(ctx)) return;
      if (res.kind === 'ok') {
        const merged = mergeOnlineEntries(cur.items, res.items);
        this.list = { ...res, items: merged };
      } else if (res.reason === 'cursor_expired') {
        this.cursorExpired = true;
      } else {
        ui.toast(browseFailMessage(res.reason), 'info');
      }
    } catch {
      if (token === this.#listToken) ui.toast(ts('sync.onlineHistory.errorOffline'), 'info');
    } finally {
      if (token === this.#listToken) this.loadingMore = false;
    }
  }

  async refresh(): Promise<void> {
    if (this.restoring) return;
    const freshness = this.list?.freshness ?? syncStatus.snapshot?.book?.history_inventory.freshness ?? 'unknown';
    if (freshness === 'unknown' || freshness === 'cached') {
      this.waitingRefresh = true;
      void sync.syncFocus().catch(() => {});
      void sync.syncRetry().catch(() => {});
    }
    await this.load();
  }

  async setDeviceFilter(device: string | null): Promise<void> {
    if (this.restoring || this.deviceFilter === device) return;
    this.deviceFilter = device;
    this.clearSelection();
    await this.load();
  }

  async selectEntry(device: string, counter: number): Promise<void> {
    if (this.restoring) return;
    const ctx = this.binding();
    if (!ctx) return;
    const key = entryKey(device, counter);
    const token = ++this.#inspectToken;
    this.#compareToken++;
    this.selectedKey = key;
    this.snapshot = null;
    this.snapshotError = null;
    this.selectedPath = null;
    this.compare = null;
    this.compareError = null;
    this.confirmMode = null;
    this.preferSaveAsNew = false;
    this.inspecting = true;
    this.comparing = false;
    try {
      const res = await sync.syncHistoryInspect(ctx.nonce, device, counter);
      if (token !== this.#inspectToken || !this.#sameContext(ctx)) return;
      if (res.kind === 'ok') {
        this.snapshot = res;
        const first = res.files.find((f) => f.kind === 'scene') ?? res.files[0] ?? null;
        if (first) void this.selectFile(first.archive_path);
      } else {
        this.snapshotError = res.reason;
      }
    } catch {
      if (token === this.#inspectToken) this.snapshotError = 'offline';
    } finally {
      if (token === this.#inspectToken) this.inspecting = false;
    }
  }

  async retrySelectedEntry(): Promise<void> {
    if (!this.selectedKey) return;
    const sep = this.selectedKey.lastIndexOf(':');
    if (sep <= 0) return;
    const device = this.selectedKey.slice(0, sep);
    const counter = Number(this.selectedKey.slice(sep + 1));
    if (!Number.isFinite(counter)) return;
    await this.selectEntry(device, counter);
  }

  async selectFile(archivePath: string): Promise<void> {
    if (this.restoring) return;
    const ctx = this.binding();
    const snap = this.snapshot;
    if (!ctx || !snap) return;
    const token = ++this.#compareToken;
    this.selectedPath = archivePath;
    this.compare = null;
    this.compareError = null;
    this.confirmMode = null;
    this.comparing = true;
    const file = snap.files.find((f) => f.archive_path === archivePath);
    if (file?.live_doc_id && editorSession.docs[file.live_doc_id]?.dirty) {
      await editorSession.flush(file.live_doc_id);
    }
    if (token !== this.#compareToken || !this.#sameContext(ctx)) return;
    try {
      const res = await sync.syncHistoryCompare(
        ctx.nonce,
        snap.device,
        snap.counter,
        archivePath,
        this.granularity,
      );
      if (token !== this.#compareToken || !this.#sameContext(ctx)) return;
      if (res.kind === 'ok') {
        this.compare = res;
      } else {
        this.compareError = res.reason;
      }
    } catch {
      if (token === this.#compareToken) this.compareError = 'offline';
    } finally {
      if (token === this.#compareToken) this.comparing = false;
    }
  }

  setLayout(next: CompareLayout): void {
    this.layout = next;
  }

  async setGranularity(next: DiffGranularity): Promise<void> {
    if (this.restoring || this.granularity === next) return;
    this.granularity = next;
    if (this.selectedPath) await this.selectFile(this.selectedPath);
  }

  askRestore(mode: SyncOnlineRestoreMode): void {
    if (this.restoring) return;
    this.confirmMode = mode;
  }

  cancelRestore(): void {
    if (this.restoring) return;
    this.confirmMode = null;
  }

  #hasNonOrphanDirty(): boolean {
    return Object.values(editorSession.docs).some((d) => !d.orphan && (d.dirty || d.error));
  }

  async #execRestore(
    ctx: BindingCtx,
    token: number,
    mode: SyncOnlineRestoreMode,
    allowWithoutCheckpoint: boolean,
  ): Promise<
    | { kind: 'dirty' }
    | { kind: 'stale' }
    | { kind: 'result'; res: Awaited<ReturnType<typeof sync.syncHistoryRestoreScene>> }
  > {
    const snap = this.snapshot!;
    const cmp = this.compare!;
    const label = onlineEntryLabel(snap);
    const suffix = ts('sync.onlineHistory.copySuffix');
    return editorSession.rewriting(async () => {
      if (mode === 'replace_scene' && this.#hasNonOrphanDirty()) return { kind: 'dirty' as const };
      const res = await sync.syncHistoryRestoreScene(
        ctx.nonce,
        ctx.instance,
        snap.device,
        snap.counter,
        cmp.archive_path,
        mode,
        cmp.blob_id,
        cmp.snapshot_fingerprint,
        suffix,
        label,
        mode === 'replace_scene' ? cmp.live_doc_id : null,
        mode === 'replace_scene' ? cmp.expected_live_hash : null,
        allowWithoutCheckpoint,
      );
      if (res.kind === 'ok' && project.openContext?.instance === ctx.instance) {
        await editorSession.applyChanges(res.restore.changed);
        binder.setTree(res.restore.tree);
        if (res.restore.version !== null) history.onCommitted();
      }
      if (token !== this.#restoreToken || !this.#sameContext(ctx)) {
        if (res.kind === 'ok' && project.openContext?.instance === ctx.instance) {
          this.#toastRestoreSuccess(
            res.restored_doc_id,
            res.created_new,
            res.post_commit_warning,
            res.order_warning,
            res.durability_warning,
          );
        }
        return { kind: 'stale' as const };
      }
      return { kind: 'result' as const, res };
    });
  }

  async #prepareRestore(ctx: BindingCtx, token: number, mode: SyncOnlineRestoreMode): Promise<boolean> {
    if (mode === 'replace_scene') {
      await editorSession.flushAll();
      if (token !== this.#restoreToken || !this.#sameContext(ctx)) return false;
      if (this.#hasNonOrphanDirty()) {
        ui.toast(ts('sync.onlineHistory.unsavedBeforeRestore'), 'error');
        return false;
      }
    }
    if (!this.#sameContext(ctx)) {
      ui.toast(ts('sync.onlineHistory.errorStaleBinding'), 'info');
      return false;
    }
    return true;
  }

  async restore(mode: SyncOnlineRestoreMode, allowWithoutCheckpoint = false): Promise<boolean> {
    const ctx = this.binding();
    if (!ctx || !this.snapshot || !this.compare || this.restoring) return false;
    const token = ++this.#restoreToken;
    this.restoring = true;
    try {
      if (!(await this.#prepareRestore(ctx, token, mode))) return false;
      const outcome = await this.#execRestore(ctx, token, mode, allowWithoutCheckpoint);
      if (outcome.kind === 'dirty') {
        ui.toast(ts('sync.onlineHistory.unsavedBeforeRestore'), 'error');
        return false;
      }
      if (outcome.kind === 'stale') return false;
      const { res } = outcome;
      if (res.kind === 'fail') {
        this.#handleRestoreFail(res.reason);
        return false;
      }
      this.confirmMode = null;
      this.preferSaveAsNew = false;
      this.#toastRestoreSuccess(
        res.restored_doc_id,
        res.created_new,
        res.post_commit_warning,
        res.order_warning,
        res.durability_warning,
      );
      this.restoring = false;
      if (this.selectedPath) void this.selectFile(this.selectedPath);
      return true;
    } catch {
      if (token === this.#restoreToken) ui.toast(ts('sync.onlineHistory.restoreIoError'), 'error');
      return false;
    } finally {
      if (token === this.#restoreToken) this.restoring = false;
    }
  }

  #handleRestoreFail(reason: SyncOnlineRestoreFail): void {
    this.confirmMode = null;
    if (reason.kind === 'changed_since_compare') {
      ui.toast(restoreFailMessage(reason), 'info');
      this.restoring = false;
      if (this.selectedPath) void this.selectFile(this.selectedPath);
      return;
    }
    if (reason.kind === 'target_trashed_or_missing' || reason.kind === 'unprotected_target') {
      this.preferSaveAsNew = true;
      ui.toast(restoreFailMessage(reason), 'info');
      this.restoring = false;
      if (this.selectedPath) void this.selectFile(this.selectedPath);
      return;
    }
    if (reason.kind === 'checkpoint_required') {
      if (this.compare) this.compare = { ...this.compare, local_history_on: false };
      this.preferSaveAsNew = true;
      this.confirmMode = 'replace_scene';
      ui.toast(restoreFailMessage(reason), 'info');
      return;
    }
    ui.toast(restoreFailMessage(reason), 'error');
  }

  #toastRestoreSuccess(
    docId: string,
    createdNew: boolean,
    postCommitWarning: boolean,
    orderWarning: boolean,
    durabilityWarning: boolean,
  ): void {
    const warnings: string[] = [];
    if (postCommitWarning) warnings.push(ts('sync.onlineHistory.postCommitWarning'));
    if (orderWarning) warnings.push(ts('sync.onlineHistory.orderWarning'));
    if (durabilityWarning) warnings.push(ts('sync.onlineHistory.durabilityWarning'));
    const base = createdNew ? ts('sync.onlineHistory.savedAsNew') : ts('sync.onlineHistory.restoredScene');
    const msg = warnings.length ? `${base} ${warnings.join(' ')}` : base;
    ui.toast(
      msg,
      'info',
      createdNew
        ? {
            action: {
              label: ts('sync.onlineHistory.openScene'),
              run: () => {
                ui.view = 'write';
                void editorSession.open(docId);
              },
            },
          }
        : undefined,
    );
  }

  handleBack(): boolean {
    if (this.restoring) return true;
    if (this.confirmMode !== null) {
      this.confirmMode = null;
      return true;
    }
    if (mobile.isPhone && this.selectedKey !== null) {
      this.clearSelection();
      return true;
    }
    return false;
  }
}

export const onlineHistory = new OnlineHistoryStore();
