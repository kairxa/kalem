import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { hasSigningPassword, pinnedDistribution, pinnedWrapper, trackedAndroidKeys } from './check-android-config';

const wrapper = 'src-tauri/gen/android/gradle/wrapper';

describe('Android config checks', () => {
  it('rejects a changed or missing distribution checksum', () => {
    const properties = readFileSync(`${wrapper}/gradle-wrapper.properties`, 'utf8');
    expect(pinnedDistribution(properties)).toBe(true);
    expect(pinnedDistribution(properties.replace('9c0f7f', '000000'))).toBe(false);
    expect(pinnedDistribution(properties.replace(/^distributionSha256Sum=.*\n/m, ''))).toBe(false);
  });

  it('rejects a changed wrapper jar', () => {
    const jar = readFileSync(`${wrapper}/gradle-wrapper.jar`);
    expect(pinnedWrapper(jar)).toBe(true);
    jar[0] ^= 1;
    expect(pinnedWrapper(jar)).toBe(false);
  });

  it('identifies tracked keystores and keystore settings', () => {
    const keys = ['credentials.jks', 'android/debug.keystore', 'android/keystore.properties'];
    expect(trackedAndroidKeys([...keys, 'android/gradle.properties'])).toEqual(keys);
  });

  it('identifies signing config with literal or indirect passwords', () => {
    expect(hasSigningPassword('signingConfigs { create("release") { storePassword = variable } }')).toBe(true);
    expect(hasSigningPassword('signingConfigs { create("release") { keyPassword = "planted" } }')).toBe(true);
    expect(hasSigningPassword('signingConfigs { create("release") { keyAlias = "kalem" } }')).toBe(false);
  });
});
