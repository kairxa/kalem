import { afterEach, describe, expect, it } from 'vitest';
import { registerSpineTile, spineTiles } from './spineTiles';

let off: (() => void) | null = null;
afterEach(() => off?.());

describe('registerSpineTile', () => {
  it('lists a tile while registered and removes it on the call it returns', () => {
    expect(spineTiles()).toEqual([]);
    off = registerSpineTile({ id: 'x-tile', label: () => 'X', icon: 'aside', tint: 'aside', expanded: () => false, run: () => {} });
    expect(spineTiles().map((t) => t.id)).toEqual(['x-tile']);
    off();
    off = null;
    expect(spineTiles()).toEqual([]);
  });
});
