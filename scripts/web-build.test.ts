import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, statSync, symlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';

import { syncDir } from './web-build';

const dirs: string[] = [];
afterEach(() => dirs.splice(0).forEach((d) => rmSync(d, { recursive: true, force: true })));

function makeSandbox() {
  const root = mkdtempSync(join(tmpdir(), 'kalem-web-sync-'));
  dirs.push(root);
  const src = join(root, 'next');
  const dest = join(root, 'dist');
  mkdirSync(join(src, 'assets'), { recursive: true });
  return { root, src, dest };
}

describe('desktop web-build syncDir', () => {
  it('preserves file and directory mtimes across identical desktop rebuilds', () => {
    const { root, src, dest } = makeSandbox();
    writeFileSync(join(src, 'index.html'), '<!doctype html><title>Kalem</title>');
    writeFileSync(join(src, 'assets/app.js'), 'console.log("ok");');

    const first = syncDir(src, dest, { root });
    expect(first.written.sort()).toEqual(['assets/app.js', 'index.html']);
    expect(first.removed).toEqual([]);
    expect(first.unchanged).toBe(0);

    const oldTime = new Date('2025-01-01T00:00:00Z');
    utimesSync(join(dest, 'index.html'), oldTime, oldTime);
    utimesSync(join(dest, 'assets/app.js'), oldTime, oldTime);
    utimesSync(join(dest, 'assets'), oldTime, oldTime);
    utimesSync(dest, oldTime, oldTime);

    const second = syncDir(src, dest, { root });
    expect(second.written).toEqual([]);
    expect(second.removed).toEqual([]);
    expect(second.unchanged).toBe(2);
    expect(statSync(join(dest, 'index.html')).mtimeMs).toBe(oldTime.getTime());
    expect(statSync(join(dest, 'assets/app.js')).mtimeMs).toBe(oldTime.getTime());
    expect(statSync(join(dest, 'assets')).mtimeMs).toBe(oldTime.getTime());
    expect(statSync(dest).mtimeMs).toBe(oldTime.getTime());
  });

  it('refuses even android-shaped symlinks unless explicitly opted in', () => {
    const { root, src } = makeSandbox();
    const key = createHash('sha256').update(realpathSync(root)).digest('hex');
    const outside = mkdtempSync(join(tmpdir(), 'kalem-desktop-symlink-'));
    dirs.push(outside);
    const webDir = join(outside, 'builds', key, 'web');
    mkdirSync(webDir, { recursive: true });
    writeFileSync(join(webDir, 'keep.txt'), 'keep');
    const linkedDest = join(root, 'dist-android');
    symlinkSync(webDir, linkedDest);
    writeFileSync(join(src, 'index.html'), 'hi');

    expect(() => syncDir(src, linkedDest, { root })).toThrow(/symlink/);
    expect(readFileSync(join(webDir, 'keep.txt'), 'utf8')).toBe('keep');
  });
});
