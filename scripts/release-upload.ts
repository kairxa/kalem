import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, linkSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, unlinkSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { createInterface } from 'node:readline/promises';

import { androidVersionCode } from './android-version';
import { RECEIPT_NAME, sourceSha256, verifyReceiptBytes } from './build-receipt';
import { archPkgName, type Channel, channelFor, debName, endpointFor, type Flavour, manifestNameFor, setupName, verifyMinisign, WIN_DEST } from './release';

const BASE = 'https://dl.kalem.ink';
const STAGING_HOST = ['sync-staging', 'kalem.ink'].join('.');
const PUBLISH_STAGING_HOST = ['publish-api-staging', 'kalem.ink'].join('.');
const STUDIO_STAGING_HOST = ['studio-staging', 'kalem.ink'].join('.');
const CONNECT_STAGING_HOST = ['staging', 'kalem.ink'].join('.');
const TEST_MARKERS = [
  'ink.kalem.updatetest',
  '127.0.0.1:47613',
  'remote-debugging',
  STAGING_HOST,
  PUBLISH_STAGING_HOST,
  STUDIO_STAGING_HOST,
  CONNECT_STAGING_HOST,
];
const MANIFEST_PLATFORM_KEYS = ['windows-x86_64', 'windows-x86_64-nsis'];
const STUBS = ['kalem-installer.exe', 'kalem-ai-installer.exe'] as const;
const ZIP_MAGIC = Buffer.from([0x50, 0x4b, 0x03, 0x04]);
const ZIP_EOCD = Buffer.from([0x50, 0x4b, 0x05, 0x06]);
const ZIP_CDH = Buffer.from([0x50, 0x4b, 0x01, 0x02]);
const ZSTD_MAGIC = Buffer.from([0x28, 0xb5, 0x2f, 0xfd]);
const SEMVER_RE = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-((?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*))?$/;

function channelManifests(channel: Channel): [string, string] {
  return [manifestNameFor(channel, 'plain'), manifestNameFor(channel, 'ai')];
}

function channelEndpoints(channel: Channel): Record<string, string> {
  return {
    [manifestNameFor(channel, 'plain')]: endpointFor(channel, 'plain'),
    [manifestNameFor(channel, 'ai')]: endpointFor(channel, 'ai'),
  };
}

export interface PlanOptions {
  bridgeAlpha?: boolean;
  bridgeDir?: string;
}

export interface ParsedArgs {
  dir: string;
  go: boolean;
  allowDowngrade: boolean;
  noAlphaBridge: boolean;
  stubReceiptPath: string;
}

export interface Step {
  kind: 'put' | 'verify' | 'put-manifest' | 'put-root' | 'verify-mutable';
  file: string;
  key: string;
  headers: Record<string, string>;
}

export interface CheckHooks {
  verifyStubs?: (dir: string, version: string) => void;
  verifyApk?: (apkPath: string, version: string) => void;
}

export function contentType(name: string): string {
  if (name.endsWith('.exe')) return 'application/octet-stream';
  if (name.endsWith('.deb')) return 'application/vnd.debian.binary-package';
  if (name.endsWith('.pkg.tar.zst')) return 'application/zstd';
  if (name.endsWith('.apk')) return 'application/vnd.android.package-archive';
  if (name === 'SHA256SUMS' || name.endsWith('.sig') || name.endsWith('.txt') || name.endsWith('.md')) {
    return 'text/plain; charset=utf-8';
  }
  throw new Error(`unknown release artifact extension: ${name}`);
}

export function hasCacheControlDirective(header: string, directive: string): boolean {
  const target = directive.toLowerCase();
  const parts: string[] = [];
  let cur = '';
  let inQuotes = false;
  for (let i = 0; i < header.length; i++) {
    const ch = header[i];
    if (inQuotes) {
      cur += ch;
      if (ch === '\\' && i + 1 < header.length) cur += header[++i];
      else if (ch === '"') inQuotes = false;
    } else if (ch === '"') {
      inQuotes = true;
      cur += ch;
    } else if (ch === ',') {
      parts.push(cur);
      cur = '';
    } else {
      cur += ch;
    }
  }
  parts.push(cur);
  return parts.some((p) => p.trim().toLowerCase() === target);
}

export function assertNoDuplicateJsonKeys(text: string, label: string): void {
  let i = 0;
  const n = text.length;
  const skipWs = () => {
    while (i < n && (text[i] === ' ' || text[i] === '\t' || text[i] === '\r' || text[i] === '\n')) i++;
  };
  const readString = (): string => {
    const start = i;
    if (text[i] !== '"') throw new Error(`${label}: expected JSON string`);
    i++;
    while (i < n) {
      const ch = text[i++];
      if (ch === '\\') {
        if (i >= n) throw new Error(`${label}: unterminated escape`);
        i++;
      } else if (ch === '"') {
        return JSON.parse(text.slice(start, i)) as string;
      }
    }
    throw new Error(`${label}: unterminated JSON string`);
  };
  const readValue = (): void => {
    skipWs();
    if (i >= n) throw new Error(`${label}: unexpected end of JSON`);
    const ch = text[i];
    if (ch === '{') {
      i++;
      skipWs();
      const seen = new Set<string>();
      if (text[i] === '}') {
        i++;
        return;
      }
      while (true) {
        skipWs();
        const key = readString();
        if (seen.has(key)) throw new Error(`${label}: duplicate JSON key "${key}"`);
        seen.add(key);
        skipWs();
        if (text[i] !== ':') throw new Error(`${label}: expected ":" after key "${key}"`);
        i++;
        readValue();
        skipWs();
        if (text[i] === ',') {
          i++;
          continue;
        }
        if (text[i] === '}') {
          i++;
          return;
        }
        throw new Error(`${label}: expected "," or "}"`);
      }
    } else if (ch === '[') {
      i++;
      skipWs();
      if (text[i] === ']') {
        i++;
        return;
      }
      while (true) {
        readValue();
        skipWs();
        if (text[i] === ',') {
          i++;
          continue;
        }
        if (text[i] === ']') {
          i++;
          return;
        }
        throw new Error(`${label}: expected "," or "]"`);
      }
    } else if (ch === '"') {
      readString();
    } else {
      while (i < n && !' \t\r\n,}]'.includes(text[i])) i++;
    }
  };
  readValue();
}

