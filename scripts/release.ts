import { spawnSync, type SpawnSyncOptions } from 'node:child_process';
import { createHash, createPublicKey, verify as edVerify } from 'node:crypto';
import { copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { archPkgver } from './arch-version';
import { RECEIPT_NAME, sourceSha256, verifyReceiptBytes } from './build-receipt';
import { extractArchEntry, listArchEntries, readArchBinaries, readDebBinaries, readNsisBinaries } from './check-noai';

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const REAL_PUBKEY_SOURCE = 'src-tauri/tauri.conf.json';
const TEST_KEY = 'src-tauri/tests/fixtures/update/test.key';
const TEST_ENDPOINT = 'http://127.0.0.1:47613';
const TEST_IDENTIFIER = 'ink.kalem.updatetest';
const NOTES_MAX = 2000;
const SEMVER = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;

export type Channel = 'alpha' | 'stable';
export type Flavour = 'plain' | 'ai';

export function channelFor(version: string): Channel {
  if (!SEMVER.test(version)) throw new Error(`invalid semver ${version}`);
  return version.split('+', 1)[0].includes('-') ? 'alpha' : 'stable';
}

export function manifestNameFor(channel: Channel, flavour: Flavour): string {
  return flavour === 'ai' ? `${channel}-ai.json` : `${channel}.json`;
}

export function endpointFor(channel: Channel, flavour: Flavour): string {
  return `https://updates.kalem.ink/${manifestNameFor(channel, flavour)}`;
}

export function repoChannel(root = REPO_ROOT): Channel {
  const version = JSON.parse(readFileSync(join(root, REAL_PUBKEY_SOURCE), 'utf8')).version as string;
  return channelFor(version);
}

export const CHANNEL: Channel = repoChannel();
export const PLAIN_ENDPOINT = endpointFor(CHANNEL, 'plain');
export const AI_ENDPOINT = endpointFor(CHANNEL, 'ai');
export const setupName = (flavour: Flavour, version: string) => `${flavour === 'ai' ? 'kalem-ai' : 'kalem'}_${version}_x64-setup.exe`;
export const manifestName = (flavour: Flavour, channel: Channel = CHANNEL) => manifestNameFor(channel, flavour);
export const debName = (flavour: Flavour, version: string) => `${flavour === 'ai' ? 'kalem-ai' : 'kalem'}_${version}_amd64.deb`;
export const archPkgName = (flavour: Flavour, version: string) => `${flavour === 'ai' ? 'kalem-ai' : 'kalem'}_${version}_x86_64.pkg.tar.zst`;
export const WIN_DEST = 'src-tauri/target/flavours';
export const LINUX_DEST = 'src-tauri/target/flavours-linux';
export const ARCH_DEST = 'src-tauri/target/flavours-arch';
const TEST_PUBKEYS = [`${TEST_KEY}.pub`, 'src-tauri/tests/fixtures/update/foreign.key.pub'];
const STAGING_HOST = ['sync-staging', 'kalem.ink'].join('.');
const PUBLISH_STAGING_HOST = ['publish-api-staging', 'kalem.ink'].join('.');
const STUDIO_STAGING_HOST = ['studio-staging', 'kalem.ink'].join('.');
const CONNECT_STAGING_HOST = ['staging', 'kalem.ink'].join('.');
const STAGING_STRINGS = [
  `https://${STAGING_HOST}`,
  STAGING_HOST,
  PUBLISH_STAGING_HOST,
  STUDIO_STAGING_HOST,
  CONNECT_STAGING_HOST,
  'KALEM_SYNC_' + 'STAGING_BUILD_V1',
];
const BUNDLE_TYPE_UNK = Buffer.from('BUNDLE_TYPE_VAR_UNK');
const BUNDLE_TYPE_NSS = Buffer.from('BUNDLE_TYPE_VAR_NSS');
const BUNDLE_TYPE_DEB = Buffer.from('BUNDLE_TYPE_VAR_DEB');

export interface Verified {
  ok: boolean;
  trusted: Record<string, string>;
  why?: string;
}

const unwrap = (b64: string) => Buffer.from(b64.trim(), 'base64').toString('utf8');

export function verifyMinisign(pubkey: string, signature: string, data: Buffer): Verified {
  const fail = (why: string): Verified => ({ ok: false, trusted: {}, why });
  const pubLines = unwrap(pubkey).split('\n');
  const sigLines = unwrap(signature).split('\n');
  if (pubLines.length < 2 || sigLines.length < 4) return fail('not a minisign key or signature');
  const pk = Buffer.from(pubLines[1].trim(), 'base64');
  const sig = Buffer.from(sigLines[1].trim(), 'base64');
  const trustedLine = sigLines[2];
  const global = Buffer.from(sigLines[3].trim(), 'base64');
  if (pk.length !== 42 || sig.length !== 74 || global.length !== 64) return fail('wrong lengths');
  if (pk.subarray(0, 2).toString() !== 'Ed') return fail('not an Ed25519 key');
  if (!pk.subarray(2, 10).equals(sig.subarray(2, 10))) return fail('signed by another key');
  if (!trustedLine.startsWith('trusted comment: ')) return fail('no trusted comment');
  const alg = sig.subarray(0, 2).toString();
  const key = createPublicKey({ key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), pk.subarray(10)]), format: 'der', type: 'spki' });
  const message = alg === 'ED' ? createHash('blake2b512').update(data).digest() : alg === 'Ed' ? data : null;
  if (!message) return fail(`unknown algorithm ${alg}`);
  if (!edVerify(null, message, key, sig.subarray(10))) return fail('the signature does not match the data');
  const trusted = trustedLine.slice('trusted comment: '.length);
  if (!edVerify(null, Buffer.concat([sig.subarray(10), Buffer.from(trusted)]), key, global)) return fail('the trusted comment is not signed');
  const fields = Object.fromEntries(trusted.split('\t').map((p) => [p.slice(0, p.indexOf(':')), p.slice(p.indexOf(':') + 1)]));
  return { ok: true, trusted: fields };
}

export interface ManifestInput { flavour: Flavour; version: string; base: string; signature: string; notes: string; pubDate: string; channel?: Channel }

export function manifest(m: ManifestInput): string {
  const ch = m.channel ?? channelFor(m.version);
  const url = `${m.base.replace(/\/$/, '')}/${ch}/${m.version}/${setupName(m.flavour, m.version)}`;
  const entry = { signature: m.signature.trim(), url };
  const body = {
    version: m.version,
    notes: [...m.notes].slice(0, NOTES_MAX).join(''),
    pub_date: m.pubDate,
    platforms: { 'windows-x86_64-nsis': entry, 'windows-x86_64': entry },
  };
  return `${JSON.stringify(body, null, 2)}\n`;
}

export function sha256sums(files: { name: string; bytes: Buffer }[]): string {
  return files
    .slice()
    .sort((a, b) => a.name.localeCompare(b.name))
    .map((f) => `${createHash('sha256').update(f.bytes).digest('hex')}  ${f.name}\n`)
    .join('');
}

