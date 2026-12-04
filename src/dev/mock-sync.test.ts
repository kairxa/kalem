import { describe, expect, it, vi } from 'vitest';

import answerTranscript from './sync-transcripts/numbered-join.json';
import vaultAnswerTranscript from './sync-transcripts/numbered-vault.json';
import { SYNC_STATUS } from '../lib/ipc/types/events';
import { SYNC_COMMANDS } from '../lib/ipc/types/sync-commands';
import type { SyncAccount } from '../lib/ipc/types/SyncAccount';
import type { SyncBilling } from '../lib/ipc/types/SyncBilling';
import type { SyncDevices } from '../lib/ipc/types/SyncDevices';
import type { SyncNotices } from '../lib/ipc/types/SyncNotices';
import type { SyncOpen } from '../lib/ipc/types/SyncOpen';
import type { SyncRedeem } from '../lib/ipc/types/SyncRedeem';
import type { SyncSignout } from '../lib/ipc/types/SyncSignout';
import type { SyncSizes } from '../lib/ipc/types/SyncSizes';
import type { SyncSnapshot } from '../lib/ipc/types/SyncSnapshot';
import {
  MOCK_CODES,
  MOCK_KIT_DAY,
  MOCK_LIMIT_LOGIN,
  MOCK_LIMIT_PASSWORD,
  MOCK_LOGIN,
  MOCK_PASSWORD,
  MOCK_REDEEM_PAID_UNTIL,
  MOCK_REDEEM_TRIAL_UNTIL,
  MOCK_T0,
  MOCK_TAKEN_LOGIN,
  MOCK_TRIAL_CODE,
  createSyncMock,
  takesNoticeId,
} from './mock-sync';
import fixtures from './sync-fixtures.json';
import stateFixtures from './sync-state-fixtures.json';
import { MockBackend, SAMPLE_ROOT } from './mock-backend';

const ON = { capabilities: { sync: true } };
const FRESH_LOGIN = 'cahaya-bulan';
const call =
  (m: ReturnType<typeof createSyncMock>) =>
  <T>(cmd: string, args: Record<string, unknown> = {}) =>
    m.handle(cmd, args) as Promise<T>;

