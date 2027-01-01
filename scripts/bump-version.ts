import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { androidVersionCode } from './android-version';
import { archPkgver } from './arch-version';
import { channelFor, endpointFor } from './release';

export const VERSION_FILES = [
  'package.json',
  'src-tauri/tauri.conf.json',
  'Cargo.toml',
  'Cargo.lock',
  'src-tauri/tauri.android.conf.json',
  'packaging/arch/PKGBUILD',
] as const;

export const AI_TAURI_CONF = 'src-tauri/tauri.ai.conf.json';
export const GENERATED_ANDROID_PROPERTIES = 'src-tauri/gen/android/app/tauri.properties';
export const FUZZ_LOCKFILE = 'fuzz/Cargo.lock';

function replaceOnce(text: string, pattern: RegExp, replacement: string, file: string): string {
  const matches = text.match(new RegExp(pattern.source, pattern.flags.includes('g') ? pattern.flags : `${pattern.flags}g`));
  if (!matches || matches.length !== 1) throw new Error(`${file}: expected one version field, found ${matches?.length ?? 0}`);
  return text.replace(pattern, replacement);
}

function workspaceVersionedPackages(root: string, workspaceToml: string): string[] {
  const membersBlock = /^\[workspace\][\s\S]*?^members\s*=\s*\[([\s\S]*?)\]/m.exec(workspaceToml)?.[1];
  if (!membersBlock) return ['kalem'];
  const members = [...membersBlock.matchAll(/"([^"]+)"/g)].map((m) => m[1]!);
  const names: string[] = [];
  for (const dir of members) {
    const manifest = join(root, dir, 'Cargo.toml');
    if (!existsSync(manifest)) continue;
    const text = readFileSync(manifest, 'utf8');
    if (!/^\[package\][\s\S]*?^version\.workspace\s*=\s*true\b/m.test(text)) continue;
    const name = /^\[package\][\s\S]*?^name\s*=\s*"([^"]+)"/m.exec(text)?.[1];
    if (name) names.push(name);
  }
  return names.length > 0 ? names : ['kalem'];
}

