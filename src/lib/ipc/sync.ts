import type { DiffGranularity } from './types/DiffGranularity';
import type { RootWarning } from './types/RootWarning';
import { call, on } from './index';
import { SYNC_STATUS } from './types/events';
import type { SyncAccount } from './types/SyncAccount';
import type { SyncAccountDelete } from './types/SyncAccountDelete';
import type { SyncAskId } from './types/SyncAskId';
import type { SyncBilling } from './types/SyncBilling';
import type { SyncBookHandle } from './types/SyncBookHandle';
import type { SyncBookRemove } from './types/SyncBookRemove';
import type { SyncBooks } from './types/SyncBooks';
import type { SyncChallengePoll } from './types/SyncChallengePoll';
import type { SyncChallengeStart } from './types/SyncChallengeStart';
import type { SyncChoice } from './types/SyncChoice';
import type { SyncDeviceLabel } from './types/SyncDeviceLabel';
import type { SyncDeviceRemove } from './types/SyncDeviceRemove';
import type { SyncDevices } from './types/SyncDevices';
import type { SyncHint } from './types/SyncHint';
import type { SyncKeysChoice } from './types/SyncKeysChoice';
import type { SyncKeysRetry } from './types/SyncKeysRetry';
import type { SyncKit } from './types/SyncKit';
import type { SyncLogin } from './types/SyncLogin';
import type { SyncNotices } from './types/SyncNotices';
import type { SyncOpen } from './types/SyncOpen';
import type { SyncPassphrase } from './types/SyncPassphrase';
import type { SyncPassword } from './types/SyncPassword';
import type { SyncRecoverBegin } from './types/SyncRecoverBegin';
import type { SyncRecoverFinish } from './types/SyncRecoverFinish';
import type { SyncRedeem } from './types/SyncRedeem';
import type { SyncReportContext } from './types/SyncReportContext';
import type { SyncRootCheck } from './types/SyncRootCheck';
import type { SyncRotate } from './types/SyncRotate';
import type { SyncSignin } from './types/SyncSignin';
import type { SyncSignout } from './types/SyncSignout';
import type { SyncSignup } from './types/SyncSignup';
import type { SyncSizes } from './types/SyncSizes';
import type { SyncMostSynced } from './types/SyncMostSynced';
import type { SyncSnapshot } from './types/SyncSnapshot';
import type { SyncStrength } from './types/SyncStrength';
import type { SyncOnlineHistoryCompareResult } from './types/SyncOnlineHistoryCompareResult';
import type { SyncOnlineHistoryListResult } from './types/SyncOnlineHistoryListResult';
import type { SyncOnlineHistoryRestoreResult } from './types/SyncOnlineHistoryRestoreResult';
import type { SyncOnlineHistorySnapshotResult } from './types/SyncOnlineHistorySnapshotResult';
import type { SyncOnlineRestoreMode } from './types/SyncOnlineRestoreMode';

const changes = new Set<() => void>();
const transitions = new Set<() => void>();

function transition(): void {
  for (const listener of transitions) listener();
}

async function accountCall<T>(reply: Promise<T>): Promise<T> {
  transition();
  try {
    return await reply;
  } finally {
    transition();
  }
}

async function accountChange<T extends { kind: string }>(reply: Promise<T>, kind: T['kind']): Promise<T> {
  const answer = await accountCall(reply);
  if (answer?.kind === kind) for (const listener of changes) listener();
  return answer;
}

export function onSyncAccountChange(listener: () => void): () => void {
  changes.add(listener);
  return () => { changes.delete(listener); };
}

export function onSyncAccountTransition(listener: () => void): () => void {
  transitions.add(listener);
  return () => { transitions.delete(listener); };
}

