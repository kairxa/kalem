import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import states from '../../dev/sync-state-fixtures.json';
import { sync } from '../ipc/sync';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import type { ProjectInfo } from '../ipc/types/ProjectInfo';
import { project } from '../stores/project.svelte';
import { askJobs } from './askJobs.svelte';
import { syncStatus } from './status.svelte';

const fixture = (name: keyof typeof states) => structuredClone(states[name]) as SyncSnapshot;

describe('ask jobs', () => {
  let emit: (snapshot: SyncSnapshot) => void;
  let stop: () => void;

  beforeEach(async () => {
    project.info = { id: 'book-a' } as ProjectInfo;
    syncStatus.accountEpoch++;
    await syncStatus.start({
      listen: async (receive) => { emit = receive; return () => {}; },
      read: async () => fixture('synced'),
    });
    stop = askJobs.start();
    vi.spyOn(sync, 'syncAnswer').mockResolvedValue(undefined);
    flushSync();
  });

  afterEach(() => {
    stop();
    project.info = null;
    askJobs.aside = null;
    askJobs.feedback = null;
    askJobs.announcement = '';
    syncStatus.reset();
    vi.restoreAllMocks();
  });

  function publish(snapshot: SyncSnapshot) {
    emit(snapshot);
    flushSync();
  }

  it('uses the exact shown ask and only offers a synced replacement with cover', async () => {
    publish(fixture('ask-first-unverified'));
    await askJobs.send(askJobs.ask!, 'use_synced');
    await askJobs.send(askJobs.ask!, 'delete_them');
    expect(sync.syncAnswer).not.toHaveBeenCalled();

    const old = askJobs.ask!;
    const fresh = fixture('ask-first-covered');
    fresh.ask!.question = old.question + 1;
    publish(fresh);
    await askJobs.send(old, 'keep_both');
    expect(sync.syncAnswer).not.toHaveBeenCalled();
    const ask = askJobs.ask!;
    await askJobs.send(ask, 'use_synced');
    expect(sync.syncAnswer).toHaveBeenCalledExactlyOnceWith(
      ask.id, 'use_synced', fresh.worker_session, ask.question, expect.any(Number));
  });

  it('matches both numbers and holds one submission through coalesced snapshots', async () => {
    const snapshot = fixture('ask-missing-named');
    publish(snapshot);
    await askJobs.send(askJobs.ask!, 'reupload');
    const first = askJobs.pending!;
    publish({ ...snapshot, answer_done: { question: first.ask.question, submission: first.submission, result: 'refused_stale' } });
    expect(askJobs.pending).toBeNull();

    await askJobs.send(askJobs.ask!, 'reupload');
    const second = askJobs.pending!;
    await askJobs.send(askJobs.ask!, 'dismiss');
    expect(sync.syncAnswer).toHaveBeenCalledTimes(2);
    publish({ ...snapshot, ask: null, answer_done: {
      question: first.ask.question, submission: first.submission, result: 'refused_stale',
    } });
    expect(askJobs.displayAsk).toBe(second.ask);
    expect(askJobs.pending).toBe(second);
    publish({ ...snapshot, ask: null, answer_done: {
      question: second.ask.question + 1, submission: second.submission, result: 'accepted',
    } });
    expect(askJobs.pending).toBe(second);
    publish({ ...snapshot, ask: null, answer_done: {
      question: second.ask.question, submission: second.submission, result: 'accepted',
    } });
    expect(askJobs.pending).toBeNull();
    expect(askJobs.feedback?.key).toBe('sync.missing.uploaded');
  });

  it.each(['project', 'account', 'worker'] as const)('retires a pending answer on %s change', async (context) => {
    const snapshot = fixture('ask-missing-named');
    publish(snapshot);
    await askJobs.send(askJobs.ask!, 'reupload');
    const pending = askJobs.pending!;
    if (context === 'project') project.session++;
    else if (context === 'account') syncStatus.accountEpoch++;
    else publish({ ...snapshot, worker_session: snapshot.worker_session + 1 });
    flushSync();
    expect(askJobs.pending).toBeNull();
    if (context === 'project') expect(askJobs.ask).toBeNull();
    publish({ ...snapshot, answer_done: {
      question: pending.ask.question, submission: pending.submission, result: 'accepted',
    } });
    expect(askJobs.feedback).toBeNull();
  });
});
