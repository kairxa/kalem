import { describe, expect, it } from 'vitest';

import type { SyncRecoverFinish } from '../../ipc/types/SyncRecoverFinish';
import { createRecover, recoverReduce, type RecoverState } from './recover';

function begun(over: Partial<RecoverState> = {}): RecoverState {
  return { ...createRecover(), step: 'password', login: 'pena-biru', key: 'AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA', ...over };
}

describe('recovery: begin', () => {
  it('begins only with a login and a key, and names a typo or a miss', () => {
    const s0 = createRecover();
    expect(recoverReduce(s0, { type: 'begin' })).toBe(s0);
    const filled = recoverReduce(recoverReduce(s0, { type: 'login', value: 'pena-biru' }), {
      type: 'key',
      value: 'k',
    });
    const beginning = recoverReduce(filled, { type: 'begin' });
    expect(beginning.beginning).toBe(true);
    expect(recoverReduce(beginning, { type: 'begin' })).toBe(beginning);
    const begunState = recoverReduce(beginning, { type: 'beginArrived', reply: { kind: 'begun' } });
    expect(begunState.step).toBe('password');
    const typo = recoverReduce(beginning, { type: 'beginArrived', reply: { kind: 'key_invalid' } });
    expect(typo.line).toEqual({ key: 'sync.recover.keyTypo' });
    const miss = recoverReduce(beginning, { type: 'beginArrived', reply: { kind: 'bad_credentials' } });
    expect(miss.line).toEqual({ key: 'sync.flow.badLoginKey' });
    const failed = recoverReduce(beginning, { type: 'beginFailed', error: { kind: 'io' }, hold: false });
    expect(failed.line).toEqual({ key: 'sync.flow.io' });
    const held = recoverReduce(beginning, { type: 'beginFailed', error: { kind: 'busy' }, hold: true });
    expect(held.line).toEqual({ key: 'sync.flow.keysHoldBusy' });
  });
});

describe('recovery: finish', () => {
  const finish = (over: Partial<RecoverState> = {}) => begun({ finishing: true, ...over });

  it('refuses a weak scored password, and only a scored-strong one finishes', () => {
    const s = begun();
    const weak = recoverReduce(s, { type: 'finish', password: 'aa', strong: false, scored: true });
    expect(weak.finishing).toBe(false);
    expect(weak.line).toEqual({ key: 'sync.strength.tooWeak' });
    const strong = recoverReduce(s, { type: 'finish', password: 'pw', strong: true, scored: true });
    expect(strong.finishing).toBe(true);
    expect(strong.password).toBe('pw');
    const unscored = recoverReduce(s, { type: 'finish', password: 'aa', strong: false, scored: false });
    expect(unscored.finishing).toBe(false);
    expect(unscored.line).toEqual({ key: 'sync.strength.tooWeak' });
  });

  it('never finishes a blank new password', () => {
    const s = begun();
    for (const password of ['', '   ']) {
      const refused = recoverReduce(s, { type: 'finish', password, strong: false, scored: false });
      expect(refused.finishing).toBe(false);
      expect(refused.line).toEqual({ key: 'sync.strength.tooWeak' });
      const stale = recoverReduce(s, { type: 'finish', password, strong: true, scored: true });
      expect(stale.finishing).toBe(false);
      expect(stale.line).toEqual({ key: 'sync.strength.tooWeak' });
    }
  });

  it.each([
    ['ticket', 'sync.recover.ticketGone'],
    ['no_recovery', 'sync.recover.ticketGone'],
  ] as const)('%s restarts the recovery with the key cleared', (kind, key) => {
    const s = recoverReduce(finish(), { type: 'finishArrived', reply: { kind } as SyncRecoverFinish });
    expect(s.finishing).toBe(false);
    expect(s.step).toBe('begin');
    expect(s.key).toBe('');
    expect(s.login).toBe('pena-biru');
    expect(s.line).toEqual({ key });
  });

  it('unknown ends on the line alone: no gate, no paper', () => {
    const s = recoverReduce(finish(), { type: 'finishArrived', reply: { kind: 'unknown' } });
    expect(s.step).toBe('end');
    expect(s.line).toEqual({ key: 'sync.recover.finishUnknown' });
  });

  it.each([
    ['too_weak', 'sync.strength.tooWeak'],
    ['kit_pending', 'sync.flow.kitPendingAdopt'],
    ['keys_unavailable', 'sync.keys.unavailable'],
  ] as const)('%s holds the password step with its line', (kind, key) => {
    const s = recoverReduce(finish(), { type: 'finishArrived', reply: { kind } as SyncRecoverFinish });
    expect(s.step).toBe('password');
    expect(s.line).toEqual({ key });
  });

  it('finished ends the flow; keys_not_saved opens the sheet; a failure maps its kind', () => {
    const done = recoverReduce(finish(), {
      type: 'finishArrived',
      reply: { kind: 'finished', account: {} } as unknown as SyncRecoverFinish,
    });
    expect(done.done).toBe(true);
    const keys = recoverReduce(finish(), { type: 'finishArrived', reply: { kind: 'keys_not_saved' } });
    expect(keys.keys).toBe(true);
    const failed = recoverReduce(finish(), { type: 'finishFailed', error: 'x', hold: false });
    expect(failed.line).toEqual({ key: 'sync.generic.unreachable' });
  });

  it('backs from the password step only, never while busy or keyed', () => {
    expect(recoverReduce(begun(), { type: 'back' }).step).toBe('begin');
    expect(recoverReduce(begun({ finishing: true }), { type: 'back' }).step).toBe('password');
    expect(recoverReduce(begun({ keys: true }), { type: 'back' }).step).toBe('password');
    expect(recoverReduce(createRecover(), { type: 'back' }).step).toBe('begin');
  });

  it('the keys sheet closes into done, a discard line, or the gone line', () => {
    const keyed = begun({ keys: true });
    expect(recoverReduce(keyed, { type: 'keysClosed', outcome: 'retried', orphaned: false }).done).toBe(true);
    const orphaned = recoverReduce(keyed, { type: 'keysClosed', outcome: 'discarded', orphaned: true });
    expect(orphaned.step).toBe('begin');
    expect(orphaned.line).toEqual({ key: 'sync.keys.discardOrphaned' });
    const plain = recoverReduce(keyed, { type: 'keysClosed', outcome: 'discarded', orphaned: false });
    expect(plain.line).toEqual({ key: 'sync.keys.discarded' });
    const gone = recoverReduce(keyed, { type: 'keysClosed', outcome: 'invalid', orphaned: false });
    expect(gone.line).toEqual({ key: 'sync.keysRetry.invalid' });
    const reaped = recoverReduce(keyed, { type: 'keysClosed', outcome: 'invalid', orphaned: true });
    expect(reaped.step).toBe('begin');
    expect(reaped.line).toEqual({ key: 'sync.keys.discardOrphaned' });
  });
});
