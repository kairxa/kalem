import { EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { parseStoryboard } from './index';
import {
  buildAddBlockSpec,
  buildDeleteBlockSpec,
  buildMergeSpreadSpec,
  buildRefreshTransaction,
  buildReorderBlockSpec,
  buildSetRoughSpec,
  buildSplitSpreadSpec,
  buildUpdateBlockSpec,
  extractBlockBodyText,
  refreshAlreadyApplied,
} from './mutations';

function makeState(doc: string): EditorState {
  return EditorState.create({
    doc,
    extensions: [EditorState.lineSeparator.of(doc.includes('\r\n') ? '\r\n' : '\n')],
  });
}

function apply(state: EditorState, spec: ReturnType<typeof buildAddBlockSpec>): EditorState {
  expect(spec).not.toBeNull();
  return state.update(spec!).state;
}

describe('storyboard mutations', () => {
  it('B1: repeated reorders and blank inserts never accumulate extra blank lines and keep untouched blocks byte-identical', () => {
    const initial =
      '## Page — A\n\n### Panel\nFirst line.\n\n' +
      '## Page — B\n\n### Panel\nSecond line.\n\n' +
      '## Page — C\n\n### Panel\nThird line.\n';
    let st = makeState(initial);
    for (let i = 0; i < 6; i++) {
      st = apply(st, buildReorderBlockSpec(st, 0, 1));
    }
    const textAfterReorders = st.sliceDoc();
    expect(textAfterReorders).not.toContain('\n\n\n');
    expect(textAfterReorders).toContain('## Page — C\n\n### Panel\nThird line.\n');

    for (let i = 0; i < 10; i++) {
      st = apply(st, buildAddBlockSpec(st, 'blank', 0, false));
    }
    expect(st.sliceDoc()).not.toContain('\n\n\n');
  });

  it('B2: merge writes spread-meta for both labels and split restores both labels while dropping spread-meta', () => {
    const initial =
      '## Page — Opening\n![rough](../_assets/roughs/a.jpg)\n\n### Panel\nOne.\n\n' +
      '## Page — Cliffhanger\n![rough](../_assets/roughs/b.jpg)\n\n### Panel\nTwo.\n';
    let st = makeState(initial);
    st = apply(st, buildMergeSpreadSpec(st, 0));
    const mergedDoc = parseStoryboard(st.sliceDoc());
    expect(mergedDoc.blocks).toHaveLength(1);
    expect(mergedDoc.blocks[0].kind).toBe('spread');
    expect(mergedDoc.blocks[0].spread_meta).toEqual({
      lead_label: 'Opening',
      trail_label: 'Cliffhanger',
    });
    expect(mergedDoc.blocks[0].prior_rough_leading?.path).toBe('../_assets/roughs/a.jpg');
    expect(mergedDoc.blocks[0].prior_rough_trailing?.path).toBe('../_assets/roughs/b.jpg');

    st = apply(st, buildSplitSpreadSpec(st, 0));
    const splitText = st.sliceDoc();
    const splitDoc = parseStoryboard(splitText);
    expect(splitDoc.blocks).toHaveLength(2);
    expect(splitDoc.blocks[0].label).toBe('Opening');
    expect(splitDoc.blocks[1].label).toBe('Cliffhanger');
    expect(splitText).not.toContain('spread-meta');
    expect(splitDoc.blocks[0].rough?.path).toBe('../_assets/roughs/a.jpg');
    expect(splitDoc.blocks[1].rough?.path).toBe('../_assets/roughs/b.jpg');
  });

  it('B3: deleting or reordering the last page preserves trailing non-block headings and footnote definitions', () => {
    const initial =
      '## Page — A\n\n### Panel\nREN: hi[^1]\n\n' +
      '## Page — B\n\n### Panel\nKAI: bye.\n\n' +
      '## Page-turn notes\nKeep the pacing tight.\n\n' +
      '[^1]: A footnote.\n';
    let st = makeState(initial);
    st = apply(st, buildDeleteBlockSpec(st, 1));
    expect(st.sliceDoc()).toContain('## Page-turn notes\nKeep the pacing tight.');
    expect(st.sliceDoc()).toContain('[^1]: A footnote.');
    expect(parseStoryboard(st.sliceDoc()).blocks).toHaveLength(1);

    let st2 = makeState(initial);
    st2 = apply(st2, buildReorderBlockSpec(st2, 1, 0));
    const reordered = st2.sliceDoc();
    expect(reordered.indexOf('## Page — A')).toBeLessThan(reordered.indexOf('## Page-turn notes'));
    expect(reordered.indexOf('## Page-turn notes')).toBeLessThan(reordered.indexOf('[^1]: A footnote.'));

    const parsed = parseStoryboard(initial);
    expect(extractBlockBodyText(initial, parsed.blocks[1], '\n')).toBe('### Panel\nKAI: bye.');
  });

  it('S3: edits emit minimal diff ranges and preserve CRLF and BOM', () => {
    const crlf =
      '\uFEFF## Page — A\r\n\r\n### Panel\r\nUntouched line.\r\n\r\n' +
      '## Page — B\r\n\r\n### Panel\r\nTarget.\r\n';
    const st = makeState(crlf);
    const spec = buildUpdateBlockSpec(st, 1, { label: 'Renamed' });
    expect(spec).not.toBeNull();
    const changes = spec!.changes as Array<{ from: number; to: number; insert: string }>;
    expect(changes).toHaveLength(1);
    expect(changes[0].from).toBeGreaterThan(20);
    const next = st.update(spec!).state;
    const out = next.sliceDoc();
    expect(out.startsWith('\uFEFF')).toBe(true);
    expect(out).toContain('## Page — Renamed\r\n');
    expect(out.replace(/\r\n/g, '')).not.toContain('\n');
  });

  it('refresh transaction and refreshAlreadyApplied handle replacement and idempotent retry', () => {
    const initial = '## Page\n\n### Panel\nHello.\n';
    const st = makeState(initial);
    const rep = {
      target_block_index: 0,
      old_asset_path: null,
      new_asset_path: '_assets/roughs/p01-aaa.jpg',
      rel_path: '../_assets/roughs/p01-aaa.jpg',
      file_name: 'p01.png',
    };
    const next = apply(st, buildRefreshTransaction(st, 'manuscript/ch01.md', [rep]));
    expect(refreshAlreadyApplied(next.sliceDoc(), 'manuscript/ch01.md', [rep])).toBe(true);
    expect(buildSetRoughSpec(next, 0, '../_assets/roughs/p01-aaa.jpg')).toBeNull();
  });
});
