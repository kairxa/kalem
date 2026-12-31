import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { rcloneEnv } from './release-upload.ts';

export const BASELINE_ARCHIVE_RE = /^baselines-([0-9a-f]{16})\.tar\.gz$/;
const FETCH_URL_LINE_RE = /^[ \t]*(?:export[ \t]+)?URL=(.*)$/gm;
const FETCH_SHA_LINE_RE = /^[ \t]*(?:export[ \t]+)?SHA256=(.*)$/gm;
const FETCH_URL_VAL_RE = /^"https:\/\/dl\.kalem\.ink\/dev\/baselines\/(baselines-[0-9a-f]{16}\.tar\.gz)"$/;
const FETCH_SHA_VAL_RE = /^"([0-9a-f]{64})"$/;

export function extractPinnedBaseline(fetchScriptContent: string): string {
  const urlMatches = [...fetchScriptContent.matchAll(FETCH_URL_LINE_RE)];
  if (urlMatches.length !== 1) {
    throw new Error(`fetch-baselines.sh must define exactly one URL= assignment (found ${urlMatches.length})`);
  }
  const urlVal = FETCH_URL_VAL_RE.exec(urlMatches[0][1].trim());
  if (!urlVal) {
    throw new Error('fetch-baselines.sh has no pinned R2 baseline URL matching baselines-<hex16>.tar.gz');
  }
  const shaMatches = [...fetchScriptContent.matchAll(FETCH_SHA_LINE_RE)];
  if (shaMatches.length !== 1) {
    throw new Error(`fetch-baselines.sh must define exactly one SHA256= assignment (found ${shaMatches.length})`);
  }
  const shaVal = FETCH_SHA_VAL_RE.exec(shaMatches[0][1].trim());
  if (!shaVal) {
    throw new Error('fetch-baselines.sh has an invalid SHA256= value');
  }
  const archive = urlVal[1];
  const prefix = shaVal[1].slice(0, 16);
  if (archive !== `baselines-${prefix}.tar.gz`) {
    throw new Error(`fetch-baselines.sh archive ${archive} does not match SHA256 prefix ${prefix}`);
  }
  return archive;
}

export type RefFileResult =
  | { kind: 'present'; content: string }
  | { kind: 'absent' };

export function collectKeepSet(opts: {
  refs: string[];
  readRefFile: (ref: string) => RefFileResult;
  worktreeFile: string | null;
  requireOriginMain?: boolean;
}): Set<string> {
  if (opts.worktreeFile === null) {
    throw new Error('Refusing to prune R2 baselines: working tree scripts/fetch-baselines.sh is missing');
  }
  if (opts.requireOriginMain !== false && !opts.refs.includes('refs/remotes/origin/main')) {
    throw new Error('Refusing to prune R2 baselines: authoritative ref refs/remotes/origin/main is missing');
  }
  const keep = new Set<string>();
  keep.add(extractPinnedBaseline(opts.worktreeFile));
  for (const ref of opts.refs) {
    const res = opts.readRefFile(ref);
    if (res.kind === 'absent') {
      if (ref === 'refs/remotes/origin/main' || ref === 'refs/heads/main') {
        throw new Error(`Refusing to prune R2 baselines: ${ref} has no scripts/fetch-baselines.sh`);
      }
      continue;
    }
    keep.add(extractPinnedBaseline(res.content));
  }
  if (keep.size === 0) {
    throw new Error('Refusing to prune R2 baselines: keep set is empty');
  }
  return keep;
}

interface PrunePlan {
  keep: string[];
  delete: string[];
  ignored: string[];
}

export function planBaselinePrune(remoteFiles: string[], keepSet: Set<string>): PrunePlan {
  if (keepSet.size === 0) {
    throw new Error('Refusing to prune R2 baselines: keep set is empty');
  }
  const keep: string[] = [];
  const del: string[] = [];
  const ignored: string[] = [];
  for (const raw of remoteFiles) {
    const name = raw.trim();
    if (!name) continue;
    if (!BASELINE_ARCHIVE_RE.test(name)) {
      ignored.push(name);
      continue;
    }
    if (keepSet.has(name)) {
      keep.push(name);
    } else {
      del.push(name);
    }
  }
  keep.sort();
  del.sort();
  ignored.sort();
  if (del.length > 0 && keep.length === 0) {
    throw new Error('Refusing to prune R2 baselines: none of the remote archives match the local keep set');
  }
  return { keep, delete: del, ignored };
}

export interface PruneDeps {
  fetchOriginRefs: () => void;
  listProtectedRefs: () => string[];
  readGitRefFile: (ref: string) => RefFileResult;
  readWorktreeFile: () => string | null;
  listRemoteFiles: () => string[];
  deleteRemoteFile: (name: string) => void;
}

export function executePrune(opts: { apply: boolean; deps: PruneDeps }): PrunePlan {
  if (opts.apply) {
    opts.deps.fetchOriginRefs();
  }
  const computeKeep = () => {
    const refs = opts.deps.listProtectedRefs();
    const worktreeFile = opts.deps.readWorktreeFile();
    return collectKeepSet({
      refs,
      readRefFile: opts.deps.readGitRefFile,
      worktreeFile,
      requireOriginMain: true,
    });
  };
  const keepBefore = computeKeep();
  const remoteFiles = opts.deps.listRemoteFiles();
  const plan = planBaselinePrune(remoteFiles, keepBefore);
  if (!opts.apply || plan.delete.length === 0) {
    return plan;
  }
  const keepVerify = computeKeep();
  const beforeSorted = [...keepBefore].sort().join(',');
  const verifySorted = [...keepVerify].sort().join(',');
  if (beforeSorted !== verifySorted) {
    throw new Error('Refusing to prune R2 baselines: protected pin set changed during run');
  }
  for (const name of plan.delete) {
    if (keepVerify.has(name) || !BASELINE_ARCHIVE_RE.test(name)) {
      throw new Error(`Refusing to delete unexpected or protected archive: ${name}`);
    }
    opts.deps.deleteRemoteFile(name);
  }
  return plan;
}

