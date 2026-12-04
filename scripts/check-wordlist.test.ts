import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { LICENCES, MAX_BYTES, checkWordlist } from './check-wordlist';

const WORDS_PATH = 'crates/kalem-sync-crypto/data/id-common-words.v1.txt';
const META_PATH = 'crates/kalem-sync-crypto/data/id-common-words.v1.meta.json';

function validMeta(buf: Buffer, count: number): Record<string, unknown> {
  return {
    v: 1,
    language: 'id',
    file: 'id-common-words.v1.txt',
    count,
    bytes: buf.length,
    sha256: createHash('sha256').update(buf).digest('hex'),
    sources: [
      {
        id: 'test-source',
        title: 'Test Indonesian Corpus',
        url: 'https://example.org/id.txt',
        licence: 'ODC-BY-1.0',
        licenceUrl: 'https://opendatacommons.org/licenses/by/1-0/',
        attribution: 'Test attribution',
        fetched: '2026-12-03',
        rawSha256: 'a'.repeat(64),
      },
    ],
  };
}

describe('check-wordlist', () => {
  it('passes the bundled Indonesian wordlist and metadata', () => {
    const words = readFileSync(WORDS_PATH);
    const meta = readFileSync(META_PATH, 'utf8');
    expect(checkWordlist(words, meta)).toEqual([]);
  });

  it('rejects oversized files, bad lines, duplicates, file/sha mismatches, and disallowed licences', () => {
    const oversized = Buffer.alloc(MAX_BYTES, 'a');
    expect(checkWordlist(oversized, '{}')).toEqual(expect.arrayContaining([expect.stringContaining('limit')]));

    const badWords = Buffer.from('cinta\ncinta\nAB\nrahasia1\n', 'utf8');
    const meta = validMeta(badWords, 4);
    meta.file = 'wrong.txt';
    meta.sha256 = '0'.repeat(64);
    (meta.sources as Array<Record<string, unknown>>)[0].licence = 'CC-BY-SA-4.0';
    (meta.sources as Array<Record<string, unknown>>)[0].licenceUrl = 'http://insecure.example';
    const got = checkWordlist(badWords, JSON.stringify(meta));
    expect(got).toEqual(
      expect.arrayContaining([
        expect.stringContaining('expected 9000..15000'),
        expect.stringContaining('duplicate word "cinta"'),
        expect.stringContaining('"AB" does not match'),
        expect.stringContaining('"rahasia1" does not match'),
        expect.stringContaining('meta.file is "wrong.txt"'),
        expect.stringContaining('does not match actual sha256'),
        expect.stringContaining('licenceUrl must start with https://'),
        expect.stringContaining('not an allowed open licence'),
      ]),
    );
  });

  it('matches GPL-3.0-or-later-compatible open licences as whole ids only', () => {
    for (const ok of ['CC0-1.0', 'PDDL-1.0', 'MIT', 'BSD', 'BSD-2-Clause', 'BSD-3-Clause', 'Apache-2.0', 'CC-BY-4.0', 'ODC-BY-1.0', 'public-domain', 'PD']) {
      expect(LICENCES.test(ok), ok).toBe(true);
    }
    for (const bad of ['CC-BY-SA-4.0', 'CC-BY-NC-4.0', 'CC-BY-ND-4.0', 'proprietary', 'not MIT', 'ODC-BY-1.0-ish']) {
      expect(LICENCES.test(bad), bad).toBe(false);
    }
  });
});
