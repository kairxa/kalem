import { describe, expect, it } from 'vitest';
import type { BinderNode, BinderTree, CodexEntry, ResearchItem } from '../ipc';
import { buildSwitcherCatalog, filterSwitcherItems, foldQuery } from './quickSwitcher';

function doc(id: string, title: string): BinderNode {
  return {
    id,
    kind: 'doc',
    title,
    path: `${id}.md`,
    status: null,
    label: null,
    synopsis: null,
    keywords: [],
    meta: {},
    doc_type: 'prose',
    compile: true,
    counts: { words: 10, chars: 50 },
    trashed_from: null,
    children: [],
  };
}

function folder(id: string, title: string, children: BinderNode[]): BinderNode {
  return {
    id,
    kind: 'folder',
    title,
    path: title,
    status: null,
    label: null,
    synopsis: null,
    keywords: [],
    meta: {},
    doc_type: null,
    compile: true,
    counts: { words: 0, chars: 0 },
    trashed_from: null,
    children,
  };
}

function makeCatalog() {
  const tree: BinderTree = {
    manuscript: folder('ms', 'Manuscript', [
      folder('ch1', 'Chapter 1', [doc('s1', 'Café Rain'), doc('s2', 'Midnight Harbor')]),
      doc('s3', 'Epilogue'),
    ]),
    trash: [doc('t1', 'Deleted Scene')],
  };
  const codexEntries: CodexEntry[] = [
    {
      id: 'c1',
      kind: 'character',
      custom_kind: null,
      title: 'Kaira',
      path: 'codex/kaira.md',
      tint: null,
      aliases: [
        { text: 'The Lantern', disabled: false },
        { text: 'OldAlias', disabled: true },
      ],
      summary: '',
      tags: [],
      fields: {},
    } as unknown as CodexEntry,
  ];
  const researchItems: ResearchItem[] = [
    { id: null, kind: 'pdf', title: 'Harbor Map', path: 'research/harbor-map.pdf', size: 1024 } as unknown as ResearchItem,
    { id: 'rn1', kind: 'note', title: 'Dock Notes', path: 'research/dock.md', size: 120 } as unknown as ResearchItem,
  ];
  return buildSwitcherCatalog({
    tree,
    codexEntries,
    codexKindLabel: () => 'Character',
    codexInk: () => 'akari',
    researchItems,
    commands: [
      { id: 'view:outliner', title: 'Outliner', subtitle: 'View' },
      { id: 'action:settings', title: 'Settings', subtitle: 'Action' },
    ],
  });
}

describe('quickSwitcher', () => {
  it('folds diacritics via NFD and ignores Trash nodes', () => {
    expect(foldQuery('Café   Été')).toBe('cafe ete');
    const catalog = makeCatalog();
    expect(catalog.some((i) => i.id === 't1')).toBe(false);
    const hits = filterSwitcherItems(catalog, 'cafe', 'all', []);
    expect(hits[0]?.uid).toBe('scene:s1');
    expect(hits[0]?.subtitle).toBe('Chapter 1');
  });

  it('matches enabled Codex aliases and ignores disabled aliases', () => {
    const catalog = makeCatalog();
    expect(filterSwitcherItems(catalog, 'lantern', 'all', [])[0]?.uid).toBe('codex:c1');
    expect(filterSwitcherItems(catalog, 'oldalias', 'all', [])).toHaveLength(0);
  });

  it('handles nullable Research item IDs via path fallback', () => {
    const catalog = makeCatalog();
    const pdf = filterSwitcherItems(catalog, 'harbor map', 'all', [])[0];
    expect(pdf?.uid).toBe('research:research/harbor-map.pdf');
    const note = filterSwitcherItems(catalog, 'dock notes', 'all', [])[0];
    expect(note?.uid).toBe('research:rn1');
  });

  it('shows pruned live recents on empty query in all mode, never in commands mode', () => {
    const catalog = makeCatalog();
    const recents = [
      { kind: 'scene' as const, key: 'missing-id' },
      { kind: 'codex' as const, key: 'c1' },
      { kind: 'research' as const, key: 'research/harbor-map.pdf' },
    ];
    const allEmpty = filterSwitcherItems(catalog, '', 'all', recents);
    expect(allEmpty[0]?.uid).toBe('codex:c1');
    expect(allEmpty[1]?.uid).toBe('research:research/harbor-map.pdf');

    const cmdEmpty = filterSwitcherItems(catalog, '', 'commands', recents);
    expect(cmdEmpty.every((i) => i.kind === 'command')).toBe(true);
    expect(cmdEmpty.map((i) => i.uid)).toEqual(['cmd:view:outliner', 'cmd:action:settings']);

    const gtPrefix = filterSwitcherItems(catalog, '>out', 'all', recents);
    expect(gtPrefix.map((i) => i.uid)).toEqual(['cmd:view:outliner']);
  });

  it('matches command aliases, classifies series books distinctly, and lifts the 40-item cap for empty commands mode', () => {
    const manyCommands = Array.from({ length: 45 }, (_, i) => ({
      id: (i === 0 ? 'action:web-copy' : `cmd-${i}`) as unknown as 'action:web-copy',
      title: i === 0 ? 'Copy for web' : `Command ${i}`,
      subtitle: 'Command',
      ...(i === 0 ? { aliases: ['ao3', 'wattpad', 'salin web'] } : {}),
    }));
    const catalog = buildSwitcherCatalog({
      tree: null,
      codexEntries: [],
      codexKindLabel: () => '',
      codexInk: () => 'akari',
      researchItems: [],
      commands: manyCommands,
      seriesBooks: [
        { project_id: 'b2', path: '/books/b2', title: 'Book Two', book_number: '2', seriesTitle: 'Lantern Cycle' },
      ],
    });
    const aliasHit = filterSwitcherItems(catalog, '>ao3', 'all', []);
    expect(aliasHit[0]?.uid).toBe('cmd:action:web-copy');

    const seriesHit = filterSwitcherItems(catalog, 'book two', 'all', []);
    expect(seriesHit[0]?.kind).toBe('series-book');
    expect(seriesHit[0]?.uid).toBe('series-book:b2');
    expect(seriesHit[0]?.id).toBe('b2');
    expect(seriesHit[0]?.seriesBookPath).toBe('/books/b2');

    const allCmds = filterSwitcherItems(catalog, '>', 'all', []);
    expect(allCmds).toHaveLength(46);
  });
});
