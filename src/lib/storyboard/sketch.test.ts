import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { describe, expect, it } from 'vitest';
import sketchContract from '../../../src-tauri/tests/fixtures/contract/sketch.json';
import { comicEditorExtension } from '../editor/extensions/comic';
import { COMIC_MODE_ON, isRoughImageSpot, pinnedRoughsField } from '../editor/extensions/comicMode';
import type { SketchColor } from '../ipc/types/SketchColor';
import type { SketchDoc } from '../ipc/types/SketchDoc';
import type { SketchSize } from '../ipc/types/SketchSize';
import { parseStoryboard } from './ast';
import {
  buildMergeSpreadSpec,
  buildRefreshTransaction,
  buildSetRoughSpec,
  buildSplitSpreadSpec,
  refreshAlreadyApplied,
} from './mutations';
import { resolveSplitRoughs } from './mutationsBlock';
import {
  canAddFrames,
  canAddStroke,
  createEmptySketchDoc,
  decimateRdp,
  isValidRoughAssetRelPath,
  isValidRoughRelPath,
  isValidSketchRelPath,
  makeMonotonicId,
  MAX_FRAMES,
  MAX_STROKES,
  MAX_TOMBSTONES,
  normalizeTombstones,
  SKETCH_PALETTE,
  underlayRect,
} from './sketch';
import {
  computeGutterSplit,
  H_GUTTER,
  hitTestErase,
  SketchHistory,
  snapKnifeLine,
  snapPanelBox,
  V_GUTTER,
} from './sketchFrames';
import { renderSketchSvg, strokeRibbonPolygon } from './sketchRender';
import { handleSketchKeydown, stepSketchSize } from './sketchShortcuts';
import { storyboardStore } from './store.svelte';

function applySpec(body: string, fn: (state: EditorState) => import('@codemirror/state').TransactionSpec | null): string | null {
  const state = EditorState.create({ doc: body });
  const spec = fn(state);
  if (!spec) return null;
  return state.update(spec).state.sliceDoc();
}

