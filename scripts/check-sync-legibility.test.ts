import { execFileSync } from 'node:child_process';
import { describe, expect, it } from 'vitest';

describe('check-sync-legibility pre-filter', () => {
  it('matches unfiltered evaluation identically on synthetic violations', () => {
    const out = execFileSync('python3', ['scripts/check-sync-legibility.py', '--self-test-synthetic'], {
      encoding: 'utf8',
    });
    expect(out).toContain('ok  prefilter equivalence (synthetic:');
  });
});
