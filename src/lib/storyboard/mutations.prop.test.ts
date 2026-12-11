import { EditorState, type TransactionSpec } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { parseStoryboard, type BlockKind } from './index';
import {
  buildAddBlockSpec,
  buildDeleteBlockSpec,
  buildMergeSpreadSpec,
  buildReorderBlockSpec,
  buildSplitSpreadSpec,
} from './mutations';
import {
  buildAddPanelSpec,
  buildDeletePanelSpec,
  buildReorderPanelSpec,
  buildUpdatePanelSpec,
  extractPanelBodyText,
} from './mutationsPanel';

function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function randInt(rng: () => number, maxExclusive: number): number {
  return Math.floor(rng() * maxExclusive);
}

function makeState(doc: string, crlf: boolean): EditorState {
  return EditorState.create({
    doc,
    extensions: [EditorState.lineSeparator.of(crlf ? '\r\n' : '\n')],
  });
}

interface GeneratedDoc {
  text: string;
  crlf: boolean;
  bom: boolean;
  tailMarker: string | null;
}

function generateChapter(seed: number): GeneratedDoc {
  const rng = mulberry32(seed);
  const crlf = rng() < 0.5;
  const nl = crlf ? '\r\n' : '\n';
  const bom = rng() < 0.35;
  const parts: string[] = [];

  if (rng() < 0.3) {
    parts.push(`Opening chapter note ${seed}.${nl}`);
  }

  const blockCount = 2 + randInt(rng, 5);
  const kinds: BlockKind[] = ['page', 'spread', 'blank'];
  for (let b = 0; b < blockCount; b++) {
    const kind = kinds[randInt(rng, kinds.length)];
    const hasLabel = kind !== 'blank' && rng() < 0.65;
    const label = hasLabel ? `Scene ${seed}_${b}` : null;
    const head =
      kind === 'blank'
        ? '## Blank'
        : kind === 'spread'
          ? label
            ? `## Spread — ${label}`
            : '## Spread'
          : label
            ? `## Page — ${label}`
            : '## Page';

    if (kind === 'blank') {
      parts.push(`${head}${nl}`);
      continue;
    }

    const lines: string[] = [head];
    if (rng() < 0.5) {
      const ext = rng() < 0.5 ? 'jpg' : 'sketch.json';
      lines.push(`![rough](../_assets/roughs/ch${seed}-b${b}.${ext})`);
    }
    const panelCount = randInt(rng, 7);
    if (panelCount > 0 && rng() < 0.35) {
      lines.push(`Leading note for block ${b}.`);
    }
    for (let p = 0; p < panelCount; p++) {
      lines.push('');
      lines.push(rng() < 0.3 ? `### Panel — Beat ${p}` : '### Panel');
      const reveal = rng() < 0.25 ? '[reveal] ' : '';
      lines.push(`${reveal}[wide] Action beat s${seed}b${b}p${p}.`);
      if (rng() < 0.5) {
        lines.push(`REN: Line ${p} in block ${b}.`);
      }
      if (rng() < 0.25) {
        lines.push(`SFX: WHOOSH_${b}_${p}`);
      }
    }
    parts.push(lines.join(nl) + nl);
  }

  const tailRoll = rng();
  let tailMarker: string | null = null;
  if (tailRoll < 0.3) {
    tailMarker = `## Notes${nl}Keep pacing sharp for seed ${seed}.${nl}`;
    parts.push(tailMarker);
  } else if (tailRoll < 0.6) {
    tailMarker = `[^fn${seed}]: Footnote tail for seed ${seed}.${nl}`;
    parts.push(tailMarker);
  } else if (tailRoll < 0.8) {
    tailMarker = `## Notes${nl}Tail note ${seed}.${nl}${nl}[^fn${seed}]: Footnote ${seed}.${nl}`;
    parts.push(tailMarker);
  }

  const text = (bom ? '\uFEFF' : '') + parts.join(nl);
  return { text, crlf, bom, tailMarker };
}

