import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { androidVersionCode } from './android-version';
import { archPkgver } from './arch-version';
import { AI_TAURI_CONF, bumpVersion, FUZZ_LOCKFILE, GENERATED_ANDROID_PROPERTIES, VERSION_FILES } from './bump-version';

const dirs: string[] = [];
afterEach(() => {
  for (const d of dirs.splice(0)) rmSync(d, { recursive: true, force: true });
});

const FIXTURES: string[] = [
  '{\n  "name": "kalem",\n  "private": true,\n  "version": "0.1.0-alpha.5",\n  "type": "module"\n}\n',
  '{\n  "productName": "Kalem",\n  "version": "0.1.0-alpha.5",\n  "identifier": "ink.kalem"\n}\n',
  '[workspace]\nresolver = "3"\nmembers = ["src-tauri"]\n\n[workspace.package]\nversion = "0.1.0-alpha.5"\n',
  '[[package]]\nname = "kalem"\nversion = "0.1.0-alpha.5"\n\n[[package]]\nname = "serde"\nversion = "1.0.0"\n',
  '{\n  "bundle": {\n    "android": {\n      "versionCode": 100005,\n      "minSdkVersion": 30\n    }\n  }\n}\n',
  '_upstream_ver=0.1.0-alpha.5\npkgver=0.1.0alpha.5\npkgrel=1\n',
];

function world(): string {
  const root = mkdtempSync(join(tmpdir(), 'kalem-bump-'));
  dirs.push(root);
  VERSION_FILES.forEach((f, i) => {
    mkdirSync(dirname(join(root, f)), { recursive: true });
    writeFileSync(join(root, f), FIXTURES[i]!);
  });
  mkdirSync(join(root, 'src-tauri'), { recursive: true });
  writeFileSync(
    join(root, 'src-tauri', 'Cargo.toml'),
    '[package]\nname = "kalem"\nversion.workspace = true\nedition = "2024"\n',
  );
  return root;
}

