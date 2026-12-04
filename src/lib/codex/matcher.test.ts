import { describe, expect, it } from 'vitest';
import fixture from '../../../src-tauri/tests/fixtures/contract/mentions.json';
import type { Alias } from '../ipc/types/Alias';
import type { CodexPattern } from '../ipc/types/CodexPattern';
import { buildMatcher, mentionCounts } from './matcher';
import { buildPatterns, variants } from './patterns';

const entries = fixture.entries.map((e) => ({ ...e, aliases: e.aliases as Alias[] }));
const patterns = fixture.patterns as CodexPattern[];

describe('codex patterns (mentions.json)', () => {
  it('builds exactly the fixture patterns, in match order', () => {
    expect(buildPatterns(entries)).toEqual(patterns);
  });

  it('is independent of entry order', () => {
    expect(buildPatterns([...entries].reverse())).toEqual(patterns);
  });

  it('makes macron-free and long-vowel variants', () => {
    expect(variants('Ōno Kōhei')).toEqual(['Ōno Kōhei', 'Ono Kohei', 'Ouno Kouhei']);
    expect(variants('Mara')).toEqual(['Mara']);
  });
});

describe('codex matcher (mentions.json)', () => {
  const matcher = buildMatcher(patterns);
  for (const c of fixture.cases) {
    it(c.name, () => {
      const got = matcher.matchAll(c.text).map((m) => ({ start: m.start, end: m.end, entry: m.entryId, text: c.text.slice(m.start, m.end) }));
      expect(got).toEqual(c.expect);
    });
  }

  it('finds the same mentions line by line as in the whole text (the editor matches per line)', () => {
    for (const c of fixture.cases) {
      let at = 0;
      const perLine = c.text.split('\n').flatMap((line) => {
        const found = matcher.matchAll(line, at);
        at += line.length + 1;
        return found.map((m) => ({ start: m.start, end: m.end, entry: m.entryId, text: c.text.slice(m.start, m.end) }));
      });
      expect(perLine, c.name).toEqual(c.expect);
    }
  });

  it('counts per entry with the first mention', () => {
    const counts = mentionCounts(matcher.matchAll('Mara, Kai, Mara Kisaragi.'));
    expect(counts.get('mara0001')).toMatchObject({ count: 2, first: { start: 0, end: 4 } });
    expect(counts.get('kaia0001')?.count).toBe(1);
  });

  it('matches nothing without patterns', () => {
    expect(buildMatcher([]).matchAll('Mara')).toEqual([]);
  });
});

describe('codex linking off (mentions.json › unlinked)', () => {
  type Source = Parameters<typeof buildPatterns>[0][number];
  const u = (fixture as unknown as { unlinked?: { entries: Source[]; patterns: CodexPattern[]; cases: typeof fixture.cases } }).unlinked;
  const list: Source[] = u?.entries ?? [];

  it('the section is there, with an unlinked entry', () => {
    expect(u).toBeDefined();
    expect(u!.entries.some((e) => e.link === false)).toBe(true);
  });

  it('builds exactly its patterns (none of the unlinked entry)', () => {
    expect(buildPatterns(list)).toEqual(u!.patterns);
  });

  const matcher = buildMatcher(u?.patterns ?? []);
  for (const c of u?.cases ?? []) {
    it(c.name, () => {
      const got = matcher.matchAll(c.text).map((m) => ({ start: m.start, end: m.end, entry: m.entryId, text: c.text.slice(m.start, m.end) }));
      expect(got).toEqual(c.expect);
    });
  }

  it('a mutation that builds patterns for link: false is caught', () => {
    const linkedAgain = list.map((e) => ({ ...e, link: true }));
    expect(buildPatterns(linkedAgain)).not.toEqual(u!.patterns);
  });
});
