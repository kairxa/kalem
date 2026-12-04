import { describe, expect, it } from 'vitest';

import type { SyncNotice } from '../../ipc/types/SyncNotice';
import type { SyncSignup } from '../../ipc/types/SyncSignup';
import { createSignup, signupReduce, type SignupState } from './signup';

const NUMBER = '1234 5678 9012 3456';

const notices = [{ id: 'n-price' } as SyncNotice];

function atChallenge(over: Partial<SignupState> = {}): SignupState {
  return {
    ...createSignup(NUMBER),
    step: 'challenge',
    notices,
    noticesBusy: false,
    username: 'pena-biru',
    password: 'abacus lantern harbour ferry tide',
    ...over,
  };
}

function finishing(over: Partial<SignupState> = {}): SignupState {
  return atChallenge({ finishing: true, polling: false, ...over });
}

describe('sign-up: legal and login', () => {
  it('waits for the terms: no Continue until they load, a retry when they fail', () => {
    const s0 = createSignup(NUMBER);
    expect(s0.step).toBe('legal');
    expect(s0.noticesBusy).toBe(true);
    expect(signupReduce(s0, { type: 'continueLegal' })).toBe(s0);
    const failed = signupReduce(s0, { type: 'noticesFailed' });
    expect(failed.line).toEqual({ key: 'sync.signup.termsFailed' });
    expect(failed.noticesBusy).toBe(false);
    expect(signupReduce(failed, { type: 'continueLegal' }).step).toBe('legal');
    const retrying = signupReduce(failed, { type: 'retryNotices' });
    expect(retrying.noticesBusy).toBe(true);
    expect(retrying.line).toBeNull();
    const loaded = signupReduce(retrying, { type: 'noticesArrived', notices });
    expect(loaded.notices).toEqual(notices);
    expect(signupReduce(loaded, { type: 'continueLegal' }).step).toBe('login');
  });

  it('leaves the login step only with a picked kind and a non-blank username', () => {
    let s = signupReduce(signupReduce(createSignup(NUMBER), { type: 'noticesArrived', notices }), {
      type: 'continueLegal',
    });
    expect(signupReduce(s, { type: 'toPassword' })).toBe(s);
    s = signupReduce(s, { type: 'username', value: '  ' });
    expect(signupReduce(s, { type: 'toPassword' })).toBe(s);
    s = signupReduce(s, { type: 'username', value: 'pena-biru' });
    expect(signupReduce(s, { type: 'toPassword' }).step).toBe('password');
    const n = signupReduce({ ...s, step: 'login', username: '' }, { type: 'chooseKind', kind: 'number' });
    expect(signupReduce(n, { type: 'toPassword' }).step).toBe('password');
    const rerolled = signupReduce(n, { type: 'newNumber', value: '9999 8888 7777 6666' });
    expect(rerolled.number).toBe('9999 8888 7777 6666');
    expect(signupReduce(s, { type: 'newNumber', value: '0000 1111 2222 3333' })).toBe(s);
  });

  it('refuses a weak scored password, and only a scored-strong one passes', () => {
    const s = { ...atChallenge(), step: 'password' as const };
    const weak = signupReduce(s, { type: 'challengePassword', password: 'aa', strong: false, scored: true });
    expect(weak.step).toBe('password');
    expect(weak.line).toEqual({ key: 'sync.strength.tooWeak' });
    const strong = signupReduce(s, {
      type: 'challengePassword',
      password: 'abacus lantern harbour ferry tide',
      strong: true,
      scored: true,
    });
    expect(strong.step).toBe('challenge');
    expect(strong.password).toBe('abacus lantern harbour ferry tide');
    const unscored = signupReduce(s, { type: 'challengePassword', password: 'aa', strong: false, scored: false });
    expect(unscored.step).toBe('password');
    expect(unscored.line).toEqual({ key: 'sync.strength.tooWeak' });
  });

  it('never passes a blank new password', () => {
    const s = { ...atChallenge(), step: 'password' as const };
    for (const password of ['', '   ']) {
      const refused = signupReduce(s, { type: 'challengePassword', password, strong: false, scored: false });
      expect(refused.step).toBe('password');
      expect(refused.line).toEqual({ key: 'sync.strength.tooWeak' });
      const stale = signupReduce(s, { type: 'challengePassword', password, strong: true, scored: true });
      expect(stale.step).toBe('password');
      expect(stale.line).toEqual({ key: 'sync.strength.tooWeak' });
    }
  });

  it('backs one step at a time, never while busy or keyed', () => {
    expect(signupReduce(atChallenge(), { type: 'back' }).step).toBe('password');
    expect(signupReduce(atChallenge({ polling: true }), { type: 'back' }).step).toBe('challenge');
    expect(signupReduce(atChallenge({ openingBusy: true }), { type: 'back' }).step).toBe('challenge');
    expect(signupReduce(atChallenge({ keys: true }), { type: 'back' }).step).toBe('challenge');
    expect(signupReduce({ ...atChallenge(), step: 'password' }, { type: 'back' }).step).toBe('login');
    expect(signupReduce({ ...atChallenge(), step: 'login' }, { type: 'back' }).step).toBe('legal');
  });
});

