import { cleanup, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';

import { setLocale } from '../i18n';
import { formatIsoDate } from '../i18n/dates';
import type { SyncAccountNotice } from '../ipc/types/SyncAccountNotice';
import type { SyncAccountStatus } from '../ipc/types/SyncAccountStatus';
import type { SyncAccountView } from '../ipc/types/SyncAccountView';
import stateFixtures from '../../dev/sync-state-fixtures.json';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import AccountBlock from './components/AccountBlock.svelte';
import { ts } from './i18n';
import {
  KEYS_STORE_KEYS,
  LOGIN_KEYS,
  PLATFORM_KEYS,
  STATE_KEYS,
  UNAVAILABLE_KEYS,
  billingStatusInfo,
  kitState,
  nextTrialReminder,
  noticeLine,
  redeemLine,
  showDeleteOn,
  showTrialUntil,
  signoutToast,
  sizesKey,
  trialReminder,
} from './account';

const states = stateFixtures as Record<string, SyncSnapshot>;
const trialView = states['stop-426'].account!.view!;
const clone = <T>(v: T): T => structuredClone(v);

describe('kitState (M1)', () => {
  it('a pending kit gates, whatever the day says', () => {
    expect(kitState(true, null)).toBe('pending');
    expect(kitState(true, '2027-01-15')).toBe('pending');
  });
  it('a day reads saved, null reads neutral — never saved for null', () => {
    expect(kitState(false, '2027-01-15')).toBe('saved');
    expect(kitState(false, null)).toBe('none');
  });
});

describe('account row rules', () => {
  it('the trial-until row shows only while trial', () => {
    expect((['trial', 'active', 'read_only', 'none'] as SyncAccountStatus[]).map(showTrialUntil)).toEqual([
      true,
      false,
      false,
      false,
    ]);
  });
  it('the delete-on row hides while active', () => {
    expect((['trial', 'active', 'read_only', 'none'] as SyncAccountStatus[]).map(showDeleteOn)).toEqual([
      true,
      false,
      true,
      true,
    ]);
  });
});

describe('trial reminders', () => {
  const day = 86_400_000;
  const end = 14 * day;
  const trial = { ...trialView, trial_until: end };

  it('keeps days 1–11 silent and changes copy at the exact last-three-day and last-day boundaries', () => {
    expect(trialReminder(trial, 4 * day)).toBeNull();
    expect(trialReminder(trial, 11 * day - 1)).toBeNull();
    expect(trialReminder(trial, 11 * day)).toBe('ending');
    expect(trialReminder(trial, 13 * day - 1)).toBe('ending');
    expect(trialReminder(trial, 13 * day)).toBe('today');
    expect(trialReminder(trial, end)).toBeNull();
    expect([4 * day, 11 * day, 13 * day, end].map((now) => nextTrialReminder(trial, now)))
      .toEqual([11 * day, 13 * day, end, null]);
  });

  it('names the ended trial only while its copies can still be downloaded', () => {
    const ended: SyncAccountView = { ...trial, state: 'read_only', paid_until: null, delete_on: end + 14 * day };
    expect(trialReminder(ended, end)).toBe('ended');
    expect(trialReminder(ended, ended.delete_on)).toBeNull();
    expect(trialReminder({ ...ended, paid_until: end + day }, end + 2 * day)).toBeNull();
    expect(trialReminder({ ...trial, state: 'active' }, 13 * day)).toBeNull();
  });
});

describe('noticeLine (M16)', () => {
  it('no notice renders no line', () => {
    expect(noticeLine(null)).toBeNull();
  });
  it('breach_warning carries its act-by day as written (the component formats it)', () => {
    const notice = { code: { kind: 'breach_warning' }, day: '2027-01-04', act_by: '2027-02-01' } as SyncAccountNotice;
    expect(noticeLine(notice)).toEqual({ key: 'sync.account.noticeBreach', vars: { act_by: '2027-02-01' } });
  });
  it('breach_warning without its day renders no line (3a-2 fix: no approved day-less form)', () => {
    const notice = { code: { kind: 'breach_warning' }, day: '2027-01-04', act_by: null } as SyncAccountNotice;
    expect(noticeLine(notice)).toBeNull();
  });
  it('heavy_use carries its act-by day as written (the component formats it)', () => {
    const notice = { code: { kind: 'heavy_use' }, day: '2054-11-02', act_by: '2054-11-15' } as SyncAccountNotice;
    expect(noticeLine(notice)).toEqual({ key: 'sync.account.noticeHeavyUse', vars: { act_by: '2054-11-15' } });
  });
  it('heavy_use without its day renders no line (no approved day-less form)', () => {
    const notice = { code: { kind: 'heavy_use' }, day: '2054-11-02', act_by: null } as SyncAccountNotice;
    expect(noticeLine(notice)).toBeNull();
  });
  it('renewal_refund and held land their lines', () => {
    expect(noticeLine({ code: { kind: 'renewal_refund' }, day: '2027-01-04', act_by: null } as SyncAccountNotice)).toEqual({
      key: 'sync.account.noticeRefund',
      vars: {},
    });
    expect(noticeLine({ code: { kind: 'held' }, day: '2027-01-04', act_by: null } as SyncAccountNotice)).toEqual({
      key: 'sync.stop.heldPill',
      vars: {},
    });
  });
  it('an unknown code shows as given', () => {
    const notice = { code: { kind: 'other', code: 'future_9' }, day: '2027-01-04', act_by: null } as SyncAccountNotice;
    expect(noticeLine(notice)).toEqual({ key: 'sync.account.noticeOther', vars: { code: 'future_9' } });
  });
});

describe('redeemLine', () => {
  it('a moved paid day reads the paid line', () => {
    const next = clone(trialView);
    next.paid_until = 1_797_000_000_000;
    expect(redeemLine(trialView, next)).toEqual({ key: 'sync.billing.redeemed', millis: 1_797_000_000_000 });
  });
  it('a moved trial day alone reads the trial line', () => {
    const next = clone(trialView);
    next.trial_until = 1_797_000_000_000;
    expect(redeemLine(trialView, next)).toEqual({ key: 'sync.billing.redeemedTrial', millis: 1_797_000_000_000 });
  });
  it('with no view before, the new paid day wins, else the new trial day', () => {
    const paid = clone(trialView);
    paid.paid_until = 1_797_000_000_000;
    expect(redeemLine(null, paid)).toEqual({ key: 'sync.billing.redeemed', millis: 1_797_000_000_000 });
    expect(redeemLine(null, clone(trialView))).toEqual({ key: 'sync.billing.redeemedTrial', millis: trialView.trial_until });
  });
  it('when neither moved, the new paid day wins, else the new trial day', () => {
    const paid = clone(trialView);
    paid.paid_until = 1_797_000_000_000;
    expect(redeemLine(paid, clone(paid))).toEqual({ key: 'sync.billing.redeemed', millis: 1_797_000_000_000 });
    expect(redeemLine(trialView, clone(trialView))).toEqual({
      key: 'sync.billing.redeemedTrial',
      millis: trialView.trial_until,
    });
  });
});

describe('signoutToast', () => {
  it('both true reads done; one false reads its line; both false stacks', () => {
    expect(signoutToast(true, true)).toEqual({ first: 'sync.signout.done', second: null });
    expect(signoutToast(false, true)).toEqual({ first: 'sync.signout.notRevoked', second: null });
    expect(signoutToast(true, false)).toEqual({ first: 'sync.signout.keysLeft', second: null });
    expect(signoutToast(false, false)).toEqual({ first: 'sync.signout.notRevoked', second: 'sync.signout.keysLeftClause' });
  });
});

describe('sizesKey', () => {
  it('a size never renders for null', () => {
    expect(sizesKey(424242, 1048576)).toBe('sync.storage.sizes');
    expect(sizesKey(null, 1048576)).toBe('sync.storage.bookUnknown');
    expect(sizesKey(424242, null)).toBe('sync.storage.localHistoryUnknown');
    expect(sizesKey(null, null)).toBe('sync.storage.unknown');
  });
  it('zero is a size, not an unknown', () => {
    expect(sizesKey(0, 0)).toBe('sync.storage.sizes');
  });
});

describe('exhaustive maps', () => {
  it('every enum value lands a key', () => {
    expect(Object.keys(LOGIN_KEYS).sort()).toEqual(['number', 'username']);
    expect(Object.keys(STATE_KEYS).sort()).toEqual(['active', 'none', 'read_only', 'trial']);
    expect(Object.keys(PLATFORM_KEYS).sort()).toEqual(['android', 'ios', 'linux', 'mac_os', 'web', 'windows']);
    expect(Object.keys(KEYS_STORE_KEYS).sort()).toEqual(['keychain', 'prompt']);
    expect(Object.keys(UNAVAILABLE_KEYS).sort()).toEqual(['keys_unavailable', 'offline', 'stopped']);
  });
});

describe('views used', () => {
  it('the trial view carries no paid or code time (so the redeem tests move it)', () => {
    const view: SyncAccountView = trialView;
    expect(view.state).toBe('trial');
    expect(view.paid_until).toBeNull();
    expect(view.code_until).toBeNull();
  });
});

describe('AccountBlock heavy_use notice', () => {
  afterEach(() => {
    cleanup();
    setLocale('en');
  });

  for (const lang of ['en', 'id'] as const) {
    it(`renders the formatted act-by date in ${lang} and hides the raw ISO day`, () => {
      setLocale(lang);
      const view: SyncAccountView = {
        ...clone(trialView),
        notice: { code: { kind: 'heavy_use' }, day: '2054-11-02', act_by: '2054-11-15' },
      };
      const { container } = render(AccountBlock, { view, unavailable: null, failed: false, onRetry: () => {} });
      const formatted = formatIsoDate('2054-11-15')!;
      expect(container.textContent).toContain(ts('sync.account.noticeHeavyUse', { act_by: formatted }));
      expect(container.textContent).not.toContain('2054-11-15');
    });
  }

  it('renders no heavy_use line when act_by is null', () => {
    const view: SyncAccountView = {
      ...clone(trialView),
      notice: { code: { kind: 'heavy_use' }, day: '2054-11-02', act_by: null },
    };
    const { container } = render(AccountBlock, { view, unavailable: null, failed: false, onRetry: () => {} });
    expect(container.textContent).not.toContain('hello@kalem.ink');
  });
});

describe('billingStatusInfo', () => {
  it('maps known billing statuses to localized keys and tones', () => {
    expect(billingStatusInfo('active')).toEqual({
      labelKey: 'sync.billing.statusActive',
      fallback: 'Active',
      tone: 'active',
      untilKey: 'sync.billing.rowPaidUntil',
    });
    expect(billingStatusInfo('trialing').labelKey).toBe('sync.billing.statusTrial');
    expect(billingStatusInfo('past-due').tone).toBe('warn');
    expect(billingStatusInfo('paused').tone).toBe('muted');
    expect(billingStatusInfo('cancelled').labelKey).toBe('sync.billing.statusCanceled');
    expect(billingStatusInfo('refunded').labelKey).toBe('sync.billing.statusRefunded');
    expect(billingStatusInfo('expired').labelKey).toBe('sync.billing.statusExpired');
  });

  it('falls back cleanly for unknown billing statuses', () => {
    expect(billingStatusInfo('grace_period')).toEqual({
      labelKey: null,
      fallback: 'Grace period',
      tone: 'ended',
      untilKey: 'sync.billing.rowUntil',
    });
  });
});