function extractRtVersionBlobs(exe: Buffer): Buffer[] {
  if (exe.length < 0x40 || exe[0] !== 0x4d || exe[1] !== 0x5a) return [];
  const peOff = exe.readUInt32LE(0x3c);
  if (peOff + 24 > exe.length || exe.toString('ascii', peOff, peOff + 4) !== 'PE\0\0') return [];
  const numSec = exe.readUInt16LE(peOff + 6);
  const optSize = exe.readUInt16LE(peOff + 20);
  const optOff = peOff + 24;
  if (optOff + optSize > exe.length) return [];
  const magic = exe.readUInt16LE(optOff);
  const ddOff = magic === 0x20b ? optOff + 112 : magic === 0x10b ? optOff + 96 : -1;
  if (ddOff < 0 || ddOff + 24 > optOff + optSize) return [];
  const rsrcRva = exe.readUInt32LE(ddOff + 16);
  const rsrcSize = exe.readUInt32LE(ddOff + 20);
  if (!rsrcRva || !rsrcSize) return [];
  const secOff = optOff + optSize;
  const secs: { vaddr: number; span: number; rptr: number; rsize: number }[] = [];
  for (let i = 0; i < numSec; i++) {
    const off = secOff + i * 40;
    if (off + 40 > exe.length) return [];
    const vsize = exe.readUInt32LE(off + 8);
    const vaddr = exe.readUInt32LE(off + 12);
    const rsize = exe.readUInt32LE(off + 16);
    const rptr = exe.readUInt32LE(off + 20);
    secs.push({ vaddr, span: Math.max(vsize, rsize), rptr, rsize });
  }
  const rvaToOff = (rva: number): number | null => {
    for (const s of secs) {
      if (rva >= s.vaddr && rva < s.vaddr + s.span) {
        const d = rva - s.vaddr;
        if (d < s.rsize && s.rptr + d < exe.length) return s.rptr + d;
      }
    }
    return null;
  };
  const rsrcBase = rvaToOff(rsrcRva);
  if (rsrcBase === null) return [];
  const rsrcLimit = Math.min(rsrcBase + rsrcSize, exe.length);
  const readDir = (dirOff: number) => {
    if (dirOff < rsrcBase || dirOff + 16 > rsrcLimit) return [];
    const total = exe.readUInt16LE(dirOff + 12) + exe.readUInt16LE(dirOff + 14);
    const out: { id: number; isDir: boolean; offset: number }[] = [];
    for (let i = 0; i < total; i++) {
      const eOff = dirOff + 16 + i * 8;
      if (eOff + 8 > rsrcLimit) break;
      const id = exe.readUInt32LE(eOff);
      const val = exe.readUInt32LE(eOff + 4);
      out.push({ id, isDir: (val & 0x80000000) !== 0, offset: val & 0x7fffffff });
    }
    return out;
  };
  const blobs: Buffer[] = [];
  for (const typeEntry of readDir(rsrcBase)) {
    if (typeEntry.id !== 16 || !typeEntry.isDir) continue;
    for (const nameEntry of readDir(rsrcBase + typeEntry.offset)) {
      if (!nameEntry.isDir) continue;
      for (const langEntry of readDir(rsrcBase + nameEntry.offset)) {
        if (langEntry.isDir) continue;
        const dataEntryOff = rsrcBase + langEntry.offset;
        if (dataEntryOff < rsrcBase || dataEntryOff + 16 > rsrcLimit) continue;
        const dataRva = exe.readUInt32LE(dataEntryOff);
        const dataSize = exe.readUInt32LE(dataEntryOff + 4);
        const dataOff = rvaToOff(dataRva);
        if (dataOff !== null && dataOff + dataSize <= exe.length) {
          blobs.push(exe.subarray(dataOff, dataOff + dataSize));
        }
      }
    }
  }
  return blobs;
}

function parseVsProductVersions(blob: Buffer): string[] | null {
  const align4 = (n: number) => (n + 3) & ~3;
  const readNode = (off: number, limit: number) => {
    if (off + 6 > limit) return null;
    const wLength = blob.readUInt16LE(off);
    const wValueLength = blob.readUInt16LE(off + 2);
    const wType = blob.readUInt16LE(off + 4);
    if (wLength < 6 || off + wLength > limit) return null;
    let p = off + 6;
    while (p + 2 <= off + wLength && blob.readUInt16LE(p) !== 0) p += 2;
    if (p + 2 > off + wLength) return null;
    const key = blob.subarray(off + 6, p).toString('utf16le');
    const valOff = align4(p + 2);
    const valByteLen = wType === 1 ? wValueLength * 2 : wValueLength;
    if (valOff + valByteLen > off + wLength) return null;
    const childOff = align4(valOff + valByteLen);
    return { key, wType, valOff, valByteLen, childOff, end: off + wLength };
  };
  const root = readNode(0, blob.length);
  if (!root || root.key !== 'VS_VERSION_INFO') return null;
  const versions: string[] = [];
  let c = root.childOff;
  while (c + 6 <= root.end) {
    const child = readNode(c, root.end);
    if (!child) return null;
    if (child.key === 'StringFileInfo') {
      let st = child.childOff;
      while (st + 6 <= child.end) {
        const table = readNode(st, child.end);
        if (!table) return null;
        let s = table.childOff;
        while (s + 6 <= table.end) {
          const str = readNode(s, table.end);
          if (!str) return null;
          if (str.key === 'ProductVersion') {
            if (str.wType !== 1 || str.valByteLen < 2) return null;
            const rawBuf = blob.subarray(str.valOff, str.valOff + str.valByteLen);
            if (rawBuf.readUInt16LE(rawBuf.length - 2) !== 0) return null;
            const v = rawBuf.toString('utf16le').replace(/\0+$/, '');
            if (!SEMVER.test(v)) return null;
            versions.push(v);
          }
          s = align4(str.end);
        }
        st = align4(table.end);
      }
    }
    c = align4(child.end);
  }
  return versions;
}

export function productVersionIn(exe: Buffer): string | null {
  const blobs = extractRtVersionBlobs(exe);
  if (blobs.length === 0) return null;
  const found = new Set<string>();
  for (const blob of blobs) {
    const versions = parseVsProductVersions(blob);
    if (versions === null) return null;
    for (const v of versions) found.add(v);
  }
  return found.size === 1 ? [...found][0] : null;
}

export function packagedMatchesLoose(loose: Buffer, packaged: Buffer, target: 'nsis' | 'deb' | 'arch'): boolean {
  if (loose.length !== packaged.length) return false;
  if (target === 'arch' || !loose.includes(BUNDLE_TYPE_UNK)) return loose.equals(packaged);
  const patched = Buffer.from(loose);
  const replacement = target === 'nsis' ? BUNDLE_TYPE_NSS : BUNDLE_TYPE_DEB;
  let at = patched.indexOf(BUNDLE_TYPE_UNK);
  while (at >= 0) {
    replacement.copy(patched, at);
    at = patched.indexOf(BUNDLE_TYPE_UNK, at + replacement.length);
  }
  return patched.equals(packaged);
}

export function signerEnv(base: NodeJS.ProcessEnv, testKey: boolean): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = {};
  for (const [k, v] of Object.entries(base)) if (!/^TAURI_SIGNING_/.test(k) && k !== 'TAURI_CONFIG') env[k] = v;
  if (testKey) env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = '';
  return env;
}

export interface Spawn { (cmd: string, args: string[], opts: SpawnSyncOptions): { status: number | null; stdout?: Buffer | string | null; stderr?: Buffer | string | null } }

export function sign(spawn: Spawn, keyPath: string, file: string, version: string, opts: { testKey: boolean; stdinIsTTY: boolean; env: NodeJS.ProcessEnv }): void {
  if (!opts.testKey && !opts.stdinIsTTY) throw new Error('signing with the real key needs a terminal (the password is typed there, never passed)');
  const r = spawn('node_modules/.bin/tauri', ['signer', 'sign', '-f', keyPath, '--app-version', version, file], {
    env: signerEnv(opts.env, opts.testKey),
    stdio: [opts.testKey ? 'ignore' : 'inherit', 'ignore', 'inherit'],
  });
  if (r.status !== 0) throw new Error(`signing ${basename(file)} failed (exit ${r.status})`);
}