describe('mock sync', () => {
  it('carries Books outcomes into the list and the Rust-shaped snapshot', async () => {
    const path = '/mock/books/open';
    const folder = '/mock/books/downloaded';
    const emit = vi.fn();
    const stageDownload = vi.fn(() => true);
    const m = createSyncMock(ON, { sync: {
      account: 'trial', syncRoot: 'nextcloud',
      books: [{ title: 'Lanterns', here: null, on: false, projectId: 'open-project' }],
    } }, { emit, findId: () => undefined, stageDownload, openBook: () => ({ root: path, title: 'Lanterns', id: 'open-project' }) });
    const c = call(m);
    expect(await c('sync_root_check', { root: path })).toEqual({ tool: 'nextcloud' });
    await expect(c('sync_root_check', { root: 'books/relative' })).rejects.toMatchObject({ kind: 'invalid' });
    expect(emit).not.toHaveBeenCalled();
    await c('sync_enable', { root: path });
    expect(emit).toHaveBeenCalledExactlyOnceWith(SYNC_STATUS, expect.objectContaining({
      worker_session: 1, enable_done: 1, enable: { kind: 'idle' },
    }));
    const discovered = await c<SyncSnapshot>('sync_status');
    expect(discovered).toMatchObject({ enable: { kind: 'idle' }, ask: { kind: 'join_existing' } });
    await c('sync_answer', { id: discovered.ask!.id, choice: 'cancel', workerSession: 1, question: 1, submission: 1 });
    expect(await c('sync_status')).toMatchObject({ ask: null, bound: false });
    m.enableOutcome({ kind: 'failed', error: 'io' });
    await c('sync_enable', { root: path });
    expect(await c('sync_status')).toMatchObject({ enable: { kind: 'failed', error: { kind: 'io' } } });
    const list = await c<{ books: { handle: string }[] }>('sync_books');
    const book = list.books[0]!.handle;
    m.fetchOutcome({ kind: 'elsewhere' });
    await c('sync_fetch_book', { book, folder });
    expect(await c('sync_status')).toMatchObject({ fetch: { kind: 'elsewhere', root: folder } });
    await c('sync_fetch_book', { book, folder });
    expect(stageDownload).toHaveBeenCalledExactlyOnceWith(folder, 'Lanterns', 'open-project');
    expect(await c('sync_status')).toMatchObject({ fetch: { kind: 'ready', root: folder } });
    expect(await c('sync_books')).toMatchObject({ books: [{ handle: book, here: folder, on: true }] });
    emit.mockClear();
    for (const enable_done of [3, 4]) {
      await c('sync_disable', { root: folder });
      expect(emit).toHaveBeenCalledExactlyOnceWith(SYNC_STATUS, expect.objectContaining({
        enable_done, enable: { kind: 'idle' }, fetch_done: 2,
      }));
      await c('sync_status');
      await c('sync_books');
      expect(emit).toHaveBeenCalledTimes(1);
      emit.mockClear();
    }
    m.respawn();
    expect(await c('sync_status')).toMatchObject({ worker_session: 2, enable_done: 0, fetch_done: 0 });
  });

  it.each(['ask-different-book', 'ask-different-book-reopened', 'ask-different-book-sealed'])(
    'uses enable and reopen for %s without making another copy on retry',
    async (name) => {
      const root = '/mock/books/open';
      const m = createSyncMock(ON, { sync: {
        account: 'trial',
        books: [{ title: 'Old book', here: root, on: true }],
      } }, { emit: vi.fn(), findId: () => undefined, openBook: () => ({ root, title: 'New book' }) });
      const c = call(m);
      m.push(name);
      for (const enable_done of [1, 2]) {
        await c('sync_enable', { root, allowUpload: true });
        expect(await c('sync_status')).toMatchObject({
          enable_done, enable: { kind: 'reopen' }, ask: null, bound: false,
          book: { pause: { kind: 'different_book' } },
        });
      }
      m.projectClosed();
      m.projectOpened(root);
      expect(await c('sync_status')).toMatchObject({ bound: true, book: { pause: null } });
      expect(await c('sync_books')).toMatchObject({ books: [
        { title: 'Old book', here: null, on: false },
        { title: 'New book', here: root, on: true },
      ] });
    },
  );

  it('reopens a live wrong book with Sync off', async () => {
    const root = '/mock/books/open';
    const m = createSyncMock(ON, { sync: { account: 'trial' } }, {
      emit: vi.fn(), findId: () => undefined, openBook: () => ({ root, title: 'Book' }),
    });
    const c = call(m);
    m.push('ask-different-book');
    expect(await c('sync_status')).toMatchObject({ bound: true });
    m.projectClosed();
    m.projectOpened(root);
    expect(await c('sync_status')).toMatchObject({
      bound: false, book: { pause: { kind: 'different_book' } },
    });
  });

  it.each(['account', 'book', 'account session'])('fails an ordinary queued enable after the %s changes', async (change) => {
    const root = '/mock/books/open';
    let opened = root;
    const m = createSyncMock(ON, { sync: { account: 'trial' } }, {
      emit: vi.fn(), findId: () => undefined, openBook: () => ({ root: opened, title: 'Book' }),
    });
    const c = call(m);
    m.holdWorker('sync_enable');
    await c('sync_enable', { root, request: 'queued-enable' });
    const working = await c<SyncSnapshot>('sync_status');
    expect(working.enable).toEqual({ kind: 'working' });
    expect(working).not.toHaveProperty('enable_request');
    if (change !== 'book') {
      expect(await c('sync_signout')).toMatchObject({ kind: 'signed_out' });
      if (change === 'account session') {
        expect(await c('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD }))
          .toMatchObject({ kind: 'signed_in' });
      }
    } else {
      m.projectClosed();
      opened = '/mock/books/other';
      m.projectOpened(opened);
      m.projectClosed();
      opened = root;
      m.projectOpened(opened);
    }
    m.releaseWorker();
    expect(await c('sync_status')).toMatchObject({
      enable_done: 1, enable_request: 'queued-enable', enable: { kind: 'failed', error: { kind: 'no_project' } },
    });
  });

  it('rejects impossible list seeds and resumes a bound book on a stopped lane', async () => {
    for (const books of [
      [{ title: 'Unbound', here: null, on: true }],
      [{ title: null, here: null, on: false }],
    ]) {
      expect(() => createSyncMock(ON, { sync: { books } })).toThrow('impossible Sync books seed');
    }
    const root = '/mock/books/bound';
    const openBook = () => ({ root, title: 'Bound' });
    const seed = { account: 'trial', stop: '426' } as const;
    for (const bound of [true, false]) {
      const books = bound ? [{ title: 'Bound', here: root, on: false }] : [];
      const c = call(createSyncMock(ON, { sync: { ...seed, books } }, { emit: vi.fn(), findId: () => undefined, openBook }));
      await c('sync_enable', { root });
      expect(await c('sync_status')).toMatchObject({ enable: { kind: bound ? 'idle' : 'failed' }, enable_done: 1 });
    }
  });

  it('handles every command in SYNC_COMMANDS', async () => {
    const m = createSyncMock(ON);
    for (const cmd of SYNC_COMMANDS) {
      expect(m.isCommand(cmd)).toBe(true);
      const e = await m.handle(cmd, {}).catch((x: unknown) => x);
      expect(String((e as Error)?.message ?? e)).not.toMatch(/not (found|mocked)$/);
    }
  });

  it('rejects sync commands with the capability off, like a no-sync build', async () => {
    for (const config of [{}, { capabilities: {} }, { capabilities: { sync: false } }]) {
      const m = createSyncMock(config);
      expect(m.isCommand('sync_status')).toBe(false);
      await expect(m.handle('sync_status')).rejects.toBe('command sync_status not found');
      await expect(m.handle('sync_signin', { login: 'x', password: 'y' })).rejects.toBe(
        'command sync_signin not found',
      );
    }
    const m = createSyncMock(ON);
    await expect(m.handle('nope')).rejects.toBe('command nope not found');
  });

  it('S7: throws on an arg outside sync-args.json', async () => {
    const m = createSyncMock(ON);
    await expect(m.handle('sync_signin', { login: 'x', password: 'y', bogus: 1 })).rejects.toMatchObject({
      kind: 'invalid',
    });
    await expect(m.handle('sync_signin', {})).resolves.toMatchObject({ kind: 'bad_credentials' });
  });

  it("the mock's flows hold together", async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    const status = () => c<SyncSnapshot>('sync_status');
    expect(await status()).toEqual(fixtures.snapshots.signed_out);
    await c('sync_signup_start');
    expect(await c('sync_challenge_poll')).toEqual({ kind: 'pending' });
    m.passChallenge();
    expect(await c('sync_challenge_poll')).toEqual({ kind: 'passed' });
    const up = await c<{ kind: string; account: unknown }>('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    expect(up.kind).toBe('signed_up');
    expect(up.account).toEqual(fixtures.replies.sync_signup_finish.signed_up.account);
    expect((await status()).account).toMatchObject({ kit_pending: true });
    expect(await c('sync_kit')).toEqual(fixtures.replies.sync_kit.some);
    expect(await c('sync_signout')).toEqual({ kind: 'kit_pending' });
    await c('sync_kit_done');
    expect(await c('sync_kit'), 'the kit clears on confirm, not a fixture echo').toBeNull();
    expect(await c('sync_signout')).toMatchObject({ kind: 'signed_out' });
    expect(await status()).toEqual(fixtures.snapshots.signed_out);
    expect(await c('sync_signin', { login: MOCK_LOGIN, password: 'wrong' })).toEqual({
      kind: 'bad_credentials',
    });
    const inn = await c<{ kind: string; account: unknown }>('sync_signin', {
      login: MOCK_LOGIN,
      password: MOCK_PASSWORD,
    });
    expect(inn.kind).toBe('signed_in');
    expect(inn.account).toEqual(fixtures.replies.sync_signin.signed_in.account);
    expect(await status()).toEqual(fixtures.snapshots.signed_in);
    const limited = await c<{ kind: string; devices: { id: string }[] }>('sync_signin', {
      login: MOCK_LIMIT_LOGIN,
      password: MOCK_LIMIT_PASSWORD,
    });
    expect(limited.kind).toBe('device_limit');
    expect(limited.devices).toEqual(fixtures.replies.sync_signin.device_limit.devices);
    expect(await c('sync_signin_replace', { id: 'not-held' })).toEqual({ kind: 'invalid' });
    expect(await c('sync_signin_replace', { id: limited.devices[1]!.id })).toMatchObject({
      kind: 'signed_in',
    });
    const afterReplace = (await c<{ devices: { id: string; this: boolean }[] }>('sync_devices')).devices;
    const ids = afterReplace.map((d) => d.id);
    expect([...ids].sort()).toEqual([...new Set(ids)].sort());
    expect(afterReplace.filter((d) => d.this)).toHaveLength(1);
    await c('sync_signout');
    await c('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD });
    expect(await c('sync_recovery_rotate', { password: MOCK_PASSWORD })).toEqual({ kind: 'rotated' });
    const kit = (await c<{ key: string }>('sync_kit')).key;
    expect(kit).not.toBe((fixtures.replies.sync_kit.some as { key: string }).key);
    await c('sync_kit_done');
    await c('sync_signout');
    expect(await c('sync_recover_begin', { login: MOCK_LOGIN, recoveryKey: 'typo' })).toEqual({
      kind: 'key_invalid',
    });
    expect(
      await c('sync_recover_begin', {
        login: MOCK_LOGIN,
        recoveryKey: 'ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ',
      }),
    ).toEqual({ kind: 'bad_credentials' });
    expect(await c('sync_recover_begin', { login: MOCK_LOGIN, recoveryKey: kit })).toEqual({
      kind: 'begun',
    });
    const typed = kit.toLowerCase().replace(/-/g, '');
    expect(typed).not.toBe(kit);
    expect(await c('sync_recover_begin', { login: MOCK_LOGIN, recoveryKey: typed })).toEqual({
      kind: 'begun',
    });
    const done = await c<{ kind: string }>('sync_recover_finish', { newPassword: 'pantai-senja-angin-43' });
    expect(done.kind).toBe('finished');
    const kit2 = (await c<{ key: string }>('sync_kit')).key;
    expect(kit2).not.toBe(kit);
    await c('sync_kit_done');
    expect(await c('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD })).toEqual({
      kind: 'bad_credentials',
    });
    expect(await c('sync_signin', { login: MOCK_LOGIN, password: 'pantai-senja-angin-43' })).toMatchObject({
      kind: 'signed_in',
    });
    expect((await status()).account).toMatchObject({ kit_pending: false });
  });

  it("the mock's lists hold together", async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    await c('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    expect(await c('sync_books')).toEqual(fixtures.replies.sync_books.listed);
    const listed = (await c<{ books: { handle: string }[] }>('sync_books')).books;
    expect(await c('sync_book_remove', { handle: 'b-unknown', password: MOCK_PASSWORD })).toEqual({
      kind: 'unknown',
    });
    expect(await c('sync_book_remove', { handle: listed[0]!.handle, password: 'wrong' })).toEqual({
      kind: 'bad_credentials',
    });
    expect(await c('sync_book_remove', { handle: listed[0]!.handle, password: MOCK_PASSWORD })).toEqual(
      { kind: 'removed', purge_on: MOCK_T0 + 7 * 86_400_000 },
    );
    expect(await c('sync_book_remove', { handle: listed[0]!.handle, password: MOCK_PASSWORD })).toEqual({
      kind: 'gone',
    });
    expect((await c<{ books: unknown[] }>('sync_books')).books).toHaveLength(1);
    expect(await c('sync_notices')).toEqual({ rev: fixtures.replies.sync_notices.rev, notices: [] });
    m.publishNotice({ id: 'n-price', severity: 'change', effective_on: 17, has_link: true });
    m.publishNotice({ id: 'n-shutdown', severity: 'urgent', effective_on: 0 });
    m.advanceNoticeClock(3_600_000);
    await c('sync_notices');
    await c('sync_notice_dismiss', { id: 'n-shutdown' });
    expect(await c('sync_notices')).toMatchObject({ notices: [
      { id: 'n-price', dismissed: false },
      { id: 'n-shutdown', dismissed: true },
    ] });
    expect(await c('sync_notice_open', { id: 'n-price' })).toEqual({ kind: 'opened' });
    expect(await c('sync_notice_open', { id: 'n-nowhere' })).toEqual({ kind: 'unknown' });
    expect(await c('sync_devices')).toEqual(fixtures.replies.sync_devices.listed);
    const rows = (await c<{ devices: { id: string }[] }>('sync_devices')).devices;
    expect(await c('sync_device_label', { id: rows[1]!.id, label: 'Cabin desk' })).toEqual({ kind: 'ok' });
    expect(await c('sync_device_label', { id: 'x'.repeat(26), label: 'Cabin desk' })).toEqual({ kind: 'gone' });
    expect(await c('sync_device_label', { id: rows[1]!.id, label: 'x'.repeat(2000) })).toEqual({
      kind: 'too_long',
    });
    expect(await c('sync_device_remove', { id: rows[1]!.id })).toEqual({ kind: 'removed' });
    expect((await c<{ devices: unknown[] }>('sync_devices')).devices).toHaveLength(1);
    expect(await c('sync_redeem', { code: MOCK_CODES.valid })).toMatchObject({ kind: 'redeemed' });
    expect(await c('sync_redeem', { code: MOCK_CODES.used })).toEqual({ kind: 'code_used' });
    expect(await c('sync_redeem', { code: MOCK_CODES.notApplicable })).toEqual({ kind: 'not_applicable' });
    expect(await c('sync_redeem', { code: 'KALEM-NOPE-0' })).toEqual({ kind: 'code_unknown' });
    expect(await c('sync_billing')).toEqual(fixtures.replies.sync_billing.listed);
    await c('sync_signup_start');
    expect(await c('sync_challenge_open')).toEqual({ kind: 'opened' });
    expect(await c('sync_portal_open')).toEqual({ kind: 'opened' });
    expect(await c('sync_checkout_open')).toEqual({ kind: 'opened' });
    expect(await c('sync_sizes')).toEqual({ book: null, history: null });
    const shape = fixtures.replies.sync_report_context as { version: string; platform: string };
    expect(await c('sync_report_context')).toEqual({
      version: shape.version,
      platform: shape.platform,
      run: { kind: 'running' },
      stop: null,
      notice_code: null,
      stage: null,
      pause: null,
      keys: null,
      signed_in: true,
      books: 0,
    });
    expect(await c('sync_passphrase')).toEqual(fixtures.replies.sync_passphrase);
    expect(await c('sync_keys_retry', { choice: 'retry' })).toEqual({ kind: 'invalid' });
    const thisId = rows[0]!.id;
    await c('sync_kit_done');
    expect(await c('sync_device_remove', { id: thisId })).toEqual({ kind: 'removed' });
    expect((await c<SyncSnapshot>('sync_status')).account).toBeNull();
    expect(await c('sync_sizes')).toEqual({ book: null, history: null });
    expect(await c('sync_report_context')).toMatchObject({ signed_in: false, stop: null, stage: null });
  });

  it('the portal and the checkout answer their variants', async () => {
    const m = createSyncMock(ON, { customer: false, checkoutOffered: false });
    const c = call(m);
    await c('sync_signup_start');
    await c('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    expect(await c('sync_portal_open')).toEqual({ kind: 'no_customer' });
    expect(await c('sync_checkout_open')).toEqual({ kind: 'hidden' });
  });

  it('a taken login keeps the challenge; sign-out is refused with a kit pending', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    expect(
      await c('sync_signup_finish', {
        login: { kind: 'username', value: MOCK_TAKEN_LOGIN },
        password: MOCK_PASSWORD,
      }),
    ).toEqual({ kind: 'login_taken' });
    expect(
      await c('sync_signup_finish', {
        login: { kind: 'username', value: MOCK_LOGIN },
        password: MOCK_PASSWORD,
      }),
    ).toMatchObject({ kind: 'signed_up' });
    expect(await c('sync_signin', { login: MOCK_LIMIT_LOGIN, password: MOCK_LIMIT_PASSWORD })).toEqual({
      kind: 'kit_pending',
    });
    expect(await c('sync_kit')).toMatchObject({ unconfirmed: false });
  });

  it('a sign-in adopts with no checkout until the next sync_account', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    const status = () => c<SyncSnapshot>('sync_status');
    await c('sync_signup_start');
    await c('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    await c('sync_kit_done');
    await c('sync_signout');
    const inn = await c<{ kind: string; account: { checkout: boolean } }>('sync_signin', {
      login: MOCK_LOGIN,
      password: MOCK_PASSWORD,
    });
    expect(inn.account.checkout).toBe(false);
    expect((await status()).account?.view?.checkout).toBe(false);
    const fetched = await c<{ view: { checkout: boolean } }>('sync_account');
    expect(fetched.view.checkout).toBe(true);
    expect((await status()).account?.view?.checkout).toBe(true);
    const hidden = createSyncMock(ON, { checkoutOffered: false });
    const h = call(hidden);
    await h('sync_signup_start');
    await h('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    await h('sync_kit_done');
    await h('sync_signout');
    await h('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD });
    const refetched = await h<{ view: { checkout: boolean } }>('sync_account');
    expect(refetched.view.checkout).toBe(false);
  });

  it('unsaved keys hold the adopting flows until retry-or-discard', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    const status = () => c<SyncSnapshot>('sync_status');
    await c('sync_signup_start');
    m.answer('sync_signup_finish', 'keys_not_saved');
    expect(
      await c('sync_signup_finish', {
        login: { kind: 'username', value: MOCK_LOGIN },
        password: MOCK_PASSWORD,
      }),
    ).toEqual({ kind: 'keys_not_saved' });
    expect((await status()).account).toBeNull();
    const busy = { kind: 'busy', message: 'Sync holds unsaved keys: retry or discard them first' };
    await expect(c('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD })).rejects.toEqual(busy);
    await expect(c('sync_signup_start')).rejects.toEqual(busy);
    expect(await c('sync_keys_retry', { choice: 'discard' })).toEqual({
      kind: 'discarded',
      orphaned: true,
    });
    expect(await c('sync_keys_retry', { choice: 'retry' })).toEqual({ kind: 'invalid' });
    await c('sync_signup_start');
    m.answer('sync_signup_finish', 'keys_not_saved');
    await c('sync_signup_finish', {
      login: { kind: 'username', value: FRESH_LOGIN },
      password: MOCK_PASSWORD,
    });
    const retried = await c<{ kind: string; account: { checkout: boolean } }>('sync_keys_retry', {
      choice: 'retry',
    });
    expect(retried.kind).toBe('retried');
    expect(retried.account.checkout).toBe(true);
    const snap = await status();
    expect(snap.account).toMatchObject({ kit_pending: true, kit_saved_day: null });
    expect(snap.account?.view?.checkout).toBe(true);
    expect(() => m.answer('sync_signin', 'keys_not_saved')).toThrow('answer not mocked');
  });

  it('sign-out and removing this device clear the unsaved-keys hold', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    const busy = { kind: 'busy', message: 'Sync holds unsaved keys: retry or discard them first' };
    await c('sync_signup_start');
    await c('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    await c('sync_kit_done');
    await c('sync_signup_start');
    m.answer('sync_signup_finish', 'keys_not_saved');
    expect(
      await c('sync_signup_finish', {
        login: { kind: 'username', value: 'second-reader' },
        password: MOCK_PASSWORD,
      }),
    ).toEqual({ kind: 'keys_not_saved' });
    await expect(c('sync_signup_start')).rejects.toEqual(busy);
    expect(await c('sync_signout')).toMatchObject({ kind: 'signed_out' });
    await c('sync_signup_start');
    expect(await c('sync_signin', { login: 'second-reader', password: MOCK_PASSWORD })).toEqual({
      kind: 'bad_credentials',
    });
    await c('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD });
    await c('sync_signup_start');
    m.answer('sync_signup_finish', 'keys_not_saved');
    await c('sync_signup_finish', {
      login: { kind: 'username', value: 'second-reader' },
      password: MOCK_PASSWORD,
    });
    const listed = (await c<{ devices: { id: string; this: boolean }[] }>('sync_devices')).devices;
    const thisId = listed.find((d) => d.this)!.id;
    expect(await c('sync_device_remove', { id: thisId })).toEqual({ kind: 'removed' });
    await c('sync_signup_start');
  });

  it("the adopt guard blocks on a confirmed pending kit, whatever the login", async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    m.passChallenge();
    await c('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    expect((await c<SyncSnapshot>('sync_status')).account).toMatchObject({ kit_pending: true });
    expect(await c('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD })).toEqual({
      kind: 'kit_pending',
    });
    expect(await c('sync_signin', { login: FRESH_LOGIN, password: 'x' })).toEqual({ kind: 'kit_pending' });
    await c('sync_signup_start');
    m.passChallenge();
    expect(
      await c('sync_signup_finish', {
        login: { kind: 'username', value: FRESH_LOGIN },
        password: MOCK_PASSWORD,
      }),
    ).toEqual({ kind: 'kit_pending' });
  });

  it('an early refusal leaves the answer arm set, once answered it is gone', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    m.answer('sync_signup_finish', 'keys_not_saved');
    expect(
      await c('sync_signup_finish', {
        login: { kind: 'username', value: MOCK_LOGIN },
        password: MOCK_PASSWORD,
      }),
    ).toEqual({ kind: 'no_challenge' });
    await c('sync_signup_start');
    expect(
      await c('sync_signup_finish', {
        login: { kind: 'username', value: MOCK_LOGIN },
        password: MOCK_PASSWORD,
      }),
    ).toEqual({ kind: 'keys_not_saved' });
    expect(await c('sync_keys_retry', { choice: 'discard' })).toEqual({
      kind: 'discarded',
      orphaned: true,
    });
    await c('sync_signup_start');
    const up = await c<{ kind: string }>('sync_signup_finish', {
      login: { kind: 'username', value: FRESH_LOGIN },
      password: MOCK_PASSWORD,
    });
    expect(up.kind).toBe('signed_up');
  });

  it('signup and retry land the seed checkout offer', async () => {
    const m = createSyncMock(ON, { checkoutOffered: false });
    const c = call(m);
    await c('sync_signup_start');
    const up = await c<{ kind: string; account: { checkout: boolean } }>('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    expect(up.account.checkout).toBe(false);
    expect((await c<SyncSnapshot>('sync_status')).account?.view?.checkout).toBe(false);
    const m2 = createSyncMock(ON, { checkoutOffered: false });
    const c2 = call(m2);
    await c2('sync_signup_start');
    m2.answer('sync_signup_finish', 'keys_not_saved');
    await c2('sync_signup_finish', {
      login: { kind: 'username', value: MOCK_LOGIN },
      password: MOCK_PASSWORD,
    });
    const retried = await c2<{ kind: string; account: { checkout: boolean } }>('sync_keys_retry', {
      choice: 'retry',
    });
    expect(retried.kind).toBe('retried');
    expect(retried.account.checkout).toBe(false);
  });

  it("S11: the fixtures hold one example of every reply variant", () => {
    const replies = fixtures.replies as Record<string, unknown>;
    expect(Object.keys(replies).sort()).toEqual(
      SYNC_COMMANDS.filter((c) => c !== 'sync_status').sort(),
    );
    const variants: Record<string, string[]> = {
      sync_devices: ['listed', 'keys_unavailable'],
      sync_device_label: ['ok', 'gone', 'too_long', 'keys_unavailable'],
      sync_device_remove: ['removed', 'kit_pending', 'keys_unavailable'],
      sync_redeem: ['redeemed', 'code_unknown', 'code_used', 'not_applicable', 'keys_unavailable'],
      sync_billing: ['listed', 'keys_unavailable'],
      sync_signout: ['signed_out', 'kit_pending', 'keys_unavailable'],
      sync_challenge_poll: ['passed', 'pending', 'gone'],
      sync_signup_finish: [
        'signed_up',
        'login_taken',
        'login_invalid',
        'closing',
        'no_challenge',
        'kdf_refused',
        'too_weak',
        'kit_pending',
        'keys_not_saved',
        'keys_unavailable',
      ],
      sync_signin: [
        'signed_in',
        'bad_credentials',
        'device_limit',
        'kdf_refused',
        'invalid',
        'kit_pending',
        'keys_not_saved',
        'keys_unavailable',
      ],
      sync_signin_replace: [
        'signed_in',
        'bad_credentials',
        'device_limit',
        'kdf_refused',
        'invalid',
        'kit_pending',
        'keys_not_saved',
        'keys_unavailable',
      ],
      sync_recover_begin: ['begun', 'bad_credentials', 'key_invalid'],
      sync_recover_finish: [
        'finished',
        'ticket',
        'no_recovery',
        'too_weak',
        'unknown',
        'kit_pending',
        'keys_not_saved',
        'keys_unavailable',
      ],
      sync_password_change: ['changed', 'bad_credentials', 'kdf_refused', 'too_weak', 'keys_unavailable'],
      sync_recovery_rotate: [
        'rotated',
        'bad_credentials',
        'kdf_refused',
        'unknown',
        'kit_pending',
        'keys_unavailable',
      ],
      sync_account_delete: ['deleted', 'bad_credentials', 'kdf_refused', 'keys_unavailable'],
      sync_keys_retry: ['retried', 'discarded', 'invalid', 'kit_pending'],
      sync_challenge_open: ['opened', 'refused'],
      sync_legal_open: ['opened', 'refused'],
      sync_portal_open: ['opened', 'no_customer', 'refused', 'keys_unavailable'],
      sync_checkout_open: ['opened', 'hidden', 'refused'],
      sync_notice_open: ['opened', 'refused', 'unknown'],
      sync_books: ['listed', 'keys_unavailable'],
      sync_book_remove: [
        'removed',
        'gone',
        'bad_credentials',
        'kdf_refused',
        'unknown',
        'keys_unavailable',
      ],
    };
    for (const [cmd, kinds] of Object.entries(variants)) {
      const entry = replies[cmd] as Record<string, { kind?: string } | null>;
      expect(Object.keys(entry).sort(), `${cmd} holds every variant`).toEqual([...kinds].sort());
      for (const kind of kinds) {
        expect(entry[kind], `${cmd}.${kind} carries its tag`).toMatchObject({ kind });
      }
    }
    const structs: Record<string, string[]> = {
      sync_account: ['present', 'view', 'kit_pending', 'keys_store', 'unavailable'],
      sync_signup_start: [],
      sync_kit: ['some', 'none'],
      sync_strength: ['score', 'strong'],
      sync_passphrase: ['words'],
      sync_notices: ['rev', 'notices'],
      sync_sizes: ['book', 'history'],
      sync_most_synced: ['today', 'week'],
      sync_report_context: [
        'version',
        'platform',
        'run',
        'stop',
        'notice_code',
        'stage',
        'pause',
        'keys',
        'signed_in',
        'books',
      ],
    };
    for (const [cmd, fields] of Object.entries(structs)) {
      const entry = replies[cmd] as Record<string, unknown>;
      expect(Object.keys(entry).sort(), `${cmd} holds its fields`).toEqual([...fields].sort());
    }
    for (const cmd of ['sync_hint', 'sync_focus', 'sync_retry', 'sync_answer', 'sync_enable', 'sync_disable', 'sync_fetch_book', 'sync_history_consent', 'sync_restart_history', 'sync_kit_done', 'sync_kit_save', 'sync_notice_dismiss']) {
      expect(replies[cmd], `${cmd} answers null`).toBeNull();
    }
    for (const shot of ['signed_out', 'signed_in'] as const) {
      const snap = fixtures.snapshots[shot] as Record<string, unknown>;
      expect(Object.keys(snap).sort()).toEqual(
        ['account', 'answer_done', 'ask', 'book', 'bound', 'deleted_on', 'enable', 'enable_done', 'fetch', 'fetch_done', 'keychain_ok', 'limits_now', 'notice_code', 'offline', 'run', 'stop', 'worker_session'].sort(),
      );
      expect(snap).toMatchObject({ worker_session: 1, enable_done: 0, fetch_done: 0 });
    }
    expect(fixtures.snapshots.signed_out.account).toBeNull();
    expect(fixtures.snapshots.signed_in.account).not.toBeNull();
    const words = (fixtures.replies.sync_passphrase as { words: unknown[] }).words;
    expect(words).toHaveLength(5);
    for (const w of words) expect(typeof w).toBe('string');
  });
});

describe('mock sync account flows (3a-3)', () => {
  const finishArgs = { login: { kind: 'username', value: 'bunga-rampai' }, password: MOCK_PASSWORD };

  it('the challenge pends until the solve lands, or goes when it expires', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    expect(await c('sync_challenge_poll')).toEqual({ kind: 'pending' });
    expect(await c('sync_challenge_open')).toEqual({ kind: 'opened' });
    m.passChallenge();
    expect(await c('sync_challenge_poll')).toEqual({ kind: 'passed' });
    expect(m.opened()).toEqual(['sync_challenge_open']);
    m.expireChallenge();
    expect(await c('sync_challenge_poll')).toEqual({ kind: 'gone' });
    await expect(c('sync_challenge_open')).rejects.toMatchObject({ kind: 'invalid' });
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'no_challenge' });
    expect(() => m.passChallenge()).toThrow('no challenge is waiting');
    expect(() => m.expireChallenge()).toThrow('no challenge is waiting');
  });

  it('an expired limit refuses the replace', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    expect(() => m.expireLimit()).toThrow('no limit is held');
    const limited = (await c('sync_signin', {
      login: MOCK_LIMIT_LOGIN,
      password: MOCK_LIMIT_PASSWORD,
    })) as unknown as { kind: string; devices: { id: string }[] };
    expect(limited.kind).toBe('device_limit');
    m.expireLimit();
    expect(await c('sync_signin_replace', { id: limited.devices[0].id })).toEqual({ kind: 'invalid' });
  });

  it('the challenge opener refuses on its arm', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    m.answer('sync_challenge_open', 'refused');
    expect(await c('sync_challenge_open')).toEqual({ kind: 'refused' });
  });

  it('failKeys holds sign-up, sign-in, replace, and finish, then breaks the retry first', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    m.failKeys(1);
    await c('sync_signup_start');
    m.passChallenge();
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'keys_not_saved' });
    await expect(c('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD })).rejects.toMatchObject({
      kind: 'busy',
    });
    expect(m.kit()).toBeNull();
    expect(await c('sync_kit')).toBeNull();
    m.failKeys(1);
    await expect(c('sync_keys_retry', { choice: 'retry' })).rejects.toMatchObject({ kind: 'io' });
    await expect(c('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD })).rejects.toMatchObject({
      kind: 'busy',
    });
    const retried = await c<{ kind: string }>('sync_keys_retry', { choice: 'retry' });
    expect(retried.kind).toBe('retried');
    expect(m.kit()).not.toBeNull();
    await c('sync_kit_done');
    await c('sync_signout');
    m.failKeys(1);
    expect(await c('sync_signin', { login: 'bunga-rampai', password: MOCK_PASSWORD })).toEqual({
      kind: 'keys_not_saved',
    });
    const discarded = await c<{ kind: string; orphaned: boolean }>('sync_keys_retry', { choice: 'discard' });
    expect(discarded).toEqual({ kind: 'discarded', orphaned: false });
    expect(await c('sync_signin', { login: 'bunga-rampai', password: MOCK_PASSWORD })).toMatchObject({
      kind: 'signed_in',
    });
    await c('sync_signout');
    m.failKeys(1);
    expect(await c('sync_signin', { login: 'bunga-rampai', password: MOCK_PASSWORD })).toEqual({
      kind: 'keys_not_saved',
    });
    expect(await c('sync_keys_retry', { choice: 'retry' })).toMatchObject({ kind: 'retried' });
    expect(m.kit()).toBeNull();
    expect((await c<SyncSnapshot>('sync_status')).account).toMatchObject({ kit_pending: false, kit_saved_day: MOCK_KIT_DAY });
    await c('sync_signout');
    const limited = (await c('sync_signin', {
      login: MOCK_LIMIT_LOGIN,
      password: MOCK_LIMIT_PASSWORD,
    })) as unknown as { kind: string; devices: { id: string }[] };
    expect(limited.kind).toBe('device_limit');
    m.failKeys(1);
    expect(await c('sync_signin_replace', { id: limited.devices[1].id })).toEqual({ kind: 'keys_not_saved' });
    expect(await c('sync_keys_retry', { choice: 'retry' })).toMatchObject({ kind: 'retried' });
    expect(m.kit()).toBeNull();
    expect((await c<SyncSnapshot>('sync_status')).account).toMatchObject({ kit_pending: false, kit_saved_day: null });
    await c('sync_signout');
    await c('sync_signin', { login: 'bunga-rampai', password: MOCK_PASSWORD });
    await c('sync_recovery_rotate', { password: MOCK_PASSWORD });
    const kit = (await c<{ key: string }>('sync_kit')).key;
    await c('sync_kit_done');
    await c('sync_signout');
    expect(await c('sync_recover_begin', { login: 'bunga-rampai', recoveryKey: kit })).toEqual({ kind: 'begun' });
    m.failKeys(1);
    expect(await c('sync_recover_finish', { newPassword: 'senja-merah-muda-44' })).toEqual({
      kind: 'keys_not_saved',
    });
    const orphaned = await c<{ kind: string; orphaned: boolean }>('sync_keys_retry', { choice: 'discard' });
    expect(orphaned).toEqual({ kind: 'discarded', orphaned: true });
    expect(() => m.failKeys(-1)).toThrow('failKeys needs a count');
  });

  it('a hold takes the recovery ticket and the device limit with it', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    m.passChallenge();
    await c('sync_signup_finish', finishArgs);
    await c('sync_kit_done');
    await c('sync_signout');
    await c('sync_signin', { login: 'bunga-rampai', password: MOCK_PASSWORD });
    await c('sync_recovery_rotate', { password: MOCK_PASSWORD });
    const liveKit = (await c<{ key: string }>('sync_kit')).key;
    await c('sync_kit_done');
    await c('sync_signout');
    expect(await c('sync_recover_begin', { login: 'bunga-rampai', recoveryKey: liveKit })).toEqual({ kind: 'begun' });
    m.failKeys(1);
    expect(await c('sync_recover_finish', { newPassword: 'senja-merah-muda-44' })).toEqual({ kind: 'keys_not_saved' });
    expect(await c('sync_keys_retry', { choice: 'discard' })).toMatchObject({ kind: 'discarded' });
    expect(await c('sync_recover_finish', { newPassword: 'x' })).toEqual({ kind: 'no_recovery' });
    const limited = (await c('sync_signin', {
      login: MOCK_LIMIT_LOGIN,
      password: MOCK_LIMIT_PASSWORD,
    })) as unknown as { kind: string; devices: { id: string }[] };
    m.failKeys(1);
    expect(await c('sync_signin_replace', { id: limited.devices[0].id })).toEqual({ kind: 'keys_not_saved' });
    expect(await c('sync_keys_retry', { choice: 'discard' })).toMatchObject({ kind: 'discarded' });
    expect(await c('sync_signin_replace', { id: limited.devices[0].id })).toEqual({ kind: 'invalid' });
  });

  it('sync_kit_done is a no-op under a keys hold', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    m.passChallenge();
    await c('sync_signup_finish', { login: { kind: 'username', value: FRESH_LOGIN }, password: MOCK_PASSWORD });
    await c('sync_kit_done');
    await c('sync_signout');
    m.failKeys(1);
    await c('sync_signup_start');
    m.passChallenge();
    await c('sync_signup_finish', finishArgs);
    await c('sync_keys_retry', { choice: 'discard' });
    await c('sync_signin', { login: 'bunga-rampai', password: MOCK_PASSWORD });
    m.failKeys(1);
    expect(await c('sync_signin', { login: FRESH_LOGIN, password: MOCK_PASSWORD })).toEqual({ kind: 'keys_not_saved' });
    expect(await c('sync_kit_done')).toBeNull();
    expect(await c('sync_keys_retry', { choice: 'discard' })).toMatchObject({ kind: 'discarded' });
    expect((await c<SyncSnapshot>('sync_status')).account).toMatchObject({ kit_pending: false, kit_saved_day: null });
  });

  it('with the keychain down the adopting flows answer keys_unavailable first', async () => {
    const m = createSyncMock(ON, { sync: { account: 'out', keychainOk: false } });
    const c = call(m);
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'keys_unavailable' });
    expect(await c('sync_signin', { login: 'x', password: 'y' })).toEqual({ kind: 'keys_unavailable' });
    expect(await c('sync_signin_replace', { id: 'v' })).toEqual({ kind: 'keys_unavailable' });
    expect(await c('sync_recover_finish', { newPassword: 'x' })).toEqual({ kind: 'keys_unavailable' });
  });

  it('a replace that meets a fresh list answers it and holds it', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    const limited = (await c('sync_signin', {
      login: MOCK_LIMIT_LOGIN,
      password: MOCK_LIMIT_PASSWORD,
    })) as unknown as { kind: string; devices: { id: string }[] };
    expect(limited.kind).toBe('device_limit');
    expect(limited.devices).toHaveLength(2);
    m.answer('sync_signin_replace', 'device_limit');
    const fresh = (await c('sync_signin_replace', { id: limited.devices[0].id })) as unknown as {
      kind: string;
      devices: { id: string }[];
    };
    expect(fresh.kind).toBe('device_limit');
    expect(fresh.devices.map((d) => d.id)).toEqual([limited.devices[1].id]);
    expect(await c('sync_signin_replace', { id: limited.devices[1].id })).toMatchObject({ kind: 'signed_in' });
  });

  it('a reaped hold answers invalid to retry-or-discard', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    expect(() => m.expireHold()).toThrow('no hold stands');
    await c('sync_signup_start');
    m.passChallenge();
    m.failKeys(1);
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'keys_not_saved' });
    m.expireHold();
    expect(await c('sync_keys_retry', { choice: 'retry' })).toEqual({ kind: 'invalid' });
    expect(() => m.expireHold()).toThrow('no hold stands');
  });

  it('a discarded orphan stays taken, and signs in with its password into the null kit state', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    m.failKeys(1);
    await c('sync_signup_start');
    m.passChallenge();
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'keys_not_saved' });
    expect(await c('sync_keys_retry', { choice: 'discard' })).toEqual({ kind: 'discarded', orphaned: true });
    await c('sync_signup_start');
    m.passChallenge();
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'login_taken' });
    expect(await c('sync_signin', { login: 'bunga-rampai', password: MOCK_PASSWORD })).toMatchObject({
      kind: 'signed_in',
    });
    expect((await c<SyncSnapshot>('sync_status')).account).toMatchObject({ kit_pending: false, kit_saved_day: null });
    expect(await c('sync_kit')).toBeNull();
  });

  it('the finish arms spend the ticket or keep the kit flagged, and an adopt clears the flag', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    m.passChallenge();
    await c('sync_signup_finish', { login: { kind: 'username', value: MOCK_LOGIN }, password: MOCK_PASSWORD });
    await c('sync_kit_done');
    await c('sync_signout');
    await c('sync_signin', { login: MOCK_LOGIN, password: MOCK_PASSWORD });
    await c('sync_recovery_rotate', { password: MOCK_PASSWORD });
    const liveKit = (await c<{ key: string }>('sync_kit')).key;
    await c('sync_kit_done');
    await c('sync_signout');
    expect(await c('sync_recover_begin', { login: MOCK_LOGIN, recoveryKey: liveKit })).toEqual({ kind: 'begun' });
    m.answer('sync_recover_finish', 'ticket');
    expect(await c('sync_recover_finish', { newPassword: 'x' })).toEqual({ kind: 'ticket' });
    expect(await c('sync_recover_begin', { login: MOCK_LOGIN, recoveryKey: liveKit })).toEqual({ kind: 'begun' });
    m.answer('sync_recover_finish', 'unknown');
    expect(await c('sync_recover_finish', { newPassword: 'senja-merah-muda-44' })).toEqual({ kind: 'unknown' });
    expect(await c('sync_signin', { login: MOCK_LOGIN, password: 'senja-merah-muda-44' })).toMatchObject({
      kind: 'signed_in',
    });
    expect((await c<SyncSnapshot>('sync_status')).account).toMatchObject({ kit_pending: false });
    expect(await c('sync_kit')).toBeNull();
  });

  it('the state-unreachable arms answer with no side effects', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    m.passChallenge();
    m.answer('sync_signup_finish', 'login_taken');
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'login_taken' });
    m.answer('sync_signup_finish', 'login_invalid');
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'login_invalid' });
    m.answer('sync_signup_finish', 'closing');
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'closing' });
    m.answer('sync_signup_finish', 'kdf_refused');
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'kdf_refused' });
    m.answer('sync_signup_finish', 'keys_unavailable');
    expect(await c('sync_signup_finish', finishArgs)).toEqual({ kind: 'keys_unavailable' });
    expect(await c('sync_signup_finish', { login: { kind: 'username', value: MOCK_TAKEN_LOGIN }, password: 'x' })).toEqual({
      kind: 'login_taken',
    });
    expect(await c('sync_signup_finish', { login: { kind: 'username', value: 'baru-betul' }, password: MOCK_PASSWORD })).toMatchObject({
      kind: 'signed_up',
    });
    await c('sync_kit_done');
    m.answer('sync_signin', 'kdf_refused');
    await c('sync_signout');
    expect(await c('sync_signin', { login: 'baru-betul', password: MOCK_PASSWORD })).toEqual({ kind: 'kdf_refused' });
    m.answer('sync_signin', 'keys_unavailable');
    expect(await c('sync_signin', { login: 'baru-betul', password: MOCK_PASSWORD })).toEqual({ kind: 'keys_unavailable' });
    m.answer('sync_password_change', 'kdf_refused');
    await c('sync_signin', { login: 'baru-betul', password: MOCK_PASSWORD });
    expect(await c('sync_password_change', { currentPassword: MOCK_PASSWORD, newPassword: 'x', signOutOthers: false })).toEqual({
      kind: 'kdf_refused',
    });
    m.answer('sync_recovery_rotate', 'unknown');
    expect(await c('sync_recovery_rotate', { password: MOCK_PASSWORD })).toEqual({ kind: 'unknown' });
    expect((await c<SyncSnapshot>('sync_status')).account).toMatchObject({ kit_pending: true });
    expect(await c('sync_kit')).not.toBeNull();
    await c('sync_kit_done');
    m.answer('sync_account_delete', 'keys_unavailable');
    expect(await c('sync_account_delete', { password: MOCK_PASSWORD })).toEqual({ kind: 'keys_unavailable' });
    expect(() => m.answer('sync_signin', 'closing')).toThrow('answer not mocked');
  });

  it('the `too_weak` gate refuses by default and on its arm, keeping the challenge and the ticket', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    m.passChallenge();
    const weakSignup = { login: { kind: 'username', value: 'reader' }, password: 'password' };
    expect(await c('sync_signup_finish', weakSignup)).toEqual({ kind: 'too_weak' });
    expect(await c('sync_signup_finish', { ...weakSignup, password: '' })).toEqual({ kind: 'too_weak' });
    expect(await c('sync_signup_finish', { ...weakSignup, password: '   ' })).toEqual({ kind: 'too_weak' });
    const strongSignup = { login: { kind: 'username', value: MOCK_LOGIN }, password: MOCK_PASSWORD };
    m.answer('sync_signup_finish', 'too_weak');
    expect(await c('sync_signup_finish', strongSignup)).toEqual({ kind: 'too_weak' });
    expect(await c('sync_signup_finish', strongSignup)).toMatchObject({ kind: 'signed_up' });
    await c('sync_kit_done');
    await c('sync_recovery_rotate', { password: MOCK_PASSWORD });
    const liveKit = (await c<{ key: string }>('sync_kit')).key;
    await c('sync_kit_done');
    await c('sync_signout');
    expect(await c('sync_recover_begin', { login: MOCK_LOGIN, recoveryKey: liveKit })).toEqual({
      kind: 'begun',
    });
    expect(await c('sync_recover_finish', { newPassword: '  ' })).toEqual({ kind: 'too_weak' });
    expect(await c('sync_recover_finish', { newPassword: 'layang-layang 123' })).toEqual({
      kind: 'too_weak',
    });
    m.answer('sync_recover_finish', 'too_weak');
    expect(await c('sync_recover_finish', { newPassword: 'pantai-senja-angin-43' })).toEqual({
      kind: 'too_weak',
    });
    expect(await c('sync_recover_finish', { newPassword: 'pantai-senja-angin-43' })).toMatchObject({
      kind: 'finished',
    });
    expect(
      await c('sync_password_change', {
        currentPassword: 'wrong',
        newPassword: 'layang-layang 123',
        signOutOthers: false,
      }),
    ).toEqual({ kind: 'too_weak' });
    m.answer('sync_password_change', 'too_weak');
    expect(
      await c('sync_password_change', {
        currentPassword: 'pantai-senja-angin-43',
        newPassword: 'lentera malam hari tenang-desc',
        signOutOthers: false,
      }),
    ).toEqual({ kind: 'too_weak' });
    expect(
      await c('sync_password_change', {
        currentPassword: 'pantai-senja-angin-43',
        newPassword: 'lentera malam hari tenang-desc',
        signOutOthers: false,
      }),
    ).toEqual({ kind: 'changed' });
    expect(
      await c('sync_password_change', {
        currentPassword: 'lentera malam hari tenang-desc',
        newPassword: 'senja-merah-muda-44',
        signOutOthers: false,
      }),
    ).toEqual({ kind: 'changed' });
  });

  it('sync_kit reads null under a hold, on its arm, and flags the unconfirmed kit', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    await c('sync_signup_start');
    m.passChallenge();
    await c('sync_signup_finish', { login: { kind: 'username', value: MOCK_LOGIN }, password: MOCK_PASSWORD });
    expect(await c('sync_kit')).not.toBeNull();
    m.answer('sync_kit', 'none');
    expect(await c('sync_kit')).toBeNull();
    expect(await c('sync_kit')).not.toBeNull();
    m.answer('sync_kit', 'unconfirmed');
    expect(await c('sync_kit')).toMatchObject({ unconfirmed: true });
    expect(await c('sync_kit')).toMatchObject({ unconfirmed: false });
  });

  it('sync_kit_save records the path and refuses the rest', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    expect(m.savedKits()).toEqual([]);
    await expect(c('sync_kit_save', { path: '/tmp/kit.txt' })).rejects.toMatchObject({ kind: 'invalid' });
    await c('sync_signup_start');
    m.passChallenge();
    await c('sync_signup_finish', { login: { kind: 'username', value: MOCK_LOGIN }, password: MOCK_PASSWORD });
    await expect(c('sync_kit_save', { path: 'kit.txt' })).rejects.toMatchObject({ kind: 'invalid' });
    expect(await c('sync_kit_save', { path: '/tmp/kit.txt' })).toBeNull();
    expect(m.savedKits()).toEqual([{ path: '/tmp/kit.txt' }]);
    expect(await c('sync_kit')).not.toBeNull();
    await c('sync_kit_done');
    await expect(c('sync_kit_save', { path: '/tmp/kit2.txt' })).rejects.toMatchObject({ kind: 'invalid' });
    expect(m.savedKits()).toEqual([{ path: '/tmp/kit.txt' }]);
  });

  it('sync_strength answers the table, and throws off it', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    expect(await c('sync_strength', { login: 'reader', password: 'password' })).toEqual({ score: 0, strong: false });
    expect(await c('sync_strength', { login: 'reader', password: 'lalala12' })).toEqual({ score: 1, strong: false });
    expect(await c('sync_strength', { login: 'pena biru', password: 'pena biru 123' })).toEqual({ score: 2, strong: false });
    expect(await c('sync_strength', { login: 'reader', password: 'lentera123' })).toEqual({ score: 3, strong: false });
    expect(await c('sync_strength', { login: 'reader', password: 'abacus lantern harbour ferry tide' })).toEqual({
      score: 4,
      strong: true,
    });
    for (const login of ['bunga-rampai', 'taken-reader', 'kuntum-melati', 'pena-biru', 'layang-layang', '']) {
      expect(await c('sync_strength', { login, password: 'abacus lantern harbour ferry tide' })).toEqual({
        score: 4,
        strong: true,
      });
    }
    expect(await c('sync_strength', { login: 'layang-layang', password: 'aa' })).toEqual({ score: 0, strong: false });
    expect(await c('sync_strength', { login: '', password: 'lentera malam hari tenang-desc' })).toEqual({
      score: 4,
      strong: true,
    });
    expect(await c('sync_strength', { login: '5555666677778888', password: 'abacus lantern harbour ferry tide' })).toEqual({
      score: 4,
      strong: true,
    });
    await expect(c('sync_strength', { login: 'x', password: 'abcde' })).rejects.toMatchObject({ kind: 'internal' });
    await expect(c('sync_strength', { login: 'x', password: 'abcdefghij0123456789Z' })).rejects.toMatchObject({
      kind: 'internal',
    });
  });

  it('failNext rejects the next call, and the seed names the keychain verdict', async () => {
    const m = createSyncMock(ON);
    const c = call(m);
    m.failNext('sync_signin', 'busy', 'injected busy');
    await expect(c('sync_signin', { login: 'x', password: 'y' })).rejects.toMatchObject({ kind: 'busy' });
    expect(await c('sync_signin', { login: 'x', password: 'y' })).toEqual({ kind: 'bad_credentials' });
    expect(() => m.failNext('nope', 'io')).toThrow('fail not mocked');
    const blocked = createSyncMock(ON, { sync: { account: 'out', keychainOk: false } });
    expect((await call(blocked)<SyncSnapshot>('sync_status')).keychain_ok).toBe(false);
    const open = createSyncMock(ON, { sync: { account: 'out' } });
    expect((await call(open)<SyncSnapshot>('sync_status')).keychain_ok).toBe(true);
  });

  it('a seeded pending kit mints one, as the pre-write stands', async () => {
    const m = createSyncMock(ON, { sync: { book: 'synced', account: 'trial', kitPending: true } });
    const c = call(m);
    const kit = await c<{ login: string; key: string; unconfirmed: boolean }>('sync_kit');
    expect(kit.unconfirmed).toBe(false);
    expect(kit.key).toMatch(/^[0-9A-Z]{4}(-[0-9A-Z]{4}){6}$/);
  });
});

