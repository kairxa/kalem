import { afterEach, describe, expect, it } from 'vitest';
import { setLocale } from '../i18n';
import { findTag, tagName } from './tags';

afterEach(() => setLocale('en'));

describe('tags', () => {
  it('names: kalem.yaml name, else the translated default, else the id', () => {
    expect(tagName({ id: 'draft', name: null, color: 'ai' }, 'status')).toBe('Draft');
    expect(tagName({ id: 'draft', name: 'First pass', color: 'ai' }, 'status')).toBe('First pass');
    expect(tagName({ id: 'vn-route', name: null, color: 'ai' }, 'label')).toBe('VN route');
    expect(tagName({ id: 'blocked', name: null, color: 'kaki' }, 'status')).toBe('blocked');
    expect(tagName({ id: 'idea', name: null, color: 'nezumi' }, 'status')).toBe('Idea');
    setLocale('id');
    expect(tagName({ id: 'todo', name: null, color: 'nezumi' }, 'status')).toBe('Belum');
    expect(tagName({ id: 'chapter', name: null, color: 'kuchiba' }, 'label')).toBe('Bab');
  });

  it('finds a definition; an unlisted id is neutral nezumi', () => {
    const defs = [{ id: 'draft', name: null, color: 'ai' as const }];
    expect(findTag(defs, 'draft')).toBe(defs[0]);
    expect(findTag(defs, 'wip')).toEqual({ id: 'wip', name: null, color: 'nezumi' });
    expect(findTag(defs, null)).toBeNull();
    expect(findTag(defs, '')).toBeNull();
  });

  it('matches ids ignoring case and spaces, preferring an exact match', () => {
    const defs = [
      { id: 'draft', name: null, color: 'ai' as const },
      { id: 'Draft', name: 'Other', color: 'kaki' as const },
    ];
    expect(findTag(defs.slice(0, 1), 'Draft')).toBe(defs[0]);
    expect(findTag(defs.slice(0, 1), ' DRAFT ')).toBe(defs[0]);
    expect(findTag(defs, 'Draft')).toBe(defs[1]);
    expect(findTag(defs, '  ')).toBeNull();
  });
});