describe('sign-up: the challenge', () => {
  it('opens once, waits, and announces the opened page', () => {
    const s = atChallenge();
    const opening = signupReduce(s, { type: 'toBrowser' });
    expect(opening.openingBusy).toBe(true);
    expect(opening.line).toBeNull();
    expect(signupReduce(opening, { type: 'toBrowser' })).toBe(opening);
    const waiting = signupReduce(signupReduce(opening, { type: 'startArrived' }), {
      type: 'openArrived',
      open: { kind: 'opened' },
    });
    expect(waiting.challenge).toBe('waiting');
    expect(waiting.polling).toBe(true);
    expect(waiting.announced).toBe('sync.openers.opened');
    expect(signupReduce(waiting, { type: 'toBrowser' })).toBe(waiting);
    expect(signupReduce(waiting, { type: 'pollArrived', poll: { kind: 'pending' } })).toBe(waiting);
    const passed = signupReduce(waiting, { type: 'pollArrived', poll: { kind: 'passed' } });
    expect(passed.finishing).toBe(true);
    expect(passed.polling).toBe(false);
  });

  it('a refused or unreadable opener keeps the challenge either way', () => {
    const opening = signupReduce(atChallenge(), { type: 'toBrowser' });
    const refused = signupReduce(opening, { type: 'openArrived', open: { kind: 'refused' } });
    expect(refused.line).toEqual({ key: 'sync.openers.refused' });
    expect(refused.challenge).toBe('ready');
    const down = signupReduce(signupReduce(atChallenge(), { type: 'toBrowser' }), {
      type: 'openArrived',
      open: { kind: 'keys_unavailable' },
    });
    expect(down.line).toEqual({ key: 'sync.keys.unavailable' });
    const kept = signupReduce(atChallenge({ challenge: 'kept' }), { type: 'toBrowser' });
    const keptRefused = signupReduce(kept, { type: 'openArrived', open: { kind: 'refused' } });
    expect(keptRefused.challenge).toBe('kept');
    for (const kind of ['no_customer', 'hidden', 'unknown'] as const) {
      const s = signupReduce(signupReduce(atChallenge(), { type: 'toBrowser' }), {
        type: 'openArrived',
        open: { kind },
      });
      expect(s.openingBusy).toBe(false);
      expect(s.line).toBeNull();
      expect(s.challenge).toBe('ready');
    }
  });

  it('a failed start or poll maps its kind; an invalid open is the gone line', () => {
    const opening = signupReduce(atChallenge(), { type: 'toBrowser' });
    expect(signupReduce(opening, { type: 'startFailed', error: { kind: 'busy' }, hold: false }).line).toEqual({
      key: 'sync.flow.busy',
    });
    expect(signupReduce(opening, { type: 'startFailed', error: { kind: 'busy' }, hold: true }).line).toEqual({
      key: 'sync.flow.keysHoldBusy',
    });
    expect(signupReduce(opening, { type: 'startFailed', error: { kind: 'io' }, hold: false }).line).toEqual({
      key: 'sync.flow.io',
    });
    expect(signupReduce(opening, { type: 'startFailed', error: 'x', hold: false }).line).toEqual({
      key: 'sync.generic.unreachable',
    });
    const invalid = signupReduce(opening, { type: 'openFailed', error: { kind: 'invalid' }, hold: false });
    expect(invalid.challenge).toBe('gone');
    expect(invalid.line).toEqual({ key: 'sync.signup.challengeGone' });
    const waiting = atChallenge({ challenge: 'waiting', polling: true });
    const pollFailed = signupReduce(waiting, { type: 'pollFailed', error: { kind: 'io' }, hold: false });
    expect(pollFailed.polling).toBe(false);
    expect(pollFailed.challenge).toBe('kept');
    expect(pollFailed.line).toEqual({ key: 'sync.flow.io' });
    const gone = signupReduce(waiting, { type: 'pollArrived', poll: { kind: 'gone' } });
    expect(gone.challenge).toBe('gone');
    expect(gone.line).toEqual({ key: 'sync.signup.challengeGone' });
  });

  it('cancels back to ready, and re-opens without leaving the wait', () => {
    const waiting = atChallenge({ challenge: 'waiting', polling: true });
    const cancelled = signupReduce(waiting, { type: 'cancelChallenge' });
    expect(cancelled.challenge).toBe('ready');
    expect(cancelled.polling).toBe(false);
    expect(signupReduce(atChallenge({ finishing: true }), { type: 'cancelChallenge' }).finishing).toBe(true);
    const again = signupReduce(waiting, { type: 'openAgain' });
    expect(again.openingBusy).toBe(true);
    expect(again.challenge).toBe('waiting');
    const reopened = signupReduce(again, { type: 'openArrived', open: { kind: 'opened' } });
    expect(reopened.challenge).toBe('waiting');
    expect(reopened.announced).toBe('sync.openers.opened');
    expect(signupReduce(atChallenge({ challenge: 'waiting', polling: true, finishing: true }), { type: 'openAgain' }))
      .toMatchObject({ openingBusy: false });
  });

  it('a refused or failed open from the wait keeps the wait with its poll', () => {
    const waiting = atChallenge({ challenge: 'waiting', polling: true, openingBusy: true });
    const refused = signupReduce(waiting, { type: 'openArrived', open: { kind: 'refused' } });
    expect(refused.challenge).toBe('waiting');
    expect(refused.polling).toBe(true);
    expect(refused.line).toEqual({ key: 'sync.openers.refused' });
    const down = signupReduce(waiting, { type: 'openArrived', open: { kind: 'keys_unavailable' } });
    expect(down.challenge).toBe('waiting');
    expect(down.polling).toBe(true);
    expect(down.line).toEqual({ key: 'sync.keys.unavailable' });
    const failed = signupReduce(waiting, { type: 'openFailed', error: { kind: 'busy' }, hold: false });
    expect(failed.challenge).toBe('waiting');
    expect(failed.polling).toBe(true);
    expect(failed.line).toEqual({ key: 'sync.flow.busy' });
    const kept = atChallenge({ challenge: 'kept', openingBusy: true });
    expect(signupReduce(kept, { type: 'openArrived', open: { kind: 'refused' } }).challenge).toBe('kept');
    expect(signupReduce(kept, { type: 'openFailed', error: { kind: 'io' }, hold: false }).challenge).toBe('kept');
  });
});