describe('mock sync states (3a-1)', () => {
  const statusOf = (m: ReturnType<typeof createSyncMock>) => call(m)<SyncSnapshot>('sync_status');

  it('without a sync seed the flows rule, with no book (flow mode, as 2c-3)', async () => {
    const m = createSyncMock(ON);
    expect(await statusOf(m)).toEqual(fixtures.snapshots.signed_out);
  });

  it('the book seed renders a synced book; signed out it waits for keys', async () => {
    const out = createSyncMock(ON, { sync: { book: 'synced' } });
    const s = await statusOf(out);
    expect(s.book?.keys).toBe('waiting');
    expect(s.book?.keys_wait).toBe('signed_out');
    expect(s.account).toBeNull();
    const inn = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } });
    const t = await statusOf(inn);
    expect(t.book?.keys).toBe('ok');
    expect(t.book?.stage).toBe('idle');
    expect(t.account?.view?.state).toBe('trial');
  });

  it('the stop seed takes the whole named state, account pairing intact', async () => {
    const m = createSyncMock(ON, { sync: { stop: '402' } });
    const s = await statusOf(m);
    expect(s.stop).toBe('read_only');
    expect(s.account?.view?.state).toBe('read_only');
    const off = createSyncMock(ON, { sync: { stop: '410', run: 'off' } });
    const o = await statusOf(off);
    expect(o.run).toEqual({ kind: 'off', reason: 'other_window' });
    expect(o.book).toBeNull();
  });

  it('push jumps to a named state and overrides the settled time; an unknown name throws', async () => {
    const emitted: unknown[] = [];
    const m = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } }, { emit: (_e, p) => emitted.push(p), findId: () => undefined });
    m.push('stop-426');
    expect((await statusOf(m)).stop).toBe('client_too_old');
    expect(emitted).toHaveLength(1);
    expect(() => m.push('no-such-state')).toThrow('unknown sync state fixture: no-such-state');
    vi.useFakeTimers();
    try {
      vi.setSystemTime(new Date(MOCK_T0));
      const before = Date.now();
      m.push('synced', { lastSettledMsAgo: 5 * 60_000 });
      const settled = (await statusOf(m)).book?.last_settled ?? 0;
      expect(before - settled).toBe(5 * 60_000);
    } finally {
      vi.useRealTimers();
    }
  });

  it('notice adds a row-homed notice with its scene id, and recounts per home', async () => {
    const emitted: unknown[] = [];
    const m = createSyncMock(
      ON,
      { sync: { book: 'synced', account: 'trial' } },
      { emit: (_e, p) => emitted.push(p), findId: (title) => (title === 'Platform at Dusk' ? 'scene1' : undefined) },
    );
    m.notice('broken_local', 'Platform at Dusk');
    m.notice('locked_path', null);
    m.notice('reads_parked_update', null);
    const s = await statusOf(m);
    expect(s.book?.key_notices).toEqual([
      { kind: 'broken_local', home: 'row', name: 'Platform at Dusk', node_id: 'scene1' },
      { kind: 'locked_path', home: 'row', name: null, node_id: null },
    ]);
    expect(s.book?.counts).toEqual([{ home: 'row', n: 2 }]);
    expect(s.book?.round_notices).toEqual([{ kind: 'reads_parked_update', home: 'row_and_pill', text: 'reads paused until the app updates' }]);
    expect(emitted).toHaveLength(3);
    expect(() => m.notice('no_such_kind', null)).toThrow('unknown sync notice kind: no_such_kind');
  });

  it('notice materializes a book in flow mode, and an unresolvable name takes a null id', async () => {
    const m = createSyncMock(ON, {}, { emit: () => {}, findId: () => undefined });
    expect((await statusOf(m)).book).toBeNull();
    m.notice('case_folder', 'Research file');
    const s = await statusOf(m);
    expect(s.book?.key_notices).toEqual([{ kind: 'case_folder', home: 'row', name: 'Research file', node_id: null }]);
  });

  it('a flow that moves the account patches the pushed snapshot', async () => {
    const m = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } });
    const c = call(m);
    expect((await statusOf(m)).account).toMatchObject({ kit_pending: false });
    await c('sync_signup_start');
    await c('sync_signup_finish', { login: { kind: 'username', value: FRESH_LOGIN }, password: MOCK_PASSWORD });
    expect((await statusOf(m)).account).toMatchObject({ kit_pending: true });
    await c('sync_kit_done');
    await c('sync_signout');
    expect((await statusOf(m)).account).toBeNull();
  });

  it('an identical push emits nothing (Rust publishes only on change)', async () => {
    const emitted: unknown[] = [];
    const m = createSyncMock(
      ON,
      { sync: { book: 'synced', account: 'trial' } },
      { emit: (_e, p) => emitted.push(p), findId: () => undefined },
    );
    m.push('stop-410');
    expect(emitted).toHaveLength(1);
    m.push('stop-410');
    expect(emitted).toHaveLength(1);
    m.push('stop-410', { lastSettledMsAgo: 1000 });
    expect(emitted).toHaveLength(2);
  });

  it('counts files, not notices: one per home and name, each nameless notice once', async () => {
    const m = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } }, { emit: () => {}, findId: () => undefined });
    m.notice('broken_local', 'Same Title');
    m.notice('locked_path', 'Same Title');
    m.notice('locked_path', null);
    m.notice('locked_path', null);
    m.notice('unreadable_file', 'Other');
    const s = await statusOf(m);
    expect(s.book?.key_notices).toHaveLength(5);
    expect(s.book?.counts).toEqual([{ home: 'row', n: 4 }]);
  });

  it('only a non-research doc takes a notice id (folders, research notes, and entries take none)', () => {
    expect(takesNoticeId({ kind: 'doc' })).toBe(true);
    expect(takesNoticeId({ kind: 'doc', research: false })).toBe(true);
    expect(takesNoticeId({ kind: 'folder' })).toBe(false);
    expect(takesNoticeId({ kind: 'doc', research: true })).toBe(false);
    expect(takesNoticeId({ kind: 'doc', codex: { kind: 'character' } })).toBe(false);
    expect(takesNoticeId(undefined)).toBe(false);
  });

  it('every seed composes named fixtures only (M7: an unknown or invented shape fails)', async () => {
    const named = stateFixtures as Record<string, SyncSnapshot>;
    const clone = <T>(v: T): T => structuredClone(v);
    const trialView = clone(named['stop-426'].account!.view!);
    trialView.trial_until = MOCK_T0 + 12 * 86_400_000;
    trialView.delete_on = trialView.trial_until + 14 * 86_400_000;
    const main = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } });
    expect(await statusOf(main)).toEqual({
      ...clone(named['synced']),
      account: { view: trialView, kit_pending: false, keys_store: 'keychain', kit_saved_day: null },
    });
    const ro = createSyncMock(ON, { sync: { book: 'synced', account: 'read_only' } });
    expect((await statusOf(ro)).account?.view).toEqual(named['stop-402'].account!.view!);
    const out = createSyncMock(ON, { sync: { book: 'synced' } });
    const outs = await statusOf(out);
    expect(outs.account).toBeNull();
    expect(outs.book).toEqual(named['keys-signed_out'].book!);
    const off = createSyncMock(ON, { sync: { stop: '410', run: 'off' } });
    const offs = await statusOf(off);
    expect(offs.run).toEqual({ kind: 'off', reason: 'other_window' });
    expect(offs.book).toBeNull();
    expect(offs.stop).toBe(named['stop-410'].stop);
    const fresh = createSyncMock(ON, { sync: { run: 'off', offReason: 'not_started', book: 'synced', account: 'trial' } });
    const freshs = await statusOf(fresh);
    expect(freshs.run).toEqual({ kind: 'off', reason: 'not_started' });
    expect(freshs.book).toBeNull();
    expect(freshs.bound).toBe(true);
    expect(freshs.account?.view).toEqual(trialView);
    for (const seed of [
      { stop: '999' },
      { book: 'half' },
      { run: 'paused' },
      { offReason: 'on_fire' },
      { account: 'active' },
      { account: 'root' },
      { devices: 9 },
      { devices: -1 },
      { billing: 3 },
      { checkout: 'yes' },
      { customer: 1 },
      { keysStore: 'file' },
      { kitPending: 'soon' },
      { kitSaved: 1 },
      { sizes: 'half' },
      { kitPending: true, kitSaved: true },
    ])
      expect(() => createSyncMock(ON, { sync: seed as never }), JSON.stringify(seed)).toThrow(/^unknown sync seed/);
  });

  it("the account seeds' dates stand at T0 (3a-2 fix)", async () => {
    const trial = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } });
    const trialView = (await statusOf(trial)).account?.view!;
    expect(trialView.state).toBe('trial');
    expect(trialView.trial_until).toBeGreaterThan(MOCK_T0);
    expect(trialView.delete_on).toBe(trialView.trial_until + 14 * 86_400_000);
    const ro = createSyncMock(ON, { sync: { book: 'synced', account: 'read_only' } });
    const roView = (await statusOf(ro)).account?.view!;
    expect(roView.state).toBe('read_only');
    expect(roView.paid_until!).toBeLessThan(MOCK_T0);
    expect(roView.delete_on).toBeGreaterThan(MOCK_T0);
  });

  it('push carries an account notice override, or throws (3a-2 fix)', async () => {
    const m = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } });
    const c = call(m);
    expect((await statusOf(m)).account?.view?.notice).toBeNull();
    m.push('stop-426', { notice: { code: 'breach_warning', day: '2027-01-05', act_by: '2027-02-01' } });
    expect((await statusOf(m)).account?.view?.notice).toEqual({
      code: { kind: 'breach_warning' },
      day: '2027-01-05',
      act_by: '2027-02-01',
    });
    m.push('stop-402', { notice: { code: 'breach_warning', day: '2027-01-05', act_by: '2027-02-01' } });
    expect((await c<SyncAccount>('sync_account')).view?.notice?.code).toEqual({ kind: 'breach_warning' });
    m.push('stop-402', { notice: { code: 'heavy_use', day: '2054-11-02', act_by: '2054-11-15' } });
    expect((await statusOf(m)).account?.view?.notice).toEqual({
      code: { kind: 'heavy_use' },
      day: '2054-11-02',
      act_by: '2054-11-15',
    });
    expect((await c<SyncAccount>('sync_account')).view?.notice?.code).toEqual({ kind: 'heavy_use' });
    m.push('stop-402', { notice: { code: 'future_9', day: '2027-01-05', act_by: null } });
    expect((await statusOf(m)).account?.view?.notice?.code).toEqual({ kind: 'other', code: 'future_9' });
    expect(() => m.push('synced', { notice: { code: 'held', day: '2027-01-05', act_by: null } })).toThrow(
      'push notice needs an account view: synced',
    );
    expect(() => m.push('stop-426', { notice: { code: '', day: '2027-01-05', act_by: null } })).toThrow('push notice is not a notice');
    expect(() => m.push('stop-426', { notice: { code: 'held', day: 'soon', act_by: null } })).toThrow('push notice is not a notice');
  });
});

