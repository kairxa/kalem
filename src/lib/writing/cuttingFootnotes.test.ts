import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { EditorState, Transaction } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { history, undo } from '@codemirror/commands';
import {
  disambiguateFootnotesForMerge,
  extractCuttingWithFootnotes,
  mergeRanges,
  normalizeFootnoteLabel,
  parseFootnotes,
  prepareCuttingInsert,
  validateCuttingSelection,
} from './cuttingFootnotes';

describe('cuttingFootnotes — shared parity matrix', () => {
  it('normalizes footnote labels with Unicode case folding and whitespace collapse', () => {
    expect(normalizeFootnoteLabel('  Note  A ')).toBe('note a');
    expect(normalizeFootnoteLabel('CAFÉ')).toBe('café');
  });

  it('rejects duplicate definitions for the same normalized label', () => {
    const doc = 'Alpha[^A] and[^a].\n\n[^A]: first\n\n[^a]: second\n';
    expect(() => parseFootnotes(doc)).toThrow('ambiguous_duplicate_footnotes');
  });

  it('ignores footnote syntax inside fenced code, inline code, CriticComments, and CriticDeletions', () => {
    const doc = [
      'Real[^1] and `[^fake]` and {>>[^comment]<<} and {--[^del]--}.',
      '```',
      '[^fence]',
      '[^fence]: not real',
      '```',
      '',
      '[^1]: Genuine note.',
    ].join('\n');
    const parsed = parseFootnotes(doc);
    expect(parsed.defs.map((d) => d.normLabel)).toEqual(['1']);
    expect(parsed.refs.map((r) => r.normLabel)).toEqual(['1']);
    expect(parsed.unresolvedRefs).toEqual([]);
  });

  it('handles transitive footnote dependencies and cycles without infinite recursion', () => {
    const doc = [
      'Intro.',
      '',
      'Cut me[^1].',
      '',
      '[^1]: Calls[^2].',
      '[^2]: Loops back[^1].',
    ].join('\n');
    const start = doc.indexOf('Cut me[^1].');
    const end = start + 'Cut me[^1].'.length;
    const res = extractCuttingWithFootnotes(doc, start, end);
    expect(res.cuttingBody).toContain('[^1]: Calls[^2].');
    expect(res.cuttingBody).toContain('[^2]: Loops back[^1].');
    expect(res.orphanedDefRanges).toHaveLength(1);
    const removed = doc.slice(res.orphanedDefRanges[0].from, res.orphanedDefRanges[0].to);
    expect(removed).toContain('[^1]: Calls[^2].');
    expect(removed).toContain('[^2]: Loops back[^1].');
  });

  it('refuses cutting partway through a CriticSpan or anchored highlight+comment pair', () => {
    const doc = 'Before {==highlighted text==}{>>editor comment<<} after.';
    const midHighlight = doc.indexOf('text');
    expect(validateCuttingSelection(doc, 0, midHighlight)).toBe('cutting_splits_critic_markup');
    const betweenAnchor = doc.indexOf('{>>');
    expect(validateCuttingSelection(doc, 0, betweenAnchor)).toBe('cutting_splits_critic_markup');
    expect(validateCuttingSelection(doc, 0, doc.indexOf(' after.'))).toBeNull();
  });

  it('disambiguates colliding footnote labels including occupied suffixes and unresolved target refs', () => {
    const target = 'Existing[^1] and[^1-2] and unresolved[^x].\n\n[^1]: Target one.\n[^1-2]: Occupied.\n';
    const cutting = 'Inserted[^1] and[^x].\n\n[^1]: From cutting.\n[^x]: Defined in cutting.\n';
    const prep = prepareCuttingInsert(target, cutting);
    expect(prep.renamedCount).toBe(2);
    expect(prep.proseToInsert).toContain('[^1-3]');
    expect(prep.proseToInsert).toContain('[^x-2]');
    expect(prep.defsToAppend).toContain('[^1-3]: From cutting.');
    expect(prep.defsToAppend).toContain('[^x-2]: Defined in cutting.');
  });

  it('preserves unresolved references inside the cutting without collision', () => {
    const target = 'Scene[^a].\n\n[^a]: Target A.\n';
    const cutting = 'Cut[^a] and literal[^unres].\n\n[^a]: Cut A.\n';
    const prep = prepareCuttingInsert(target, cutting);
    expect(prep.proseToInsert).toBe('Cut[^a-2] and literal[^unres].');
    expect(prep.defsToAppend).toBe('[^a-2]: Cut A.');
  });

  it('executes move-with-footnote and insert-with-footnote as single CodeMirror undo transactions', () => {
    const initial = 'Keep.\n\nCut this[^1].\n\n[^1]: Footnote body.\n';
    const view = new EditorView({
      state: EditorState.create({ doc: initial, extensions: [history()] }),
    });
    try {
      const from = initial.indexOf('Cut this[^1].');
      const to = from + 'Cut this[^1].'.length;
      const ext = extractCuttingWithFootnotes(view.state.doc.toString(), from, to);
      const changes = [
        { from, to, insert: '' },
        ...ext.orphanedDefRanges.map((r) => ({ from: r.from, to: r.to, insert: '' })),
      ].sort((a, b) => a.from - b.from);
      view.dispatch({ changes, annotations: Transaction.userEvent.of('delete.cut') });
      expect(view.state.doc.toString()).not.toContain('Cut this');
      expect(view.state.doc.toString()).not.toContain('Footnote body');
      undo(view);
      expect(view.state.doc.toString()).toBe(initial);

      const prep = prepareCuttingInsert(view.state.doc.toString(), ext.cuttingBody);
      const end = view.state.doc.length;
      view.dispatch({
        changes: [
          { from: 5, to: 5, insert: ` ${prep.proseToInsert}` },
          { from: end, insert: `\n${prep.defsToAppend}` },
        ],
        annotations: Transaction.userEvent.of('input.paste'),
      });
      expect(view.state.doc.toString()).toContain('[^1-2]: Footnote body.');
      undo(view);
      expect(view.state.doc.toString()).toBe(initial);
    } finally {
      view.destroy();
    }
  });

  it('matches the shared Rust/TS footnote parity fixture verbatim', () => {
    const raw = readFileSync(
      resolve(process.cwd(), 'src-tauri/tests/fixtures/contract/footnote-parity.json'),
      'utf8',
    );
    const fixture = JSON.parse(raw) as {
      normalize_cases: [string, string][];
      merge_cases: {
        name: string;
        bodies: string[];
        expect_renamed: number;
        expect_scene0_contains?: string[];
        expect_scene1_contains?: string[];
      }[];
    };
    for (const [input, expected] of fixture.normalize_cases) {
      expect(normalizeFootnoteLabel(input)).toBe(expected);
    }
    for (const c of fixture.merge_cases) {
      const res = disambiguateFootnotesForMerge(c.bodies);
      expect(res.renamedCount, c.name).toBe(c.expect_renamed);
      for (const needle of c.expect_scene0_contains ?? []) {
        expect(res.bodies[0], c.name).toContain(needle);
      }
      for (const needle of c.expect_scene1_contains ?? []) {
        expect(res.bodies[1], c.name).toContain(needle);
      }
    }
  });

  it('preserves a fenced code block immediately following an orphaned footnote definition', () => {
    const doc = [
      'Cut this[^1].',
      '',
      '[^1]: Orphan note.',
      '',
      '```ts',
      'const keepMe = 42;',
      '```',
    ].join('\n');
    const from = 0;
    const to = 'Cut this[^1].'.length;
    const ext = extractCuttingWithFootnotes(doc, from, to);
    expect(ext.cuttingBody).toContain('[^1]: Orphan note.');
    expect(ext.cuttingBody).not.toContain('keepMe');
    const merged = mergeRanges([{ from, to }, ...ext.orphanedDefRanges]);
    let remaining = doc;
    for (let i = merged.length - 1; i >= 0; i--) {
      remaining = remaining.slice(0, merged[i].from) + remaining.slice(merged[i].to);
    }
    expect(remaining).toContain('```ts\nconst keepMe = 42;\n```');
  });

  it('coalesces overlapping orphaned footnote deletion ranges cleanly for CodeMirror', () => {
    const doc = 'Keep.\n\nCut[^1][^2].\n\n[^1]: First\n\n[^2]: Second\n';
    const from = doc.indexOf('Cut[^1][^2].');
    const to = from + 'Cut[^1][^2].'.length + 1;
    const ext = extractCuttingWithFootnotes(doc, from, to);
    const merged = mergeRanges([{ from, to }, ...ext.orphanedDefRanges]);
    const view = new EditorView({ state: EditorState.create({ doc }) });
    try {
      expect(() =>
        view.dispatch({ changes: merged.map((r) => ({ from: r.from, to: r.to, insert: '' })) }),
      ).not.toThrow();
      expect(view.state.doc.toString()).not.toContain('First');
      expect(view.state.doc.toString()).not.toContain('Second');
    } finally {
      view.destroy();
    }
  });

  it('renames target definition when incoming cutting contains an unresolved ref of the same label', () => {
    const target = 'Target[^x].\n\n[^x]: Target note.\n';
    const cutting = 'Incoming mentions literal[^x].';
    const prep = prepareCuttingInsert(target, cutting);
    expect(prep.renamedCount).toBe(1);
    expect(prep.targetEdits).toHaveLength(2);
    expect(prep.targetEdits.every((e) => e.insert === 'x-2')).toBe(true);
  });
});
