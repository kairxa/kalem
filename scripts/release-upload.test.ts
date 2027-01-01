import { generateKeyPairSync, sign as edSign } from 'node:crypto';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';

import { manifest, sha256sums } from './release';
import {
  acquirePublishLock,
  assertMonotonicLiveChannel,
  assertNoDuplicateJsonKeys,
  check,
  compareSemver,
  contentType,
  deriveBridgeManifest,
  hasCacheControlDirective,
  parseArgs,
  plan,
  prepareAlphaBridge,
  rcloneCopyArgs,
  rcloneEnv,
  shouldBridgeAlpha,
  verifyStubProvenance,
} from './release-upload';

const F = 'src-tauri/tests/fixtures/update';
const V = '0.1.0-alpha.2';
const pub = readFileSync(`${F}/test.key.pub`, 'utf8').trim();
const dirs: string[] = [];
afterEach(() => dirs.splice(0).forEach((d) => rmSync(d, { recursive: true, force: true })));

function fakePe64(payload: string): Buffer {
  const hdr = Buffer.alloc(0x80);
  hdr.write('MZ', 0, 'ascii');
  hdr.writeUInt32LE(0x40, 0x3c);
  hdr.write('PE\0\0', 0x40, 'ascii');
  hdr.writeUInt16LE(0x8664, 0x44);
  hdr.writeUInt16LE(0x20b, 0x58);
  return Buffer.concat([hdr, Buffer.from(payload, 'utf8')]);
}

function fakeZip(entryName: string): Buffer {
  const nameBuf = Buffer.from(entryName, 'utf8');
  const data = Buffer.from('apk-manifest');
  const lfh = Buffer.alloc(30);
  lfh.writeUInt32LE(0x04034b50, 0);
  lfh.writeUInt32LE(data.length, 18);
  lfh.writeUInt32LE(data.length, 22);
  lfh.writeUInt16LE(nameBuf.length, 26);
  const local = Buffer.concat([lfh, nameBuf, data]);

  const cdh = Buffer.alloc(46);
  cdh.writeUInt32LE(0x02014b50, 0);
  cdh.writeUInt32LE(data.length, 20);
  cdh.writeUInt32LE(data.length, 24);
  cdh.writeUInt16LE(nameBuf.length, 28);
  cdh.writeUInt32LE(0, 42);
  const cd = Buffer.concat([cdh, nameBuf]);

  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(1, 8);
  eocd.writeUInt16LE(1, 10);
  eocd.writeUInt32LE(cd.length, 12);
  eocd.writeUInt32LE(local.length, 16);
  return Buffer.concat([local, cd, eocd]);
}

function folder(edit?: (dir: string) => void): string {
  const root = mkdtempSync(join(tmpdir(), 'kalem-upload-'));
  dirs.push(root);
  const dir = join(root, V);
  mkdirSync(dir);
  const sums: { name: string; bytes: Buffer }[] = [];
  for (const [flavour, c, name] of [['plain', 'plain-a2', `kalem_${V}_x64-setup.exe`], ['ai', 'ai-a2', `kalem-ai_${V}_x64-setup.exe`]] as const) {
    copyFileSync(`${F}/blobs/${c}/${name}`, join(dir, name));
    copyFileSync(`${F}/blobs/${c}/${name}.sig`, join(dir, `${name}.sig`));
    const sig = readFileSync(join(dir, `${name}.sig`), 'utf8');
    writeFileSync(join(dir, flavour === 'ai' ? 'alpha-ai.json' : 'alpha.json'), manifest({ flavour, version: V, base: 'https://dl.kalem.ink', signature: sig, notes: 'n', pubDate: '2026-10-27T00:00:00Z' }));
    sums.push({ name, bytes: readFileSync(join(dir, name)) });
  }
  writeFileSync(join(dir, 'SHA256SUMS'), sha256sums(sums));
  writeFileSync(join(dir, 'RELEASE.txt'), `version ${V}\ncommit abc\nclean true\noverlay none\nkey real\n`);
  edit?.(dir);
  return dir;
}

