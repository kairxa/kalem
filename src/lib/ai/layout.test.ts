import { describe, expect, it } from 'vitest';
import { shouldFold } from './layout';

describe('shouldFold', () => {
  it('folds on laptop widths, not on a wide window; the boundary is the Write sheet', () => {
    expect(shouldFold(1280)).toBe(true);
    expect(shouldFold(1440)).toBe(true);
    expect(shouldFold(1920)).toBe(false);
    expect(shouldFold(1731)).toBe(true);
    expect(shouldFold(1732)).toBe(false);
  });
});