describe('sketch.ts contract parity and limits', () => {
  it('matches contract/sketch.json palette, monotonic IDs, underlay_rects, and ribbons', () => {
    expect(SKETCH_PALETTE).toEqual(sketchContract.palette);

    for (const row of sketchContract.monotonic_ids) {
      expect(makeMonotonicId(row.prefix as 's' | 'f', row.epoch_ms, row.rand_bytes)).toBe(row.expected);
    }

    for (const row of sketchContract.underlay_rects) {
      const got = underlayRect(row.vb_w, row.vb_h, row.img_w, row.img_h);
      expect(got.x).toBeCloseTo(row.expected.x, 5);
      expect(got.y).toBeCloseTo(row.expected.y, 5);
      expect(got.w).toBeCloseTo(row.expected.w, 5);
      expect(got.h).toBeCloseTo(row.expected.h, 5);
    }
    expect(underlayRect(0, 1000, 500, 500)).toEqual({ x: 0, y: 0, w: 0, h: 0 });

    for (const rib of sketchContract.ribbons) {
      const pts = rib.pts as [number, number, number][];
      const shape = strokeRibbonPolygon(pts, rib.size as SketchSize);
      if (rib.kind === 'circle') {
        expect(shape.kind).toBe('circle');
        if (shape.kind === 'circle') {
          expect(shape.cx).toBeCloseTo(rib.cx!, 5);
          expect(shape.cy).toBeCloseTo(rib.cy!, 5);
          expect(shape.r).toBeCloseTo(rib.r!, 5);
        }
      } else {
        expect(shape.kind).toBe('polygon');
        if (shape.kind === 'polygon') {
          const expected = rib.vertices!;
          expect(shape.vertices.length).toBe(expected.length);
          for (let i = 0; i < expected.length; i++) {
            expect(shape.vertices[i][0]).toBeCloseTo(expected[i][0], 5);
            expect(shape.vertices[i][1]).toBeCloseTo(expected[i][1], 5);
          }
        }
      }
    }
  });

  it('validates canonical sketch and rough paths strictly', () => {
    expect(isValidSketchRelPath('_assets/roughs/sk-9f3a1c2b8e04.ksketch.json')).toBe(true);
    expect(isValidSketchRelPath('_assets/roughs/sk-9F3A1C2B8E04.ksketch.json')).toBe(false);
    expect(isValidSketchRelPath('_assets/roughs/sk-123.ksketch.json')).toBe(false);
    expect(isValidSketchRelPath('_assets/roughs/../sk-9f3a1c2b8e04.ksketch.json')).toBe(false);
    expect(isValidRoughRelPath('_assets/roughs/p01-a1b2c3d4e5f6.jpg')).toBe(true);
    expect(isValidRoughRelPath('_assets/roughs/p01.png')).toBe(false);
    expect(isValidRoughAssetRelPath('_assets/roughs/sk-9f3a1c2b8e04.ksketch.json')).toBe(true);
    expect(isValidRoughAssetRelPath('_assets/roughs/p01-a1b2c3d4e5f6.jpg')).toBe(true);
  });

  it('decimates collinear points, clamps viewBox/pressure, and enforces tombstone/stroke caps', () => {
    const line: [number, number, number][] = [];
    for (let i = 0; i <= 40; i++) line.push([100 + i * 10, 200, 128]);
    const dec = decimateRdp(line, [1000, 1414]);
    expect(dec.length).toBe(2);
    expect(dec[0]).toEqual([100, 200, 128]);
    expect(dec[1]).toEqual([500, 200, 128]);

    const clamped = decimateRdp([[-999, 9999, 0], [500, 500, 999]], [1000, 1414]);
    expect(clamped[0]).toEqual([-200, 1614, 1]);
    expect(clamped[1]).toEqual([500, 500, 255]);

    const fullDoc = createEmptySketchDoc('page', 'manga_b5');
    fullDoc.strokes = Array.from({ length: MAX_STROKES }, (_, i) => ({
      id: `s-${i.toString(16).padStart(24, '0')}`,
      layer: 'ink',
      color: 'black' as SketchColor,
      size: 'med' as SketchSize,
      pts: [[10, 10, 128]],
    }));
    expect(canAddStroke(fullDoc, 1)).toBe(false);
    expect(canAddFrames(fullDoc, MAX_FRAMES + 1)).toBe(false);

    const manyTombs = [
      `f-${(0).toString(16).padStart(24, '0')}`,
      ...Array.from({ length: MAX_TOMBSTONES }, (_, i) =>
        `s-${(i + 1).toString(16).padStart(24, '0')}`,
      ),
    ];
    const pruned = normalizeTombstones(manyTombs);
    expect(pruned.length).toBe(MAX_TOMBSTONES);
    expect(pruned).not.toContain(`f-${(0).toString(16).padStart(24, '0')}`);
    expect(pruned[0]).toBe(`s-${(1).toString(16).padStart(24, '0')}`);
  });

  it('renders SVG with fill-rule="nonzero" and omits guides by default', () => {
    const doc = createEmptySketchDoc('page', 'manga_b5');
    doc.strokes.push({
      id: 's-0194f1a2b3007f4c9a12e8d1',
      layer: 'ink',
      color: 'red',
      size: 'bold',
      pts: [
        [100, 100, 200],
        [160, 100, 200],
        [110, 106, 200],
        [170, 106, 200],
      ],
    });
    const svg = renderSketchSvg(doc);
    expect(svg).toContain('fill-rule="nonzero"');
    expect(svg).toContain('fill="#c44536"');
    expect(svg).not.toContain('opacity="0.22"');
  });
});

