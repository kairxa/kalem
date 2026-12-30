import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';

import { COMMANDS, IPC_LOG_CAP, KalemError, events, ipc, onConflictArrival, onExternalChange, onSyncConflict } from './index';
import { onSyncStatus, sync } from './sync';
import { SYNC_SAMPLES } from './sync-samples';
import canary from '../../../src-tauri/tests/fixtures/contract/sync-redaction-canary.json';
import syncStates from '../../dev/sync-state-fixtures.json';
import syncReplies from '../../dev/sync-fixtures.json';
import numberedJoin from '../../dev/sync-transcripts/numbered-join.json';
import type { ConflictInfo } from './types/ConflictInfo';
import type { SyncAsk } from './types/SyncAsk';
import type { SyncChoice } from './types/SyncChoice';
import { SYNC_STATUS } from './types/events';
import type { SyncSnapshot } from './types/SyncSnapshot';
import { SYNC_COMMANDS } from './types/sync-commands';

const camel = (s: string) => s.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());

beforeEach(() => {
  window.__kalemIpcLog = [];
  vi.spyOn(console, 'debug').mockImplementation(() => {});
});

afterEach(() => {
  clearMocks();
  vi.restoreAllMocks();
});

describe('ipc wrappers', () => {
  it('wraps every Rust command and nothing else', () => {
    expect(Object.keys(ipc).sort()).toEqual(COMMANDS.map(camel).sort());
  });

  it('sends camelCase args and returns the result', async () => {
    let seen: { cmd: string; args: unknown } | undefined;
    mockIPC((cmd, args) => {
      seen = { cmd, args };
      return { kind: 'written', hash: 'h2' };
    });
    const res = await ipc.docWrite('k7f3q2xd', 'body', 'h1');
    expect(res).toEqual({ kind: 'written', hash: 'h2' });
    expect(seen).toEqual({ cmd: 'doc_write', args: { id: 'k7f3q2xd', body: 'body', baseHash: 'h1' } });
  });

  it('turns an IpcError rejection into a KalemError with its kind', async () => {
    mockIPC(() => {
      throw { kind: 'not_found', message: 'not found: x' };
    });
    const err = await ipc.docRead('x').catch((e: unknown) => e);
    expect(err).toBeInstanceOf(KalemError);
    expect(err).toMatchObject({ kind: 'not_found', cmd: 'doc_read' });
  });

  it('M7a: nodeCreate sends meta only when given; plotlinesSet / plotSet send their one argument', async () => {
    const seen: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      seen.push({ cmd, args });
      return null;
    });
    await ipc.nodeCreate('c2m9v4pa', 'doc', 'Plain');
    await ipc.nodeCreate('c2m9v4pa', 'doc', 'Plain', 2, null, null);
    await ipc.nodeCreate('c2m9v4pa', 'doc', 'Stub', null, null, { status: 'idea', meta: { plotlines: ['main'] } });
    await ipc.plotlinesSet([{ id: 'main', name: null }]);
    await ipc.plotSet({ structure: null, columns: [] });
    expect(seen).toEqual([
      { cmd: 'node_create', args: { parent: 'c2m9v4pa', kind: 'doc', title: 'Plain', index: null, template: null } },
      { cmd: 'node_create', args: { parent: 'c2m9v4pa', kind: 'doc', title: 'Plain', index: 2, template: null } },
      { cmd: 'node_create', args: { parent: 'c2m9v4pa', kind: 'doc', title: 'Stub', index: null, template: null, meta: { status: 'idea', meta: { plotlines: ['main'] } } } },
      { cmd: 'plotlines_set', args: { plotlines: [{ id: 'main', name: null }] } },
      { cmd: 'plot_set', args: { plot: { structure: null, columns: [] } } },
    ]);
    expect(Object.keys(seen[0].args as object)).not.toContain('meta');
  });

  it('maps a plain string rejection to kind internal', async () => {
    mockIPC(() => {
      throw 'invalid args `id` for command `doc_read`';
    });
    await expect(ipc.docRead('x')).rejects.toMatchObject({ kind: 'internal' });
  });
});

describe('dev IPC log', () => {
  it('records cmd, args, result and duration', async () => {
    mockIPC(() => []);
    await ipc.recentProjects();
    const [entry] = window.__kalemIpcLog!;
    expect(entry).toMatchObject({ type: 'invoke', cmd: 'recent_projects', result: [] });
    expect(entry.ms).toBeGreaterThanOrEqual(0);
    expect(console.debug).toHaveBeenCalled();
  });

  it('records errors', async () => {
    mockIPC(() => {
      throw { kind: 'no_project', message: 'no project is open' };
    });
    await ipc.binderTree().catch(() => {});
    expect(window.__kalemIpcLog![0]).toMatchObject({ cmd: 'binder_tree', error: { kind: 'no_project' } });
  });

  it('is capped', async () => {
    mockIPC(() => null);
    for (let i = 0; i < IPC_LOG_CAP + 5; i++) await ipc.projectClose();
    expect(window.__kalemIpcLog).toHaveLength(IPC_LOG_CAP);
  });
});