function blockFingerprints(src: string): string[] {
  const parsed = parseStoryboard(src);
  return parsed.blocks.map((b) => `${b.kind}|${b.label ?? ''}|${b.panels.length}`);
}

describe('storyboard mutation properties', () => {
  it('preserves line endings, BOM, untouched blocks, chapter tail, and oracle counts across 100 seeded chapters', () => {
    const appliedCounts: Record<string, number> = {
      addBlock: 0,
      deleteBlock: 0,
      reorderBlock: 0,
      mergeSpread: 0,
      splitSpread: 0,
      updatePanel: 0,
      addPanel: 0,
      deletePanel: 0,
      reorderPanel: 0,
    };

    for (let seed = 1; seed <= 100; seed++) {
      const gen = generateChapter(seed);
      const rng = mulberry32(seed * 9973 + 17);
      let state = makeState(gen.text, gen.crlf);
      let curDoc = parseStoryboard(state.sliceDoc());

      for (let step = 0; step < 12; step++) {
        const beforeText = state.sliceDoc();
        const beforeDoc = curDoc;
        const beforeFp = blockFingerprints(beforeText);
        const n = beforeDoc.blocks.length;
        const op = randInt(rng, 9);

        let spec: TransactionSpec | null = null;
        let opName = '';
        let expectedBlockCount = n;
        let expectedPanelDelta: { blockIdx: number; delta: number } | null = null;
        let touchedIndices = new Set<number>();
        let updatedPanelCheck: { blockIdx: number; panelIdx: number; body: string } | null = null;

        if (op === 0) {
          opName = 'addBlock';
          const kinds: BlockKind[] = ['page', 'spread', 'blank'];
          const kind = kinds[randInt(rng, kinds.length)];
          const target = n === 0 ? null : randInt(rng, n);
          const before = rng() < 0.5;
          spec = buildAddBlockSpec(state, kind, target, before);
          expectedBlockCount = n + 1;
        } else if (op === 1 && n > 1) {
          opName = 'deleteBlock';
          const idx = randInt(rng, n);
          spec = buildDeleteBlockSpec(state, idx);
          expectedBlockCount = n - 1;
          touchedIndices.add(idx);
        } else if (op === 2 && n >= 2) {
          opName = 'reorderBlock';
          const from = randInt(rng, n);
          let to = randInt(rng, n);
          if (to === from) to = (from + 1) % n;
          spec = buildReorderBlockSpec(state, from, to);
          expectedBlockCount = n;
        } else if (op === 3) {
          opName = 'mergeSpread';
          const candidates: number[] = [];
          for (let i = 0; i + 1 < n; i++) {
            if (beforeDoc.blocks[i].kind === 'page' && beforeDoc.blocks[i + 1].kind === 'page') {
              candidates.push(i);
            }
          }
          if (candidates.length > 0) {
            const first = candidates[randInt(rng, candidates.length)];
            spec = buildMergeSpreadSpec(state, first);
            expectedBlockCount = n - 1;
            touchedIndices.add(first);
            touchedIndices.add(first + 1);
          }
        } else if (op === 4) {
          opName = 'splitSpread';
          const spreads = beforeDoc.blocks
            .map((b, i) => (b.kind === 'spread' ? i : -1))
            .filter((i) => i >= 0);
          if (spreads.length > 0) {
            const idx = spreads[randInt(rng, spreads.length)];
            spec = buildSplitSpreadSpec(state, idx);
            expectedBlockCount = n + 1;
            touchedIndices.add(idx);
          }
        } else if (op === 5) {
          opName = 'updatePanel';
          const withPanels = beforeDoc.blocks
            .map((b, i) => (b.kind !== 'blank' && b.panels.length > 0 ? i : -1))
            .filter((i) => i >= 0);
          if (withPanels.length > 0) {
            const bi = withPanels[randInt(rng, withPanels.length)];
            const pi = randInt(rng, beforeDoc.blocks[bi].panels.length);
            const newBody = `Updated s${seed}t${step}b${bi}p${pi}.\nKAI: Dialogue ${step}.`;
            spec = buildUpdatePanelSpec(state, bi, pi, { bodyText: newBody });
            expectedBlockCount = n;
            expectedPanelDelta = { blockIdx: bi, delta: 0 };
            touchedIndices.add(bi);
            updatedPanelCheck = { blockIdx: bi, panelIdx: pi, body: newBody };
          }
        } else if (op === 6) {
          opName = 'addPanel';
          const nonBlank = beforeDoc.blocks
            .map((b, i) => (b.kind !== 'blank' ? i : -1))
            .filter((i) => i >= 0);
          if (nonBlank.length > 0) {
            const bi = nonBlank[randInt(rng, nonBlank.length)];
            spec = buildAddPanelSpec(state, bi);
            expectedBlockCount = n;
            expectedPanelDelta = { blockIdx: bi, delta: 1 };
            touchedIndices.add(bi);
          }
        } else if (op === 7) {
          opName = 'deletePanel';
          const withPanels = beforeDoc.blocks
            .map((b, i) => (b.kind !== 'blank' && b.panels.length > 0 ? i : -1))
            .filter((i) => i >= 0);
          if (withPanels.length > 0) {
            const bi = withPanels[randInt(rng, withPanels.length)];
            const pi = randInt(rng, beforeDoc.blocks[bi].panels.length);
            spec = buildDeletePanelSpec(state, bi, pi);
            expectedBlockCount = n;
            expectedPanelDelta = { blockIdx: bi, delta: -1 };
            touchedIndices.add(bi);
          }
        } else if (op === 8) {
          opName = 'reorderPanel';
          const multiPanels = beforeDoc.blocks
            .map((b, i) => (b.kind !== 'blank' && b.panels.length >= 2 ? i : -1))
            .filter((i) => i >= 0);
          if (multiPanels.length > 0) {
            const bi = multiPanels[randInt(rng, multiPanels.length)];
            const pLen = beforeDoc.blocks[bi].panels.length;
            const fromP = randInt(rng, pLen);
            let toP = randInt(rng, pLen);
            if (toP === fromP) toP = (fromP + 1) % pLen;
            spec = buildReorderPanelSpec(state, bi, fromP, toP);
            expectedBlockCount = n;
            expectedPanelDelta = { blockIdx: bi, delta: 0 };
            touchedIndices.add(bi);
          }
        }

        if (!spec) continue;
        appliedCounts[opName]++;
        state = state.update(spec).state;
        const afterText = state.sliceDoc();
        const afterDoc = parseStoryboard(afterText);
        curDoc = afterDoc;

        expect(afterDoc.has_bom).toBe(gen.bom);
        if (afterText.includes('\n')) {
          expect(afterDoc.newline).toBe(gen.crlf ? 'cr_lf' : 'lf');
        }
        expect(afterDoc.blocks.length).toBe(expectedBlockCount);

        if (gen.tailMarker !== null) {
          expect(afterText.trimEnd().endsWith(gen.tailMarker.trimEnd())).toBe(true);
        }

        if (expectedPanelDelta !== null) {
          const { blockIdx, delta } = expectedPanelDelta;
          expect(afterDoc.blocks[blockIdx].panels.length).toBe(
            beforeDoc.blocks[blockIdx].panels.length + delta,
          );
          const afterFp = blockFingerprints(afterText);
          for (let i = 0; i < n; i++) {
            if (!touchedIndices.has(i)) {
              expect(afterFp[i]).toBe(beforeFp[i]);
            }
          }
        }

        if (updatedPanelCheck !== null) {
          const gotBody = extractPanelBodyText(
            afterText,
            afterDoc,
            updatedPanelCheck.blockIdx,
            updatedPanelCheck.panelIdx,
          );
          expect(gotBody).toBe(updatedPanelCheck.body);
        }
      }
    }

    for (const [name, count] of Object.entries(appliedCounts)) {
      expect(count, `expected ${name} to execute at least once`).toBeGreaterThan(0);
    }
  });
});