describe('sketchFrames.ts geometry and tombstone-safe undo', () => {
  it('snaps Panel Box edges to safe margin and existing frames and rejects tiny taps', () => {
    expect(snapPanelBox(100, 100, 120, 120, [1000, 1414], 'page', [])).toBeNull();

    const snapped = snapPanelBox(118, 102, 882, 500, [1000, 1414], 'page', []);
    expect(snapped).toEqual({ x: 110, y: 110, w: 780, h: 390 });

    const adjacent = snapPanelBox(105, 510, 895, 900, [1000, 1414], 'page', [
      { id: 'f-0194f1a2b300000000000001', layer: 'ink', x: 110, y: 110, w: 780, h: 390 },
    ]);
    expect(adjacent).toEqual({ x: 110, y: 500, w: 780, h: 400 });
  });

  it('splits frames horizontally, vertically, and diagonally with Gutter Knife and guards minimum size', () => {
    const hCut = snapKnifeLine(80, 350, 920, 360);
    expect(hCut?.axis).toBe('h');
    const vCut = snapKnifeLine(500, 80, 505, 900);
    expect(vCut?.axis).toBe('v');
    const dCut = snapKnifeLine(100, 260, 900, 520);
    expect(dCut?.axis).toBe('d');
    const snap45 = snapKnifeLine(100, 100, 310, 290, true);
    expect(snap45?.axis).toBe('d');
    expect(Math.abs((snap45!.x1 - snap45!.x0) - (snap45!.y1 - snap45!.y0))).toBeLessThanOrEqual(2);
    const magnet45 = snapKnifeLine(100, 100, 300, 294, false);
    expect(magnet45?.axis).toBe('d');
    expect(Math.abs((magnet45!.x1 - magnet45!.x0) - (magnet45!.y1 - magnet45!.y0))).toBeLessThanOrEqual(2);
    expect(snapKnifeLine(100, 100, 108, 108)).toBeNull();

    const frame = { id: 'f-0194f1a2b300000000000001', layer: 'ink' as const, x: 110, y: 110, w: 780, h: 600 };
    const farFrame = { id: 'f-0194f1a2b300000000000009', layer: 'ink' as const, x: 110, y: 800, w: 780, h: 450 };
    const hSplits = computeGutterSplit([frame], { axis: 'h', x0: 80, y0: 410, x1: 920, y1: 410, gutter: H_GUTTER });
    expect(hSplits).toHaveLength(1);
    expect(hSplits[0].first.poly).toBeUndefined();
    expect(hSplits[0].second.y - (hSplits[0].first.y + hSplits[0].first.h)).toBe(H_GUTTER);
    expect(hSplits[0].first.h).toBeGreaterThanOrEqual(60);
    expect(hSplits[0].second.h).toBeGreaterThanOrEqual(60);

    const vSplits = computeGutterSplit([frame], { axis: 'v', x0: 500, y0: 80, x1: 500, y1: 800, gutter: V_GUTTER });
    expect(vSplits).toHaveLength(1);
    expect(vSplits[0].first.poly).toBeUndefined();
    expect(vSplits[0].second.x - (vSplits[0].first.x + vSplits[0].first.w)).toBe(V_GUTTER);

    const dSplits = computeGutterSplit([frame, farFrame], dCut!);
    expect(dSplits).toHaveLength(1);
    expect(dSplits[0].original.id).toBe(frame.id);
    expect(dSplits[0].first.poly?.length).toBeGreaterThanOrEqual(3);
    expect(dSplits[0].second.poly?.length).toBeGreaterThanOrEqual(3);

    const secondCut = snapKnifeLine(500, 90, 500, 730)!;
    const subSplits = computeGutterSplit([dSplits[0].first, dSplits[0].second], secondCut);
    expect(subSplits).toHaveLength(2);

    const docWithPoly: SketchDoc = {
      ...createEmptySketchDoc('page', 'manga_b5'),
      frames: [dSplits[0].first, dSplits[0].second],
    };
    const svg = renderSketchSvg(docWithPoly);
    expect(svg).toContain('<polygon points="');
    const [vx, vy] = dSplits[0].first.poly![0];
    expect(hitTestErase(docWithPoly, vx, vy, 12).frames).toHaveLength(1);

    const hiddenLayers = { rough: { visible: true, opacity: 70 }, ink: { visible: false, opacity: 100 } };
    expect(computeGutterSplit([frame], dCut!, undefined, hiddenLayers)).toHaveLength(0);

    const tooSmall = computeGutterSplit([frame], { axis: 'h', x0: 80, y0: 140, x1: 920, y1: 140, gutter: H_GUTTER });
    expect(tooSmall).toHaveLength(0);
  });

  it('never removes tombstones on Undo of Erase or Gutter Knife split and mints fresh IDs', () => {
    let seq = 1;
    const mint = (p: 's' | 'f') => `${p}-0194f1a2b30000000000${(seq++).toString(16).padStart(4, '0')}`;
    const hist = new SketchHistory();
    let doc: SketchDoc = createEmptySketchDoc('page', 'manga_b5');

    const origStroke = {
      id: mint('s'),
      layer: 'ink' as const,
      color: 'black' as const,
      size: 'med' as const,
      pts: [[100, 100, 128], [200, 100, 128]] as [number, number, number][],
    };
    doc = hist.commit(doc, { kind: 'add_stroke', stroke: origStroke }, mint)!;
    const hit = hitTestErase(doc, 150, 102, 16);
    expect(hit.strokes).toHaveLength(1);

    doc = hist.commit(doc, { kind: 'erase', strokes: hit.strokes, frames: [] }, mint)!;
    expect(doc.strokes).toHaveLength(0);
    expect(doc.tombstones).toContain(origStroke.id);

    doc = hist.undo(doc, mint)!;
    expect(doc.strokes).toHaveLength(1);
    expect(doc.strokes[0].id).not.toBe(origStroke.id);
    expect(doc.tombstones).toContain(origStroke.id);

    const origFrame = { id: mint('f'), layer: 'ink' as const, x: 110, y: 110, w: 780, h: 600 };
    doc = hist.commit(doc, { kind: 'add_frame', frame: origFrame }, mint)!;
    const splits = computeGutterSplit(doc.frames, { axis: 'h', x0: 80, y0: 410, x1: 920, y1: 410, gutter: H_GUTTER }, () => mint('f'));
    doc = hist.commit(doc, { kind: 'gutter_split', splits }, mint)!;
    expect(doc.frames).toHaveLength(2);
    expect(doc.tombstones).toContain(origFrame.id);
    const splitIds = doc.frames.map((f) => f.id);

    doc = hist.undo(doc, mint)!;
    expect(doc.frames).toHaveLength(1);
    expect(doc.frames[0].id).not.toBe(origFrame.id);
    expect(doc.tombstones).toContain(origFrame.id);
    for (const sid of splitIds) expect(doc.tombstones).toContain(sid);
  });
});

