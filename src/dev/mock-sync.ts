import type { ProjectOpenContext } from '../lib/ipc/types/ProjectOpenContext';
import type { RootWarning } from '../lib/ipc/types/RootWarning';
import conflictCases from '../../src-tauri/tests/fixtures/contract/conflict-open.json';
import syncArgs from '../lib/ipc/sync-args.json';
import { SYNC_COMMANDS, type SyncCommandName } from '../lib/ipc/types/sync-commands';
import { SYNC_STATUS } from '../lib/ipc/types/events';
import type { SyncAccount } from '../lib/ipc/types/SyncAccount';
import type { SyncAccountDelete } from '../lib/ipc/types/SyncAccountDelete';
import type { SyncAccountState } from '../lib/ipc/types/SyncAccountState';
import type { SyncAccountView } from '../lib/ipc/types/SyncAccountView';
import type { ErrorKind } from '../lib/ipc/types/ErrorKind';
import type { SyncAsk } from '../lib/ipc/types/SyncAsk';
import type { SyncEnable } from '../lib/ipc/types/SyncEnable';
import type { SyncFetch } from '../lib/ipc/types/SyncFetch';
import type { SyncRootCheck } from '../lib/ipc/types/SyncRootCheck';
import type { SyncRootTool } from '../lib/ipc/types/SyncRootTool';
import type { SyncBook } from '../lib/ipc/types/SyncBook';
import type { SyncBookRemove } from '../lib/ipc/types/SyncBookRemove';
import type { SyncBooks } from '../lib/ipc/types/SyncBooks';
import type { SyncChallengePoll } from '../lib/ipc/types/SyncChallengePoll';
import type { SyncChallengeStart } from '../lib/ipc/types/SyncChallengeStart';
import type { SyncDevice } from '../lib/ipc/types/SyncDevice';
import type { SyncDeviceLabel } from '../lib/ipc/types/SyncDeviceLabel';
import type { SyncDeviceRemove } from '../lib/ipc/types/SyncDeviceRemove';
import type { SyncDevices } from '../lib/ipc/types/SyncDevices';
import type { SyncBilling } from '../lib/ipc/types/SyncBilling';
import type { SyncBillingRow } from '../lib/ipc/types/SyncBillingRow';
import type { SyncHome } from '../lib/ipc/types/SyncHome';
import type { SyncKeyKind } from '../lib/ipc/types/SyncKeyKind';
import type { SyncKeysRetry } from '../lib/ipc/types/SyncKeysRetry';
import type { SyncKeysStore } from '../lib/ipc/types/SyncKeysStore';
import type { SyncKit } from '../lib/ipc/types/SyncKit';
import type { SyncLimitDevice } from '../lib/ipc/types/SyncLimitDevice';
import type { SyncLogin } from '../lib/ipc/types/SyncLogin';
import type { SyncNotice } from '../lib/ipc/types/SyncNotice';
import type { SyncNotices } from '../lib/ipc/types/SyncNotices';
import type { SyncOpen } from '../lib/ipc/types/SyncOpen';
import type { SyncPassword } from '../lib/ipc/types/SyncPassword';
import type { SyncRecoverBegin } from '../lib/ipc/types/SyncRecoverBegin';
import type { SyncRecoverFinish } from '../lib/ipc/types/SyncRecoverFinish';
import type { SyncRedeem } from '../lib/ipc/types/SyncRedeem';
import type { SyncReportContext } from '../lib/ipc/types/SyncReportContext';
import type { SyncRotate } from '../lib/ipc/types/SyncRotate';
import type { SyncRoundKind } from '../lib/ipc/types/SyncRoundKind';
import type { SyncSignin } from '../lib/ipc/types/SyncSignin';
import type { SyncSignout } from '../lib/ipc/types/SyncSignout';
import type { SyncSignup } from '../lib/ipc/types/SyncSignup';
import type { SyncSizes } from '../lib/ipc/types/SyncSizes';
import type { SyncMostSynced } from '../lib/ipc/types/SyncMostSynced';
import type { SyncSnapshot } from '../lib/ipc/types/SyncSnapshot';
import type { SyncStrength } from '../lib/ipc/types/SyncStrength';
import {
  MockOnlineHistory,
  type MockOnlineHistoryConfig,
  type OnlineHistoryDocHooks,
} from './mock-sync-history';
import fixtures from './sync-fixtures.json';
import stateFixtures from './sync-state-fixtures.json';
import strengthTable from './sync-strength.json';

export const MOCK_LOGIN = 'layang-layang';
export const MOCK_TAKEN_LOGIN = 'taken-reader';
export const MOCK_LIMIT_LOGIN = 'limit-reader';
export const MOCK_PASSWORD = 'hujan-gerimis-pagi-42';
export const MOCK_LIMIT_PASSWORD = 'hujan-deras-malam-43';
export const MOCK_CODES = { valid: 'KALEM-VALID-1', used: 'KALEM-USED-1', notApplicable: 'KALEM-NOTA-1' };
export const MOCK_TRIAL_CODE = 'KALEM-TRIAL-1';
export const MOCK_T0 = 1_800_000_000_000;
const DAY_MS = 86_400_000;
export const MOCK_REDEEM_PAID_UNTIL = MOCK_T0 + 90 * DAY_MS;
export const MOCK_REDEEM_TRIAL_UNTIL = MOCK_T0 + 30 * DAY_MS;

const clone = <T>(v: T): T => structuredClone(v);

function normaliseKit(text: string): string {
  return text
    .replace(/[\s-]/g, '')
    .toUpperCase()
    .replace(/I|L/g, '1')
    .replace(/O/g, '0');
}

function kitWellFormed(text: string): boolean {
  return /^[0-9A-HJKMNP-TV-Z]{28}$/.test(normaliseKit(text));
}

function reaccount(view: SyncAccountView): void {
  if (view.paid_until !== null && MOCK_T0 < view.paid_until) view.state = 'active';
  else if (MOCK_T0 < view.trial_until) view.state = 'trial';
  else view.state = 'read_only';
  view.delete_on =
    view.state === 'trial'
      ? view.trial_until + 14 * DAY_MS
      : (view.paid_until ?? view.trial_until) + (view.paid_until !== null ? 90 : 14) * DAY_MS;
}

function displayLogin(login: string): string {
  if (!/^\d+$/.test(login)) return login;
  return login.replace(/(\d{4})(?=\d)/g, '$1 ');
}

interface MockAccount {
  login: string;
  password: string;
  liveKit: string | null;
  pending: boolean;
  unconfirmed: boolean;
  savedDay: string | null;
  store: SyncKeysStore;
  view: SyncAccountView;
}

export const MOCK_KIT_DAY = '2027-01-15';

type SyncStateName = keyof typeof stateFixtures;
const namedStates = stateFixtures as Record<SyncStateName, SyncSnapshot>;

export interface MockNotice {
  id: string;
  severity: SyncNotice['severity'];
  effective_on: number;
  has_link?: boolean;
  dismissed?: boolean;
}

type BookJob = 'sync_enable' | 'sync_disable' | 'sync_fetch_book' | 'sync_answer';
type EnableOutcome = Extract<SyncEnable, { kind: 'idle' | 'reopen' | 'elsewhere' }> | { kind: 'failed'; error: ErrorKind };
type FetchOutcome = { kind: 'ready' | 'elsewhere' } | { kind: 'failed'; error: ErrorKind };

export interface SyncMockSeed {
  books?: readonly (Pick<SyncBook, 'title' | 'here' | 'on'> & Partial<Pick<SyncBook, 'unreadable'>> & { projectId?: string })[];
  syncRoot?: SyncRootTool | null;
  rootOpen?: keyof typeof conflictCases.roots;
  rootOpenPath?: string;
  conflict?: keyof typeof conflictCases.conflicts;
  conflictArrival?: 'initial' | 'fresh';
  firstSyncAfterJoin?: boolean;
  otherAccount?: boolean;
  book?: 'none' | 'synced';
  stop?: '401' | '401-deleted' | '402' | '426' | 'held' | '410' | 'day' | 'quota' | 'near-cap' | 'no-resend' | 'offline' | 'persist-full';
  run?: 'running' | 'off';
  offReason?: 'other_window' | 'no_lock_support' | 'not_started';
  account?: 'out' | 'trial' | 'read_only';
  devices?: number;
  billing?: number;
  checkout?: boolean;
  notices?: readonly MockNotice[];
  customer?: boolean;
  keysStore?: 'keychain' | 'prompt';
  kitPending?: boolean;
  kitSaved?: boolean;
  sizes?: 'both' | 'no-book' | 'no-history' | 'none';
  mostSynced?: 'sample' | 'week-only' | 'empty' | SyncMostSynced;
  keychainOk?: boolean;
  onlineHistory?: MockOnlineHistoryConfig;
}

export function takesNoticeId(node: { kind: string; research?: boolean; codex?: unknown } | undefined): boolean {
  return !!node && node.kind === 'doc' && !node.research && node.codex == null;
}

export interface SyncMockHooks {
  emit: (event: string, payload: unknown) => void;
  findId: (title: string) => string | undefined;
  openBook?: () => { root: string; title: string; id?: string; open?: ProjectOpenContext | null } | null;
  setBinding?: (root: string, projectId: string, binding: ProjectOpenContext['binding']) => void;
  saveRootWarnings?: (keys: string[]) => void;
  stageDownload?: (root: string, title: string, projectId: string | null) => boolean;
  saveDismissals?: (byAccount: Record<string, string[]>) => void;
  onlineHistory?: Omit<OnlineHistoryDocHooks, 'findId'>;
}

export interface SyncPushOverrides {
  lastSettledMsAgo?: number;
  backgroundRound?: true;
  observedGeneration?: number;
  bulkTitleLimit?: number;
  bulkCounts?: { scenes: number; folders: number } | null;
  backoffMs?: number;
  firstSyncCount?: number;
  firstSyncOversize?: number;
  book?: Partial<Pick<NonNullable<SyncSnapshot['book']>,
    'book_bytes' | 'hosted_usage' | 'history_inventory' | 'history_wait' |
    'history_restart' | 'thinning_until' | 'flush_refused'>> & {
      history_publication?: Partial<NonNullable<SyncSnapshot['book']>['history_publication']>;
    };
  expiredTrialUntil?: number;
  notice?: { code: string; day: string; act_by: string | null };
}

