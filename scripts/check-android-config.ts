import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { androidVersionCode } from './android-version';

const ANDROID_PROJECT = 'src-tauri/gen/android';
const DIST = 'distributionUrl=https\\://services.gradle.org/distributions/gradle-9.6.1-bin.zip';
const DIST_CHECKSUM = 'distributionSha256Sum=9c0f7faeeb306cb14e4279a3e084ca6b596894089a0638e68a07c945a32c9e14';
const LOCKFILES = [
  'buildscript-gradle.lockfile', 'buildSrc/gradle.lockfile', 'gradle/locks/app.lockfile',
  'gradle/locks/tauri-android.lockfile', 'gradle/locks/tauri-plugin-dialog.lockfile',
];
const JAR_SHA256 = '497c8c2a7e5031f6aa847f88104aa80a93532ec32ee17bdb8d1d2f67a194a9c7';

export function pinnedDistribution(properties: string): boolean {
  const lines = properties.split(/\r?\n/);
  return lines.filter((line) => /^\s*distribution(?:Url|Sha256Sum)\b/.test(line)).join('\n') ===
    [DIST, DIST_CHECKSUM].join('\n') &&
    ['distributionBase=GRADLE_USER_HOME', 'distributionPath=wrapper/dists',
      'zipStoreBase=GRADLE_USER_HOME', 'zipStorePath=wrapper/dists'].every((expected) => {
      const property = expected.split('=')[0];
      const found = lines.filter((line) => line.trimStart().startsWith(property));
      return found.length === 1 && found[0] === expected;
    });
}

export function pinnedWrapper(jar: Uint8Array): boolean {
  return createHash('sha256').update(jar).digest('hex') === JAR_SHA256;
}

export function trackedAndroidKeys(tracked: string[]): string[] {
  return tracked.filter((name) => /(?:\.(?:jks|keystore)$|(?:^|\/)keystore\.properties$)/i.test(name));
}

export function hasSigningPassword(script: string): boolean {
  return /\bsigningConfigs\b/.test(script) && /\b(?:storePassword|keyPassword)\b/.test(script);
}

if (import.meta.main) {
  const read = (path: string) => readFileSync(path, 'utf8');
  const wrapper = `${ANDROID_PROJECT}/gradle/wrapper`;
  const failures: string[] = [];
  if (!pinnedDistribution(read(`${wrapper}/gradle-wrapper.properties`))) failures.push('Gradle distribution or checksum differs from the pin');
  if (!pinnedWrapper(readFileSync(`${wrapper}/gradle-wrapper.jar`))) failures.push('Gradle wrapper jar checksum differs from the pin');

  const metadata = `${ANDROID_PROJECT}/gradle/verification-metadata.xml`;
  if (!existsSync(metadata) || !/<verify-metadata>true<\/verify-metadata>[\s\S]*<sha256 value="[a-f0-9]{64}"/.test(read(metadata))) {
    failures.push('missing Gradle dependency verification checksums');
  }
  for (const lock of LOCKFILES) {
    const file = `${ANDROID_PROJECT}/${lock}`;
    if (!existsSync(file) || !/^.+:.+:.+=.+$/m.test(read(file))) failures.push(`missing Gradle dependency lock state: ${lock}`);
  }

  if (!process.argv.includes('--gradle-only')) {
    const gitFiles = (...args: string[]) => execFileSync('git', ['ls-files', '-z', ...args], { encoding: 'utf8' }).split('\0').filter(Boolean);
    for (const file of trackedAndroidKeys(gitFiles('--cached'))) failures.push(`tracked Android keystore file: ${file}`);
    const gradleScripts = gitFiles('--cached', '--others', '--exclude-standard', '--', ANDROID_PROJECT)
      .filter((file) => /(?:^|\/)build\.gradle(?:\.kts)?$/.test(file) && existsSync(file));
    for (const file of gradleScripts.filter((file) => hasSigningPassword(read(file)))) {
      failures.push(`password in Gradle signing configuration: ${file}`);
    }

    const { version } = JSON.parse(read('src-tauri/tauri.conf.json'));
    const config = JSON.parse(read('src-tauri/tauri.android.conf.json'));
    const code = androidVersionCode(version);
    if (config.bundle.android.versionCode !== code) failures.push(`Android versionCode must be ${code} for ${version} (bump with bun scripts/bump-version.ts <version>)`);
  }
  if (failures.length) {
    for (const failure of failures) console.error(`Android config: ${failure}`);
    process.exitCode = 1;
  } else {
    console.log('Android config checks passed');
  }
}