const holdsText = (buf: Buffer, text: string) => buf.includes(Buffer.from(text)) || buf.includes(Buffer.from(text, 'utf16le'));

type PathStat = { kind: 'file'; size: number } | { kind: 'symlink' } | { kind: 'other' } | null;

export interface ArchMeta {
  pkgname: string;
  pkgbase: string;
  pkgver: string;
  arch: string;
}

const SINGULAR_PKGINFO_KEYS = new Set(['pkgname', 'pkgbase', 'pkgver', 'arch']);

export function parsePkginfo(raw: string): ArchMeta {
  const fields = new Map<string, string>();
  for (const rawLine of raw.split('\n')) {
    const line = rawLine.replace(/\r$/, '');
    const trimmed = line.trimStart();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const eq = line.indexOf('=');
    if (eq <= 0) continue;
    const k = line.slice(0, eq).trim();
    const v = line.slice(eq + 1).trim();
    if (SINGULAR_PKGINFO_KEYS.has(k)) {
      if (fields.has(k)) throw new Error(`.PKGINFO contains duplicate key "${k}"`);
      fields.set(k, v);
    }
  }
  return {
    pkgname: fields.get('pkgname') ?? '',
    pkgbase: fields.get('pkgbase') ?? '',
    pkgver: fields.get('pkgver') ?? '',
    arch: fields.get('arch') ?? '',
  };
}

export function readArchPkginfo(path: string): ArchMeta {
  const entries = listArchEntries(path);
  const matches = entries.filter((e) => e.path === '.PKGINFO');
  if (matches.length !== 1) throw new Error(`.PKGINFO must appear exactly once (found ${matches.length})`);
  if (matches[0].mode !== '-') throw new Error(`.PKGINFO must be a regular file (got mode '${matches[0].mode}')`);
  const buildinfoEntries = entries.filter((e) => e.path === '.BUILDINFO');
  if (buildinfoEntries.length > 1) throw new Error(`.BUILDINFO must appear at most once (found ${buildinfoEntries.length})`);
  if (buildinfoEntries.length === 1) {
    if (buildinfoEntries[0].mode !== '-') throw new Error(`.BUILDINFO must be a regular file (got mode '${buildinfoEntries[0].mode}')`);
    const buildinfo = extractArchEntry(path, buildinfoEntries[0].rawPath).toString('utf8');
    if (/^installed\s*=/m.test(buildinfo)) {
      throw new Error('.BUILDINFO contains workstation installed-package entries');
    }
  }
  const raw = extractArchEntry(path, matches[0].rawPath).toString('utf8');
  return parsePkginfo(raw);
}

export interface ReuseDeps {
  stat(path: string): PathStat;
  read(path: string): Buffer;
  run(cmd: string, args: string[]): void;
  debMeta(path: string): { packageName: string; version: string };
  archMeta(path: string): ArchMeta;
  readNsisBinaries(setup: string, ai: boolean): Buffer[];
  readDebBinaries(pkg: string, ai: boolean): Buffer[];
  readArchBinaries(pkg: string, ai: boolean): Buffer[];
}

export interface ReuseInput {
  version: string;
  overlay?: string;
  testKey?: boolean;
  skipLinux?: boolean;
  skipArch?: boolean;
  pubkey: string;
  testPubkeys: string[];
  sourceHash: string;
  winDest?: string;
  linuxDest?: string;
  archDest?: string;
}