describe('mock sync account lane (3a-2)', () => {
  const statusOf = (m: ReturnType<typeof createSyncMock>) => call(m)<SyncSnapshot>('sync_status');

  it('a seeded sign-in answers the account lane with the named view', async () => {
    const m = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } });
    const c = call(m);
    const account = await c<SyncAccount>('sync_account');
    expect(account.present).toBe(true);
    expect(account.view?.state).toBe('trial');
    expect(account.unavailable).toBeNull();
    const devices = await c<SyncDevices>('sync_devices');
    expect(devices.kind).toBe('listed');
    if (devices.kind === 'listed') {
      expect(devices.devices).toHaveLength(2);
      expect(devices.devices.filter((d) => d.this)).toHaveLength(1);
    }
    const billing = await c<SyncBilling>('sync_billing');
    expect(billing.kind).toBe('listed');
    if (billing.kind === 'listed') expect(billing.rows).toHaveLength(2);
  });

  it('the devices and billing seeds slice the listed fixtures; 0 lists none', async () => {
    const full = createSyncMock(ON, { sync: { account: 'trial' } });
    expect(((await call(full)<SyncDevices>('sync_devices')) as { kind: string; devices: unknown[] }).devices).toHaveLength(2);
    const one = createSyncMock(ON, { sync: { account: 'trial', devices: 1 } });
    const listed = (await call(one)<SyncDevices>('sync_devices')) as { kind: string; devices: { this: boolean }[] };
    expect(listed.devices).toHaveLength(1);
    expect(listed.devices[0].this).toBe(true);
    const none = createSyncMock(ON, { sync: { account: 'trial', devices: 0, billing: 0 } });
    const c = call(none);
    expect(((await c<SyncDevices>('sync_devices')) as { kind: string; devices: unknown[] }).devices).toEqual([]);
    expect(((await c<SyncBilling>('sync_billing')) as { kind: string; rows: unknown[] }).rows).toEqual([]);
  });

  it('checkout false hides the offer in the view and in the opener; customer false has no billing', async () => {
    const m = createSyncMock(ON, { sync: { account: 'trial', checkout: false, customer: false } });
    const c = call(m);
    expect((await c<SyncAccount>('sync_account')).view?.checkout).toBe(false);
    expect(await c<SyncOpen>('sync_checkout_open')).toEqual({ kind: 'hidden' });
    expect(await c<SyncOpen>('sync_portal_open')).toEqual({ kind: 'no_customer' });
    expect((await statusOf(m)).account?.view?.checkout).toBe(false);
  });

  it('keysStore prompt answers prompt; kitPending refuses sign-out and remove-this; kitSaved reads the mock day', async () => {
    const m = createSyncMock(ON, { sync: { account: 'trial', keysStore: 'prompt', kitPending: true } });
    const c = call(m);
    expect(await statusOf(m)).toMatchObject({ account: { kit_pending: true, keys_store: 'prompt', kit_saved_day: null } });
    expect((await c<SyncAccount>('sync_account')).keys_store).toBe('prompt');
    expect(await c<SyncSignout>('sync_signout')).toEqual({ kind: 'kit_pending' });
    const listed = (await c<SyncDevices>('sync_devices')) as { kind: string; devices: { id: string; this: boolean }[] };
    const thisId = listed.devices.find((d) => d.this)!.id;
    expect(await c('sync_device_remove', { id: thisId })).toEqual({ kind: 'kit_pending' });
    expect((await statusOf(m)).account).not.toBeNull();
    const saved = createSyncMock(ON, { sync: { account: 'trial', kitSaved: true } });
    expect(await call(saved)<SyncSnapshot>('sync_status')).toMatchObject({
      account: { kit_pending: false, kit_saved_day: MOCK_KIT_DAY },
    });
  });

  it('the sizes seed names its case; by default a synced book reads both, else none', async () => {
    const numbers = fixtures.replies.sync_sizes as { book: number; history: number };
    for (const [seed, want] of [
      ['both', numbers],
      ['no-book', { book: null, history: numbers.history }],
      ['no-history', { book: numbers.book, history: null }],
      ['none', { book: null, history: null }],
    ] as const) {
      const m = createSyncMock(ON, { sync: { account: 'trial', sizes: seed } });
      expect(await call(m)<SyncSizes>('sync_sizes'), seed).toEqual(want);
    }
    const book = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } });
    expect(await call(book)<SyncSizes>('sync_sizes')).toEqual(numbers);
    const bare = createSyncMock(ON, { sync: { account: 'trial' } });
    expect(await call(bare)<SyncSizes>('sync_sizes')).toEqual({ book: null, history: null });
  });

  it('push adopts the pushed account; pushes and flows keep devices', async () => {
    const m = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } });
    const c = call(m);
    await c('sync_device_label', { id: (fixtures.replies.sync_devices.listed.devices as { id: string }[])[1].id, label: 'Laptop' });
    m.push('stop-402');
    expect((await c<SyncAccount>('sync_account')).view?.state).toBe('read_only');
    const listed = (await c<SyncDevices>('sync_devices')) as { kind: string; devices: { label: string | null }[] };
    expect(listed.devices[1].label).toBe('Laptop');
    expect(await c<SyncOpen>('sync_checkout_open')).toEqual({ kind: 'opened' });
    m.push('keys-signed_out');
    await expect(c('sync_devices')).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('sync_account lands its view in the pushed snapshot and emits it', async () => {
    const emitted: unknown[] = [];
    const m = createSyncMock(ON, { sync: { stop: 'quota' } }, { emit: (_e, p) => emitted.push(p), findId: () => undefined });
    expect((await statusOf(m)).account?.view).toBeNull();
    const account = await call(m)<SyncAccount>('sync_account');
    expect(account.present).toBe(true);
    expect(account.view?.state).toBe('trial');
    expect((await statusOf(m)).account?.view?.state).toBe('trial');
    expect(emitted).toHaveLength(1);
  });

  it('under a 401 or 426 the account lane answers as Rust does (3a-2 fix)', async () => {
    for (const stop of ['401', '401-deleted', '426'] as const) {
      const emitted: unknown[] = [];
      const m = createSyncMock(ON, { sync: { stop } }, { emit: (_e, p) => emitted.push(p), findId: () => undefined });
      const c = call(m);
      expect(await c<SyncAccount>('sync_account'), stop).toEqual({
        present: true,
        view: null,
        kit_pending: false,
        keys_store: 'keychain',
        unavailable: 'stopped',
      });
      expect((await statusOf(m)).account?.view?.state ?? null, stop).toBe(stop === '426' ? 'trial' : null);
      expect(emitted, stop).toHaveLength(0);
      await expect(c('sync_devices'), stop).rejects.toMatchObject({ kind: 'busy' });
      await expect(c('sync_device_label', { id: 'x', label: 'y' }), stop).rejects.toMatchObject({ kind: 'busy' });
      await expect(c('sync_device_remove', { id: 'other' }), stop).rejects.toMatchObject({ kind: 'busy' });
      await expect(c('sync_redeem', { code: MOCK_CODES.valid }), stop).rejects.toMatchObject({ kind: 'busy' });
      await expect(c('sync_billing'), stop).rejects.toMatchObject({ kind: 'busy' });
      await expect(c('sync_portal_open'), stop).rejects.toMatchObject({ kind: 'busy' });
      await expect(c('sync_checkout_open'), stop).rejects.toMatchObject({ kind: 'busy' });
      const thisId = (fixtures.replies.sync_devices.listed.devices as { id: string; this: boolean }[]).find((d) => d.this)!.id;
      expect(await c('sync_device_remove', { id: thisId }), stop).toEqual({ kind: 'removed' });
      expect((await statusOf(m)).account, stop).toBeNull();
    }
    const m = createSyncMock(ON, { sync: { stop: '401' } });
    const c = call(m);
    expect(await c<SyncSignout>('sync_signout')).toEqual({ kind: 'signed_out', revoked: false, keys_removed: true });
    expect((await statusOf(m)).account).toBeNull();
  });

  it('the answer table: refused, hidden, and keys_unavailable, each one-shot', async () => {
    const m = createSyncMock(ON, { sync: { account: 'trial' } });
    const c = call(m);
    m.answer('sync_portal_open', 'refused');
    expect(await c<SyncOpen>('sync_portal_open')).toEqual({ kind: 'refused' });
    expect(await c<SyncOpen>('sync_portal_open')).toEqual({ kind: 'opened' });
    m.answer('sync_checkout_open', 'hidden');
    expect(await c<SyncOpen>('sync_checkout_open')).toEqual({ kind: 'hidden' });
    expect(await c<SyncOpen>('sync_checkout_open')).toEqual({ kind: 'opened' });
    m.answer('sync_checkout_open', 'refused');
    expect(await c<SyncOpen>('sync_checkout_open')).toEqual({ kind: 'refused' });
    for (const cmd of ['sync_devices', 'sync_device_label', 'sync_device_remove', 'sync_redeem', 'sync_billing', 'sync_portal_open'] as const) {
      m.answer(cmd, 'keys_unavailable');
      const args = cmd === 'sync_device_label' ? { id: 'x', label: 'y' } : cmd === 'sync_device_remove' ? { id: 'x' } : cmd === 'sync_redeem' ? { code: MOCK_CODES.valid } : {};
      expect(await c(cmd, args), cmd).toEqual({ kind: 'keys_unavailable' });
    }
    expect(() => m.answer('sync_devices', 'refused')).toThrow('answer not mocked: sync_devices refused');
    expect(() => m.answer('sync_status', 'reject')).toThrow('answer not mocked: sync_status reject');
    const out = createSyncMock(ON);
    const oc = call(out);
    out.answer('sync_devices', 'keys_unavailable');
    await expect(oc('sync_devices')).rejects.toMatchObject({ kind: 'invalid' });
    await oc('sync_signup_start');
    await oc('sync_signup_finish', { login: { kind: 'username', value: MOCK_LOGIN }, password: MOCK_PASSWORD });
    expect(await oc('sync_devices')).toEqual({ kind: 'keys_unavailable' });
    expect(((await oc<SyncDevices>('sync_devices')) as { kind: string }).kind).toBe('listed');
  });

  it("sync_account's unavailable arms answer no view with the reason set", async () => {
    for (const unavailable of ['offline', 'stopped', 'keys_unavailable'] as const) {
      const m = createSyncMock(ON, { sync: { account: 'trial', keysStore: 'prompt', kitPending: true } });
      const c = call(m);
      m.answer('sync_account', unavailable);
      expect(await c<SyncAccount>('sync_account')).toEqual({
        present: true,
        view: null,
        kit_pending: unavailable === 'keys_unavailable' ? false : true,
        keys_store: 'keychain',
        unavailable,
      });
      expect((await c<SyncAccount>('sync_account')).view?.state).toBe('trial');
    }
  });

  it("sync_account's view arms keep the view with the reason, and signed_out answers present false (3a-2 fix)", async () => {
    for (const [arm, unavailable] of [
      ['offline_with_view', 'offline'],
      ['stopped_with_view', 'stopped'],
    ] as const) {
      const emitted: unknown[] = [];
      const m = createSyncMock(ON, { sync: { stop: 'quota' } }, { emit: (_e, p) => emitted.push(p), findId: () => undefined });
      const c = call(m);
      m.answer('sync_account', arm);
      const account = await c<SyncAccount>('sync_account');
      expect(account.present).toBe(true);
      expect(account.view?.state).toBe('trial');
      expect(account.unavailable).toBe(unavailable);
      expect((await statusOf(m)).account?.view?.state).toBe('trial');
      expect(emitted).toHaveLength(1);
      expect((await c<SyncAccount>('sync_account')).unavailable).toBeNull();
    }
    const m = createSyncMock(ON, { sync: { account: 'trial' } });
    const c = call(m);
    m.answer('sync_account', 'signed_out');
    expect(await c<SyncAccount>('sync_account')).toEqual({
      present: false,
      view: null,
      kit_pending: false,
      keys_store: 'keychain',
      unavailable: null,
    });
    expect((await c<SyncAccount>('sync_account')).present).toBe(true);
    const s = createSyncMock(ON, { sync: { book: 'synced' } });
    const sc = call(s);
    s.answer('sync_account', 'signed_out');
    expect((await sc<SyncAccount>('sync_account')).present).toBe(false);
    s.push('stop-402');
    expect((await sc<SyncAccount>('sync_account')).view?.state).toBe('read_only');
  });

  it('checkout is held per account, so a hidden answer never hides Subscribe (3a-2 fix)', async () => {
    const m = createSyncMock(ON, { sync: { account: 'trial' } });
    const c = call(m);
    expect((await c<SyncAccount>('sync_account')).view?.checkout).toBe(true);
    m.answer('sync_checkout_open', 'hidden');
    expect(await c<SyncOpen>('sync_checkout_open')).toEqual({ kind: 'hidden' });
    expect((await c<SyncAccount>('sync_account')).view?.checkout).toBe(true);
    expect((await statusOf(m)).account?.view?.checkout).toBe(true);
  });

  it("answer(cmd, 'reject') fails the next call as io; the page reads it as unreachable", async () => {
    const m = createSyncMock(ON, { sync: { book: 'synced', account: 'trial' } });
    const c = call(m);
    m.answer('sync_devices', 'reject');
    await expect(c('sync_devices')).rejects.toMatchObject({ kind: 'io' });
    expect(((await c<SyncDevices>('sync_devices')) as { kind: string }).kind).toBe('listed');
    m.answer('sync_sizes', 'reject');
    await expect(c('sync_sizes')).rejects.toMatchObject({ kind: 'io' });
    m.answer('sync_signout', 'reject');
    await expect(c('sync_signout')).rejects.toMatchObject({ kind: 'busy' });
  });

  it('sign-out answers its flag pairs, and still signs out', async () => {
    for (const [arm, revoked, keysRemoved] of [
      [undefined, true, true],
      ['not_revoked', false, true],
      ['keys_left', true, false],
      ['not_revoked_keys_left', false, false],
    ] as const) {
      const m = createSyncMock(ON, { sync: { account: 'trial' } });
      const c = call(m);
      if (arm) m.answer('sync_signout', arm);
      expect(await c<SyncSignout>('sync_signout'), arm ?? 'plain').toEqual({ kind: 'signed_out', revoked, keys_removed: keysRemoved });
      expect((await statusOf(m)).account, arm ?? 'plain').toBeNull();
    }
    const m = createSyncMock(ON, { sync: { account: 'trial' } });
    m.answer('sync_signout', 'keys_unavailable');
    expect(await call(m)<SyncSignout>('sync_signout')).toEqual({ kind: 'keys_unavailable' });
    expect((await statusOf(m)).account).not.toBeNull();
  });

  it('a months code moves paid time, a trial code moves trial days only, and the view feeds on', async () => {
    const m = createSyncMock(ON, { sync: { account: 'trial' } });
    const c = call(m);
    const before = (await c<SyncAccount>('sync_account')).view!;
    const months = (await c<SyncRedeem>('sync_redeem', { code: MOCK_CODES.valid })) as { kind: string; account: typeof before };
    expect(months.kind).toBe('redeemed');
    expect(months.account.paid_until).toBe(MOCK_REDEEM_PAID_UNTIL);
    expect(months.account.trial_until).toBe(before.trial_until);
    expect(months.account.code_until).toBe(MOCK_REDEEM_PAID_UNTIL);
    expect(months.account.state).toBe('active');
    expect(months.account.delete_on).toBe(MOCK_REDEEM_PAID_UNTIL + 90 * 86_400_000);
    const trial = (await c<SyncRedeem>('sync_redeem', { code: MOCK_TRIAL_CODE })) as { kind: string; account: typeof before };
    expect(trial.kind).toBe('redeemed');
    expect(trial.account.trial_until).toBe(MOCK_REDEEM_TRIAL_UNTIL);
    expect(trial.account.paid_until).toBe(MOCK_REDEEM_PAID_UNTIL);
    expect(trial.account.code_until).toBe(MOCK_REDEEM_PAID_UNTIL);
    expect(trial.account.state).toBe('active');
    expect(((await c<SyncAccount>('sync_account')).view!).paid_until).toBe(MOCK_REDEEM_PAID_UNTIL);
    expect((await statusOf(m)).account?.view?.trial_until).toBe(MOCK_REDEEM_TRIAL_UNTIL);
  });

  it('a redeem on read_only activates and lifts the 402 (3a-2 fix)', async () => {
    const m = createSyncMock(ON, { sync: { stop: '402' } });
    const c = call(m);
    expect((await statusOf(m)).stop).toBe('read_only');
    const months = (await c<SyncRedeem>('sync_redeem', { code: MOCK_CODES.valid })) as {
      kind: string;
      account: { state: string; paid_until: number; code_until: number; delete_on: number };
    };
    expect(months.kind).toBe('redeemed');
    expect(months.account.state).toBe('active');
    expect(months.account.paid_until).toBe(MOCK_REDEEM_PAID_UNTIL);
    expect(months.account.code_until).toBe(MOCK_REDEEM_PAID_UNTIL);
    expect(months.account.delete_on).toBe(MOCK_REDEEM_PAID_UNTIL + 90 * 86_400_000);
    expect((await statusOf(m)).stop).toBeNull();
    expect((await statusOf(m)).account?.view?.state).toBe('active');
    const t = createSyncMock(ON, { sync: { stop: '402' } });
    const tc = call(t);
    const landed = (await tc<SyncRedeem>('sync_redeem', { code: MOCK_TRIAL_CODE })) as {
      kind: string;
      account: { state: string; trial_until: number; code_until: null; delete_on: number };
    };
    expect(landed.kind).toBe('redeemed');
    expect(landed.account.state).toBe('trial');
    expect(landed.account.trial_until).toBe(MOCK_REDEEM_TRIAL_UNTIL);
    expect(landed.account.code_until).toBeNull();
    expect(landed.account.delete_on).toBe(MOCK_REDEEM_TRIAL_UNTIL + 14 * 86_400_000);
    expect((await statusOf(t)).stop).toBeNull();
  });

  it('opened() records every opener call; holdSync waits for releaseSync', async () => {
    const m = createSyncMock(ON, { sync: { account: 'trial' } });
    const c = call(m);
    expect(m.opened()).toEqual([]);
    await c('sync_portal_open');
    m.answer('sync_checkout_open', 'refused');
    await c('sync_checkout_open');
    expect(m.opened()).toEqual(['sync_portal_open', 'sync_checkout_open']);
    expect(() => m.holdSync('nope')).toThrow('hold not mocked: nope');
    m.holdSync('sync_redeem');
    let settled = false;
    const pending = c('sync_redeem', { code: 'KALEM-zzz' }).then(
      (r) => ({ settled: (settled = true), reply: r }),
      (e) => ({ settled: (settled = true), reply: e }),
    );
    await new Promise((r) => setTimeout(r, 20));
    expect(settled).toBe(false);
    m.releaseSync();
    const done = await pending;
    expect(settled).toBe(true);
    expect(done.reply).toEqual({ kind: 'code_unknown' });
    expect(await c('sync_redeem', { code: 'KALEM-zzz' })).toEqual({ kind: 'code_unknown' });
  });

  it("dropDevice stales the list: the next fetch shrinks, a save for it is gone", async () => {
    const m = createSyncMock(ON, { sync: { account: 'trial' } });
    const c = call(m);
    const ids = (fixtures.replies.sync_devices.listed.devices as { id: string }[]).map((d) => d.id);
    m.dropDevice(ids[1]);
    const listed = (await c<SyncDevices>('sync_devices')) as { kind: string; devices: { id: string }[] };
    expect(listed.devices.map((d) => d.id)).toEqual([ids[0]]);
    expect(await c('sync_device_label', { id: ids[1], label: 'Late' })).toEqual({ kind: 'gone' });
  });

  it('flows publish: sign-out emits, a read emits nothing', async () => {
    const emitted: unknown[] = [];
    const m = createSyncMock(ON, { sync: { account: 'trial' } }, { emit: (_e, p) => emitted.push(p), findId: () => undefined });
    const c = call(m);
    await c('sync_status');
    await c('sync_devices');
    expect(emitted).toEqual([]);
    await c('sync_signout');
    expect(emitted).toHaveLength(1);
    expect((emitted[0] as SyncSnapshot).account).toBeNull();
    await c('sync_signout');
    expect(emitted).toHaveLength(1);
  });
});

