import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, utimesSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { describe, expect, it } from 'vitest';

const SCRATCH = '/tmp/kalem-scratch/cachetrim';
const KEPT = ['flavours', 'flavours-linux', 'flavours-arch', 'flavours-mac', 'compile-fixtures', 'release-out', 'update-test'];
const IS_DARWIN = process.platform === 'darwin';
const REAL_RM = IS_DARWIN ? '/bin/rm' : '/usr/bin/rm';

function fixture() {
  mkdirSync(SCRATCH, { recursive: true });
  const root = mkdtempSync(join(SCRATCH, 'run-'));
  const target = join(root, 'target');
  const bin = join(root, 'bin');
  const log = join(root, '.cache/kalem-check-m1/disk-guard.tsv');
  mkdirSync(target);
  mkdirSync(bin);

  function helper(name: string, code: string) {
    writeFileSync(join(bin, name), '#!/bin/bash\n' + code + '\n', { mode: 0o755 });
  }
  helper('du', IS_DARWIN
    ? '[[ $1 == -sk ]] || exit 2\nshift\n/usr/bin/du -sk "$@" | awk \'{ kb = $1 > 0 ? $1 : 1; printf "%d\\t%s\\n", kb * 8192, $2 }\''
    : '[[ $2 == --block-size=1G ]] || exit 2\nshift 2\n/usr/bin/du -s --block-size=128K "$@" | sed -z \'s/^0\\t/1\\t/\'');
  helper('rustc', '[[ $1 == --version ]] && echo "rustc test-version"');
  helper('cargo', '[[ $1 == --version ]] && echo "cargo test-version"');

  function plant(path: string, kib = 1, mtime = 100) {
    const file = join(target, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, Buffer.alloc(kib * 1024, 120));
    utimesSync(file, mtime, mtime);
  }

  return {
    target, log, helper, plant,
    listing: () => readdirSync(target).sort(),
    rows: () => readFileSync(log, 'utf8').trimEnd().split('\n').map(line => line.split('\t')),
    guard: (...args: string[]) => spawnSync('bash', ['scripts/disk-guard.sh', ...args], {
      encoding: 'utf8',
      env: {
        ...process.env,
        HOME: root,
        PATH: bin + ':' + process.env.PATH,
        KALEM_TARGET_DIR: target,
        KALEM_MAX_TARGET_GB: '1',
        KALEM_MIN_FREE_GB: '0',
        KALEM_ANDROID_ROOT: '',
      },
    }),
    guardEnv: (extra: Record<string, string>, ...args: string[]) => spawnSync('bash', ['scripts/disk-guard.sh', ...args], {
      encoding: 'utf8',
      env: {
        ...process.env,
        HOME: root,
        PATH: bin + ':' + process.env.PATH,
        KALEM_TARGET_DIR: target,
        KALEM_MAX_TARGET_GB: '1',
        KALEM_MIN_FREE_GB: '0',
        KALEM_ANDROID_ROOT: '',
        ...extra,
      },
    }),
  };
}