export function compareSemver(a: string, b: string): number {
  const ma = SEMVER_RE.exec(a);
  const mb = SEMVER_RE.exec(b);
  if (!ma || !mb) throw new Error(`invalid semver comparison: ${a} vs ${b}`);
  for (let i = 1; i <= 3; i++) {
    const va = BigInt(ma[i]);
    const vb = BigInt(mb[i]);
    if (va !== vb) return va < vb ? -1 : 1;
  }
  const pa = ma[4];
  const pb = mb[4];
  if (!pa && !pb) return 0;
  if (!pa) return 1;
  if (!pb) return -1;
  const ia = pa.split('.');
  const ib = pb.split('.');
  for (let i = 0; i < Math.max(ia.length, ib.length); i++) {
    if (i >= ia.length) return -1;
    if (i >= ib.length) return 1;
    const na = /^\d+$/.test(ia[i]);
    const nb = /^\d+$/.test(ib[i]);
    if (na && nb) {
      const va = BigInt(ia[i]);
      const vb = BigInt(ib[i]);
      if (va !== vb) return va < vb ? -1 : 1;
    } else if (na !== nb) {
      return na ? -1 : 1;
    } else if (ia[i] !== ib[i]) {
      return ia[i] < ib[i] ? -1 : 1;
    }
  }
  return 0;
}

function containsNeedle(data: Buffer, needle: string): boolean {
  return data.includes(Buffer.from(needle, 'utf8')) || data.includes(Buffer.from(needle, 'utf16le'));
}

function assertPe64(bytes: Buffer, name: string): void {
  if (bytes.length < 0x40 || bytes[0] !== 0x4d || bytes[1] !== 0x5a) {
    throw new Error(`${name} is not a Windows PE executable`);
  }
  const peOff = bytes.readUInt32LE(0x3c);
  if (peOff + 26 > bytes.length || bytes.toString('ascii', peOff, peOff + 4) !== 'PE\0\0') {
    throw new Error(`${name} is not a valid Windows PE executable`);
  }
  const machine = bytes.readUInt16LE(peOff + 4);
  const optMagic = bytes.readUInt16LE(peOff + 24);
  if (machine !== 0x8664 || optMagic !== 0x20b) {
    throw new Error(`${name} is not an x86_64 PE32+ executable`);
  }
}

function assertValidApkZip(bytes: Buffer, name: string): void {
  if (bytes.length < 22 || !bytes.subarray(0, 4).equals(ZIP_MAGIC)) {
    throw new Error(`${name} is not an .apk`);
  }
  const minOff = Math.max(0, bytes.length - 65557);
  let eocdOff = -1;
  for (let i = bytes.length - 22; i >= minOff; i--) {
    if (bytes.subarray(i, i + 4).equals(ZIP_EOCD)) {
      const commentLen = bytes.readUInt16LE(i + 20);
      if (i + 22 + commentLen === bytes.length) {
        eocdOff = i;
        break;
      }
    }
  }
  if (eocdOff < 0) throw new Error(`${name} is truncated or missing ZIP end-of-central-directory`);
  const entries = bytes.readUInt16LE(eocdOff + 10);
  const cdSize = bytes.readUInt32LE(eocdOff + 12);
  const cdOff = bytes.readUInt32LE(eocdOff + 16);
  if (entries === 0 || cdOff + cdSize > eocdOff) {
    throw new Error(`${name} has an invalid ZIP central directory`);
  }
  let pos = cdOff;
  let hasManifest = false;
  for (let i = 0; i < entries; i++) {
    if (pos + 46 > cdOff + cdSize || !bytes.subarray(pos, pos + 4).equals(ZIP_CDH)) {
      throw new Error(`${name} has a corrupt ZIP central directory entry`);
    }
    const nameLen = bytes.readUInt16LE(pos + 28);
    const extraLen = bytes.readUInt16LE(pos + 30);
    const commentLen = bytes.readUInt16LE(pos + 32);
    const entryName = bytes.toString('utf8', pos + 46, pos + 46 + nameLen);
    if (entryName === 'AndroidManifest.xml') hasManifest = true;
    pos += 46 + nameLen + extraLen + commentLen;
  }
  if (!hasManifest) throw new Error(`${name} is missing AndroidManifest.xml`);
}

function allowedArtifactNames(version: string, channel: Channel): Set<string> {
  return new Set([
    'NOTES.md',
    'RELEASE.txt',
    'SHA256SUMS',
    ...channelManifests(channel),
    setupName('plain', version),
    `${setupName('plain', version)}.sig`,
    setupName('ai', version),
    `${setupName('ai', version)}.sig`,
    debName('plain', version),
    debName('ai', version),
    archPkgName('plain', version),
    archPkgName('ai', version),
    `kalem_${version}_arm64.apk`,
    ...STUBS,
  ]);
}