it('dates the default sign-up notices relative to T0', async () => {
  const m = createSyncMock(ON, {}, { emit: vi.fn(), findId: () => undefined });
  const day = (offset: number) => new Date(MOCK_T0 + offset * 86_400_000).toISOString().slice(0, 10);
  const { notices } = await call(m)<SyncNotices>('sync_notices');
  expect(notices).toEqual([
    { ...fixtures.replies.sync_notices.notices[0], published_on: day(-1), effective_on: day(17) },
    { ...fixtures.replies.sync_notices.notices[1], published_on: day(-1), effective_on: day(0), dismissed: false },
  ]);
});

it('checks stale notices after 24 hours even when the revision is unchanged', async () => {
  const m = createSyncMock(ON, { sync: { account: 'trial', notices: [] } }, { emit: vi.fn(), findId: () => undefined });
  const c = call(m);
  const before = await c('sync_notices');
  m.advanceNoticeClock(24 * 3_600_000);
  expect(await c('sync_notices')).toEqual(before);
  m.publishNotice({ id: 'new', severity: 'info', effective_on: 0 });
  expect(await c('sync_notices')).toEqual(before);
  m.advanceNoticeClock(3_600_000);
  expect(await c('sync_notices')).toMatchObject({ notices: [{ id: 'new' }] });
});