export function verifyReusedFlavours(i: ReuseInput, deps: ReuseDeps): void {
  const fail = (path: string, why: string): never => {
    throw new Error(`--reuse-flavours: ${path} ${why}; rebuild without --reuse-flavours`);
  };
  if (i.overlay !== undefined) throw new Error(`--reuse-flavours ships the prebuilt production flavours only: it refuses --overlay ${i.overlay}`);
  if (i.testKey) throw new Error('--reuse-flavours ships the prebuilt production flavours only: it refuses --test-key');
  if (!i.pubkey.trim()) throw new Error('--reuse-flavours: no real updater pubkey to compare with');
  const winDest = i.winDest ?? WIN_DEST;
  const linuxDest = i.linuxDest ?? LINUX_DEST;
  const archDest = i.archDest ?? ARCH_DEST;
  const win = (f: Flavour, name: string) => join(winDest, f, name);
  const linux = (f: Flavour, name: string) => join(linuxDest, f, name);
  const arch = (f: Flavour, name: string) => join(archDest, f, name);
  const winFiles = {
    plain: {
      exe: win('plain', 'kalem.exe'),
      setup: win('plain', setupName('plain', i.version)),
      receipt: win('plain', RECEIPT_NAME),
      extra: [] as string[],
    },
    ai: {
      exe: win('ai', 'kalem.exe'),
      setup: win('ai', setupName('ai', i.version)),
      receipt: win('ai', RECEIPT_NAME),
      extra: [win('ai', 'kalem-mcp.exe')],
    },
  };
  const linuxFiles = {
    plain: {
      exe: linux('plain', 'kalem'),
      deb: linux('plain', debName('plain', i.version)),
      receipt: linux('plain', RECEIPT_NAME),
      extra: [] as string[],
    },
    ai: {
      exe: linux('ai', 'kalem'),
      deb: linux('ai', debName('ai', i.version)),
      receipt: linux('ai', RECEIPT_NAME),
      extra: [linux('ai', 'kalem-mcp')],
    },
  };
  const archFiles = {
    plain: {
      exe: arch('plain', 'kalem'),
      pkg: arch('plain', archPkgName('plain', i.version)),
      receipt: arch('plain', RECEIPT_NAME),
      extra: [] as string[],
    },
    ai: {
      exe: arch('ai', 'kalem'),
      pkg: arch('ai', archPkgName('ai', i.version)),
      receipt: arch('ai', RECEIPT_NAME),
      extra: [arch('ai', 'kalem-mcp')],
    },
  };
  const required = [
    ...Object.values(winFiles).flatMap((w) => [w.exe, w.setup, w.receipt, ...w.extra]),
    ...(i.skipLinux ? [] : Object.values(linuxFiles).flatMap((l) => [l.exe, l.deb, l.receipt, ...l.extra])),
    ...(i.skipArch ? [] : Object.values(archFiles).flatMap((a) => [a.exe, a.pkg, a.receipt, ...a.extra])),
  ];
  for (const path of required) {
    const st = deps.stat(path);
    if (st === null) fail(path, 'is missing');
    if (st.kind === 'symlink') fail(path, 'is a symlink');
    if (st.kind !== 'file') fail(path, 'is not a regular file');
    if (st.size === 0) fail(path, 'is empty');
  }
  const noai = (args: string[], what: string) => {
    try {
      deps.run('bun', ['scripts/check-noai.ts', ...args]);
    } catch (e) {
      throw new Error(`--reuse-flavours: check-noai failed on the reused ${what} artifacts (${(e as Error).message}); rebuild without --reuse-flavours`);
    }
  };
  noai(['--exe', winFiles.plain.exe, '--setup', winFiles.plain.setup, '--ai-exe', winFiles.ai.exe, '--ai-setup', winFiles.ai.setup], 'Windows');
  if (!i.skipLinux) {
    noai(['--linux', '--exe', linuxFiles.plain.exe, '--setup', linuxFiles.plain.deb, '--ai-exe', linuxFiles.ai.exe, '--ai-setup', linuxFiles.ai.deb], 'Linux');
  }
  if (!i.skipArch) {
    noai(['--arch', '--exe', archFiles.plain.exe, '--setup', archFiles.plain.pkg, '--ai-exe', archFiles.ai.exe, '--ai-setup', archFiles.ai.pkg], 'Arch');
  }
  const forbidden = [
    ...i.testPubkeys.map((k) => ({ text: k.trim(), what: 'a test updater pubkey' })),
    { text: TEST_ENDPOINT, what: `the test update endpoint ${TEST_ENDPOINT}` },
    { text: TEST_IDENTIFIER, what: `the test identifier ${TEST_IDENTIFIER}` },
    ...STAGING_STRINGS.map((text) => ({ text, what: 'a Sync staging value' })),
  ].filter((m) => m.text);
  const clean = (path: string, buf: Buffer) => {
    for (const m of forbidden) if (holdsText(buf, m.text)) fail(path, `holds ${m.what}`);
  };
  const ch = channelFor(i.version);
  const otherCh: Channel = ch === 'stable' ? 'alpha' : 'stable';
  const updater = (path: string, buf: Buffer, f: Flavour) => {
    if (!buf.includes(Buffer.from(i.pubkey))) fail(path, "doesn't embed the real updater pubkey");
    const endpoint = endpointFor(ch, f);
    if (!buf.includes(Buffer.from(endpoint))) fail(path, `doesn't embed the updater endpoint ${endpoint}`);
    if (f === 'plain') {
      for (const badAi of ['alpha-ai.json', 'stable-ai.json']) {
        if (holdsText(buf, badAi)) fail(path, `holds the AI endpoint ${badAi}`);
      }
    } else {
      for (const badPlain of [endpointFor('alpha', 'plain'), endpointFor('stable', 'plain')]) {
        if (holdsText(buf, badPlain)) fail(path, `holds the plain endpoint ${badPlain}`);
      }
    }
    const wrongChannel = endpointFor(otherCh, f);
    if (holdsText(buf, wrongChannel)) fail(path, `holds wrong-channel endpoint ${wrongChannel}`);
  };
  for (const f of ['plain', 'ai'] as const) {
    const w = winFiles[f];
    const exe = deps.read(w.exe);
    const setup = deps.read(w.setup);
    const wExtra = w.extra.map((p) => [p, deps.read(p)] as const);
    const wMap = new Map<string, Buffer>([
      ['kalem.exe', exe],
      [setupName(f, i.version), setup],
      ...wExtra.map(([p, b]) => [basename(p), b] as const),
    ]);
    try {
      verifyReceiptBytes(deps.read(w.receipt), i.sourceHash, `win-${f}`, i.version, wMap, w.receipt);
    } catch (e) {
      fail(w.receipt, `failed build receipt check (${(e as Error).message})`);
    }
    for (const [path, buf] of [[w.exe, exe], [w.setup, setup]] as const) {
      const pv = productVersionIn(buf);
      if (pv !== i.version) fail(path, `reports ProductVersion ${pv ?? 'none'}, not ${i.version}`);
    }
    updater(w.exe, exe, f);
    clean(w.exe, exe);
    clean(w.setup, setup);
    for (const [path, buf] of wExtra) clean(path, buf);
    const nsisBins = deps.readNsisBinaries(w.setup, f === 'ai');
    const wantNsisCount = f === 'ai' ? 2 : 1;
    if (nsisBins.length !== wantNsisCount) fail(w.setup, `extracted ${nsisBins.length} binaries, expected ${wantNsisCount}`);
    const pkgWinApp = nsisBins[0];
    if (!packagedMatchesLoose(exe, pkgWinApp, 'nsis')) fail(w.setup, `packaged kalem.exe does not match ${w.exe}`);
    const pkgPv = productVersionIn(pkgWinApp);
    if (pkgPv !== i.version) fail(`${w.setup}::kalem.exe`, `reports ProductVersion ${pkgPv ?? 'none'}, not ${i.version}`);
    updater(`${w.setup}::kalem.exe`, pkgWinApp, f);
    clean(`${w.setup}::kalem.exe`, pkgWinApp);
    if (f === 'ai') {
      const pkgMcp = nsisBins[1];
      if (!wExtra[0][1].equals(pkgMcp)) fail(w.setup, `packaged kalem-mcp.exe does not match ${wExtra[0][0]}`);
      clean(`${w.setup}::kalem-mcp.exe`, pkgMcp);
    }

    if (!i.skipLinux) {
      const l = linuxFiles[f];
      const bin = deps.read(l.exe);
      const debBytes = deps.read(l.deb);
      const lExtra = l.extra.map((p) => [p, deps.read(p)] as const);
      const lMap = new Map<string, Buffer>([
        ['kalem', bin],
        [debName(f, i.version), debBytes],
        ...lExtra.map(([p, b]) => [basename(p), b] as const),
      ]);
      try {
        verifyReceiptBytes(deps.read(l.receipt), i.sourceHash, `linux-${f}`, i.version, lMap, l.receipt);
      } catch (e) {
        fail(l.receipt, `failed build receipt check (${(e as Error).message})`);
      }
      const meta = deps.debMeta(l.deb);
      if (meta.packageName.trim() !== 'kalem') fail(l.deb, `has Debian Package ${meta.packageName.trim() || 'none'}, not kalem`);
      if (meta.version.trim() !== i.version) fail(l.deb, `has Debian Version ${meta.version.trim() || 'none'}, not ${i.version}`);
      updater(l.exe, bin, f);
      clean(l.exe, bin);
      for (const [path, buf] of lExtra) clean(path, buf);
      const debBins = deps.readDebBinaries(l.deb, f === 'ai');
      const wantDebCount = f === 'ai' ? 2 : 1;
      if (debBins.length !== wantDebCount) fail(l.deb, `extracted ${debBins.length} binaries, expected ${wantDebCount}`);
      const pkgLinApp = debBins[0];
      if (!packagedMatchesLoose(bin, pkgLinApp, 'deb')) fail(l.deb, `packaged kalem does not match ${l.exe}`);
      updater(`${l.deb}::kalem`, pkgLinApp, f);
      clean(`${l.deb}::kalem`, pkgLinApp);
      if (f === 'ai') {
        const pkgLinMcp = debBins[1];
        if (!lExtra[0][1].equals(pkgLinMcp)) fail(l.deb, `packaged kalem-mcp does not match ${lExtra[0][0]}`);
        clean(`${l.deb}::kalem-mcp`, pkgLinMcp);
      }
    }

    if (!i.skipArch) {
      const a = archFiles[f];
      const bin = deps.read(a.exe);
      const pkgBytes = deps.read(a.pkg);
      const aExtra = a.extra.map((p) => [p, deps.read(p)] as const);
      const aMap = new Map<string, Buffer>([
        ['kalem', bin],
        [archPkgName(f, i.version), pkgBytes],
        ...aExtra.map(([p, b]) => [basename(p), b] as const),
      ]);
      try {
        verifyReceiptBytes(deps.read(a.receipt), i.sourceHash, `arch-${f}`, i.version, aMap, a.receipt);
      } catch (e) {
        fail(a.receipt, `failed build receipt check (${(e as Error).message})`);
      }
      const meta = deps.archMeta(a.pkg);
      const wantPkgname = f === 'ai' ? 'kalem-ai' : 'kalem';
      const wantPkgver = `${archPkgver(i.version)}-1`;
      if (meta.pkgname.trim() !== wantPkgname) fail(a.pkg, `has Arch pkgname ${meta.pkgname.trim() || 'none'}, not ${wantPkgname}`);
      if (meta.pkgbase.trim() !== wantPkgname) fail(a.pkg, `has Arch pkgbase ${meta.pkgbase.trim() || 'none'}, not ${wantPkgname}`);
      if (meta.pkgver.trim() !== wantPkgver) fail(a.pkg, `has Arch pkgver ${meta.pkgver.trim() || 'none'}, not ${wantPkgver}`);
      if (meta.arch.trim() !== 'x86_64') fail(a.pkg, `has Arch arch ${meta.arch.trim() || 'none'}, not x86_64`);
      updater(a.exe, bin, f);
      clean(a.exe, bin);
      for (const [path, buf] of aExtra) clean(path, buf);
      const archBins = deps.readArchBinaries(a.pkg, f === 'ai');
      const wantArchCount = f === 'ai' ? 2 : 1;
      if (archBins.length !== wantArchCount) fail(a.pkg, `extracted ${archBins.length} binaries, expected ${wantArchCount}`);
      const pkgArchApp = archBins[0];
      if (!packagedMatchesLoose(bin, pkgArchApp, 'arch')) fail(a.pkg, `packaged kalem does not match ${a.exe}`);
      updater(`${a.pkg}::kalem`, pkgArchApp, f);
      clean(`${a.pkg}::kalem`, pkgArchApp);
      if (f === 'ai') {
        const pkgArchMcp = archBins[1];
        if (!aExtra[0][1].equals(pkgArchMcp)) fail(a.pkg, `packaged kalem-mcp does not match ${aExtra[0][0]}`);
        clean(`${a.pkg}::kalem-mcp`, pkgArchMcp);
      }
    }
  }
}