describe('bumpVersion', () => {
  it('writes the version, Android versionCode, and Arch PKGBUILD pkgver into all six files', () => {
    const root = world();
    bumpVersion(root, '0.1.0-alpha.77');
    const [pkg, conf, toml, lock, android, pkgbuild] = VERSION_FILES.map((f) => readFileSync(join(root, f), 'utf8'));
    expect(JSON.parse(pkg!).version).toBe('0.1.0-alpha.77');
    expect(JSON.parse(conf!).version).toBe('0.1.0-alpha.77');
    expect(toml).toMatch(/^\[workspace\.package\][\s\S]*?^version = "0\.1\.0-alpha\.77"/m);
    expect(lock).toMatch(/\[\[package\]\]\nname = "kalem"\nversion = "0\.1\.0-alpha\.77"/);
    expect(JSON.parse(android!).bundle.android.versionCode).toBe(androidVersionCode('0.1.0-alpha.77'));
    expect(pkgbuild).toContain('_upstream_ver=0.1.0-alpha.77\n');
    expect(pkgbuild).toContain(`pkgver=${archPkgver('0.1.0-alpha.77')}\n`);
  });

  it('bumps every workspace member inheriting version.workspace = true in Cargo.lock', () => {
    const root = world();
    writeFileSync(
      join(root, 'Cargo.toml'),
      '[workspace]\nresolver = "3"\nmembers = ["src-tauri", "crates/pkg-a", "crates/pkg-b"]\n\n[workspace.package]\nversion = "0.1.0-alpha.5"\n',
    );
    mkdirSync(join(root, 'crates', 'pkg-a'), { recursive: true });
    writeFileSync(
      join(root, 'crates', 'pkg-a', 'Cargo.toml'),
      '[package]\nname = "pkg-a"\nversion.workspace = true\n',
    );
    mkdirSync(join(root, 'crates', 'pkg-b'), { recursive: true });
    writeFileSync(
      join(root, 'crates', 'pkg-b', 'Cargo.toml'),
      '[package]\nname = "pkg-b"\nversion = "0.1.0"\n',
    );
    writeFileSync(
      join(root, 'Cargo.lock'),
      '[[package]]\nname = "kalem"\nversion = "0.1.0-alpha.5"\n\n[[package]]\nname = "pkg-a"\nversion = "0.1.0-alpha.5"\n\n[[package]]\nname = "pkg-b"\nversion = "0.1.0"\n',
    );
    bumpVersion(root, '0.1.0-beta.9');
    const lock = readFileSync(join(root, 'Cargo.lock'), 'utf8');
    expect(lock).toContain('name = "kalem"\nversion = "0.1.0-beta.9"');
    expect(lock).toContain('name = "pkg-a"\nversion = "0.1.0-beta.9"');
    expect(lock).toContain('name = "pkg-b"\nversion = "0.1.0"');
  });

  it('changes only the version fields', () => {
    const root = world();
    const before = VERSION_FILES.map((f) => readFileSync(join(root, f), 'utf8'));
    bumpVersion(root, '0.1.0-beta.2');
    VERSION_FILES.forEach((f, i) => {
      const after = readFileSync(join(root, f), 'utf8').split('\n');
      const old = before[i]!.split('\n');
      expect(after.length, f).toBe(old.length);
      expect(after.filter((line, n) => line !== old[n]).length, f).toBe(f.endsWith('PKGBUILD') ? 2 : 1);
    });
  });

  it('syncs only workspace-versioned packages present in fuzz/Cargo.lock when present', () => {
    const root = world();
    writeFileSync(
      join(root, 'Cargo.toml'),
      '[workspace]\nresolver = "3"\nmembers = ["src-tauri", "crates/kalem-core", "crates/kalem-sync-crypto", "crates/kalem-sync-engine"]\n\n[workspace.package]\nversion = "0.1.0-alpha.5"\n',
    );
    mkdirSync(join(root, 'crates', 'kalem-core'), { recursive: true });
    writeFileSync(
      join(root, 'crates', 'kalem-core', 'Cargo.toml'),
      '[package]\nname = "kalem-core"\nversion.workspace = true\n',
    );
    mkdirSync(join(root, 'crates', 'kalem-sync-crypto'), { recursive: true });
    writeFileSync(
      join(root, 'crates', 'kalem-sync-crypto', 'Cargo.toml'),
      '[package]\nname = "kalem-sync-crypto"\nversion = "0.1.0"\n',
    );
    mkdirSync(join(root, 'crates', 'kalem-sync-engine'), { recursive: true });
    writeFileSync(
      join(root, 'crates', 'kalem-sync-engine', 'Cargo.toml'),
      '[package]\nname = "kalem-sync-engine"\nversion = "0.1.0"\n',
    );
    writeFileSync(
      join(root, 'Cargo.lock'),
      '[[package]]\nname = "kalem"\nversion = "0.1.0-alpha.5"\n\n[[package]]\nname = "kalem-core"\nversion = "0.1.0-alpha.5"\n\n[[package]]\nname = "kalem-sync-crypto"\nversion = "0.1.0"\n\n[[package]]\nname = "kalem-sync-engine"\nversion = "0.1.0"\n',
    );
    const fuzzLock = join(root, FUZZ_LOCKFILE);
    mkdirSync(dirname(fuzzLock), { recursive: true });
    writeFileSync(
      fuzzLock,
      '[[package]]\nname = "kalem-core"\nversion = "0.1.0-alpha.5"\n\n[[package]]\nname = "kalem-sync-crypto"\nversion = "0.1.0"\n\n[[package]]\nname = "kalem-sync-engine"\nversion = "0.1.0"\n',
    );
    bumpVersion(root, '0.1.0-beta.9');
    const updated = readFileSync(fuzzLock, 'utf8');
    expect(updated).toContain('name = "kalem-core"\nversion = "0.1.0-beta.9"');
    expect(updated).toContain('name = "kalem-sync-crypto"\nversion = "0.1.0"');
    expect(updated).toContain('name = "kalem-sync-engine"\nversion = "0.1.0"');
  });

  it("refreshes an Android build's generated properties when present", () => {
    const root = world();
    const props = join(root, GENERATED_ANDROID_PROPERTIES);
    mkdirSync(dirname(props), { recursive: true });
    writeFileSync(props, '// THIS IS AN AUTOGENERATED FILE.\ntauri.android.versionName=0.0.1\ntauri.android.versionCode=1\n');
    bumpVersion(root, '0.1.0-alpha.77');
    expect(readFileSync(props, 'utf8')).toBe(
      `// THIS IS AN AUTOGENERATED FILE.\ntauri.android.versionName=0.1.0-alpha.77\ntauri.android.versionCode=${androidVersionCode('0.1.0-alpha.77')}\n`,
    );
  });

  it('refuses a version Android cannot number and writes nothing', () => {
    const root = world();
    const before = VERSION_FILES.map((f) => readFileSync(join(root, f), 'utf8'));
    expect(() => bumpVersion(root, '0.1.0-preview.1')).toThrow();
    VERSION_FILES.forEach((f, i) => expect(readFileSync(join(root, f), 'utf8'), f).toBe(before[i]));
  });

  it('syncs plain and AI updater endpoints between alpha and stable channels based on version', () => {
    const root = world();
    writeFileSync(
      join(root, 'src-tauri/tauri.conf.json'),
      '{\n  "productName": "Kalem",\n  "version": "0.2.0-beta.1",\n  "plugins": {\n    "updater": {\n      "endpoints": [\n        "https://updates.kalem.ink/alpha.json"\n      ]\n    }\n  }\n}\n',
    );
    writeFileSync(
      join(root, AI_TAURI_CONF),
      '{\n  "plugins": {\n    "updater": {\n      "endpoints": [\n        "https://updates.kalem.ink/alpha-ai.json"\n      ]\n    }\n  }\n}\n',
    );
    bumpVersion(root, '0.2.0');
    expect(JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8')).plugins.updater.endpoints).toEqual([
      'https://updates.kalem.ink/stable.json',
    ]);
    expect(JSON.parse(readFileSync(join(root, AI_TAURI_CONF), 'utf8')).plugins.updater.endpoints).toEqual([
      'https://updates.kalem.ink/stable-ai.json',
    ]);

    bumpVersion(root, '0.3.0-beta.1');
    expect(JSON.parse(readFileSync(join(root, 'src-tauri/tauri.conf.json'), 'utf8')).plugins.updater.endpoints).toEqual([
      'https://updates.kalem.ink/alpha.json',
    ]);
    expect(JSON.parse(readFileSync(join(root, AI_TAURI_CONF), 'utf8')).plugins.updater.endpoints).toEqual([
      'https://updates.kalem.ink/alpha-ai.json',
    ]);
  });
});