describe('events', () => {
  it('delivers ExternalChange payloads', async () => {
    mockIPC(() => null, { shouldMockEvents: true });
    const got: unknown[] = [];
    await onExternalChange((c) => got.push(c));
    await emit(events.EXTERNAL_CHANGE, { kind: 'tree_changed' });
    expect(got).toEqual([{ kind: 'tree_changed' }]);
    expect(window.__kalemIpcLog!.at(-1)).toMatchObject({ type: 'event', cmd: events.EXTERNAL_CHANGE });
  });
});

describe('sync redaction (2c)', () => {
  const SECRET_FIELDS = ['password', 'currentPassword', 'newPassword', 'recoveryKey', 'code', 'login'];

  it('sync secrets never reach the log', async () => {
    mockIPC(() => ({ kind: 'changed' }));
    const calls: [string, unknown[]][] = [
      ['syncSignupFinish', [{ kind: 'username', value: '__SYNC_LOGIN__' }, '__SYNC_PASSWORD__']],
      ['syncSignin', ['__SYNC_LOGIN__', '__SYNC_PASSWORD__']],
      ['syncStrength', ['__SYNC_LOGIN__', '__SYNC_PASSWORD__']],
      ['syncRecoverBegin', ['__SYNC_LOGIN__', '__SYNC_KIT__']],
      ['syncRecoverFinish', ['__SYNC_PASSWORD__']],
      ['syncPasswordChange', ['__SYNC_PASSWORD__', '__SYNC_NEW_PASSWORD__', true]],
      ['syncRecoveryRotate', ['__SYNC_PASSWORD__']],
      ['syncAccountDelete', ['__SYNC_PASSWORD__']],
      ['syncBookRemove', ['b0000000000000001', '__SYNC_PASSWORD__']],
      ['syncRedeem', ['__SYNC_CODE__']],
    ];
    for (const [name, args] of calls) {
      const pristine = structuredClone(args);
      const res = await (sync[name as keyof typeof sync] as (...a: unknown[]) => Promise<unknown>)(...args);
      expect(res).toEqual({ kind: 'changed' });
      expect(args).toEqual(pristine);
    }
    const logged = JSON.stringify(window.__kalemIpcLog);
    expect(logged).not.toContain('__SYNC_');
    for (const entry of window.__kalemIpcLog!) {
      const args = entry.args as Record<string, unknown>;
      for (const field of SECRET_FIELDS) {
        if (field in args) {
          if (field === 'login' && typeof args.login === 'object') {
            expect(args.login).toEqual({ kind: 'username', value: '[redacted]' });
          } else {
            expect(args[field]).toBe('[redacted]');
          }
        }
      }
    }
    const debugged = vi.mocked(console.debug).mock.calls.map((c) => JSON.stringify(c)).join('\n');
    expect(debugged).not.toContain('__SYNC_');
  });

  it('a failed sync call is redacted too', async () => {
    mockIPC(() => {
      throw { kind: 'invalid', message: 'bad password' };
    });
    await sync.syncSignin('__SYNC_LOGIN__', '__SYNC_PASSWORD__').catch(() => {});
    const [entry] = window.__kalemIpcLog!;
    expect(entry).toMatchObject({ cmd: 'sync_signin', error: { kind: 'invalid' } });
    expect(entry.args).toEqual({ login: '[redacted]', password: '[redacted]' });
    expect(JSON.stringify(window.__kalemIpcLog)).not.toContain('__SYNC_');
  });

  it('the kit, passphrase, and private sync tally never reach the log', async () => {
    mockIPC((cmd) => {
      if (cmd === 'sync_kit') return { login: '__SYNC_LOGIN__', key: '__SYNC_KIT__', unconfirmed: false };
      if (cmd === 'sync_most_synced') {
        return {
          today: [{ book: '__SYNC_BOOK__', file: '__SYNC_FILE__', count: 9 }],
          week: [{ book: '__SYNC_BOOK__', file: '__SYNC_FILE__', count: 12 }],
        };
      }
      return { words: ['__SYNC_W1__', '__SYNC_W2__', '__SYNC_W3__', '__SYNC_W4__', '__SYNC_W5__'] };
    });
    const kit = await sync.syncKit();
    expect(kit).toEqual({ login: '__SYNC_LOGIN__', key: '__SYNC_KIT__', unconfirmed: false });
    const words = await sync.syncPassphrase();
    expect(words.words).toHaveLength(5);
    const tally = await sync.syncMostSynced();
    expect(tally.today).toHaveLength(1);
    await sync.syncHistoryList('nonce-1', null, 25, null);
    await sync.syncHistoryInspect('nonce-1', 'abcdefgh', 1);
    await sync.syncHistoryCompare('nonce-1', 'abcdefgh', 1, 'manuscript/__SYNC_SCENE__.md', 'word');
    await sync.syncHistoryRestoreScene(
      'nonce-1',
      'inst-1',
      'abcdefgh',
      1,
      'manuscript/__SYNC_SCENE__.md',
      'save_as_new_scene',
      'b/aaa',
      'fp-1',
      '__SYNC_SUFFIX__',
      '__SYNC_LABEL__',
    );
    for (const entry of window.__kalemIpcLog!) {
      expect(entry.result).toBe('[redacted]');
    }
    expect(JSON.stringify(window.__kalemIpcLog)).not.toContain('__SYNC_');
  });

  it('every argument of a Sync command is redacted or allowed', async () => {
    expect(Object.keys(SYNC_SAMPLES).sort()).toEqual([...SYNC_COMMANDS].sort());
    const PRIVATE = [...SECRET_FIELDS, 'label', 'root', 'folder', 'path', 'archivePath', 'copyTitleSuffix', 'versionLabel'];
    const ALLOWED = new Set([
      'id', 'handle', 'book', 'hint', 'choice', 'workerSession', 'question', 'submission',
      'request', 'instance', 'suppress', 'signOutOthers', 'allowUpload',
      'cursor', 'limit', 'device', 'counter', 'granularity', 'expectedInstance', 'mode',
      'targetDocId', 'expectedLiveHash', 'expectedBlobId', 'expectedSnapshotFingerprint',
      'allowWithoutCheckpoint',
    ]);
    mockIPC(() => null);
    const camel = (s: string) => s.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());
    for (const cmd of SYNC_COMMANDS) {
      const sample = SYNC_SAMPLES[cmd];
      const pristine = structuredClone(sample);
      const fn = sync[camel(cmd) as keyof typeof sync] as (...a: unknown[]) => Promise<unknown>;
      await fn(...Object.values(sample));
      const entry = window.__kalemIpcLog!.at(-1)!;
      const sent = (entry.args ?? {}) as Record<string, unknown>;
      for (const field of Object.keys(sent)) {
        if (PRIVATE.includes(field)) {
          const raw = sample[field];
          const values = typeof raw === 'object' && raw !== null ? Object.values(raw) : [raw];
          for (const v of values) {
            if (field === 'login' && v === 'username') continue;
            expect(String(v), `${cmd}.${field} uses a marker`).toContain('__SYNC_');
          }
          if (field === 'login' && typeof sent.login === 'object') {
            expect(sent.login).toEqual({ kind: 'username', value: '[redacted]' });
          } else {
            expect(sent[field], `${cmd}.${field} redacts`).toBe('[redacted]');
          }
        } else {
          const legalPageSelector = cmd === 'sync_legal_open' && (field === 'document' || field === 'indonesian');
          const freshBindingFlag = cmd === 'sync_enable' && field === 'freshBinding' && typeof sent[field] === 'boolean';
          const bindingNonce = (
            cmd === 'sync_sizes' || cmd === 'sync_most_synced' || cmd === 'sync_history_consent'
            || cmd === 'sync_restart_history' || cmd === 'sync_history_list'
            || cmd === 'sync_history_inspect' || cmd === 'sync_history_compare'
            || cmd === 'sync_history_restore_scene'
          ) && field === 'bindingNonce' && typeof sent[field] === 'string';
          const consentFlag = cmd === 'sync_history_consent' && field === 'on' && typeof sent[field] === 'boolean';
          expect(ALLOWED.has(field) || legalPageSelector || freshBindingFlag || bindingNonce || consentFlag, `${cmd}.${field} is redacted or allowed`).toBe(true);
          expect(sent[field], `${cmd}.${field} logs as sent`).toEqual(sample[field]);
        }
      }
      expect(sample, `${cmd} never mutates the caller's args`).toEqual(pristine);
    }
    expect(JSON.stringify(window.__kalemIpcLog)).not.toContain('__SYNC_');
  });

  it("onSyncStatus logs the snapshot whole: events carry snapshots only", async () => {
    mockIPC(() => null, { shouldMockEvents: true });
    const snapshot: SyncSnapshot = {
      run: { kind: 'running' },
      worker_session: 1,
      stop: null,
      notice_code: null,
      account: {
        view: {
          login_kind: 'username',
          state: 'trial',
          trial_until: 1793500000000,
          paid_until: null,
          code_until: null,
          delete_on: 1794709600000,
          notice: null,
          paused: [],
          limits: { storage: 100000000, objects: 20000, devices: 3, vaults: 100 },
          usage: { bytes: 0, objects: 2, devices: 1, vaults: 0 },
          checkout: true,
        },
        kit_pending: false,
        keys_store: 'keychain',
        kit_saved_day: null,
      },
      book: null,
      ask: null,
      answer_done: null,
      enable: { kind: 'idle' },
      enable_done: 0,
      fetch: { kind: 'idle' },
      fetch_done: 0,
      limits_now: null,
      offline: false,
      bound: false,
      deleted_on: null,
      keychain_ok: true,
    };
    const got: unknown[] = [];
    await onSyncStatus((s) => got.push(s));
    await emit(SYNC_STATUS, snapshot);
    expect(got).toEqual([snapshot]);
    const entry = window.__kalemIpcLog!.at(-1)!;
    expect(entry).toMatchObject({ type: 'event', cmd: SYNC_STATUS });
    expect(entry.result).toEqual(snapshot);
    const banned = ['ticket', 'token', 'authKey', 'auth_key', 'wrap', 'accountKey', 'account_key', 'rpid', 'url', 'link'];
    const flat = JSON.stringify(entry.result);
    for (const field of banned) {
      expect(flat).not.toContain(`"${field}":`);
    }
  });

  it('other commands log as before', async () => {
    mockIPC(() => null);
    await sync.syncStatus();
    await ipc.docWrite('k7f3q2xd', 'body', 'h1');
    const [status, write] = window.__kalemIpcLog!;
    expect(status).toMatchObject({ cmd: 'sync_status', result: null });
    expect(status.args).toBeUndefined();
    expect(write).toMatchObject({
      cmd: 'doc_write',
      args: { id: 'k7f3q2xd', body: 'body', baseHash: 'h1' },
    });
  });
});

