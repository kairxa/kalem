import { spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, linkSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, readlinkSync, realpathSync, renameSync, rmSync, unlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';

export interface SyncResult {
  written: string[];
  removed: string[];
  unchanged: number;
  manifestUpdated: boolean;
}

export interface SyncOptions {
  root?: string;
  manifestPath?: string;
  allowedSymlinkTarget?: string;
  allowAndroidWebLink?: boolean;
}

const kind = (path: string): 'file' | 'dir' | 'symlink' | 'other' | null => {
  try {
    const st = lstatSync(path);
    if (st.isSymbolicLink()) return 'symlink';
    return st.isFile() ? 'file' : st.isDirectory() ? 'dir' : 'other';
  } catch {
    return null;
  }
};

function isExpectedAndroidWebLink(root: string, target: string): boolean {
  const projectKey = createHash('sha256').update(realpathSync(root)).digest('hex');
  const resolved = resolve(dirname(join(root, 'dist-android')), target);
  if (!resolved.endsWith(`/builds/${projectKey}/web`)) return false;
  return kind(resolved) === 'dir';
}

function resolvePublishDest(dest: string, opts: SyncOptions): string {
  const resolvedDest = resolve(dest);
  const dk = kind(resolvedDest);
  if (dk === 'symlink') {
    const rawTarget = readlinkSync(resolvedDest);
    const resolvedTarget = resolve(dirname(resolvedDest), rawTarget);
    if (opts.allowedSymlinkTarget && resolvedTarget === resolve(opts.allowedSymlinkTarget) && kind(resolvedTarget) === 'dir') {
      return realpathSync(resolvedTarget);
    }
    if (opts.allowAndroidWebLink && opts.root && isExpectedAndroidWebLink(opts.root, rawTarget)) {
      return realpathSync(resolvedTarget);
    }
    throw new Error(`destination ${dest} is an unexpected symlink (${rawTarget})`);
  }
  if (opts.root !== undefined) {
    const canonicalRoot = realpathSync(opts.root);
    const rel = relative(canonicalRoot, resolvedDest);
    if (!rel || rel.startsWith('..') || rel.includes('/../')) {
      throw new Error(`destination ${dest} escapes root ${canonicalRoot}`);
    }
    let cur = canonicalRoot;
    for (const part of rel.split(/[/\\]+/)) {
      cur = join(cur, part);
      const k = kind(cur);
      if (k === 'symlink') throw new Error(`destination path ${cur} is a symlink`);
      if (k !== null && k !== 'dir') throw new Error(`destination path ${cur} is not a directory`);
    }
  } else if (dk !== null && dk !== 'dir') {
    throw new Error(`destination ${dest} is not a directory`);
  }
  return resolvedDest;
}

function validateSourceTree(src: string): { relFiles: string[]; hashes: Map<string, string> } {
  if (kind(src) !== 'dir') throw new Error(`source ${src} is not a directory`);
  const relFiles: string[] = [];
  const hashes = new Map<string, string>();
  const walk = (rel: string) => {
    const cur = join(src, rel);
    for (const name of readdirSync(cur).sort()) {
      const r = rel ? `${rel}/${name}` : name;
      const full = join(src, r);
      const k = kind(full);
      if (k === 'dir') {
        walk(r);
      } else if (k === 'file') {
        const hash = createHash('sha256').update(readFileSync(full)).digest('hex');
        relFiles.push(r);
        hashes.set(r, hash);
      } else {
        throw new Error(`source ${full} is neither a regular file nor a directory`);
      }
    }
  };
  walk('');
  return { relFiles, hashes };
}

function formatManifest(relFiles: string[], hashes: Map<string, string>): string {
  return `${relFiles.map((r) => `${hashes.get(r)}  ${r}`).join('\n')}\n`;
}

function writeManifestIfChanged(manifestPath: string, content: string): boolean {
  const k = kind(manifestPath);
  if (k === 'symlink') throw new Error(`manifest path ${manifestPath} is a symlink`);
  if (k === 'file' && readFileSync(manifestPath, 'utf8') === content) return false;
  mkdirSync(dirname(manifestPath), { recursive: true });
  const tmp = `${manifestPath}.${process.pid}.${randomBytes(4).toString('hex')}.tmp`;
  writeFileSync(tmp, content);
  renameSync(tmp, manifestPath);
  return true;
}

const sameBytes = (a: string, b: string) => readFileSync(a).equals(readFileSync(b));

export function syncDir(src: string, dest: string, opts: SyncOptions = {}): SyncResult {
  const targetDest = resolvePublishDest(dest, opts);
  const { relFiles, hashes } = validateSourceTree(src);
  const result: SyncResult = { written: [], removed: [], unchanged: 0, manifestUpdated: false };
  if (kind(targetDest) === null) mkdirSync(targetDest, { recursive: true });

  const writePass = (rel: string) => {
    const from = join(src, rel);
    const to = join(targetDest, rel);
    for (const name of readdirSync(from).sort()) {
      const r = rel ? `${rel}/${name}` : name;
      const s = join(src, r);
      const d = join(targetDest, r);
      const sk = kind(s);
      const dk = kind(d);
      if (sk === 'dir') {
        if (dk !== 'dir') {
          if (dk !== null) rmSync(d, { recursive: true, force: true });
          mkdirSync(d);
        }
        writePass(r);
      } else if (sk === 'file') {
        if (dk === 'file' && sameBytes(s, d)) {
          result.unchanged++;
          continue;
        }
        if (dk !== null && dk !== 'file') rmSync(d, { recursive: true, force: true });
        const tmp = join(to, `.${name}.${process.pid}.${randomBytes(4).toString('hex')}.tmp`);
        try {
          writeFileSync(tmp, readFileSync(s));
          renameSync(tmp, d);
        } catch (e) {
          rmSync(tmp, { force: true });
          throw e;
        }
        result.written.push(r);
      }
    }
  };

  const prunePass = (rel: string) => {
    const from = join(src, rel);
    const to = join(targetDest, rel);
    const names = new Set(readdirSync(from));
    for (const name of readdirSync(to).sort()) {
      const r = rel ? `${rel}/${name}` : name;
      if (!names.has(name)) {
        rmSync(join(to, name), { recursive: true, force: true });
        result.removed.push(r);
      } else if (kind(join(from, name)) === 'dir' && kind(join(to, name)) === 'dir') {
        prunePass(r);
      }
    }
  };

  writePass('');
  prunePass('');
  if (opts.manifestPath) {
    result.manifestUpdated = writeManifestIfChanged(opts.manifestPath, formatManifest(relFiles, hashes));
  }
  return result;
}

function isPidAlive(pid: number): boolean {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return (e as NodeJS.ErrnoException).code === 'EPERM';
  }
}