it('publishes service notices by id and caches links without changing the Sync snapshot', async () => {
  const emit = vi.fn();
  const saveDismissals = vi.fn();
  const m = createSyncMock(ON, { sync: { account: 'trial', notices: [] } }, {
    emit,
    findId: () => undefined,
    saveDismissals,
  });
  const c = call(m);
  const snapshot = await c('sync_status');
  const before = await c('sync_notices');
  const notice = { id: 'new-prices', severity: 'change', effective_on: 2, has_link: true } as const;
  m.publishNotice(notice);
  await expect(c('sync_notice_open', { id: notice.id })).resolves.toEqual({ kind: 'unknown' });
  m.advanceNoticeClock(3_599_999);
  expect(await c('sync_notices')).toEqual(before);
  m.advanceNoticeClock(1);
  const published = await c('sync_notices');
  expect(published).not.toEqual(before);
  m.publishNotice(notice);
  expect(await c('sync_notices')).toEqual(published);
  m.answer('sync_notice_open', 'refused');
  await expect(c('sync_notice_open', { id: notice.id })).resolves.toEqual({ kind: 'refused' });
  await expect(c('sync_notice_open', { id: notice.id })).resolves.toEqual({ kind: 'opened' });
  m.answer('sync_notice_dismiss', 'reject');
  await expect(c('sync_notice_dismiss', { id: notice.id })).rejects.toMatchObject({ kind: 'io' });
  expect(await c('sync_notices')).toEqual(published);
  await c('sync_notice_dismiss', { id: notice.id });
  await c('sync_notice_dismiss', { id: notice.id });
  expect(saveDismissals).toHaveBeenCalledExactlyOnceWith({ [MOCK_LOGIN]: [notice.id] });
  expect(await c('sync_notices')).toMatchObject({ notices: [{ id: notice.id, dismissed: true }] });
  expect(await c('sync_status')).toEqual(snapshot);
  expect(emit).not.toHaveBeenCalled();
});

