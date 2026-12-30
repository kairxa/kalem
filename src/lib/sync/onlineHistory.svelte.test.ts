import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from '@testing-library/svelte';

import { sync } from '../ipc/sync';
import type { SyncOnlineHistoryCompareResult } from '../ipc/types/SyncOnlineHistoryCompareResult';
import type { SyncOnlineHistoryListResult } from '../ipc/types/SyncOnlineHistoryListResult';
import type { SyncOnlineHistoryRestoreResult } from '../ipc/types/SyncOnlineHistoryRestoreResult';
import type { SyncOnlineHistorySnapshotResult } from '../ipc/types/SyncOnlineHistorySnapshotResult';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import { mobile } from '../mobile/hooks.svelte';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import OnlineHistoryDetail from './components/OnlineHistoryDetail.svelte';
import OnlineHistoryList from './components/OnlineHistoryList.svelte';
import { mergeOnlineEntries, onlineEntryLabel, onlineHistory } from './onlineHistory.svelte';
import { syncStatus } from './status.svelte';

function makeSnapshot(overrides: Partial<NonNullable<SyncSnapshot['book']>> = {}, offline = false): SyncSnapshot {
  return {
    run: { kind: 'running' },
    worker_session: 1,
    stop: null,
    notice_code: null,
    account: {
      view: null,
      kit_pending: false,
      keys_store: 'keychain',
      kit_saved_day: null,
    },
    book: {
      stage: 'idle',
      pause: null,
      keys: 'ok',
      keys_wait: null,
      state_not_saved: false,
      state_error: null,
      paused_410: false,
      provisional: false,
      write_stop: null,
      hidden_rows: 0,
      key_notices: [],
      round_notices: [],
      counts: [],
      last_settled: null,
      local_pending: false,
      book_instance: 'open-1',
      binding_nonce: 'nonce-1',
      observed_save: undefined,
      book_bytes: 0,
      hosted_usage: null,
      history_inventory: {
        freshness: 'complete',
        confirmed: true,
        bytes: 1024,
      },
      history_publication: {
        enabled: true,
        pending_uploads: 0,
        reopen_pending: false,
        reserve: null,
        first_blocked: false,
        exclusion: null,
        parked_oid: null,
        gap: false,
        unprovable_signing_key: false,
      },
      history_wait: null,
      thinning_until: null,
      ...overrides,
    },
    ask: null,
    answer_done: null,
    enable: { kind: 'idle' },
    enable_done: 0,
    fetch: { kind: 'idle' },
    fetch_done: 0,
    offline,
    bound: true,
    keychain_ok: true,
    retry_throttled: undefined,
    backoff_until: undefined,
    deleted_on: null,
    notices_rev: undefined,
    limits_now: null,
  };
}

const SAMPLE_LIST: SyncOnlineHistoryListResult = {
  kind: 'ok',
  binding_nonce: 'nonce-1',
  own_device: 'abcdefgh',
  freshness: 'complete',
  offline: false,
  inventory_overflow: false,
  total_count: 2,
  has_more: true,
  next_cursor: 'cur-1',
  unopened_devices: 0,
  deferred_count: 0,
  devices: [
    { device: 'abcdefgh', device_tag: 'GHJK', is_this_device: true, count: 2, latest_time: 1_800_000_000_000, damaged: false },
  ],
  items: [
    {
      device: 'abcdefgh',
      device_tag: 'GHJK',
      is_this_device: true,
      counter: 2,
      status: 'ready',
      time: 1_800_000_000_000,
      reason: 'snapshot',
      title: 'Before rewrite',
      full: true,
      size: 512,
    },
  ],
};

const SAMPLE_SNAP: SyncOnlineHistorySnapshotResult = {
  kind: 'ok',
  binding_nonce: 'nonce-1',
  device: 'abcdefgh',
  device_tag: 'GHJK',
  is_this_device: true,
  counter: 2,
  time: 1_800_000_000_000,
  reason: 'snapshot',
  title: 'Before rewrite',
  snapshot_fingerprint: 'fp-2',
  files: [
    {
      archive_path: 'manuscript/scene-1.md',
      title: 'Opening',
      kind: 'scene',
      state: 'live',
      live_doc_id: 's1',
      size: 120,
      blob_available: true,
      too_large_for_preview: false,
    },
  ],
  files_truncated: false,
  omitted: [],
  omitted_truncated: false,
  file_max: 20_000_000,
  unknown_count: 0,
};

