import { afterEach, describe, expect, it } from 'vitest';
import { FLAG_NAMES, flagDef, FLAGS_STORAGE_KEY, isEnabled, resolveFlag } from './flags';

afterEach(() => localStorage.removeItem(FLAGS_STORAGE_KEY));

describe('flags', () => {
  it('every flag ships off and carries its purpose and remove-by', () => {
    expect(FLAG_NAMES.length).toBeGreaterThan(0);
    for (const name of FLAG_NAMES) {
      const def = flagDef(name);
      expect(def.default, name).toBe(false);
      expect(def.purpose.trim(), name).not.toBe('');
      expect(def.removeBy.trim(), name).not.toBe('');
    }
  });

  it('a production build ignores every override', () => {
    for (const name of FLAG_NAMES) {
      const def = flagDef(name);
      expect(resolveFlag(def, { prod: true, env: '1', stored: true }), name).toBe(def.default);
      expect(resolveFlag(def, { prod: true, env: '1' }), name).toBe(def.default);
      expect(resolveFlag(def, { prod: true, stored: true }), name).toBe(def.default);
      expect(resolveFlag(def, { prod: true }), name).toBe(def.default);
    }
  });

  it('in dev the env var wins, then the store, then the default', () => {
    const def = flagDef(FLAG_NAMES[0]);
    expect(resolveFlag(def, { prod: false, env: '1', stored: false })).toBe(true);
    expect(resolveFlag(def, { prod: false, env: 'true', stored: false })).toBe(true);
    expect(resolveFlag(def, { prod: false, env: '0', stored: true })).toBe(false);
    expect(resolveFlag(def, { prod: false, stored: true })).toBe(true);
    expect(resolveFlag(def, { prod: false, stored: 'yes' })).toBe(def.default);
    expect(resolveFlag(def, { prod: false })).toBe(def.default);
  });

  it('isEnabled reads the dev-only store and nothing else', () => {
    expect(isEnabled('example')).toBe(false);
    localStorage.setItem(FLAGS_STORAGE_KEY, '{"example": true}');
    expect(isEnabled('example')).toBe(true);
    localStorage.setItem(FLAGS_STORAGE_KEY, 'not json');
    expect(isEnabled('example')).toBe(false);
  });
});
