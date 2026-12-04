import { assertNever } from '../assertNever';
import type { SyncChallengePoll } from '../../ipc/types/SyncChallengePoll';
import type { SyncLoginKind } from '../../ipc/types/SyncLoginKind';
import type { SyncNotice } from '../../ipc/types/SyncNotice';
import type { SyncOpen } from '../../ipc/types/SyncOpen';
import type { SyncSignup } from '../../ipc/types/SyncSignup';
import type { SyncMessageKey } from '../i18n';
import { rejectionKey } from './shared';

export interface FlowLine {
  key: SyncMessageKey;
  vars?: Record<string, string | number>;
}

type SignupStep = 'legal' | 'login' | 'password' | 'challenge';

type SignupChallenge = 'ready' | 'waiting' | 'kept' | 'gone';

export interface SignupState {
  step: SignupStep;
  notices: SyncNotice[] | null;
  noticesBusy: boolean;
  loginKind: SyncLoginKind;
  username: string;
  number: string;
  password: string;
  challenge: SignupChallenge;
  openingBusy: boolean;
  polling: boolean;
  finishing: boolean;
  line: FlowLine | null;
  announced: SyncMessageKey | null;
  keys: boolean;
  done: boolean;
}

export type SignupEvent =
  | { type: 'noticesArrived'; notices: SyncNotice[] }
  | { type: 'noticesFailed' }
  | { type: 'retryNotices' }
  | { type: 'continueLegal' }
  | { type: 'chooseKind'; kind: SyncLoginKind }
  | { type: 'newNumber'; value: string }
  | { type: 'username'; value: string }
  | { type: 'toPassword' }
  | { type: 'challengePassword'; password: string; strong: boolean; scored: boolean }
  | { type: 'back' }
  | { type: 'toBrowser' }
  | { type: 'startArrived' }
  | { type: 'startFailed'; error: unknown; hold: boolean }
  | { type: 'openArrived'; open: SyncOpen }
  | { type: 'openFailed'; error: unknown; hold: boolean }
  | { type: 'pollArrived'; poll: SyncChallengePoll }
  | { type: 'pollFailed'; error: unknown; hold: boolean }
  | { type: 'cancelChallenge' }
  | { type: 'openAgain' }
  | { type: 'finishArrived'; reply: SyncSignup; freshNumber: string }
  | { type: 'finishFailed'; error: unknown; hold: boolean }
  | { type: 'keysClosed'; outcome: 'retried' | 'discarded' | 'invalid'; orphaned: boolean };

export function createSignup(number: string): SignupState {
  return {
    step: 'legal',
    notices: null,
    noticesBusy: true,
    loginKind: 'username',
    username: '',
    number,
    password: '',
    challenge: 'ready',
    openingBusy: false,
    polling: false,
    finishing: false,
    line: null,
    announced: null,
    keys: false,
    done: false,
  };
}

const busy = (s: SignupState): boolean =>
  s.noticesBusy || s.openingBusy || s.polling || s.finishing;

function failedLine(error: unknown, hold: boolean): FlowLine {
  return { key: rejectionKey(error, hold) };
}