function isBinaryArtifact(name: string): boolean {
  return name.endsWith('.deb') || name.endsWith('.pkg.tar.zst') || name.endsWith('_x64-setup.exe') || name.endsWith('.apk') || (STUBS as readonly string[]).includes(name);
}

export function check(dir: string, realPubkey: string, testPubkeys: string[], hooks?: CheckHooks): string {
  const version = basename(dir);
  if (!SEMVER_RE.test(version)) throw new Error(`release folder name is not valid semver: ${version}`);
  const channel = channelFor(version);
  const rel = readFileSync(join(dir, 'RELEASE.txt'), 'utf8');
  if (!/^clean true$/m.test(rel)) throw new Error('RELEASE.txt: not built from a clean commit');
  if (!/^overlay none$/m.test(rel)) throw new Error('RELEASE.txt: a test overlay build');
  if (!/^key real$/m.test(rel)) throw new Error('RELEASE.txt: signed with the test key');
  const trimmedPubkey = realPubkey.trim();
  const trimmedTests = testPubkeys.map((k) => k.trim());
  if (trimmedTests.includes(trimmedPubkey)) throw new Error('the "real" pubkey is a test key');

  const entries = readdirSync(dir);
  const allowed = allowedArtifactNames(version, channel);
  for (const name of entries) {
    if (!allowed.has(name)) {
      throw new Error(`unexpected file in release folder: ${name}`);
    }
  }

  const sums = readFileSync(join(dir, 'SHA256SUMS'), 'utf8').trim().split('\n').filter(Boolean);
  const summed = new Map<string, string>();
  for (const line of sums) {
    const parts = line.trim().split(/\s+/);
    if (parts.length !== 2) throw new Error(`SHA256SUMS: malformed line ${line}`);
    const [hash, name] = parts;
    if (!/^[0-9a-f]{64}$/.test(hash) || name.includes('/') || name.includes('\\') || name === '..' || name === '.') {
      throw new Error(`SHA256SUMS: invalid entry ${line}`);
    }
    if (!allowed.has(name) || !isBinaryArtifact(name)) {
      throw new Error(`SHA256SUMS: unexpected entry ${name}`);
    }
    if (summed.has(name)) throw new Error(`SHA256SUMS: duplicate entry ${name}`);
    const actual = createHash('sha256').update(readFileSync(join(dir, name))).digest('hex');
    if (actual !== hash) throw new Error(`SHA256SUMS: ${name} doesn't match`);
    summed.set(name, hash);
  }

  const presentStubs = STUBS.filter((s) => entries.includes(s));
  if (presentStubs.length === 1) {
    throw new Error(`release folder has only one stub (${presentStubs[0]}); both ${STUBS.join(' and ')} are required`);
  }
  for (const name of entries) {
    if (isBinaryArtifact(name) && !summed.has(name)) {
      throw new Error(`SHA256SUMS: ${name} is in the folder but missing from SHA256SUMS`);
    }
  }

  for (const name of summed.keys()) {
    if (name.endsWith('.deb')) {
      if (!readFileSync(join(dir, name)).subarray(0, 8).equals(Buffer.from('!<arch>\n'))) {
        throw new Error(`${name} is not a .deb`);
      }
    } else if (name.endsWith('.pkg.tar.zst')) {
      if (!readFileSync(join(dir, name)).subarray(0, 4).equals(ZSTD_MAGIC)) {
        throw new Error(`${name} is not a .pkg.tar.zst`);
      }
    } else if (name.endsWith('.apk')) {
      const apkPath = join(dir, name);
      assertValidApkZip(readFileSync(apkPath), name);
      hooks?.verifyApk?.(apkPath, version);
    } else if ((STUBS as readonly string[]).includes(name)) {
      const bytes = readFileSync(join(dir, name));
      assertPe64(bytes, name);
      for (const m of [...TEST_MARKERS, ...trimmedTests]) {
        if (containsNeedle(bytes, m)) throw new Error(`${name} holds the test marker ${m}`);
      }
      const isAi = name === 'kalem-ai-installer.exe';
      const required = isAi
        ? ['https://updates.kalem.ink/stable-ai.json', 'https://updates.kalem.ink/alpha-ai.json', BASE, trimmedPubkey]
        : ['https://updates.kalem.ink/stable.json', 'https://updates.kalem.ink/alpha.json', BASE, trimmedPubkey];
      const forbidden = isAi
        ? ['https://updates.kalem.ink/stable.json', 'https://updates.kalem.ink/alpha.json', '/stable.json', '/alpha.json']
        : ['stable-ai.json', 'alpha-ai.json', 'kalem-ai_', 'kalem-ai-installer', 'Kalem AI'];
      for (const needle of required) {
        if (!containsNeedle(bytes, needle)) throw new Error(`${name} is missing required string ${needle}`);
      }
      for (const needle of forbidden) {
        if (containsNeedle(bytes, needle)) throw new Error(`${name} contains forbidden string ${needle}`);
      }
    }
  }

  if (presentStubs.length === 2) {
    if (summed.get('kalem-installer.exe') === summed.get('kalem-ai-installer.exe')) {
      throw new Error('kalem-installer.exe and kalem-ai-installer.exe must not be identical');
    }
    hooks?.verifyStubs?.(dir, version);
  }

  for (const flavour of ['plain', 'ai'] as const) {
    const name = setupName(flavour, version);
    const bytes = readFileSync(join(dir, name));
    for (const m of TEST_MARKERS) if (containsNeedle(bytes, m)) throw new Error(`${name} holds the test marker ${m}`);
    const v = verifyMinisign(trimmedPubkey, readFileSync(join(dir, `${name}.sig`), 'utf8'), bytes);
    if (!v.ok) throw new Error(`${name}.sig doesn't verify against the real pubkey (${v.why})`);
    if (v.trusted.version !== version || v.trusted.file !== name) throw new Error(`${name}.sig is bound to ${v.trusted.file} ${v.trusted.version}`);
    const mName = manifestNameFor(channel, flavour);
    const rawManifest = readFileSync(join(dir, mName), 'utf8');
    assertNoDuplicateJsonKeys(rawManifest, mName);
    const m = JSON.parse(rawManifest);
    if (m.version !== version) throw new Error(`${flavour} manifest announces ${m.version}`);
    if (!m.platforms || typeof m.platforms !== 'object' || Array.isArray(m.platforms)) {
      throw new Error(`${flavour} manifest has no platforms object`);
    }
    const keys = Object.keys(m.platforms).sort();
    if (keys.length !== MANIFEST_PLATFORM_KEYS.length || keys.some((k, i) => k !== MANIFEST_PLATFORM_KEYS[i])) {
      throw new Error(`${flavour} manifest platforms must be ${MANIFEST_PLATFORM_KEYS.join(', ')} (got ${keys.join(', ') || 'none'})`);
    }
    for (const p of Object.values(m.platforms) as { url: string; signature: string }[]) {
      if (p.url !== `${BASE}/${channel}/${version}/${name}`) throw new Error(`${flavour} manifest url ${p.url}`);
      if (p.signature.trim() !== readFileSync(join(dir, `${name}.sig`), 'utf8').trim()) throw new Error(`${flavour} manifest signature isn't the .sig`);
    }
  }
  return version;
}

