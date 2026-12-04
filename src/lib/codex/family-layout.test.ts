import { describe, expect, it } from 'vitest';
import type { CodexEntry, FamilyLink } from '../ipc';
import {
  buildFamilyGraph,
  CARD_W,
  COUSIN_GAP,
  lineageFocusIds,
  resolveEntryRelations,
} from './family-layout';

function char(id: string, title: string, family: FamilyLink[] = [], summary: string | null = null): CodexEntry {
  return {
    id,
    kind: 'character',
    title,
    aliases: [],
    summary,
    tint: null,
    meta: {},
    path: `codex/characters/${title}.md`,
    link: true,
    family,
    name: null,
  };
}

describe('buildFamilyGraph', () => {
  it('derives reciprocal relations from single-authority links and collapses legacy mirrors', () => {
    const entries = [
      char('sumi', 'Sumi Kisaragi', [{ relation: 'mother', of: 'mara' }]),
      char('mara', 'Mara Kisaragi', [
        { relation: 'child', of: 'sumi' },
        { relation: 'cousin', of: 'taro' },
      ]),
      char('taro', 'Taro Kisaragi'),
      char('kei', 'Kei Morita', [{ relation: 'uncle', of: 'mara' }]),
    ];

    const rels = resolveEntryRelations(entries);
    expect(rels.get('sumi')).toEqual([
      { relation: 'mother', otherId: 'mara', otherTitle: 'Mara Kisaragi', storedOnSelf: true },
    ]);
    expect(rels.get('mara')).toEqual(
      expect.arrayContaining([
        { relation: 'child', otherId: 'sumi', otherTitle: 'Sumi Kisaragi', storedOnSelf: true },
        { relation: 'cousin', otherId: 'taro', otherTitle: 'Taro Kisaragi', storedOnSelf: true },
        { relation: 'nibling', otherId: 'kei', otherTitle: 'Kei Morita', storedOnSelf: false },
      ]),
    );
    expect(rels.get('taro')).toEqual([
      { relation: 'cousin', otherId: 'mara', otherTitle: 'Mara Kisaragi', storedOnSelf: false },
    ]);
  });

  it('lays out a 25-character multi-cluster cast with local generation numbers and zero card overlaps', () => {
    const entries: CodexEntry[] = [
      char('g1', 'Haru Kisaragi', [
        { relation: 'spouse', of: 'g2' },
        { relation: 'father', of: 'p1' },
        { relation: 'father', of: 'p3' },
      ]),
      char('g2', 'Fumi Kisaragi', [
        { relation: 'mother', of: 'p1' },
        { relation: 'mother', of: 'p3' },
      ]),
      char('p1', 'Sumi Kisaragi', [
        { relation: 'spouse', of: 'p2' },
        { relation: 'mother', of: 'c1' },
        { relation: 'mother', of: 'c2' },
      ]),
      char('p2', 'Kenji Kisaragi', [
        { relation: 'father', of: 'c1' },
        { relation: 'father', of: 'c2' },
      ]),
      char('p3', 'Ren Kisaragi', [
        { relation: 'spouse', of: 'p4' },
        { relation: 'father', of: 'c3' },
        { relation: 'father', of: 'c4' },
      ]),
      char('p4', 'Aoi Kisaragi', [
        { relation: 'mother', of: 'c3' },
        { relation: 'mother', of: 'c4' },
      ]),
      char('c1', 'Mara Kisaragi', [{ relation: 'spouse', of: 's1' }]),
      char('s1', 'Jiro Sato'),
      char('c2', 'Yuki Kisaragi'),
      char('c3', 'Nori Kisaragi'),
      char('c4', 'Sora Kisaragi'),

      char('pf1', 'Mina Asano', [
        { relation: 'aunt', of: 'pf3' },
        { relation: 'sibling', of: 'pf2' },
      ]),
      char('pf2', 'Daiki Asano', [{ relation: 'uncle', of: 'pf4' }]),
      char('pf3', 'Rina Asano', [{ relation: 'cousin', of: 'pf4' }]),
      char('pf4', 'Kaito Asano', [{ relation: 'cousin', of: 'pf5' }]),
      char('pf5', 'Mei Asano'),

      char('m1', 'Tetsu Morita', [
        { relation: 'spouse', of: 'm2' },
        { relation: 'father', of: 'm3' },
        { relation: 'father', of: 'm4' },
      ]),
      char('m2', 'Yumi Morita', [
        { relation: 'mother', of: 'm3' },
        { relation: 'mother', of: 'm4' },
      ]),
      char('m3', 'Koji Morita'),
      char('m4', 'Hina Morita'),

      char('u1', 'Captain Ota'),
      char('u2', 'Inspector Vale'),
      char('u3', 'Dr. Chen'),
      char('u4', 'Ferryman Sen'),
      char('u5', 'Archivist Lin'),
    ];

    const graph = buildFamilyGraph(entries);
    expect(graph.issues).toEqual([]);
    expect(graph.unlinked).toHaveLength(5);
    expect(graph.clusters).toHaveLength(3);

    const kisaragi = graph.clusters[0];
    expect(kisaragi.name).toBe('Kisaragi');
    expect(kisaragi.memberIds).toHaveLength(11);
    expect(kisaragi.generationCount).toBe(3);
    expect(kisaragi.bands.map((b) => b.roman)).toEqual(['I', 'II', 'III']);

    const asano = graph.clusters.find((c) => c.name === 'Asano')!;
    expect(asano.generationCount).toBe(2);
    expect(asano.bands.map((b) => b.roman)).toEqual(['I', 'II']);
    expect(asano.directConnectors.some((d) => d.relation === 'cousin')).toBe(true);
    expect(asano.directConnectors.some((d) => d.relation === 'aunt')).toBe(true);
    expect(asano.directConnectors.some((d) => d.relation === 'uncle')).toBe(true);

    for (const cluster of graph.clusters) {
      for (let i = 0; i < cluster.cards.length; i++) {
        for (let j = i + 1; j < cluster.cards.length; j++) {
          const a = cluster.cards[i];
          const b = cluster.cards[j];
          if (a.gen === b.gen) {
            const gap = Math.abs(a.x - b.x) - CARD_W;
            expect(gap).toBeGreaterThanOrEqual(20);
          }
        }
      }
    }

    const rina = asano.cards.find((c) => c.entry.id === 'pf3')!;
    const kaito = asano.cards.find((c) => c.entry.id === 'pf4')!;
    expect(Math.abs(kaito.x - rina.x) - CARD_W).toBeGreaterThanOrEqual(COUSIN_GAP);

    const focus = lineageFocusIds(graph, 'c1');
    expect(focus.has('c1')).toBe(true);
    expect(focus.has('p1')).toBe(true);
    expect(focus.has('g1')).toBe(true);
    expect(focus.has('s1')).toBe(true);
  });

  it('detects ancestry cycles and direct cousin conflicts calmly without crashing', () => {
    const entries = [
      char('a', 'Alpha', [{ relation: 'mother', of: 'b' }]),
      char('b', 'Beta', [
        { relation: 'mother', of: 'a' },
        { relation: 'cousin', of: 'a' },
      ]),
    ];

    const graph = buildFamilyGraph(entries);
    expect(graph.clusters).toHaveLength(1);
    expect(graph.clusters[0].cards).toHaveLength(2);
    expect(graph.issues.some((i) => i.kind === 'cycle')).toBe(true);
    expect(graph.issues.some((i) => i.kind === 'conflict')).toBe(true);
  });
});
