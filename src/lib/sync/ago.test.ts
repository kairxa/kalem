import { afterEach, describe, expect, it } from 'vitest';

import { setLocale } from '../i18n';
import { agoText, formatTime } from './ago';

afterEach(() => setLocale('en'));

const MIN = 60_000;

describe('agoText', () => {
  it('reads "just now" under a minute, with nothing settled, and against a backwards clock', () => {
    expect(agoText(1_000_000, 1_000_000 + 30_000)).toBe('just now');
    expect(agoText(null, 1_000_000)).toBe('just now');
    expect(agoText(1_000_000 + 5_000, 1_000_000)).toBe('just now');
    setLocale('id');
    expect(agoText(1_000_000, 1_000_000 + 30_000)).toBe('baru saja');
    expect(agoText(null, 1_000_000)).toBe('baru saja');
  });

  it('minutes, hours, and days in English', () => {
    expect(agoText(0, 5 * MIN)).toBe('5 minutes ago');
    expect(agoText(0, 59 * MIN)).toBe('59 minutes ago');
    expect(agoText(0, 60 * MIN)).toBe('1 hour ago');
    expect(agoText(0, 5 * 60 * MIN)).toBe('5 hours ago');
    expect(agoText(0, 23 * 60 * MIN)).toBe('23 hours ago');
    expect(agoText(0, 24 * 60 * MIN)).toBe('yesterday');
    expect(agoText(0, 3 * 24 * 60 * MIN)).toBe('3 days ago');
  });

  it('minutes, hours, and days in Indonesian', () => {
    setLocale('id');
    expect(agoText(0, 5 * MIN)).toBe('5 menit yang lalu');
    expect(agoText(0, 60 * MIN)).toBe('1 jam yang lalu');
    expect(agoText(0, 5 * 60 * MIN)).toBe('5 jam yang lalu');
    expect(agoText(0, 24 * 60 * MIN)).toBe('kemarin');
    expect(agoText(0, 3 * 24 * 60 * MIN)).toBe('3 hari yang lalu');
  });
});

describe('formatTime', () => {
  it('reads the local clock (the 07.00 pin is e2e\'s, under Asia/Jakarta)', () => {
    expect(formatTime(1_800_057_600_000)).toMatch(/^\d{2}[.:]\d{2}$/);
  });
});
