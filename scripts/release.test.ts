import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

import { archPkgver } from './arch-version';
import { RECEIPT_NAME, sha256Bytes } from './build-receipt';
import { AI_ENDPOINT, ARCH_DEST, type ArchMeta, archPkgName, CHANNEL, channelFor, debName, endpointFor, LINUX_DEST, manifest, manifestName, manifestNameFor, packagedMatchesLoose, parsePkginfo, PLAIN_ENDPOINT, productVersionIn, readArchPkginfo, type ReuseDeps, type ReuseInput, setupName, sha256sums, sign, signerEnv, verifyMinisign, verifyReusedFlavours, WIN_DEST, type Spawn } from './release';

const F = 'src-tauri/tests/fixtures/update';
const pub = () => readFileSync(`${F}/test.key.pub`, 'utf8');
const fixture = (c: string, n: string) => ({ bytes: readFileSync(`${F}/blobs/${c}/${n}`), sig: readFileSync(`${F}/blobs/${c}/${n}.sig`, 'utf8') });

function align4(n: number): number {
  return (n + 3) & ~3;
}

function vsNode(key: string, value: Buffer, wType: number, children: Buffer[] = []): Buffer {
  const keyBuf = Buffer.from(`${key}\0`, 'utf16le');
  const valOff = align4(6 + keyBuf.length);
  const childParts: Buffer[] = [];
  let cursor = align4(valOff + value.length);
  for (const child of children) {
    const pad = align4(cursor) - cursor;
    if (pad > 0) childParts.push(Buffer.alloc(pad));
    childParts.push(child);
    cursor += pad + child.length;
  }
  const totalLen = cursor;
  const out = Buffer.alloc(totalLen);
  out.writeUInt16LE(totalLen, 0);
  out.writeUInt16LE(wType === 1 ? value.length / 2 : value.length, 2);
  out.writeUInt16LE(wType, 4);
  keyBuf.copy(out, 6);
  value.copy(out, valOff);
  let p = align4(valOff + value.length);
  for (const part of childParts) {
    part.copy(out, p);
    p += part.length;
  }
  return out;
}

function vsResource(version: string, terminated = true, extraVersions: string[] = []): Buffer {
  const mkEntry = (v: string, term: boolean) => vsNode('ProductVersion', Buffer.from(term ? `${v}\0` : v, 'utf16le'), 1);
  const table = vsNode('040904b0', Buffer.alloc(0), 1, [mkEntry(version, terminated), ...extraVersions.map((v) => mkEntry(v, true))]);
  const sfi = vsNode('StringFileInfo', Buffer.alloc(0), 1, [table]);
  return vsNode('VS_VERSION_INFO', Buffer.alloc(52), 0, [sfi]);
}

function makePeWithRtVersion(rtBlob: Buffer | null, rawRsrcBytes?: Buffer, bodyTail: Buffer = Buffer.alloc(0)): Buffer {
  const peOff = 0x80;
  const optSize = 0xf0;
  const secOff = peOff + 24 + optSize;
  const rsrcRawPtr = 0x400;
  const rsrcRva = 0x2000;
  let rsrcPayload: Buffer;
  if (rawRsrcBytes) {
    rsrcPayload = rawRsrcBytes;
  } else if (rtBlob) {
    const dir0 = 0;
    const dir1 = 24;
    const dir2 = 48;
    const dataEntry = 72;
    const blobOff = 88;
    rsrcPayload = Buffer.alloc(blobOff + rtBlob.length);
    rsrcPayload.writeUInt16LE(1, dir0 + 14);
    rsrcPayload.writeUInt32LE(16, dir0 + 16);
    rsrcPayload.writeUInt32LE((0x80000000 | dir1) >>> 0, dir0 + 20);
    rsrcPayload.writeUInt16LE(1, dir1 + 14);
    rsrcPayload.writeUInt32LE(1, dir1 + 16);
    rsrcPayload.writeUInt32LE((0x80000000 | dir2) >>> 0, dir1 + 20);
    rsrcPayload.writeUInt16LE(1, dir2 + 14);
    rsrcPayload.writeUInt32LE(0x0409, dir2 + 16);
    rsrcPayload.writeUInt32LE(dataEntry, dir2 + 20);
    rsrcPayload.writeUInt32LE(rsrcRva + blobOff, dataEntry);
    rsrcPayload.writeUInt32LE(rtBlob.length, dataEntry + 4);
    rtBlob.copy(rsrcPayload, blobOff);
  } else {
    rsrcPayload = Buffer.alloc(16);
  }
  const rsrcRawSize = Math.max(0x200, Math.ceil(rsrcPayload.length / 0x200) * 0x200);
  const header = Buffer.alloc(rsrcRawPtr);
  header.write('MZ', 0, 'ascii');
  header.writeUInt32LE(peOff, 0x3c);
  header.write('PE\0\0', peOff, 'ascii');
  header.writeUInt16LE(1, peOff + 6);
  header.writeUInt16LE(optSize, peOff + 20);
  const optOff = peOff + 24;
  header.writeUInt16LE(0x20b, optOff);
  const ddOff = optOff + 112;
  header.writeUInt32LE(rsrcRva, ddOff + 16);
  header.writeUInt32LE(rsrcPayload.length, ddOff + 20);
  header.write('.rsrc\0\0\0', secOff, 'ascii');
  header.writeUInt32LE(rsrcPayload.length, secOff + 8);
  header.writeUInt32LE(rsrcRva, secOff + 12);
  header.writeUInt32LE(rsrcRawSize, secOff + 16);
  header.writeUInt32LE(rsrcRawPtr, secOff + 20);
  const rsrc = Buffer.alloc(rsrcRawSize);
  rsrcPayload.copy(rsrc, 0);
  return Buffer.concat([header, rsrc, bodyTail]);
}