export function bumpVersion(root: string, version: string): { file: string; value: string }[] {
  const code = androidVersionCode(version);
  const pkgver = archPkgver(version);
  const channel = channelFor(version);
  const read = (f: string) => readFileSync(join(root, f), 'utf8');
  const workspaceToml = read('Cargo.toml');
  const lockPackages = workspaceVersionedPackages(root, workspaceToml);
  let nextLock = read('Cargo.lock');
  for (const pkg of lockPackages) {
    const escaped = pkg.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    nextLock = replaceOnce(
      nextLock,
      new RegExp(`(\\[\\[package\\]\\]\\nname = "${escaped}"\\nversion = )"[^"]*"`),
      `$1"${version}"`,
      `Cargo.lock (${pkg})`,
    );
  }
  const nextPkgbuild = replaceOnce(
    replaceOnce(read('packaging/arch/PKGBUILD'), /^(_upstream_ver=)[^\s]+$/m, `$1${version}`, 'packaging/arch/PKGBUILD (_upstream_ver)'),
    /^(pkgver=)[^\s]+$/m,
    `$1${pkgver}`,
    'packaging/arch/PKGBUILD (pkgver)',
  );
  let nextTauriConf = replaceOnce(read('src-tauri/tauri.conf.json'), /^(\s*"version": )"[^"]*"/m, `$1"${version}"`, 'tauri.conf.json');
  if (nextTauriConf.includes('"updater"')) {
    nextTauriConf = replaceOnce(
      nextTauriConf,
      /"https:\/\/updates\.kalem\.ink\/(?:alpha|stable)\.json"/,
      `"${endpointFor(channel, 'plain')}"`,
      'tauri.conf.json (updater endpoint)',
    );
  }
  const next: Record<string, string> = {
    'package.json': replaceOnce(read('package.json'), /^(\s*"version": )"[^"]*"/m, `$1"${version}"`, 'package.json'),
    'src-tauri/tauri.conf.json': nextTauriConf,
    'Cargo.toml': replaceOnce(workspaceToml, /^(\[workspace\.package\][\s\S]*?^version = )"[^"]*"/m, `$1"${version}"`, 'Cargo.toml'),
    'Cargo.lock': nextLock,
    'src-tauri/tauri.android.conf.json': replaceOnce(read('src-tauri/tauri.android.conf.json'), /("versionCode": )\d+/, `$1${code}`, 'tauri.android.conf.json'),
    'packaging/arch/PKGBUILD': nextPkgbuild,
  };
  const aiConfPath = join(root, AI_TAURI_CONF);
  let nextAiConf: string | undefined;
  if (existsSync(aiConfPath)) {
    const aiText = readFileSync(aiConfPath, 'utf8');
    if (aiText.includes('"updater"')) {
      nextAiConf = replaceOnce(
        aiText,
        /"https:\/\/updates\.kalem\.ink\/(?:alpha|stable)-ai\.json"/,
        `"${endpointFor(channel, 'ai')}"`,
        `${AI_TAURI_CONF} (updater endpoint)`,
      );
    }
  }
  const fuzzLockPath = join(root, FUZZ_LOCKFILE);
  let nextFuzzLock: string | undefined;
  if (existsSync(fuzzLockPath)) {
    const fuzzText = readFileSync(fuzzLockPath, 'utf8');
    let updated = fuzzText;
    for (const pkg of lockPackages) {
      const escaped = pkg.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
      const pattern = new RegExp(`(\\[\\[package\\]\\]\\nname = "${escaped}"\\nversion = )"[^"]*"`);
      if (pattern.test(updated)) {
        updated = replaceOnce(updated, pattern, `$1"${version}"`, `${FUZZ_LOCKFILE} (${pkg})`);
      }
    }
    if (updated !== fuzzText) nextFuzzLock = updated;
  }
  const generated = join(root, GENERATED_ANDROID_PROPERTIES);
  let properties: string | undefined;
  if (existsSync(generated)) {
    const text = readFileSync(generated, 'utf8');
    properties = replaceOnce(text, /^(tauri\.android\.versionName=).*$/m, `$1${version}`, 'tauri.properties');
    properties = replaceOnce(properties, /^(tauri\.android\.versionCode=).*$/m, `$1${code}`, 'tauri.properties');
  }
  for (const file of VERSION_FILES) writeFileSync(join(root, file), next[file]!);
  if (nextAiConf !== undefined) writeFileSync(aiConfPath, nextAiConf);
  if (nextFuzzLock !== undefined) writeFileSync(fuzzLockPath, nextFuzzLock);
  if (properties !== undefined) writeFileSync(generated, properties);
  const written: { file: string; value: string }[] = VERSION_FILES.map((file) => ({
    file,
    value: file.endsWith('android.conf.json') ? String(code) : file.endsWith('PKGBUILD') ? `${version} / ${pkgver}` : version,
  }));
  if (nextAiConf !== undefined) written.push({ file: AI_TAURI_CONF, value: endpointFor(channel, 'ai') });
  if (nextFuzzLock !== undefined) written.push({ file: FUZZ_LOCKFILE, value: version });
  if (properties !== undefined) written.push({ file: GENERATED_ANDROID_PROPERTIES, value: `${version} / ${code}` });
  return written;
}

if (import.meta.main) {
  const version = process.argv[2];
  if (!version || process.argv.length > 3) {
    console.error('usage: bun scripts/bump-version.ts <version>');
    process.exit(2);
  }
  for (const { file, value } of bumpVersion(process.cwd(), version)) console.log(`${file}: ${value}`);
  console.log('Next: scripts/gate.sh (a release also runs --release).');
  console.log('Hand QA smoke before upload: docs/release/hand-qa-smoke.md');
}