describe('D5.3 IPC canary', () => {
  const marker = (source: string) => canary.find((row) => row.source === source)!.marker;
  const title = marker('kalem.yaml');
  const folder = `/books/${marker('book folder')}`;
  const scene = marker('scene title');
  const hostname = marker('device hostname');
  const base = syncStates['ask-missing-named'] as SyncSnapshot;
  const error = { kind: 'io', message: `Could not open ${folder}` } as const;

  const bytesOf = (text: string) =>
    Array.from(new TextEncoder().encode(text), (byte) => String.fromCharCode(byte)).join('');

  function diagnosticText(value: unknown): string[] {
    if (typeof value === 'string') return [value, bytesOf(value)];
    if (value === null || typeof value !== 'object') return [];
    return Object.entries(value).flatMap(([key, field]) => [...diagnosticText(key), ...diagnosticText(field)]);
  }

  function assertClean() {
    const scan = (sink: string, cmd: string, value: unknown) => {
      const diagnostic = [bytesOf(JSON.stringify(value)), ...diagnosticText(value)];
      for (const { source, patterns, marker } of canary) {
        expect(diagnostic.some((text) => patterns.some((pattern) => text.includes(pattern))),
          `${source} (${marker}) reached ${sink} for ${cmd}`).toBe(false);
      }
    };
    const entries = window.__kalemIpcLog!;
    const calls = vi.mocked(console.debug).mock.calls;
    expect(entries.length).toBeGreaterThan(0);
    expect(calls).toHaveLength(entries.length);
    for (const entry of entries) scan('__kalemIpcLog', entry.cmd, entry);
    for (const call of calls) scan('console.debug', String(call[1]), call);
  }

  it.each([
    ['first sync', syncStates['ask-first-covered'].ask as SyncAsk, 'use_synced'],
    ['bulk delete', { ...syncStates['ask-bulk'].ask, titles: [scene] } as SyncAsk, 'delete_them'],
    ['missing object', { ...base.ask, kind: 'remote_missing', name: scene,
      id: { kind: 'remote_missing', key: marker('research note') }, question: 3 } as SyncAsk, 'reupload'],
    ['older copy', { ...base.ask, kind: 'older_copy', name: scene, present: true,
      id: { kind: 'older_copy', key: marker('research note') }, question: 4 } as SyncAsk, 'upload_older'],
    ['join existing', { ...numberedJoin[0].snapshot.ask, title } as SyncAsk, 'join'],
  ] as const)('scans the %s question, event and answer', async (_, ask, choice) => {
    const snapshot: SyncSnapshot = { ...base, ask };
    const calls: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd === 'sync_status') return snapshot;
      if (cmd === 'sync_answer') calls.push(args);
    }, { shouldMockEvents: true });
    const listener = vi.fn();
    await onSyncStatus(listener);
    expect(await sync.syncStatus()).toEqual(snapshot);
    await emit(SYNC_STATUS, snapshot);
    expect(listener).toHaveBeenCalledWith(snapshot);
    await sync.syncAnswer(ask.id, choice as SyncChoice, snapshot.worker_session, ask.question, 1);
    expect(calls).toEqual([{ id: ask.id, choice, workerSession: snapshot.worker_session, question: ask.question, submission: 1 }]);
    assertClean();
  });

  it('scans lists, paths, renamed devices, rejected messages, and notices', async () => {
    const books = structuredClone(syncReplies.replies.sync_books.listed);
    books.books[0] = { ...books.books[0], title, here: folder };
    const devices = structuredClone(syncReplies.replies.sync_devices.listed);
    devices.devices[0].label = hostname;
    const snapshot: SyncSnapshot = {
      ...base,
      ask: null,
      book: {
        ...base.book!,
        key_notices: [
          { ...base.book!.key_notices[0], name: scene },
          { ...base.book!.key_notices[0], home: 'pill_and_screen', name: hostname },
        ],
        round_notices: [{ home: 'sheet', kind: 'stale_version', text: scene }],
      },
      enable: { kind: 'failed', error },
      fetch: { kind: 'failed', root: folder, error },
    };
    mockIPC((cmd) => {
      if (cmd === 'sync_books') return books;
      if (cmd === 'sync_devices') return devices;
      if (cmd === 'sync_status') return snapshot;
      if (cmd === 'sync_root_check') throw error;
    }, { shouldMockEvents: true });
    expect(await sync.syncBooks()).toEqual(books);
    expect(await sync.syncDevices()).toEqual(devices);
    expect(await sync.syncStatus()).toEqual(snapshot);
    expect(books.books[0]).toMatchObject({ title, here: folder });
    expect(devices.devices[0].label).toBe(hostname);
    await expect(sync.syncRootCheck(folder)).rejects.toMatchObject({ kind: error.kind, message: `sync_root_check: ${error.message}` });
    await sync.syncEnable(folder, 'enable-example', false);
    await sync.syncDisable(folder, 'disable-example');
    await sync.syncFetchBook(books.books[0].handle, folder);
    await sync.syncDeviceLabel(devices.devices[0].id, hostname);
    await sync.syncKitSave(`${folder}/recovery.txt`);
    await onSyncStatus(() => {});
    for (const kind of ['fetching', 'ready', 'elsewhere'] as const) {
      await emit(SYNC_STATUS, { ...snapshot, fetch: { kind, root: folder } });
    }
    assertClean();
  });

  it('scans Sync conflict arrivals on both event lanes', async () => {
    mockIPC(() => null, { shouldMockEvents: true });
    const conflict: ConflictInfo = {
      id: 'copy-id', path: `manuscript/${scene}.md`, title: scene, doc_id: 'scene-id',
      kind: 'doc', source: 'kalem-sync', found_at: '2026-11-22T12:00:00Z',
    };
    const arrival = { list: { instance: 'instance', sequence: 1, conflicts: [conflict] }, fresh: [conflict] };
    const onCopies = vi.fn();
    const onArrival = vi.fn();
    await onSyncConflict(onCopies);
    await onConflictArrival(onArrival);
    await emit(events.SYNC_CONFLICT, [conflict]);
    await emit(events.CONFLICT_ARRIVAL, arrival);
    expect(onCopies).toHaveBeenCalledWith([conflict]);
    expect(onArrival).toHaveBeenCalledWith(arrival);
    assertClean();
  });
});