const realReuseDeps: ReuseDeps = {
  stat: (path) => {
    try {
      const st = lstatSync(path);
      if (st.isSymbolicLink()) return { kind: 'symlink' };
      if (st.isFile()) return { kind: 'file', size: st.size };
      return { kind: 'other' };
    } catch {
      return null;
    }
  },
  read: (path) => readFileSync(path),
  run: (cmd, args) => run(cmd, args),
  debMeta: (path) => {
    const r = spawnSync('dpkg-deb', ['-f', path, 'Package', 'Version'], { encoding: 'utf8' });
    if (r.status !== 0) throw new Error(`--reuse-flavours: dpkg-deb cannot read ${path} (exit ${r.status})`);
    const lines = Object.fromEntries(
      r.stdout.split('\n').filter((l) => l.includes(':')).map((l) => [l.slice(0, l.indexOf(':')).trim(), l.slice(l.indexOf(':') + 1).trim()]),
    );
    return { packageName: lines.Package ?? '', version: lines.Version ?? '' };
  },
  archMeta: (path) => {
    try {
      return readArchPkginfo(path);
    } catch (e) {
      throw new Error(`--reuse-flavours: cannot read .PKGINFO from ${path} (${(e as Error).message})`);
    }
  },
  readNsisBinaries: (setup, ai) => readNsisBinaries(setup, ai),
  readDebBinaries: (pkg, ai) => readDebBinaries(pkg, ai),
  readArchBinaries: (pkg, ai) => readArchBinaries(pkg, ai),
};

function snapshotRegularFile(src: string, dest: string): void {
  let st;
  try {
    st = lstatSync(src);
  } catch {
    throw new Error(`--reuse-flavours: ${src} is missing; rebuild without --reuse-flavours`);
  }
  if (st.isSymbolicLink()) throw new Error(`--reuse-flavours: ${src} is a symlink; rebuild without --reuse-flavours`);
  if (!st.isFile()) throw new Error(`--reuse-flavours: ${src} is not a regular file; rebuild without --reuse-flavours`);
  mkdirSync(dirname(dest), { recursive: true });
  copyFileSync(src, dest);
}

function snapshotReusedFlavours(
  version: string,
  skipLinux: boolean,
  skipArch: boolean,
): { root: string; winDest: string; linuxDest: string; archDest: string } {
  const root = mkdtempSync(join(tmpdir(), 'kalem-release-snap-'));
  const winDest = join(root, 'flavours');
  const linuxDest = join(root, 'flavours-linux');
  const archDest = join(root, 'flavours-arch');
  try {
    for (const f of ['plain', 'ai'] as const) {
      const wNames = ['kalem.exe', setupName(f, version), RECEIPT_NAME, ...(f === 'ai' ? ['kalem-mcp.exe'] : [])];
      for (const n of wNames) snapshotRegularFile(join(WIN_DEST, f, n), join(winDest, f, n));
      if (!skipLinux) {
        const lNames = ['kalem', debName(f, version), RECEIPT_NAME, ...(f === 'ai' ? ['kalem-mcp'] : [])];
        for (const n of lNames) snapshotRegularFile(join(LINUX_DEST, f, n), join(linuxDest, f, n));
      }
      if (!skipArch) {
        const aNames = ['kalem', archPkgName(f, version), RECEIPT_NAME, ...(f === 'ai' ? ['kalem-mcp'] : [])];
        for (const n of aNames) snapshotRegularFile(join(ARCH_DEST, f, n), join(archDest, f, n));
      }
    }
    return { root, winDest, linuxDest, archDest };
  } catch (e) {
    rmSync(root, { recursive: true, force: true });
    throw e;
  }
}

function looksLikeSecretKey(text: string): boolean {
  const head = unwrap(text.split('\n')[0] ?? '').split('\n')[0];
  return head.startsWith(['untrusted comment:', 'rsign', 'encrypted', 'secret', 'key'].join(' '));
}

interface Args { version: string; key?: string; testKey: boolean; overlay?: 'test'; base: string; notes?: string; out?: string; dryRun: boolean; skipLinux?: boolean; skipArch?: boolean; reuseFlavours?: boolean }

function parseArgs(argv: string[]): Args {
  const a: Args = { version: '', testKey: false, base: 'https://dl.kalem.ink', dryRun: false };
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i];
    const next = () => argv[++i] ?? '';
    if (k === '--version') a.version = next();
    else if (k === '--key') a.key = next();
    else if (k === '--test-key') a.testKey = true;
    else if (k === '--overlay') a.overlay = next() === 'test' ? 'test' : (() => { throw new Error('--overlay takes "test"'); })();
    else if (k === '--base') a.base = next();
    else if (k === '--notes') a.notes = next();
    else if (k === '--out') a.out = next();
    else if (k === '--dry-run') a.dryRun = true;
    else if (k === '--skip-linux') a.skipLinux = true;
    else if (k === '--skip-arch') a.skipArch = true;
    else if (k === '--reuse-flavours') a.reuseFlavours = true;
    else throw new Error(`unknown argument ${k}`);
  }
  return a;
}

