import { describe, expect, it } from 'vitest';
import { syncSizeText } from './size';

describe('Sync decimal sizes', () => {
  it.each([
    [0, '0 B'],
    [999, '999 B'],
    [1_000, '1 KB'],
    [1_050, '1.1 KB'],
    [999_999, '1 MB'],
    [100_000_000, '100 MB'],
    [5_000_000_000, '5 GB'],
  ])('formats %i bytes as %s', (bytes, display) => {
    expect(syncSizeText(bytes)).toBe(display);
  });
});
