import { describe, expect, it } from 'vitest';
import stems from '../../src-tauri/tests/fixtures/contract/stems.json';
import { fileMatchesTitle, stemFromTitle } from './naming';

describe('alpha.2: naming (a port of Rust stem_for_title)', () => {
  it('matches the table Rust is checked against', () => {
    for (const [title, stem] of stems.cases) expect(stemFromTitle(title), JSON.stringify(title)).toBe(stem);
  });

  it('U7: a file already named for its title needs no "Rename file to match title"', () => {
    expect(fileMatchesTitle({ kind: 'doc', title: 'Platform at Dusk', path: 'manuscript/one/Platform at Dusk.md' })).toBe(true);
    expect(fileMatchesTitle({ kind: 'doc', title: 'Bab 1: Pulang?', path: 'manuscript/Bab 1 Pulang.md' })).toBe(true);
    expect(fileMatchesTitle({ kind: 'folder', title: 'Part One', path: 'manuscript/Part One' })).toBe(true);
    expect(fileMatchesTitle({ kind: 'doc', title: 'Platform at Night', path: 'manuscript/one/Platform at Dusk.md' })).toBe(false);
    expect(fileMatchesTitle({ kind: 'doc', title: 'Rooftop', path: 'manuscript/Rooftop-2.md' })).toBe(false);
    expect(fileMatchesTitle({ kind: 'doc', title: 'rooftop', path: 'manuscript/Rooftop.md' })).toBe(false);
  });
});
