import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, statSync, symlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';

import { syncDir } from './android-web-build';

const dirs: string[] = [];
afterEach(() => dirs.splice(0).forEach((d) => rmSync(d, { recursive: true, force: true })));

function makeSandbox() {
  const root = mkdtempSync(join(tmpdir(), 'kalem-android-sync-'));
  dirs.push(root);
  const src = join(root, 'next');
  const dest = join(root, 'dist-android');
  const manifestPath = join(root, 'android-dist.manifest');
  mkdirSync(join(src, 'assets'), { recursive: true });
  return { root, src, dest, manifestPath };
}

describe('android-web-build syncDir', () => {
  it('preserves file and manifest mtimes across identical rebuilds', () => {
    const { root, src, dest, manifestPath } = makeSandbox();
    writeFileSync(join(src, 'index.html'), '<!doctype html><title>Kalem</title>');
    writeFileSync(join(src, 'assets/app.js'), 'console.log("ok");');

    const first = syncDir(src, dest, { root, manifestPath });
    expect(first.written.sort()).toEqual(['assets/app.js', 'index.html']);
    expect(first.removed).toEqual([]);
    expect(first.unchanged).toBe(0);
    expect(first.manifestUpdated).toBe(true);

    const oldTime = new Date('2025-01-01T00:00:00Z');
    utimesSync(join(dest, 'index.html'), oldTime, oldTime);
    utimesSync(join(dest, 'assets/app.js'), oldTime, oldTime);
    utimesSync(manifestPath, oldTime, oldTime);

    const second = syncDir(src, dest, { root, manifestPath });
    expect(second.written).toEqual([]);
    expect(second.removed).toEqual([]);
    expect(second.unchanged).toBe(2);
    expect(second.manifestUpdated).toBe(false);
    expect(statSync(join(dest, 'index.html')).mtimeMs).toBe(oldTime.getTime());
    expect(statSync(join(dest, 'assets/app.js')).mtimeMs).toBe(oldTime.getTime());
    expect(statSync(manifestPath).mtimeMs).toBe(oldTime.getTime());
  });

  it('updates manifest on added, changed, and removed assets while keeping unchanged mtimes', () => {
    const { root, src, dest, manifestPath } = makeSandbox();
    writeFileSync(join(src, 'index.html'), 'v1');
    writeFileSync(join(src, 'assets/keep.js'), 'keep');
    writeFileSync(join(src, 'assets/old.js'), 'old');
    syncDir(src, dest, { root, manifestPath });

    const oldTime = new Date('2025-01-01T00:00:00Z');
    utimesSync(join(dest, 'assets/keep.js'), oldTime, oldTime);
    utimesSync(manifestPath, oldTime, oldTime);

    writeFileSync(join(src, 'index.html'), 'v2');
    rmSync(join(src, 'assets/old.js'));
    writeFileSync(join(src, 'assets/new.png'), 'png');

    const res = syncDir(src, dest, { root, manifestPath });
    expect(res.written.sort()).toEqual(['assets/new.png', 'index.html']);
    expect(res.removed).toEqual(['assets/old.js']);
    expect(res.unchanged).toBe(1);
    expect(res.manifestUpdated).toBe(true);
    expect(statSync(join(dest, 'assets/keep.js')).mtimeMs).toBe(oldTime.getTime());
    expect(readFileSync(manifestPath, 'utf8')).toContain('assets/new.png');
    expect(readFileSync(manifestPath, 'utf8')).not.toContain('assets/old.js');
  });

  it('allows the android-env project-keyed builds/<sha256>/web symlink while rejecting arbitrary symlinks', () => {
    const { root, src, manifestPath } = makeSandbox();
    const key = createHash('sha256').update(realpathSync(root)).digest('hex');
    const androidVol = mkdtempSync(join(tmpdir(), 'kalem-android-vol-'));
    dirs.push(androidVol);
    const webDir = join(androidVol, 'builds', key, 'web');
    mkdirSync(webDir, { recursive: true });
    const linkedDest = join(root, 'dist-android');
    symlinkSync(webDir, linkedDest);
    writeFileSync(join(src, 'index.html'), 'android-ok');

    const res = syncDir(src, linkedDest, { root, manifestPath });
    expect(res.written).toEqual(['index.html']);
    expect(readFileSync(join(webDir, 'index.html'), 'utf8')).toBe('android-ok');
  });

  it('refuses a symlinked destination root and leaves target untouched', () => {
    const { root, src, manifestPath } = makeSandbox();
    const outside = mkdtempSync(join(tmpdir(), 'kalem-outside-'));
    dirs.push(outside);
    writeFileSync(join(outside, 'precious.txt'), 'keep');
    const linkedDest = join(root, 'dist-android');
    symlinkSync(outside, linkedDest);
    writeFileSync(join(src, 'index.html'), 'hi');

    expect(() => syncDir(src, linkedDest, { root, manifestPath })).toThrow(/symlink/);
    expect(readFileSync(join(outside, 'precious.txt'), 'utf8')).toBe('keep');
  });

  it('validates the entire source tree before modifying or deleting destination files', () => {
    const { root, src, dest, manifestPath } = makeSandbox();
    writeFileSync(join(src, 'index.html'), 'good');
    syncDir(src, dest, { root, manifestPath });

    rmSync(join(src, 'index.html'));
    symlinkSync('/etc/hosts', join(src, 'bad-link'));
    expect(() => syncDir(src, dest, { root, manifestPath })).toThrow(/neither a regular file nor a directory/);
    expect(readFileSync(join(dest, 'index.html'), 'utf8')).toBe('good');
  });

  it('replaces a symlink inside destination without traversing into its target', () => {
    const { root, src, dest, manifestPath } = makeSandbox();
    const outside = mkdtempSync(join(tmpdir(), 'kalem-outside-sub-'));
    dirs.push(outside);
    writeFileSync(join(outside, 'keep.txt'), 'safe');
    mkdirSync(dest, { recursive: true });
    symlinkSync(outside, join(dest, 'assets'));
    writeFileSync(join(src, 'assets/app.js'), 'bundle');

    const res = syncDir(src, dest, { root, manifestPath });
    expect(res.written).toEqual(['assets/app.js']);
    expect(readFileSync(join(outside, 'keep.txt'), 'utf8')).toBe('safe');
  });
});
