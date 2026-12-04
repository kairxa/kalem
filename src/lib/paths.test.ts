import { describe, expect, it } from 'vitest';
import { folderName, joinPath } from './paths';

describe('paths', () => {
  it('makes a safe folder name', () => {
    expect(folderName('  The Lantern: Ferry?  ')).toBe('The Lantern Ferry');
    expect(folderName('Kisah Satō...')).toBe('Kisah Satō');
    expect(folderName('Cafe\u0301')).toBe('Café');
    expect(folderName('///')).toBe('kalem-project');
  });

  it('joins with the parent separator', () => {
    expect(joinPath('C:\\Users\\kairx\\Documents', 'Novel')).toBe('C:\\Users\\kairx\\Documents\\Novel');
    expect(joinPath('/home/me/', 'Novel')).toBe('/home/me/Novel');
    expect(joinPath('/home/me', 'Novel')).toBe('/home/me/Novel');
  });
});
