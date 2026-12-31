import { describe, expect, it } from 'vitest';
import {
  BASELINE_ARCHIVE_RE,
  collectKeepSet,
  executePrune,
  extractPinnedBaseline,
  planBaselinePrune,
  type PruneDeps,
  type RefFileResult,
} from './prune-baselines.ts';

function fakeFetchScript(hex16: string, shaHex16 = hex16): string {
  const fullSha = shaHex16 + '0'.repeat(48);
  return [
    '#!/usr/bin/env bash',
    `URL="https://dl.kalem.ink/dev/baselines/baselines-${hex16}.tar.gz"`,
    `SHA256="${fullSha}"`,
    '',
  ].join('\n');
}

describe('prune-baselines.ts', () => {
  it('extracts pinned baseline archive, requires both URL and SHA256, and rejects duplicates', () => {
    expect(extractPinnedBaseline(fakeFetchScript('7bf28acdfab1cc62'))).toBe('baselines-7bf28acdfab1cc62.tar.gz');
    expect(() => extractPinnedBaseline(fakeFetchScript('7bf28acdfab1cc62', 'aaaaaaaaaaaaaaaa'))).toThrow(/does not match SHA256 prefix/);
    expect(() => extractPinnedBaseline('URL="https://dl.kalem.ink/dev/baselines/baselines-7bf28acdfab1cc62.tar.gz"\n')).toThrow(/exactly one SHA256=/);
    expect(() => extractPinnedBaseline(fakeFetchScript('7bf28acdfab1cc62') + `SHA256="${'b'.repeat(64)}"\n`)).toThrow(/exactly one SHA256=/);
    expect(() => extractPinnedBaseline('URL="https://example.com/foo.tar.gz"\nSHA256="' + '0'.repeat(64) + '"\n')).toThrow(/no pinned R2 baseline URL/);
  });

  it('collects pinned archives from origin/main, release/*, and working tree while failing closed on missing main or worktree', () => {
    const files: Record<string, RefFileResult> = {
      'refs/heads/main': { kind: 'present', content: fakeFetchScript('1111111111111111') },
      'refs/remotes/origin/main': { kind: 'present', content: fakeFetchScript('1111111111111111') },
      'refs/remotes/origin/release/0.1': { kind: 'present', content: fakeFetchScript('2222222222222222') },
      'refs/remotes/origin/release/0.0': { kind: 'absent' },
    };
    const keep = collectKeepSet({
      refs: Object.keys(files),
      readRefFile: (ref) => files[ref],
      worktreeFile: fakeFetchScript('3333333333333333'),
    });
    expect([...keep].sort()).toEqual([
      'baselines-1111111111111111.tar.gz',
      'baselines-2222222222222222.tar.gz',
      'baselines-3333333333333333.tar.gz',
    ]);

    expect(() =>
      collectKeepSet({
        refs: ['refs/heads/main'],
        readRefFile: () => ({ kind: 'present', content: fakeFetchScript('1111111111111111') }),
        worktreeFile: fakeFetchScript('1111111111111111'),
      }),
    ).toThrow(/origin\/main is missing/);

    expect(() =>
      collectKeepSet({
        refs: ['refs/remotes/origin/main'],
        readRefFile: () => ({ kind: 'present', content: fakeFetchScript('1111111111111111') }),
        worktreeFile: null,
      }),
    ).toThrow(/working tree scripts\/fetch-baselines.sh is missing/);
  });

  it('deletes only unpinned baselines-<hex16>.tar.gz archives and ignores unrelated files', () => {
    const keepSet = new Set([
      'baselines-7bf28acdfab1cc62.tar.gz',
      'baselines-2e7aac2e88586167.tar.gz',
    ]);
    const remote = [
      'baselines-7bf28acdfab1cc62.tar.gz',
      'baselines-2e7aac2e88586167.tar.gz',
      'baselines-0000111122223333.tar.gz',
      'baselines-deadbeefcafebabe.tar.gz',
      'baselines-short.tar.gz',
      'README.txt',
      'other-archive.tar.gz',
    ];
    const plan = planBaselinePrune(remote, keepSet);
    expect(plan.keep).toEqual([
      'baselines-2e7aac2e88586167.tar.gz',
      'baselines-7bf28acdfab1cc62.tar.gz',
    ]);
    expect(plan.delete).toEqual([
      'baselines-0000111122223333.tar.gz',
      'baselines-deadbeefcafebabe.tar.gz',
    ]);
    expect(plan.ignored).toEqual([
      'README.txt',
      'baselines-short.tar.gz',
      'other-archive.tar.gz',
    ]);
    expect(BASELINE_ARCHIVE_RE.test('baselines-7bf28acdfab1cc62.tar.gz')).toBe(true);
    expect(BASELINE_ARCHIVE_RE.test('baselines-7bf28acdfab1cc6G.tar.gz')).toBe(false);
  });

  it('refuses to delete anything if zero remote files match the local keep set', () => {
    const keepSet = new Set(['baselines-aaaaaaaaaaaaaaaa.tar.gz']);
    expect(() =>
      planBaselinePrune(['baselines-bbbbbbbbbbbbbbbb.tar.gz'], keepSet),
    ).toThrow(/none of the remote archives match/);
  });

  describe('executePrune apply integration', () => {
    function makeDeps(overrides: Partial<PruneDeps> = {}) {
      const deleted: string[] = [];
      let fetched = 0;
      const deps: PruneDeps = {
        fetchOriginRefs: () => {
          fetched += 1;
        },
        listProtectedRefs: () => ['refs/remotes/origin/main', 'refs/remotes/origin/release/0.1'],
        readGitRefFile: (ref) =>
          ref.endsWith('main')
            ? { kind: 'present', content: fakeFetchScript('1111111111111111') }
            : { kind: 'present', content: fakeFetchScript('2222222222222222') },
        readWorktreeFile: () => fakeFetchScript('1111111111111111'),
        listRemoteFiles: () => [
          'baselines-1111111111111111.tar.gz',
          'baselines-2222222222222222.tar.gz',
          'baselines-9999999999999999.tar.gz',
        ],
        deleteRemoteFile: (name) => {
          deleted.push(name);
        },
        ...overrides,
      };
      return { deps, deleted, getFetched: () => fetched };
    }

    it('fetches origin refs and deletes only unpinned archives on --apply', () => {
      const { deps, deleted, getFetched } = makeDeps();
      const plan = executePrune({ apply: true, deps });
      expect(getFetched()).toBe(1);
      expect(plan.delete).toEqual(['baselines-9999999999999999.tar.gz']);
      expect(deleted).toEqual(['baselines-9999999999999999.tar.gz']);
    });

    it('performs zero deletions when git fetch fails', () => {
      const { deps, deleted } = makeDeps({
        fetchOriginRefs: () => {
          throw new Error('git fetch origin failed');
        },
      });
      expect(() => executePrune({ apply: true, deps })).toThrow(/git fetch origin failed/);
      expect(deleted).toEqual([]);
    });

    it('performs zero deletions when reading a release ref fails with a Git error', () => {
      const { deps, deleted } = makeDeps({
        readGitRefFile: (ref) => {
          if (ref.includes('release/0.1')) throw new Error('git show failed');
          return { kind: 'present', content: fakeFetchScript('1111111111111111') };
        },
      });
      expect(() => executePrune({ apply: true, deps })).toThrow(/git show failed/);
      expect(deleted).toEqual([]);
    });

    it('performs zero deletions when a ref contains indented duplicate URL or SHA256 assignments', () => {
      const ambiguous =
        fakeFetchScript('1111111111111111') +
        '  URL="https://dl.kalem.ink/dev/baselines/baselines-9999999999999999.tar.gz"\n' +
        `  SHA256="9999999999999999${'0'.repeat(48)}"\n`;
      const { deps, deleted } = makeDeps({
        readWorktreeFile: () => ambiguous,
      });
      expect(() => executePrune({ apply: true, deps })).toThrow(/exactly one URL=/);
      expect(deleted).toEqual([]);
    });

    it('performs zero deletions when protected pins change between list and delete', () => {
      let calls = 0;
      const { deps, deleted } = makeDeps({
        readWorktreeFile: () => {
          calls += 1;
          return calls === 1 ? fakeFetchScript('1111111111111111') : fakeFetchScript('9999999999999999');
        },
      });
      expect(() => executePrune({ apply: true, deps })).toThrow(/pin set changed during run/);
      expect(deleted).toEqual([]);
    });
  });
});
