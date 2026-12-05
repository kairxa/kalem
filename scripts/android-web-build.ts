import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { join, relative } from 'node:path';

import { syncDir as syncWebDir, withPublishLock, type SyncOptions, type SyncResult } from './web-build';

export function syncDir(src: string, dest: string, opts: SyncOptions = {}): SyncResult {
  return syncWebDir(src, dest, { allowAndroidWebLink: true, ...opts });
}

if (import.meta.main) {
  const root = process.cwd();
  const out = join(root, 'dist-android');
  const manifestPath = join(root, 'src-tauri/target/android-dist.manifest');
  const lockPath = join(root, 'src-tauri/target/.android-web-build.lock');
  const next = mkdtempSync(join(root, '.dist-android-next-'));
  try {
    const r = spawnSync('bun', ['run', 'build', '--outDir', next, '--emptyOutDir'], {
      stdio: 'inherit',
      env: { ...process.env, KALEM_AI: '0' },
    });
    if (r.status !== 0) throw new Error(`the web build failed (exit ${r.status})`);
    const s = withPublishLock(lockPath, () => syncDir(next, out, { root, manifestPath }));
    console.log(`${relative(root, out)}: ${s.written.length} written, ${s.removed.length} removed, ${s.unchanged} unchanged, manifest ${s.manifestUpdated ? 'updated' : 'unchanged'}`);
  } catch (e) {
    console.error(`android-web-build: ${(e as Error).message}`);
    process.exitCode = 1;
  } finally {
    rmSync(next, { recursive: true, force: true });
  }
}
