import { EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { parseStoryboard, serializeSpreadMeta } from './index';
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
    expect(extractBlockBodyText(initial, parsed.blocks[1], '\n')).toContain('### Panel\nKAI: bye.');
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

    const bodyUpdated = apply(next, buildUpdateBlockSpec(next, 1, { bodyText: '### Panel\nLine A.\nLine B.' }));
    const bodyOut = bodyUpdated.sliceDoc();
    expect(bodyOut).toContain('### Panel\r\nLine A.\r\nLine B.');
    expect(bodyOut.replace(/\r\n/g, '')).not.toContain('\n');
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
      expected_block_count: 1,
      expected_label: null,
    };
    const next = apply(st, buildRefreshTransaction(st, 'manuscript/ch01.md', [rep]));
    expect(refreshAlreadyApplied(next.sliceDoc(), 'manuscript/ch01.md', [rep])).toBe(true);
    expect(buildSetRoughSpec(next, 0, '../_assets/roughs/p01-aaa.jpg')).toBeNull();

    const shifted = makeState('## Page — Inserted\n\n### Panel\nNew.\n\n## Page\n\n### Panel\nHello.\n');
    expect(buildRefreshTransaction(shifted, 'manuscript/ch01.md', [rep])).toBeNull();
  });

  it('preserves middle-page footnotes and notes without duplication across repeated saves, merge, split, and blocks headers in bodyText', () => {
    const initial =
      '## Page — One\n\n### Panel\nREN: The 11:40[^1] is late.\n\n' +
      '## Author Notes\nKeep rain heavy.\n\n[^1]: Last ferry.\n\n' +
      '## Page — Two\n\n### Panel\nKAI: Still waiting.\n';
    const parsed = parseStoryboard(initial);
    const fullBody = extractBlockBodyText(initial, parsed.blocks[0], '\n');
    expect(fullBody).toContain('## Author Notes\nKeep rain heavy.');
    expect(fullBody).toContain('[^1]: Last ferry.');

    const draftWithFootnote = '### Panel\nREN: The 11:40[^1] is late.\nKAI: Look.\n\n## Author Notes\nKeep rain heavy.\n\n[^1]: Last ferry.';
    let st = makeState(initial);
    st = apply(st, buildUpdateBlockSpec(st, 0, { bodyText: draftWithFootnote }));
    expect(buildUpdateBlockSpec(st, 0, { bodyText: draftWithFootnote })).toBeNull();
    const out = st.sliceDoc();
    expect(out).toContain('KAI: Look.');
    expect(out.split('## Author Notes\nKeep rain heavy.').length).toBe(2);
    expect(out.split('[^1]: Last ferry.').length).toBe(2);
    expect(out).toContain('## Page — Two\n\n### Panel\nKAI: Still waiting.');

    expect(buildUpdateBlockSpec(st, 0, { bodyText: '### Panel\nHi.\n\n## Page — Injected\n' })).toBeNull();
    expect(buildUpdateBlockSpec(st, 0, { bodyText: '### Panel\r## Page — CRInjected' })).toBeNull();
    expect(buildUpdateBlockSpec(st, 0, { bodyText: '### Panel\n```\nunclosed fence' })).toBeNull();
    expect(buildUpdateBlockSpec(st, 0, { bodyText: '### Panel\n<!-- unclosed comment' })).toBeNull();

    let staleOutcome = '';
    expect(
      buildUpdateBlockSpec(st, 0, {
        bodyText: '### Panel\nOverwrite attempt.',
        expectedBodyText: '### Panel\nOutdated base.',
        onOutcome: (o) => {
          staleOutcome = o;
        },
      }),
    ).toBeNull();
    expect(staleOutcome).toBe('stale');

    const crossCriticDoc = makeState('## Page — One\n\n### Panel\nHi.\n\n## Page — Two\n\n### Panel\nClose ++}\n');
    let criticOutcome = '';
    expect(
      buildUpdateBlockSpec(crossCriticDoc, 0, {
        bodyText: '### Panel\n{++Unclosed critic',
        onOutcome: (o) => {
          criticOutcome = o;
        },
      }),
    ).toBeNull();
    expect(criticOutcome).toBe('invalid');

    const midFootnoteBeforePanel =
      '## Page — One\n\n### Panel\nFirst panel[^1].\n\n[^1]: Note.\n\n### Panel\nSecond panel.\n\n' +
      '## Page — Two\n\n### Panel\nThird panel.\n';
    const stMid = makeState(midFootnoteBeforePanel);
    const merged = apply(stMid, buildMergeSpreadSpec(stMid, 0));
    const mergedText = merged.sliceDoc();
    expect(mergedText.split('[^1]: Note.').length).toBe(2);
    expect(mergedText.indexOf('First panel')).toBeLessThan(mergedText.indexOf('Second panel'));
    expect(mergedText.indexOf('Second panel')).toBeLessThan(mergedText.indexOf('Third panel'));

    const lastBlockMidFootnote =
      '## Page — First\n\n### Panel\nIntro.\n\n' +
      '## Page — Last\n\n### Panel\nBefore[^1].\n\n[^1]: Mid-last note.\n\n### Panel\nAfter.\n\n[^2]: True chapter tail.\n';
    const stLastMid = makeState(lastBlockMidFootnote);
    const deletedLast = apply(stLastMid, buildDeleteBlockSpec(stLastMid, 1));
    expect(deletedLast.sliceDoc()).not.toContain('Before[^1].');
    expect(deletedLast.sliceDoc()).not.toContain('After.');
    expect(deletedLast.sliceDoc()).toContain('[^2]: True chapter tail.');

    const spreadWithThird = makeState(`${mergedText}\n## Page — Three\n\n### Panel\nDone.\n`);
    const split = apply(spreadWithThird, buildSplitSpreadSpec(spreadWithThird, 0));
    expect(split.sliceDoc().split('[^1]: Note.').length).toBe(2);
  });

  it('preserves spread rough on split after merge+attach and honors rough_side trailing', () => {
    const mergedWithNew =
      `## Spread — Opening\n${serializeSpreadMeta({ lead_label: 'Opening', trail_label: 'End' })}\n` +
      '![rough](../_assets/roughs/spread-c.jpg)\n' +
      '![prior rough (leading)](../_assets/roughs/a.jpg)\n' +
      '![prior rough (trailing)](../_assets/roughs/b.jpg)\n\n### Panel\nBeat.\n';
    const st = makeState(mergedWithNew);
    const split = apply(st, buildSplitSpreadSpec(st, 0));
    const out = split.sliceDoc();
    expect(out).toContain('![rough](../_assets/roughs/a.jpg)');
    expect(out).toContain('![prior rough (leading)](../_assets/roughs/spread-c.jpg)');
    expect(out).toContain('![rough](../_assets/roughs/b.jpg)');

    const trailingSide =
      `## Spread — Wide\n${serializeSpreadMeta({ rough_side: 'trailing' })}\n![rough](../_assets/roughs/t.jpg)\n\n### Panel\nBeat.\n`;
    const st2 = makeState(trailingSide);
    const split2 = apply(st2, buildSplitSpreadSpec(st2, 0));
    const parsed2 = parseStoryboard(split2.sliceDoc());
    expect(parsed2.blocks[0].rough).toBeUndefined();
    expect(parsed2.blocks[1].rough?.path).toBe('../_assets/roughs/t.jpg');
  });

  it('keeps capitalized ![Rough], preserves angle-bracket rough destinations, and strips only bounded leading unmasked [reveal]', () => {
    const initial =
      '## Page — Edge\n<!-- artist note -->\n![rough](<../_assets/roughs/a b.jpg> "v1")\n![Rough](../_assets/roughs/user-pic.jpg)\n\n' +
      '### Panel\n  [wide] [reveal] Big drop.\n[reveal]ed by the flash.\nREN: Say [reveal] in dialogue.\n';
    let st = makeState(initial);
    st = apply(st, buildUpdateBlockSpec(st, 0, { label: 'Renamed' }));
    expect(st.sliceDoc()).toContain('![rough](<../_assets/roughs/a b.jpg>)');
    expect(parseStoryboard(st.sliceDoc()).blocks[0].rough?.path).toBe('../_assets/roughs/a b.jpg');

    st = apply(st, buildSetRoughSpec(st, 0, '../_assets/roughs/b.jpg'));
    const afterSet = st.sliceDoc();
    expect(afterSet).toContain('![rough](../_assets/roughs/b.jpg)');
    expect(afterSet).not.toContain('a b.jpg');
    expect(afterSet).toContain('![Rough](../_assets/roughs/user-pic.jpg)');
    expect(afterSet).toContain('<!-- artist note -->');

    st = apply(st, buildUpdateBlockSpec(st, 0, { hasReveal: false }));
    const afterRevealOff = st.sliceDoc();
    expect(afterRevealOff).toContain('  [wide] Big drop.');
    expect(afterRevealOff).toContain('[reveal]ed by the flash.');
    expect(afterRevealOff).toContain('REN: Say [reveal] in dialogue.');
    expect(parseStoryboard(afterRevealOff).blocks[0].has_reveal).toBe(false);

    const emptyFirstPanel = makeState('## Page — Adjacent\n\n### Panel\n### Panel\nREN: Surprise!\n');
    const withReveal = apply(emptyFirstPanel, buildUpdateBlockSpec(emptyFirstPanel, 0, { hasReveal: true }));
    expect(withReveal.sliceDoc()).toContain('### Panel\n[reveal]\n### Panel\nREN: Surprise!');
    expect(withReveal.sliceDoc()).not.toContain('[reveal] ### Panel');

    const quotePanel = makeState('## Page — Quote\n\n### Panel\n> Quoted narration\n');
    const withQuoteReveal = apply(quotePanel, buildUpdateBlockSpec(quotePanel, 0, { hasReveal: true }));
    expect(withQuoteReveal.sliceDoc()).toContain('### Panel\n[reveal]\n> Quoted narration');

    const hrPanel = makeState('## Page — Rule\n\n### Panel\n---\nBeat.\n');
    const withHrReveal = apply(hrPanel, buildUpdateBlockSpec(hrPanel, 0, { hasReveal: true }));
    expect(withHrReveal.sliceDoc()).toContain('### Panel\n[reveal]\n---\nBeat.');

    const htmlPanel = makeState('## Page — Html\n\n### Panel\n<div>Beat</div>\n');
    const withHtmlReveal = apply(htmlPanel, buildUpdateBlockSpec(htmlPanel, 0, { hasReveal: true }));
    expect(withHtmlReveal.sliceDoc()).toContain('### Panel\n[reveal]\n<div>Beat</div>');

    expect(buildUpdateBlockSpec(quotePanel, 0, { label: 'Draft <!-- unclosed' })).toBeNull();

    const doubleReveal = makeState('## Page — Double\n\n### Panel\n[reveal] [reveal] Beat.\n');
    const clearedDouble = apply(doubleReveal, buildUpdateBlockSpec(doubleReveal, 0, { hasReveal: false }));
    expect(clearedDouble.sliceDoc()).toContain('### Panel\nBeat.');
    expect(parseStoryboard(clearedDouble.sliceDoc()).blocks[0].has_reveal).toBe(false);

    const panellessNotesAboveRough = makeState('## Page — Notes\n## Author Notes\nKeep dark.\n![rough](../_assets/roughs/old.jpg)\n');
    const replaced = apply(panellessNotesAboveRough, buildSetRoughSpec(panellessNotesAboveRough, 0, '../_assets/roughs/new.jpg'));
    expect(replaced.sliceDoc()).toContain('![rough](../_assets/roughs/new.jpg)');
    expect(replaced.sliceDoc()).not.toContain('old.jpg');
  });

  it('refuses structural mutations on unterminated comments and critic-crossing blocks', () => {
    const unterminated = makeState('## Page — One\n<!-- unclosed\n\n## Page — Two\n\n### Panel\nHi.\n');
    expect(buildDeleteBlockSpec(unterminated, 0)).toBeNull();
    expect(buildAddBlockSpec(unterminated, 'page', 0)).toBeNull();

    const critic = makeState('## Page — One\n\n### Panel\n{++Added\n\n## Page — Two\n\n### Panel\nstill added++}\n');
    expect(buildDeleteBlockSpec(critic, 0)).toBeNull();
    expect(buildReorderBlockSpec(critic, 0, 1)).toBeNull();
  });
});
