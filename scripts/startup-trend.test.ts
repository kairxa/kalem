import { describe, expect, it } from 'vitest';

import { STARTUP_BUDGET_MS, TREND_HEADER, parseProcessStart, startupBudget, startupVerdict, trendLine } from '../e2e/real/startup.js';

describe('trendLine', () => {
  it('writes date,version,ms', () => {
    expect(TREND_HEADER).toBe('date,version,ms');
    expect(trendLine('2026-10-30T12:00:00.000Z', '0.1.0-alpha.2', 2314.6)).toBe('2026-10-30T12:00:00.000Z,0.1.0-alpha.2,2315');
  });
});

describe('startupBudget', () => {
  it('defaults to the warn-only 5 s', () => {
    expect(STARTUP_BUDGET_MS).toBe(5000);
    expect(startupBudget(undefined)).toEqual({ budget: 5000, userSet: false });
  });
  it('takes a positive number as the user\'s own budget', () => {
    expect(startupBudget('3000')).toEqual({ budget: 3000, userSet: true });
  });
  it('ignores what is not a positive number', () => {
    for (const v of ['', 'abc', '0', '-5', 'NaN']) {
      expect(startupBudget(v), JSON.stringify(v)).toEqual({ budget: 5000, userSet: false });
    }
  });
});

describe('startupVerdict', () => {
  it('passes on and under the budget', () => {
    expect(startupVerdict(5000, 5000, false)).toBe('ok');
    expect(startupVerdict(4999, 5000, true)).toBe('ok');
  });
  it('only warns over the default budget, fails over the user\'s', () => {
    expect(startupVerdict(5001, 5000, false)).toBe('warn');
    expect(startupVerdict(5001, 5000, true)).toBe('fail');
  });
});

describe('parseProcessStart', () => {
  it('reads the round-trip format with 7 fractional digits', () => {
    expect(parseProcessStart('2026-10-30T12:00:00.1234567+00:00')).toBe(Date.UTC(2026, 9, 30, 12, 0, 0, 123));
  });
  it('reads it with an offset and Windows line endings', () => {
    expect(parseProcessStart('2026-10-30T19:00:00.5+07:00\r\n')).toBe(Date.parse('2026-10-30T19:00:00.500+07:00'));
  });
  it('gives up on anything else', () => {
    for (const v of ['', 'not a date', '2026-10-30', null, undefined]) {
      expect(parseProcessStart(v), String(v)).toBeNull();
    }
  });
});
