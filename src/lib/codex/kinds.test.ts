import { describe, expect, it } from 'vitest';
import { cleanName, compareKinds, entryKey, freeInk, isCustomId, keyOf, nameProblem, pairOf, slugForName } from './kinds';

describe('alpha.2: custom Codex kinds (the twin of Rust core/codex/kinds.rs)', () => {
  it('keys and pairs', () => {
    expect(keyOf('place')).toBe('place');
    expect(keyOf('custom', 'creatures')).toBe('custom:creatures');
    expect(entryKey({ kind: 'custom', custom_kind: 'creatures' })).toBe('custom:creatures');
    expect(pairOf('custom:creatures')).toEqual({ kind: 'custom', custom_kind: 'creatures' });
    expect(pairOf('lore')).toEqual({ kind: 'lore', custom_kind: null });
  });

  it('ids and slugs as Rust makes them (the same cases as its tests)', () => {
    for (const ok of ['creatures', 'a', 'magic-1', 'x9']) expect(isCustomId(ok), ok).toBe(true);
    for (const bad of ['', '-a', 'a-', 'Creatures', 'my beasts', 'character', 'con', 'custom', 'a'.repeat(41)]) expect(isCustomId(bad), bad).toBe(false);
    expect(slugForName('Creatures', [])).toBe('creatures');
    expect(slugForName('  Magic & Spells! ', [])).toBe('magic-spells');
    expect(slugForName('Créatures Mágicas', [])).toBe('creatures-magicas');
    expect(slugForName('妖怪', [])).toBe('kind');
    expect(slugForName('Con', [])).toBe('con-2');
    expect(slugForName('Character!', [])).toBe('character-2');
    expect(slugForName('Creatures', ['creatures', 'creatures-2'])).toBe('creatures-3');
    const long = slugForName('word '.repeat(20), []);
    expect(long.length <= 40 && isCustomId(long)).toBe(true);
  });

  it('names: cleaned, and blank, long or taken refused (built-in names in both languages too)', () => {
    expect(cleanName('  Mythic\tBeasts \n')).toBe('Mythic Beasts');
    expect(cleanName('Zero​width')).toBe('Zero width');
    const others = [{ name: 'Factions' }];
    expect(nameProblem('Creatures', others)).toBeNull();
    expect(nameProblem('   ', others)).toBe('blank');
    expect(nameProblem('x'.repeat(41), others)).toBe('long');
    expect(nameProblem('é'.repeat(40), others)).toBeNull();
    for (const taken of ['factions', 'Characters', 'LORE', 'Tokoh', 'benda']) expect(nameProblem(taken, others), taken).toBe('taken');
  });

  it('order: built-ins, then listed custom kinds in order, then others by id; the first free colour', () => {
    const kinds = [
      { id: 'factions', name: 'Factions', color: 'ai' as const, listed: true },
      { id: 'creatures', name: 'Creatures', color: 'shu' as const, listed: true },
    ];
    const keys = ['custom:zeta', 'custom:creatures', 'lore', 'custom:factions', 'character'];
    expect([...keys].sort((a, b) => compareKinds(a, b, kinds))).toEqual(['character', 'lore', 'custom:factions', 'custom:creatures', 'custom:zeta']);
    expect(freeInk(kinds)).toBe('kuchiba');
    expect(freeInk([])).toBe('ai');
  });
});