function makePe(rtBlob: Buffer, bodyTail: Buffer = Buffer.alloc(0)): Buffer {
  return makePeWithRtVersion(rtBlob, undefined, bodyTail);
}

describe('release', () => {
  it('verifies minisign signatures the way the updater does', () => {
    const a = fixture('plain-a2', 'kalem_0.1.0-alpha.2_x64-setup.exe');
    const v = verifyMinisign(pub(), a.sig, a.bytes);
    expect(v.ok).toBe(true);
    expect(v.trusted).toMatchObject({ file: 'kalem_0.1.0-alpha.2_x64-setup.exe', version: '0.1.0-alpha.2' });
    const flipped = Buffer.from(a.bytes);
    flipped[0] ^= 0x20;
    expect(verifyMinisign(pub(), a.sig, flipped).ok).toBe(false);
    expect(verifyMinisign(readFileSync(`${F}/foreign.key.pub`, 'utf8'), a.sig, a.bytes).ok).toBe(false);
    const f = fixture('foreign-a2', 'kalem_0.1.0-alpha.2_x64-setup.exe');
    expect(verifyMinisign(pub(), f.sig, f.bytes).ok).toBe(false);
    const n = fixture('nover-a2', 'kalem_0.1.0-alpha.2_x64-setup.exe');
    expect(verifyMinisign(pub(), n.sig, n.bytes).trusted.version).toBeUndefined();
  });

  it('writes the manifest exactly, per flavour', () => {
    const m = (flavour: 'plain' | 'ai') => JSON.parse(manifest({ flavour, version: '0.1.0-alpha.2', base: 'https://dl.kalem.ink/', signature: 'SIG\n', notes: 'n'.repeat(2500), pubDate: '2026-10-27T00:00:00Z' }));
    const plain = m('plain');
    expect(plain.version).toBe('0.1.0-alpha.2');
    expect(plain.notes).toHaveLength(2000);
    expect(plain.platforms['windows-x86_64-nsis']).toEqual({ signature: 'SIG', url: 'https://dl.kalem.ink/alpha/0.1.0-alpha.2/kalem_0.1.0-alpha.2_x64-setup.exe' });
    expect(plain.platforms['windows-x86_64']).toEqual(plain.platforms['windows-x86_64-nsis']);
    expect(JSON.stringify(plain)).not.toContain('kalem-ai_');
    expect(m('ai').platforms['windows-x86_64-nsis'].url).toContain('/kalem-ai_0.1.0-alpha.2_x64-setup.exe');
    expect(setupName('ai', '1.0.0')).toBe('kalem-ai_1.0.0_x64-setup.exe');
  });

  it('derives alpha for prereleases and stable for clean versions, and builds matching endpoints and manifest URLs', () => {
    expect(channelFor('0.1.0-alpha.3')).toBe('alpha');
    expect(channelFor('0.2.0-beta.1')).toBe('alpha');
    expect(channelFor('0.2.0-rc.1')).toBe('alpha');
    expect(channelFor('0.2.0')).toBe('stable');
    expect(channelFor('0.2.0+build-1')).toBe('stable');
    expect(endpointFor('alpha', 'plain')).toBe('https://updates.kalem.ink/alpha.json');
    expect(endpointFor('alpha', 'ai')).toBe('https://updates.kalem.ink/alpha-ai.json');
    expect(endpointFor('stable', 'plain')).toBe('https://updates.kalem.ink/stable.json');
    expect(endpointFor('stable', 'ai')).toBe('https://updates.kalem.ink/stable-ai.json');
    expect([manifestNameFor('alpha', 'plain'), manifestNameFor('alpha', 'ai')]).toEqual(['alpha.json', 'alpha-ai.json']);
    expect([manifestNameFor('stable', 'plain'), manifestNameFor('stable', 'ai')]).toEqual(['stable.json', 'stable-ai.json']);
    const repoVer = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')).version as string;
    expect(CHANNEL).toBe(channelFor(repoVer));
    expect(PLAIN_ENDPOINT).toBe(endpointFor(CHANNEL, 'plain'));
    expect(AI_ENDPOINT).toBe(endpointFor(CHANNEL, 'ai'));
    expect([manifestName('plain'), manifestName('ai')]).toEqual([manifestNameFor(CHANNEL, 'plain'), manifestNameFor(CHANNEL, 'ai')]);
    for (const version of ['0.1.0-alpha.3', '0.1.0-beta.1', '0.1.0-rc.1']) {
      const body = JSON.parse(manifest({ flavour: 'plain', version, base: 'https://dl.kalem.ink', signature: 'SIG', notes: 'n', pubDate: '2026-10-27T00:00:00Z' })) as { platforms: Record<string, { url: string }> };
      const url = body.platforms['windows-x86_64-nsis'].url;
      expect(url, version).toBe(`https://dl.kalem.ink/alpha/${version}/kalem_${version}_x64-setup.exe`);
    }
    const stableBody = JSON.parse(manifest({ flavour: 'plain', version: '0.2.0', base: 'https://dl.kalem.ink', signature: 'SIG', notes: 'n', pubDate: '2027-01-03T00:00:00Z' })) as { platforms: Record<string, { url: string }> };
    expect(stableBody.platforms['windows-x86_64-nsis'].url).toBe('https://dl.kalem.ink/stable/0.2.0/kalem_0.2.0_x64-setup.exe');
    const bridgedBody = JSON.parse(manifest({ flavour: 'plain', version: '0.2.0', channel: 'alpha', base: 'https://dl.kalem.ink', signature: 'SIG', notes: 'n', pubDate: '2027-01-03T00:00:00Z' })) as { platforms: Record<string, { url: string }> };
    expect(bridgedBody.platforms['windows-x86_64-nsis'].url).toBe('https://dl.kalem.ink/alpha/0.2.0/kalem_0.2.0_x64-setup.exe');
  });

  it('writes SHA256SUMS in sha256sum format, sorted', () => {
    expect(sha256sums([{ name: 'b', bytes: Buffer.from('') }, { name: 'a', bytes: Buffer.from('abc') }])).toBe(
      'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  a\ne3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  b\n',
    );
  });

  it('reads UTF-16 ProductVersion strictly from PE RT_VERSION VS_VERSION_INFO', () => {
    expect(productVersionIn(makePe(vsResource('0.1.0-alpha.1')))).toBe('0.1.0-alpha.1');
    expect(productVersionIn(makePeWithRtVersion(null, vsResource('0.1.0-alpha.1')))).toBeNull();
    expect(productVersionIn(makePeWithRtVersion(null, undefined, vsResource('0.1.0-alpha.1')))).toBeNull();
    expect(productVersionIn(makePe(vsResource('0.1.0-alpha.1', false)))).toBeNull();
    expect(productVersionIn(makePe(vsResource('0.1.0-alpha.1', true, ['0.1.0-alpha.2'])))).toBeNull();
    expect(productVersionIn(Buffer.from('MZ nothing'))).toBeNull();
  });

  it('binds packaged binaries to loose binaries up to the 3-byte Tauri bundle-type patch only', () => {
    const loose = Buffer.from('prefix BUNDLE_TYPE_VAR_UNK suffix');
    const nsis = Buffer.from('prefix BUNDLE_TYPE_VAR_NSS suffix');
    const deb = Buffer.from('prefix BUNDLE_TYPE_VAR_DEB suffix');
    const tampered = Buffer.from('prefiX BUNDLE_TYPE_VAR_NSS suffix');
    expect(packagedMatchesLoose(loose, nsis, 'nsis')).toBe(true);
    expect(packagedMatchesLoose(loose, deb, 'deb')).toBe(true);
    expect(packagedMatchesLoose(loose, deb, 'nsis')).toBe(false);
    expect(packagedMatchesLoose(loose, tampered, 'nsis')).toBe(false);
  });

  it('never lets the key or its password reach an argument, the output or the child env (canary)', () => {
    const CANARY_KEY = 'CANARY-KEY-3f9a1c';
    const CANARY_PW = 'CANARY-PW-77e2b0';
    const calls: { cmd: string; args: string[]; env: NodeJS.ProcessEnv; stdio: unknown }[] = [];
    const spy: Spawn = (cmd, args, opts) => {
      calls.push({ cmd, args, env: opts.env as NodeJS.ProcessEnv, stdio: opts.stdio });
      return { status: 0 };
    };
    const env = { PATH: '/usr/bin', TAURI_SIGNING_PRIVATE_KEY: CANARY_KEY, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: CANARY_PW, TAURI_CONFIG: '{}' };
    sign(spy, '/home/me/.config/kalem/updater.key', '/x/kalem_1.0.0_x64-setup.exe', '1.0.0', { testKey: false, stdinIsTTY: true, env });
    const seen = JSON.stringify(calls);
    expect(seen).not.toContain(CANARY_KEY);
    expect(seen).not.toContain(CANARY_PW);
    expect(Object.keys(calls[0].env).filter((k) => /^TAURI_SIGNING_|^TAURI_CONFIG$/.test(k))).toEqual([]);
    expect(calls[0].args).not.toContain('-p');
    expect(calls[0].args).not.toContain('--password');
    expect((calls[0].stdio as unknown[])[0]).toBe('inherit');
    sign(spy, `${F}/test.key`, '/x/a.exe', '1.0.0', { testKey: true, stdinIsTTY: false, env });
    expect(calls[1].env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD).toBe('');
    expect(calls[1].env.TAURI_SIGNING_PRIVATE_KEY).toBeUndefined();
    expect(signerEnv(env, false)).toEqual({ PATH: '/usr/bin' });
  });

  it('the CLI never prints a key file it reads, nor a password in the environment (canary, real process)', () => {
    const dir = mkdtempSync(join(tmpdir(), 'kalem-canary-'));
    try {
      const CANARY = 'CANARY-SECRET-9d41f7';
      const key = join(dir, 'updater.key');
      writeFileSync(key, `${CANARY}\n${CANARY}\n`);
      const version = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')).version as string;
      const r = spawnSync('bun', ['scripts/release.ts', '--version', version, '--key', key, '--dry-run'], {
        encoding: 'utf8',
        env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: CANARY },
      });
      expect(r.status).toBe(1);
      expect(`${r.stdout}${r.stderr}`).toContain('is not a Tauri minisign secret key');
      expect(`${r.stdout}${r.stderr}`).not.toContain(CANARY);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it('refuses the real key without a terminal', () => {
    const spy: Spawn = () => ({ status: 0 });
    expect(() => sign(spy, 'k', 'f', '1.0.0', { testKey: false, stdinIsTTY: false, env: {} })).toThrow(/terminal/);
  });
});

describe('--reuse-flavours', () => {
  const V = '0.1.0-alpha.6';
  const V_PLAIN_EP = endpointFor(channelFor(V), 'plain');
  const V_AI_EP = endpointFor(channelFor(V), 'ai');
  const SRC_HASH = 'a'.repeat(64);
  const REAL = readFileSync('src-tauri/tauri.conf.json', 'utf8').match(/"pubkey": "([^"]+)"/)?.[1] ?? '';
  const TEST_PUBS = [readFileSync(`${F}/test.key.pub`, 'utf8'), readFileSync(`${F}/foreign.key.pub`, 'utf8')];
  const winApp = (endpoint: string, v = V) => makePe(vsResource(v), Buffer.from(` BUNDLE_TYPE_VAR_UNK ${REAL} ${endpoint} `));
  const winSetup = (v = V) => makePe(vsResource(v), Buffer.from(' nsis '));
  const linApp = (endpoint: string) => Buffer.from(`ELF BUNDLE_TYPE_VAR_UNK ${REAL} ${endpoint}`);
  const patchBundle = (buf: Buffer, to: 'NSS' | 'DEB') => Buffer.from(buf.toString('latin1').replace('BUNDLE_TYPE_VAR_UNK', `BUNDLE_TYPE_VAR_${to}`), 'latin1');
  const w = (f: string, n: string) => join(WIN_DEST, f, n);
  const l = (f: string, n: string) => join(LINUX_DEST, f, n);
  const ar = (f: string, n: string) => join(ARCH_DEST, f, n);
  const ARCH_PKGVER = `${archPkgver(V)}-1`;

  function makeReceipt(kind: string, entries: [string, Buffer][], source = SRC_HASH, version = V): Buffer {
    const artifacts: Record<string, string> = {};
    for (const [name, buf] of entries) artifacts[name] = sha256Bytes(buf);
    return Buffer.from(JSON.stringify({ schema: 1, kind, version, source_sha256: source, artifacts }));
  }

  function goodWorld() {
    const plainWinExe = winApp(V_PLAIN_EP);
    const plainWinSetup = winSetup(V);
    const aiWinExe = winApp(V_AI_EP);
    const aiWinMcp = Buffer.from('MZ mcp');
    const aiWinSetup = winSetup(V);
    const plainLinBin = linApp(V_PLAIN_EP);
    const plainLinDeb = Buffer.from('!<arch>\n plain');
    const aiLinBin = linApp(V_AI_EP);
    const aiLinMcp = Buffer.from('ELF mcp');
    const aiLinDeb = Buffer.from('!<arch>\n ai');
    const plainArchBin = linApp(V_PLAIN_EP);
    const plainArchPkg = Buffer.concat([Buffer.from([0x28, 0xb5, 0x2f, 0xfd]), Buffer.from('arch-plain')]);
    const aiArchBin = linApp(V_AI_EP);
    const aiArchMcp = Buffer.from('ELF mcp arch');
    const aiArchPkg = Buffer.concat([Buffer.from([0x28, 0xb5, 0x2f, 0xfd]), Buffer.from('arch-ai')]);

    const files = new Map<string, Buffer>([
      [w('plain', 'kalem.exe'), plainWinExe],
      [w('plain', setupName('plain', V)), plainWinSetup],
      [w('plain', RECEIPT_NAME), makeReceipt('win-plain', [['kalem.exe', plainWinExe], [setupName('plain', V), plainWinSetup]])],
      [w('ai', 'kalem.exe'), aiWinExe],
      [w('ai', 'kalem-mcp.exe'), aiWinMcp],
      [w('ai', setupName('ai', V)), aiWinSetup],
      [w('ai', RECEIPT_NAME), makeReceipt('win-ai', [['kalem.exe', aiWinExe], ['kalem-mcp.exe', aiWinMcp], [setupName('ai', V), aiWinSetup]])],
      [l('plain', 'kalem'), plainLinBin],
      [l('plain', debName('plain', V)), plainLinDeb],
      [l('plain', RECEIPT_NAME), makeReceipt('linux-plain', [['kalem', plainLinBin], [debName('plain', V), plainLinDeb]])],
      [l('ai', 'kalem'), aiLinBin],
      [l('ai', 'kalem-mcp'), aiLinMcp],
      [l('ai', debName('ai', V)), aiLinDeb],
      [l('ai', RECEIPT_NAME), makeReceipt('linux-ai', [['kalem', aiLinBin], ['kalem-mcp', aiLinMcp], [debName('ai', V), aiLinDeb]])],
      [ar('plain', 'kalem'), plainArchBin],
      [ar('plain', archPkgName('plain', V)), plainArchPkg],
      [ar('plain', RECEIPT_NAME), makeReceipt('arch-plain', [['kalem', plainArchBin], [archPkgName('plain', V), plainArchPkg]])],
      [ar('ai', 'kalem'), aiArchBin],
      [ar('ai', 'kalem-mcp'), aiArchMcp],
      [ar('ai', archPkgName('ai', V)), aiArchPkg],
      [ar('ai', RECEIPT_NAME), makeReceipt('arch-ai', [['kalem', aiArchBin], ['kalem-mcp', aiArchMcp], [archPkgName('ai', V), aiArchPkg]])],
    ]);

    const nsisPayloads = new Map<string, Buffer[]>([
      [w('plain', setupName('plain', V)), [patchBundle(plainWinExe, 'NSS')]],
      [w('ai', setupName('ai', V)), [patchBundle(aiWinExe, 'NSS'), aiWinMcp]],
    ]);
    const debPayloads = new Map<string, Buffer[]>([
      [l('plain', debName('plain', V)), [patchBundle(plainLinBin, 'DEB')]],
      [l('ai', debName('ai', V)), [patchBundle(aiLinBin, 'DEB'), aiLinMcp]],
    ]);
    const archPayloads = new Map<string, Buffer[]>([
      [ar('plain', archPkgName('plain', V)), [Buffer.from(plainArchBin)]],
      [ar('ai', archPkgName('ai', V)), [Buffer.from(aiArchBin), Buffer.from(aiArchMcp)]],
    ]);
    return { files, nsisPayloads, debPayloads, archPayloads };
  }

  function rebuildReceipts(files: Map<string, Buffer>, source = SRC_HASH, version = V): void {
    const refresh = (dir: string, kind: string, names: string[]) => {
      const entries: [string, Buffer][] = [];
      for (const n of names) {
        const b = files.get(join(dir, n));
        if (!b) return;
        entries.push([n, b]);
      }
      files.set(join(dir, RECEIPT_NAME), makeReceipt(kind, entries, source, version));
    };
    refresh(join(WIN_DEST, 'plain'), 'win-plain', ['kalem.exe', setupName('plain', V)]);
    refresh(join(WIN_DEST, 'ai'), 'win-ai', ['kalem.exe', 'kalem-mcp.exe', setupName('ai', V)]);
    refresh(join(LINUX_DEST, 'plain'), 'linux-plain', ['kalem', debName('plain', V)]);
    refresh(join(LINUX_DEST, 'ai'), 'linux-ai', ['kalem', 'kalem-mcp', debName('ai', V)]);
    refresh(join(ARCH_DEST, 'plain'), 'arch-plain', ['kalem', archPkgName('plain', V)]);
    refresh(join(ARCH_DEST, 'ai'), 'arch-ai', ['kalem', 'kalem-mcp', archPkgName('ai', V)]);
  }

  function setup(opts?: {
    files?: Map<string, Buffer>;
    nsisPayloads?: Map<string, Buffer[]>;
    debPayloads?: Map<string, Buffer[]>;
    archPayloads?: Map<string, Buffer[]>;
    debMeta?: Record<string, { packageName: string; version: string }>;
    archMeta?: Record<string, ArchMeta>;
    symlinks?: Set<string>;
    failing?: string[];
  }) {
    const world = goodWorld();
    const files = opts?.files ?? world.files;
    const nsisPayloads = opts?.nsisPayloads ?? world.nsisPayloads;
    const debPayloads = opts?.debPayloads ?? world.debPayloads;
    const archPayloads = opts?.archPayloads ?? world.archPayloads;
    const symlinks = opts?.symlinks ?? new Set<string>();
    const failing = opts?.failing ?? [];
    const calls: string[][] = [];
    const deps: ReuseDeps = {
      stat: (p) => {
        if (symlinks.has(p)) return { kind: 'symlink' };
        const b = files.get(p);
        return b ? { kind: 'file', size: b.length } : null;
      },
      read: (p) => {
        const b = files.get(p);
        if (!b) throw new Error(`test read of unlisted ${p}`);
        return b;
      },
      run: (cmd, args) => {
        calls.push([cmd, ...args]);
        if (failing.some((f) => args.includes(f))) throw new Error(`${cmd} failed (exit 1)`);
      },
      debMeta: (p) => opts?.debMeta?.[p] ?? { packageName: 'kalem', version: V },
      archMeta: (p) => {
        if (opts?.archMeta?.[p]) return opts.archMeta[p];
        const pkgname = p.includes('kalem-ai_') ? 'kalem-ai' : 'kalem';
        return { pkgname, pkgbase: pkgname, pkgver: ARCH_PKGVER, arch: 'x86_64' };
      },
      readNsisBinaries: (p) => nsisPayloads.get(p) ?? [],
      readDebBinaries: (p) => debPayloads.get(p) ?? [],
      readArchBinaries: (p) => archPayloads.get(p) ?? [],
    };
    const input: ReuseInput = { version: V, pubkey: REAL, testPubkeys: TEST_PUBS, sourceHash: SRC_HASH };
    return { calls, deps, input, files, nsisPayloads, debPayloads, archPayloads };
  }

  it('accepts a complete, clean, receipt-bound set and passes explicit paths to check-noai', () => {
    const { calls, deps, input } = setup();
    expect(REAL).not.toBe('');
    expect(() => verifyReusedFlavours(input, deps)).not.toThrow();
    const scripts = calls.map((c) => c.join(' '));
    expect(scripts.some((c) => /build-(win|linux|arch|stub-win)\.sh/.test(c))).toBe(false);
    expect(scripts).toEqual([
      `bun scripts/check-noai.ts --exe ${w('plain', 'kalem.exe')} --setup ${w('plain', setupName('plain', V))} --ai-exe ${w('ai', 'kalem.exe')} --ai-setup ${w('ai', setupName('ai', V))}`,
      `bun scripts/check-noai.ts --linux --exe ${l('plain', 'kalem')} --setup ${l('plain', debName('plain', V))} --ai-exe ${l('ai', 'kalem')} --ai-setup ${l('ai', debName('ai', V))}`,
      `bun scripts/check-noai.ts --arch --exe ${ar('plain', 'kalem')} --setup ${ar('plain', archPkgName('plain', V))} --ai-exe ${ar('ai', 'kalem')} --ai-setup ${ar('ai', archPkgName('ai', V))}`,
    ]);
  });

  it('with --skip-linux or --skip-arch, needs and checks only the enabled targets', () => {
    const world = goodWorld();
    for (const p of [...world.files.keys()]) if (p.startsWith(LINUX_DEST)) world.files.delete(p);
    const a = setup(world);
    expect(() => verifyReusedFlavours({ ...a.input, skipLinux: true }, a.deps)).not.toThrow();
    expect(a.calls.map((c) => c.join(' ')).some((c) => c.includes('--linux'))).toBe(false);
    expect(a.calls.map((c) => c.join(' ')).some((c) => c.includes('--arch'))).toBe(true);

    const noArch = goodWorld();
    for (const p of [...noArch.files.keys()]) if (p.startsWith(ARCH_DEST)) noArch.files.delete(p);
    const b = setup(noArch);
    expect(() => verifyReusedFlavours({ ...b.input, skipArch: true }, b.deps)).not.toThrow();
    expect(b.calls.map((c) => c.join(' ')).some((c) => c.includes('--arch'))).toBe(false);
    expect(b.calls.map((c) => c.join(' ')).some((c) => c.includes('--linux'))).toBe(true);
  });

  it('refuses --overlay and --test-key before looking at any file', () => {
    const { calls, deps, input } = setup({ files: new Map() });
    expect(() => verifyReusedFlavours({ ...input, overlay: 'test' }, deps)).toThrow(/refuses --overlay test/);
    expect(() => verifyReusedFlavours({ ...input, testKey: true }, deps)).toThrow(/refuses --test-key/);
    expect(calls).toEqual([]);
  });

  it('the CLI refuses --reuse-flavours with --overlay test or --test-key before the dry run', () => {
    const overlayRun = spawnSync('bun', ['scripts/release.ts', '--version', '0.0.1-updatetest.1', '--test-key', '--overlay', 'test', '--reuse-flavours', '--dry-run'], { encoding: 'utf8' });
    expect(overlayRun.status).toBe(1);
    expect(overlayRun.stderr).toContain('refuses --overlay test');

    const version = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')).version as string;
    const testKeyRun = spawnSync('bun', ['scripts/release.ts', '--version', version, '--test-key', '--reuse-flavours', '--dry-run'], { encoding: 'utf8' });
    expect(testKeyRun.status).toBe(1);
    expect(testKeyRun.stderr).toContain('refuses --test-key');
  });

  it.each([
    ['the plain setup', w('plain', setupName('plain', V))],
    ['the AI MCP exe', w('ai', 'kalem-mcp.exe')],
    ['the plain receipt', w('plain', RECEIPT_NAME)],
    ['the AI .deb', l('ai', debName('ai', V))],
    ['the Linux plain binary', l('plain', 'kalem')],
    ['the AI Arch package', ar('ai', archPkgName('ai', V))],
    ['the Arch plain binary', ar('plain', 'kalem')],
  ])('fails closed when %s is missing, empty, or a symlink', (_, path) => {
    const missing = goodWorld();
    missing.files.delete(path);
    const a = setup(missing);
    expect(() => verifyReusedFlavours(a.input, a.deps)).toThrow(`${path} is missing`);
    const empty = goodWorld();
    empty.files.set(path, Buffer.alloc(0));
    const b = setup(empty);
    expect(() => verifyReusedFlavours(b.input, b.deps)).toThrow(`${path} is empty`);
    const linked = setup({ symlinks: new Set([path]) });
    expect(() => verifyReusedFlavours(linked.input, linked.deps)).toThrow(`${path} is a symlink`);
  });

  it('fails closed when a build receipt is for another commit or tampered artifact', () => {
    const stale = goodWorld();
    rebuildReceipts(stale.files, 'b'.repeat(64));
    const a = setup(stale);
    expect(() => verifyReusedFlavours(a.input, a.deps)).toThrow(/source_sha256/);

    const tampered = goodWorld();
    tampered.files.set(w('plain', setupName('plain', V)), Buffer.concat([winSetup(V), Buffer.from('extra')]));
    const b = setup(tampered);
    expect(() => verifyReusedFlavours(b.input, b.deps)).toThrow(/sha256/);
  });

  it('fails closed when NSIS or .deb packaged payload differs from the verified loose binary', () => {
    const badNsis = goodWorld();
    badNsis.nsisPayloads.set(w('plain', setupName('plain', V)), [patchBundle(winApp(V_PLAIN_EP, '0.1.0-alpha.5'), 'NSS')]);
    const a = setup(badNsis);
    expect(() => verifyReusedFlavours(a.input, a.deps)).toThrow(/packaged kalem\.exe does not match/);

    const badNsisMcp = goodWorld();
    badNsisMcp.nsisPayloads.set(w('ai', setupName('ai', V)), [patchBundle(badNsisMcp.files.get(w('ai', 'kalem.exe'))!, 'NSS'), Buffer.from('MZ tampered mcp')]);
    const b = setup(badNsisMcp);
    expect(() => verifyReusedFlavours(b.input, b.deps)).toThrow(/packaged kalem-mcp\.exe does not match/);

    const badDeb = goodWorld();
    badDeb.debPayloads.set(l('plain', debName('plain', V)), [Buffer.from(`ELF BUNDLE_TYPE_VAR_DEB ${REAL} ${V_AI_EP}`)]);
    const c = setup(badDeb);
    expect(() => verifyReusedFlavours(c.input, c.deps)).toThrow(/packaged kalem does not match/);

    const badArch = goodWorld();
    badArch.archPayloads.set(ar('plain', archPkgName('plain', V)), [Buffer.from(`ELF BUNDLE_TYPE_VAR_UNK ${REAL} ${V_AI_EP}`)]);
    const d = setup(badArch);
    expect(() => verifyReusedFlavours(d.input, d.deps)).toThrow(/packaged kalem does not match/);
    expect(packagedMatchesLoose(Buffer.from('ELF BUNDLE_TYPE_VAR_UNK'), Buffer.from('ELF BUNDLE_TYPE_VAR_DEB'), 'arch')).toBe(false);
    expect(packagedMatchesLoose(Buffer.from('ELF BUNDLE_TYPE_VAR_UNK'), Buffer.from('ELF BUNDLE_TYPE_VAR_UNK'), 'arch')).toBe(true);
  });

  it('fails closed when check-noai fails on Windows, Linux .deb, or Arch package path', () => {
    const win = setup({ failing: [w('plain', setupName('plain', V))] });
    expect(() => verifyReusedFlavours(win.input, win.deps)).toThrow(/check-noai failed on the reused Windows artifacts/);
    const linux = setup({ failing: [l('plain', debName('plain', V))] });
    expect(() => verifyReusedFlavours(linux.input, linux.deps)).toThrow(/check-noai failed on the reused Linux artifacts/);
    const arch = setup({ failing: [ar('plain', archPkgName('plain', V))] });
    expect(() => verifyReusedFlavours(arch.input, arch.deps)).toThrow(/check-noai failed on the reused Arch artifacts/);
  });

  it('fails closed on a wrong ProductVersion in an exe or setup', () => {
    for (const path of [w('ai', 'kalem.exe'), w('plain', setupName('plain', V))]) {
      const world = goodWorld();
      const bad = makePe(vsResource('0.1.0-alpha.5'), Buffer.from(` BUNDLE_TYPE_VAR_UNK ${REAL} ${V_AI_EP} ${V_PLAIN_EP}`));
      world.files.set(path, bad);
      rebuildReceipts(world.files);
      const { deps, input } = setup(world);
      expect(() => verifyReusedFlavours(input, deps)).toThrow(`${path} reports ProductVersion 0.1.0-alpha.5, not ${V}`);
    }
  });

  it('fails closed on wrong .deb or Arch .PKGINFO Version or Package name', () => {
    const deb = l('plain', debName('plain', V));
    const a = setup({ debMeta: { [deb]: { packageName: 'kalem', version: '0.1.0-alpha.5' } } });
    expect(() => verifyReusedFlavours(a.input, a.deps)).toThrow(`${deb} has Debian Version 0.1.0-alpha.5, not ${V}`);
    const b = setup({ debMeta: { [deb]: { packageName: 'other-pkg', version: V } } });
    expect(() => verifyReusedFlavours(b.input, b.deps)).toThrow(`${deb} has Debian Package other-pkg, not kalem`);

    const archPkg = ar('ai', archPkgName('ai', V));
    const c = setup({ archMeta: { [archPkg]: { pkgname: 'kalem-ai', pkgbase: 'kalem-ai', pkgver: '0.1.0alpha.5-1', arch: 'x86_64' } } });
    expect(() => verifyReusedFlavours(c.input, c.deps)).toThrow(`${archPkg} has Arch pkgver 0.1.0alpha.5-1, not ${ARCH_PKGVER}`);
    const d = setup({ archMeta: { [archPkg]: { pkgname: 'kalem', pkgbase: 'kalem', pkgver: ARCH_PKGVER, arch: 'x86_64' } } });
    expect(() => verifyReusedFlavours(d.input, d.deps)).toThrow(`${archPkg} has Arch pkgname kalem, not kalem-ai`);
    const e = setup({ archMeta: { [archPkg]: { pkgname: 'kalem-ai', pkgbase: 'kalem', pkgver: ARCH_PKGVER, arch: 'x86_64' } } });
    expect(() => verifyReusedFlavours(e.input, e.deps)).toThrow(`${archPkg} has Arch pkgbase kalem, not kalem-ai`);
    const f = setup({ archMeta: { [archPkg]: { pkgname: 'kalem-ai', pkgbase: 'kalem-ai', pkgver: ARCH_PKGVER, arch: 'aarch64' } } });
    expect(() => verifyReusedFlavours(f.input, f.deps)).toThrow(`${archPkg} has Arch arch aarch64, not x86_64`);
  });

  it('parsePkginfo and readArchPkginfo reject duplicate keys, duplicate tar members, and symlink .PKGINFO', () => {
    expect(parsePkginfo('# comment\npkgname = kalem\npkgbase = kalem\npkgver = 0.1.0beta.1-1\narch = x86_64\ndepend = gtk3\ndepend = webkit2gtk-4.1\n')).toEqual({
      pkgname: 'kalem',
      pkgbase: 'kalem',
      pkgver: '0.1.0beta.1-1',
      arch: 'x86_64',
    });
    expect(() => parsePkginfo('pkgname = kalem\npkgname = spoofed\npkgbase = kalem\npkgver = 0.1.0beta.1-1\narch = x86_64\n')).toThrow(/duplicate key "pkgname"/);
    expect(() => parsePkginfo('pkgname = kalem\npkgbase = kalem\npkgver = 0.1.0beta.1-1\npkgver = 99.0-1\narch = x86_64\n')).toThrow(/duplicate key "pkgver"/);

    const dir = mkdtempSync(join(tmpdir(), 'kalem-pkginfo-'));
    try {
      const useBsdtar = spawnSync('bsdtar', ['--version'], { stdio: 'ignore' }).status === 0;
      const pack = (out: string, cwd: string, members: string[]) => {
        if (useBsdtar) execFileSync('bsdtar', ['-C', cwd, '--zstd', '-cf', out, ...members]);
        else execFileSync('tar', ['-C', cwd, '--zstd', '-cf', out, ...members]);
      };
      const goodDir = join(dir, 'good');
      mkdirSync(goodDir);
      writeFileSync(join(goodDir, '.PKGINFO'), 'pkgname = kalem\npkgbase = kalem\npkgver = 0.1.0beta.1-1\narch = x86_64\n');
      const goodPkg = join(dir, 'good.pkg.tar.zst');
      pack(goodPkg, goodDir, ['.PKGINFO']);
      expect(readArchPkginfo(goodPkg)).toEqual({ pkgname: 'kalem', pkgbase: 'kalem', pkgver: '0.1.0beta.1-1', arch: 'x86_64' });

      const dupPkg = join(dir, 'dup.pkg.tar.zst');
      pack(dupPkg, goodDir, ['.PKGINFO', './.PKGINFO']);
      expect(() => readArchPkginfo(dupPkg)).toThrow(/duplicate Arch archive entry/);

      const nestedDotPkg = join(dir, 'nested-dot.pkg.tar.zst');
      pack(nestedDotPkg, goodDir, ['.PKGINFO', '././.PKGINFO']);
      expect(() => readArchPkginfo(nestedDotPkg)).toThrow(/unsafe Arch archive path/);

      const leakyDir = join(dir, 'leaky');
      mkdirSync(leakyDir);
      writeFileSync(join(leakyDir, '.PKGINFO'), 'pkgname = kalem\npkgbase = kalem\npkgver = 0.1.0beta.1-1\narch = x86_64\n');
      writeFileSync(join(leakyDir, '.BUILDINFO'), 'format = 2\ninstalled = omarchy-99.0-1-any\n');
      const leakyPkg = join(dir, 'leaky.pkg.tar.zst');
      pack(leakyPkg, leakyDir, ['.PKGINFO', '.BUILDINFO']);
      expect(() => readArchPkginfo(leakyPkg)).toThrow(/installed-package entries/);

      const linkDir = join(dir, 'link');
      mkdirSync(linkDir);
      writeFileSync(join(linkDir, 'real'), 'pkgname = kalem\npkgbase = kalem\npkgver = 0.1.0beta.1-1\narch = x86_64\n');
      symlinkSync('real', join(linkDir, '.PKGINFO'));
      const linkPkg = join(dir, 'link.pkg.tar.zst');
      pack(linkPkg, linkDir, ['real', '.PKGINFO']);
      expect(() => readArchPkginfo(linkPkg)).toThrow(/must be a regular file/);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it('fails closed without the real pubkey, with a test pubkey, or with wrong/staging endpoints', () => {
    const noPub = goodWorld();
    const badExe = makePe(vsResource(V), Buffer.from(` BUNDLE_TYPE_VAR_UNK ${TEST_PUBS[0].trim()} ${V_PLAIN_EP}`));
    noPub.files.set(w('plain', 'kalem.exe'), badExe);
    noPub.nsisPayloads.set(w('plain', setupName('plain', V)), [patchBundle(badExe, 'NSS')]);
    rebuildReceipts(noPub.files);
    const a = setup(noPub);
    expect(() => verifyReusedFlavours(a.input, a.deps)).toThrow("kalem.exe doesn't embed the real updater pubkey");

    const swapped = goodWorld();
    const badAi = winApp(V_PLAIN_EP);
    swapped.files.set(w('ai', 'kalem.exe'), badAi);
    swapped.nsisPayloads.set(w('ai', setupName('ai', V)), [patchBundle(badAi, 'NSS'), swapped.files.get(w('ai', 'kalem-mcp.exe'))!]);
    rebuildReceipts(swapped.files);
    const b = setup(swapped);
    expect(() => verifyReusedFlavours(b.input, b.deps)).toThrow(`doesn't embed the updater endpoint ${V_AI_EP}`);

    const wrongChannel = goodWorld();
    const crossExe = makePe(vsResource(V), Buffer.from(` BUNDLE_TYPE_VAR_UNK ${REAL} ${V_PLAIN_EP} https://updates.kalem.ink/stable.json`));
    wrongChannel.files.set(w('plain', 'kalem.exe'), crossExe);
    wrongChannel.nsisPayloads.set(w('plain', setupName('plain', V)), [patchBundle(crossExe, 'NSS')]);
    rebuildReceipts(wrongChannel.files);
    const wc = setup(wrongChannel);
    expect(() => verifyReusedFlavours(wc.input, wc.deps)).toThrow(/wrong-channel endpoint/);

    const staging = goodWorld();
    const badMcp = Buffer.concat([Buffer.from('ELF mcp '), Buffer.from('KALEM_SYNC_' + 'STAGING_BUILD_V1')]);
    staging.files.set(l('ai', 'kalem-mcp'), badMcp);
    staging.debPayloads.set(l('ai', debName('ai', V)), [patchBundle(staging.files.get(l('ai', 'kalem'))!, 'DEB'), badMcp]);
    rebuildReceipts(staging.files);
    const c = setup(staging);
    expect(() => verifyReusedFlavours(c.input, c.deps)).toThrow(`${l('ai', 'kalem-mcp')} holds a Sync staging value`);
  });
});
