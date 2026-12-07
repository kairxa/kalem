import { describe, expect, it } from 'vitest';
import type { BoardEdge, BoardNode, CodexEntry } from '../ipc';
import {
  computeEdgeGeoms,
  computeFocusNeighbors,
  computeLabelFont,
  computeLabelPlacements,
  edgeKindClass,
  nextBoardId,
  nodeLabel,
} from './pinboard-geometry';
import {
  computeFrameBoard,
  computePinchTransform,
  computeStepZoom,
  createPinnedFileNode,
  createTextOrGroupNode,
  filterUnpinnedEntries,
} from './pinboard-viewport';

function fileNode(id: string, x: number, y: number, w = 164, h = 176, kalemId?: string): BoardNode {
  return { id, type: 'file', x, y, width: w, height: h, file: `codex/characters/${id}.md`, kalemId };
}

function entryOf(id: string, title: string, summary: string | null = null, aliases: string[] = []): CodexEntry {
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
    family: [],
    name: null,
  };
}

describe('pinboard-geometry', () => {
  it('routes straight edges, horizontal group arches, diagonal quadratics, and vertical quadratics', () => {
    const a = fileNode('a', 0, 100);
    const b = fileNode('b', 500, 100);
    const mid = fileNode('mid', 250, 100);
    const group: BoardNode = { id: 'g1', type: 'group', x: -20, y: 60, width: 700, height: 240, label: 'Crew of the Ferry' };
    const diag = fileNode('diag', 500, 220);
    const below = fileNode('below', 0, 620);
    const midVert = fileNode('midVert', 0, 360);

    const nodes = [a, b, mid, diag, below, midVert, group];
    const byId = new Map(nodes.map((n) => [n.id, n]));
    const fg = nodes.filter((n) => n.type !== 'group');
    const groups = [group];

    const edges: BoardEdge[] = [
      { id: 'straight', fromNode: 'a', toNode: 'mid', kalemKind: 'ally' },
      { id: 'arch', fromNode: 'a', toNode: 'b', kalemKind: 'secret' },
      { id: 'diagQ', fromNode: 'a', toNode: 'diag', kalemKind: 'tension' },
      { id: 'vertQ', fromNode: 'a', toNode: 'below', kalemKind: 'custom' },
    ];

    const geoms = computeEdgeGeoms(edges, [], byId, fg, groups);

    expect(geoms.get('e:straight')?.d).toMatch(/^M 164 188 L 250 188$/);
    expect(geoms.get('e:straight')?.cx).toBeNull();

    const arch = geoms.get('e:arch')!;
    expect(arch.d).toMatch(/^M \d+ 100 C \d+ 16 \d+ 16 \d+ 100$/);
    expect(arch.cy).toBe(16);
    expect(arch.cx2).toBeDefined();
    expect(arch.x1).toBeGreaterThan(82);

    const diagQ = geoms.get('e:diagQ')!;
    expect(diagQ.d).toMatch(/^M 150 276 Q \d+ \d+ 500 308$/);
    expect(diagQ.cy).toBeGreaterThanOrEqual(310);

    const vertQ = geoms.get('e:vertQ')!;
    expect(vertQ.d).toMatch(/^M 82 276 Q 208 448 82 620$/);
  });

  it('drops off-screen edge labels (score >= 1000) and switches to secret-only when zoomed out', () => {
    const a = fileNode('a', 0, 0);
    const b = fileNode('b', 400, 0);
    const byId = new Map([a, b].map((n) => [n.id, n]));
    const edges: BoardEdge[] = [
      { id: 'e1', fromNode: 'a', toNode: 'b', kalemKind: 'ally', label: 'Partners' },
      { id: 'e2', fromNode: 'a', toNode: 'b', kalemKind: 'secret', label: 'Hidden pact' },
    ];
    const edgeGeoms = computeEdgeGeoms(edges, [], byId, [a, b], []);

    const offscreen = computeLabelPlacements({
      showEdgeLabels: true,
      focusNodeId: null,
      localEdges: edges,
      liveKin: [],
      edgeGeoms,
      foregroundNodes: [a, b],
      labelFont: 12,
      labelPillH: 24,
      stageWidth: 500,
      panX: -1200,
      zoom: 1,
    });
    expect(offscreen).toEqual([]);

    const secretOnly = computeLabelPlacements({
      showEdgeLabels: false,
      focusNodeId: null,
      localEdges: edges,
      liveKin: [],
      edgeGeoms,
      foregroundNodes: [a, b],
      labelFont: 14,
      labelPillH: 28,
      stageWidth: 800,
      panX: 40,
      zoom: 0.6,
    });
    expect(secretOnly.map((p) => p.id)).toEqual(['e:e2']);
    expect(secretOnly[0].text).toBe('Hidden pact');
  });

  it('computes focus neighbors, labels, kinds, ids, and label font scaling', () => {
    const a = fileNode('n1', 0, 0, 164, 176, 'c1');
    const b = fileNode('n2', 300, 0, 164, 176, 'c2');
    const c = fileNode('n3', 600, 0, 164, 176, 'c3');
    const byId = new Map([a, b, c].map((n) => [n.id, n]));
    const edges: BoardEdge[] = [{ id: 'e1', fromNode: 'n1', toNode: 'n2', kalemKind: 'ally' }];
    const kin = [{ id: 'k1', fromNodeId: 'n1', toNodeId: 'n3', relation: 'sibling' as const }];

    expect(computeFocusNeighbors('n1', byId, edges, kin)).toEqual(new Set(['n1', 'n2', 'n3']));
    expect(computeFocusNeighbors('missing', byId, edges, kin)).toBeNull();
    expect(edgeKindClass('secret')).toBe('ek-secret');
    expect(edgeKindClass(undefined)).toBe('ek-custom');
    expect(nextBoardId('n', [a, b], edges)).toBe('n4');
    expect(computeLabelFont(false, 1)).toBe(11);
    expect(computeLabelFont(true, 0.5)).toBe(18);
    expect(nodeLabel(a, [entryOf('c1', 'Mara')])).toBe('Mara');
  });
});

