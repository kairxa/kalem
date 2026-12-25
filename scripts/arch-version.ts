import { readFileSync } from 'node:fs';

const SEMVER_ARCH = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.([1-9]\d*))?$/;

export function archPkgver(version: string): string {
  const match = SEMVER_ARCH.exec(version);
  if (!match) {
    throw new Error(`Unsupported Arch release version: ${version}`);
  }
  const [, major, minor, patch, stage, serial] = match;
  if (!stage) return `${major}.${minor}.${patch}`;
  return `${major}.${minor}.${patch}${stage}.${serial}`;
}

function singleAssignment(text: string, key: string): string {
  const matches = [...text.matchAll(new RegExp(`^${key}=([^\\s]+)$`, 'gm'))];
  if (matches.length !== 1) {
    throw new Error(`packaging/arch/PKGBUILD must define ${key}= exactly once (found ${matches.length})`);
  }
  return matches[0][1];
}

export function verifyPkgbuildVersion(pkgbuildText: string, version: string): string {
  const expected = archPkgver(version);
  const pkgver = singleAssignment(pkgbuildText, 'pkgver');
  if (pkgver !== expected) {
    throw new Error(`packaging/arch/PKGBUILD has pkgver=${pkgver}, expected ${expected} for ${version}`);
  }
  const upstream = singleAssignment(pkgbuildText, '_upstream_ver');
  if (upstream !== version) {
    throw new Error(`packaging/arch/PKGBUILD has _upstream_ver=${upstream}, expected ${version}`);
  }
  const pkgrel = singleAssignment(pkgbuildText, 'pkgrel');
  if (pkgrel !== '1') {
    throw new Error(`packaging/arch/PKGBUILD has pkgrel=${pkgrel}, expected 1`);
  }
  return expected;
}

if (import.meta.main) {
  const { version } = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')) as { version: string };
  const pkgbuild = readFileSync('packaging/arch/PKGBUILD', 'utf8');
  console.log(verifyPkgbuildVersion(pkgbuild, version));
}
