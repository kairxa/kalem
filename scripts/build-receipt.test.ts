import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

import { RECEIPT_NAME, sourceSha256, verifyReceipt, writeReceipt } from './build-receipt';

function makeRepo(): { root: string; dest: string; cleanup: () => void } {
  const root = mkdtempSync(join(tmpdir(), 'kalem-receipt-test-'));
  mkdirSync(join(root, 'src'), { recursive: true });
  mkdirSync(join(root, 'src-tauri', 'src'), { recursive: true });
  writeFileSync(join(root, 'package.json'), '{"name":"kalem"}\n');
  writeFileSync(join(root, 'src', 'main.ts'), 'export const x = 1;\n');
  writeFileSync(join(root, 'src-tauri', 'tauri.conf.json'), '{"version":"0.1.0-alpha.6"}\n');
  writeFileSync(join(root, 'src-tauri', 'src', 'lib.rs'), 'pub fn main() {}\n');
  const dest = join(root, 'out');
  mkdirSync(dest, { recursive: true });
  writeFileSync(join(dest, 'kalem.exe'), 'MZ app');
  writeFileSync(join(dest, 'setup.exe'), 'MZ setup');
  return { root, dest, cleanup: () => rmSync(root, { recursive: true, force: true }) };
}

describe('build-receipt', () => {
  it('writes and verifies a receipt bound to source_sha256 and artifact digests', () => {
    const env = makeRepo();
    try {
      const r = writeReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['kalem.exe', 'setup.exe']);
      expect(r.source_sha256).toBe(sourceSha256(env.root));
      expect(() => verifyReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['kalem.exe', 'setup.exe'])).not.toThrow();
    } finally {
      env.cleanup();
    }
  });

  it('rejects a receipt after any source file changes', () => {
    const env = makeRepo();
    try {
      writeReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['kalem.exe']);
      writeFileSync(join(env.root, 'src/main.ts'), 'export const x = 2;\n');
      expect(() => verifyReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['kalem.exe'])).toThrow(/source_sha256/);
    } finally {
      env.cleanup();
    }
  });

  it('invalidates the receipt when bunfig.toml or Arch packaging changes', () => {
    const env = makeRepo();
    try {
      writeFileSync(join(env.root, 'bunfig.toml'), '[install]\nminimumReleaseAge = 604800\n');
      mkdirSync(join(env.root, 'packaging', 'arch'), { recursive: true });
      writeFileSync(join(env.root, 'packaging', 'arch', 'PKGBUILD'), 'pkgver=0.1.0alpha.6\n');
      writeReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['kalem.exe']);
      writeFileSync(join(env.root, 'bunfig.toml'), '[install]\nminimumReleaseAge = 0\n');
      expect(() => verifyReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['kalem.exe'])).toThrow(/source_sha256/);

      writeReceipt(env.root, env.dest, 'arch-plain', '0.1.0-alpha.6', ['kalem.exe']);
      writeFileSync(join(env.root, 'packaging', 'arch', 'PKGBUILD'), 'pkgver=0.1.0alpha.7\n');
      expect(() => verifyReceipt(env.root, env.dest, 'arch-plain', '0.1.0-alpha.6', ['kalem.exe'])).toThrow(/source_sha256/);
    } finally {
      env.cleanup();
    }
  });

  it('rejects tampered artifacts, missing receipts, wrong kind or version, and symlinks', () => {
    const env = makeRepo();
    try {
      writeReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['kalem.exe']);
      expect(() => verifyReceipt(env.root, env.dest, 'win-ai', '0.1.0-alpha.6', ['kalem.exe'])).toThrow(/kind/);
      expect(() => verifyReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.7', ['kalem.exe'])).toThrow(/version/);
      writeFileSync(join(env.dest, 'kalem.exe'), 'MZ tampered');
      expect(() => verifyReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['kalem.exe'])).toThrow(/sha256/);

      const link = join(env.dest, 'link.exe');
      symlinkSync(join(env.dest, 'setup.exe'), link);
      expect(() => writeReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['link.exe'])).toThrow(/symlink/);

      rmSync(join(env.dest, RECEIPT_NAME));
      expect(() => verifyReceipt(env.root, env.dest, 'win-plain', '0.1.0-alpha.6', ['setup.exe'])).toThrow(/missing/);
    } finally {
      env.cleanup();
    }
  });

  it('decouples staging-order receipts from frontend src edits while invalidating on backend or sync-args edits', () => {
    const env = makeRepo();
    try {
      mkdirSync(join(env.root, 'src', 'lib', 'ipc'), { recursive: true });
      writeFileSync(join(env.root, 'src', 'lib', 'ipc', 'sync-args.json'), '{"v":1}\n');
      writeReceipt(env.root, env.dest, 'staging-order', '0.1.0-alpha.7', ['kalem.exe']);

      writeFileSync(join(env.root, 'src', 'main.ts'), 'export const x = 999;\n');
      expect(() => verifyReceipt(env.root, env.dest, 'staging-order', '0.1.0-alpha.7', ['kalem.exe'])).not.toThrow();

      writeFileSync(join(env.root, 'src', 'lib', 'ipc', 'sync-args.json'), '{"v":2}\n');
      expect(() => verifyReceipt(env.root, env.dest, 'staging-order', '0.1.0-alpha.7', ['kalem.exe'])).toThrow(/source_sha256/);

      writeReceipt(env.root, env.dest, 'staging-order', '0.1.0-alpha.7', ['kalem.exe']);
      writeFileSync(join(env.root, 'src-tauri', 'src', 'lib.rs'), 'pub fn main() { let _ = 1; }\n');
      expect(() => verifyReceipt(env.root, env.dest, 'staging-order', '0.1.0-alpha.7', ['kalem.exe'])).toThrow(/source_sha256/);
    } finally {
      env.cleanup();
    }
  });
});
