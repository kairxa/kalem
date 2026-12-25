import { createHash } from 'node:crypto';
import { existsSync, lstatSync, mkdirSync, readdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';

export interface BuildReceipt {
  schema: 1;
  kind: string;
  version: string;
  source_sha256: string;
  artifacts: Record<string, string>;
}

const SOURCE_FILES = [
  'Cargo.toml',
  'Cargo.lock',
  'package.json',
  'bun.lock',
  'bunfig.toml',
  'vite.config.ts',
  'svelte.config.js',
  'tsconfig.json',
  'index.html',
  '.cargo/config.toml',
  'src-tauri/Cargo.toml',
  'src-tauri/Cargo.lock',
  'src-tauri/build.rs',
  'scripts/arch-version.ts',
  'scripts/build-win.sh',
  'scripts/build-stub-win.sh',
  'scripts/build-linux.sh',
  'scripts/build-arch.sh',
  'scripts/build-staging.sh',
  'scripts/build-receipt.ts',
  'scripts/check-noai.ts',
  'scripts/release.ts',
  'scripts/web-build.ts',
  'LICENSE',
  'packaging/arch/PKGBUILD',
  'packaging/arch/kalem.desktop',
];

const STAGING_ORDER_SOURCE_FILES = [
  'Cargo.toml',
  'Cargo.lock',
  'package.json',
  '.cargo/config.toml',
  'src-tauri/Cargo.toml',
  'src-tauri/Cargo.lock',
  'src-tauri/build.rs',
  'src/lib/ipc/sync-args.json',
  'scripts/build-staging.sh',
  'scripts/build-receipt.ts',
  'scripts/check-noai.ts',
  'scripts/release.ts',
];

const SOURCE_DIRS = [
  'src',
  'public',
  'crates',
  'src-tauri/capabilities',
  'src-tauri/icons',
  'src-tauri/nsis',
  'src-tauri/resources',
  'src-tauri/src',
];

const STAGING_ORDER_SOURCE_DIRS = [
  'crates',
  'src-tauri/capabilities',
  'src-tauri/icons',
  'src-tauri/nsis',
  'src-tauri/resources',
  'src-tauri/src',
];

const SKIP_DIRS = new Set(['target', 'node_modules', '.git']);
const SHA256_HEX = /^[0-9a-f]{64}$/;

export function sha256Bytes(bytes: Buffer): string {
  return createHash('sha256').update(bytes).digest('hex');
}

function readRegularFile(path: string, label = path): Buffer {
  let st;
  try {
    st = lstatSync(path);
  } catch {
    throw new Error(`${label} is missing`);
  }
  if (st.isSymbolicLink()) throw new Error(`${label} is a symlink`);
  if (!st.isFile()) throw new Error(`${label} is not a regular file`);
  return readFileSync(path);
}

function collectFiles(root: string, dirRel: string, out: string[]): void {
  const abs = join(root, dirRel);
  if (!existsSync(abs)) return;
  for (const name of readdirSync(abs).sort()) {
    if (SKIP_DIRS.has(name)) continue;
    const rel = `${dirRel}/${name}`;
    const full = join(root, rel);
    const st = lstatSync(full);
    if (st.isDirectory()) collectFiles(root, rel, out);
    else if (st.isFile()) out.push(rel);
  }
}

export function sourceSha256(root = '.', kind?: string): string {
  const sourceFiles = kind === 'staging-order' ? STAGING_ORDER_SOURCE_FILES : SOURCE_FILES;
  const sourceDirs = kind === 'staging-order' ? STAGING_ORDER_SOURCE_DIRS : SOURCE_DIRS;
  const files = new Set<string>();
  for (const rel of sourceFiles) {
    const abs = join(root, rel);
    if (existsSync(abs) && lstatSync(abs).isFile()) files.add(rel);
  }
  const tauriDir = join(root, 'src-tauri');
  if (existsSync(tauriDir)) {
    for (const name of readdirSync(tauriDir).sort()) {
      if (/^tauri[^/]*\.json$/.test(name)) {
        const rel = `src-tauri/${name}`;
        if (lstatSync(join(root, rel)).isFile()) files.add(rel);
      }
    }
  }
  const walked: string[] = [];
  for (const dir of sourceDirs) collectFiles(root, dir, walked);
  for (const rel of walked) files.add(rel);
  const hash = createHash('sha256');
  for (const rel of [...files].sort()) {
    const fileHash = sha256Bytes(readFileSync(join(root, rel)));
    hash.update(`${rel}\0${fileHash}\n`);
  }
  return hash.digest('hex');
}

export const RECEIPT_NAME = 'build-receipt.json';

function safeRel(rel: string): string {
  const clean = rel.replace(/\\/g, '/').replace(/^\.\//, '');
  if (!clean || clean.startsWith('/') || clean.split('/').includes('..')) {
    throw new Error(`unsafe artifact path ${rel}`);
  }
  return clean;
}

export function writeReceipt(
  root: string,
  destDir: string,
  kind: string,
  version: string,
  relFiles: string[],
): BuildReceipt {
  if (!kind.trim()) throw new Error('receipt kind is required');
  if (!version.trim()) throw new Error('receipt version is required');
  if (relFiles.length === 0) throw new Error('at least one artifact file is required');
  mkdirSync(destDir, { recursive: true });
  const artifacts: Record<string, string> = {};
  for (const raw of relFiles) {
    const rel = safeRel(raw);
    const abs = join(destDir, rel);
    const bytes = readRegularFile(abs, rel);
    if (bytes.length === 0) throw new Error(`${rel} is empty`);
    artifacts[rel] = sha256Bytes(bytes);
  }
  const receipt: BuildReceipt = {
    schema: 1,
    kind,
    version,
    source_sha256: sourceSha256(root, kind),
    artifacts,
  };
  const dest = join(destDir, RECEIPT_NAME);
  const tmp = join(destDir, `.${RECEIPT_NAME}.${process.pid}.tmp`);
  writeFileSync(tmp, `${JSON.stringify(receipt, null, 2)}\n`);
  renameSync(tmp, dest);
  return receipt;
}

export function verifyReceiptBytes(
  receiptBuf: Buffer,
  expectedSource: string,
  kind: string,
  version: string,
  artifactBytes: Map<string, Buffer>,
  label = RECEIPT_NAME,
): BuildReceipt {
  let parsed: unknown;
  try {
    parsed = JSON.parse(receiptBuf.toString('utf8'));
  } catch {
    throw new Error(`${label} is not valid JSON`);
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw new Error(`${label} is not a JSON object`);
  }
  const r = parsed as Partial<BuildReceipt>;
  if (r.schema !== 1) throw new Error(`${label} has unsupported schema ${String(r.schema)}`);
  if (r.kind !== kind) throw new Error(`${label} has kind ${String(r.kind)}, expected ${kind}`);
  if (r.version !== version) throw new Error(`${label} has version ${String(r.version)}, expected ${version}`);
  if (typeof r.source_sha256 !== 'string' || !SHA256_HEX.test(r.source_sha256)) {
    throw new Error(`${label} has an invalid source_sha256`);
  }
  if (r.source_sha256 !== expectedSource) {
    throw new Error(`${label} source_sha256 ${r.source_sha256.slice(0, 12)} does not match current tree ${expectedSource.slice(0, 12)}`);
  }
  if (!r.artifacts || typeof r.artifacts !== 'object' || Array.isArray(r.artifacts)) {
    throw new Error(`${label} has no artifacts map`);
  }
  for (const [rel, bytes] of artifactBytes) {
    const clean = safeRel(rel);
    const want = r.artifacts[clean];
    if (typeof want !== 'string' || !SHA256_HEX.test(want)) {
      throw new Error(`${label} does not record a digest for ${clean}`);
    }
    if (bytes.length === 0) throw new Error(`${clean} is empty`);
    const actual = sha256Bytes(bytes);
    if (actual !== want) {
      throw new Error(`${clean} sha256 ${actual.slice(0, 12)} does not match ${label} ${want.slice(0, 12)}`);
    }
  }
  return r as BuildReceipt;
}

export function verifyReceipt(
  root: string,
  destDir: string,
  kind: string,
  version: string,
  relFiles: string[],
): BuildReceipt {
  const receiptPath = join(destDir, RECEIPT_NAME);
  const receiptBuf = readRegularFile(receiptPath, receiptPath);
  const artifactBytes = new Map<string, Buffer>();
  const resolvedDest = resolve(destDir);
  for (const raw of relFiles) {
    const rel = safeRel(raw);
    const abs = resolve(destDir, rel);
    if (relative(resolvedDest, abs).startsWith('..')) throw new Error(`unsafe artifact path ${rel}`);
    artifactBytes.set(rel, readRegularFile(abs, join(destDir, rel)));
  }
  return verifyReceiptBytes(receiptBuf, sourceSha256(root, kind), kind, version, artifactBytes, receiptPath);
}

function parseCli(argv: string[]): { cmd: string; dest: string; kind: string; version: string; files: string[] } {
  const cmd = argv[0] ?? '';
  let dest = '';
  let kind = '';
  let version = '';
  const files: string[] = [];
  for (let i = 1; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--dest') dest = argv[++i] ?? '';
    else if (a === '--kind') kind = argv[++i] ?? '';
    else if (a === '--version') version = argv[++i] ?? '';
    else if (a.startsWith('-')) throw new Error(`unknown option ${a}`);
    else files.push(a);
  }
  return { cmd, dest, kind, version, files };
}

if (import.meta.main) {
  try {
    const cli = parseCli(process.argv.slice(2));
    if (cli.cmd === 'source-hash') {
      console.log(sourceSha256('.', cli.kind || undefined));
    } else if (cli.cmd === 'write') {
      if (!cli.dest) throw new Error('--dest is required');
      writeReceipt('.', cli.dest, cli.kind, cli.version, cli.files);
    } else if (cli.cmd === 'verify') {
      if (!cli.dest) throw new Error('--dest is required');
      verifyReceipt('.', cli.dest, cli.kind, cli.version, cli.files);
    } else {
      throw new Error('usage: build-receipt.ts <source-hash|write|verify> [--dest <dir> --kind <kind> --version <ver> <files...>]');
    }
  } catch (e) {
    console.error(`build-receipt: ${(e as Error).message}`);
    process.exit(1);
  }
}