const KEY_HOME: Record<SyncKeyKind, SyncHome> = {
  first_sync_protection: 'row',
  held_rewrite: 'row',
  held_rewrite_own: 'row',
  broken_local: 'row',
  unparseable: 'row',
  repaired_from_vault: 'toast',
  unsafe_name: 'row',
  case_twins: 'row',
  folder_merge: 'row',
  renamed_to_free: 'row',
  case_folder: 'row',
  held_normaliser: 'row',
  locked_path: 'row',
  unreadable_file: 'row',
  frozen_behind_held: 'row',
  occupied_target: 'row',
  claim_waits_held: 'row',
  merge_waits_held: 'row',
  rename_waits_held: 'row',
  unplaced: 'row',
  deferred: 'row',
  shadowed: 'row',
  unopenable: 'row',
  blob_parked: 'row',
  parked_sends_nothing: 'log_only',
  different_book: 'sheet',
  remote_lost_object: 'sheet',
  kept_file_waits_bytes: 'sheet',
  stash_to_kept: 'row',
  edit_beat_delete: 'log_only',
  kept_over_delete: 'log_only',
  kept_ours_copy: 'log_only',
  kept_synced: 'log_only',
  kept_old_id: 'log_only',
  claim_waits_layout: 'log_only',
  rename_waits_key: 'log_only',
  merge_waits_bytes: 'log_only',
  merge_waits_parked: 'log_only',
  delete_waits_behind: 'log_only',
  contradicted_waits_fetch: 'log_only',
  stash_home: 'log_only',
  placed_after_grace: 'log_only',
  ident_joined: 'log_only',
  uploaded_again: 'log_only',
  first_sync_info: 'first_sync_line',
  old_copy: 'log_only',
  failed_apply: 'row',
  needs_update: 'row',
  history_wait: 'row',
  older_copy: 'row',
};
const ROUND_HOME: Record<SyncRoundKind, SyncHome> = {
  stale_version: 'log_only',
  old_copy: 'log_only',
  fetch412: 'log_only',
  key_missed_fetch: 'log_only',
  file_stale_rescan: 'log_only',
  lost_write_resend: 'log_only',
  push_failed_retry: 'log_only',
  apply_failed_retry: 'log_only',
  seal_failed: 'log_only',
  failed_apply: 'row',
  edge_paused: 'pill',
  writes_parked413: 'row',
  reads_parked_update: 'row_and_pill',
  relist_pause: 'pill_and_screen',
  history_evidence_capacity: 'row',
};
const ROUND_TEXT: Record<SyncRoundKind, string> = {
  stale_version: 'a version proved stale',
  old_copy: 'the storage served an old copy',
  fetch412: 'a 412-key fetched as missing',
  key_missed_fetch: 'a key missed its fetch',
  file_stale_rescan: 'a file went stale twice, rescanning',
  lost_write_resend: 'a write was lost, resending it',
  push_failed_retry: 'a push failed, retrying it',
  apply_failed_retry: 'an apply failed, retrying it',
  seal_failed: 'sealing failed, dropping the push',
  failed_apply: 'an apply failed persistently',
  edge_paused: 'sync paused',
  writes_parked413: 'writes parked until they fit',
  reads_parked_update: 'reads paused until the app updates',
  relist_pause: 'sync paused after too many relists',
  history_evidence_capacity: 'History evidence capacity reached',
};
const HOME_ORDER: SyncHome[] = ['log_only', 'row', 'toast', 'sheet', 'pill', 'row_and_pill', 'pill_and_screen', 'first_sync_line'];

const STOP_SEEDS: Record<NonNullable<SyncMockSeed['stop']>, SyncStateName> = {
  '401': 'stop-401',
  '401-deleted': 'stop-401-deleted',
  '402': 'stop-402',
  '426': 'stop-426',
  held: 'stop-held',
  '410': 'stop-410',
  day: 'limits-day',
  quota: 'limits-quota',
  'near-cap': 'limits-near-cap',
  'no-resend': 'pause-no_resend',
  offline: 'offline',
  'persist-full': 'persist-full',
};

const ANSWERABLE: Record<string, readonly string[]> = {
  sync_signup_finish: ['keys_not_saved', 'login_taken', 'login_invalid', 'closing', 'kdf_refused', 'too_weak', 'keys_unavailable'],
  sync_signin: ['kdf_refused', 'keys_unavailable'],
  sync_signin_replace: ['device_limit', 'kdf_refused', 'keys_unavailable'],
  sync_recover_finish: ['ticket', 'unknown', 'too_weak', 'keys_unavailable'],
  sync_password_change: ['kdf_refused', 'too_weak', 'keys_unavailable'],
  sync_recovery_rotate: ['kdf_refused', 'unknown', 'keys_unavailable'],
  sync_account_delete: ['kdf_refused', 'keys_unavailable'],
  sync_kit: ['unconfirmed', 'none'],
  sync_challenge_open: ['refused'],
  sync_legal_open: ['refused'],
  sync_account: ['offline', 'stopped', 'keys_unavailable', 'offline_with_view', 'stopped_with_view', 'signed_out'],
  sync_devices: ['keys_unavailable'],
  sync_device_label: ['keys_unavailable'],
  sync_device_remove: ['keys_unavailable'],
  sync_redeem: ['keys_unavailable'],
  sync_billing: ['keys_unavailable'],
  sync_signout: ['keys_unavailable', 'not_revoked', 'keys_left', 'not_revoked_keys_left'],
  sync_portal_open: ['keys_unavailable', 'refused'],
  sync_checkout_open: ['refused', 'hidden'],
  sync_notice_open: ['refused', 'unknown'],
  sync_books: ['partial', 'keys_unavailable'],
  sync_book_remove: ['gone', 'bad_credentials', 'kdf_refused', 'unknown', 'keys_unavailable'],
};
type StrengthCase = { login: string; password: string; score: number; strong: boolean };
const strengthCases = strengthTable.cases as StrengthCase[];
function strengthLogin(login: string): string {
  return /^[0-9]{16}$/.test(login) ? '#number' : login;
}
function passwordTooWeak(login: string, password: string): boolean {
  if (password.trim() === '') return true;
  const hit = strengthCases.find((c) => c.login === strengthLogin(login) && c.password === password);
  return hit !== undefined && !hit.strong;
}
const REJECTABLE: ReadonlySet<string> = new Set([
  'sync_account',
  'sync_devices',
  'sync_device_label',
  'sync_device_remove',
  'sync_redeem',
  'sync_billing',
  'sync_signout',
  'sync_sizes',
  'sync_most_synced',
  'sync_portal_open',
  'sync_checkout_open',
  'sync_notices',
  'sync_notice_dismiss',
  'sync_books',
  'sync_book_remove',
]);

export type StoredFirstSync = {
  root: string;
  account: string;
  ask: Extract<SyncAsk, { kind: 'first_sync' }>;
  book: SyncSnapshot['book'];
};

