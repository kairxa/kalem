import type { Diff } from '../lib/ipc/types/Diff';
import type { DiffGranularity } from '../lib/ipc/types/DiffGranularity';
import type { RestoreResult } from '../lib/ipc/types/RestoreResult';
import type { SyncHistoryInventoryFreshness } from '../lib/ipc/types/SyncHistoryInventoryFreshness';
import type { SyncOnlineBrowseFail } from '../lib/ipc/types/SyncOnlineBrowseFail';
import type { SyncOnlineFileKind } from '../lib/ipc/types/SyncOnlineFileKind';
import type { SyncOnlineHistoryCompareResult } from '../lib/ipc/types/SyncOnlineHistoryCompareResult';
import type { SyncOnlineHistoryDevice } from '../lib/ipc/types/SyncOnlineHistoryDevice';
import type { SyncOnlineHistoryEntry } from '../lib/ipc/types/SyncOnlineHistoryEntry';
import type { SyncOnlineHistoryFile } from '../lib/ipc/types/SyncOnlineHistoryFile';
import type { SyncOnlineHistoryListResult } from '../lib/ipc/types/SyncOnlineHistoryListResult';
import type { SyncOnlineHistoryOmitted } from '../lib/ipc/types/SyncOnlineHistoryOmitted';
import type { SyncOnlineHistoryRestoreResult } from '../lib/ipc/types/SyncOnlineHistoryRestoreResult';
import type { SyncOnlineHistorySnapshotResult } from '../lib/ipc/types/SyncOnlineHistorySnapshotResult';
import type { SyncOnlineRestoreMode } from '../lib/ipc/types/SyncOnlineRestoreMode';
import type { SyncSnapshot } from '../lib/ipc/types/SyncSnapshot';

interface MockOnlineFile {
  archive_path: string;
  title: string;
  kind: SyncOnlineFileKind;
  live_title?: string;
  body: string;
  blob_id?: string;
  blob_available?: boolean;
  too_large_for_preview?: boolean;
  missing_rough_refs?: number;
  diff_skipped_too_large?: boolean;
}

export interface MockOnlineVersion {
  device: string;
  device_tag: string;
  is_this_device: boolean;
  counter: number;
  time: number;
  reason: string;
  title: string | null;
  full?: boolean;
  size?: number;
  status?: SyncOnlineHistoryEntry['status'];
  files: MockOnlineFile[];
  omitted?: SyncOnlineHistoryOmitted[];
  omitted_truncated?: boolean;
  file_max?: number;
  unknown_count?: number;
}

export interface MockOnlineHistoryConfig {
  versions?: MockOnlineVersion[];
  unopened_devices?: number;
  deferred_count?: number;
  inventory_overflow?: boolean;
  failNext?: SyncOnlineBrowseFail | null;
}

export interface OnlineHistoryDocHooks {
  findId: (title: string) => string | undefined;
  readDoc?: (id: string) => { title: string; body: string; hash: string; inTrash: boolean } | null;
  replaceScene?: (id: string, body: string, versionLabel: string) => RestoreResult | null;
  createScene?: (title: string, body: string) => { docId: string; restore: RestoreResult } | null;
  localHistoryOn?: () => boolean;
}

const DAY_MS = 86_400_000;
const BASE_TIME = 1_800_000_000_000;

