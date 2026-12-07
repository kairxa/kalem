import { describe, expect, it } from 'vitest';
import type { CodexEntry } from '../ipc';
import { buildFamilyGraph } from './family-layout';
import {
  capFirst,
  computeCardVisiblePan,
  computeFrameCluster,
  computeTreePinchTransform,
  computeTreeStepZoom,
  directKinLabel,
  filterUnlinkedCharacters,
  formatLineageCaption,
  isSpouseBarVisible,
  nextCardIndex,
} from './family-viewport';

function charEntry(
  id: string,
  title: string,
  family: { of: string; relation: CodexEntry['family'][number]['relation'] }[] = [],
  summary: string | null = null,
  aliases: string[] = [],
): CodexEntry {
  return {
    id,
    kind: 'character',
    title,
    aliases: aliases.map((text) => ({ text, case: 'auto', disabled: false })),
    summary,
    tint: null,
    meta: {},
    path: `codex/characters/${title}.md`,
    link: true,
    family,
    name: null,
  };
}

describe('family-viewport', () => {
  const entries = [
    charEntry('p1', 'Rose Kisaragi', [{ of: 'p2', relation: 'spouse' }]),
    charEntry('p2', 'Kenji Kisaragi', [{ of: 'p1', relation: 'spouse' }]),
    charEntry('c1', 'Mara Kisaragi', [
      { of: 'p1', relation: 'child' },
      { of: 'p2', relation: 'child' },
    ]),
    charEntry('solo', 'Hiro Sato', [], 'Harbor watchmaker', ['Old Hiro']),
  ];
  const graph = buildFamilyGraph(entries);
  const cluster = graph.clusters[0];

  it('frames clusters across desktop, focus-set, phone-land, tablet, and fullOverview modes', () => {
    const desktop = computeFrameCluster({
      cluster,
      graph,
      stageWidth: 960,
      stageHeight: 600,
      mobileActive: false,
      isPhone: false,
      mobileForm: 'phone',
      mode: 'canvas',
      overviewAll: false,
      trayOpen: false,
      selectedId: null,
      focusSet: null,
      fullOverview: false,
    })!;
    expect(desktop.zoom).toBe(1);
    expect(desktop.panX).toBe(Math.round((960 - cluster.width) / 2));

    const focused = computeFrameCluster({
      cluster,
      graph,
      stageWidth: 960,
      stageHeight: 600,
      mobileActive: false,
      isPhone: false,
      mobileForm: 'phone',
      mode: 'canvas',
      overviewAll: false,
      trayOpen: false,
      selectedId: 'c1',
      focusSet: new Set(['p1', 'c1']),
      fullOverview: false,
    })!;
    const focusedWithTray = computeFrameCluster({
      cluster,
      graph,
      stageWidth: 960,
      stageHeight: 600,
      mobileActive: false,
      isPhone: false,
      mobileForm: 'phone',
      mode: 'canvas',
      overviewAll: false,
      trayOpen: true,
      selectedId: null,
      focusSet: new Set(['p1', 'c1']),
      fullOverview: false,
    })!;
    expect(focused.zoom).toBe(0.85);
    expect(focusedWithTray.panX).toBe(focused.panX);

    const overview = computeFrameCluster({
      cluster,
      graph,
      stageWidth: 260,
      stageHeight: 200,
      mobileActive: true,
      isPhone: true,
      mobileForm: 'phone',
      mode: 'canvas',
      overviewAll: false,
      trayOpen: false,
      selectedId: 'c1',
      focusSet: new Set(['p1', 'c1']),
      fullOverview: true,
    })!;
    expect(overview.zoom).toBeLessThan(0.55);

    const phonePortrait = computeFrameCluster({
      cluster,
      graph,
      stageWidth: 390,
      stageHeight: 700,
      mobileActive: true,
      isPhone: true,
      mobileForm: 'phone',
      mode: 'canvas',
      overviewAll: false,
      trayOpen: false,
      selectedId: 'c1',
      focusSet: new Set(['p1', 'c1']),
      fullOverview: false,
    })!;
    expect(phonePortrait.panY).toBe(24);
    expect(phonePortrait.zoom).toBe(0.85);

    const phoneLand = computeFrameCluster({
      cluster,
      graph,
      stageWidth: 640,
      stageHeight: 320,
      mobileActive: true,
      isPhone: true,
      mobileForm: 'phone-land',
      mode: 'canvas',
      overviewAll: false,
      trayOpen: false,
      selectedId: null,
      focusSet: null,
      fullOverview: false,
    })!;
    expect(phoneLand.zoom).toBeGreaterThanOrEqual(0.55);

    const tablet = computeFrameCluster({
      cluster,
      graph,
      stageWidth: 820,
      stageHeight: 1100,
      mobileActive: true,
      isPhone: false,
      mobileForm: 'tablet',
      mode: 'canvas',
      overviewAll: false,
      trayOpen: false,
      selectedId: null,
      focusSet: null,
      fullOverview: false,
    })!;
    expect(tablet.panY).toBe(Math.round((1100 - cluster.height * tablet.zoom) * 0.36));

    expect(
      computeFrameCluster({
        cluster,
        graph,
        stageWidth: 20,
        stageHeight: 20,
        mobileActive: false,
        isPhone: false,
        mobileForm: 'phone',
        mode: 'canvas',
        overviewAll: false,
        trayOpen: false,
        selectedId: null,
        focusSet: null,
        fullOverview: false,
      }),
    ).toBeNull();
  });

  it('nudges off-screen cards into view, handles zoom/pinch clamps, and checks spouse bar visibility', () => {
    const card = cluster.cards[0];
    const pan = computeCardVisiblePan(card, 600, 400, 1, -card.x - 100, -card.y - 100)!;
    expect(pan.panX + card.x).toBe(28);
    expect(pan.panY + card.y).toBe(64);

    expect(computeTreeStepZoom(0.34, -0.1, 800, 600, 0, 0)).toBeNull();
    expect(computeTreeStepZoom(1.8, 0.1, 800, 600, 0, 0)).toBeNull();
    expect(computeTreeStepZoom(1, 0.2, 800, 600, 100, 50)).toEqual({ zoom: 1.2, panX: 40, panY: 0 });

    const pinch = computeTreePinchTransform(
      { dist: 100, midX: 200, midY: 150, zoom: 0.5, panX: 0, panY: 0 },
      10,
      200,
      150,
    );
    expect(pinch.zoom).toBe(0.34);

    const cardById = new Map(cluster.cards.map((c) => [c.entry.id, c]));
    const bar = cluster.spouseBars[0];
    expect(isSpouseBarVisible(bar, cardById, 1200, 0, 1)).toBe(true);
    expect(isSpouseBarVisible(bar, cardById, 200, -1000, 1)).toBe(false);
  });

  it('navigates cards by arrow keys, filters unlinked characters, and formats lineage captions', () => {
    expect(nextCardIndex(cluster.cards, cluster.cards[0].entry.id, 'ArrowRight')).toBe(1);
    expect(nextCardIndex(cluster.cards, cluster.cards[0].entry.id, 'ArrowLeft')).toBe(cluster.cards.length - 1);
    const down = nextCardIndex(cluster.cards, 'p1', 'ArrowDown');
    expect(cluster.cards[down]?.entry.id).toBe('c1');
    const up = nextCardIndex(cluster.cards, 'c1', 'ArrowUp');
    expect(['p1', 'p2']).toContain(cluster.cards[up]?.entry.id);

    expect(filterUnlinkedCharacters(graph.unlinked, 'old hiro').map((e) => e.id)).toEqual(['solo']);
    expect(formatLineageCaption(graph.relationsById, 'p1', 'Fallback')).toContain('Mara');
    expect(formatLineageCaption(graph.relationsById, 'solo', 'Fallback')).toBe('Fallback');
    expect(capFirst('cousin of Mara')).toBe('Cousin of Mara');
    expect(
      directKinLabel({
        id: 'd1',
        fromId: 'p1',
        toId: 'c1',
        relation: 'cousin',
        labelKey: 'cousin',
        path: 'M 0 0 L 10 10',
        labelX: 5,
        labelY: 5,
      }),
    ).toBeTruthy();
  });
});