export function createSyncMock(
  config: { capabilities?: { sync?: boolean } } = {},
  opts: { customer?: boolean; checkoutOffered?: boolean; sync?: SyncMockSeed; noticeDismissals?: Record<string, string[]>; rootWarnings?: string[]; firstSync?: StoredFirstSync | null } = {},
  hooks: SyncMockHooks = { emit: () => {}, findId: () => undefined },
) {
  const on = config.capabilities?.sync ?? false;
  const syncSeed = opts.sync;
  const rootCase = syncSeed?.rootOpen ? conflictCases.roots[syncSeed.rootOpen] : null;
  const rootWarnings = new Set(opts.rootWarnings);
  const customer = syncSeed?.customer ?? opts.customer ?? true;
  const checkoutOffered = syncSeed?.checkout ?? opts.checkoutOffered ?? true;
  const view = clone(fixtures.replies.sync_signup_finish.signed_up.account) as SyncAccountView;
  const kitPool = [
    (fixtures.replies.sync_kit.some as { key: string }).key,
    'BBBB-BBBB-BBBB-BBBB-BBBB-BBBB-BBBB',
    'CCCC-CCCC-CCCC-CCCC-CCCC-CCCC-CCCC',
    'DDDD-DDDD-DDDD-DDDD-DDDD-DDDD-DDDD',
  ];
  let kits = 0;
  const mintKit = () => kitPool[kits++ % kitPool.length]!;
  const accounts = new Map<string, MockAccount>([
    [
      MOCK_LIMIT_LOGIN,
      { login: MOCK_LIMIT_LOGIN, password: MOCK_LIMIT_PASSWORD, liveKit: null, pending: false, unconfirmed: false, savedDay: null, store: 'keychain', view: clone(view) },
    ],
  ]);
  let current: string | null = null;
  let accountGeneration = 0;
  const changeAccount = (login: string | null): void => {
    current = login;
    accountGeneration++;
  };
  let challenge: { solved: boolean } | null = null;
  let recovering: string | null = null;
  let limit: { login: string; devices: SyncLimitDevice[] } | null = null;
  let hold: { login: string; password: string; orphaned: boolean; minted: boolean } | null = null;
  let failingKeys = 0;
  const answers = new Map<string, string>();
  const failures: { cmd: string; error: { kind: string; message: string } }[] = [];
  const saved: { path: string }[] = [];
  const opened: string[] = [];
  const namedCalls: { cmd: string; args: Record<string, unknown> }[] = [];

  const heldCmds = new Set<string>(rootCase?.delayed ? ['sync_root_check'] : []);
  let waiters: (() => void)[] = [];
  let nextHeldSizes: SyncSizes | null = null;
  let customMostSynced: SyncMostSynced | null = null;
  const onlineHistory = new MockOnlineHistory(syncSeed?.onlineHistory);
  const onlineHistoryHooks: OnlineHistoryDocHooks = {
    findId: hooks.findId,
    ...hooks.onlineHistory,
  };
  const fixtureMostSynced = () => clone(fixtures.replies.sync_most_synced) as SyncMostSynced;
  const resolveMostSynced = (): SyncMostSynced => {
    if (customMostSynced !== null) return clone(customMostSynced);
    const mode = syncSeed?.mostSynced ?? 'sample';
    if (mode === 'empty') return { today: [], week: [] };
    if (mode === 'week-only') return { today: [], week: fixtureMostSynced().week };
    if (mode === 'sample') return fixtureMostSynced();
    return clone(mode);
  };
  let heldWorker: BookJob | null = null;
  let queuedJobs: (() => void)[] = [];
  const listedDevices = clone(fixtures.replies.sync_devices.listed.devices) as SyncDevice[];
  const listedBilling = clone(fixtures.replies.sync_billing.listed.rows) as SyncBillingRow[];
  let devices: SyncDevice[] = [];
  let billing = clone(listedBilling);
  let nextHandle = 40;
  const alphabet = 'abcdefghijklmnopqrstuvwxyz234567';
  const mintHandle = (): string => {
    const suffix = (++nextHandle).toString(32).replace(/./g, (digit) => alphabet[Number.parseInt(digit, 32)]!);
    return `b${suffix.padStart(16, 'a')}`;
  };
  const initialBooks = syncSeed?.books
    ? syncSeed.books.map(({ projectId, ...book }) => {
      return { ...book, project_id: projectId ?? null, unreadable: book.unreadable ?? null, handle: mintHandle() };
    })
    : clone(fixtures.replies.sync_books.listed.books) as SyncBook[];
  for (const book of initialBooks) {
    if ((book.on && book.here === null) || (book.title === null) !== (book.unreadable !== null)) {
      throw new Error('impossible Sync books seed');
    }
  }
  const booksByAccount = new Map<string, SyncBook[]>([[MOCK_LOGIN, initialBooks]]);
  const removedHandles = new Map<string, string>();
  const accountBooks = (): SyncBook[] => {
    if (current === null) return [];
    let rows = booksByAccount.get(current);
    if (!rows) {
      rows = [];
      booksByAccount.set(current, rows);
    }
    return rows;
  };
  let enableOutcome: EnableOutcome | null = null;
  let disableFailure: ErrorKind | null = null;
  let joinFailure: ErrorKind | null = null;
  let workerSession = 1;
  let nextQuestion = 0;
  let lastRetryAt = -Infinity;
  let retryThrottled: number | undefined;
  let answerDone: SyncSnapshot['answer_done'] = null;
  let nextCover: Extract<SyncAsk, { kind: 'first_sync' }>['cover'] | null = null;
  let retainAskOnOpen = false;
  let namedQuestion: string | null = null;
  let workerStopped = false;
  let enableDone = 0;
  let enableRequest: string | undefined;
  let fetchDone = 0;
  let fetchOutcome: FetchOutcome | null = null;
  let join: { root: string; book: SyncBook; account: string; replaced?: SyncBook; recovering?: boolean } | null = null;
  let reopenRoot: string | null = null;
  const recoveryReopens = new Set<string>();
  let wrongBook: { root: string | null; account: string | null; status: SyncSnapshot['book'] } | null = null;
  let openGeneration = 0;
  let firstSyncRoot: string | null = null;
  let askRoot: string | null = null;
  let seededBookRoot: string | null = null;
  const noticeFixtures = fixtures.replies.sync_notices.notices as SyncNotice[];
  const noticeDate = (day: number) => new Date(MOCK_T0 + day * DAY_MS).toISOString().slice(0, 10);
  function serviceNotice(seed: MockNotice): SyncNotice {
    const template = noticeFixtures[seed.severity === 'urgent' ? 1 : 0]!;
    return {
      ...template,
      ...seed,
      published_on: noticeDate(Math.min(-1, seed.effective_on)),
      effective_on: noticeDate(seed.effective_on),
      has_link: seed.has_link ?? false,
      dismissed: seed.dismissed ?? false,
    };
  }
  const legalNotices = new Map([
    serviceNotice({ id: 'n-price', severity: 'change', effective_on: 17, has_link: true }),
    serviceNotice({ id: 'n-shutdown', severity: 'urgent', effective_on: 0 }),
  ].map((row) => [row.id, row]));
  const notices = new Map(syncSeed?.notices?.map(serviceNotice).map((row) => [row.id, row]));
  const hour = 3_600_000;
  let noticeNow = MOCK_T0;
  let noticeRevision = fixtures.replies.sync_notices.rev;
  let publication = 0;
  const dismissals = new Map(Object.entries(opts.noticeDismissals ?? {}));
  const noticeCache = new Map<string | null, { fetchedAt: number; rev: string; rows: Map<string, SyncNotice> }>();
  const thisDevice = (fixtures.replies.sync_devices.listed.devices as SyncDevice[]).find((d) => d.this)!;

  function err(kind: string, message: string): never {
    throw { kind, message };
  }
  const needAccount = (): MockAccount => {
    const account = current == null ? undefined : accounts.get(current);
    if (!account) err('invalid', 'sign in to Sync first');
    return account;
  };
  const holdBusy = (): void => {
    if (hold) err('busy', 'Sync holds unsaved keys: retry or discard them first');
  };
  const keychainDown = (): boolean => pushed?.keychain_ok === false;
  const adoptBlocked = (): boolean => {
    const live = current == null ? undefined : accounts.get(current);
    return !!live?.pending && !live.unconfirmed;
  };
  const takeAnswer = (cmd: string): string | undefined => {
    const arm = answers.get(cmd);
    if (arm === undefined) return undefined;
    answers.delete(cmd);
    if (arm === 'reject') {
      if (cmd === 'sync_signout') err('busy', 'injected busy');
      err('io', 'injected io');
    }
    return arm;
  };
  const laneStopped = (): boolean => pushed?.stop === 'unauthorized' || pushed?.stop === 'client_too_old';
  const stoppedBusy = (): never => err('busy', 'a 401 or 426 stop refuses it');
  let heldCheckout: { login: string; value: boolean } | null = null;
  const checkoutThroughHeld = (account: MockAccount): boolean => {
    if (!heldCheckout || heldCheckout.login !== account.login) heldCheckout = { login: account.login, value: checkoutOffered };
    account.view.checkout = heldCheckout.value;
    return heldCheckout.value;
  };
  const liveAccount = (): SyncAccountState | null => {
    const account = current == null ? undefined : accounts.get(current);
    return account
      ? { view: clone(account.view), kit_pending: account.pending, keys_store: account.store, kit_saved_day: account.savedDay }
      : null;
  };
  const snapshot = (): SyncSnapshot => {
    if (workerStopped) return {
      ...clone(namedStates['window-off']),
      run: { kind: 'off', reason: 'not_started' },
      worker_session: workerSession,
      bound: false,
    };
    const enableReply = { enable_done: enableDone, ...(retryThrottled === undefined ? {} : { retry_throttled: retryThrottled }), ...(enableRequest === undefined ? {} : { enable_request: enableRequest }) };
    if (pushed) {
      const next = clone(pushed);
      const instance = hooks.openBook?.()?.open?.instance;
      if (next.book?.book_instance === 'fixture-open' && instance) {
        next.book.book_instance = instance;
        next.book.binding_nonce = `fixture-binding:${workerSession}:${instance}`;
      }
      return { ...next, answer_done: answerDone, worker_session: workerSession, ...enableReply, fetch_done: fetchDone };
    }
    return {
      run: { kind: 'running' },
      worker_session: workerSession,
      stop: null,
      notice_code: null,
      account: liveAccount(),
      book: null,
      ask: null,
      answer_done: answerDone,
      enable: { kind: 'idle' },
      ...enableReply,
      fetch: { kind: 'idle' },
      fetch_done: fetchDone,
      limits_now: null,
      offline: false,
      bound: false,
      deleted_on: null,
      keychain_ok: true,
    };
  };

  const seedAccount = (kind: NonNullable<SyncMockSeed['account']>): SyncAccountState | null => {
    if (kind === 'out') return null;
    if (kind === 'trial' || kind === 'read_only') {
      const view = clone(namedStates[kind === 'trial' ? 'stop-426' : 'stop-402'].account!.view!);
      if (kind === 'trial') {
        view.trial_until = MOCK_T0 + 12 * DAY_MS;
        view.delete_on = view.trial_until + 14 * DAY_MS;
      }
      return {
        view,
        kit_pending: syncSeed?.kitPending ?? false,
        keys_store: syncSeed?.keysStore ?? 'keychain',
        kit_saved_day: syncSeed?.kitSaved ? MOCK_KIT_DAY : null,
      };
    }
    throw new Error(`unknown sync seed account: ${kind}`);
  };

  const OFF_REASONS: ReadonlySet<string> = new Set(['other_window', 'no_lock_support', 'not_started']);

  const seedBase = (seed: SyncMockSeed): SyncSnapshot => {
    if (seed.stop !== undefined && STOP_SEEDS[seed.stop] === undefined) throw new Error(`unknown sync seed stop: ${seed.stop}`);
    if (seed.book !== undefined && seed.book !== 'none' && seed.book !== 'synced') throw new Error(`unknown sync seed book: ${seed.book}`);
    if (seed.run !== undefined && seed.run !== 'running' && seed.run !== 'off') throw new Error(`unknown sync seed run: ${seed.run}`);
    if (seed.offReason !== undefined && !OFF_REASONS.has(seed.offReason)) throw new Error(`unknown sync seed off reason: ${seed.offReason}`);
    if (seed.devices !== undefined && (!Number.isInteger(seed.devices) || seed.devices < 0 || seed.devices > listedDevices.length))
      throw new Error(`unknown sync seed devices: ${seed.devices}`);
    if (seed.billing !== undefined && (!Number.isInteger(seed.billing) || seed.billing < 0 || seed.billing > listedBilling.length))
      throw new Error(`unknown sync seed billing: ${seed.billing}`);
    if (seed.checkout !== undefined && typeof seed.checkout !== 'boolean') throw new Error(`unknown sync seed checkout: ${seed.checkout}`);
    if (seed.customer !== undefined && typeof seed.customer !== 'boolean') throw new Error(`unknown sync seed customer: ${seed.customer}`);
    if (seed.keysStore !== undefined && seed.keysStore !== 'keychain' && seed.keysStore !== 'prompt')
      throw new Error(`unknown sync seed keysStore: ${seed.keysStore}`);
    if (seed.kitPending !== undefined && typeof seed.kitPending !== 'boolean') throw new Error(`unknown sync seed kitPending: ${seed.kitPending}`);
    if (seed.kitSaved !== undefined && typeof seed.kitSaved !== 'boolean') throw new Error(`unknown sync seed kitSaved: ${seed.kitSaved}`);
    if (seed.sizes !== undefined && seed.sizes !== 'both' && seed.sizes !== 'no-book' && seed.sizes !== 'no-history' && seed.sizes !== 'none')
      throw new Error(`unknown sync seed sizes: ${seed.sizes}`);
    if (seed.keychainOk !== undefined && typeof seed.keychainOk !== 'boolean')
      throw new Error(`unknown sync seed keychainOk: ${seed.keychainOk}`);
    if (seed.kitPending && seed.kitSaved) throw new Error('unknown sync seed kit: kitPending and kitSaved together');
    const s = clone(namedStates[seed.stop ? STOP_SEEDS[seed.stop] : 'synced']);
    if (!seed.stop) {
      if (seed.book !== 'synced') {
        s.book = null;
        s.bound = false;
      }
      s.account = seedAccount(seed.account ?? 'out');
      if (s.account === null && s.book !== null) s.book = clone(namedStates['keys-signed_out'].book!);
    } else if (seed.account !== undefined) {
      s.account = seedAccount(seed.account);
      if (s.account === null && s.book !== null) s.book = clone(namedStates['keys-signed_out'].book!);
    }
    if (seed.otherAccount && s.account) {
      s.book = clone(namedStates['keys-other_account'].book!);
      s.bound = true;
    }
    if (seed.run === 'off') {
      s.run = { kind: 'off', reason: seed.offReason ?? 'other_window' };
      s.book = null;
    }
    if (s.account && seed.checkout !== undefined && s.account.view) s.account.view.checkout = seed.checkout;
    if (s.account && seed.keysStore !== undefined) s.account.keys_store = seed.keysStore;
    if (s.account && seed.kitPending !== undefined) s.account.kit_pending = seed.kitPending;
    if (s.account && seed.kitSaved !== undefined) s.account.kit_saved_day = seed.kitSaved ? MOCK_KIT_DAY : null;
    if (seed.keychainOk !== undefined) s.keychain_ok = seed.keychainOk;
    return s;
  };

  let pushed: SyncSnapshot | null = syncSeed ? seedBase(syncSeed) : null;
  const adoptPushedAccount = (): void => {
    const a = pushed?.account;
    if (!a) {
      if (current !== null) changeAccount(null);
      return;
    }
    let live = current == null ? undefined : accounts.get(current);
    if (!live) {
      live = { login: MOCK_LOGIN, password: MOCK_PASSWORD, liveKit: null, pending: false, unconfirmed: false, savedDay: null, store: 'keychain', view: clone(view) };
      accounts.set(MOCK_LOGIN, live);
      changeAccount(MOCK_LOGIN);
    }
    if (a.view) live.view = clone(a.view);
    live.pending = a.kit_pending;
    live.store = a.keys_store;
    live.savedDay = a.kit_saved_day;
    if (live.pending && live.liveKit === null) live.liveKit = mintKit();
  };
  if (pushed?.account) {
    adoptPushedAccount();
    devices = clone(listedDevices).slice(0, syncSeed?.devices ?? listedDevices.length);
    billing = clone(listedBilling).slice(0, syncSeed?.billing ?? listedBilling.length);
  }
  let lastEmitted: string | null = JSON.stringify(snapshot());
  let answerAccount: string | null = current;
  let dismissedMissing: Extract<SyncAsk, { kind: 'remote_missing' }> | null = null;
  const savedAsks = new Map<string, { ask: SyncAsk; book: SyncSnapshot['book'] }>();
  const askKey = (account: string, root: string): string => JSON.stringify([account, root]);
  if (opts.firstSync) {
    const { account, root, ask, book } = opts.firstSync;
    savedAsks.set(askKey(account, root), { ask, book });
  }
  function restoreVaultAsk(ask: SyncAsk): SyncAsk {
    const restored = clone(ask);
    restored.question = ++nextQuestion;
    if (restored.kind === 'first_sync' && restored.cover.kind !== 'history_off') {
      restored.cover = { kind: 'unverified' };
      restored.covered = false;
      restored.uncovered = 0;
    }
    if (restored.kind === 'bulk_delete') restored.titles = [];
    return restored;
  }
  nextQuestion = pushed?.ask?.question ?? 0;
  function clearJoin(): void {
    join = null;
    if (pushed?.ask?.kind === 'join_existing') pushed.ask = null;
  }
  const emitSnapshot = (): void => {
    if (answerAccount !== current) {
      answerAccount = current;
      clearJoin();
      dismissedMissing = null;
      if (pushed) pushed.ask = null;
    }
    const next = JSON.stringify(snapshot());
    if (next === lastEmitted) return;
    lastEmitted = next;
    hooks.emit(SYNC_STATUS, clone(snapshot()));
  };
  const patchPushedAccount = (): void => {
    if (pushed) pushed.account = liveAccount();
  };
  const clearPaidStop = (): void => {
    const account = current == null ? undefined : accounts.get(current);
    if (pushed?.stop === 'read_only' && account && account.view.state !== 'read_only') pushed.stop = null;
  };

  const materialize = (): SyncSnapshot => {
    if (!pushed) {
      pushed = clone(namedStates['synced']);
      pushed.account = liveAccount();
      if (pushed.account === null) pushed.book = clone(namedStates['keys-signed_out'].book!);
    }
    if (!pushed.book) pushed.book = clone((pushed.account === null ? namedStates['keys-signed_out'] : namedStates['synced']).book!);
    return pushed;
  };

  function bookSnapshot(): SyncSnapshot {
    pushed ??= snapshot();
    return pushed;
  }

  function updateOpenBook(root: string, on: boolean): void {
    if (hooks.openBook?.()?.root !== root) return;
    const snap = bookSnapshot();
    snap.book = on ? clone(namedStates.synced.book) : null;
    snap.bound = on;
  }

  function enableBook(root: string, allowUpload: boolean): void {
    const snap = bookSnapshot();
    const opened = hooks.openBook?.();
    const forced = enableOutcome;
    enableOutcome = null;
    join = null;
    if (snap.ask?.kind === 'join_existing') snap.ask = null;
    if (forced?.kind === 'failed') {
      snap.enable = { kind: 'failed', error: { kind: forced.error, message: 'turning on failed' } };
      return;
    }
    if (forced?.kind === 'elsewhere') {
      snap.enable = { kind: 'elsewhere' };
      return;
    }
    if (!opened || opened.root !== root || current === null) {
      snap.enable = { kind: 'failed', error: { kind: current === null ? 'invalid' : 'no_project', message: 'cannot turn on Sync' } };
      return;
    }
    const books = accountBooks();
    const key = askKey(current, root);
    if (recoveryReopens.has(key)) {
      snap.enable = { kind: 'reopen' };
      return;
    }
    const linked = books.find((row) => row.here === root);
    const recovering = snap.book?.pause?.kind === 'different_book' || opened.open?.binding === 'mismatched';
    const bound = recovering ? undefined : linked;
    if (!bound && (laneStopped() || snap.stop === 'read_only')) {
      snap.enable = { kind: 'failed', error: { kind: 'busy', message: 'Sync has stopped' } };
      return;
    }
    const found = opened.id === undefined ? undefined
      : books.find((row) => row.project_id === opened.id && (!recovering || row !== linked));
    if (!bound && found && opened.id !== undefined && !forced) {
      join = { root, book: found, account: current, replaced: recovering ? linked : undefined, recovering };
      const question = ++nextQuestion;
      snap.ask = {
        kind: 'join_existing',
        id: { kind: 'join_existing', handle: mintHandle(), question, worker_session: workerSession },
        question, title: found.title ?? '', project_id: opened.id,
      };
      snap.enable = { kind: 'idle' };
      return;
    }
    if (!bound && !allowUpload) {
      snap.enable = { kind: 'needs_upload' };
      return;
    }
    if (recovering) {
      if (linked) {
        linked.here = null;
        linked.on = false;
      }
      books.push({ handle: mintHandle(), title: opened.title, project_id: opened.id ?? null, here: root, on: true, unreadable: null });
      recoveryReopens.add(key);
      if (opened.id !== undefined) hooks.setBinding?.(root, opened.id, 'matching_on');
      snap.enable = { kind: 'reopen' };
      snap.bound = false;
      return;
    }
    if (opened.id !== undefined) hooks.setBinding?.(root, opened.id, 'matching_on');
    if (bound) bound.on = true;
    else books.push({ handle: mintHandle(), title: opened.title, project_id: opened.id ?? null, here: root, on: true, unreadable: null });
    snap.enable = { kind: forced?.kind === 'reopen' ? 'reopen' : 'idle' };
    if (snap.enable.kind === 'reopen') reopenRoot = root;
    else updateOpenBook(root, true);
  }

  function fetchBook(handle: string, root: string): void {
    const snap = bookSnapshot();
    const book = accountBooks().find((row) => row.handle === handle);
    const forced = fetchOutcome;
    fetchOutcome = null;
    const failed = (kind: ErrorKind): SyncFetch => ({ kind: 'failed', root, error: { kind, message: 'download failed' } });
    if (forced?.kind === 'failed') snap.fetch = failed(forced.error);
    else if (!book) snap.fetch = failed('not_found');
    else if (!current) snap.fetch = failed('invalid');
    else if (laneStopped()) snap.fetch = failed('busy');
    else if (forced?.kind === 'elsewhere' || book.here !== null) snap.fetch = { kind: 'elsewhere', root };
    else if (book.unreadable !== null) snap.fetch = failed('format');
    else if (hooks.stageDownload && !hooks.stageDownload(root, book.title ?? '', book.project_id)) snap.fetch = failed('already_exists');
    else {
      book.here = root;
      book.on = true;
      reopenRoot = root;
      snap.fetch = { kind: 'ready', root };
    }
  }

  function dispatch(cmd: SyncCommandName, a: Record<string, unknown>): unknown {
    const s = (k: string) => a[k] as string;
    switch (cmd) {
      case 'sync_status':
        return snapshot();
      case 'sync_hint':
      case 'sync_focus':
        return null;
      case 'sync_retry': {
        const now = Date.now();
        if (now - lastRetryAt < 60_000) {
          retryThrottled = (retryThrottled ?? 0) + 1;
          emitSnapshot();
        } else {
          lastRetryAt = now;
        }
        return null;
      }
      case 'sync_root_check': {
        const root = s('root');
        if (!root || !/^(?:\/|[a-z]:[\\/]|\\\\)/i.test(root)) err('invalid', 'Expected an absolute book folder');
        const tool = syncSeed?.syncRoot !== undefined ? syncSeed.syncRoot : (rootCase && (!syncSeed?.rootOpenPath || syncSeed.rootOpenPath === root)
          ? rootCase.tool as SyncRootTool : null);
        return tool ? { tool } satisfies SyncRootCheck : null;
      }
      case 'sync_root_warning': {
        const book = hooks.openBook?.();
        if (!book?.open || book.open.instance !== s('instance')) err('no_project', 'This book is no longer open');
        const key = JSON.stringify([book.root, book.id]);
        if (a.suppress === true && book.open.binding !== 'matching_on') err('invalid', 'This open did not qualify');
        if (a.suppress === true && !rootWarnings.has(key)) {
          try {
            hooks.saveRootWarnings?.([...rootWarnings, key]);
          } catch {
            err('io', 'The warning setting could not be saved');
          }
          rootWarnings.add(key);
        }
        return { open: clone(book.open), suppressed: rootWarnings.has(key) } satisfies RootWarning;
      }
      case 'sync_enable':
        enableBook(s('root'), a.allowUpload === true);
        enableDone++;
        enableRequest = typeof a.request === 'string' ? a.request : undefined;
        return null;
      case 'sync_disable': {
        const snap = bookSnapshot();
        enableDone++;
        enableRequest = typeof a.request === 'string' ? a.request : undefined;
        const failure = disableFailure;
        disableFailure = null;
        if (failure) {
          snap.enable = { kind: 'failed', error: { kind: failure, message: 'turning off failed' } };
          return null;
        }
        const root = s('root');
        const book = accountBooks().find((row) => row.here === root);
        if (book) {
          book.on = false;
          const opened = hooks.openBook?.();
          if (opened?.root === root && opened.id !== undefined) hooks.setBinding?.(root, opened.id, 'off');
        }
        if (join?.root === root) {
          join = null;
          snap.ask = null;
        }
        if (current !== null) savedAsks.delete(askKey(current, root));
        if (askRoot === root) {
          snap.ask = null;
          askRoot = null;
          dismissedMissing = null;
        }
        updateOpenBook(root, false);
        snap.enable = { kind: 'idle' };
        return null;
      }
      case 'sync_answer': {
        const id = a.id as SyncAsk['id'] | undefined;
        const number = (value: unknown) => typeof value === 'number' ? value : undefined;
        const question = number(a.question) ?? (id?.kind === 'join_existing' ? id.question : undefined) ?? 0;
        const session = number(a.workerSession) ?? (id?.kind === 'join_existing' ? id.worker_session : undefined) ?? 0;
        const submission = number(a.submission) ?? 0;
        const snap = bookSnapshot();
        const ask = snap.ask;
        const choice = s('choice');
        answerDone = { question, submission, result: 'refused_stale' };
        if (!ask || ask.question !== question ||
            (askRoot !== null && hooks.openBook?.()?.root !== askRoot) ||
            session !== workerSession || current === null || current !== answerAccount) return null;
        if (ask.kind === 'join_existing' &&
            (id?.kind !== 'join_existing' || ask.id.kind !== 'join_existing' || id.handle !== ask.id.handle ||
              !join || join.account !== current ||
              hooks.openBook?.()?.root !== join.root)) return null;
        const eligible = {
          first_sync: ['keep_both', 'use_this', 'use_synced'],
          bulk_delete: ['keep_them', 'delete_them'],
          remote_missing: ['reupload', 'dismiss'],
          older_copy: ['upload_older', 'dismiss'],
          join_existing: ['join', 'cancel'],
        };
        const missingKeyValid = (id?.kind !== 'remote_missing' && id?.kind !== 'older_copy') ||
          (typeof id.key === 'string' && id.key.length === 28 && /^[fb]\/[a-z2-7]{25}[aeimquy4]$/.test(id.key));
        if (!id || !eligible[id.kind]?.includes(choice) || !missingKeyValid ||
            (ask.kind !== 'join_existing' && id.kind === 'join_existing')) {
          answerDone.result = 'refused_other';
          return null;
        }
        if (ask.kind !== id.kind ||
            (ask.id.kind === 'remote_missing' &&
              (id.kind !== 'remote_missing' || id.key !== ask.id.key)) ||
            (ask.id.kind === 'older_copy' &&
              (id.kind !== 'older_copy' || id.key !== ask.id.key))) return null;
        if (ask.kind === 'first_sync') {
          if (nextCover !== null) {
            ask.cover = nextCover;
            ask.covered = nextCover.kind === 'verified';
            ask.uncovered = nextCover.kind === 'oversize' ? nextCover.n : 0;
            nextCover = null;
          }
          if (choice === 'use_synced' && ask.cover.kind !== 'verified') {
            answerDone.result = 'refused_other';
            return null;
          }
        }
        if (askRoot !== null) savedAsks.delete(askKey(current, askRoot));
        answerDone.result = 'accepted';
        snap.ask = null;
        if (snap.book?.pause?.kind === ask.kind) snap.book.pause = null;
        if (ask.kind === 'remote_missing') dismissedMissing = choice === 'dismiss' ? ask : null;
        const pending = join;
        if (ask.kind !== 'join_existing' || !pending) return null;
        join = null;
        if (choice === 'cancel') return null;
        enableRequest = undefined;
        const failure = joinFailure;
        joinFailure = null;
        if (failure) {
          snap.enable = { kind: 'failed', error: { kind: failure, message: 'joining failed' } };
          return null;
        }
        if (pending.book.here && pending.book.here !== pending.root) {
          snap.enable = { kind: 'elsewhere' };
          return null;
        }
        if (pending.replaced) {
          pending.replaced.here = null;
          pending.replaced.on = false;
        }
        pending.book.here = pending.root;
        pending.book.on = true;
        if (pending.recovering) {
          recoveryReopens.add(askKey(current, pending.root));
          const opened = hooks.openBook?.();
          if (opened?.id !== undefined) hooks.setBinding?.(pending.root, opened.id, 'matching_on');
          snap.bound = false;
        } else reopenRoot = pending.root;
        if (syncSeed?.firstSyncAfterJoin) firstSyncRoot = pending.root;
        snap.enable = { kind: 'reopen' };
        return null;
      }
      case 'sync_fetch_book':
        fetchBook(s('book'), s('folder'));
        fetchDone++;
        return null;
      case 'sync_account': {
        const account = current == null ? undefined : accounts.get(current);
        if (!account) {
          if (answers.get('sync_account') === 'signed_out') answers.delete('sync_account');
          return {
            present: false,
            view: null,
            kit_pending: false,
            keys_store: 'keychain',
            unavailable: null,
          } satisfies SyncAccount;
        }
        if (laneStopped())
          return {
            present: true,
            view: null,
            kit_pending: account.pending,
            keys_store: 'keychain',
            unavailable: 'stopped',
          } satisfies SyncAccount;
        const arm = takeAnswer('sync_account');
        if (arm === 'signed_out')
          return {
            present: false,
            view: null,
            kit_pending: false,
            keys_store: 'keychain',
            unavailable: null,
          } satisfies SyncAccount;
        if (arm !== undefined) {
          const withView = arm === 'offline_with_view' || arm === 'stopped_with_view';
          const unavailable = (withView ? arm.slice(0, -'_with_view'.length) : arm) as SyncAccount['unavailable'];
          if (withView) {
            checkoutThroughHeld(account);
            patchPushedAccount();
          }
          return {
            present: true,
            view: withView ? clone(account.view) : null,
            kit_pending: arm === 'keys_unavailable' ? false : account.pending,
            keys_store: 'keychain',
            unavailable,
          } satisfies SyncAccount;
        }
        checkoutThroughHeld(account);
        patchPushedAccount();
        return {
          present: true,
          view: clone(account.view),
          kit_pending: account.pending,
          keys_store: account.store,
          unavailable: null,
        } satisfies SyncAccount;
      }
      case 'sync_devices': {
        needAccount();
        if (laneStopped()) stoppedBusy();
        if (takeAnswer('sync_devices') !== undefined) return { kind: 'keys_unavailable' } satisfies SyncDevices;
        return { kind: 'listed', devices: clone(devices) } satisfies SyncDevices;
      }
      case 'sync_device_label': {
        needAccount();
        if (laneStopped()) stoppedBusy();
        if (takeAnswer('sync_device_label') !== undefined) return { kind: 'keys_unavailable' } satisfies SyncDeviceLabel;
        const row = devices.find((d) => d.id === s('id'));
        if (!row) return { kind: 'gone' } satisfies SyncDeviceLabel;
        if (new TextEncoder().encode(s('label')).length > 900)
          return { kind: 'too_long' } satisfies SyncDeviceLabel;
        row.label = s('label');
        return { kind: 'ok' } satisfies SyncDeviceLabel;
      }
      case 'sync_device_remove': {
        const account = needAccount();
        if (s('id') === thisDevice.id) {
          if (takeAnswer('sync_device_remove') !== undefined) return { kind: 'keys_unavailable' } satisfies SyncDeviceRemove;
          if (account.pending) return { kind: 'kit_pending' } satisfies SyncDeviceRemove;
          changeAccount(null);
          patchPushedAccount();
          hold = null;
          return { kind: 'removed' } satisfies SyncDeviceRemove;
        }
        if (laneStopped()) stoppedBusy();
        if (takeAnswer('sync_device_remove') !== undefined) return { kind: 'keys_unavailable' } satisfies SyncDeviceRemove;
        devices = devices.filter((d) => d.id !== s('id'));
        return { kind: 'removed' } satisfies SyncDeviceRemove;
      }
      case 'sync_redeem': {
        const account = needAccount();
        if (laneStopped()) stoppedBusy();
        if (takeAnswer('sync_redeem') !== undefined) return { kind: 'keys_unavailable' } satisfies SyncRedeem;
        if (s('code') === MOCK_CODES.valid) {
          account.view.paid_until = Math.max(account.view.paid_until ?? 0, MOCK_REDEEM_PAID_UNTIL);
          account.view.code_until = account.view.paid_until;
          reaccount(account.view);
          clearPaidStop();
          patchPushedAccount();
          return { kind: 'redeemed', account: clone(account.view) } satisfies SyncRedeem;
        }
        if (s('code') === MOCK_TRIAL_CODE) {
          account.view.trial_until = Math.max(account.view.trial_until, MOCK_REDEEM_TRIAL_UNTIL);
          reaccount(account.view);
          clearPaidStop();
          patchPushedAccount();
          return { kind: 'redeemed', account: clone(account.view) } satisfies SyncRedeem;
        }
        if (s('code') === MOCK_CODES.used) return { kind: 'code_used' } satisfies SyncRedeem;
        if (s('code') === MOCK_CODES.notApplicable)
          return { kind: 'not_applicable' } satisfies SyncRedeem;
        return { kind: 'code_unknown' } satisfies SyncRedeem;
      }
      case 'sync_billing': {
        needAccount();
        if (laneStopped()) stoppedBusy();
        if (takeAnswer('sync_billing') !== undefined) return { kind: 'keys_unavailable' } satisfies SyncBilling;
        return { kind: 'listed', rows: clone(billing) } satisfies SyncBilling;
      }
      case 'sync_signout': {
        const account = current == null ? undefined : accounts.get(current);
        if (!account)
          return { kind: 'signed_out', revoked: false, keys_removed: true } satisfies SyncSignout;
        if (account.pending) return { kind: 'kit_pending' } satisfies SyncSignout;
        const arm = takeAnswer('sync_signout');
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncSignout;
        const stopped = laneStopped();
        changeAccount(null);
        patchPushedAccount();
        hold = null;
        recovering = null;
        limit = null;
        const revoked = !stopped && (arm === undefined || arm === 'keys_left');
        const keysRemoved = arm === undefined || arm === 'not_revoked';
        return { kind: 'signed_out', revoked, keys_removed: keysRemoved } satisfies SyncSignout;
      }
      case 'sync_signup_start':
        holdBusy();
        challenge = { solved: false };
        return {} satisfies SyncChallengeStart;
      case 'sync_challenge_poll':
        holdBusy();
        if (challenge === null) return { kind: 'gone' } satisfies SyncChallengePoll;
        if (!challenge.solved) return { kind: 'pending' } satisfies SyncChallengePoll;
        return { kind: 'passed' } satisfies SyncChallengePoll;
      case 'sync_signup_finish': {
        holdBusy();
        if (keychainDown()) return { kind: 'keys_unavailable' } satisfies SyncSignup;
        if (adoptBlocked()) return { kind: 'kit_pending' } satisfies SyncSignup;
        const login = a.login as SyncLogin | undefined;
        if (!login || typeof login.value !== 'string') err('invalid', 'a login is required');
        if (challenge === null) return { kind: 'no_challenge' } satisfies SyncSignup;
        if (login.value.trim() === '') return { kind: 'login_invalid' } satisfies SyncSignup;
        if (passwordTooWeak(login.value, s('password'))) return { kind: 'too_weak' } satisfies SyncSignup;
        if (login.value === MOCK_TAKEN_LOGIN || accounts.has(login.value))
          return { kind: 'login_taken' } satisfies SyncSignup;
        const noKeys = answers.get('sync_signup_finish') === 'keys_not_saved' || failingKeys > 0;
        if (noKeys) {
          answers.delete('sync_signup_finish');
          if (failingKeys > 0) failingKeys--;
          challenge = null;
          hold = { login: login.value, password: s('password'), orphaned: true, minted: true };
          return { kind: 'keys_not_saved' } satisfies SyncSignup;
        }
        const arm = takeAnswer('sync_signup_finish');
        if (arm === 'login_taken') return { kind: 'login_taken' } satisfies SyncSignup;
        if (arm === 'login_invalid') return { kind: 'login_invalid' } satisfies SyncSignup;
        if (arm === 'closing') return { kind: 'closing' } satisfies SyncSignup;
        if (arm === 'kdf_refused') return { kind: 'kdf_refused' } satisfies SyncSignup;
        if (arm === 'too_weak') return { kind: 'too_weak' } satisfies SyncSignup;
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncSignup;
        challenge = null;
        const account: MockAccount = {
          login: login.value,
          password: s('password'),
          liveKit: mintKit(),
          pending: true,
          unconfirmed: false,
          savedDay: null,
          store: 'keychain',
          view: clone(view),
        };
        account.view.checkout = checkoutOffered;
        accounts.set(login.value, account);
        changeAccount(login.value);
        patchPushedAccount();
        recovering = null;
        limit = null;
        devices = clone(fixtures.replies.sync_devices.listed.devices) as SyncDevice[];
        return { kind: 'signed_up', account: clone(account.view) } satisfies SyncSignup;
      }
      case 'sync_signin': {
        holdBusy();
        if (keychainDown()) return { kind: 'keys_unavailable' } satisfies SyncSignin;
        if (adoptBlocked()) return { kind: 'kit_pending' } satisfies SyncSignin;
        if (s('login') === MOCK_LIMIT_LOGIN && s('password') === MOCK_LIMIT_PASSWORD) {
          const held = clone(fixtures.replies.sync_signin.device_limit.devices) as SyncLimitDevice[];
          limit = { login: s('login'), devices: held };
          return { kind: 'device_limit', devices: clone(held) } satisfies SyncSignin;
        }
        const account = accounts.get(s('login'));
        if (!account || account.password !== s('password'))
          return { kind: 'bad_credentials' } satisfies SyncSignin;
        if (failingKeys > 0) {
          failingKeys--;
          hold = { login: s('login'), password: s('password'), orphaned: false, minted: false };
          return { kind: 'keys_not_saved' } satisfies SyncSignin;
        }
        const arm = takeAnswer('sync_signin');
        if (arm === 'kdf_refused') return { kind: 'kdf_refused' } satisfies SyncSignin;
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncSignin;
        changeAccount(s('login'));
        patchPushedAccount();
        recovering = null;
        limit = null;
        account.view.checkout = false;
        if (account.unconfirmed) {
          account.unconfirmed = false;
          account.pending = false;
        }
        return { kind: 'signed_in', account: clone(account.view) } satisfies SyncSignin;
      }
      case 'sync_signin_replace': {
        holdBusy();
        if (keychainDown()) return { kind: 'keys_unavailable' } satisfies SyncSignin;
        if (adoptBlocked()) return { kind: 'kit_pending' } satisfies SyncSignin;
        if (!limit) return { kind: 'invalid' } satisfies SyncSignin;
        const victim = limit.devices.find((d) => d.id === s('id'));
        if (!victim) return { kind: 'invalid' } satisfies SyncSignin;
        const account = accounts.get(limit.login)!;
        if (failingKeys > 0) {
          failingKeys--;
          hold = { login: limit.login, password: account.password, orphaned: false, minted: false };
          limit = null;
          return { kind: 'keys_not_saved' } satisfies SyncSignin;
        }
        const arm = takeAnswer('sync_signin_replace');
        if (arm === 'device_limit') {
          limit.devices = limit.devices.filter((d) => d.id !== s('id'));
          return { kind: 'device_limit', devices: clone(limit.devices) } satisfies SyncSignin;
        }
        if (arm === 'kdf_refused') return { kind: 'kdf_refused' } satisfies SyncSignin;
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncSignin;
        devices = [
          ...limit.devices
            .filter((d) => d.id !== s('id') && d.id !== thisDevice.id)
            .map((d) => ({ ...d, label: null as string | null, this: false }) as SyncDevice),
          { ...clone(thisDevice), label: null, this: true },
        ];
        changeAccount(limit.login);
        patchPushedAccount();
        recovering = null;
        limit = null;
        account.view.checkout = false;
        if (account.unconfirmed) {
          account.unconfirmed = false;
          account.pending = false;
        }
        return { kind: 'signed_in', account: clone(account.view) } satisfies SyncSignin;
      }
      case 'sync_recover_begin': {
        holdBusy();
        if (!kitWellFormed(s('recoveryKey'))) return { kind: 'key_invalid' } satisfies SyncRecoverBegin;
        const account = accounts.get(s('login'));
        if (
          !account ||
          account.liveKit === null ||
          normaliseKit(account.liveKit) !== normaliseKit(s('recoveryKey'))
        )
          return { kind: 'bad_credentials' } satisfies SyncRecoverBegin;
        recovering = s('login');
        return { kind: 'begun' } satisfies SyncRecoverBegin;
      }
      case 'sync_recover_finish': {
        holdBusy();
        if (keychainDown()) return { kind: 'keys_unavailable' } satisfies SyncRecoverFinish;
        if (recovering === null) return { kind: 'no_recovery' } satisfies SyncRecoverFinish;
        if (adoptBlocked()) return { kind: 'kit_pending' } satisfies SyncRecoverFinish;
        if (passwordTooWeak(recovering, s('newPassword'))) return { kind: 'too_weak' } satisfies SyncRecoverFinish;
        const account = accounts.get(recovering)!;
        if (failingKeys > 0) {
          failingKeys--;
          hold = { login: recovering, password: s('newPassword'), orphaned: true, minted: true };
          recovering = null;
          return { kind: 'keys_not_saved' } satisfies SyncRecoverFinish;
        }
        const arm = takeAnswer('sync_recover_finish');
        if (arm === 'ticket') {
          account.pending = false;
          recovering = null;
          return { kind: 'ticket' } satisfies SyncRecoverFinish;
        }
        if (arm === 'unknown') {
          account.password = s('newPassword');
          account.liveKit = mintKit();
          account.pending = true;
          account.unconfirmed = true;
          account.savedDay = null;
          recovering = null;
          return { kind: 'unknown' } satisfies SyncRecoverFinish;
        }
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncRecoverFinish;
        if (arm === 'too_weak') return { kind: 'too_weak' } satisfies SyncRecoverFinish;
        account.password = s('newPassword');
        account.liveKit = mintKit();
        account.pending = true;
        account.unconfirmed = false;
        account.savedDay = null;
        changeAccount(recovering);
        patchPushedAccount();
        recovering = null;
        limit = null;
        return { kind: 'finished', account: clone(account.view) } satisfies SyncRecoverFinish;
      }
      case 'sync_password_change': {
        holdBusy();
        const account = needAccount();
        if (passwordTooWeak(account.login, s('newPassword'))) return { kind: 'too_weak' } satisfies SyncPassword;
        if (account.password !== s('currentPassword'))
          return { kind: 'bad_credentials' } satisfies SyncPassword;
        const arm = takeAnswer('sync_password_change');
        if (arm === 'kdf_refused') return { kind: 'kdf_refused' } satisfies SyncPassword;
        if (arm === 'too_weak') return { kind: 'too_weak' } satisfies SyncPassword;
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncPassword;
        account.password = s('newPassword');
        return { kind: 'changed' } satisfies SyncPassword;
      }
      case 'sync_recovery_rotate': {
        holdBusy();
        const account = needAccount();
        if (account.pending) return { kind: 'kit_pending' } satisfies SyncRotate;
        if (account.password !== s('password'))
          return { kind: 'bad_credentials' } satisfies SyncRotate;
        const arm = takeAnswer('sync_recovery_rotate');
        if (arm === 'kdf_refused') return { kind: 'kdf_refused' } satisfies SyncRotate;
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncRotate;
        if (arm === 'unknown') {
          account.liveKit = mintKit();
          account.pending = true;
          account.unconfirmed = false;
          account.savedDay = null;
          patchPushedAccount();
          return { kind: 'unknown' } satisfies SyncRotate;
        }
        account.liveKit = mintKit();
        account.pending = true;
        account.unconfirmed = false;
        account.savedDay = null;
        patchPushedAccount();
        return { kind: 'rotated' } satisfies SyncRotate;
      }
      case 'sync_account_delete': {
        holdBusy();
        const account = needAccount();
        if (account.password !== s('password'))
          return { kind: 'bad_credentials' } satisfies SyncAccountDelete;
        const arm = takeAnswer('sync_account_delete');
        if (arm === 'kdf_refused') return { kind: 'kdf_refused' } satisfies SyncAccountDelete;
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncAccountDelete;
        accounts.delete(account.login);
        if (current === account.login) changeAccount(null);
        patchPushedAccount();
        recovering = null;
        limit = null;
        return { kind: 'deleted' } satisfies SyncAccountDelete;
      }
      case 'sync_kit': {
        if (hold) return null;
        const arm = takeAnswer('sync_kit');
        const account = current == null ? undefined : accounts.get(current);
        if (arm === 'none' || !account || !account.pending || account.liveKit === null) return null;
        return {
          login: displayLogin(account.login),
          key: account.liveKit,
          unconfirmed: arm === 'unconfirmed' || account.unconfirmed,
        } satisfies SyncKit;
      }
      case 'sync_kit_done': {
        if (hold) return null;
        const account = current == null ? undefined : accounts.get(current);
        if (account) {
          account.pending = false;
          account.unconfirmed = false;
          account.savedDay = MOCK_KIT_DAY;
          patchPushedAccount();
        }
        return null;
      }
      case 'sync_kit_save': {
        if (hold) err('invalid', 'no recovery kit waits to save');
        const account = current == null ? undefined : accounts.get(current);
        if (!account || !account.pending || account.liveKit === null)
          err('invalid', 'no recovery kit waits to save');
        const path = s('path');
        if (!path.startsWith('/') && !/^[A-Za-z]:[\\/]/.test(path))
          err('invalid', 'the kit saves to a plain file only');
        saved.push({ path });
        return null;
      }
      case 'sync_strength': {
        const hit = strengthCases.find(
          (c) => c.login === strengthLogin(s('login')) && c.password === s('password'),
        );
        if (hit) return { score: hit.score, strong: hit.strong } satisfies SyncStrength;
        err('internal', 'untabled strength input');
      }
      case 'sync_keys_retry': {
        if (!hold) return { kind: 'invalid' } satisfies SyncKeysRetry;
        if (s('choice') === 'discard') {
          const orphaned = hold.orphaned;
          if (orphaned) {
            const { login, password } = hold;
            const live = accounts.get(login);
            if (live) {
              live.password = password;
              live.liveKit = null;
              live.pending = false;
              live.unconfirmed = false;
              live.savedDay = null;
            } else {
              accounts.set(login, {
                login,
                password,
                liveKit: null,
                pending: false,
                unconfirmed: false,
                savedDay: null,
                store: 'keychain',
                view: clone(view),
              });
            }
          }
          hold = null;
          return { kind: 'discarded', orphaned } satisfies SyncKeysRetry;
        }
        if (adoptBlocked()) return { kind: 'kit_pending' } satisfies SyncKeysRetry;
        if (failingKeys > 0) {
          failingKeys--;
          err('io', 'the held keys were not saved');
        }
        const { login, password, minted } = hold;
        hold = null;
        const live = accounts.get(login);
        if (live && !minted) {
          live.view.checkout = false;
          if (live.unconfirmed) {
            live.unconfirmed = false;
            live.pending = false;
          }
          changeAccount(login);
          patchPushedAccount();
          recovering = null;
          limit = null;
          devices = clone(fixtures.replies.sync_devices.listed.devices) as SyncDevice[];
          return { kind: 'retried', account: clone(live.view) } satisfies SyncKeysRetry;
        }
        if (live) {
          live.password = password;
          live.liveKit = mintKit();
          live.pending = true;
          live.unconfirmed = false;
          live.savedDay = null;
          changeAccount(login);
          patchPushedAccount();
          recovering = null;
          limit = null;
          devices = clone(fixtures.replies.sync_devices.listed.devices) as SyncDevice[];
          return { kind: 'retried', account: clone(live.view) } satisfies SyncKeysRetry;
        }
        const account: MockAccount = {
          login,
          password,
          liveKit: mintKit(),
          pending: true,
          unconfirmed: false,
          savedDay: null,
          store: 'keychain',
          view: clone(view),
        };
        account.view.checkout = checkoutOffered;
        accounts.set(login, account);
        changeAccount(login);
        patchPushedAccount();
        recovering = null;
        limit = null;
        devices = clone(fixtures.replies.sync_devices.listed.devices) as SyncDevice[];
        return { kind: 'retried', account: clone(account.view) } satisfies SyncKeysRetry;
      }
      case 'sync_passphrase':
        return clone(fixtures.replies.sync_passphrase);
      case 'sync_challenge_open': {
        if (challenge === null) err('invalid', 'no challenge is waiting');
        const arm = takeAnswer('sync_challenge_open');
        opened.push('sync_challenge_open');
        if (arm === 'refused') return { kind: 'refused' } satisfies SyncOpen;
        return { kind: 'opened' } satisfies SyncOpen;
      }
      case 'sync_legal_open': {
        const refused = takeAnswer('sync_legal_open') === 'refused';
        const valid = (a.document === 'terms' || a.document === 'privacy' || a.document === 'download') && typeof a.indonesian === 'boolean';
        return clone(fixtures.replies.sync_legal_open[!refused && valid ? 'opened' : 'refused']);
      }
      case 'sync_portal_open': {
        needAccount();
        if (laneStopped()) stoppedBusy();
        const arm = takeAnswer('sync_portal_open');
        opened.push('sync_portal_open');
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncOpen;
        if (arm === 'refused') return { kind: 'refused' } satisfies SyncOpen;
        if (!customer) return { kind: 'no_customer' } satisfies SyncOpen;
        return { kind: 'opened' } satisfies SyncOpen;
      }
      case 'sync_checkout_open': {
        needAccount();
        if (laneStopped()) stoppedBusy();
        const arm = takeAnswer('sync_checkout_open');
        opened.push('sync_checkout_open');
        if (arm === 'refused') return { kind: 'refused' } satisfies SyncOpen;
        if (arm === 'hidden' || !checkoutOffered) return { kind: 'hidden' } satisfies SyncOpen;
        return { kind: 'opened' } satisfies SyncOpen;
      }
      case 'sync_notice_open': {
        const arm = takeAnswer('sync_notice_open');
        opened.push('sync_notice_open');
        const row = noticeCache.get(current)?.rows.get(s('id'));
        if (arm === 'unknown' || !row?.has_link) return { kind: 'unknown' } satisfies SyncOpen;
        return { kind: arm === 'refused' ? 'refused' : 'opened' } satisfies SyncOpen;
      }
      case 'sync_books': {
        needAccount();
        if (keychainDown()) return { kind: 'keys_unavailable' } satisfies SyncBooks;
        if (laneStopped()) stoppedBusy();
        const arm = takeAnswer('sync_books');
        const books = accountBooks();
        if (arm === 'keys_unavailable') return { kind: 'keys_unavailable' } satisfies SyncBooks;
        return { kind: 'listed', books: clone(arm === 'partial' ? books.slice(0, 1) : books), partial: arm === 'partial' } satisfies SyncBooks;
      }
      case 'sync_book_remove': {
        const account = needAccount();
        const handle = s('handle');
        const rows = accountBooks();
        const book = rows.find((row) => row.handle === handle);
        if (!book && removedHandles.get(handle) !== account.login) return { kind: 'unknown' } satisfies SyncBookRemove;
        if (keychainDown()) return { kind: 'keys_unavailable' } satisfies SyncBookRemove;
        if (laneStopped()) stoppedBusy();
        const arm = takeAnswer('sync_book_remove');
        if (arm === 'unknown' || arm === 'kdf_refused' || arm === 'keys_unavailable' || arm === 'bad_credentials') {
          return { kind: arm } satisfies SyncBookRemove;
        }
        if (account.password !== s('password')) return { kind: 'bad_credentials' } satisfies SyncBookRemove;
        booksByAccount.set(account.login, rows.filter((row) => row.handle !== handle));
        removedHandles.set(handle, account.login);
        if (book?.here) updateOpenBook(book.here, false);
        if (!book || arm === 'gone') return { kind: 'gone' } satisfies SyncBookRemove;
        return { kind: 'removed', purge_on: MOCK_T0 + 7 * DAY_MS } satisfies SyncBookRemove;
      }
      case 'sync_notices': {
        takeAnswer('sync_notices');
        let cached = noticeCache.get(current);
        if (!cached || (noticeNow >= cached.fetchedAt + hour &&
          (current === null || cached.rev !== noticeRevision || noticeNow >= cached.fetchedAt + DAY_MS))) {
          const rows = current === null && syncSeed?.notices === undefined
            ? new Map([...legalNotices, ...notices])
            : new Map(notices);
          cached = { fetchedAt: noticeNow, rev: noticeRevision, rows };
          noticeCache.set(current, cached);
        }
        const dismissed = current === null ? [] : dismissals.get(current) ?? [];
        return {
          rev: cached.rev,
          notices: [...cached.rows.values()].map((n) => ({ ...n, dismissed: current !== null && (dismissed.includes(n.id) || n.dismissed) })),
        } satisfies SyncNotices;
      }
      case 'sync_notice_dismiss': {
        const { login } = needAccount();
        takeAnswer('sync_notice_dismiss');
        const id = s('id');
        const dismissed = dismissals.get(login) ?? [];
        if (noticeCache.has(login) && !dismissed.includes(id)) {
          dismissals.set(login, [...dismissed, id]);
          hooks.saveDismissals?.(Object.fromEntries(dismissals));
        }
        return null;
      }
      case 'sync_sizes': {
        if (a.bindingNonce !== undefined && snapshot().book?.binding_nonce !== s('bindingNonce')) {
          err('invalid', "This book's Sync binding changed");
        }
        takeAnswer('sync_sizes');
        const form = syncSeed?.sizes ?? (snapshot().book ? 'both' : 'none');
        const sizes = fixtures.replies.sync_sizes as { book: number; history: number };
        return {
          book: form === 'both' || form === 'no-history' ? sizes.book : null,
          history: form === 'both' || form === 'no-book' ? sizes.history : null,
        } satisfies SyncSizes;
      }
      case 'sync_most_synced': {
        if (a.bindingNonce !== undefined && snapshot().book?.binding_nonce !== s('bindingNonce')) {
          err('invalid', "This book's Sync binding changed");
        }
        takeAnswer('sync_most_synced');
        const data = resolveMostSynced();
        if (a.bindingNonce !== undefined) {
          const openTitle = hooks.openBook?.()?.title;
          if (openTitle) {
            const forBook = (rows: SyncMostSynced['today']) =>
              rows.filter((row) => row.book === openTitle);
            return { today: forBook(data.today), week: forBook(data.week) } satisfies SyncMostSynced;
          }
          return data;
        }
        return data;
      }
      case 'sync_history_consent': {
        const book = bookSnapshot().book;
        if (!book || !snapshot().account || snapshot().book?.binding_nonce !== s('bindingNonce')) {
          err('invalid', 'This book is not ready for synced History');
        }
        book.history_publication = {
          enabled: a.on === true, pending_uploads: 0, reopen_pending: false, reserve: null,
          first_blocked: false, exclusion: null, parked_oid: null, gap: false, unprovable_signing_key: false,
        };
        emitSnapshot();
        return null;
      }
      case 'sync_restart_history': {
        const book = bookSnapshot().book;
        if (!book || !snapshot().account || snapshot().book?.binding_nonce !== s('bindingNonce')) {
          err('invalid', 'online History cannot be restarted for this book right now');
        }
        book.history_wait = null;
        delete book.history_restart;
        emitSnapshot();
        return null;
      }
      case 'sync_report_context': {
        const snap = snapshot();
        const { version, platform } = fixtures.replies.sync_report_context as unknown as SyncReportContext;
        return {
          version,
          platform,
          run: snap.run,
          stop: snap.stop,
          notice_code: snap.notice_code,
          stage: snap.book?.stage ?? null,
          pause: snap.book?.pause ?? null,
          keys: snap.book?.keys ?? null,
          signed_in: current !== null && accounts.has(current),
          books: 0,
          ...(snap.live_off ? { live_off: true } : {}),
        } satisfies SyncReportContext;
      }
      case 'sync_history_list':
        return onlineHistory.list(snapshot(), a);
      case 'sync_history_inspect':
        return onlineHistory.inspect(snapshot(), a, onlineHistoryHooks);
      case 'sync_history_compare':
        return onlineHistory.compare(snapshot(), a, onlineHistoryHooks);
      case 'sync_history_restore_scene':
        return onlineHistory.restore(snapshot(), a, onlineHistoryHooks);
      default: {
        const _exhaustive: never = cmd;
        throw new Error(`command ${_exhaustive} not mocked`);
      }
    }
  }

  return {
    storedFirstSync(): StoredFirstSync | null {
      if (askRoot !== null && current !== null && pushed?.ask?.kind === 'first_sync') {
        return { root: askRoot, account: current, ask: pushed.ask, book: pushed.book };
      }
      return null;
    },
    stopWorker(): void {
      workerStopped = true;
      heldWorker = null;
      queuedJobs = [];
      emitSnapshot();
    },
    respawn(publish = false): void {
      workerStopped = false;
      workerSession++;
      nextQuestion = 0;
      answerDone = null;
      enableDone = 0;
      enableRequest = undefined;
      fetchDone = 0;
      heldWorker = null;
      queuedJobs = [];
      join = null;
      const snap = bookSnapshot();
      if (snap.ask?.kind === 'join_existing') snap.ask = null;
      if (!snap.ask && dismissedMissing) {
        snap.ask = clone(dismissedMissing);
        dismissedMissing = null;
      }
      if (snap.ask) snap.ask = restoreVaultAsk(snap.ask);
      snap.enable = { kind: 'idle' };
      snap.fetch = { kind: 'idle' };
      if (publish) emitSnapshot();
    },
    changeCoverBeforeAnswer(cover: Extract<SyncAsk, { kind: 'first_sync' }>['cover']): void {
      nextCover = cover;
    },
    retainAskOnNextOpen(): void { retainAskOnOpen = true; },
    holdWorker(command: BookJob): void { heldWorker = command; },
    releaseWorker(): void {
      heldWorker = null;
      const queued = queuedJobs;
      queuedJobs = [];
      for (const job of queued) job();
    },
    enableOutcome(outcome: EnableOutcome): void { enableOutcome = outcome; },
    disableFailure(kind: ErrorKind): void { disableFailure = kind; },
    joinFailure(kind: ErrorKind): void { joinFailure = kind; },
    dropBook(title: string | null): void {
      if (current !== null) booksByAccount.set(current, accountBooks().filter((book) => book.title !== title));
    },
    addBook(book: Omit<SyncBook, 'handle'>): void {
      accountBooks().push({ ...book, handle: mintHandle() });
    },
    fetchOutcome(outcome: FetchOutcome): void { fetchOutcome = outcome; },
    projectClosed(): void {
      openGeneration++;
      clearJoin();
      const standing = pushed?.ask ?? dismissedMissing;
      if (current !== null && askRoot !== null && standing) {
        savedAsks.set(askKey(current, askRoot), { ask: clone(standing), book: clone(pushed?.book ?? null) });
      }
      if (pushed) {
        pushed.ask = null;
        if (pushed.book) delete pushed.book.flush_refused;
        if (standing || pushed.book?.pause?.kind === 'different_book') {
          pushed.book = null;
          pushed.bound = false;
        }
      }
      askRoot = null;
      dismissedMissing = null;
      emitSnapshot();
    },
    bindingAtOpen(root: string, projectId: string): ProjectOpenContext['binding'] {
      if (!on) return 'unknown';
      const book = (current === null ? initialBooks : accountBooks()).find((row) => row.here === root);
      if (!book) return 'unknown';
      const boundId = book.project_id;
      if (boundId !== null && boundId !== projectId) return 'mismatched';
      return book.on ? 'matching_on' : 'off';
    },
    projectOpened(root: string): void {
      openGeneration++;
      clearJoin();
      if (pushed?.book) delete pushed.book.flush_refused;
      if (retainAskOnOpen && askRoot !== root && pushed?.ask) {
        retainAskOnOpen = false;
        return;
      }
      retainAskOnOpen = false;
      if (askRoot !== null && pushed) {
        const standing = pushed.ask ?? dismissedMissing;
        if (current !== null && standing) {
          savedAsks.set(askKey(current, askRoot), { ask: clone(standing), book: clone(pushed.book) });
        }
        pushed.ask = null;
        pushed.book = null;
        pushed.bound = false;
        askRoot = null;
        dismissedMissing = null;
      }
      const recovered = current !== null && recoveryReopens.delete(askKey(current, root));
      if (root === reopenRoot || recovered) {
        if (root === reopenRoot) reopenRoot = null;
        if (recovered && wrongBook?.root === root && wrongBook.account === current) wrongBook = null;
        updateOpenBook(root, true);
        if (root === firstSyncRoot) {
          firstSyncRoot = null;
          const fixture = clone((namedStates as Record<string, SyncSnapshot>)['ask-discovery-then-first']);
          const snap = bookSnapshot();
          snap.book = fixture.book;
          snap.ask = fixture.ask;
          if (snap.ask) snap.ask.question = ++nextQuestion;
          askRoot = root;
        }
      } else if (current !== null && syncSeed?.book === 'synced' && !syncSeed.otherAccount && seededBookRoot === null) {
        seededBookRoot = root;
        const opened = hooks.openBook?.();
        const alreadyListed = accountBooks().find((book) => book.here === root);
        if (alreadyListed && !alreadyListed.on && pushed?.book) throw new Error('synced open book has an off binding');
        if (opened && !alreadyListed && pushed?.bound) {
          accountBooks().push({ handle: mintHandle(), title: opened.title, project_id: opened.id ?? null, here: root, on: true, unreadable: null });
        }
      }
      if (wrongBook?.root !== null && wrongBook?.root !== root && pushed?.book?.pause?.kind === 'different_book') {
        pushed.book = null;
        pushed.bound = false;
      }
      if (wrongBook && wrongBook.account === current && (wrongBook.root === null || wrongBook.root === root)) {
        wrongBook.root = root;
        const snap = bookSnapshot();
        snap.book = clone(wrongBook.status);
        snap.bound = false;
      }
      const key = current === null ? null : askKey(current, root);
      const saved = key === null ? undefined : savedAsks.get(key);
      if (key !== null && saved && !pushed?.ask) {
        savedAsks.delete(key);
        const snap = bookSnapshot();
        snap.ask = restoreVaultAsk(saved.ask);
        snap.book = clone(saved.book);
        snap.bound = snap.book !== null;
        askRoot = root;
      }
      emitSnapshot();
    },
    isCommand: (cmd: string): cmd is SyncCommandName =>
      on && (SYNC_COMMANDS as readonly string[]).includes(cmd),
    answer(cmd: string, variant: string): void {
      const table = ANSWERABLE[cmd];
      const rejectable = variant === 'reject' && REJECTABLE.has(cmd);
      if ((!table || !table.includes(variant)) && !rejectable) {
        throw new Error(`answer not mocked: ${cmd} ${variant}`);
      }
      answers.set(cmd, variant);
    },
    advanceNoticeClock(ms: number): void {
      noticeNow += ms;
    },
    publishNotice(seed: MockNotice): void {
      const next = serviceNotice(seed);
      if (JSON.stringify(next) === JSON.stringify(notices.get(seed.id))) return;
      notices.set(seed.id, next);
      noticeRevision = `${fixtures.replies.sync_notices.rev}-${++publication}`;
    },
    opened: (): string[] => [...opened],
    holdSync(cmd: string): void {
      if (!(SYNC_COMMANDS as readonly string[]).includes(cmd)) throw new Error(`hold not mocked: ${cmd}`);
      heldCmds.add(cmd);
    },
    holdNextSizes(reply: SyncSizes): void {
      nextHeldSizes = reply;
    },
    releaseSync(): void {
      heldCmds.clear();
      nextHeldSizes = null;
      const waiting = waiters;
      waiters = [];
      for (const w of waiting) w();
    },
    dropDevice(id: string): void {
      devices = devices.filter((d) => d.id !== id);
    },
    passChallenge(): void {
      if (!challenge) throw new Error('no challenge is waiting');
      challenge.solved = true;
    },
    expireChallenge(): void {
      if (!challenge) throw new Error('no challenge is waiting');
      challenge = null;
    },
    expireLimit(): void {
      if (!limit) throw new Error('no limit is held');
      limit = null;
    },
    failKeys(times: number): void {
      if (!Number.isInteger(times) || times < 0) throw new Error(`failKeys needs a count: ${times}`);
      failingKeys += times;
    },
    expireHold(): void {
      if (!hold) throw new Error('no hold stands');
      hold = null;
    },
    kit(): string | null {
      if (hold) return null;
      const account = current == null ? undefined : accounts.get(current);
      return account && account.pending ? account.liveKit : null;
    },
    savedKits(): { path: string }[] {
      return [...saved];
    },
    failNext(cmd: string, kind: string, message = `injected ${kind}`): void {
      if (!(SYNC_COMMANDS as readonly string[]).includes(cmd)) throw new Error(`fail not mocked: ${cmd}`);
      failures.push({ cmd, error: { kind, message } });
    },
    push(name: string, overrides: SyncPushOverrides = {}): void {
      const base = (namedStates as Record<string, SyncSnapshot>)[name];
      if (!base) throw new Error(`unknown sync state fixture: ${name}`);
      const standing = pushed?.ask;
      pushed = clone(base);
      if (pushed.ask) {
        pushed.ask.question = standing && namedQuestion === name ? standing.question : ++nextQuestion;
      }
      if (pushed.ask?.kind === 'first_sync') {
        if (overrides.firstSyncCount !== undefined) pushed.ask.n = overrides.firstSyncCount;
        if (overrides.firstSyncOversize !== undefined) {
          pushed.ask.cover = { kind: 'oversize', n: overrides.firstSyncOversize };
          pushed.ask.covered = false;
          pushed.ask.uncovered = overrides.firstSyncOversize;
        }
      }
      if (pushed.ask?.kind === 'bulk_delete') {
        if (overrides.bulkTitleLimit !== undefined) pushed.ask.titles = pushed.ask.titles.slice(0, overrides.bulkTitleLimit);
        if (overrides.bulkCounts !== undefined) pushed.ask.counts = overrides.bulkCounts ?? undefined;
      }
      if (overrides.backoffMs !== undefined) pushed.backoff_until = Date.now() + overrides.backoffMs;
      namedQuestion = pushed.ask ? name : null;
      askRoot = pushed.ask ? hooks.openBook?.()?.root ?? null : null;
      if (overrides.lastSettledMsAgo !== undefined && pushed.book) {
        pushed.book.last_settled = Date.now() - overrides.lastSettledMsAgo;
      }
      if (overrides.backgroundRound && pushed.book) pushed.book.stage = 'execute';
      const instance = hooks.openBook?.()?.open?.instance;
      if (pushed.book && instance && overrides.observedGeneration !== undefined) {
        pushed.book.observed_save = { instance, generation: overrides.observedGeneration };
      }
      if (overrides.book) {
        const book = snapshot().book;
        if (!book || !instance) throw new Error(`push book needs an open book: ${name}`);
        pushed.book = {
          ...book, ...overrides.book,
          history_publication: { ...book.history_publication, ...overrides.book.history_publication },
        };
      }
      if (overrides.expiredTrialUntil !== undefined) {
        const view = pushed.account?.view;
        if (!view || pushed.stop !== 'read_only') throw new Error(`expired trial needs a 402: ${name}`);
        view.trial_until = overrides.expiredTrialUntil;
        view.paid_until = null;
        view.delete_on = view.trial_until + 14 * DAY_MS;
        view.limits = clone(namedStates['stop-426'].account!.view!.limits);
      }
      if (overrides.notice !== undefined) {
        const view = pushed.account?.view;
        if (!view) throw new Error(`push notice needs an account view: ${name}`);
        const { code, day, act_by } = overrides.notice;
        const dayOk = (d: string | null) => d === null || /^\d{4}-\d{2}-\d{2}$/.test(d);
        if (typeof code !== 'string' || code === '' || !dayOk(day) || !dayOk(act_by))
          throw new Error(`push notice is not a notice: ${JSON.stringify(overrides.notice)}`);
        view.notice =
          code === 'breach_warning' || code === 'heavy_use' || code === 'renewal_refund' || code === 'held'
            ? { code: { kind: code }, day, act_by }
            : { code: { kind: 'other', code }, day, act_by };
      }
      adoptPushedAccount();
      if (pushed.book?.pause?.kind === 'different_book') {
        wrongBook = { root: hooks.openBook?.()?.root ?? null, account: current, status: clone(pushed.book) };
      } else wrongBook = null;
      answerAccount = current;
      emitSnapshot();
    },
    notice(kind: string, name: string | null): void {
      const s = materialize();
      const book = s.book!;
      if ((KEY_HOME as Record<string, SyncHome>)[kind] !== undefined) {
        const keyKind = kind as SyncKeyKind;
        book.key_notices.push({
          kind: keyKind,
          home: KEY_HOME[keyKind],
          name,
          node_id: name === null ? null : (hooks.findId(name) ?? null),
        });
        const per = new Map<SyncHome, Set<string>>();
        book.key_notices.forEach((n, i) => {
          const k = n.name === null ? `\u0000${i}` : n.name;
          let set = per.get(n.home);
          if (!set) per.set(n.home, (set = new Set()));
          set.add(k);
        });
        book.counts = [...per.entries()]
          .sort(([a], [b]) => HOME_ORDER.indexOf(a) - HOME_ORDER.indexOf(b))
          .map(([home, set]) => ({ home, n: set.size }));
      } else if ((ROUND_HOME as Record<string, SyncHome>)[kind] !== undefined) {
        const roundKind = kind as SyncRoundKind;
        book.round_notices.push({ kind: roundKind, home: ROUND_HOME[roundKind], text: ROUND_TEXT[roundKind] });
      } else {
        throw new Error(`unknown sync notice kind: ${kind}`);
      }
      emitSnapshot();
    },
    namedCalls(cmd: string): Record<string, unknown>[] {
      return namedCalls.filter((call) => call.cmd === cmd).map((call) => clone(call.args));
    },
    setMostSynced(data: SyncMostSynced | null): void {
      customMostSynced = data === null ? null : clone(data);
    },
    setOnlineHistory(config: MockOnlineHistoryConfig): void {
      onlineHistory.configure(config);
    },
    async handle(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
      if (!on || !(SYNC_COMMANDS as readonly string[]).includes(cmd)) {
        return Promise.reject(`command ${cmd} not found`);
      }
      if (cmd === 'sync_enable' || cmd === 'sync_disable' || cmd === 'sync_fetch_book' || cmd === 'sync_device_label') {
        namedCalls.push({ cmd, args: clone(args) });
      }
      const failed = failures.findIndex((f) => f.cmd === cmd);
      if (failed >= 0) return Promise.reject(failures.splice(failed, 1)[0].error);
      if (heldCmds.has(cmd)) await new Promise<void>((resolve) => waiters.push(resolve));
      if (workerStopped && (cmd === 'sync_enable' || cmd === 'sync_disable' || cmd === 'sync_fetch_book' || cmd === 'sync_answer')) {
        err('busy', 'Sync is not running in this window');
      }
      const { _comment: _ignored, ...table } = syncArgs;
      void _ignored;
      const entry = table[cmd as SyncCommandName];
      if (!entry) err('invalid', `unknown command ${cmd}`);
      const known = new Set([...entry.required, ...entry.optional]);
      for (const key of Object.keys(args)) {
        if (!known.has(key)) err('invalid', `unknown arg ${key} for command ${cmd}`);
      }
      if (cmd === heldWorker) {
        const enabling = cmd === 'sync_enable';
        if (enabling || cmd === 'sync_disable') {
          bookSnapshot().enable = { kind: 'working' };
          enableRequest = undefined;
          emitSnapshot();
        }
        const account = accountGeneration;
        const generation = openGeneration;
        queuedJobs.push(() => {
          if (enabling && (account !== accountGeneration || generation !== openGeneration)) {
            bookSnapshot().enable = { kind: 'failed', error: { kind: 'no_project', message: 'Sync turns on for the open book only' } };
            enableDone++;
            enableRequest = typeof args.request === 'string' ? args.request : undefined;
          } else dispatch(cmd, args);
          emitSnapshot();
        });
        return null;
      }
      const out = clone(dispatch(cmd as SyncCommandName, args));
      emitSnapshot();
      if (cmd === 'sync_sizes' && nextHeldSizes !== null) {
        const reply = nextHeldSizes;
        nextHeldSizes = null;
        await new Promise<void>((resolve) => waiters.push(resolve));
        return reply;
      }
      return out;
    },
  };
}
