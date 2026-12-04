import { describe, expect, it } from 'vitest';
import { entryFieldText, entryFieldValue } from './fields';

describe('entry fields', () => {
  it('multi-line text, maps and lists of maps are read-only; one-line values edit as they are', () => {
    expect(entryFieldText('Born in Kobe.\nMoved at 12.')).toEqual({ text: 'Born in Kobe.\nMoved at 12.', editable: false });
    expect(entryFieldText({ a: 1 }).editable).toBe(false);
    expect(entryFieldText([{ a: 1 }]).editable).toBe(false);
    expect(entryFieldText(['a, b', 'c']).editable).toBe(false);
    expect(entryFieldText('two  spaces ')).toEqual({ text: 'two  spaces ', editable: true });
    expect(entryFieldText(['brave', 'loyal'])).toEqual({ text: 'brave, loyal', editable: true });
    expect(entryFieldText(31)).toEqual({ text: '31', editable: true });
    expect(entryFieldText(true)).toEqual({ text: 'true', editable: true });
    expect(entryFieldText(null)).toEqual({ text: '', editable: true });
    expect(entryFieldText(undefined)).toEqual({ text: '', editable: true });
  });

  it('an edit keeps the stored type where the text fits it', () => {
    expect(entryFieldValue(['brave', 'loyal'], 'brave, loyal, stubborn')).toEqual(['brave', 'loyal', 'stubborn']);
    expect(entryFieldValue([], ' a ,, b ')).toEqual(['a', 'b']);
    expect(entryFieldValue([1, 2], '1, 2, 3')).toEqual([1, 2, 3]);
    expect(entryFieldValue(31, '32')).toBe(32);
    expect(entryFieldValue(31, 'about 30')).toBe('about 30');
    expect(entryFieldValue(31, '')).toBe('');
    expect(entryFieldValue(false, 'True')).toBe(true);
    expect(entryFieldValue(false, 'maybe')).toBe('maybe');
    expect(entryFieldValue('', '  lead ')).toBe('lead');
    expect(entryFieldValue(undefined, 'x')).toBe('x');
  });
});
