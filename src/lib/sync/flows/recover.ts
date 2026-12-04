import { assertNever } from '../assertNever';
import type { SyncRecoverBegin } from '../../ipc/types/SyncRecoverBegin';
import type { SyncRecoverFinish } from '../../ipc/types/SyncRecoverFinish';
import { rejectionKey } from './shared';
import type { FlowLine } from './signup';

type RecoverStep = 'begin' | 'password' | 'end';

export interface RecoverState {
  step: RecoverStep;
  login: string;
  key: string;
  password: string;
  beginning: boolean;
  finishing: boolean;
  line: FlowLine | null;
  keys: boolean;
  done: boolean;
}

export type RecoverEvent =
  | { type: 'login'; value: string }
  | { type: 'key'; value: string }
  | { type: 'begin' }
  | { type: 'beginArrived'; reply: SyncRecoverBegin }
  | { type: 'beginFailed'; error: unknown; hold: boolean }
  | { type: 'back' }
  | { type: 'finish'; password: string; strong: boolean; scored: boolean }
  | { type: 'finishArrived'; reply: SyncRecoverFinish }
  | { type: 'finishFailed'; error: unknown; hold: boolean }
  | { type: 'keysClosed'; outcome: 'retried' | 'discarded' | 'invalid'; orphaned: boolean };

export function createRecover(): RecoverState {
  return {
    step: 'begin',
    login: '',
    key: '',
    password: '',
    beginning: false,
    finishing: false,
    line: null,
    keys: false,
    done: false,
  };
}

export function recoverReduce(state: RecoverState, event: RecoverEvent): RecoverState {
  switch (event.type) {
    case 'login':
      return { ...state, login: event.value };
    case 'key':
      return { ...state, key: event.value };
    case 'begin':
      if (state.step !== 'begin' || state.beginning) return state;
      if (state.login.trim() === '' || state.key.trim() === '') return state;
      return { ...state, beginning: true, line: null };
    case 'beginArrived': {
      if (!state.beginning) return state;
      switch (event.reply.kind) {
        case 'begun':
          return { ...state, beginning: false, step: 'password', line: null };
        case 'bad_credentials':
          return { ...state, beginning: false, line: { key: 'sync.flow.badLoginKey' } };
        case 'key_invalid':
          return { ...state, beginning: false, line: { key: 'sync.recover.keyTypo' } };
        default: return assertNever(event.reply);
      }
    }
    case 'beginFailed':
      if (!state.beginning) return state;
      return { ...state, beginning: false, line: { key: rejectionKey(event.error, event.hold) } };
    case 'back':
      if (state.beginning || state.finishing || state.keys) return state;
      if (state.step === 'password') return { ...state, step: 'begin', line: null };
      return state;
    case 'finish':
      if (state.step !== 'password' || state.finishing) return state;
      if (event.password.trim() === '' || !event.scored || !event.strong)
        return { ...state, line: { key: 'sync.strength.tooWeak' } };
      return { ...state, finishing: true, password: event.password, line: null };
    case 'finishArrived': {
      if (!state.finishing) return state;
      switch (event.reply.kind) {
        case 'finished':
          return { ...state, finishing: false, line: null, done: true };
        case 'ticket':
        case 'no_recovery':
          return { ...state, finishing: false, step: 'begin', key: '', line: { key: 'sync.recover.ticketGone' } };
        case 'unknown':
          return { ...state, finishing: false, step: 'end', line: { key: 'sync.recover.finishUnknown' } };
        case 'too_weak':
          return { ...state, finishing: false, line: { key: 'sync.strength.tooWeak' } };
        case 'kit_pending':
          return { ...state, finishing: false, line: { key: 'sync.flow.kitPendingAdopt' } };
        case 'keys_not_saved':
          return { ...state, finishing: false, keys: true, line: null };
        case 'keys_unavailable':
          return { ...state, finishing: false, line: { key: 'sync.keys.unavailable' } };
        default: return assertNever(event.reply);
      }
    }
    case 'finishFailed':
      if (!state.finishing) return state;
      return { ...state, finishing: false, line: { key: rejectionKey(event.error, event.hold) } };
    case 'keysClosed': {
      if (!state.keys) return state;
      if (event.outcome === 'retried') return { ...state, keys: false, done: true };
      if (event.outcome === 'invalid')
        return {
          ...state,
          keys: false,
          step: 'begin',
          line: { key: event.orphaned ? 'sync.keys.discardOrphaned' : 'sync.keysRetry.invalid' },
        };
      return {
        ...state,
        keys: false,
        step: 'begin',
        line: { key: event.orphaned ? 'sync.keys.discardOrphaned' : 'sync.keys.discarded' },
      };
    }
    default: return assertNever(event);
  }
  return state;
}
