import { describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import { history, undo } from '@codemirror/commands';
import { parseStoryboard } from './index';
import { buildSetRoughSpec, buildUpdateBlockSpec, type UpdateBlockOutcome } from './mutations';
import {
  blockSiblingAnchor,
  buildAddPanelSpec,
  buildDeletePanelSpec,
  buildReorderPanelSpec,
  buildUpdateLeadingNotesSpec,
  buildUpdatePanelSpec,
  extractLeadingNotesText,
  extractPanelBodyText,
} from './mutationsPanel';

function stateOf(doc: string, withHistory = false): EditorState {
  const nl = doc.includes('\r\n') ? '\r\n' : '\n';
  return EditorState.create({
    doc,
    extensions: [
      EditorState.lineSeparator.of(nl),
      ...(withHistory ? [history()] : []),
    ],
  });
}

describe('mutationsPanel pure builders', () => {
  it('excludes ![rough], ![rough underlay], ![prior rough], and spread-meta from leading notes while keeping real prose', () => {
    const roughOnly =
      '## Spread — Opening\n' +
      '<!-- spread-meta: {"split":true} -->\n' +
      '![rough](../_assets/roughs/sk-df1f6c4b3c77.ksketch.json)\n' +
      '![rough underlay](../_assets/roughs/scan.png)\n' +
      '![prior rough (leading)](../_assets/roughs/old-lead.jpg)\n' +
      '![prior rough (trailing)](../_assets/roughs/old-trail.jpg)\n\n' +
      '### Panel\nFirst beat.\n';
    const parsedOnly = parseStoryboard(roughOnly);
    expect(extractLeadingNotesText(roughOnly, parsedOnly, 0)).toBe('');

    const withProse =
      '## Page — Opening\n' +
      '![rough](../_assets/roughs/sk-df1f6c4b3c77.ksketch.json)\n\n' +
      'Keep rain diagonal across the page.\n\n' +
      '### Panel\nFirst beat.\n';
    const parsedProse = parseStoryboard(withProse);
    expect(extractLeadingNotesText(withProse, parsedProse, 0)).toBe('Keep rain diagonal across the page.');

    const st = stateOf(withProse);
    let outcome: UpdateBlockOutcome | null = null;
    const spec = buildUpdateLeadingNotesSpec(st, 0, {
      bodyText: 'Updated mood note.',
      expectedBodyText: 'Keep rain diagonal across the page.',
      onOutcome: (o) => (outcome = o),
    });
    expect(spec).not.toBeNull();
    expect(outcome).toBe('applied');
    const next = st.update(spec!).state.sliceDoc();
    expect(next).toContain('![rough](../_assets/roughs/sk-df1f6c4b3c77.ksketch.json)');
    expect(next).toContain('Updated mood note.');
    expect(next).toContain('### Panel\nFirst beat.');
  });

  it('preserves trailing ## Notes and footnote definitions on last-block panel edit and add-panel', () => {
    const doc =
      '## Page — Finale\n' +
      '![rough](../_assets/roughs/sk-111122223333.ksketch.json)\n\n' +
      '### Panel 1\nWide harbour.\n\n' +
      '### Panel 2 — Close-up\nSORA: Late again.\n\n' +
      '## Notes\n\nChapter note stays intact.\n\n[^1]: Footnote stays intact.\n';
    const parsed = parseStoryboard(doc);
    expect(extractPanelBodyText(doc, parsed, 0, 1)).toBe('SORA: Late again.');

    const st = stateOf(doc);
    let outcome: UpdateBlockOutcome | null = null;
    const editSpec = buildUpdatePanelSpec(st, 0, 1, {
      bodyText: 'SORA: Right on time.',
      expectedBodyText: 'SORA: Late again.',
      onOutcome: (o) => (outcome = o),
    });
    expect(outcome).toBe('applied');
    const afterEdit = st.update(editSpec!).state;
    const textAfterEdit = afterEdit.sliceDoc();
    expect(textAfterEdit).toContain('### Panel 2 — Close-up\nSORA: Right on time.');
    expect(textAfterEdit).toContain('## Notes\n\nChapter note stays intact.');
    expect(textAfterEdit).toContain('[^1]: Footnote stays intact.');
    expect(textAfterEdit.match(/## Notes/g)).toHaveLength(1);

    const addSpec = buildAddPanelSpec(afterEdit, 0);
    expect(addSpec).not.toBeNull();
    const textAfterAdd = afterEdit.update(addSpec!).state.sliceDoc();
    const addedParsed = parseStoryboard(textAfterAdd);
    expect(addedParsed.blocks[0].panels).toHaveLength(3);
    expect(textAfterAdd.indexOf('### Panel\n\n## Notes')).toBeGreaterThan(0);
    expect(textAfterAdd).toContain('[^1]: Footnote stays intact.');
  });

  it('preserves CRLF and BOM across panel update, reorder, and delete', () => {
    const crlf =
      '\uFEFF## Page — Rain\r\n\r\n' +
      '### Panel 1\r\nFirst.\r\n\r\n' +
      '### Panel 2 — Beat\r\nSecond.\r\n';
    const st = stateOf(crlf);
    const reordered = st.update(buildReorderPanelSpec(st, 0, 0, 1)!).state;
    const reorderedText = reordered.sliceDoc();
    expect(reorderedText.startsWith('\uFEFF')).toBe(true);
    expect(reorderedText).toContain('\r\n');
    expect(reorderedText.replace(/\r\n/g, '')).not.toContain('\n');
    expect(reorderedText.indexOf('### Panel 2 — Beat')).toBeLessThan(reorderedText.indexOf('### Panel 1'));

    const deleted = reordered.update(buildDeletePanelSpec(reordered, 0, 1)!).state;
    const deletedText = deleted.sliceDoc();
    expect(deletedText.startsWith('\uFEFF')).toBe(true);
    expect(deletedText).toContain('### Panel 2 — Beat\r\nSecond.');
    expect(deletedText).not.toContain('First.');
  });

  it('rejects unmasked ## Page, ### Panel, and unclosed comments while rejecting stale expectations', () => {
    const doc = '## Page\n\n### Panel\nOriginal.\n';
    const st = stateOf(doc);

    for (const bad of ['## Page — Sneak', '### Panel\nSplit', '<!-- unclosed', '## Notes\nTail', '[^1]: Footnote']) {
      let outcome: UpdateBlockOutcome | null = null;
      const spec = buildUpdatePanelSpec(st, 0, 0, {
        bodyText: bad,
        expectedBodyText: 'Original.',
        onOutcome: (o) => (outcome = o),
      });
      expect(spec).toBeNull();
      expect(outcome).toBe('invalid');
    }

    let staleOutcome: UpdateBlockOutcome | null = null;
    const staleSpec = buildUpdatePanelSpec(st, 0, 0, {
      bodyText: 'New text',
      expectedBodyText: 'Different base',
      onOutcome: (o) => (staleOutcome = o),
    });
    expect(staleSpec).toBeNull();
    expect(staleOutcome).toBe('stale');

    let fencedOutcome: UpdateBlockOutcome | null = null;
    const fencedSpec = buildUpdatePanelSpec(st, 0, 0, {
      bodyText: '```\n### Panel\n```',
      expectedBodyText: 'Original.',
      onOutcome: (o) => (fencedOutcome = o),
    });
    expect(fencedSpec).not.toBeNull();
    expect(fencedOutcome).toBe('applied');
  });

  it('omits Sketch rough-link writes from CM6 history when addToHistory is false', () => {
    const doc = '## Page\n\n### Panel\nOriginal.\n';
    let st = stateOf(doc, true);
    const roughSpec = buildSetRoughSpec(st, 0, '../_assets/roughs/sk-0123456789ab.ksketch.json', {
      expectedRough: null,
      addToHistory: false,
    });
    expect(roughSpec).not.toBeNull();
    st = st.update(roughSpec!).state;
    expect(st.sliceDoc()).toContain('sk-0123456789ab.ksketch.json');

    const panelSpec = buildUpdatePanelSpec(st, 0, 0, {
      bodyText: 'Edited in drawer.',
      expectedBodyText: 'Original.',
    });
    st = st.update(panelSpec!).state;
    expect(st.sliceDoc()).toContain('Edited in drawer.');

    const fakeView = { state: st, dispatch: (tr: ReturnType<EditorState['update']>) => { st = tr.state; } };
    undo(fakeView as never);
    expect(st.sliceDoc()).toContain('Original.');
    expect(st.sliceDoc()).toContain('sk-0123456789ab.ksketch.json');
    undo(fakeView as never);
    expect(st.sliceDoc()).toContain('sk-0123456789ab.ksketch.json');
  });

  it('rejects expectedPanelCount drift and keeps panel text synced across [reveal] toggle', () => {
    const doc = '## Page — Reveal\n\n### Panel 1\nFirst.\n\n### Panel 2\nSecond.\n';
    const st = stateOf(doc);

    let countOutcome: UpdateBlockOutcome | null = null;
    const mismatched = buildUpdateBlockSpec(st, 0, {
      bodyText: '### Panel 1\nFirst.',
      expectedPanelCount: 2,
      onOutcome: (o) => (countOutcome = o),
    });
    expect(mismatched).toBeNull();
    expect(countOutcome).toBe('invalid');

    const revealSpec = buildUpdateBlockSpec(st, 0, { hasReveal: true });
    expect(revealSpec).not.toBeNull();
    const afterReveal = st.update(revealSpec!).state;
    const revealDoc = afterReveal.sliceDoc();
    expect(revealDoc).toContain('[reveal]');
    const parsed = parseStoryboard(revealDoc);
    expect(extractPanelBodyText(revealDoc, parsed, 0, 0)).toBe('[reveal] First.');
    expect(extractPanelBodyText(revealDoc, parsed, 0, 1)).toBe('Second.');
    expect(blockSiblingAnchor(revealDoc, parsed, 0, 0)).not.toBe(
      blockSiblingAnchor(
        '## Page — Reveal\n\n### Panel 1\nFirst.\n\n### Panel 2\nChanged.\n',
        parseStoryboard('## Page — Reveal\n\n### Panel 1\nFirst.\n\n### Panel 2\nChanged.\n'),
        0,
        0,
      ),
    );
  });
});