function fetchOriginRefs(): void {
  const r = spawnSync(
    'git',
    [
      'fetch',
      '--prune',
      'origin',
      '+refs/heads/main:refs/remotes/origin/main',
      '+refs/heads/release/*:refs/remotes/origin/release/*',
    ],
    { encoding: 'utf8' },
  );
  if (r.status !== 0) {
    throw new Error(`git fetch origin failed (refusing to prune with stale refs): ${r.stderr.trim()}`);
  }
}

function listProtectedRefs(): string[] {
  const refs = new Set<string>();
  const patterns = ['refs/heads/main', 'refs/remotes/origin/main', 'refs/heads/release/*', 'refs/remotes/origin/release/*'];
  const r = spawnSync('git', ['for-each-ref', '--format=%(refname)', ...patterns], { encoding: 'utf8' });
  if (r.status !== 0) {
    throw new Error(`git for-each-ref failed: ${r.stderr.trim()}`);
  }
  for (const line of r.stdout.split('\n')) {
    const ref = line.trim();
    if (ref) refs.add(ref);
  }
  return [...refs].sort();
}

function readGitRefFile(ref: string): RefFileResult {
  const ls = spawnSync('git', ['ls-tree', '-r', '--name-only', ref, '--', 'scripts/fetch-baselines.sh'], {
    encoding: 'utf8',
  });
  if (ls.status !== 0) {
    throw new Error(`git ls-tree failed for ${ref}: ${ls.stderr.trim()}`);
  }
  if (!ls.stdout.trim()) {
    return { kind: 'absent' };
  }
  const show = spawnSync('git', ['show', `${ref}:scripts/fetch-baselines.sh`], { encoding: 'utf8' });
  if (show.status !== 0) {
    throw new Error(`git show failed for ${ref}:scripts/fetch-baselines.sh: ${show.stderr.trim()}`);
  }
  return { kind: 'present', content: show.stdout };
}

function hasRclone(): boolean {
  const r = spawnSync('rclone', ['version'], { encoding: 'utf8' });
  return r.status === 0;
}

function main() {
  const args = process.argv.slice(2);
  let apply = false;
  let strict = false;
  let envFile = join(homedir(), '.config/kalem/release.env');

  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (a === '--apply') apply = true;
    else if (a === '--dry-run') apply = false;
    else if (a === '--strict') strict = true;
    else if (a === '--env-file' && args[i + 1]) {
      envFile = args[++i];
    } else if (a === '--help' || a === '-h') {
      console.log('Usage: bun scripts/prune-baselines.ts [--dry-run | --apply] [--strict] [--env-file <path>]');
      process.exit(0);
    } else {
      console.error(`prune-baselines: unknown argument: ${a}`);
      process.exit(2);
    }
  }

  if (!existsSync(envFile)) {
    if (strict) {
      console.error(`prune-baselines: missing R2 env file at ${envFile}`);
      process.exit(1);
    }
    console.log(`prune-baselines: skipped (no R2 config at ${envFile})`);
    process.exit(0);
  }
  if (!hasRclone()) {
    if (strict) {
      console.error('prune-baselines: rclone is not installed');
      process.exit(1);
    }
    console.log('prune-baselines: skipped (rclone not installed)');
    process.exit(0);
  }

  const r2Env = rcloneEnv(envFile);
  const bucket = r2Env.KALEM_R2_BUCKET;
  const childEnv = { ...process.env, ...r2Env };
  const worktreePath = 'scripts/fetch-baselines.sh';

  const plan = executePrune({
    apply,
    deps: {
      fetchOriginRefs,
      listProtectedRefs,
      readGitRefFile,
      readWorktreeFile: () => (existsSync(worktreePath) ? readFileSync(worktreePath, 'utf8') : null),
      listRemoteFiles: () => {
        const ls = spawnSync('rclone', ['lsf', '--files-only', `R2:${bucket}/dev/baselines`], {
          encoding: 'utf8',
          env: childEnv,
        });
        if (ls.status !== 0) {
          throw new Error(`rclone lsf failed: ${ls.stderr.trim()}`);
        }
        return ls.stdout.split('\n').map((l) => l.trim()).filter(Boolean);
      },
      deleteRemoteFile: (name) => {
        const del = spawnSync('rclone', ['deletefile', `R2:${bucket}/dev/baselines/${name}`], {
          encoding: 'utf8',
          env: childEnv,
        });
        if (del.status !== 0) {
          throw new Error(`failed to delete dev/baselines/${name}: ${del.stderr.trim()}`);
        }
      },
    },
  });

  console.log(`prune-baselines: keep=${plan.keep.length}, delete=${plan.delete.length}, ignored=${plan.ignored.length}`);
  for (const name of plan.keep) console.log(`  keep   dev/baselines/${name}`);
  for (const name of plan.delete) console.log(`  ${apply ? 'deleted' : 'would-delete'} dev/baselines/${name}`);
}

if (import.meta.main) {
  main();
}