it('replays numbered join outcomes from the Rust worker', async () => {
  const root = '/mock/books/open';
  const m = createSyncMock(ON, { sync: {
    account: 'trial', books: [{ title: 'Kitab', here: null, on: false, projectId: 'open-project' }],
  } }, { emit: vi.fn(), findId: () => undefined, openBook: () => ({ root, title: 'Kitab', id: 'open-project' }) });
  const c = call(m);
  await c('sync_enable', { root });
  const first = await c<SyncSnapshot>('sync_status');
  m.projectClosed();
  await c('sync_enable', { root });
  await c('sync_answer', { id: first.ask!.id, choice: 'join' });
  expect(await c('sync_status')).toMatchObject({
    answer_done: { question: 1, submission: 0, result: 'refused_stale' },
    ask: { question: 2 },
  });
  const firstId = first.ask?.id;
  const secondId = (await c<SyncSnapshot>('sync_status')).ask?.id;
  if (firstId?.kind !== 'join_existing' || secondId?.kind !== 'join_existing') {
    throw new Error('expected two discovery handles');
  }
  expect(firstId.handle).not.toBe(secondId.handle);
  const handles: Record<string, string> = {
    'discovery-1-1': firstId.handle,
    'discovery-1-2': secondId.handle,
  };
  for (const { args, reply, snapshot } of answerTranscript) {
    const id = { ...args.id, handle: handles[args.id.handle] };
    expect(await c('sync_answer', { ...args, id })).toEqual(reply);
    const ask = snapshot.ask && {
      ...snapshot.ask, id: { ...snapshot.ask.id, handle: handles[snapshot.ask.id.handle] },
    };
    expect(await c('sync_status')).toMatchObject({ ...snapshot, ask });
  }
});