describe('pinboard-viewport', () => {
  it('frames focus clusters, full overviews, clamped selected nodes, and phone panY', () => {
    const a = fileNode('n1', 0, 0);
    const b = fileNode('n2', 400, 0);
    const far = fileNode('n3', 1400, 0);
    const nodes = [a, b, far];
    const byId = new Map(nodes.map((n) => [n.id, n]));

    const overview = computeFrameBoard({
      stageWidth: 640,
      stageHeight: 400,
      localNodes: nodes,
      nodeById: byId,
      selectedNodeId: null,
      focusNeighbors: null,
      mobileActive: false,
      isPhone: false,
      fullOverview: true,
    })!;
    expect(overview.zoom).toBeLessThan(0.5);

    const focused = computeFrameBoard({
      stageWidth: 800,
      stageHeight: 500,
      localNodes: nodes,
      nodeById: byId,
      selectedNodeId: 'n1',
      focusNeighbors: new Set(['n1', 'n2']),
      mobileActive: false,
      isPhone: false,
      fullOverview: false,
    })!;
    expect(focused.zoom).toBe(1);
    expect(focused.panX).toBe(Math.round((800 - 564) / 2));

    const phone = computeFrameBoard({
      stageWidth: 390,
      stageHeight: 700,
      localNodes: nodes,
      nodeById: byId,
      selectedNodeId: 'n3',
      focusNeighbors: null,
      mobileActive: true,
      isPhone: true,
      fullOverview: false,
    })!;
    expect(phone.zoom).toBe(0.8);
    expect(phone.panY).toBe(28);
    expect(phone.panX).toBe(Math.round(390 - 16 - 1564 * 0.8));

    expect(
      computeFrameBoard({
        stageWidth: 30,
        stageHeight: 30,
        localNodes: nodes,
        nodeById: byId,
        selectedNodeId: null,
        focusNeighbors: null,
        mobileActive: false,
        isPhone: false,
        fullOverview: false,
      }),
    ).toBeNull();
  });

  it('handles stepZoom no-op at bounds, pinch clamping, unpinned filtering, and node creation', () => {
    expect(computeStepZoom(1.8, 0.2, 800, 600, 0, 0)).toBeNull();
    expect(computeStepZoom(0.3, -0.2, 800, 600, 0, 0)).toBeNull();
    expect(computeStepZoom(1, 0.2, 800, 600, 100, 50)).toEqual({ zoom: 1.2, panX: 40, panY: 0 });

    const clampedPinch = computePinchTransform(
      { dist: 100, midX: 200, midY: 150, zoom: 1.5, panX: 20, panY: 10 },
      400,
      200,
      150,
    );
    expect(clampedPinch.zoom).toBe(1.8);

    const e1 = entryOf('c1', 'Mara', 'Ferry captain', ['Capt']);
    const e2 = entryOf('c2', 'Hiro', 'Watchmaker');
    expect(filterUnpinnedEntries([e1, e2], new Set(['c2']), 'capt').map((e) => e.id)).toEqual(['c1']);
    expect(createPinnedFileNode(e1, [], []).kalemId).toBe('c1');
    expect(createTextOrGroupNode('group', 'Act I', [], []).type).toBe('group');
    expect(createTextOrGroupNode('text', 'Clue', [], []).text).toBe('Clue');
  });
});