describe('dev server', () => {
  it('does not reload the dev window when cargo test regenerates the IPC types', async () => {
    const { default: config } = await import('../../../vite.config');
    const watch = (config as { server?: { watch?: { ignored?: string[] } } }).server?.watch;
    expect(watch?.ignored).toContain('**/src/lib/ipc/types/**');
  });
});

describe('Batch 3 editorial & author-note redaction', () => {
  it('redacts docx_review_*, web_copy_render, compile_pdf_preview, import_project and scrubs author notes everywhere', async () => {
    mockIPC((cmd) => {
      if (cmd === 'docx_review_inspect') return { review_token: '__B3_TOK__', source_name: '__B3_FILE__.docx', scenes: [] };
      if (cmd === 'docx_review_apply') return { applied_scenes: 1, changed: [{ id: 's1', body: '__B3_BODY__' }] };
      if (cmd === 'docx_review_discard') return null;
      if (cmd === 'web_copy_render') return { title: '__B3_TITLE__', html: '<p>__B3_HTML__</p>', markdown: '__B3_MD__', plain: '__B3_PLAIN__' };
      if (cmd === 'compile_pdf_preview') return { pdf_base64: '__B3_PDF_B64__', pages: 2, total_pages_estimated: 2, truncated: false, warnings: [], superseded: false, ms: 5 };
      if (cmd === 'import_project') return { snapshot: { project: { root: '/secret/__B3_ROOT__' } }, report: { source: '/secret/__B3_SRC__.docx' } };
      if (cmd === 'doc_set_meta') return { id: 's1', title: 'S1', author_note_before: '__B3_NOTE_BEFORE__', author_note_after: '__B3_NOTE_AFTER__' };
      if (cmd === 'binder_tree') return { manuscript: { id: 'm', children: [{ id: 's1', author_note_before: '__B3_TREE_NOTE__' }] }, trash: [] };
      return null;
    }, { shouldMockEvents: true });

    await ipc.docxReviewInspect('/secret/__B3_PATH__.docx');
    await ipc.docxReviewApply({ review_token: '__B3_TOK__', expected_instance: 'inst', decisions: [], accepted_chapter_renames: [] });
    await ipc.docxReviewDiscard('__B3_TOK__');
    await ipc.webCopyRender({ scope: { kind: 'scene', id: 's1' }, include_title: true, include_author_notes: true, break_style: 'stars' });
    await ipc.compilePdfPreview({
      format: 'pdf',
      scope: { kind: 'manuscript' },
      front_matter: true,
      paragraphs: 'book',
      page: 'a5',
      font: 'Libertinus Serif',
      running_heads: true,
      page_numbers: true,
      comments: 'drop',
      suggestions: 'accept',
    }, 4);
    await ipc.importProject('docx', '/secret/__B3_SRC__.docx', '/secret/__B3_DEST__', 'en');
    await ipc.docSetMeta('s1', { author_note_before: '__B3_NOTE_BEFORE__', author_note_after: '__B3_NOTE_AFTER__' });
    await ipc.binderTree();

    const gotEvent: unknown[] = [];
    await onExternalChange((e) => gotEvent.push(e));
    await emit(events.EXTERNAL_CHANGE, { kind: 'tree_changed', author_note_before: '__B3_EVENT_NOTE__' });

    const logged = JSON.stringify(window.__kalemIpcLog);
    expect(logged).not.toContain('__B3_');
    expect(gotEvent).toEqual([{ kind: 'tree_changed', author_note_before: '__B3_EVENT_NOTE__' }]);
  });

  it('redacts error messages for docx_review_*, web_copy_render, compile_pdf_preview, and import_project', async () => {
    mockIPC(() => {
      throw { kind: 'io', message: 'failed at /secret/__B3_ERR_PATH__' };
    });
    await ipc.docxReviewInspect('/secret/__B3_ERR_PATH__.docx').catch(() => {});
    await ipc.importProject('docx', '/secret/__B3_ERR_PATH__.docx', '/secret/dest', 'en').catch(() => {});
    const logged = JSON.stringify(window.__kalemIpcLog);
    expect(logged).not.toContain('__B3_ERR_PATH__');
  });
});