export function deriveBridgeManifest(stableRaw: string, version: string, flavour: Flavour): string {
  if (channelFor(version) !== 'stable') {
    throw new Error(`alpha bridge applies to stable releases only (got ${version})`);
  }
  assertNoDuplicateJsonKeys(stableRaw, manifestNameFor('stable', flavour));
  const m = JSON.parse(stableRaw) as {
    version: string;
    notes: string;
    pub_date: string;
    platforms: Record<string, { signature: string; url: string }>;
  };
  if (m.version !== version) throw new Error(`bridge manifest version mismatch: ${m.version} !== ${version}`);
  const setup = setupName(flavour, version);
  const stableUrl = `${BASE}/stable/${version}/${setup}`;
  const alphaUrl = `${BASE}/alpha/${version}/${setup}`;
  const platforms: Record<string, { signature: string; url: string }> = {};
  for (const [k, entry] of Object.entries(m.platforms)) {
    if (entry.url !== stableUrl) throw new Error(`unexpected stable manifest url ${entry.url}`);
    platforms[k] = { signature: entry.signature, url: alphaUrl };
  }
  return `${JSON.stringify({ version: m.version, notes: m.notes, pub_date: m.pub_date, platforms }, null, 2)}\n`;
}

export function prepareAlphaBridge(snapDir: string, bridgeDir: string, version: string): Record<string, Buffer> {
  mkdirSync(bridgeDir, { recursive: true });
  const out: Record<string, Buffer> = {};
  for (const flavour of ['plain', 'ai'] as const) {
    const stableRaw = readFileSync(join(snapDir, manifestNameFor('stable', flavour)), 'utf8');
    const alphaRaw = deriveBridgeManifest(stableRaw, version, flavour);
    const alphaName = manifestNameFor('alpha', flavour);
    const bytes = Buffer.from(alphaRaw, 'utf8');
    writeFileSync(join(bridgeDir, alphaName), bytes);
    out[alphaName] = bytes;
  }
  return out;
}

export function plan(dir: string, version: string, opts?: PlanOptions): Step[] {
  const channel = channelFor(version);
  const manifests = channelManifests(channel);
  const endpoints = channelEndpoints(channel);
  const bridge = opts?.bridgeAlpha ?? (channel === 'stable');
  if (bridge && channel !== 'stable') {
    throw new Error(`alpha bridge applies to stable releases only (got ${version})`);
  }
  const files = readdirSync(dir).filter((f) => !manifests.includes(f)).sort();
  const bridgeFiles = bridge
    ? [
        setupName('plain', version),
        `${setupName('plain', version)}.sig`,
        setupName('ai', version),
        `${setupName('ai', version)}.sig`,
      ]
    : [];
  const steps: Step[] = [];
  for (const f of files) {
    steps.push({
      kind: 'put',
      file: join(dir, f),
      key: `${channel}/${version}/${f}`,
      headers: { 'Cache-Control': 'public, max-age=31536000, immutable', 'Content-Type': contentType(f) },
    });
  }
  for (const f of bridgeFiles) {
    steps.push({
      kind: 'put',
      file: join(dir, f),
      key: `alpha/${version}/${f}`,
      headers: { 'Cache-Control': 'public, max-age=31536000, immutable', 'Content-Type': contentType(f) },
    });
  }
  for (const f of files) steps.push({ kind: 'verify', file: join(dir, f), key: `${BASE}/${channel}/${version}/${f}`, headers: {} });
  for (const f of bridgeFiles) steps.push({ kind: 'verify', file: join(dir, f), key: `${BASE}/alpha/${version}/${f}`, headers: {} });
  for (const f of manifests) {
    steps.push({ kind: 'put-manifest', file: join(dir, f), key: f, headers: { 'Cache-Control': 'no-cache', 'Content-Type': 'application/json' } });
    steps.push({ kind: 'verify-mutable', file: join(dir, f), key: endpoints[f], headers: {} });
  }
  if (bridge) {
    const bridgeDir = opts?.bridgeDir ?? dir;
    const alphaEndpoints = channelEndpoints('alpha');
    for (const f of channelManifests('alpha')) {
      steps.push({ kind: 'put-manifest', file: join(bridgeDir, f), key: f, headers: { 'Cache-Control': 'no-cache', 'Content-Type': 'application/json' } });
      steps.push({ kind: 'verify-mutable', file: join(bridgeDir, f), key: alphaEndpoints[f], headers: {} });
    }
  }
  const stubs = STUBS.filter((s) => files.includes(s));
  for (const s of stubs) {
    steps.push({ kind: 'put-root', file: join(dir, s), key: s, headers: { 'Cache-Control': 'no-cache', 'Content-Type': contentType(s) } });
    steps.push({ kind: 'verify-mutable', file: join(dir, s), key: `${BASE}/${s}`, headers: {} });
  }
  return steps;
}

