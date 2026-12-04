import { describe, expect, it } from 'vitest';
import fixture from '../../../src-tauri/tests/fixtures/contract/mentions.json';
import type { CodexPattern } from '../ipc/types/CodexPattern';
import { maskCritic } from './critic';
import { buildMatcher } from './matcher';

interface CriticCase {
  name: string;
  text: string;
  expect: { start: number; end: number; entry: string; text: string }[];
}
const cases = ((fixture as { critic?: CriticCase[] }).critic ?? []) as CriticCase[];
const matcher = buildMatcher(fixture.patterns as CodexPattern[]);

describe('mentions and CriticMarkup (mentions.json › critic)', () => {
  it('has the critic section (≥ 8 cases)', () => expect(cases.length, 'mentions.json › critic is missing (Rust track)').toBeGreaterThanOrEqual(8));

  for (const c of cases) {
    it(c.name, () => {
      const masked = maskCritic(c.text);
      expect(masked.length).toBe(c.text.length);
      const got = matcher.matchAll(masked).map((m) => ({ start: m.start, end: m.end, entry: m.entryId, text: c.text.slice(m.start, m.end) }));
      expect(got).toEqual(c.expect);
    });
  }

  it('blanks only comment text, deletions and old sides, keeping line breaks', () => {
    expect(maskCritic('a {>>b c<<} {--d\r\ne--} {~~f~>g~~} {++h++} {==i==}')).toBe('a {>>   <<} {-- \r\n --} {~~ ~>g~~} {++h++} {==i==}');
    expect(maskCritic('no braces')).toBe('no braces');
  });
});