function defaultVersions(): MockOnlineVersion[] {
  return [
    {
      device: 'abcdefgh',
      device_tag: 'GHJK',
      is_this_device: true,
      counter: 3,
      time: BASE_TIME,
      reason: 'snapshot',
      title: 'Before the harbour rewrite',
      full: true,
      size: 1420,
      files: [
        {
          archive_path: 'manuscript/scene-1.md',
          title: 'Platform at Dusk',
          live_title: 'Platform at Dusk',
          kind: 'scene',
          body: 'The ferry slowed near the old timber pier as fog rolled off the bay.\n\nNadia checked her notebook twice.',
          blob_id: 'b/aaaaaaaaaaaaaaaaaaaaaaaaaa',
        },
        {
          archive_path: 'manuscript/deleted-epilogue.md',
          title: 'Cut Epilogue',
          kind: 'scene',
          body: 'Months later, the lantern still hung above the doorway.',
          blob_id: 'b/bbbbbbbbbbbbbbbbbbbbbbbbbb',
        },
        {
          archive_path: 'codex/nadia.md',
          title: 'Nadia',
          kind: 'codex',
          body: 'Archivist who keeps the ferry logs.',
          blob_id: 'b/cccccccccccccccccccccccccc',
        },
      ],
      omitted: [{ path: 'research/map.png', reason: 'too_large' }],
      file_max: 20 * 1024 * 1024,
      unknown_count: 0,
    },
    {
      device: 'pqrstuvw',
      device_tag: 'LMNP',
      is_this_device: false,
      counter: 2,
      time: BASE_TIME - 3 * 3_600_000,
      reason: 'idle',
      title: null,
      full: false,
      size: 980,
      files: [
        {
          archive_path: 'manuscript/scene-1.md',
          title: 'Platform at Dusk',
          live_title: 'Platform at Dusk',
          kind: 'scene',
          body: 'The ferry turned at the wooden pier before sunrise.',
          blob_id: 'b/dddddddddddddddddddddddddd',
        },
      ],
      file_max: 20 * 1024 * 1024,
      unknown_count: 0,
    },
    {
      device: 'abcdefgh',
      device_tag: 'GHJK',
      is_this_device: true,
      counter: 1,
      time: BASE_TIME - DAY_MS,
      reason: 'manual',
      title: 'First draft checkpoint',
      full: true,
      size: 760,
      files: [
        {
          archive_path: 'manuscript/scene-1.md',
          title: 'Platform at Dusk',
          live_title: 'Platform at Dusk',
          kind: 'scene',
          body: 'Dawn broke over the harbour.',
          blob_id: 'b/eeeeeeeeeeeeeeeeeeeeeeeeee',
        },
      ],
      file_max: 20 * 1024 * 1024,
      unknown_count: 0,
    },
  ];
}

function simpleDiff(oldText: string, newText: string): Diff {
  const ops: Diff['ops'] = [];
  if (oldText === newText) {
    if (oldText) ops.push({ kind: 'equal', text: oldText });
  } else {
    if (oldText) ops.push({ kind: 'delete', text: oldText });
    if (newText) ops.push({ kind: 'insert', text: newText });
  }
  const words = (text: string) => (text.trim() ? text.trim().split(/\s+/).length : 0);
  return {
    ops,
    deleted: { words: words(oldText), chars: oldText.length },
    inserted: { words: words(newText), chars: newText.length },
  };
}

function fingerprintOf(v: MockOnlineVersion): string {
  return `mock-fp-${v.device}-${v.counter}`;
}

function syntheticRestore(docId: string, title: string): RestoreResult {
  const docNode = {
    id: docId,
    kind: 'doc' as const,
    title,
    path: `manuscript/${docId}.md`,
    label: null,
    status: null,
    trashed_from: null,
    counts: { words: 12, chars: 64 },
    synopsis: null,
    keywords: [],
    meta: {},
    doc_type: null,
    compile: true,
    children: [],
  };
  return {
    checkpoint: null,
    version: null,
    changed: [{ id: docId, hash: `hash-${docId}`, counts: { words: 12, chars: 64 } }],
    tree: {
      manuscript: {
        id: 'manuscript',
        kind: 'folder',
        title: 'Manuscript',
        path: 'manuscript',
        label: null,
        status: null,
        trashed_from: null,
        counts: { words: 12, chars: 64 },
        synopsis: null,
        keywords: [],
        meta: {},
        doc_type: null,
        compile: true,
        children: [docNode],
      },
      trash: [],
    },
  };
}