export function withPublishLock<T>(lockPath: string, fn: () => T): T {
  mkdirSync(dirname(lockPath), { recursive: true });
  const deadline = Date.now() + 60_000;
  const candidate = `${lockPath}.${process.pid}.${randomBytes(4).toString('hex')}.tmp`;
  writeFileSync(candidate, `${process.pid}\n`);
  let acquired = false;
  try {
    while (!acquired) {
      try {
        linkSync(candidate, lockPath);
        acquired = true;
      } catch (e) {
        if ((e as NodeJS.ErrnoException).code !== 'EEXIST') throw e;
        try {
          const text = readFileSync(lockPath, 'utf8').trim();
          const owner = Number.parseInt(text, 10);
          if (text && !isPidAlive(owner)) {
            rmSync(lockPath, { force: true });
            continue;
          }
        } catch {
          continue;
        }
        if (Date.now() >= deadline) throw new Error(`timed out waiting for publish lock ${lockPath}`);
        Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);
      }
    }
    return fn();
  } finally {
    rmSync(candidate, { force: true });
    if (acquired && existsSync(lockPath)) unlinkSync(lockPath);
  }
}

if (import.meta.main) {
  const root = process.cwd();
  const ai = process.env.KALEM_AI === '1';
  const out = join(root, ai ? 'dist-ai' : 'dist');
  const lockPath = join(root, 'src-tauri/target', ai ? '.web-build-ai.lock' : '.web-build-plain.lock');
  const next = mkdtempSync(join(tmpdir(), ai ? 'kalem-web-ai-' : 'kalem-web-plain-'));
  try {
    const r = spawnSync('bun', ['run', 'build', '--outDir', next, '--emptyOutDir'], {
      stdio: 'inherit',
      env: { ...process.env, KALEM_AI: ai ? '1' : '0' },
    });
    if (r.status !== 0) throw new Error(`the web build failed (exit ${r.status})`);
    const s = withPublishLock(lockPath, () => syncDir(next, out, { root }));
    console.log(`${relative(root, out)}: ${s.written.length} written, ${s.removed.length} removed, ${s.unchanged} unchanged`);
  } catch (e) {
    console.error(`web-build: ${(e as Error).message}`);
    process.exitCode = 1;
  } finally {
    rmSync(next, { recursive: true, force: true });
  }
}