export function rcloneCopyArgs(step: Step, bucket: string): string[] {
  const headerArgs = Object.entries(step.headers).flatMap(([k, v]) => ['--header-upload', `${k}: ${v}`]);
  const extra = step.kind === 'put' ? ['--immutable', '--checksum'] : ['--no-check-dest', '--s3-no-head'];
  return ['copyto', step.file, `R2:${bucket}/${step.key}`, ...headerArgs, ...extra];
}

export function rcloneEnv(envFile: string): NodeJS.ProcessEnv {
  const kv = Object.fromEntries(readFileSync(envFile, 'utf8').split('\n').filter((l) => l.includes('=') && !l.startsWith('#')).map((l) => [l.slice(0, l.indexOf('=')).trim(), l.slice(l.indexOf('=') + 1).trim().replace(/^["']|["']$/g, '')]));
  for (const k of ['CLOUDFLARE_R2_ACCESS_KEY_ID', 'CLOUDFLARE_R2_SECRET_ACCESS_KEY', 'CLOUDFLARE_R2_API_ENDPOINT', 'CLOUDFLARE_R2_BUCKET']) if (!kv[k]) throw new Error(`${envFile} has no ${k}`);
  return {
    RCLONE_CONFIG_R2_TYPE: 's3',
    RCLONE_CONFIG_R2_PROVIDER: 'Cloudflare',
    RCLONE_CONFIG_R2_ACCESS_KEY_ID: kv.CLOUDFLARE_R2_ACCESS_KEY_ID,
    RCLONE_CONFIG_R2_SECRET_ACCESS_KEY: kv.CLOUDFLARE_R2_SECRET_ACCESS_KEY,
    RCLONE_CONFIG_R2_ENDPOINT: kv.CLOUDFLARE_R2_API_ENDPOINT,
    RCLONE_CONFIG_R2_NO_CHECK_BUCKET: 'true',
    KALEM_R2_BUCKET: kv.CLOUDFLARE_R2_BUCKET,
  };
}

function pinnedAndroidCertSha256(): string {
  const script = readFileSync('scripts/sign-android.sh', 'utf8');
  const m = /^certificate_sha256=([0-9a-f]{64})$/m.exec(script);
  if (!m) throw new Error('scripts/sign-android.sh has no pinned certificate_sha256');
  return m[1];
}

function locateAndroidTools(): { apksigner: string; aapt2: string; env: NodeJS.ProcessEnv } {
  let androidHome = process.env.ANDROID_HOME || '';
  let javaHome = process.env.JAVA_HOME || '';
  if (!androidHome || !javaHome) {
    let androidRoot = process.env.KALEM_ANDROID_ROOT || '';
    const label = process.env.KALEM_ANDROID_LABEL || 'kalem-android';
    if (!androidRoot) {
      for (const args of [['-rn', '-o', 'TARGET', '-S', `LABEL=${label}`], ['--fstab', '-rn', '-o', 'TARGET', '-S', `LABEL=${label}`]]) {
        const r = spawnSync('findmnt', args, { encoding: 'utf8' });
        const found = r.stdout?.trim().split(/\s+/)[0];
        if (r.status === 0 && found) {
          androidRoot = found;
          break;
        }
      }
    }
    if (androidRoot) {
      androidHome = androidHome || join(androidRoot, 'sdk');
      javaHome = javaHome || join(androidRoot, 'jdk');
    }
  }
  if (!androidHome || !javaHome) {
    throw new Error('cannot verify .apk: set ANDROID_HOME and JAVA_HOME (or KALEM_ANDROID_ROOT)');
  }
  const toolsDir = join(androidHome, 'build-tools', '36.1.0');
  const apksigner = join(toolsDir, 'apksigner');
  if (!existsSync(apksigner)) throw new Error(`apksigner not found at ${apksigner}`);
  const aapt2 = join(toolsDir, 'aapt2');
  if (!existsSync(aapt2)) throw new Error(`aapt2 not found at ${aapt2}`);
  const env = { ...process.env, JAVA_HOME: javaHome, PATH: `${join(javaHome, 'bin')}:${process.env.PATH ?? ''}` };
  return { apksigner, aapt2, env };
}

function verifyApkWithTools(apkPath: string, version: string): void {
  const expectedCert = pinnedAndroidCertSha256();
  const expectedCode = String(androidVersionCode(version));
  const { apksigner, aapt2, env } = locateAndroidTools();
  const sig = spawnSync(apksigner, ['verify', '--print-certs', apkPath], { env, encoding: 'utf8' });
  if (sig.status !== 0) {
    throw new Error(`apksigner verify failed for ${basename(apkPath)}: ${(sig.stderr || sig.stdout || '').trim()}`);
  }
  const digests = [...sig.stdout.matchAll(/^Signer #\d+ certificate SHA-256 digest:\s*([0-9a-f]{64})$/gm)].map((m) => m[1]);
  if (digests.length !== 1 || digests[0] !== expectedCert) {
    throw new Error(`${basename(apkPath)} signing certificate does not match pinned release digest`);
  }
  const badge = spawnSync(aapt2, ['dump', 'badging', apkPath], { env, encoding: 'utf8' });
  if (badge.status !== 0) throw new Error(`aapt2 dump badging failed for ${basename(apkPath)}`);
  const pkg = /^package:\s+name='([^']+)'\s+versionCode='([^']+)'\s+versionName='([^']+)'/m.exec(badge.stdout);
  if (!pkg || pkg[1] !== 'ink.kalem' || pkg[2] !== expectedCode || pkg[3] !== version) {
    throw new Error(
      `${basename(apkPath)} metadata mismatch (got package=${pkg?.[1] ?? '?'} versionCode=${pkg?.[2] ?? '?'} versionName=${pkg?.[3] ?? '?'}; expected ink.kalem / ${expectedCode} / ${version})`,
    );
  }
}

export function verifyStubProvenance(dir: string, version: string, receiptPath: string, expectedSourceSha: string): void {
  if (!existsSync(receiptPath)) {
    throw new Error(`missing trusted win-stub build receipt at ${receiptPath}`);
  }
  const st = lstatSync(receiptPath);
  if (st.isSymbolicLink() || !st.isFile()) {
    throw new Error(`${receiptPath} is not a regular file`);
  }
  const artifacts = new Map<string, Buffer>([
    ['kalem-installer.exe', readFileSync(join(dir, 'kalem-installer.exe'))],
    ['kalem-ai-installer.exe', readFileSync(join(dir, 'kalem-ai-installer.exe'))],
  ]);
  verifyReceiptBytes(readFileSync(receiptPath), expectedSourceSha, 'win-stub', version, artifacts, receiptPath);
}

function verifyStubsWithScriptAndReceipt(dir: string, version: string, receiptPath: string): void {
  const r = spawnSync('bash', ['scripts/build-stub-win.sh', '--verify', '--dest', dir], { encoding: 'utf8' });
  if (r.status !== 0) {
    throw new Error(`stub verification failed: ${(r.stderr || r.stdout || '').trim()}`);
  }
  verifyStubProvenance(dir, version, receiptPath, sourceSha256('.'));
}

export interface LiveManifestResponse {
  status: number;
  body: Buffer;
}

const defaultManifestFetcher = async (url: string): Promise<LiveManifestResponse> => {
  const res = await fetch(url, { cache: 'no-store', redirect: 'error' });
  return { status: res.status, body: Buffer.from(await res.arrayBuffer()) };
};

export async function assertMonotonicLiveChannel(
  version: string,
  localManifests: Record<string, Buffer>,
  allowDowngrade: boolean,
  fetcher: (url: string) => Promise<LiveManifestResponse> = defaultManifestFetcher,
  channel: Channel = channelFor(version),
): Promise<void> {
  const endpoints = channelEndpoints(channel);
  for (const [mName, endpoint] of Object.entries(endpoints)) {
    const res = await fetcher(endpoint);
    if (res.status === 404) continue;
    if (res.status !== 200) throw new Error(`could not read live manifest ${endpoint} (HTTP ${res.status})`);
    const raw = res.body.toString('utf8');
    assertNoDuplicateJsonKeys(raw, endpoint);
    const live = JSON.parse(raw) as { version?: unknown };
    if (typeof live.version !== 'string' || !SEMVER_RE.test(live.version)) {
      throw new Error(`live manifest ${endpoint} has invalid or missing version`);
    }
    const cmp = compareSemver(version, live.version);
    if (cmp < 0 && !allowDowngrade) {
      throw new Error(`live ${endpoint} is already at ${live.version} (> ${version}); pass --allow-downgrade to override`);
    }
    if (cmp === 0) {
      const localBytes = localManifests[mName];
      const liveHash = createHash('sha256').update(res.body).digest('hex');
      const localHash = localBytes ? createHash('sha256').update(localBytes).digest('hex') : '';
      if (liveHash !== localHash && !allowDowngrade) {
        throw new Error(`live ${endpoint} is already at ${live.version} with different content; pass --allow-downgrade to override`);
      }
    }
  }
}

export async function shouldBridgeAlpha(
  version: string,
  bridgeManifests: Record<string, Buffer>,
  allowDowngrade: boolean,
  fetcher: (url: string) => Promise<LiveManifestResponse> = defaultManifestFetcher,
): Promise<boolean> {
  if (channelFor(version) !== 'stable') return false;
  const endpoints = channelEndpoints('alpha');
  const states: ('ahead' | 'ready')[] = [];
  for (const [mName, endpoint] of Object.entries(endpoints)) {
    const res = await fetcher(endpoint);
    if (res.status === 404) {
      states.push('ready');
      continue;
    }
    if (res.status !== 200) throw new Error(`could not read live manifest ${endpoint} (HTTP ${res.status})`);
    const raw = res.body.toString('utf8');
    assertNoDuplicateJsonKeys(raw, endpoint);
    const live = JSON.parse(raw) as { version?: unknown };
    if (typeof live.version !== 'string' || !SEMVER_RE.test(live.version)) {
      throw new Error(`live manifest ${endpoint} has invalid or missing version`);
    }
    const cmp = compareSemver(version, live.version);
    if (cmp < 0) {
      states.push('ahead');
    } else if (cmp === 0) {
      const localBytes = bridgeManifests[mName];
      const liveHash = createHash('sha256').update(res.body).digest('hex');
      const localHash = localBytes ? createHash('sha256').update(localBytes).digest('hex') : '';
      if (liveHash !== localHash && !allowDowngrade) {
        throw new Error(`live ${endpoint} is already at ${live.version} with different content; pass --allow-downgrade to override`);
      }
      states.push('ready');
    } else {
      states.push('ready');
    }
  }
  const aheadCount = states.filter((s) => s === 'ahead').length;
  if (aheadCount === 0) return true;
  if (aheadCount === states.length) return false;
  throw new Error(`live alpha manifests are inconsistent relative to ${version} (one ahead, one not); inspect live alpha.json and alpha-ai.json`);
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

export function acquirePublishLock(lockPath: string): () => void {
  mkdirSync(dirname(lockPath), { recursive: true });
  const holder = `${lockPath}.${process.pid}.${Date.now()}`;
  const content = `${process.pid}\n`;
  writeFileSync(holder, content, { mode: 0o600 });
  const tryLink = (): boolean => {
    try {
      linkSync(holder, lockPath);
      return true;
    } catch (e) {
      if ((e as NodeJS.ErrnoException).code !== 'EEXIST') throw e;
      return false;
    }
  };
  try {
    if (!tryLink()) {
      let existingPid = NaN;
      try {
        existingPid = Number.parseInt(readFileSync(lockPath, 'utf8').trim(), 10);
      } catch {
        existingPid = NaN;
      }
      if (isPidAlive(existingPid)) {
        throw new Error(`another release upload is already in progress (pid ${existingPid}, ${lockPath})`);
      }
      try {
        unlinkSync(lockPath);
      } catch {
        if (existsSync(lockPath)) existingPid = NaN;
      }
      if (!tryLink()) {
        throw new Error(`another release upload is already in progress (${lockPath})`);
      }
    }
  } finally {
    rmSync(holder, { force: true });
  }
  return () => {
    try {
      if (readFileSync(lockPath, 'utf8') === content) unlinkSync(lockPath);
    } catch {
      return;
    }
  };
}

function snapshotReleaseDir(dir: string): { root: string; snap: string } {
  const root = mkdtempSync(join(tmpdir(), 'kalem-upload-snap-'));
  const snap = join(root, basename(dir));
  try {
    mkdirSync(snap, { recursive: true });
    for (const name of readdirSync(dir)) {
      const src = join(dir, name);
      const st = lstatSync(src);
      if (st.isSymbolicLink() || !st.isFile()) throw new Error(`${src} is not a regular file`);
      copyFileSync(src, join(snap, name));
    }
    return { root, snap };
  } catch (e) {
    rmSync(root, { recursive: true, force: true });
    throw e;
  }
}

export function parseArgs(argv: string[]): ParsedArgs {
  let dir = '';
  let go = false;
  let allowDowngrade = false;
  let noAlphaBridge = false;
  let stubReceiptPath = join(WIN_DEST, 'stub', RECEIPT_NAME);
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--go') {
      go = true;
    } else if (a === '--allow-downgrade') {
      allowDowngrade = true;
    } else if (a === '--no-alpha-bridge') {
      noAlphaBridge = true;
    } else if (a === '--stub-receipt') {
      const val = argv[++i];
      if (!val || val.startsWith('--')) throw new Error('--stub-receipt requires a path');
      stubReceiptPath = val;
    } else if (a.startsWith('--stub-receipt=')) {
      const val = a.slice('--stub-receipt='.length);
      if (!val) throw new Error('--stub-receipt requires a path');
      stubReceiptPath = val;
    } else if (a.startsWith('--')) {
      throw new Error(`unknown argument: ${a}`);
    } else if (!dir) {
      dir = a;
    } else {
      throw new Error(`unexpected argument: ${a}`);
    }
  }
  return { dir, go, allowDowngrade, noAlphaBridge, stubReceiptPath };
}

async function main(argv: string[]): Promise<number> {
  const { dir, go, allowDowngrade, noAlphaBridge, stubReceiptPath } = parseArgs(argv);
  if (!dir || !existsSync(dir)) throw new Error('give the release folder (<out>/<version>)');
  const real = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')).plugins.updater.pubkey as string;
  const tests = ['test', 'foreign'].map((k) => readFileSync(`src-tauri/tests/fixtures/update/${k}.key.pub`, 'utf8').trim());
  const { root: snapRoot, snap } = snapshotReleaseDir(dir);
  try {
    const version = check(snap, real, tests, {
      verifyStubs: (d, v) => verifyStubsWithScriptAndReceipt(d, v, stubReceiptPath),
      verifyApk: verifyApkWithTools,
    });
    const channel = channelFor(version);
    const manifests = channelManifests(channel);
    const localManifests = Object.fromEntries(manifests.map((m) => [m, readFileSync(join(snap, m))]));
    const bridgeDir = join(snapRoot, 'bridge');
    let bridgeAlpha = channel === 'stable' && !noAlphaBridge;
    const bridgeManifests = bridgeAlpha ? prepareAlphaBridge(snap, bridgeDir, version) : {};
    if (!go) {
      const steps = plan(snap, version, { bridgeAlpha, bridgeDir });
      for (const s of steps) console.log(`${s.kind.padEnd(14)} ${s.key}${Object.keys(s.headers).length ? `  (${Object.entries(s.headers).map(([k, v]) => `${k}: ${v}`).join('; ')})` : ''}`);
      console.log(`dry run: ${steps.length} steps for ${version} (${channel}${bridgeAlpha ? ' + alpha bridge, subject to live alpha check' : ''}); nothing was sent (add --go, with the user's go-ahead)`);
      return 0;
    }
    await assertMonotonicLiveChannel(version, localManifests, allowDowngrade, defaultManifestFetcher, channel);
    if (bridgeAlpha) {
      bridgeAlpha = await shouldBridgeAlpha(version, bridgeManifests, allowDowngrade, defaultManifestFetcher);
      if (!bridgeAlpha) console.log(`alpha channel is already ahead of ${version}; skipping automatic alpha bridge`);
    }
    const steps = plan(snap, version, { bridgeAlpha, bridgeDir });
    for (const s of steps) console.log(`${s.kind.padEnd(14)} ${s.key}${Object.keys(s.headers).length ? `  (${Object.entries(s.headers).map(([k, v]) => `${k}: ${v}`).join('; ')})` : ''}`);
    const rl = createInterface({ input: process.stdin, output: process.stdout });
    let smoke = '';
    let typed = '';
    try {
      smoke = (await rl.question('Hand QA smoke passed (docs/release/hand-qa-smoke.md)? [y/N]: ')).trim().toLowerCase();
      if (smoke !== 'y' && smoke !== 'yes') throw new Error('hand QA smoke not confirmed: nothing was sent');
      typed = (await rl.question(`Type the version to upload (${version}): `)).trim();
    } finally {
      rl.close();
    }
    if (typed !== version) throw new Error('the typed version differs: nothing was sent');
    const env = { ...process.env, ...rcloneEnv(join(homedir(), '.config/kalem/release.env')) };
    const bucket = env.KALEM_R2_BUCKET as string;
    const rclone = (args: string[]) => {
      const r = spawnSync('rclone', args, { env, stdio: ['ignore', 'inherit', 'inherit'] });
      if (r.status !== 0) throw new Error(`rclone ${args[0]} failed (exit ${r.status})`);
    };
    const lockPath = join(homedir(), '.cache', 'kalem-check-m1', 'release-upload.lock');
    const releaseLock = acquirePublishLock(lockPath);
    try {
      const mutableAttempted: string[] = [];
      const mutableVerified: string[] = [];
      const alphaBridgeManifests = new Set(channelManifests('alpha'));
      const alphaBridgeUrls = new Set(Object.values(channelEndpoints('alpha')));
      let checkedUnderLock = false;
      let checkedBeforeAlphaBridge = false;
      let skipAlphaBridge = false;
      for (const s of steps) {
        const isAlphaBridgeStep =
          bridgeAlpha &&
          ((s.kind === 'put-manifest' && alphaBridgeManifests.has(s.key)) ||
            (s.kind === 'verify-mutable' && alphaBridgeUrls.has(s.key)));
        if (isAlphaBridgeStep && skipAlphaBridge) continue;
        const isMutable = s.kind === 'put-manifest' || s.kind === 'put-root' || s.kind === 'verify-mutable';
        if (isMutable && !checkedUnderLock) {
          await assertMonotonicLiveChannel(version, localManifests, allowDowngrade, defaultManifestFetcher, channel);
          if (bridgeAlpha) {
            const stillBridge = await shouldBridgeAlpha(version, bridgeManifests, allowDowngrade, defaultManifestFetcher);
            if (!stillBridge) {
              console.log(`live alpha advanced past ${version} before manifests were published; skipping alpha bridge`);
              skipAlphaBridge = true;
            }
          }
          checkedUnderLock = true;
        }
        if (isAlphaBridgeStep && !checkedBeforeAlphaBridge) {
          const stillBridge = await shouldBridgeAlpha(version, bridgeManifests, allowDowngrade, defaultManifestFetcher);
          checkedBeforeAlphaBridge = true;
          if (!stillBridge) {
            console.log(`live alpha advanced past ${version} after stable was published; skipping alpha bridge`);
            skipAlphaBridge = true;
            continue;
          }
        }
        try {
          if (s.kind === 'verify' || s.kind === 'verify-mutable') {
            const res = await fetch(s.key, { cache: 'no-store', redirect: 'error' });
            const hash = createHash('sha256').update(Buffer.from(await res.arrayBuffer())).digest('hex');
            const want = createHash('sha256').update(readFileSync(s.file)).digest('hex');
            const cc = res.headers.get('cache-control') ?? '';
            if (!res.ok || hash !== want) {
              throw new Error(`read-back of ${s.key} doesn't match (HTTP ${res.status})`);
            }
            if (s.kind === 'verify-mutable' && !hasCacheControlDirective(cc, 'no-cache')) {
              throw new Error(`served Cache-Control for ${s.key} is "${cc}" (missing no-cache directive)`);
            }
            if (s.kind === 'verify-mutable') mutableVerified.push(s.key);
            continue;
          }
          if (s.kind === 'put-manifest' || s.kind === 'put-root') mutableAttempted.push(s.key);
          rclone(rcloneCopyArgs(s, bucket));
        } catch (err) {
          if (isMutable) {
            throw new Error(
              `step ${s.kind} ${s.key} failed: ${(err as Error).message} `
                + `(mutable attempted: ${mutableAttempted.join(', ') || 'none'}; `
                + `verified: ${mutableVerified.join(', ') || 'none'}; re-run to resume)`,
            );
          }
          throw new Error(`step ${s.kind} ${s.key} failed: ${(err as Error).message} (manifests NOT uploaded)`);
        }
      }
      console.log(`uploaded ${version}`);
      return 0;
    } finally {
      releaseLock();
    }
  } finally {
    rmSync(snapRoot, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  main(process.argv.slice(2)).then(
    (code) => process.exit(code),
    (e) => {
      console.error(`release-upload: ${(e as Error).message}`);
      process.exit(1);
    },
  );
}