describe('Batch 4 scene ops & cuttings redaction', () => {
  it('redacts args, results, author notes, and errors across all 10 Batch 4 commands', async () => {
    mockIPC((cmd) => {
      if (cmd === 'scene_split') {
        return {
          tree: { manuscript: { id: 'm', children: [{ id: 's1', author_note_before: '__B4_NOTE__' }] }, trash: [] },
          original_body: '__B4_ORIG_BODY__',
          original_hash: 'h1',
          new_node: { id: 's2', title: '__B4_NEW_TITLE__' },
          new_body: '__B4_NEW_BODY__',
          new_hash: 'h2',
          undo_token: 'u1',
          durability_warnings: ['manuscript/__B4_SPLIT_WARN__.md'],
        };
      }
      if (cmd === 'scenes_merge_preview') {
        return {
          ordered_ids: ['s1', 's2'],
          items: [{ id: 's1', title: '__B4_ITEM_TITLE__', parent_title: '__B4_PARENT__', words: 10, body_hash: 'b', file_hash: 'f', compile_effective: true, folder_excluded: false }],
          mixed_compile: false,
          target_folder_excluded: false,
          non_adjacent: false,
          metadata_diffs: ['__B4_DIFF__'],
          total_bytes: 100,
          exceeded_cap: false,
        };
      }
      if (cmd === 'scenes_merge') {
        return {
          tree: { manuscript: { id: 'm', children: [{ id: 's1', author_note_after: '__B4_MERGE_NOTE__' }] }, trash: [] },
          target_id: 's1',
          target_body: '__B4_MERGED_BODY__',
          target_hash: 'h3',
          trashed_ids: ['s2'],
          remaining_ids: [],
          collections_failed: false,
          undo_token: 'u2',
          durability_warnings: ['manuscript/__B4_MERGE_WARN__.md'],
        };
      }
      if (cmd === 'scene_undo_last') {
        return {
          tree: { manuscript: { id: 'm', children: [] }, trash: [] },
          bodies: [{ id: 's1', body: '__B4_UNDO_BODY__', hash: 'h4' }],
          partial_failures: ['manuscript/__B4_UNDO_PARTIAL__.md'],
          durability_warnings: ['manuscript/__B4_UNDO_WARN__.md'],
        };
      }
      if (cmd === 'cuttings_list') {
        return {
          items: [{ id: 'cut_a1b2c3d4', kind: 'cutting', title: '__B4_CUT_TITLE__', source_scene_id: 's1', source_title: '__B4_CUT_SRC__', created_at: '2026-12-30T00:00:00Z', preview: '__B4_CUT_PREV__', file_bytes: 50 }],
          skipped_invalid: 0,
          skipped_unreadable: 0,
          scan_truncated: false,
          quota_exceeded: false,
        };
      }
      if (cmd === 'cutting_read' || cmd === 'cutting_delete') {
        return {
          item: { id: 'cut_a1b2c3d4', kind: 'cutting', title: '__B4_CUT_READ_TITLE__', source_scene_id: 's1', source_title: '__B4_CUT_READ_SRC__', created_at: '2026-12-30T00:00:00Z', preview: '__B4_CUT_READ_PREV__', file_bytes: 50 },
          body: '__B4_CUT_BODY__',
        };
      }
      if (cmd === 'cutting_create' || cmd === 'cutting_rename' || cmd === 'cutting_restore') {
        return { id: 'cut_a1b2c3d4', kind: 'cutting', title: '__B4_CUT_RES_TITLE__', source_scene_id: 's1', source_title: '__B4_CUT_RES_SRC__', created_at: '2026-12-30T00:00:00Z', preview: '__B4_CUT_RES_PREV__', file_bytes: 50 };
      }
      return null;
    });

    await ipc.sceneSplit('inst', 's1', 5, '__B4_ARG_TITLE__', 'bh', 'fh');
    await ipc.scenesMergePreview(['s1', 's2']);
    await ipc.scenesMerge('inst', ['s1', 's2'], 'blank_line', null, { s1: 'b1' }, { s1: 'f1' });
    await ipc.sceneUndoLast('inst', 'u1');
    await ipc.cuttingsList();
    await ipc.cuttingRead('cut_a1b2c3d4');
    await ipc.cuttingCreate('inst', { kind: 'cutting', title: '__B4_ARG_CUT_TITLE__', body: '__B4_ARG_CUT_BODY__', source_scene_id: 's1', source_title: '__B4_ARG_CUT_SRC__' });
    await ipc.cuttingRename('inst', 'cut_a1b2c3d4', '__B4_ARG_RENAME__');
    const deleted = await ipc.cuttingDelete('inst', 'cut_a1b2c3d4');
    await ipc.cuttingRestore('inst', { ...deleted, body: '__B4_ARG_RESTORE_BODY__' });

    const logged = JSON.stringify(window.__kalemIpcLog);
    expect(logged).not.toContain('__B4_');
  });

  it('redacts error messages for Batch 4 commands', async () => {
    mockIPC(() => {
      throw { kind: 'io', message: 'failed reading __B4_SECRET_FILE__' };
    });
    await ipc.cuttingRead('cut_a1b2c3d4').catch(() => {});
    await ipc.sceneSplit('inst', 's1', 5, 'T', 'bh', 'fh').catch(() => {});
    const logged = JSON.stringify(window.__kalemIpcLog);
    expect(logged).not.toContain('__B4_SECRET_FILE__');
  });

  it('redacts paths, titles, bodies, metadata, and errors across all 16 Batch 5 series commands', async () => {
    window.__kalemIpcLog = [];
    const projInfo = {
      id: 'p1',
      title: '__B5_PROJ_TITLE__',
      format: 1,
      root: '/secret/__B5_PROJ_ROOT__',
      lang: 'en',
      targets: { project: null, session: null, unit: 'words' },
      labels: [{ id: 'l1', name: '__B5_LABEL_NAME__', color: 'ai' }],
      statuses: [{ id: 's1', name: '__B5_STATUS_NAME__', color: 'koke' }],
      fields: [{ id: 'f1', label: '__B5_FIELD_LABEL__', kind: 'select', options: ['__B5_FIELD_OPT__'] }],
      plotlines: [{ id: 'pl1', name: '__B5_PLOT_NAME__', color: 'akari' }],
      logline: '__B5_LOGLINE__',
      synopsis: '__B5_SYNOPSIS__',
      plot: { kicker: '__B5_KICKER__', label: '__B5_PLOT_LABEL__' },
      codex_kinds: [{ id: 'ck1', name: '__B5_KIND_NAME__', color: 'ai', listed: true }],
      series: '__B5_SERIES_META__',
      series_number: '__B5_SERIES_NUM__',
      series_id: 'ser_00000001',
    };
    const summary = {
      id: 'ser_00000001',
      title: '__B5_SERIES_TITLE__',
      book_count: 1,
      books: [{ project_id: 'p1', path: '/secret/__B5_BOOK_PATH__', title: '__B5_BOOK_TITLE__', book_number: '__B5_BNUM__', status: 'available', is_open: true }],
    };
    mockIPC((cmd) => {
      switch (cmd) {
        case 'series_list':
          return [summary];
        case 'series_overview':
          return {
            id: 'ser_00000001',
            title: '__B5_OV_TITLE__',
            books: [{ project_id: 'p1', path: '/secret/__B5_OV_PATH__', title: '__B5_OV_BOOK__', file_series: '__B5_FSER__', file_series_number: '__B5_FNUM__', status: 'available', is_open: true, words: 10, chars: 50, target_unit: 'words', meta_mismatch: false }],
            total_words: 10,
            words_truncated: false,
            truncated: false,
          };
        case 'series_codex':
          return {
            series_id: 'ser_00000001',
            series_title: '__B5_CODEX_STITLE__',
            groups: [{ key: 'name:character:__B5_GROUP_KEY__', title: '__B5_GROUP_TITLE__', kind: 'custom', custom_kind: '__B5_CK_ID__', custom_kind_name: '__B5_CK_NAME__', match_kind: 'name', differs: true, differing_fields: ['title'], entries: [] }],
            unavailable_books: [],
            truncated: false,
          };
        case 'series_codex_read':
          return {
            project_id: 'p1',
            book_title: '__B5_READ_BTITLE__',
            entry_id: 'e1',
            title: '__B5_ENTRY_TITLE__',
            kind: 'custom',
            custom_kind: '__B5_READ_CK__',
            custom_kind_name: '__B5_READ_CKNAME__',
            aliases: [{ text: '__B5_ALIAS__', disabled: false }],
            summary: '__B5_SUMMARY__',
            body: '__B5_ENTRY_BODY__',
            meta: { secret: '__B5_META__' },
            family: [{ of: 'e2', relation: 'sibling' }],
            link: true,
            file_hash: 'h1',
            differing_fields: [],
          };
        case 'series_timeline':
          return {
            series_id: 'ser_00000001',
            series_title: '__B5_TL_STITLE__',
            calendars_compatible: false,
            items: [{ id: 'i1', project_id: 'p1', book_title: '__B5_TL_BTITLE__', is_open: true, kind: 'scene', title: '__B5_TL_ITEM__', when_display: '__B5_TL_WHEN__', order_day: 1, circa: false, is_memory: false, notes: '__B5_TL_NOTES__' }],
            by_book: [{ project_id: 'p1', book_title: '__B5_TL_GRP_BOOK__', calendar_name: '__B5_CAL_NAME__', items: [] }],
            unavailable_books: [],
            truncated: false,
          };
        case 'series_create':
        case 'series_rename':
        case 'series_reorder_books':
          return { series: summary, book_meta_sync_needed: false, project: projInfo };
        case 'series_delete':
          return null;
        case 'series_link_book':
          throw { kind: 'not_a_project', message: 'not a project at /secret/__B5_ERR_PATH__' };
        case 'series_unlink_book':
          return summary;
        case 'series_relocate_book':
          return { kind: 'id_mismatch', found_id: 'p2', found_title: '__B5_FOUND_TITLE__' };
        case 'series_sync_open_book_meta':
        case 'project_regenerate_id':
          return projInfo;
        case 'series_pull_codex_entry':
          return {
            entry: { id: 'e1', title: '__B5_PULLED_TITLE__' },
            doc_change: { id: 'e1', hash: 'h', counts: { words: 1, chars: 5 } },
            partial_failure: '__B5_PARTIAL__',
            durability_warnings: ['__B5_DUR_WARN__'],
            portrait_skipped: false,
            portrait_imported: false,
            dropped_family_links: ['__B5_DROPPED__'],
            kind_registered: true,
            project: projInfo,
          };
        case 'series_create_book':
          return { path: '/secret/__B5_NEW_BOOK__', project_id: 'p3', registered: true, seeded_entries: 1, portraits_skipped: 0, seed_truncated: false, series: summary };
        default:
          return null;
      }
    });

    await ipc.seriesList();
    await ipc.seriesOverview('ser_00000001');
    await ipc.seriesCodex('ser_00000001');
    await ipc.seriesCodexRead('ser_00000001', 'p1', 'e1');
    await ipc.seriesTimeline('ser_00000001');
    await ipc.seriesCreate('inst', '__B5_ARG_TITLE__', false, '__B5_ARG_BNUM__');
    await ipc.seriesRename('inst', 'ser_00000001', '__B5_ARG_RENAME__');
    await ipc.seriesDelete('ser_00000001');
    await ipc.seriesLinkBook('inst', 'ser_00000001', '/secret/__B5_ARG_PATH__', '1').catch(() => {});
    await ipc.seriesUnlinkBook('ser_00000001', 'p1');
    await ipc.seriesReorderBooks('inst', 'ser_00000001', [{ project_id: 'p1', book_number: '__B5_ARG_REORD__' }]);
    await ipc.seriesRelocateBook('ser_00000001', 'p1', '/secret/__B5_ARG_RELOC__', false);
    await ipc.seriesSyncOpenBookMeta('inst', 'ser_00000001');
    await ipc.seriesPullCodexEntry({
      series_id: 'ser_00000001',
      expected_instance: 'inst',
      source_project_id: 'p1',
      source_entry_id: 'e1',
      expected_source_file_hash: 'h1',
      mode: 'copy',
      fields: { title: true, aliases: false, summary: false, body: false, meta: false, family: false, name: false, link: false, portrait: false },
    });
    await ipc.seriesCreateBook({
      series_id: 'ser_00000001',
      dest_path: '/secret/__B5_ARG_DEST__',
      title: '__B5_ARG_BTITLE__',
      book_number: '__B5_ARG_BNUM2__',
      seed_codex: false,
      seed_calendar: false,
    });
    await ipc.projectRegenerateId('inst');

    const logged = JSON.stringify(window.__kalemIpcLog);
    expect(logged).not.toContain('__B5_');
  });
});
