import { LanguageSupport } from '@codemirror/language';
import { EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { proseLanguage } from '../editor/dialect/parser';
import { computeSceneMatches, replaceAllChanges } from './sceneFindEngine';

function stateOf(doc: string): EditorState {
  return EditorState.create({ doc, extensions: [new LanguageSupport(proseLanguage)] });
}

describe('sceneFindEngine', () => {
  it('matches case-insensitively and respects case and Unicode whole-word boundaries', () => {
    const state = stateOf('Lanterns lit the lantern-yard and café lanterns.\n');
    expect(computeSceneMatches(state, { query: 'lantern', matchCase: false, wholeWord: false, marksMode: 'never' })).toHaveLength(3);
    expect(computeSceneMatches(state, { query: 'Lantern', matchCase: true, wholeWord: false, marksMode: 'never' })).toHaveLength(1);
    expect(computeSceneMatches(state, { query: 'lantern', matchCase: false, wholeWord: true, marksMode: 'never' })).toHaveLength(1);
    expect(computeSceneMatches(state, { query: 'café', matchCase: false, wholeWord: true, marksMode: 'never' })).toHaveLength(1);
  });

  it('skips hidden CriticMarkup comments, deletions, substitute old text, and hidden link URLs while matching visible CriticNew/Insert/Highlight', () => {
    const doc = [
      'A lamp {>>lamp note<<} and {--lamp--} and {~~lamp~>bright lamp~~} and {==warm lamp==}{>>note<<} by [lantern](https://lamp.example)[^lamp].',
      'Visible {++lamp++} again.',
    ].join('\n');
    const state = stateOf(doc);
    const matches = computeSceneMatches(state, { query: 'lamp', matchCase: false, wholeWord: true, marksMode: 'never' });
    expect(matches.map((m) => doc.slice(m.from, m.to))).toEqual(['lamp', 'lamp', 'lamp', 'lamp']);
    expect(matches[0].from).toBe(2);
    expect(matches[1].from).toBe(doc.indexOf('bright lamp') + 7);
    expect(matches[2].from).toBe(doc.indexOf('warm lamp') + 5);
    expect(matches[3].from).toBeGreaterThan(doc.indexOf('Visible'));
  });

  it('computes uncapped matches beyond 1,000 for Replace All and builds atomic changes', () => {
    const state = stateOf('foo '.repeat(1205));
    const matches = computeSceneMatches(state, { query: 'foo', matchCase: true, wholeWord: true, marksMode: 'never' });
    expect(matches).toHaveLength(1205);
    const tr = state.update({ changes: replaceAllChanges(matches, 'bar') });
    expect(tr.state.doc.toString()).toBe('bar '.repeat(1205));
  });

  it('skips hidden LinkTitle and URL in active-line mode while keeping visible autolinks searchable', () => {
    const doc = 'Check [lantern](https://lamp.example "lamp title") and <https://lamp.example> here.';
    const state = stateOf(doc);
    const matches = computeSceneMatches(state, { query: 'lamp', matchCase: false, wholeWord: true, marksMode: 'active-line' });
    expect(matches).toHaveLength(1);
    expect(matches[0].from).toBeGreaterThan(doc.indexOf('<https://'));
  });

  it('skips bullet ListMark syntax while matching in-word hyphens and ordered list numbers', () => {
    const doc = '- mid-dash\n1. item-one';
    const state = stateOf(doc);
    const dashes = computeSceneMatches(state, { query: '-', matchCase: false, wholeWord: false, marksMode: 'never' });
    expect(dashes).toHaveLength(2);
    expect(dashes[0].from).toBe(doc.indexOf('mid-') + 3);
    expect(dashes[1].from).toBe(doc.indexOf('item-') + 4);
  });
});
