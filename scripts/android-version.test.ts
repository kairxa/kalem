import { describe, expect, it } from 'vitest';
import { androidVersionCode } from './android-version';

describe('Android versionCode', () => {
  it('orders successive releases across stages and release-number boundaries', () => {
    const releases = [
      '0.1.0-alpha.4', '0.1.0-alpha.5', '0.1.0-alpha.299',
      '0.1.0-beta.1', '0.1.0-beta.299', '0.1.0-rc.1', '0.1.0-rc.399',
      '0.1.0', '0.1.1-alpha.1', '0.1.99', '0.2.0-alpha.1',
      '0.99.99', '1.0.0-alpha.1',
    ];
    const codes = releases.map(androidVersionCode);
    expect(codes[0]).toBe(100_004);
    expect(codes.every((code, i) => i === 0 || code > codes[i - 1])).toBe(true);
  });

  it.each(['0.1.0-alpha.0', '0.1.0-alpha.300', '0.1.0-rc.400', '0.1.100', '0.100.0', '210.0.0', '0.1.0-nightly.1'])(
    'refuses unsupported release %s',
    (version) => expect(() => androidVersionCode(version)).toThrow(),
  );
});