const run = (cmd: string, args: string[]) => {
  const r = spawnSync(cmd, args, { stdio: 'inherit' });
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(' ')} failed (exit ${r.status})`);
};

const STAGING_ENV = ['KALEM', 'SYNC', 'STAGING'].join('_');

function stagingCargoConfig(): string | undefined {
  const root = process.cwd();
  const dirs = new Set([join(root, 'src-tauri/.cargo'), process.env.CARGO_HOME ?? join(homedir(), '.cargo')]);
  for (let dir = root; ; dir = dirname(dir)) {
    dirs.add(join(dir, '.cargo'));
    if (dir === dirname(dir)) break;
  }
  for (const dir of dirs) {
    if (!existsSync(dir)) continue;
    for (const name of readdirSync(dir).filter((name) => /^config(?:.*\.toml)?$/.test(name))) {
      const file = join(dir, name);
      let config: { env?: Record<string, unknown> };
      try {
        config = Bun.TOML.parse(readFileSync(file, 'utf8')) as typeof config;
      } catch {
        throw new Error(`could not read Cargo config ${file}`);
      }
      if (Object.hasOwn(config.env ?? {}, STAGING_ENV)) return file;
    }
  }
}

function stripJsoncLineComments(raw: string): string {
  let out = '';
  let inStr = false;
  let escape = false;
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    if (inStr) {
      out += ch;
      if (escape) escape = false;
      else if (ch === '\\') escape = true;
      else if (ch === '"') inStr = false;
      continue;
    }
    if (ch === '"') {
      inStr = true;
      out += ch;
      continue;
    }
    if (ch === '/' && raw[i + 1] === '/') {
      while (i < raw.length && raw[i] !== '\n' && raw[i] !== '\r') i++;
      if (i < raw.length) out += raw[i];
      continue;
    }
    out += ch;
  }
  return out;
}

function assertNoDuplicateJsonKeys(src: string): void {
  let i = 0;
  const skipWs = () => {
    while (i < src.length && /\s/.test(src[i])) i++;
  };
  const readString = (): string => {
    const start = i;
    i++;
    while (i < src.length) {
      const ch = src[i++];
      if (ch === '\\') {
        i++;
      } else if (ch === '"') {
        return JSON.parse(src.slice(start, i)) as string;
      }
    }
    throw new Error('unterminated JSON string');
  };
  const parseValue = (): void => {
    skipWs();
    if (i >= src.length) throw new Error('unexpected end of JSON');
    const ch = src[i];
    if (ch === '{') {
      i++;
      const keys = new Set<string>();
      skipWs();
      if (src[i] === '}') {
        i++;
        return;
      }
      while (i < src.length) {
        skipWs();
        if (src[i] !== '"') throw new Error('expected JSON object key');
        const key = readString();
        if (keys.has(key)) throw new Error(`duplicate JSON key "${key}"`);
        keys.add(key);
        skipWs();
        if (src[i] !== ':') throw new Error('expected ":" after JSON key');
        i++;
        parseValue();
        skipWs();
        if (src[i] === ',') {
          i++;
          continue;
        }
        if (src[i] === '}') {
          i++;
          return;
        }
        throw new Error('expected "," or "}" in JSON object');
      }
      throw new Error('unterminated JSON object');
    }
    if (ch === '[') {
      i++;
      skipWs();
      if (src[i] === ']') {
        i++;
        return;
      }
      while (i < src.length) {
        parseValue();
        skipWs();
        if (src[i] === ',') {
          i++;
          continue;
        }
        if (src[i] === ']') {
          i++;
          return;
        }
        throw new Error('expected "," or "]" in JSON array');
      }
      throw new Error('unterminated JSON array');
    }
    if (ch === '"') {
      readString();
      return;
    }
    while (i < src.length && !/[\s,\]\}]/.test(src[i])) i++;
  };
  parseValue();
}

function compareReleaseSemver(a: string, b: string): number {
  const parse = (s: string) => {
    const m = SEMVER.exec(s);
    if (!m) throw new Error(`invalid semver ${s}`);
    const noBuild = s.split('+', 1)[0];
    const dash = noBuild.indexOf('-');
    return {
      core: [BigInt(m[1]), BigInt(m[2]), BigInt(m[3])],
      pre: dash >= 0 ? noBuild.slice(dash + 1).split('.') : [],
    };
  };
  const pa = parse(a);
  const pb = parse(b);
  for (let i = 0; i < 3; i++) {
    if (pa.core[i] !== pb.core[i]) return pa.core[i] < pb.core[i] ? -1 : 1;
  }
  if (pa.pre.length === 0 && pb.pre.length === 0) return 0;
  if (pa.pre.length === 0) return 1;
  if (pb.pre.length === 0) return -1;
  const len = Math.max(pa.pre.length, pb.pre.length);
  for (let i = 0; i < len; i++) {
    const xa = pa.pre[i];
    const xb = pb.pre[i];
    if (xa === undefined) return -1;
    if (xb === undefined) return 1;
    if (xa === xb) continue;
    const na = /^(0|[1-9]\d*)$/.test(xa);
    const nb = /^(0|[1-9]\d*)$/.test(xb);
    if (na && nb) {
      const ba = BigInt(xa);
      const bb = BigInt(xb);
      return ba < bb ? -1 : 1;
    }
    if (na !== nb) return na ? -1 : 1;
    return xa < xb ? -1 : 1;
  }
  return 0;
}

function assertPublishMinClient(version: string, wranglerJsonc: string): void {
  const stripped = stripJsoncLineComments(wranglerJsonc);
  assertNoDuplicateJsonKeys(stripped);
  const parsed = JSON.parse(stripped) as { vars?: { MIN_CLIENT?: string } };
  const minClient = parsed.vars?.MIN_CLIENT;
  if (typeof minClient !== 'string' || !SEMVER.test(minClient)) {
    throw new Error('../kalem-publish/wrangler.api.jsonc is missing a valid vars.MIN_CLIENT');
  }
  if (compareReleaseSemver(version, minClient) < 0) {
    throw new Error(`release version ${version} is below kalem-publish MIN_CLIENT ${minClient}; bump Kalem or lower MIN_CLIENT before releasing`);
  }
}

function main(argv: string[]): number {
  if (process.env[STAGING_ENV] !== undefined) throw new Error(`unset ${STAGING_ENV} before building a release`);
  const stagingConfig = stagingCargoConfig();
  if (stagingConfig) throw new Error(`unset ${STAGING_ENV} in ${stagingConfig} before building a release`);
  const a = parseArgs(argv);
  if (a.reuseFlavours && a.overlay) throw new Error(`--reuse-flavours ships the prebuilt production flavours only: it refuses --overlay ${a.overlay}`);
  if (a.reuseFlavours && a.testKey) throw new Error('--reuse-flavours ships the prebuilt production flavours only: it refuses --test-key');
  const repoConf = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')) as { version: string; plugins: { updater: { pubkey: string; endpoints: string[] } } };
  const repoVersion = repoConf.version;
  if (!SEMVER.test(a.version)) throw new Error('--version must be a semver version');
  const ch: Channel = a.overlay === 'test' ? 'alpha' : channelFor(a.version);
  if (a.overlay === 'test') {
    if (!/^0\.0\.1-updatetest\.\d+$/.test(a.version)) throw new Error('--overlay test builds 0.0.1-updatetest.N only');
    if (!a.testKey && !a.key) throw new Error('--overlay test needs --test-key or --key');
  } else {
    if (a.version !== repoVersion) throw new Error(`--version ${a.version} is not the repo's ${repoVersion}`);
    const aiConf = JSON.parse(readFileSync('src-tauri/tauri.ai.conf.json', 'utf8')) as { plugins: { updater: { endpoints: string[] } } };
    const wantPlain = endpointFor(ch, 'plain');
    const wantAi = endpointFor(ch, 'ai');
    if (JSON.stringify(repoConf.plugins?.updater?.endpoints) !== JSON.stringify([wantPlain])) {
      throw new Error(`src-tauri/tauri.conf.json updater endpoints do not match channel ${ch} (expected [${wantPlain}])`);
    }
    if (JSON.stringify(aiConf.plugins?.updater?.endpoints) !== JSON.stringify([wantAi])) {
      throw new Error(`src-tauri/tauri.ai.conf.json updater endpoints do not match channel ${ch} (expected [${wantAi}])`);
    }
  }
  if (!a.testKey && !a.key) throw new Error('give --key <path> (the real key) or --test-key');
  const keyPath = a.testKey ? TEST_KEY : (a.key as string);
  if (!a.testKey && !looksLikeSecretKey(readFileSync(keyPath, 'utf8'))) throw new Error(`${keyPath} is not a Tauri minisign secret key (wrap a standalone minisign key with base64 first)`);
  const dirty = spawnSync('git', ['status', '--porcelain'], { encoding: 'utf8' }).stdout.trim() !== '';
  if (dirty && !a.testKey) throw new Error('the tree has uncommitted changes: a release is built from a commit');
  const pubkey = a.testKey ? readFileSync(`${TEST_KEY}.pub`, 'utf8').trim() : JSON.parse(readFileSync(REAL_PUBKEY_SOURCE, 'utf8')).plugins.updater.pubkey;
  const out = join(a.out ?? (a.overlay ? 'src-tauri/target/update-test/out' : 'src-tauri/target/release-out'), a.version);
  const dest = a.overlay ? 'src-tauri/target/update-test/build' : WIN_DEST;
  const notes = a.notes ? readFileSync(a.notes, 'utf8') : `Kalem ${a.version}`;
  if (!a.overlay && !a.testKey && existsSync('../kalem-publish/wrangler.api.jsonc')) {
    assertPublishMinClient(a.version, readFileSync('../kalem-publish/wrangler.api.jsonc', 'utf8'));
  }
  if (a.dryRun) {
    console.log(`dry run: would ${a.reuseFlavours ? 'verify and reuse the prebuilt' : 'build'} ${a.version} (${a.overlay ? 'test overlay' : 'shipped config'}) ${a.reuseFlavours ? 'in' : 'into'} ${dest}, sign with ${a.testKey ? 'the test key' : 'the real key (password at the terminal)'}${a.overlay || a.skipLinux ? '' : ', add the Linux .debs'}${a.overlay || a.skipArch ? '' : ', add the Arch packages'}, write ${out}`);
    return 0;
  }
  if (!a.overlay && existsSync('../kalem-publish/wrangler.api.jsonc')) {
    assertPublishMinClient(a.version, readFileSync('../kalem-publish/wrangler.api.jsonc', 'utf8'));
  }
  if (!a.overlay && !a.reuseFlavours && !a.skipLinux && !a.skipArch) {
    throw new Error('fresh builds cannot produce both Ubuntu/Debian .deb and Arch .pkg.tar.zst on one host: build flavours first (e.g. scripts/gate.sh --release) and pass --reuse-flavours, or pass --skip-linux / --skip-arch');
  }
  if (!a.overlay && existsSync(out)) {
    throw new Error(`${out} already exists; remove it or pass a fresh --out directory`);
  }
  const buildArgs = ['--flavour', 'both', '--dest', dest];
  if (a.overlay) buildArgs.push('--version', a.version, '--config', 'src-tauri/tauri.update-test.conf.json', '--ai-config', 'src-tauri/tauri.update-test-ai.conf.json');
  if (a.overlay && !a.testKey) buildArgs.push('--config', 'src-tauri/tauri.update-test-realkey.conf.json');
  let snap: { root: string; winDest: string; linuxDest: string; archDest: string } | null = null;
  let outStage: string | null = null;
  try {
    let activeWinDest = dest;
    let activeLinuxDest = LINUX_DEST;
    let activeArchDest = ARCH_DEST;
    if (a.reuseFlavours) {
      snap = snapshotReusedFlavours(a.version, Boolean(a.skipLinux), Boolean(a.skipArch));
      activeWinDest = snap.winDest;
      activeLinuxDest = snap.linuxDest;
      activeArchDest = snap.archDest;
      verifyReusedFlavours(
        {
          version: a.version,
          overlay: a.overlay,
          testKey: a.testKey,
          skipLinux: a.skipLinux,
          skipArch: a.skipArch,
          pubkey,
          testPubkeys: TEST_PUBKEYS.map((p) => readFileSync(p, 'utf8')),
          sourceHash: sourceSha256('.'),
          winDest: activeWinDest,
          linuxDest: activeLinuxDest,
          archDest: activeArchDest,
        },
        realReuseDeps,
      );
      const reusedDirs = [dest, ...(a.skipLinux ? [] : [LINUX_DEST]), ...(a.skipArch ? [] : [ARCH_DEST])].join(', ');
      console.log(`reusing the prebuilt flavours in ${reusedDirs}: every artifact passed its checks`);
    } else {
      run('scripts/build-win.sh', buildArgs);
    }
    const files = { plain: join(activeWinDest, 'plain'), ai: join(activeWinDest, 'ai') };
    if (!a.overlay && !a.reuseFlavours) {
      run('bun', ['scripts/check-noai.ts', '--exe', join(files.plain, 'kalem.exe'), '--setup', join(files.plain, setupName('plain', a.version)), '--ai-exe', join(files.ai, 'kalem.exe'), '--ai-setup', join(files.ai, setupName('ai', a.version))]);
    }
    for (const f of ['plain', 'ai'] as const) {
      const exe = readFileSync(join(files[f], 'kalem.exe'));
      const pv = productVersionIn(exe);
      if (pv !== a.version) throw new Error(`${f} kalem.exe reports ProductVersion ${pv}, not ${a.version} (an update would loop)`);
      if (!exe.includes(Buffer.from(pubkey))) throw new Error(`${f} kalem.exe doesn't embed the expected pubkey`);
      const endpoint = a.overlay ? `${TEST_ENDPOINT}/${manifestNameFor(ch, f)}` : endpointFor(ch, f);
      if (!exe.includes(Buffer.from(endpoint))) throw new Error(`${f} kalem.exe doesn't embed ${endpoint}`);
      if (!a.overlay && exe.includes(Buffer.from(TEST_IDENTIFIER))) throw new Error(`${f} kalem.exe is a test build`);
    }
    mkdirSync(dirname(out), { recursive: true });
    outStage = mkdtempSync(join(dirname(out), `.${basename(out)}.stage-`));
    const sums: { name: string; bytes: Buffer }[] = [];
    const pubDate = new Date().toISOString().replace(/\.\d{3}Z$/, 'Z');
    for (const f of ['plain', 'ai'] as const) {
      const name = setupName(f, a.version);
      const setup = join(files[f], name);
      sign(spawnSync as unknown as Spawn, keyPath, setup, a.version, { testKey: a.testKey, stdinIsTTY: Boolean(process.stdin.isTTY), env: process.env });
      const bytes = readFileSync(setup);
      const sig = readFileSync(`${setup}.sig`, 'utf8');
      const v = verifyMinisign(pubkey, sig, bytes);
      if (!v.ok) throw new Error(`${name}.sig doesn't verify: ${v.why}`);
      if (v.trusted.version !== a.version || v.trusted.file !== name) throw new Error(`${name}.sig is bound to ${v.trusted.file} ${v.trusted.version}`);
      writeFileSync(join(outStage, name), bytes);
      writeFileSync(join(outStage, `${name}.sig`), sig);
      const base = a.overlay ? TEST_ENDPOINT : a.base;
      writeFileSync(join(outStage, manifestNameFor(ch, f)), manifest({ flavour: f, version: a.version, channel: ch, base, signature: sig, notes, pubDate }));
      sums.push({ name, bytes });
    }
    if (!a.overlay && !a.skipLinux) {
      if (!a.reuseFlavours) {
        run('scripts/build-linux.sh', ['--flavour', 'both']);
        run('bun', [
          'scripts/check-noai.ts',
          '--linux',
          '--exe',
          join(activeLinuxDest, 'plain', 'kalem'),
          '--setup',
          join(activeLinuxDest, 'plain', debName('plain', a.version)),
          '--ai-exe',
          join(activeLinuxDest, 'ai', 'kalem'),
          '--ai-setup',
          join(activeLinuxDest, 'ai', debName('ai', a.version)),
        ]);
      }
      for (const f of ['plain', 'ai'] as const) {
        const name = debName(f, a.version);
        const deb = join(activeLinuxDest, f, name);
        if (!existsSync(deb)) throw new Error(`${deb} is missing after ${a.reuseFlavours ? 'the reuse checks' : 'build-linux.sh'}`);
        const bytes = readFileSync(deb);
        writeFileSync(join(outStage, name), bytes);
        sums.push({ name, bytes });
      }
    }
    if (!a.overlay && !a.skipArch) {
      if (!a.reuseFlavours) {
        run('scripts/build-arch.sh', ['--flavour', 'both']);
        run('bun', [
          'scripts/check-noai.ts',
          '--arch',
          '--exe',
          join(activeArchDest, 'plain', 'kalem'),
          '--setup',
          join(activeArchDest, 'plain', archPkgName('plain', a.version)),
          '--ai-exe',
          join(activeArchDest, 'ai', 'kalem'),
          '--ai-setup',
          join(activeArchDest, 'ai', archPkgName('ai', a.version)),
        ]);
      }
      for (const f of ['plain', 'ai'] as const) {
        const name = archPkgName(f, a.version);
        const pkg = join(activeArchDest, f, name);
        if (!existsSync(pkg)) throw new Error(`${pkg} is missing after ${a.reuseFlavours ? 'the reuse checks' : 'build-arch.sh'}`);
        const bytes = readFileSync(pkg);
        writeFileSync(join(outStage, name), bytes);
        sums.push({ name, bytes });
      }
    }
    writeFileSync(join(outStage, 'SHA256SUMS'), sha256sums(sums));
    if (existsSync('docs/release/notes-template.md')) writeFileSync(join(outStage, 'NOTES.md'), readFileSync('docs/release/notes-template.md', 'utf8').replaceAll('{version}', a.version));
    const commit = spawnSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).stdout.trim();
    writeFileSync(join(outStage, 'RELEASE.txt'), `version ${a.version}\ncommit ${commit}\nclean ${!dirty}\noverlay ${a.overlay ?? 'none'}\nflavours ${a.reuseFlavours ? 'reused' : 'built'}\nkey ${a.testKey ? 'test' : 'real'}\n${sums.map((s) => `${s.name} ${s.bytes.length} B`).join('\n')}\n`);
    if (a.overlay) {
      if (existsSync(out)) rmSync(out, { recursive: true, force: true });
      renameSync(outStage, out);
    } else {
      if (existsSync(out)) throw new Error(`${out} was created concurrently; refusing to overwrite`);
      try {
        renameSync(outStage, out);
      } catch (e) {
        const code = (e as NodeJS.ErrnoException).code;
        if (code === 'EEXIST' || code === 'ENOTEMPTY') {
          throw new Error(`${out} already exists; refusing to overwrite`);
        }
        throw e;
      }
    }
    outStage = null;
    console.log(`release ${a.version}: ${out}`);
    console.log('Hand QA smoke before upload: docs/release/hand-qa-smoke.md');
    return 0;
  } finally {
    if (outStage) rmSync(outStage, { recursive: true, force: true });
    if (snap) rmSync(snap.root, { recursive: true, force: true });
  }
}