export const sync = {
  syncStatus: () => call<SyncSnapshot>('sync_status'),
  syncHint: (hint: SyncHint) => call<void>('sync_hint', { hint }),
  syncFocus: () => call<void>('sync_focus'),
  syncRetry: () => call<void>('sync_retry'),
  syncAnswer: (id: SyncAskId, choice: SyncChoice, workerSession: number, question: number, submission: number) =>
    call<void>('sync_answer', { id, choice, workerSession, question, submission }),
  syncRootWarning: (instance: string, suppress = false) => call<RootWarning>('sync_root_warning', { instance, suppress }),
  syncRootCheck: (root: string) => call<SyncRootCheck | null>('sync_root_check', { root }),
  syncEnable: (root: string, request: string, allowUpload: boolean, freshBinding?: boolean) => call<void>('sync_enable', { root, request, allowUpload, ...(freshBinding === undefined ? {} : { freshBinding }) }),
  syncHistoryConsent: (bindingNonce: string, on: boolean) => call<void>('sync_history_consent', { bindingNonce, on }),
  syncRestartHistory: (bindingNonce: string) => call<void>('sync_restart_history', { bindingNonce }),
  syncDisable: (root: string, request: string) => call<void>('sync_disable', { root, request }),
  syncFetchBook: (book: SyncBookHandle, folder: string) => call<void>('sync_fetch_book', { book, folder }),
  syncAccount: () => call<SyncAccount>('sync_account'),
  syncDevices: () => call<SyncDevices>('sync_devices'),
  syncDeviceLabel: (id: string, label: string) => call<SyncDeviceLabel>('sync_device_label', { id, label }),
  syncDeviceRemove: (id: string) => call<SyncDeviceRemove>('sync_device_remove', { id }),
  syncRedeem: (code: string) => call<SyncRedeem>('sync_redeem', { code }),
  syncBilling: () => call<SyncBilling>('sync_billing'),
  syncSignout: () => accountCall(call<SyncSignout>('sync_signout')),
  syncSignupStart: () => call<SyncChallengeStart>('sync_signup_start'),
  syncChallengePoll: () => call<SyncChallengePoll>('sync_challenge_poll'),
  syncSignupFinish: (login: SyncLogin, password: string) => accountChange(call<SyncSignup>('sync_signup_finish', { login, password }), 'signed_up'),
  syncSignin: (login: string, password: string) => accountChange(call<SyncSignin>('sync_signin', { login, password }), 'signed_in'),
  syncSigninReplace: (id: string) => accountChange(call<SyncSignin>('sync_signin_replace', { id }), 'signed_in'),
  syncRecoverBegin: (login: string, recoveryKey: string) => call<SyncRecoverBegin>('sync_recover_begin', { login, recoveryKey }),
  syncRecoverFinish: (newPassword: string) => accountChange(call<SyncRecoverFinish>('sync_recover_finish', { newPassword }), 'finished'),
  syncPasswordChange: (currentPassword: string, newPassword: string, signOutOthers: boolean) =>
    call<SyncPassword>('sync_password_change', { currentPassword, newPassword, signOutOthers }),
  syncRecoveryRotate: (password: string) => call<SyncRotate>('sync_recovery_rotate', { password }),
  syncAccountDelete: (password: string) => accountCall(call<SyncAccountDelete>('sync_account_delete', { password })),
  syncKit: () => call<SyncKit | null>('sync_kit'),
  syncKitDone: () => call<void>('sync_kit_done'),
  syncKitSave: (path: string) => call<void>('sync_kit_save', { path }),
  syncStrength: (login: string, password: string) => call<SyncStrength>('sync_strength', { login, password }),
  syncKeysRetry: (choice: SyncKeysChoice) => accountChange(call<SyncKeysRetry>('sync_keys_retry', { choice }), 'retried'),
  syncPassphrase: () => call<SyncPassphrase>('sync_passphrase'),
  syncChallengeOpen: () => call<SyncOpen>('sync_challenge_open'),
  syncLegalOpen: (document: 'terms' | 'privacy' | 'download', indonesian: boolean) => call<SyncOpen>('sync_legal_open', { document, indonesian }),
  syncPortalOpen: () => call<SyncOpen>('sync_portal_open'),
  syncCheckoutOpen: () => call<SyncOpen>('sync_checkout_open'),
  syncNoticeOpen: (id: string) => call<SyncOpen>('sync_notice_open', { id }),
  syncBooks: () => call<SyncBooks>('sync_books'),
  syncBookRemove: (handle: SyncBookHandle, password: string) => call<SyncBookRemove>('sync_book_remove', { handle, password }),
  syncNotices: () => call<SyncNotices>('sync_notices'),
  syncNoticeDismiss: (id: string) => call<void>('sync_notice_dismiss', { id }),
  syncSizes: (bindingNonce?: string) => call<SyncSizes>('sync_sizes', bindingNonce === undefined ? {} : { bindingNonce }),
  syncMostSynced: (bindingNonce?: string) => call<SyncMostSynced>('sync_most_synced', bindingNonce === undefined ? {} : { bindingNonce }),
  syncReportContext: () => call<SyncReportContext>('sync_report_context'),
  syncHistoryList: (
    bindingNonce: string,
    cursor?: string | null,
    limit?: number,
    device?: string | null,
  ) =>
    call<SyncOnlineHistoryListResult>('sync_history_list', {
      bindingNonce,
      ...(cursor == null ? {} : { cursor }),
      ...(limit === undefined ? {} : { limit }),
      ...(device == null ? {} : { device }),
    }),
  syncHistoryInspect: (bindingNonce: string, device: string, counter: number) =>
    call<SyncOnlineHistorySnapshotResult>('sync_history_inspect', { bindingNonce, device, counter }),
  syncHistoryCompare: (
    bindingNonce: string,
    device: string,
    counter: number,
    archivePath: string,
    granularity: DiffGranularity,
  ) =>
    call<SyncOnlineHistoryCompareResult>('sync_history_compare', {
      bindingNonce,
      device,
      counter,
      archivePath,
      granularity,
    }),
  syncHistoryRestoreScene: (
    bindingNonce: string,
    expectedInstance: string,
    device: string,
    counter: number,
    archivePath: string,
    mode: SyncOnlineRestoreMode,
    expectedBlobId: string,
    expectedSnapshotFingerprint: string,
    copyTitleSuffix: string,
    versionLabel: string,
    targetDocId?: string | null,
    expectedLiveHash?: string | null,
    allowWithoutCheckpoint?: boolean,
  ) =>
    call<SyncOnlineHistoryRestoreResult>('sync_history_restore_scene', {
      bindingNonce,
      expectedInstance,
      device,
      counter,
      archivePath,
      mode,
      expectedBlobId,
      expectedSnapshotFingerprint,
      copyTitleSuffix,
      versionLabel,
      ...(targetDocId ? { targetDocId } : {}),
      ...(expectedLiveHash ? { expectedLiveHash } : {}),
      ...(allowWithoutCheckpoint === undefined ? {} : { allowWithoutCheckpoint }),
    }),
} as const;

export const onSyncStatus = (cb: (snapshot: SyncSnapshot) => void) => on<SyncSnapshot>(SYNC_STATUS, cb);