const SAMPLE_CMP: SyncOnlineHistoryCompareResult = {
  kind: 'ok',
  archive_path: 'manuscript/scene-1.md',
  archived_title: 'Opening',
  blob_id: 'b/aaaaaaaaaaaaaaaaaaaaaaaaaa',
  snapshot_fingerprint: 'fp-2',
  live_doc_id: 's1',
  live_title: 'Opening',
  live_state: 'live',
  expected_live_hash: 'live-h1',
  local_history_on: true,
  sync_paused: false,
  missing_rough_refs: 0,
  is_body_only_metadata_note: false,
  diff: {
    ops: [
      { kind: 'equal', text: 'Shared start. ' },
      { kind: 'delete', text: 'Archived line.' },
      { kind: 'insert', text: 'Current live line.' },
    ],
    inserted: { words: 3, chars: 18 },
    deleted: { words: 2, chars: 14 },
  },
  diff_skipped_too_large: false,
  archived_text: null,
};

describe('onlineHistory store & list states', () => {
  beforeEach(() => {
    ui.reset();
    history.reset();
    onlineHistory.reset();
    project.openContext = { instance: 'open-1', binding: 'matching_on' };
    syncStatus.snapshot = makeSnapshot();
  });

  afterEach(() => {
    vi.restoreAllMocks();
    onlineHistory.reset();
    project.openContext = null;
    syncStatus.snapshot = null;
    editorSession.reset();
    mobile.active = false;
    mobile.form = 'phone';
  });

  it('keeps loaded items and open comparison intact on cursor_expired', async () => {
    const listSpy = vi.spyOn(sync, 'syncHistoryList')
      .mockResolvedValueOnce(SAMPLE_LIST)
      .mockResolvedValueOnce({ kind: 'fail', reason: 'cursor_expired' });
    vi.spyOn(sync, 'syncHistoryInspect').mockResolvedValue(SAMPLE_SNAP);
    vi.spyOn(sync, 'syncHistoryCompare').mockResolvedValue(SAMPLE_CMP);

    await onlineHistory.load();
    await onlineHistory.selectEntry('abcdefgh', 2);
    await vi.waitFor(() => expect(onlineHistory.compare).not.toBeNull());

    await onlineHistory.loadMore();
    expect(listSpy).toHaveBeenCalledTimes(2);
    expect(onlineHistory.cursorExpired).toBe(true);
    expect(onlineHistory.list?.items).toHaveLength(1);
    expect(onlineHistory.compare?.blob_id).toBe('b/aaaaaaaaaaaaaaaaaaaaaaaaaa');
  });

  it('allows ReplaceScene and SaveAsNewScene when only an orphan doc is dirty, and blocks ReplaceScene on non-orphan dirty doc', async () => {
    vi.spyOn(sync, 'syncHistoryList').mockResolvedValue(SAMPLE_LIST);
    vi.spyOn(sync, 'syncHistoryInspect').mockResolvedValue(SAMPLE_SNAP);
    vi.spyOn(sync, 'syncHistoryCompare').mockResolvedValue(SAMPLE_CMP);
    const restoreOk: SyncOnlineHistoryRestoreResult = {
      kind: 'ok',
      restore: {
        checkpoint: null,
        version: null,
        changed: [],
        tree: {
          manuscript: {
            id: 'm',
            kind: 'folder',
            title: 'Manuscript',
            path: 'manuscript',
            label: null,
            status: null,
            trashed_from: null,
            counts: { words: 0, chars: 0 },
            synopsis: null,
            keywords: [],
            meta: {},
            doc_type: null,
            compile: true,
            children: [],
          },
          trash: [],
        },
      },
      restored_doc_id: 's1',
      created_new: false,
      post_commit_warning: false,
      order_warning: false,
      durability_warning: false,
    };
    const restoreSpy = vi.spyOn(sync, 'syncHistoryRestoreScene').mockResolvedValue(restoreOk);
    vi.spyOn(editorSession, 'flushAll').mockResolvedValue(false);
    vi.spyOn(editorSession, 'applyChanges').mockResolvedValue(undefined);
    vi.spyOn(binder, 'setTree').mockImplementation(() => {});

    await onlineHistory.load();
    await onlineHistory.selectEntry('abcdefgh', 2);
    await vi.waitFor(() => expect(onlineHistory.compare).not.toBeNull());

    editorSession.docs = {
      orphan1: { id: 'orphan1', title: 'Orphan', hash: 'h', dirty: true, failures: 0, save: 'dirty', error: null, orphan: true },
    };
    expect(await onlineHistory.restore('replace_scene')).toBe(true);
    expect(restoreSpy).toHaveBeenCalledTimes(1);

    editorSession.docs = {
      live1: { id: 'live1', title: 'Live', hash: 'h', dirty: true, failures: 0, save: 'dirty', error: null, orphan: false },
    };
    expect(await onlineHistory.restore('replace_scene')).toBe(false);
    expect(restoreSpy).toHaveBeenCalledTimes(1);

    expect(await onlineHistory.restore('save_as_new_scene')).toBe(true);
    expect(restoreSpy).toHaveBeenCalledTimes(2);
  });

  it('shows notCheckedYet for unknown freshness even when online History is off and offline', () => {
    const snap = makeSnapshot({
      history_inventory: { freshness: 'unknown', confirmed: false, bytes: 0 },
      history_publication: {
        enabled: false,
        pending_uploads: 0,
        reopen_pending: false,
        reserve: null,
        first_blocked: false,
        exclusion: null,
        parked_oid: null,
        gap: false,
        unprovable_signing_key: false,
      },
    }, true);
    onlineHistory.list = {
      binding_nonce: 'nonce-1',
      own_device: 'abcdefgh',
      freshness: 'unknown',
      offline: true,
      inventory_overflow: false,
      total_count: 0,
      has_more: false,
      next_cursor: null,
      unopened_devices: 0,
      deferred_count: 0,
      devices: [],
      items: [],
    };
    const { getByTestId, queryByTestId } = render(OnlineHistoryList, { book: snap.book });
    expect(getByTestId('online-history-unknown')).toBeTruthy();
    expect(getByTestId('online-history-offline-banner')).toBeTruthy();
    expect(queryByTestId('online-history-off-empty')).toBeNull();
  });

  it('enforces Back precedence: restoring swallows, confirm closes, phone detail returns to list', () => {
    mobile.active = true;
    mobile.form = 'phone';
    onlineHistory.selectedKey = 'abcdefgh:2';
    onlineHistory.confirmMode = 'replace_scene';
    onlineHistory.restoring = true;
    expect(onlineHistory.handleBack()).toBe(true);
    expect(onlineHistory.confirmMode).toBe('replace_scene');

    onlineHistory.restoring = false;
    expect(onlineHistory.handleBack()).toBe(true);
    expect(onlineHistory.confirmMode).toBeNull();
    expect(onlineHistory.selectedKey).toBe('abcdefgh:2');

    expect(onlineHistory.handleBack()).toBe(true);
    expect(onlineHistory.selectedKey).toBeNull();
    expect(onlineHistory.handleBack()).toBe(false);
  });

  it('replaces deferred entries with ready entries across pages and sorts chronologically', () => {
    const merged = mergeOnlineEntries(
      [
        {
          device: 'abcdefgh',
          device_tag: 'GHJK',
          is_this_device: true,
          counter: 5,
          status: 'ready',
          time: 1_800_000_005_000,
          reason: 'idle',
          title: null,
          full: true,
          size: 500,
        },
        {
          device: 'pqrstuvw',
          device_tag: 'LMNP',
          is_this_device: false,
          counter: 4,
          status: 'deferred',
          time: null,
          reason: null,
          title: null,
          full: null,
          size: 500,
        },
      ],
      [
        {
          device: 'pqrstuvw',
          device_tag: 'LMNP',
          is_this_device: false,
          counter: 4,
          status: 'ready',
          time: 1_800_000_006_000,
          reason: 'snapshot',
          title: 'Other laptop draft',
          full: true,
          size: 500,
        },
      ],
    );
    expect(merged).toHaveLength(2);
    expect(merged[0].device).toBe('pqrstuvw');
    expect(merged[0].status).toBe('ready');
    expect(merged[1].device).toBe('abcdefgh');
  });

  it('formats auto checkpoints with Checkpoint prefix and restores without snapshot confusion', () => {
    expect(onlineEntryLabel({ reason: 'idle', title: null })).toBe('Checkpoint · after a pause');
    expect(onlineEntryLabel({ reason: 'restore', title: 'Draft 1' })).toBe('Restored to “Draft 1”');
    expect(onlineEntryLabel({ reason: 'snapshot', title: 'Draft 1' })).toBe('Draft 1');
  });

  it('copies archived text rather than live text from a diff when archived_text is absent', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    onlineHistory.selectedKey = 'abcdefgh:2';
    onlineHistory.snapshot = SAMPLE_SNAP.kind === 'ok'
      ? {
          ...SAMPLE_SNAP,
          files: [
            {
              archive_path: 'codex/nadia.md',
              title: 'Nadia',
              kind: 'codex',
              state: 'live',
              live_doc_id: null,
              size: 120,
              blob_available: true,
              too_large_for_preview: false,
            },
          ],
        }
      : null;
    onlineHistory.selectedPath = 'codex/nadia.md';
    onlineHistory.compare = SAMPLE_CMP.kind === 'ok' ? { ...SAMPLE_CMP, archive_path: 'codex/nadia.md', archived_text: null } : null;

    const { getByTestId } = render(OnlineHistoryDetail);
    getByTestId('online-history-copy').click();
    await vi.waitFor(() => expect(writeText).toHaveBeenCalledWith('Shared start. Archived line.'));
  });

  it('clears loadingMore when superseded by load and keeps waitingRefresh true on stale freshness', async () => {
    let resolveMore: (v: SyncOnlineHistoryListResult) => void = () => {};
    vi.spyOn(sync, 'syncHistoryList')
      .mockResolvedValueOnce({ ...SAMPLE_LIST, freshness: 'cached' })
      .mockImplementationOnce(() => new Promise((r) => { resolveMore = r; }))
      .mockResolvedValueOnce({ ...SAMPLE_LIST, freshness: 'cached' });

    await onlineHistory.load();
    onlineHistory.waitingRefresh = true;
    const morePromise = onlineHistory.loadMore();
    expect(onlineHistory.loadingMore).toBe(true);
    await onlineHistory.load();
    expect(onlineHistory.loadingMore).toBe(false);
    expect(onlineHistory.waitingRefresh).toBe(true);
    resolveMore(SAMPLE_LIST);
    await morePromise;
  });

  it('updates compare.local_history_on to false on checkpoint_required so retry sends allowWithoutCheckpoint', async () => {
    vi.spyOn(sync, 'syncHistoryList').mockResolvedValue(SAMPLE_LIST);
    vi.spyOn(sync, 'syncHistoryInspect').mockResolvedValue(SAMPLE_SNAP);
    vi.spyOn(sync, 'syncHistoryCompare').mockResolvedValue(SAMPLE_CMP);
    vi.spyOn(editorSession, 'flushAll').mockResolvedValue(false);
    const restoreSpy = vi.spyOn(sync, 'syncHistoryRestoreScene')
      .mockResolvedValueOnce({ kind: 'fail', reason: { kind: 'checkpoint_required' } });

    await onlineHistory.load();
    await onlineHistory.selectEntry('abcdefgh', 2);
    await vi.waitFor(() => expect(onlineHistory.compare).not.toBeNull());

    expect(await onlineHistory.restore('replace_scene', false)).toBe(false);
    expect(onlineHistory.compare?.local_history_on).toBe(false);
    expect(onlineHistory.confirmMode).toBe('replace_scene');
    expect(restoreSpy).toHaveBeenCalledTimes(1);
  });

  it('still applies restore changes and binder tree if tab unmounts and resets mid-restore', async () => {
    vi.spyOn(sync, 'syncHistoryList').mockResolvedValue(SAMPLE_LIST);
    vi.spyOn(sync, 'syncHistoryInspect').mockResolvedValue(SAMPLE_SNAP);
    vi.spyOn(sync, 'syncHistoryCompare').mockResolvedValue(SAMPLE_CMP);
    vi.spyOn(editorSession, 'flushAll').mockResolvedValue(false);
    const applySpy = vi.spyOn(editorSession, 'applyChanges').mockResolvedValue(undefined);
    const treeSpy = vi.spyOn(binder, 'setTree').mockImplementation(() => {});
    let finishRestore: (v: SyncOnlineHistoryRestoreResult) => void = () => {};
    const restoreSpy = vi.spyOn(sync, 'syncHistoryRestoreScene').mockImplementation(
      () => new Promise((r) => { finishRestore = r; }),
    );

    await onlineHistory.load();
    await onlineHistory.selectEntry('abcdefgh', 2);
    await vi.waitFor(() => expect(onlineHistory.compare).not.toBeNull());

    const pending = onlineHistory.restore('save_as_new_scene', false);
    await vi.waitFor(() => expect(restoreSpy).toHaveBeenCalledTimes(1));
    onlineHistory.reset();

    finishRestore({
      kind: 'ok',
      restore: {
        checkpoint: null,
        version: null,
        changed: [{ id: 'new1', hash: 'h-new', counts: { words: 2, chars: 10 } }],
        tree: {
          manuscript: {
            id: 'm',
            kind: 'folder',
            title: 'Manuscript',
            path: 'manuscript',
            label: null,
            status: null,
            trashed_from: null,
            counts: { words: 2, chars: 10 },
            synopsis: null,
            keywords: [],
            meta: {},
            doc_type: null,
            compile: true,
            children: [],
          },
          trash: [],
        },
      },
      restored_doc_id: 'new1',
      created_new: true,
      post_commit_warning: false,
      order_warning: false,
      durability_warning: false,
    });
    expect(await pending).toBe(false);
    expect(applySpy).toHaveBeenCalledTimes(1);
    expect(treeSpy).toHaveBeenCalledTimes(1);
  });
});