function selfTest(): number {
  let failed = 0;
  const ok = (name: string, cond: boolean) => {
    console.log(`${cond ? 'ok  ' : 'FAIL'} ${name}`);
    if (!cond) failed++;
  };
  const F = 'src-tauri/tests/fixtures/update';
  const pub = readFileSync(`${F}/test.key.pub`, 'utf8');
  const foreign = readFileSync(`${F}/foreign.key.pub`, 'utf8');
  const blob = readFileSync(`${F}/blobs/plain-a2/kalem_0.1.0-alpha.2_x64-setup.exe`);
  const sig = readFileSync(`${F}/blobs/plain-a2/kalem_0.1.0-alpha.2_x64-setup.exe.sig`, 'utf8');
  const v = verifyMinisign(pub, sig, blob);
  ok('a fixture signature verifies and names its file and version', v.ok && v.trusted.file === 'kalem_0.1.0-alpha.2_x64-setup.exe' && v.trusted.version === '0.1.0-alpha.2');
  const flipped = Buffer.from(blob);
  flipped[100] ^= 1;
  ok('one flipped byte fails', !verifyMinisign(pub, sig, flipped).ok);
  ok('another key fails', !verifyMinisign(foreign, sig, blob).ok);
  const sampleWrangler = '// comment with https://example.com\r{\n  "vars": { "MIN_CLIENT": "0.1.0-beta.2" }\n}\n';
  const throwsFor = (fn: () => void) => {
    try {
      fn();
      return false;
    } catch {
      return true;
    }
  };
  ok('release below publish MIN_CLIENT is blocked', throwsFor(() => assertPublishMinClient('0.1.0-beta.1', sampleWrangler)));
  ok('duplicate MIN_CLIENT key in wrangler JSONC is rejected', throwsFor(() => assertPublishMinClient('0.1.0-beta.2', '{"vars":{"MIN_CLIENT":"0.1.0-beta.2","MIN_CLIENT":"0.1.0-beta.1"}}')));
  ok('leading-zero prerelease version is rejected', throwsFor(() => assertPublishMinClient('0.1.0-01', sampleWrangler)));
  ok('large numeric prerelease compares accurately via BigInt', throwsFor(() => assertPublishMinClient('0.1.0-alpha.9007199254740992', '{"vars":{"MIN_CLIENT":"0.1.0-alpha.9007199254740993"}}')));
  let minAllowed = true;
  try {
    assertPublishMinClient('0.1.0-beta.2', sampleWrangler);
    assertPublishMinClient('0.1.0-beta.2+build.7', sampleWrangler);
    assertPublishMinClient('0.1.0', sampleWrangler);
  } catch {
    minAllowed = false;
  }
  ok('release at or above publish MIN_CLIENT is allowed', minAllowed);
  const tmp = mkdtempSync(join(tmpdir(), 'kalem-release-'));
  try {
    writeFileSync(join(tmp, 'x'), 'x');
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
  console.log(failed ? `self-test: ${failed} FAILED` : 'self-test: ok');
  return failed ? 1 : 0;
}

function stagingSelfTest(): number {
  const { version } = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'));
  const args = [resolve(process.argv[1]), '--version', version, '--test-key', '--dry-run'];
  const { [STAGING_ENV]: _staging, ...plain } = process.env;
  const run = (env: NodeJS.ProcessEnv, cwd = process.cwd()) =>
    spawnSync(process.execPath, args, { env, cwd, encoding: 'utf8' });
  const refused = (result: ReturnType<typeof run>) =>
    result.status === 1 && result.stderr.includes(`unset ${STAGING_ENV}`);
  const allowed = run(plain);
  let ok = allowed.status === 0 && allowed.stdout.startsWith('dry run:') &&
    ['', '1'].every((value) => refused(run({ ...plain, [STAGING_ENV]: value })));
  const scratch = mkdtempSync(join(tmpdir(), 'kalem-release-staging-'));
  try {
    for (const rel of ['.cargo/config.toml', 'src-tauri/.cargo/config.local.toml']) {
      const cwd = join(scratch, rel.startsWith('src-tauri') ? 'tauri' : 'root');
      const file = join(cwd, rel);
      mkdirSync(dirname(file), { recursive: true });
      writeFileSync(file, '[env]\nKALEM_SYNC_' + 'STAGING = { value = "1", force = true }\n');
      ok = refused(run(plain, cwd)) && ok;
    }
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
  console.log(`release staging refusal self-test: ${ok ? 'ok' : 'FAILED'}`);
  return ok ? 0 : 1;
}

if (import.meta.main) {
  const argv = process.argv.slice(2);
  try {
    if (argv.includes('--staging-self-test')) process.exit(stagingSelfTest());
    process.exit(argv.includes('--self-test') ? selfTest() : main(argv));
  } catch (e) {
    console.error(`release: ${(e as Error).message}`);
    process.exit(1);
  }
}