describe('release-upload', () => {
  it('passes a good folder and plans immutable files first, then verified manifests', () => {
    const dir = folder();
    expect(check(dir, pub, [])).toBe(V);
    const steps = plan(dir, V);
    const kinds = steps.map((s) => s.kind);
    expect(kinds.lastIndexOf('put')).toBeLessThan(kinds.indexOf('verify'));
    expect(steps.slice(-4).map((s) => [s.kind, s.key, s.headers['Cache-Control'] ?? ''])).toEqual([
      ['put-manifest', 'alpha.json', 'no-cache'],
      ['verify-mutable', 'https://updates.kalem.ink/alpha.json', ''],
      ['put-manifest', 'alpha-ai.json', 'no-cache'],
      ['verify-mutable', 'https://updates.kalem.ink/alpha-ai.json', ''],
    ]);
    expect(steps.filter((s) => s.kind === 'put').every((s) => s.key.startsWith(`alpha/${V}/`) && s.headers['Cache-Control'].includes('immutable'))).toBe(true);
  });

  it('a Linux .deb in the folder is checked, summed and uploaded as a Debian package', () => {
    const withDeb = (bytes: Buffer, name = `kalem_${V}_amd64.deb`) =>
      folder((dir) => {
        writeFileSync(join(dir, name), bytes);
        const sums = readFileSync(join(dir, 'SHA256SUMS'), 'utf8');
        writeFileSync(join(dir, 'SHA256SUMS'), sums + sha256sums([{ name, bytes }]));
      });
    const deb = Buffer.concat([Buffer.from('!<arch>\n'), Buffer.from('debian-binary   ...')]);
    const dir = withDeb(deb);
    expect(check(dir, pub, [])).toBe(V);
    const put = plan(dir, V).find((s) => s.kind === 'put' && s.key.endsWith('.deb'));
    expect(put?.headers['Content-Type']).toBe('application/vnd.debian.binary-package');
    expect(() => check(withDeb(Buffer.from('MZ not a deb')), pub, [])).toThrow(/not a \.deb/);
    expect(() => check(withDeb(deb, 'kalem_0.0.9_amd64.deb'), pub, [])).toThrow(/unexpected file/);
    const stray = folder((d) => writeFileSync(join(d, `kalem_${V}_amd64.deb`), deb));
    expect(() => check(stray, pub, [])).toThrow(/missing from SHA256SUMS/);
  });

  it('an Arch .pkg.tar.zst in the folder is checked, summed and uploaded as application/zstd', () => {
    const withArch = (bytes: Buffer, name = `kalem_${V}_x86_64.pkg.tar.zst`) =>
      folder((dir) => {
        writeFileSync(join(dir, name), bytes);
        const sums = readFileSync(join(dir, 'SHA256SUMS'), 'utf8');
        writeFileSync(join(dir, 'SHA256SUMS'), sums + sha256sums([{ name, bytes }]));
      });
    const pkg = Buffer.concat([Buffer.from([0x28, 0xb5, 0x2f, 0xfd]), Buffer.from('zstd-payload')]);
    const dir = withArch(pkg);
    expect(check(dir, pub, [])).toBe(V);
    const aiDir = withArch(pkg, `kalem-ai_${V}_x86_64.pkg.tar.zst`);
    expect(check(aiDir, pub, [])).toBe(V);
    const put = plan(dir, V).find((s) => s.kind === 'put' && s.key.endsWith('.pkg.tar.zst'));
    expect(put?.headers['Content-Type']).toBe('application/zstd');
    expect(() => check(withArch(Buffer.from('!<arch>\n not zstd')), pub, [])).toThrow(/not a \.pkg\.tar\.zst/);
    expect(() => check(withArch(pkg, 'kalem_0.0.9_x86_64.pkg.tar.zst'), pub, [])).toThrow(/unexpected file/);
    const stray = folder((d) => writeFileSync(join(d, `kalem_${V}_x86_64.pkg.tar.zst`), pkg));
    expect(() => check(stray, pub, [])).toThrow(/missing from SHA256SUMS/);
  });

  it('refuses a test pubkey, a test build, a dirty commit, a wrong sum, and missing manifest platforms', () => {
    expect(() => check(folder(), pub, [pub])).toThrow(/test key/);
    expect(() => check(folder((d) => writeFileSync(join(d, 'RELEASE.txt'), `clean true\noverlay test\nkey real\n`)), pub, [])).toThrow(/overlay/);
    expect(() => check(folder((d) => writeFileSync(join(d, 'RELEASE.txt'), `clean false\noverlay none\nkey real\n`)), pub, [])).toThrow(/clean/);
    expect(() => check(folder((d) => writeFileSync(join(d, 'SHA256SUMS'), `00  kalem_${V}_x64-setup.exe\n`)), pub, [])).toThrow(/SHA256SUMS/);
    const emptyPlatforms = folder((d) => {
      const m = JSON.parse(readFileSync(join(d, 'alpha.json'), 'utf8'));
      m.platforms = {};
      writeFileSync(join(d, 'alpha.json'), JSON.stringify(m));
    });
    expect(() => check(emptyPlatforms, pub, [])).toThrow(/platforms must be/);
  });

  it('refuses a signature from another key, a manifest url off dl.kalem.ink, and unexpected files', () => {
    expect(() => check(folder(), readFileSync(`${F}/foreign.key.pub`, 'utf8').trim(), [])).toThrow(/doesn't verify/);
    const local = folder((d) => {
      const p = join(d, 'alpha.json');
      writeFileSync(p, readFileSync(p, 'utf8').replaceAll('https://dl.kalem.ink', 'http://127.0.0.1:47613'));
    });
    expect(() => check(local, pub, [])).toThrow(/url/);
    const extraExe = folder((d) => writeFileSync(join(d, 'extra.exe'), Buffer.from('MZ')));
    expect(() => check(extraExe, pub, [])).toThrow(/unexpected file/);
  });

  it('refuses a setup holding a test marker', () => {
    const dir = folder((d) => {
      const name = `kalem_${V}_x64-setup.exe`;
      writeFileSync(join(d, name), Buffer.concat([readFileSync(join(d, name)), Buffer.from('ink.kalem.updatetest')]));
      writeFileSync(join(d, 'SHA256SUMS'), sha256sums([{ name, bytes: readFileSync(join(d, name)) }, { name: `kalem-ai_${V}_x64-setup.exe`, bytes: readFileSync(join(d, `kalem-ai_${V}_x64-setup.exe`)) }]));
    });
    expect(() => check(dir, pub, [])).toThrow(/test marker/);
  });

  it('an Android .apk requires a valid ZIP with AndroidManifest.xml and invokes verifyApk hook', () => {
    const apkBytes = fakeZip('AndroidManifest.xml');
    const withApk = (bytes: Buffer, name = `kalem_${V}_arm64.apk`) =>
      folder((dir) => {
        writeFileSync(join(dir, name), bytes);
        const sums = readFileSync(join(dir, 'SHA256SUMS'), 'utf8');
        writeFileSync(join(dir, 'SHA256SUMS'), sums + sha256sums([{ name, bytes }]));
      });
    const dir = withApk(apkBytes);
    let verifiedPath = '';
    expect(check(dir, pub, [], { verifyApk: (p, ver) => { verifiedPath = `${p}:${ver}`; } })).toBe(V);
    expect(verifiedPath).toContain(`kalem_${V}_arm64.apk:${V}`);
    const put = plan(dir, V).find((s) => s.kind === 'put' && s.key.endsWith('.apk'));
    expect(put?.headers['Content-Type']).toBe('application/vnd.android.package-archive');
    expect(() => check(withApk(Buffer.from('not a zip')), pub, [])).toThrow(/not an \.apk/);
    expect(() => check(withApk(Buffer.concat([Buffer.from([0x50, 0x4b, 0x03, 0x04]), Buffer.from('truncated-zip-bytes-here')])), pub, [])).toThrow(/truncated/);
    expect(() => check(withApk(fakeZip('META-INF/MANIFEST.MF')), pub, [])).toThrow(/missing AndroidManifest\.xml/);
    expect(() => check(withApk(apkBytes, `kalem-ai_${V}_arm64.apk`), pub, [])).toThrow(/unexpected file/);
    const stray = folder((d) => writeFileSync(join(d, `kalem_${V}_arm64.apk`), apkBytes));
    expect(() => check(stray, pub, [])).toThrow(/missing from SHA256SUMS/);
  });

  it('perpetual Windows stubs require PE64 flavour-bound distinct binaries and mirror to bucket root with verify-mutable', () => {
    const plainStub = fakePe64(`https://updates.kalem.ink/stable.json https://updates.kalem.ink/alpha.json https://dl.kalem.ink ${pub}`);
    const aiStub = fakePe64(`https://updates.kalem.ink/stable-ai.json https://updates.kalem.ink/alpha-ai.json https://dl.kalem.ink ${pub}`);
    const dir = folder((d) => {
      writeFileSync(join(d, 'kalem-installer.exe'), plainStub);
      writeFileSync(join(d, 'kalem-ai-installer.exe'), aiStub);
      const sums = readFileSync(join(d, 'SHA256SUMS'), 'utf8');
      writeFileSync(
        join(d, 'SHA256SUMS'),
        sums + sha256sums([
          { name: 'kalem-installer.exe', bytes: plainStub },
          { name: 'kalem-ai-installer.exe', bytes: aiStub },
        ]),
      );
    });
    let stubHookCalled = false;
    expect(check(dir, pub, [], { verifyStubs: () => { stubHookCalled = true; } })).toBe(V);
    expect(stubHookCalled).toBe(true);
    const steps = plan(dir, V);
    expect(steps.slice(-4).map((s) => [s.kind, s.key, s.headers['Cache-Control'] ?? ''])).toEqual([
      ['put-root', 'kalem-installer.exe', 'no-cache'],
      ['verify-mutable', 'https://dl.kalem.ink/kalem-installer.exe', ''],
      ['put-root', 'kalem-ai-installer.exe', 'no-cache'],
      ['verify-mutable', 'https://dl.kalem.ink/kalem-ai-installer.exe', ''],
    ]);

    const half = folder((d) => {
      writeFileSync(join(d, 'kalem-installer.exe'), plainStub);
      const sums = readFileSync(join(d, 'SHA256SUMS'), 'utf8');
      writeFileSync(join(d, 'SHA256SUMS'), sums + sha256sums([{ name: 'kalem-installer.exe', bytes: plainStub }]));
    });
    expect(() => check(half, pub, [])).toThrow(/only one stub/);

    const swapped = folder((d) => {
      writeFileSync(join(d, 'kalem-installer.exe'), aiStub);
      writeFileSync(join(d, 'kalem-ai-installer.exe'), plainStub);
      const sums = readFileSync(join(d, 'SHA256SUMS'), 'utf8');
      writeFileSync(
        join(d, 'SHA256SUMS'),
        sums + sha256sums([
          { name: 'kalem-installer.exe', bytes: aiStub },
          { name: 'kalem-ai-installer.exe', bytes: plainStub },
        ]),
      );
    });
    expect(() => check(swapped, pub, [])).toThrow(/missing required string/);

    const badPe = folder((d) => {
      const b1 = Buffer.from('MZ not a pe64');
      const b2 = Buffer.from('MZ also not a pe64');
      writeFileSync(join(d, 'kalem-installer.exe'), b1);
      writeFileSync(join(d, 'kalem-ai-installer.exe'), b2);
      const sums = readFileSync(join(d, 'SHA256SUMS'), 'utf8');
      writeFileSync(join(d, 'SHA256SUMS'), sums + sha256sums([{ name: 'kalem-installer.exe', bytes: b1 }, { name: 'kalem-ai-installer.exe', bytes: b2 }]));
    });
    expect(() => check(badPe, pub, [])).toThrow(/PE/);
  });

  it('refuses unknown extensions, rejects duplicate SHA256SUMS entries, and compares semver monotonically', () => {
    expect(contentType('kalem_0.1.0-alpha.2_arm64.apk')).toBe('application/vnd.android.package-archive');
    expect(() => contentType('mystery.bin')).toThrow(/unknown release artifact extension/);
    const dup = folder((d) => {
      const sums = readFileSync(join(d, 'SHA256SUMS'), 'utf8');
      writeFileSync(join(d, 'SHA256SUMS'), sums + sums.split('\n')[0] + '\n');
    });
    expect(() => check(dup, pub, [])).toThrow(/duplicate entry/);
    expect(compareSemver('0.1.0-alpha.6', '0.1.0-alpha.3')).toBe(1);
    expect(compareSemver('0.1.0-beta.1', '0.1.0-alpha.10')).toBe(1);
    expect(compareSemver('0.1.0', '0.1.0-rc.1')).toBe(1);
    expect(compareSemver('0.1.0-alpha.3', '0.1.0-alpha.6')).toBe(-1);
    expect(compareSemver('0.1.0-alpha.6', '0.1.0-alpha.6')).toBe(0);
    expect(compareSemver('0.1.0-alpha.9007199254740993', '0.1.0-alpha.9007199254740992')).toBe(1);
    expect(() => compareSemver('0.1.0-alpha.01', '0.1.0-alpha.1')).toThrow(/invalid semver/);
    expect(hasCacheControlDirective('public, no-cache', 'no-cache')).toBe(true);
    expect(hasCacheControlDirective('public, max-age=31536000, x-no-cache', 'no-cache')).toBe(false);
    expect(hasCacheControlDirective('public, max-age=31536000, example="a,no-cache,b"', 'no-cache')).toBe(false);
    expect(hasCacheControlDirective('no-cache="Set-Cookie"', 'no-cache')).toBe(false);
    expect(() => assertNoDuplicateJsonKeys('{"platforms":{},"platforms":{}}', 'alpha.json')).toThrow(/duplicate JSON key/);
  });

  it('recovers stale publish locks from dead PIDs while rejecting live concurrent locks', () => {
    const root = mkdtempSync(join(tmpdir(), 'kalem-lock-'));
    dirs.push(root);
    const lockPath = join(root, 'release-upload.lock');
    writeFileSync(lockPath, '999999\n');
    const release = acquirePublishLock(lockPath);
    expect(() => acquirePublishLock(lockPath)).toThrow(/already in progress/);
    release();
    const release2 = acquirePublishLock(lockPath);
    release2();
  });

  it('verifies win-stub receipt provenance and enforces live channel monotonic + digest-matched resume', async () => {
    const root = mkdtempSync(join(tmpdir(), 'kalem-prov-'));
    dirs.push(root);
    const plain = Buffer.from('plain-stub-bytes');
    const ai = Buffer.from('ai-stub-bytes');
    writeFileSync(join(root, 'kalem-installer.exe'), plain);
    writeFileSync(join(root, 'kalem-ai-installer.exe'), ai);
    const srcHash = 'a'.repeat(64);
    const receipt = {
      schema: 1,
      kind: 'win-stub',
      version: V,
      source_sha256: srcHash,
      artifacts: {
        'kalem-installer.exe': sha256sums([{ name: 'kalem-installer.exe', bytes: plain }]).split(/\s+/)[0],
        'kalem-ai-installer.exe': sha256sums([{ name: 'kalem-ai-installer.exe', bytes: ai }]).split(/\s+/)[0],
      },
    };
    const rPath = join(root, 'build-receipt.json');
    writeFileSync(rPath, JSON.stringify(receipt));
    expect(() => verifyStubProvenance(root, V, rPath, srcHash)).not.toThrow();
    expect(() => verifyStubProvenance(root, V, rPath, 'b'.repeat(64))).toThrow(/source_sha256/);

    const mPlain = Buffer.from(JSON.stringify({ version: '0.1.0-alpha.6' }));
    const mAi = Buffer.from(JSON.stringify({ version: '0.1.0-alpha.6' }));
    await expect(
      assertMonotonicLiveChannel(
        '0.1.0-alpha.6',
        { 'alpha.json': mPlain, 'alpha-ai.json': mAi },
        false,
        async (url) => ({
          status: 200,
          body: url.endsWith('alpha.json') ? mPlain : Buffer.from(JSON.stringify({ version: '0.1.0-alpha.3' })),
        }),
      ),
    ).resolves.toBeUndefined();
    await expect(
      assertMonotonicLiveChannel(
        '0.1.0-alpha.6',
        { 'alpha.json': mPlain, 'alpha-ai.json': mAi },
        false,
        async () => ({ status: 200, body: Buffer.from(JSON.stringify({ version: '0.1.0-alpha.6', extra: 1 })) }),
      ),
    ).rejects.toThrow(/different content/);
    await expect(
      assertMonotonicLiveChannel(
        '0.1.0-alpha.6',
        { 'alpha.json': mPlain, 'alpha-ai.json': mAi },
        false,
        async () => ({ status: 200, body: Buffer.from('{}') }),
      ),
    ).rejects.toThrow(/invalid or missing version/);
  });

  it('uses --immutable for versioned artifacts and --no-check-dest --s3-no-head for mutable uploads', () => {
    const plainStub = fakePe64(`https://updates.kalem.ink/stable.json https://updates.kalem.ink/alpha.json https://dl.kalem.ink ${pub}`);
    const aiStub = fakePe64(`https://updates.kalem.ink/stable-ai.json https://updates.kalem.ink/alpha-ai.json https://dl.kalem.ink ${pub}`);
    const dir = folder((d) => {
      writeFileSync(join(d, 'kalem-installer.exe'), plainStub);
      writeFileSync(join(d, 'kalem-ai-installer.exe'), aiStub);
    });
    const steps = plan(dir, V);
    const putStep = steps.find((s) => s.kind === 'put')!;
    const manifestStep = steps.find((s) => s.kind === 'put-manifest')!;
    const rootStep = steps.find((s) => s.kind === 'put-root')!;
    expect(rcloneCopyArgs(putStep, 'kalem-dl')).toContain('--immutable');
    expect(rcloneCopyArgs(putStep, 'kalem-dl')).toContain('--checksum');
    expect(rcloneCopyArgs(putStep, 'kalem-dl')).not.toContain('--no-check-dest');
    for (const s of [manifestStep, rootStep]) {
      const args = rcloneCopyArgs(s, 'kalem-dl');
      expect(args).toContain('--no-check-dest');
      expect(args).toContain('--s3-no-head');
      expect(args).not.toContain('--immutable');
    }
  });

  it('passes only the S3-style keys to rclone, as env vars', () => {
    const root = mkdtempSync(join(tmpdir(), 'kalem-env-'));
    dirs.push(root);
    const f = join(root, 'release.env');
    writeFileSync(f, 'CLOUDFLARE_ACCOUNT_ID=a\nCLOUDFLARE_R2_TOKEN=cfat_t\nCLOUDFLARE_R2_ACCESS_KEY_ID=k\nCLOUDFLARE_R2_SECRET_ACCESS_KEY="s"\nCLOUDFLARE_R2_API_ENDPOINT=https://x.r2.cloudflarestorage.com\nCLOUDFLARE_R2_BUCKET=b\n');
    const env = rcloneEnv(f);
    expect(env.RCLONE_CONFIG_R2_SECRET_ACCESS_KEY).toBe('s');
    expect(JSON.stringify(env)).not.toContain('cfat_t');
  });

  it('validates a clean stable release, bridges alpha deterministically in strict order, and enforces literal stub URLs', async () => {
    const { publicKey, privateKey } = generateKeyPairSync('ed25519');
    const spki = publicKey.export({ format: 'der', type: 'spki' }) as Buffer;
    const rawPub = spki.subarray(spki.length - 32);
    const keyId = Buffer.from([1, 2, 3, 4, 5, 6, 7, 8]);
    const pkBytes = Buffer.concat([Buffer.from('Ed'), keyId, rawPub]);
    const stablePub = Buffer.from(`untrusted comment: minisign public key: 0102030405060708\n${pkBytes.toString('base64')}\n`).toString('base64');
    const signSetup = (name: string, version: string, bytes: Buffer): string => {
      const dataSig = edSign(null, bytes, privateKey);
      const sigBuf = Buffer.concat([Buffer.from('Ed'), keyId, dataSig]);
      const trusted = `timestamp:1700000000\tfile:${name}\tversion:${version}`;
      const globalSig = edSign(null, Buffer.concat([dataSig, Buffer.from(trusted)]), privateKey);
      return Buffer.from(`untrusted comment: signature\n${sigBuf.toString('base64')}\ntrusted comment: ${trusted}\n${globalSig.toString('base64')}\n`).toString('base64');
    };

    const SV = '0.2.0';
    const root = mkdtempSync(join(tmpdir(), 'kalem-stable-upload-'));
    dirs.push(root);
    const dir = join(root, SV);
    mkdirSync(dir);
    const sums: { name: string; bytes: Buffer }[] = [];
    for (const flavour of ['plain', 'ai'] as const) {
      const name = `${flavour === 'ai' ? 'kalem-ai' : 'kalem'}_${SV}_x64-setup.exe`;
      const bytes = Buffer.from(`MZ stable setup ${flavour}`);
      const sig = signSetup(name, SV, bytes);
      writeFileSync(join(dir, name), bytes);
      writeFileSync(join(dir, `${name}.sig`), sig);
      writeFileSync(
        join(dir, flavour === 'ai' ? 'stable-ai.json' : 'stable.json'),
        manifest({ flavour, version: SV, base: 'https://dl.kalem.ink', signature: sig, notes: 'Release 0.2.0', pubDate: '2027-01-03T00:00:00Z' }),
      );
      sums.push({ name, bytes });
    }
    writeFileSync(join(dir, 'SHA256SUMS'), sha256sums(sums));
    writeFileSync(join(dir, 'RELEASE.txt'), `version ${SV}\ncommit abc\nclean true\noverlay none\nkey real\n`);

    expect(check(dir, stablePub, [pub])).toBe(SV);

    const bridgeDir = join(root, 'bridge');
    const bridgeManifests = prepareAlphaBridge(dir, bridgeDir, SV);
    const alphaPlain = JSON.parse(bridgeManifests['alpha.json']!.toString('utf8'));
    const stablePlain = JSON.parse(readFileSync(join(dir, 'stable.json'), 'utf8'));
    expect(alphaPlain.version).toBe(SV);
    expect(alphaPlain.notes).toBe(stablePlain.notes);
    expect(alphaPlain.platforms['windows-x86_64-nsis'].signature).toBe(stablePlain.platforms['windows-x86_64-nsis'].signature);
    expect(alphaPlain.platforms['windows-x86_64-nsis'].url).toBe(`https://dl.kalem.ink/alpha/${SV}/kalem_${SV}_x64-setup.exe`);

    const steps = plan(dir, SV, { bridgeDir });
    const putKeys = steps.filter((s) => s.kind === 'put').map((s) => s.key);
    const verifyKeys = steps.filter((s) => s.kind === 'verify').map((s) => s.key);
    expect(putKeys).toContain(`stable/${SV}/kalem_${SV}_x64-setup.exe`);
    expect(putKeys).toContain(`alpha/${SV}/kalem_${SV}_x64-setup.exe`);
    expect(putKeys).toContain(`alpha/${SV}/kalem-ai_${SV}_x64-setup.exe.sig`);
    expect(putKeys).not.toContain(`alpha/${SV}/SHA256SUMS`);
    expect(verifyKeys).toContain(`https://dl.kalem.ink/alpha/${SV}/kalem_${SV}_x64-setup.exe`);
    expect(steps.map((s) => s.kind).lastIndexOf('put')).toBeLessThan(steps.map((s) => s.kind).indexOf('verify'));
    expect(steps.map((s) => s.kind).lastIndexOf('verify')).toBeLessThan(steps.map((s) => s.kind).indexOf('put-manifest'));
    expect(steps.slice(-8).map((s) => [s.kind, s.key, s.headers['Cache-Control'] ?? ''])).toEqual([
      ['put-manifest', 'stable.json', 'no-cache'],
      ['verify-mutable', 'https://updates.kalem.ink/stable.json', ''],
      ['put-manifest', 'stable-ai.json', 'no-cache'],
      ['verify-mutable', 'https://updates.kalem.ink/stable-ai.json', ''],
      ['put-manifest', 'alpha.json', 'no-cache'],
      ['verify-mutable', 'https://updates.kalem.ink/alpha.json', ''],
      ['put-manifest', 'alpha-ai.json', 'no-cache'],
      ['verify-mutable', 'https://updates.kalem.ink/alpha-ai.json', ''],
    ]);

    await expect(
      shouldBridgeAlpha(SV, bridgeManifests, false, async () => ({ status: 404, body: Buffer.alloc(0) })),
    ).resolves.toBe(true);
    await expect(
      shouldBridgeAlpha(SV, bridgeManifests, false, async () => ({ status: 500, body: Buffer.alloc(0) })),
    ).rejects.toThrow(/HTTP 500/);
    await expect(
      shouldBridgeAlpha(SV, bridgeManifests, false, async () => ({ status: 200, body: Buffer.from(JSON.stringify({ version: '0.1.0-beta.1' })) })),
    ).resolves.toBe(true);
    await expect(
      shouldBridgeAlpha(SV, bridgeManifests, false, async (url) => ({
        status: 200,
        body: url.endsWith('alpha.json') ? bridgeManifests['alpha.json']! : bridgeManifests['alpha-ai.json']!,
      })),
    ).resolves.toBe(true);
    await expect(
      shouldBridgeAlpha(SV, bridgeManifests, false, async () => ({ status: 200, body: Buffer.from(JSON.stringify({ version: '0.3.0-beta.1' })) })),
    ).resolves.toBe(false);
    await expect(
      shouldBridgeAlpha(SV, bridgeManifests, false, async (url) => ({
        status: 200,
        body: Buffer.from(JSON.stringify({ version: url.endsWith('alpha.json') ? '0.3.0-beta.1' : '0.1.0-beta.1' })),
      })),
    ).rejects.toThrow(/inconsistent/);
    await expect(
      shouldBridgeAlpha(SV, bridgeManifests, false, async () => ({ status: 200, body: Buffer.from(JSON.stringify({ version: SV, notes: 'different' })) })),
    ).rejects.toThrow(/different content/);
    await expect(
      shouldBridgeAlpha(SV, bridgeManifests, true, async () => ({ status: 200, body: Buffer.from(JSON.stringify({ version: SV, notes: 'different' })) })),
    ).resolves.toBe(true);
    expect(() => deriveBridgeManifest(readFileSync(join(dir, 'stable.json'), 'utf8'), '0.2.0-beta.1', 'plain')).toThrow(/stable releases only/);

    const missingAlphaStub = fakePe64(`https://updates.kalem.ink/stable.json https://dl.kalem.ink ${stablePub}`);
    const goodAiStub = fakePe64(`https://updates.kalem.ink/stable-ai.json https://updates.kalem.ink/alpha-ai.json https://dl.kalem.ink ${stablePub}`);
    writeFileSync(join(dir, 'kalem-installer.exe'), missingAlphaStub);
    writeFileSync(join(dir, 'kalem-ai-installer.exe'), goodAiStub);
    writeFileSync(
      join(dir, 'SHA256SUMS'),
      sha256sums([...sums, { name: 'kalem-installer.exe', bytes: missingAlphaStub }, { name: 'kalem-ai-installer.exe', bytes: goodAiStub }]),
    );
    expect(() => check(dir, stablePub, [pub])).toThrow(/missing required string https:\/\/updates\.kalem\.ink\/alpha\.json/);
  });

  it('rejects unknown CLI flags and extra positional arguments', () => {
    expect(parseArgs(['out/0.2.0', '--go', '--allow-downgrade', '--no-alpha-bridge', '--stub-receipt', '/tmp/r.json'])).toEqual({
      dir: 'out/0.2.0',
      go: true,
      allowDowngrade: true,
      noAlphaBridge: true,
      stubReceiptPath: '/tmp/r.json',
    });
    expect(() => parseArgs(['out/0.2.0', '--bridge-alpha'])).toThrow(/unknown argument/);
    expect(() => parseArgs(['out/0.2.0', 'extra/dir'])).toThrow(/unexpected argument/);
    expect(() => parseArgs(['out/0.2.0', '--stub-receipt'])).toThrow(/requires a path/);
  });
});