describe('sign-up: the finish', () => {
  const freshNumber = '9999 8888 7777 6666';

  it.each([
    ['closing', 'sync.signup.closed'],
    ['kdf_refused', 'sync.flow.kdfRefused'],
    ['kit_pending', 'sync.flow.kitPendingAdopt'],
    ['keys_unavailable', 'sync.keys.unavailable'],
  ] as const)('%s keeps the challenge with its line', (kind, key) => {
    const s = signupReduce(finishing(), { type: 'finishArrived', reply: { kind } as SyncSignup, freshNumber });
    expect(s.finishing).toBe(false);
    expect(s.challenge).toBe('kept');
    expect(s.line).toEqual({ key });
  });

  it('signed_up ends the flow; no_challenge restarts it', () => {
    const done = signupReduce(finishing(), {
      type: 'finishArrived',
      reply: { kind: 'signed_up', account: {} } as unknown as SyncSignup,
      freshNumber,
    });
    expect(done.done).toBe(true);
    expect(done.line).toBeNull();
    const gone = signupReduce(finishing(), {
      type: 'finishArrived',
      reply: { kind: 'no_challenge' },
      freshNumber,
    });
    expect(gone.challenge).toBe('gone');
    expect(gone.line).toEqual({ key: 'sync.signup.challengeGone' });
  });

  it('a taken or invalid login returns to the login step with the challenge kept', () => {
    const takenUser = signupReduce(finishing(), {
      type: 'finishArrived',
      reply: { kind: 'login_taken' },
      freshNumber,
    });
    expect(takenUser.step).toBe('login');
    expect(takenUser.challenge).toBe('kept');
    expect(takenUser.line).toEqual({ key: 'sync.signup.takenUsername' });
    const takenNumber = signupReduce(finishing({ loginKind: 'number' }), {
      type: 'finishArrived',
      reply: { kind: 'login_taken' },
      freshNumber,
    });
    expect(takenNumber.number).toBe(freshNumber);
    expect(takenNumber.line).toEqual({ key: 'sync.signup.takenNumber' });
    const invalid = signupReduce(finishing(), {
      type: 'finishArrived',
      reply: { kind: 'login_invalid' },
      freshNumber,
    });
    expect(invalid.step).toBe('login');
    expect(invalid.challenge).toBe('kept');
    expect(invalid.line).toEqual({ key: 'sync.signup.loginInvalid' });
  });

  it('too_weak returns to the password step with the challenge kept', () => {
    const s = signupReduce(finishing(), {
      type: 'finishArrived',
      reply: { kind: 'too_weak' },
      freshNumber,
    });
    expect(s.finishing).toBe(false);
    expect(s.step).toBe('password');
    expect(s.challenge).toBe('kept');
    expect(s.line).toEqual({ key: 'sync.strength.tooWeak' });
  });

  it('keys_not_saved opens the sheet; a failed finish maps its kind', () => {
    const keys = signupReduce(finishing(), {
      type: 'finishArrived',
      reply: { kind: 'keys_not_saved' },
      freshNumber,
    });
    expect(keys.keys).toBe(true);
    expect(keys.finishing).toBe(false);
    expect(keys.line).toBeNull();
    const failed = signupReduce(finishing(), { type: 'finishFailed', error: { kind: 'busy' }, hold: true });
    expect(failed.challenge).toBe('kept');
    expect(failed.line).toEqual({ key: 'sync.flow.keysHoldBusy' });
  });

  it('the keys sheet closes into done, a discard line, or the gone line', () => {
    const keyed = finishing({ keys: true });
    expect(signupReduce(keyed, { type: 'keysClosed', outcome: 'retried', orphaned: false }).done).toBe(true);
    const orphaned = signupReduce(keyed, { type: 'keysClosed', outcome: 'discarded', orphaned: true });
    expect(orphaned.step).toBe('login');
    expect(orphaned.challenge).toBe('ready');
    expect(orphaned.line).toEqual({ key: 'sync.keys.discardOrphaned' });
    const plain = signupReduce(keyed, { type: 'keysClosed', outcome: 'discarded', orphaned: false });
    expect(plain.line).toEqual({ key: 'sync.keys.discarded' });
    const gone = signupReduce(keyed, { type: 'keysClosed', outcome: 'invalid', orphaned: false });
    expect(gone.challenge).toBe('ready');
    expect(gone.line).toEqual({ key: 'sync.keysRetry.invalid' });
    const reaped = signupReduce(keyed, { type: 'keysClosed', outcome: 'invalid', orphaned: true });
    expect(reaped.step).toBe('login');
    expect(reaped.line).toEqual({ key: 'sync.keys.discardOrphaned' });
    expect(signupReduce(finishing(), { type: 'keysClosed', outcome: 'retried', orphaned: false })).toEqual(finishing());
  });
});