describe('disk-guard.sh', () => {
  it('removes incremental directories first and stops when they free enough', () => {
    const f = fixture();
    f.plant('debug/incremental/a/data', 80);
    f.plant('custom-target/profile/incremental/b/data', 80);
    f.plant('debug/deps/a.rlib');
    f.plant('custom-target/profile/deps/b.rlib');

    expect(f.guard().stdout).toBe('disk-guard: ok\n');
    expect(existsSync(join(f.target, 'debug/incremental'))).toBe(false);
    expect(existsSync(join(f.target, 'custom-target/profile/incremental'))).toBe(false);
    expect(existsSync(join(f.target, 'debug/deps/a.rlib'))).toBe(true);
    expect(existsSync(join(f.target, 'custom-target/profile/deps/b.rlib'))).toBe(true);
  });

  describe('--android (P3: Android outputs live on the D: VHDX)', () => {
    function android(f: ReturnType<typeof fixture>, mounted: { fstype: string; label: string } | null, freeGb = 120) {
      f.helper('findmnt', mounted ? `echo "/dev/sdz ${mounted.fstype}"` : 'exit 1');
      f.helper('lsblk', mounted ? `echo "${mounted.label}"` : 'exit 1');
      f.helper('df', `echo "Filesystem 1024-blocks Used Available Capacity Mounted"\necho "/dev/sdz 999999999 0 ${freeGb * 1048576} 10% /mnt"`);
      return f.guard('--android');
    }

    it('passes when the labelled ext4 disk is mounted with room', () => {
      const r = android(fixture(), { fstype: 'ext4', label: 'kalem-android' });
      expect(r.status).toBe(0);
    });

    it('refuses when the disk is not mounted, so nothing falls back to the WSL image', () => {
      const r = android(fixture(), null);
      expect(r.status).toBe(1);
      expect(r.stderr).toContain('the Android disk is not mounted');
    });

    it('refuses an ext4 mount with another label', () => {
      const r = android(fixture(), { fstype: 'ext4', label: 'something-else' });
      expect(r.status).toBe(1);
      expect(r.stderr).toContain('the Android disk is not mounted');
    });

    it('refuses when the Android disk is nearly full', () => {
      const r = android(fixture(), { fstype: 'ext4', label: 'kalem-android' }, 3);
      expect(r.status).toBe(1);
      expect(r.stderr).toContain('free on the Android disk');
    });

    it('passes when KALEM_ANDROID_ROOT points to an existing native Linux directory with room', () => {
      const f = fixture();
      const dir = join(f.target, 'android-root');
      mkdirSync(dir);
      f.helper('findmnt', 'if [[ $* == *--target* ]]; then echo "btrfs"; else exit 1; fi');
      f.helper('lsblk', 'exit 1');
      f.helper('df', `echo "Filesystem 1024-blocks Used Available Capacity Mounted"\necho "/dev/nvme 999999999 0 ${120 * 1048576} 10% /"`);
      const r = f.guardEnv({ KALEM_ANDROID_ROOT: dir }, '--android');
      expect(r.status).toBe(0);
    });

    it('refuses KALEM_ANDROID_ROOT on a non-POSIX filesystem such as ntfs3', () => {
      const f = fixture();
      const dir = join(f.target, 'android-ntfs');
      mkdirSync(dir);
      f.helper('findmnt', 'if [[ $* == *--target* ]]; then echo "ntfs3"; else exit 1; fi');
      f.helper('lsblk', 'exit 1');
      const r = f.guardEnv({ KALEM_ANDROID_ROOT: dir }, '--android');
      expect(r.status).toBe(1);
      expect(r.stderr).toContain('the Android disk is not mounted');
    });

    it('refuses KALEM_ANDROID_ROOT when the directory does not exist', () => {
      const f = fixture();
      f.helper('findmnt', 'if [[ $* == *--target* ]]; then echo "btrfs"; else exit 1; fi');
      f.helper('lsblk', 'exit 1');
      const r = f.guardEnv({ KALEM_ANDROID_ROOT: join(f.target, 'missing') }, '--android');
      expect(r.status).toBe(1);
      expect(r.stderr).toContain('the Android disk is not mounted');
    });

    it('refuses KALEM_ANDROID_ROOT when it points at an unmounted fstab mountpoint for the Android label', () => {
      const f = fixture();
      const stub = join(f.target, 'unmounted-stub');
      mkdirSync(stub);
      f.helper('findmnt', `if [[ $* == *--fstab* ]]; then echo "${stub}"; elif [[ $* == *--target* ]]; then echo "ext4"; else exit 1; fi`);
      f.helper('lsblk', 'exit 1');
      const r = f.guardEnv({ KALEM_ANDROID_ROOT: stub }, '--android');
      expect(r.status).toBe(1);
      expect(r.stderr).toContain('the Android disk is not mounted');
    });
  });

  it('keeps both compilation fingerprints when checking only free space', () => {
    const f = fixture();
    const fingerprint = 'x86_64-pc-windows-msvc/release/.fingerprint/kalem/output';
    f.plant(fingerprint, 160);
    expect(f.guard('--space-only').status).toBe(0);
    expect(existsSync(join(f.target, fingerprint))).toBe(true);
  });

  it('evicts the least recently used cache and keeps the recent one', () => {
    const f = fixture();
    f.plant('z-old/.fingerprint/dep/newest', 76, 200);
    f.plant('a-recent/release/.fingerprint/dep/oldest', 1, 100);
    f.plant('a-recent/release/.fingerprint/dep/newest', 76, 300);
    utimesSync(join(f.target, 'z-old'), 400, 400);
    utimesSync(join(f.target, 'a-recent'), 150, 150);

    expect(f.guard().stdout).toBe('disk-guard: ok\n');
    expect(f.listing()).toEqual(['a-recent']);
    expect(f.rows()[1]?.[2]).toBe('lru:z-old');
  });

  it('evicts release profiles before debug profiles even when release is newer', () => {
    const f = fixture();
    f.plant('debug/.fingerprint/dep/newest', 50, 200);
    f.plant('x86_64-pc-windows-msvc/debug/.fingerprint/dep/newest', 35, 250);
    f.plant('x86_64-pc-windows-msvc/release/.fingerprint/dep/newest', 80, 300);

    expect(f.guard().stdout).toBe('disk-guard: ok\n');
    expect(existsSync(join(f.target, 'debug/.fingerprint/dep/newest'))).toBe(true);
    expect(existsSync(join(f.target, 'x86_64-pc-windows-msvc/debug/.fingerprint/dep/newest'))).toBe(true);
    expect(existsSync(join(f.target, 'x86_64-pc-windows-msvc/release'))).toBe(false);
    expect(f.rows()[1]?.[2]).toBe('lru:x86_64-pc-windows-msvc/release');
  });

  it('removes an emptied target-triple directory when its only profile is evicted', () => {
    const f = fixture();
    f.plant('debug/.fingerprint/dep/newest', 60, 100);
    f.plant('x86_64-pc-windows-msvc/release/.fingerprint/dep/newest', 80, 300);

    expect(f.guard().stdout).toBe('disk-guard: ok\n');
    expect(f.listing()).toEqual(['debug']);
    expect(f.rows()[1]?.[2]).toBe('lru:x86_64-pc-windows-msvc/release');
  });

  it('keeps all six output entries, including their incremental directories', () => {
    const f = fixture();
    for (const name of KEPT) f.plant(name + '/incremental/output');
    f.plant('debug/deps/a.rlib', 140);

    expect(f.guard().stdout).toBe('disk-guard: ok\n');
    expect(f.listing()).toEqual([...KEPT].sort());
    for (const name of KEPT) {
      expect(readFileSync(join(f.target, name, 'incremental/output'))).toEqual(Buffer.alloc(1024, 120));
    }
  });

  it('clears remaining cache in the fallback when the ordered pass leaves it over cap', () => {
    const f = fixture();
    f.plant('.rustc_info.json', 140);
    f.plant('update-test/out');
    f.helper('rm', [
      'marker="${0%/*}/rm-called"',
      'if [[ ! -e "$marker" ]]; then',
      '  touch "$marker"',
      '  exit 1',
      'fi',
      `exec ${REAL_RM} "$@"`,
    ].join('\n'));

    expect(f.guard().stdout).toBe('disk-guard: ok\n');
    expect(f.listing()).toEqual(['update-test']);
    expect(f.rows()[1]?.slice(2, 4)).toEqual(['fallback:.rustc_info.json', '1']);
  });

  it('fails loudly when kept outputs alone exceed the cap', () => {
    const f = fixture();
    f.plant('release-out/setup.exe', 140);
    f.plant('debug/deps/a.rlib');

    const result = f.guard();
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('still 2 GB after trimming (limit 1 GB)');
    expect(f.listing()).toEqual(['release-out']);
    expect(f.rows()[1]?.slice(1, 4)).toEqual(['2', 'lru:debug', '2']);
  });

  it('appends one six-column TSV row per trim and skips runs that leave the cache alone', () => {
    const f = fixture();
    expect(f.guard().status).toBe(0);
    expect(existsSync(f.log)).toBe(false);
    f.plant('debug/incremental/a/data', 76);
    f.plant('custom-target/profile/incremental/b/data', 76);
    expect(f.guard().status).toBe(0);
    expect(f.guard().status).toBe(0);
    f.plant('tmp/data', 140);
    utimesSync(join(f.target, 'tmp'), 100, 100);
    expect(f.guard().status).toBe(0);

    const [header, incremental, lru] = f.rows();
    expect(f.rows()).toHaveLength(3);
    expect(header).toEqual(['utc', 'before_gb', 'removed', 'after_gb', 'rustc', 'cargo']);
    const utc = expect.stringMatching(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/);
    expect(incremental).toEqual([utc, '2', 'incremental:custom-target/profile/incremental incremental:debug/incremental',
      '1', 'rustc test-version', 'cargo test-version']);
    expect(lru).toEqual([utc, '2', 'lru:tmp', '1', 'rustc test-version', 'cargo test-version']);
  });

  it('leaves an under-cap cache alone', () => {
    const f = fixture();
    f.plant('debug/incremental/a/data');
    f.plant('release-out/setup.exe');

    expect(f.guard().stdout).toBe('disk-guard: ok\n');
    for (const file of ['debug/incremental/a/data', 'release-out/setup.exe']) {
      expect(readFileSync(join(f.target, file))).toEqual(Buffer.alloc(1024, 120));
    }
    expect(existsSync(f.log)).toBe(false);
  });

  it('fails without trimming when it cannot measure the cache', () => {
    const f = fixture();
    f.plant('debug/incremental/a/data', 140);
    f.helper('du', 'exit 1');

    const result = f.guard();
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('could not measure');
    expect(existsSync(join(f.target, 'debug/incremental/a/data'))).toBe(true);
    expect(existsSync(f.log)).toBe(false);
  });

  it('re-checks free space after trimming and recovers when trim restores headroom', () => {
    const f = fixture();
    f.plant('debug/incremental/a/data', 80);
    f.plant('debug/deps/a.rlib');
    const inc = join(f.target, 'debug/incremental');
    f.helper('df', `free=$([[ -d "${inc}" ]] && echo 20 || echo 30)\necho "Filesystem 1024-blocks Used Available Capacity Mounted"\necho "/dev/sdz 999999999 0 $((free * 1048576)) 10% /"`);

    const result = f.guardEnv({ KALEM_MAX_TARGET_GB: '45', KALEM_MIN_FREE_GB: '25' });
    expect(result.status).toBe(0);
    expect(result.stdout).toBe('disk-guard: ok\n');
    expect(existsSync(inc)).toBe(false);
    expect(existsSync(join(f.target, 'debug/deps/a.rlib'))).toBe(true);
  });

  it('still fails when free space remains below min_free after trimming and keeps protected outputs', () => {
    const f = fixture();
    f.plant('debug/incremental/a/data', 80);
    f.plant('release-out/setup.exe');
    f.helper('df', `echo "Filesystem 1024-blocks Used Available Capacity Mounted"\necho "/dev/sdz 999999999 0 ${20 * 1048576} 10% /"`);

    const result = f.guardEnv({ KALEM_MAX_TARGET_GB: '45', KALEM_MIN_FREE_GB: '25' });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('only 20 GB free');
    expect(existsSync(join(f.target, 'debug/incremental'))).toBe(false);
    expect(existsSync(join(f.target, 'release-out/setup.exe'))).toBe(true);
  });

  it('does not wipe an under-cap target cache when only another mount is low', () => {
    const f = fixture();
    f.plant('debug/incremental/a/data', 80);
    f.helper('df', `path="\${!#}"; free=$([[ "$path" == "/" ]] && echo 20 || echo 80)\necho "Filesystem 1024-blocks Used Available Capacity Mounted"\necho "/dev/sdz 999999999 0 $((free * 1048576)) 10% $path"`);

    const result = f.guardEnv({ KALEM_MAX_TARGET_GB: '45', KALEM_MIN_FREE_GB: '25' });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain('only 20 GB free on /');
    expect(existsSync(join(f.target, 'debug/incremental/a/data'))).toBe(true);
    expect(existsSync(f.log)).toBe(false);
  });

  describe('default target cap and fail-closed measurement', () => {
    function setupPlatformCap(opts: {
      os: 'Linux' | 'Darwin';
      sizeKib: number;
      availKib?: number;
      targetGb: number;
      procVersion?: string;
      hasWslMnt?: boolean;
      extraEnv?: Record<string, string>;
    }) {
      const f = fixture();
      const procFile = join(dirname(f.target), 'proc-version');
      writeFileSync(procFile, opts.procVersion ?? 'Linux version 6.12.0-arch1-1 (linux@archlinux)\n');
      const wslMnt = join(dirname(f.target), 'wsl-mnt-c');
      if (opts.hasWslMnt) mkdirSync(wslMnt);

      f.plant('debug/incremental/a/data', 10);
      f.plant('debug/deps/a.rlib', 10);

      f.helper('uname', `if [[ \${1:-} == -s ]]; then echo "${opts.os}"; else /usr/bin/uname "$@"; fi`);
      f.helper('du', [
        'if [[ -d "' + join(f.target, 'debug/incremental') + '" ]]; then',
        `  gb=${opts.targetGb}`,
        'else',
        '  gb=10',
        'fi',
        opts.os === 'Darwin'
          ? 'echo "$((gb * 1048576))\t$2"'
          : 'printf "%s\\t%s\\0" "$gb" "${!#}"',
      ].join('\n'));

      const avail = opts.availKib ?? 100 * 1048576;
      f.helper('df', `echo "Filesystem 1024-blocks Used Available Capacity Mounted"\necho "/dev/disk1 ${opts.sizeKib} 0 ${avail} 50% /"`);

      const env: Record<string, string> = {
        KALEM_MAX_TARGET_GB: '',
        KALEM_MIN_FREE_GB: '25',
        KALEM_DISK_GUARD_PROC_VERSION: procFile,
        KALEM_DISK_GUARD_WSL_MNT: wslMnt,
        ...opts.extraEnv,
      };
      return { f, result: f.guardEnv(env) };
    }

    it('uses exact 150 GB default cap on native Linux when target FS is 200 GiB (150 stays, 151 trims)', () => {
      const keep = setupPlatformCap({ os: 'Linux', sizeKib: 200 * 1048576, targetGb: 150 });
      expect(keep.result.status).toBe(0);
      expect(existsSync(join(keep.f.target, 'debug/incremental'))).toBe(true);

      const trim = setupPlatformCap({ os: 'Linux', sizeKib: 200 * 1048576, targetGb: 151 });
      expect(trim.result.status).toBe(0);
      expect(existsSync(join(trim.f.target, 'debug/incremental'))).toBe(false);
    });

    it('keeps exact 45 GB default cap on native Linux when target FS is 199.5 GiB (45 stays, 46 trims)', () => {
      const size199_5 = Math.floor(199.5 * 1048576);
      const keep = setupPlatformCap({ os: 'Linux', sizeKib: size199_5, targetGb: 45 });
      expect(keep.result.status).toBe(0);
      expect(existsSync(join(keep.f.target, 'debug/incremental'))).toBe(true);

      const trim = setupPlatformCap({ os: 'Linux', sizeKib: size199_5, targetGb: 46 });
      expect(trim.result.status).toBe(0);
      expect(existsSync(join(trim.f.target, 'debug/incremental'))).toBe(false);
    });

    it('floors 24.5 GiB available space to 24 GiB and fails the 25 GiB floor', () => {
      const { result } = setupPlatformCap({
        os: 'Linux',
        sizeKib: 500 * 1048576,
        availKib: Math.floor(24.5 * 1048576),
        targetGb: 10,
      });
      expect(result.status).toBe(1);
      expect(result.stderr).toContain('only 24 GB free');
    });

    it('keeps 45 GB default cap on WSL detected via /proc/version even without /mnt/c', () => {
      const { f, result } = setupPlatformCap({
        os: 'Linux',
        sizeKib: 500 * 1048576,
        targetGb: 46,
        hasWslMnt: false,
        procVersion: 'Linux version 6.6.87-microsoft-standard-WSL2\n',
      });
      expect(result.status).toBe(0);
      expect(existsSync(join(f.target, 'debug/incremental'))).toBe(false);
    });

    it('keeps 45 GB default cap on WSL when /mnt/c exists', () => {
      const { f, result } = setupPlatformCap({
        os: 'Linux',
        sizeKib: 500 * 1048576,
        targetGb: 46,
        hasWslMnt: true,
      });
      expect(result.status).toBe(0);
      expect(existsSync(join(f.target, 'debug/incremental'))).toBe(false);
    });

    it('keeps 45 GB default cap on Darwin regardless of filesystem size', () => {
      const { f, result } = setupPlatformCap({ os: 'Darwin', sizeKib: 500 * 1048576, targetGb: 46 });
      expect(result.status).toBe(0);
      expect(existsSync(join(f.target, 'debug/incremental'))).toBe(false);
    });

    it('honors explicit KALEM_MAX_TARGET_GB override on native Linux', () => {
      const { f, result } = setupPlatformCap({
        os: 'Linux',
        sizeKib: 500 * 1048576,
        targetGb: 61,
        extraEnv: { KALEM_MAX_TARGET_GB: '60' },
      });
      expect(result.status).toBe(0);
      expect(existsSync(join(f.target, 'debug/incremental'))).toBe(false);
    });

    it('fails closed when df prints numeric output with nonzero exit without trimming cache', () => {
      const f = fixture();
      f.plant('debug/incremental/a/data', 10);
      f.helper('df', `echo "Filesystem 1024-blocks Used Available Capacity Mounted"\necho "/dev/disk1 ${500 * 1048576} 0 ${100 * 1048576} 50% /"\nexit 1`);
      f.helper('du', 'printf "100\\t%s\\0" "${!#}"');

      const result = f.guardEnv({ KALEM_MAX_TARGET_GB: '', KALEM_MIN_FREE_GB: '25' });
      expect(result.status).toBe(1);
      expect(result.stderr).toContain('could not measure');
      expect(existsSync(join(f.target, 'debug/incremental/a/data'))).toBe(true);
    });

    it('fails closed without trimming a 100 GB cache when the first capacity df fails and later df calls succeed', () => {
      const f = fixture();
      const procFile = join(dirname(f.target), 'proc-version');
      const wslMnt = join(dirname(f.target), 'wsl-mnt-c');
      const dfMarker = join(dirname(f.target), 'df-seen');
      writeFileSync(procFile, 'Linux version 6.12.0-arch1-1 (linux@archlinux)\n');
      f.plant('debug/incremental/a/data', 10);
      f.helper('uname', 'if [[ ${1:-} == -s ]]; then echo "Linux"; else /usr/bin/uname "$@"; fi');
      f.helper('du', 'printf "100\\t%s\\0" "${!#}"');
      f.helper('df', [
        `if [[ ! -e ${JSON.stringify(dfMarker)} ]]; then`,
        `  touch ${JSON.stringify(dfMarker)}`,
        '  exit 1',
        'fi',
        'echo "Filesystem 1024-blocks Used Available Capacity Mounted"',
        `echo "/dev/disk1 ${500 * 1048576} 0 ${100 * 1048576} 50% /"`,
      ].join('\n'));

      const result = f.guardEnv({
        KALEM_MAX_TARGET_GB: '',
        KALEM_MIN_FREE_GB: '25',
        KALEM_DISK_GUARD_PROC_VERSION: procFile,
        KALEM_DISK_GUARD_WSL_MNT: wslMnt,
      });
      expect(result.status).toBe(1);
      expect(result.stderr).toContain('could not measure filesystem capacity');
      expect(existsSync(join(f.target, 'debug/incremental/a/data'))).toBe(true);
    });

    it('checks and fails on low free space on a separate target mount while / has plenty', () => {
      const f = fixture();
      f.plant('debug/incremental/a/data', 80);
      f.plant('release-out/setup.exe', 10);
      f.helper('df', `path="\${!#}"; free=$([[ "$path" == "/" ]] && echo 200 || echo 15)\necho "Filesystem 1024-blocks Used Available Capacity Mounted"\necho "/dev/sdz ${500 * 1048576} 0 $((free * 1048576)) 10% $path"`);

      const result = f.guardEnv({ KALEM_MAX_TARGET_GB: '45', KALEM_MIN_FREE_GB: '25' });
      expect(result.status).toBe(1);
      expect(result.stderr).toContain(`only 15 GB free on ${f.target}`);
      expect(existsSync(join(f.target, 'debug/incremental'))).toBe(false);
      expect(existsSync(join(f.target, 'release-out/setup.exe'))).toBe(true);
    });
  });
});
