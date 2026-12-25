import { describe, expect, it } from 'vitest';

import { archPkgver, verifyPkgbuildVersion } from './arch-version';

describe('archPkgver', () => {
  it('maps monotonic alpha/beta/rc and final semver versions to makepkg pkgver values', () => {
    expect(archPkgver('0.1.0-alpha.6')).toBe('0.1.0alpha.6');
    expect(archPkgver('0.1.0-beta.1')).toBe('0.1.0beta.1');
    expect(archPkgver('0.1.0-rc.2')).toBe('0.1.0rc.2');
    expect(archPkgver('0.1.0')).toBe('0.1.0');
  });

  it('rejects versions that invert pacman vercmp ordering or collide', () => {
    expect(() => archPkgver('0.1.0-1')).toThrow();
    expect(() => archPkgver('0.1.0-beta.0')).toThrow();
    expect(() => archPkgver('0.1.0-beta.01')).toThrow();
    expect(() => archPkgver('0.1.0-alpha-1')).toThrow();
    expect(() => archPkgver('1.2.3-beta-hotfix.1')).toThrow();
    expect(() => archPkgver('0.1.0-preview.1')).toThrow();
    expect(() => archPkgver('0.1.0+build.1')).toThrow();
    expect(() => archPkgver('0.1.0:1')).toThrow();
    expect(() => archPkgver('not-a-version')).toThrow();
  });

  it('verifies PKGBUILD pkgver, _upstream_ver, and pkgrel=1 with no duplicate keys', () => {
    const good = '_upstream_ver=0.1.0-beta.1\npkgver=0.1.0beta.1\npkgrel=1\n';
    expect(verifyPkgbuildVersion(good, '0.1.0-beta.1')).toBe('0.1.0beta.1');
    expect(() => verifyPkgbuildVersion(good, '0.1.0-beta.2')).toThrow(/pkgver=0\.1\.0beta\.1/);
    expect(() => verifyPkgbuildVersion('pkgver=0.1.0beta.1\npkgrel=1\n', '0.1.0-beta.1')).toThrow(/_upstream_ver=/);
    expect(() => verifyPkgbuildVersion('_upstream_ver=0.1.0-beta.1\npkgver=0.1.0beta.1\npkgrel=2\n', '0.1.0-beta.1')).toThrow(/pkgrel=2/);
    expect(() => verifyPkgbuildVersion(`${good}pkgver=0.1.0beta.1\n`, '0.1.0-beta.1')).toThrow(/found 2/);
  });
});
