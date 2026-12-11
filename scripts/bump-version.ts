import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { androidVersionCode } from './android-version';

export const VERSION_FILES = [
  'package.json',
  'src-tauri/tauri.conf.json',
  'src-tauri/Cargo.toml',
  'Cargo.lock',
  'src-tauri/tauri.android.conf.json',
] as const;

export const GENERATED_ANDROID_PROPERTIES = 'src-tauri/gen/android/app/tauri.properties';

function replaceOnce(text: string, pattern: RegExp, replacement: string, file: string): string {
  const matches = text.match(new RegExp(pattern.source, pattern.flags.includes('g') ? pattern.flags : `${pattern.flags}g`));
  if (!matches || matches.length !== 1) throw new Error(`${file}: expected one version field, found ${matches?.length ?? 0}`);
  return text.replace(pattern, replacement);
}

export function bumpVersion(root: string, version: string): { file: string; value: string }[] {
  const code = androidVersionCode(version);
  const read = (f: string) => readFileSync(join(root, f), 'utf8');
  const next: Record<string, string> = {
    'package.json': replaceOnce(read('package.json'), /^(\s*"version": )"[^"]*"/m, `$1"${version}"`, 'package.json'),
    'src-tauri/tauri.conf.json': replaceOnce(read('src-tauri/tauri.conf.json'), /^(\s*"version": )"[^"]*"/m, `$1"${version}"`, 'tauri.conf.json'),
    'src-tauri/Cargo.toml': replaceOnce(read('src-tauri/Cargo.toml'), /^(\[package\][\s\S]*?^version = )"[^"]*"/m, `$1"${version}"`, 'Cargo.toml'),
    'Cargo.lock': replaceOnce(read('Cargo.lock'), /(\[\[package\]\]\nname = "kalem"\nversion = )"[^"]*"/, `$1"${version}"`, 'Cargo.lock'),
    'src-tauri/tauri.android.conf.json': replaceOnce(read('src-tauri/tauri.android.conf.json'), /("versionCode": )\d+/, `$1${code}`, 'tauri.android.conf.json'),
  };
  const generated = join(root, GENERATED_ANDROID_PROPERTIES);
  let properties: string | undefined;
  if (existsSync(generated)) {
    const text = readFileSync(generated, 'utf8');
    properties = replaceOnce(text, /^(tauri\.android\.versionName=).*$/m, `$1${version}`, 'tauri.properties');
    properties = replaceOnce(properties, /^(tauri\.android\.versionCode=).*$/m, `$1${code}`, 'tauri.properties');
  }
  for (const file of VERSION_FILES) writeFileSync(join(root, file), next[file]!);
  if (properties !== undefined) writeFileSync(generated, properties);
  const written = VERSION_FILES.map((file) => ({ file, value: file.endsWith('android.conf.json') ? String(code) : version }));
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