it('accepts a 3b join caller that echoes the entire scoped ID', async () => {
  const root = '/mock/books/open';
  const m = createSyncMock(ON, { sync: {
    account: 'trial', firstSyncAfterJoin: true, books: [{ title: 'Kitab', here: null, on: false, projectId: 'open-project' }],
  } }, { emit: vi.fn(), findId: () => undefined, openBook: () => ({ root, title: 'Kitab', id: 'open-project' }) });
  const c = call(m);
  await c('sync_enable', { root });
  const { ask } = await c<SyncSnapshot>('sync_status');
  expect(await c('sync_answer', { id: ask!.id, choice: 'join' })).toBeNull();
  expect(await c('sync_status')).toMatchObject({
    ask: null, enable: { kind: 'reopen' },
    answer_done: { question: 1, submission: 0, result: 'accepted' },
  });
  m.projectOpened(root);
  expect(await c('sync_status')).toMatchObject({
    ask: { kind: 'first_sync', question: 2, cover: { kind: 'history_off' } },
    answer_done: { question: 1, submission: 0, result: 'accepted' },
  });
});

it('replays numbered vault answers from the Rust worker', async () => {
  const root = '/mock/books/open';
  for (const run of vaultAnswerTranscript) {
    const m = createSyncMock(ON, { sync: { account: 'trial' } }, {
      emit: vi.fn(), findId: () => undefined, openBook: () => ({ root, title: 'Kitab' }),
    });
    const c = call(m);
    m.push(run.fixture);
    if (run.reopen) {
      m.projectClosed();
      expect((await c<SyncSnapshot>('sync_status')).ask).toBeNull();
      m.projectOpened('/mock/books/other');
      expect((await c<SyncSnapshot>('sync_status')).ask).toBeNull();
      m.projectOpened(root);
    }
    expect((await c<SyncSnapshot>('sync_status')).ask).toEqual(run.initial);
    for (const row of run.rows) {
      expect(await c('sync_answer', row.args)).toBeNull();
      expect(await c('sync_status')).toMatchObject(row.snapshot);
    }
  }
});

it('clears bulk titles on respawn and refuses an answer from the previous worker', async () => {
  const root = '/mock/books/open';
  const m = createSyncMock(ON, { sync: { account: 'trial' } }, {
    emit: vi.fn(), findId: () => undefined, openBook: () => ({ root, title: 'Kitab' }),
  });
  const c = call(m);
  m.push('ask-bulk');
  const before = await c<SyncSnapshot>('sync_status');
  expect(before.ask?.kind).toBe('bulk_delete');
  expect(before.ask?.kind === 'bulk_delete' && before.ask.titles.length).toBeGreaterThan(0);
  m.respawn();
  const after = await c<SyncSnapshot>('sync_status');
  expect(after.ask).toMatchObject({ kind: 'bulk_delete', question: 1, titles: [] });

  const args = { id: after.ask!.id, question: after.ask!.question, choice: 'keep_them', submission: 1 };
  await c('sync_answer', { ...args, workerSession: before.worker_session });
  expect(await c('sync_status')).toMatchObject({ answer_done: { result: 'refused_stale' } });
  await c('sync_answer', { ...args, workerSession: after.worker_session, submission: 2 });
  expect(await c('sync_status')).toMatchObject({ ask: null, answer_done: { result: 'accepted' } });
});

describe('binding captured at open', () => {
  const root = SAMPLE_ROOT;
  const cases = [
    ['root-open-on', 'matching_on'],
    ['root-open-off', 'off'],
    ['root-open-other', 'mismatched'],
    ['root-open-delayed', 'off'],
  ] as const;

  const wired = (sync: NonNullable<ConstructorParameters<typeof MockBackend>[1]>['sync']) => {
    const config = { ...ON, sync };
    const backend = new MockBackend(undefined, config);
    const mock = createSyncMock(config, { sync }, {
      emit: () => {}, findId: () => undefined,
      openBook: () => backend.open ? { root: backend.open.root, title: backend.open.info.title, id: backend.open.info.id, open: backend.openContext } : null,
      setBinding: (root, projectId, binding) => backend.setBinding(root, projectId, binding),
    });
    backend.syncOpenBinding = (path, id) => mock.bindingAtOpen(path, id);
    return { backend, mock, config };
  };

  it.each(cases)('%s keeps its decision through enable and a root check', async (rootOpen, binding) => {
    const { backend, mock, config } = wired({ rootOpen, account: 'trial' });
    await backend.handle('project_open', { path: root });
    const captured = { ...backend.openContext! };
    expect(captured.binding).toBe(binding);
    const c = call(mock);
    const checked = vi.fn();
    const checking = c('sync_root_check', { root }).then((reply) => {
      checked();
      return reply;
    });
    await c('sync_enable', { root, allowUpload: true });
    expect(backend.openContext).toEqual(captured);
    expect(checked).toHaveBeenCalledTimes(rootOpen === 'root-open-delayed' ? 0 : 1);
    mock.releaseSync();
    expect(await checking).toEqual({ tool: 'nextcloud' });
    expect(await c('sync_root_warning', { instance: captured.instance, suppress: false }))
      .toEqual({ open: captured, suppressed: false });
    if (binding !== 'matching_on') {
      await expect(c('sync_root_warning', { instance: captured.instance, suppress: true })).rejects.toMatchObject({ kind: 'invalid' });
    }
    await backend.handle('project_open', { path: root });
    expect(backend.openContext).toEqual({ instance: expect.any(String), binding: 'matching_on' });
    expect(backend.openContext!.instance).not.toBe(captured.instance);
    const restored = new MockBackend(undefined, config);
    expect(restored.restore(backend.dump(), config)).toBe(true);
    expect(restored.openContext?.binding).toBe('matching_on');
  });

  it.each([
    [true, undefined, 'matching_on'],
    [false, undefined, 'off'],
    [true, 'another-project', 'mismatched'],
  ] as const)('captures an ordinary pre-bound book (%s, %s)', async (on, projectId, binding) => {
    const seed = { account: 'trial', books: [{ title: 'Bound book', here: root, on, projectId }] } as const;
    const { backend, config } = wired(seed);
    await backend.handle('project_open', { path: root });
    expect(backend.openContext?.binding).toBe(binding);
    const restored = wired(seed).backend;
    expect(restored.restore(backend.dump(), config)).toBe(true);
    expect(restored.openContext?.binding).toBe(binding);
  });

  it('keeps suppression separate by root and retries a failed save', async () => {
    let path = root;
    const open = { instance: 'open-a', binding: 'matching_on' } as const;
    let fail = true;
    let keys: string[] = [];
    const hooks = {
      emit: () => {}, findId: () => undefined,
      openBook: () => ({ root: path, title: 'Lantern Ferry', id: 'lantern-id', open }),
      saveRootWarnings: (next: string[]) => {
        if (fail) throw new Error('disk would not save');
        keys = next;
      },
    };
    const c = call(createSyncMock(ON, {}, hooks));
    await expect(c('sync_root_warning', { instance: open.instance, suppress: true })).rejects.toMatchObject({ kind: 'io' });
    expect(await c('sync_root_warning', { instance: open.instance, suppress: false })).toMatchObject({ suppressed: false });
    fail = false;
    expect(await c('sync_root_warning', { instance: open.instance, suppress: true })).toMatchObject({ suppressed: true });
    const reopened = call(createSyncMock(ON, { rootWarnings: keys }, hooks));
    expect(await reopened('sync_root_warning', { instance: open.instance, suppress: false })).toMatchObject({ suppressed: true });
    path = '/books/another-copy';
    expect(await reopened('sync_root_warning', { instance: open.instance, suppress: false })).toMatchObject({ suppressed: false });
  });

  it('scopes sync_most_synced by bindingNonce to the open book without rewriting other books', async () => {
    const hooks = {
      emit: () => {},
      findId: () => undefined,
      openBook: () => ({ root, title: 'Lantern Ferry', id: 'lantern-id' }),
    };
    const m = createSyncMock(
      ON,
      {
        sync: {
          book: 'synced',
          account: 'trial',
          mostSynced: {
            today: [],
            week: [
              { book: 'Second Novel', file: 'Looping Note', count: 31 },
              { book: 'Lantern Ferry', file: 'The Pier at Dawn', count: 2 },
            ],
          },
        },
      },
      hooks,
    );
    const c = call(m);
    const snap = await c<SyncSnapshot>('sync_status');
    const nonce = snap.book?.binding_nonce;
    expect(nonce).toBeTruthy();

    const accountWide = await c<{ today: unknown[]; week: { book: string; file: string; count: number }[] }>('sync_most_synced');
    expect(accountWide.week).toHaveLength(2);
    expect(accountWide.week[0]).toMatchObject({ book: 'Second Novel', file: 'Looping Note', count: 31 });

    const openBookOnly = await c<{ today: unknown[]; week: { book: string; file: string; count: number }[] }>('sync_most_synced', {
      bindingNonce: nonce,
    });
    expect(openBookOnly.week).toEqual([{ book: 'Lantern Ferry', file: 'The Pier at Dawn', count: 2 }]);
  });
});