describe('storyboard AST, underlay transition table, split/merge, and CM6 plugin', () => {
  it('pins .ksketch.json links in pinnedRoughsField and recognizes rough underlay image spots', () => {
    expect(isRoughImageSpot('rough underlay', '../_assets/roughs/p01-aaaaaaaaaaaa.jpg')).toBe(true);
    let state = EditorState.create({
      doc: '## Page\n![rough](../_assets/roughs/sk-0123456789ab.ksketch.json)\n![rough underlay](../_assets/roughs/p01-aaaaaaaaaaaa.jpg)\n\n### Panel\nHi.\n',
      extensions: [pinnedRoughsField],
    });
    expect(state.field(pinnedRoughsField).has('_assets/roughs/sk-0123456789ab.ksketch.json')).toBe(true);
    expect(state.field(pinnedRoughsField).has('_assets/roughs/p01-aaaaaaaaaaaa.jpg')).toBe(true);

    state = state.update({
      changes: {
        from: state.doc.length,
        insert: '\n## Page\n![rough](../_assets/roughs/sk-fedcba987654.ksketch.json)\n',
      },
    }).state;
    expect(state.field(pinnedRoughsField).has('_assets/roughs/sk-fedcba987654.ksketch.json')).toBe(true);
  });

  it('executes the full ![rough underlay] transition table and expectedRough guard', () => {
    const start = '## Page\n![rough](../_assets/roughs/p01-aaaaaaaaaaaa.jpg)\n\n### Panel\nShot.\n';
    expect(
      applySpec(start, (s) =>
        buildSetRoughSpec(s, 0, '../_assets/roughs/sk-111111111111.ksketch.json', {
          expectedRough: '../_assets/roughs/wrong.jpg',
        }),
      ),
    ).toBeNull();

    const traced = applySpec(start, (s) =>
      buildSetRoughSpec(s, 0, '../_assets/roughs/sk-111111111111.ksketch.json', {
        expectedRough: '../_assets/roughs/p01-aaaaaaaaaaaa.jpg',
        underlayPath: '../_assets/roughs/p01-aaaaaaaaaaaa.jpg',
      }),
    )!;
    const tracedParsed = parseStoryboard(traced);
    expect(tracedParsed.blocks[0].rough?.path).toBe('../_assets/roughs/sk-111111111111.ksketch.json');
    expect(tracedParsed.blocks[0].rough_underlay?.path).toBe('../_assets/roughs/p01-aaaaaaaaaaaa.jpg');

    const clearedUnderlay = applySpec(traced, (s) =>
      buildSetRoughSpec(s, 0, '../_assets/roughs/sk-111111111111.ksketch.json', {
        expectedRough: '../_assets/roughs/sk-111111111111.ksketch.json',
        underlayPath: null,
      }),
    )!;
    expect(parseStoryboard(clearedUnderlay).blocks[0].rough_underlay).toBeUndefined();

    const removed = applySpec(traced, (s) => buildSetRoughSpec(s, 0, null))!;
    expect(parseStoryboard(removed).blocks[0].rough).toBeUndefined();
    expect(parseStoryboard(removed).blocks[0].rough_underlay).toBeUndefined();

    const replacedWithJpg = applySpec(traced, (s) =>
      buildSetRoughSpec(s, 0, '../_assets/roughs/p01-bbbbbbbbbbbb.jpg'),
    )!;
    expect(parseStoryboard(replacedWithJpg).blocks[0].rough?.path).toBe('../_assets/roughs/p01-bbbbbbbbbbbb.jpg');
    expect(parseStoryboard(replacedWithJpg).blocks[0].rough_underlay).toBeUndefined();

    const refreshed = applySpec(traced, (s) =>
      buildRefreshTransaction(s, 'manuscript/ch1.md', [
        {
          file_name: 'p01.jpg',
          target_block_index: 0,
          expected_block_count: 1,
          expected_label: null,
          old_asset_path: '_assets/roughs/sk-111111111111.ksketch.json',
          new_asset_path: '_assets/roughs/p01-cccccccccccc.jpg',
          rel_path: '../_assets/roughs/p01-cccccccccccc.jpg',
        },
      ]),
    )!;
    const refParsed = parseStoryboard(refreshed);
    expect(refParsed.blocks[0].rough?.path).toBe('../_assets/roughs/p01-cccccccccccc.jpg');
    expect(refParsed.blocks[0].rough_underlay).toBeUndefined();
    expect(refParsed.blocks[0].prior_rough_leading?.path).toBe('../_assets/roughs/sk-111111111111.ksketch.json');
    expect(
      refreshAlreadyApplied(refreshed, 'manuscript/ch1.md', [
        {
          file_name: 'p01.jpg',
          target_block_index: 0,
          expected_block_count: 1,
          expected_label: null,
          old_asset_path: '_assets/roughs/sk-111111111111.ksketch.json',
          new_asset_path: '_assets/roughs/p01-cccccccccccc.jpg',
          rel_path: '../_assets/roughs/p01-cccccccccccc.jpg',
        },
      ]),
    ).toBe(true);
  });

  it('supports atomic spread merge options, split underlays, and resolveSplitRoughs edge cases', () => {
    const twoPages =
      '## Page — One\n![rough](../_assets/roughs/sk-111111111111.ksketch.json)\n![rough underlay](../_assets/roughs/p01-aaaaaaaaaaaa.jpg)\n\n### Panel\nA.\n\n' +
      '## Page — Two\n![rough](../_assets/roughs/sk-222222222222.ksketch.json)\n\n### Panel\nB.\n';

    expect(
      applySpec(twoPages, (s) =>
        buildMergeSpreadSpec(s, 0, {
          roughPath: '../_assets/roughs/sk-333333333333.ksketch.json',
          expectedLeadRough: '../_assets/roughs/wrong.ksketch.json',
        }),
      ),
    ).toBeNull();

    const merged = applySpec(twoPages, (s) =>
      buildMergeSpreadSpec(s, 0, {
        roughPath: '../_assets/roughs/sk-333333333333.ksketch.json',
        expectedLeadRough: '../_assets/roughs/sk-111111111111.ksketch.json',
        expectedTrailRough: '../_assets/roughs/sk-222222222222.ksketch.json',
      }),
    )!;
    const mBlock = parseStoryboard(merged).blocks[0];
    expect(mBlock.kind).toBe('spread');
    expect(mBlock.rough?.path).toBe('../_assets/roughs/sk-333333333333.ksketch.json');
    expect(mBlock.rough_underlay).toBeUndefined();
    expect(mBlock.prior_rough_leading?.path).toBe('../_assets/roughs/sk-111111111111.ksketch.json');
    expect(mBlock.prior_rough_trailing?.path).toBe('../_assets/roughs/sk-222222222222.ksketch.json');

    const split = applySpec(merged, (s) =>
      buildSplitSpreadSpec(s, 0, { p1Underlay: '../_assets/roughs/p01-aaaaaaaaaaaa.jpg', p2Underlay: null }),
    )!;
    const sBlocks = parseStoryboard(split).blocks;
    expect(sBlocks[0].rough?.path).toBe('../_assets/roughs/sk-111111111111.ksketch.json');
    expect(sBlocks[0].rough_underlay?.path).toBe('../_assets/roughs/p01-aaaaaaaaaaaa.jpg');
    expect(sBlocks[0].prior_rough_leading?.path).toBe('../_assets/roughs/sk-333333333333.ksketch.json');
    expect(sBlocks[1].rough?.path).toBe('../_assets/roughs/sk-222222222222.ksketch.json');

    const trailOnlySpread = parseStoryboard(
      '## Spread\n![rough](../_assets/roughs/sk-333333333333.ksketch.json)\n![prior rough (trailing)](../_assets/roughs/sk-222222222222.ksketch.json)\n',
    ).blocks[0];
    expect(resolveSplitRoughs(trailOnlySpread)).toEqual({
      p1Rough: null,
      p1PreservedSpreadRough: '../_assets/roughs/sk-333333333333.ksketch.json',
      p2Rough: '../_assets/roughs/sk-222222222222.ksketch.json',
    });

    const drawnSpreadOnly = parseStoryboard(
      '## Spread\n![rough](../_assets/roughs/sk-444444444444.ksketch.json)\n',
    ).blocks[0];
    expect(resolveSplitRoughs(drawnSpreadOnly)).toEqual({
      p1Rough: null,
      p1PreservedSpreadRough: '../_assets/roughs/sk-444444444444.ksketch.json',
      p2Rough: null,
    });
  });

  it('refreshes RoughChipWidget via CM6 StateEffect on SKETCH_SAVED without bumping roughsVersion', () => {
    storyboardStore.reset();
    const rel = '_assets/roughs/sk-abcdef012345.ksketch.json';
    storyboardStore.roughs = [
      { path: rel, bytes: 120, width: 1000, height: 1414, format: 'ksketch', refs: 1 },
    ];
    const startVer = storyboardStore.roughsVersion;

    const host = document.createElement('div');
    document.body.append(host);
    const view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: `## Page\n![rough](${rel})\n`,
        extensions: [COMIC_MODE_ON, comicEditorExtension],
      }),
    });

    const d1 = createEmptySketchDoc('page', 'manga_b5');
    d1.id = 'sk-abcdef012345';
    storyboardStore.updateSketchPreview(rel, 'rev-1', d1);
    expect(storyboardStore.roughsVersion).toBe(startVer);
    const chip1 = host.querySelector('[data-testid="comic-rough-chip"]');
    expect(chip1?.getAttribute('data-sketch-version')).toBe('rev-1');
    expect(chip1?.querySelector('img')?.getAttribute('src')).toContain('data:image/svg+xml');

    d1.strokes.push({
      id: 's-0194f1a2b3007f4c9a12e8d1',
      layer: 'ink',
      color: 'black',
      size: 'med',
      pts: [[100, 100, 128]],
    });
    storyboardStore.updateSketchPreview(rel, 'rev-2', d1);
    expect(storyboardStore.roughsVersion).toBe(startVer);
    const chip2 = host.querySelector('[data-testid="comic-rough-chip"]');
    expect(chip2?.getAttribute('data-sketch-version')).toBe('rev-2');

    view.destroy();
    host.remove();
    storyboardStore.reset();
  });

  it('dispatches Sketch keyboard shortcuts and ignores single-key shortcuts inside inputs', () => {
    const events: string[] = [];
    const handlers = {
      setTool: (v: string) => events.push(`tool:${v}`),
      setColor: (v: string) => events.push(`color:${v}`),
      stepSize: (d: -1 | 1) => events.push(`size:${d}`),
      toggleLayer: () => events.push('layer'),
      toggleGuides: () => events.push('guides'),
      toggleDimPaper: () => events.push('dim'),
      toggleHelp: () => events.push('help'),
      zoomIn: () => events.push('zoom+'),
      zoomOut: () => events.push('zoom-'),
      zoomFit: () => events.push('zoom0'),
      undo: () => events.push('undo'),
      redo: () => events.push('redo'),
      setSpaceDown: (down: boolean) => events.push(`space:${down}`),
      onEscape: () => events.push('esc'),
    };
    for (const key of ['p', 'e', 'b', 'k', '1', '2', '3', '4', '[', ']', 'l', 'g', 'd', '?', '+', '-', '0']) {
      handleSketchKeydown(new KeyboardEvent('keydown', { key }), handlers);
    }
    expect(events).toEqual([
      'tool:pen',
      'tool:eraser',
      'tool:box',
      'tool:knife',
      'color:black',
      'color:blue',
      'color:gray',
      'color:red',
      'size:-1',
      'size:1',
      'layer',
      'guides',
      'dim',
      'help',
      'zoom+',
      'zoom-',
      'zoom0',
    ]);
    expect(stepSketchSize('fine', -1)).toBe('fine');
    expect(stepSketchSize('fine', 1)).toBe('med');
    expect(stepSketchSize('med', 1)).toBe('bold');
    expect(stepSketchSize('bold', 1)).toBe('bold');

    const before = events.length;
    const input = document.createElement('input');
    const ev = new KeyboardEvent('keydown', { key: 'k' });
    Object.defineProperty(ev, 'target', { value: input });
    handleSketchKeydown(ev, handlers);
    expect(events.length).toBe(before);

    let focusedSheet = 0;
    let blurred = 0;
    const ta = document.createElement('textarea');
    ta.blur = () => { blurred++; };
    const handlersWithSheet = { ...handlers, focusSheet: () => { focusedSheet++; } };
    for (const init of [
      { key: 'z', ctrlKey: true },
      { key: 'y', ctrlKey: true },
      { key: 'Enter', ctrlKey: true },
      { key: ' ', code: 'Space' },
      { key: 'p' },
    ]) {
      const e = new KeyboardEvent('keydown', { ...init, cancelable: true });
      let stopped = false;
      e.stopPropagation = () => { stopped = true; };
      Object.defineProperty(e, 'target', { value: ta });
      handleSketchKeydown(e, handlersWithSheet);
      expect(e.defaultPrevented).toBe(false);
      expect(stopped).toBe(false);
    }
    expect(events.length).toBe(before);

    const escEv = new KeyboardEvent('keydown', { key: 'Escape', cancelable: true });
    let escStopped = false;
    escEv.stopPropagation = () => { escStopped = true; };
    Object.defineProperty(escEv, 'target', { value: ta });
    handleSketchKeydown(escEv, handlersWithSheet);
    expect(escEv.defaultPrevented).toBe(true);
    expect(escStopped).toBe(true);
    expect(blurred).toBe(1);
    expect(focusedSheet).toBe(1);
    expect(events.length).toBe(before);

    const concaveDoc = createEmptySketchDoc('page', 'manga_b5', 'sk-112233445566');
    concaveDoc.frames.push({
      id: 'f-0194f1a2b300000000000701',
      layer: 'ink',
      x: 110,
      y: 110,
      w: 780,
      h: 410,
      poly: [[110, 110], [890, 110], [500, 300], [890, 520], [110, 520]],
    });
    const cut = snapKnifeLine(90, 300, 910, 360, false)!;
    expect(computeGutterSplit(concaveDoc.frames, cut, undefined, concaveDoc.layers)).toEqual([]);

    const polyDoc = createEmptySketchDoc('page', 'manga_b5', 'sk-112233445566');
    polyDoc.frames.push({
      id: 'f-0194f1a2b300000000000702',
      layer: 'ink',
      x: 110,
      y: 110,
      w: 780,
      h: 410,
      poly: [[110, 110], [890, 110], [890, 520], [110, 380]],
    });
    const svg = renderSketchSvg(polyDoc, { includeGuides: false });
    expect(svg).toContain('<polygon points="110,110 890,110 890,520 110,380"');
  });
});
