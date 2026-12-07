import { describe, expect, it, vi } from 'vitest';
import type { CodexEntry } from '../ipc';
import {
  buildEntryMenuItems,
  buildNewEntryMenuItems,
  distinctAliases,
  entrySubtitle,
  firstMetaFact,
  kindPatch,
  matchesQuery,
  newEntryTitle,
} from './browse';

function makeEntry(overrides: Partial<CodexEntry> = {}): CodexEntry {
  return {
    id: 'e1',
    kind: 'character',
    title: 'Hana Mori',
    aliases: [],
    summary: '',
    tint: null,
    meta: {},
    path: 'codex/e1.md',
    link: true,
    family: [],
    name: null,
    ...overrides,
  };
}

function alias(text: string, disabled = false) {
  return { text, case: 'auto' as const, disabled };
}

describe('codex browse helpers', () => {
  it('matchesQuery searches title, summary, aliases, and string metadata', () => {
    const entry = makeEntry({
      title: 'Hana Mori',
      summary: 'Lantern maker',
      aliases: [alias('Kuro')],
      meta: { region: 'Kyoto', age: 29 },
    });

    expect(matchesQuery(entry, '')).toBe(true);
    expect(matchesQuery(entry, 'mori')).toBe(true);
    expect(matchesQuery(entry, 'lantern')).toBe(true);
    expect(matchesQuery(entry, 'kuro')).toBe(true);
    expect(matchesQuery(entry, 'kyoto')).toBe(true);
    expect(matchesQuery(entry, '29')).toBe(false);
    expect(matchesQuery(entry, 'osaka')).toBe(false);
  });

  it('entrySubtitle prefers summary, then role/occupation, then first enabled alias', () => {
    expect(entrySubtitle(makeEntry({ summary: 'Quiet watcher', meta: { role: 'Scout' } }))).toBe('Quiet watcher');
    expect(entrySubtitle(makeEntry({ meta: { role: ' Lead ', occupation: ' Archivist ' } }))).toBe('Lead · Archivist');
    expect(entrySubtitle(makeEntry({ meta: { role: '   ', occupation: 'Scribe' } }))).toBe('Scribe');
    expect(
      entrySubtitle(
        makeEntry({
          aliases: [alias('Skipped', true), alias('Moth')],
        }),
      ),
    ).toBe('Moth');
    expect(entrySubtitle(makeEntry())).toBe('');
  });

  it('firstMetaFact picks the first non-blank string in priority order', () => {
    expect(firstMetaFact(makeEntry({ meta: { era: 'Meiji', region: 'Edo' } }))).toBe('Edo');
    expect(firstMetaFact(makeEntry({ meta: { role: '  ', owner: '  Ken  ' } }))).toBe('Ken');
    expect(firstMetaFact(makeEntry({ meta: { age: 40 } }))).toBe('');
  });

  it('distinctAliases filters disabled and title-overlapping aliases and caps at two', () => {
    const entry = makeEntry({
      title: 'Hana Mori',
      aliases: [
        alias('Hana'),
        alias('Lady Mori'),
        alias('Shadow', true),
        alias('Red Crane'),
        alias('Night Owl'),
        alias('Third Alias'),
      ],
    });
    expect(distinctAliases(entry)).toBe('Red Crane · Night Owl');
  });

  it('kindPatch builds builtin and custom kind patches', () => {
    expect(kindPatch('place')).toEqual({ kind: 'place' });
    expect(kindPatch('custom:faction')).toEqual({ kind: 'custom', custom_kind: 'faction' });
  });

  it('newEntryTitle resolves builtin and custom kind labels', () => {
    expect(newEntryTitle('character', (k) => k).length).toBeGreaterThan(0);
    expect(newEntryTitle('custom:faction', () => 'Faction')).toContain('Faction');
  });

  it('buildNewEntryMenuItems and buildEntryMenuItems wire actions cleanly', () => {
    const onCreate = vi.fn();
    const onCustom = vi.fn();
    const onTemplate = vi.fn();
    const newItems = buildNewEntryMenuItems({
      keys: ['character', 'custom:faction'],
      labelFor: (k) => k,
      onCreate,
      onCustom,
      onTemplate,
    });
    expect(newItems.map((i) => i.id)).toEqual(['character', 'custom:faction', 'custom', 'template']);
    if (!('kind' in newItems[0])) newItems[0].run();
    if (!('kind' in newItems[2])) newItems[2].run();
    if (!('kind' in newItems[3])) newItems[3].run();
    expect(onCreate).toHaveBeenCalledWith('character');
    expect(onCustom).toHaveBeenCalledOnce();
    expect(onTemplate).toHaveBeenCalledOnce();

    const onChangeKind = vi.fn();
    const entry = makeEntry({ id: 'c1', kind: 'character' });
    const entryItems = buildEntryMenuItems(entry, {
      keys: ['character', 'place'],
      labelFor: (k) => k,
      tintFor: (k) => k,
      onOpen: vi.fn(),
      onRename: vi.fn(),
      onChangeKind,
      onSaveTemplate: vi.fn(),
      onTrash: vi.fn(),
    });
    const kindGroup = entryItems[2];
    expect('kind' in kindGroup && kindGroup.kind === 'group').toBe(true);
    if ('kind' in kindGroup && kindGroup.kind === 'group') {
      kindGroup.choices[0].run();
      expect(onChangeKind).not.toHaveBeenCalled();
      kindGroup.choices[1].run();
      expect(onChangeKind).toHaveBeenCalledWith('c1', 'place');
    }
  });
});