export class MockOnlineHistory {
  #versions: MockOnlineVersion[];
  #unopenedDevices = 0;
  #deferredCount = 0;
  #inventoryOverflow = false;
  #failNext: SyncOnlineBrowseFail | null = null;
  #cursors = new Map<string, { offset: number; device: string | null }>();

  constructor(config?: MockOnlineHistoryConfig) {
    this.#versions = config?.versions ? structuredClone(config.versions) : defaultVersions();
    this.#unopenedDevices = config?.unopened_devices ?? 0;
    this.#deferredCount = config?.deferred_count ?? 0;
    this.#inventoryOverflow = config?.inventory_overflow ?? false;
    this.#failNext = config?.failNext ?? null;
  }

  configure(config: MockOnlineHistoryConfig): void {
    if (config.versions !== undefined) this.#versions = structuredClone(config.versions);
    if (config.unopened_devices !== undefined) this.#unopenedDevices = config.unopened_devices;
    if (config.deferred_count !== undefined) this.#deferredCount = config.deferred_count;
    if (config.inventory_overflow !== undefined) this.#inventoryOverflow = config.inventory_overflow;
    if (config.failNext !== undefined) this.#failNext = config.failNext;
    this.#cursors.clear();
  }

  #checkBinding(snap: SyncSnapshot, bindingNonce: unknown): SyncOnlineBrowseFail | null {
    if (this.#failNext) {
      const f = this.#failNext;
      this.#failNext = null;
      return f;
    }
    if (!snap.account) return 'signed_out';
    if (!snap.book || typeof bindingNonce !== 'string' || snap.book.binding_nonce !== bindingNonce) {
      return 'stale_binding';
    }
    if (snap.stop === 'unauthorized') return 'stopped_unauthorized';
    if (snap.stop === 'client_too_old') return 'stopped_client_too_old';
    if (snap.stop === 'held') return 'stopped_held';
    return null;
  }

  list(snap: SyncSnapshot, args: Record<string, unknown>): SyncOnlineHistoryListResult {
    const fail = this.#checkBinding(snap, args.bindingNonce);
    if (fail) return { kind: 'fail', reason: fail };
    const book = snap.book!;
    const freshness: SyncHistoryInventoryFreshness = book.history_inventory.freshness;
    const device = typeof args.device === 'string' ? args.device : null;
    const limit = typeof args.limit === 'number' ? Math.max(1, Math.min(25, Math.floor(args.limit))) : 25;
    let offset = 0;
    if (typeof args.cursor === 'string') {
      const held = this.#cursors.get(args.cursor);
      if (!held || held.device !== device) return { kind: 'fail', reason: 'cursor_expired' };
      offset = held.offset;
    }
    const visible = book.history_inventory.confirmed || this.#versions.length > 0 && freshness !== 'unknown' && freshness !== 'none'
      ? this.#versions
      : [];
    const filtered = device ? visible.filter((v) => v.device === device) : visible;
    const sorted = [...filtered].sort((a, b) => b.time - a.time || b.counter - a.counter || a.device.localeCompare(b.device));
    const page = sorted.slice(offset, offset + limit);
    const hasMore = offset + page.length < sorted.length || this.#unopenedDevices > 0;
    let nextCursor: string | null = null;
    if (hasMore) {
      nextCursor = `mock-cursor-${offset + page.length}`;
      this.#cursors.set(nextCursor, { offset: offset + page.length, device });
    }
    const byDev = new Map<string, SyncOnlineHistoryDevice>();
    for (const v of visible) {
      const cur = byDev.get(v.device);
      if (!cur) {
        byDev.set(v.device, {
          device: v.device,
          device_tag: v.device_tag,
          is_this_device: v.is_this_device,
          count: 1,
          latest_time: v.time,
          damaged: false,
        });
      } else {
        cur.count += 1;
        cur.latest_time = Math.max(cur.latest_time ?? 0, v.time);
      }
    }
    const items: SyncOnlineHistoryEntry[] = page.map((v) => ({
      device: v.device,
      device_tag: v.device_tag,
      is_this_device: v.is_this_device,
      counter: v.counter,
      status: v.status ?? 'ready',
      time: (v.status ?? 'ready') === 'ready' ? v.time : null,
      reason: (v.status ?? 'ready') === 'ready' ? v.reason : null,
      title: (v.status ?? 'ready') === 'ready' ? v.title : null,
      full: (v.status ?? 'ready') === 'ready' ? (v.full ?? true) : null,
      size: v.size ?? 512,
    }));
    return {
      kind: 'ok',
      binding_nonce: book.binding_nonce!,
      own_device: 'abcdefgh',
      freshness,
      offline: snap.offline,
      inventory_overflow: this.#inventoryOverflow,
      total_count: visible.length,
      has_more: hasMore,
      next_cursor: nextCursor,
      unopened_devices: this.#unopenedDevices,
      deferred_count: this.#deferredCount,
      devices: [...byDev.values()],
      items,
    };
  }

  inspect(snap: SyncSnapshot, args: Record<string, unknown>, hooks: OnlineHistoryDocHooks): SyncOnlineHistorySnapshotResult {
    const fail = this.#checkBinding(snap, args.bindingNonce);
    if (fail) return { kind: 'fail', reason: fail };
    const found = this.#versions.find((v) => v.device === args.device && v.counter === args.counter);
    if (!found) return { kind: 'fail', reason: 'not_found' };
    const files: SyncOnlineHistoryFile[] = found.files.map((f) => {
      const liveId = f.live_title ? (hooks.findId(f.live_title) ?? null) : null;
      const live = liveId ? hooks.readDoc?.(liveId) : null;
      const state = live ? (live.inTrash ? 'trashed' : 'live') : liveId ? 'live' : 'deleted';
      return {
        archive_path: f.archive_path,
        title: f.title,
        kind: f.kind,
        state,
        live_doc_id: liveId,
        size: f.body.length,
        blob_available: f.blob_available ?? true,
        too_large_for_preview: f.too_large_for_preview ?? false,
      };
    });
    return {
      kind: 'ok',
      binding_nonce: snap.book!.binding_nonce!,
      device: found.device,
      device_tag: found.device_tag,
      is_this_device: found.is_this_device,
      counter: found.counter,
      time: found.time,
      reason: found.reason,
      title: found.title,
      snapshot_fingerprint: fingerprintOf(found),
      files,
      files_truncated: false,
      omitted: found.omitted ?? [],
      omitted_truncated: found.omitted_truncated ?? false,
      file_max: found.file_max ?? 20 * 1024 * 1024,
      unknown_count: found.unknown_count ?? 0,
    };
  }

  compare(snap: SyncSnapshot, args: Record<string, unknown>, hooks: OnlineHistoryDocHooks): SyncOnlineHistoryCompareResult {
    const fail = this.#checkBinding(snap, args.bindingNonce);
    if (fail) return { kind: 'fail', reason: fail };
    const found = this.#versions.find((v) => v.device === args.device && v.counter === args.counter);
    const file = found?.files.find((f) => f.archive_path === args.archivePath);
    if (!found || !file) return { kind: 'fail', reason: 'not_found' };
    if (file.blob_available === false) return { kind: 'fail', reason: 'blob_missing' };
    const _granularity = args.granularity as DiffGranularity;
    void _granularity;
    const liveId = file.live_title ? (hooks.findId(file.live_title) ?? null) : null;
    const live = liveId ? (hooks.readDoc?.(liveId) ?? null) : null;
    const liveState = live ? (live.inTrash ? 'trashed' : 'live') : liveId ? 'live' : 'deleted';
    const liveBody = live?.body ?? '';
    const diffSkipped = file.diff_skipped_too_large ?? false;
    return {
      kind: 'ok',
      archive_path: file.archive_path,
      archived_title: file.title,
      blob_id: file.blob_id ?? 'b/aaaaaaaaaaaaaaaaaaaaaaaaaa',
      snapshot_fingerprint: fingerprintOf(found),
      live_doc_id: liveId,
      live_title: live?.title ?? (liveId ? file.live_title ?? null : null),
      live_state: liveState,
      expected_live_hash: live ? live.hash : liveId ? `mock-live-hash-${liveId}` : null,
      local_history_on: hooks.localHistoryOn?.() ?? true,
      sync_paused: Boolean(snap.book?.flush_refused),
      missing_rough_refs: file.missing_rough_refs ?? 0,
      is_body_only_metadata_note: file.kind === 'codex' || file.kind === 'research',
      diff: diffSkipped ? null : simpleDiff(file.body, liveBody),
      diff_skipped_too_large: diffSkipped,
      archived_text: diffSkipped || liveState !== 'live' || file.kind !== 'scene' ? file.body : null,
    };
  }

  restore(snap: SyncSnapshot, args: Record<string, unknown>, hooks: OnlineHistoryDocHooks): SyncOnlineHistoryRestoreResult {
    const fail = this.#checkBinding(snap, args.bindingNonce);
    if (fail) return { kind: 'fail', reason: { kind: 'browse', reason: fail } };
    const found = this.#versions.find((v) => v.device === args.device && v.counter === args.counter);
    const file = found?.files.find((f) => f.archive_path === args.archivePath);
    if (!found || !file) return { kind: 'fail', reason: { kind: 'browse', reason: 'not_found' } };
    const blobId = file.blob_id ?? 'b/aaaaaaaaaaaaaaaaaaaaaaaaaa';
    if (args.expectedBlobId !== blobId || args.expectedSnapshotFingerprint !== fingerprintOf(found)) {
      return { kind: 'fail', reason: { kind: 'browse', reason: 'stale_inventory' } };
    }
    const mode = args.mode as SyncOnlineRestoreMode;
    if (mode === 'replace_scene') {
      if (snap.book?.flush_refused) return { kind: 'fail', reason: { kind: 'sync_paused' } };
      const localOn = hooks.localHistoryOn?.() ?? true;
      if (!localOn && args.allowWithoutCheckpoint !== true) {
        return { kind: 'fail', reason: { kind: 'checkpoint_required' } };
      }
      const targetId = typeof args.targetDocId === 'string' ? args.targetDocId : null;
      const live = targetId ? hooks.readDoc?.(targetId) : null;
      if (!targetId || (hooks.readDoc && (!live || live.inTrash))) {
        return { kind: 'fail', reason: { kind: 'target_trashed_or_missing' } };
      }
      if (live && args.expectedLiveHash && live.hash !== args.expectedLiveHash) {
        return { kind: 'fail', reason: { kind: 'changed_since_compare' } };
      }
      const label = typeof args.versionLabel === 'string' ? args.versionLabel : '';
      const restore = hooks.replaceScene?.(targetId, file.body, label) ?? syntheticRestore(targetId, file.title);
      return {
        kind: 'ok',
        restore,
        restored_doc_id: targetId,
        created_new: false,
        post_commit_warning: false,
        order_warning: false,
        durability_warning: false,
      };
    }
    const suffix = typeof args.copyTitleSuffix === 'string' && args.copyTitleSuffix ? args.copyTitleSuffix : 'from online History';
    const nextTitle = `${file.title} (${suffix})`;
    const created = hooks.createScene?.(nextTitle, file.body);
    const docId = created?.docId ?? `online-copy-${found.counter}`;
    const restore = created?.restore ?? syntheticRestore(docId, nextTitle);
    return {
      kind: 'ok',
      restore,
      restored_doc_id: docId,
      created_new: true,
      post_commit_warning: false,
      order_warning: false,
      durability_warning: false,
    };
  }
}