export function signupReduce(state: SignupState, event: SignupEvent): SignupState {
  switch (event.type) {
    case 'noticesArrived':
      return { ...state, notices: event.notices, noticesBusy: false, line: null };
    case 'noticesFailed':
      return { ...state, noticesBusy: false, line: { key: 'sync.signup.termsFailed' } };
    case 'retryNotices':
      return { ...state, noticesBusy: true, line: null };
    case 'continueLegal':
      if (state.notices === null || state.noticesBusy) return state;
      return { ...state, step: 'login', line: null };
    case 'chooseKind':
      if (state.step !== 'login') return state;
      return { ...state, loginKind: event.kind, line: null };
    case 'newNumber':
      if (state.step !== 'login' || state.loginKind !== 'number') return state;
      return { ...state, number: event.value, line: null };
    case 'username':
      return { ...state, username: event.value };
    case 'toPassword':
      if (state.step !== 'login') return state;
      if (state.loginKind === 'username' && state.username.trim() === '') return state;
      return { ...state, step: 'password', line: null };
    case 'challengePassword':
      if (state.step !== 'password') return state;
      if (event.password.trim() === '' || !event.scored || !event.strong)
        return { ...state, line: { key: 'sync.strength.tooWeak' } };
      return { ...state, step: 'challenge', password: event.password, line: null };
    case 'back': {
      if (busy(state) || state.keys) return state;
      if (state.step === 'login') return { ...state, step: 'legal', line: null };
      if (state.step === 'password') return { ...state, step: 'login', line: null };
      if (state.step === 'challenge') return { ...state, step: 'password', line: null };
      return state;
    }
    case 'toBrowser':
      if (state.step !== 'challenge' || state.challenge === 'waiting' || busy(state)) return state;
      return { ...state, openingBusy: true, line: null, announced: null };
    case 'startArrived':
      return state;
    case 'startFailed':
      return { ...state, openingBusy: false, line: failedLine(event.error, event.hold) };
    case 'openArrived': {
      if (!state.openingBusy) return state;
      const keptWaiting =
        state.challenge === 'waiting' ? 'waiting' : state.challenge === 'kept' ? 'kept' : ('ready' as const);
      switch (event.open.kind) {
        case 'opened':
          return { ...state, openingBusy: false, challenge: 'waiting', polling: true, announced: 'sync.openers.opened' };
        case 'refused':
          return { ...state, openingBusy: false, challenge: keptWaiting, line: { key: 'sync.openers.refused' } };
        case 'keys_unavailable':
          return { ...state, openingBusy: false, challenge: keptWaiting, line: { key: 'sync.keys.unavailable' } };
        case 'no_customer':
        case 'hidden':
        case 'unknown':
          return { ...state, openingBusy: false };
        default: return assertNever(event.open);
      }
    }
    case 'openFailed': {
      if (!state.openingBusy) return state;
      if ((event.error as { kind?: unknown } | null)?.kind === 'invalid')
        return { ...state, openingBusy: false, polling: false, challenge: 'gone', line: { key: 'sync.signup.challengeGone' } };
      const keptWaiting =
        state.challenge === 'waiting' ? 'waiting' : state.challenge === 'kept' ? 'kept' : ('ready' as const);
      return { ...state, openingBusy: false, challenge: keptWaiting, line: failedLine(event.error, event.hold) };
    }
    case 'pollArrived': {
      if (!state.polling) return state;
      switch (event.poll.kind) {
        case 'pending':
          return state;
        case 'passed':
          return { ...state, polling: false, finishing: true, line: null };
        case 'gone':
          return { ...state, polling: false, challenge: 'gone', line: { key: 'sync.signup.challengeGone' } };
        default: return assertNever(event.poll);
      }
    }
    case 'pollFailed':
      if (!state.polling) return state;
      return { ...state, polling: false, challenge: 'kept', line: failedLine(event.error, event.hold) };
    case 'cancelChallenge':
      if (state.challenge !== 'waiting' || state.finishing) return state;
      return { ...state, polling: false, challenge: 'ready', line: null };
    case 'openAgain':
      if (state.challenge !== 'waiting' || state.openingBusy || state.finishing) return state;
      return { ...state, openingBusy: true, line: null, announced: null };
    case 'finishArrived': {
      if (!state.finishing) return state;
      const reply = event.reply;
      switch (reply.kind) {
        case 'signed_up':
          return { ...state, finishing: false, line: null, done: true };
        case 'login_taken':
          return state.loginKind === 'number'
            ? { ...state, finishing: false, step: 'login', challenge: 'kept', number: event.freshNumber, line: { key: 'sync.signup.takenNumber' } }
            : { ...state, finishing: false, step: 'login', challenge: 'kept', line: { key: 'sync.signup.takenUsername' } };
        case 'login_invalid':
          return { ...state, finishing: false, step: 'login', challenge: 'kept', line: { key: 'sync.signup.loginInvalid' } };
        case 'too_weak':
          return { ...state, finishing: false, step: 'password', challenge: 'kept', line: { key: 'sync.strength.tooWeak' } };
        case 'closing':
          return { ...state, finishing: false, challenge: 'kept', line: { key: 'sync.signup.closed' } };
        case 'no_challenge':
          return { ...state, finishing: false, challenge: 'gone', line: { key: 'sync.signup.challengeGone' } };
        case 'kdf_refused':
          return { ...state, finishing: false, challenge: 'kept', line: { key: 'sync.flow.kdfRefused' } };
        case 'kit_pending':
          return { ...state, finishing: false, challenge: 'kept', line: { key: 'sync.flow.kitPendingAdopt' } };
        case 'keys_not_saved':
          return { ...state, finishing: false, keys: true, line: null };
        case 'keys_unavailable':
          return { ...state, finishing: false, challenge: 'kept', line: { key: 'sync.keys.unavailable' } };
        default: return assertNever(reply);
      }
    }
    case 'finishFailed':
      if (!state.finishing) return state;
      return { ...state, finishing: false, challenge: 'kept', line: failedLine(event.error, event.hold) };
    case 'keysClosed': {
      if (!state.keys) return state;
      if (event.outcome === 'retried') return { ...state, keys: false, challenge: 'ready', done: true };
      if (event.outcome === 'invalid')
        return {
          ...state,
          keys: false,
          step: 'login',
          challenge: 'ready',
          line: { key: event.orphaned ? 'sync.keys.discardOrphaned' : 'sync.keysRetry.invalid' },
        };
      return {
        ...state,
        keys: false,
        step: 'login',
        challenge: 'ready',
        line: { key: event.orphaned ? 'sync.keys.discardOrphaned' : 'sync.keys.discarded' },
      };
    }
    default: return assertNever(event);
  }
  return state;
}
