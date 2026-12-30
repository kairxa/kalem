import { describe, expect, it } from 'vitest';
import { EditorSelection, EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import fixture from '../../../../src-tauri/tests/fixtures/contract/furigana-parity.json' with { type: 'json' };
import {
  chooseRubySpoken,
  crossesRubyBoundary,
  projectBaseOnly,
  scanFurigana,
  stripToBase,
} from './furigana';
import { buildMatcher } from '../../codex/matcher';
import { editorExtensions, setCodexExtension } from '../setup';
import { codexExtension } from '../extensions/codex';
import { searchMarks, setSearchMarks } from '../extensions/searchMarks';
import { toggleBold, toggleItalic } from '../format';
import { furiganaPopover } from '../../stores/furiganaPopover.svelte';
import { GrammarEngine } from '../../writing/grammarEngine';
import { extractQuoteText } from '../../quoteCard/extract';
import { parseReadonlyMarkdown } from '../../writing/readonlyMarkdown';
import { prepareReadAloudChunks } from '../../writing/readAloudText';
import {
  applyReplaceAllDetailed,
  computeSceneMatches,
  isSafeSceneReplace,
} from '../../writing/sceneFindEngine';
import { countBody } from '../../../dev/mock-counts';
import { planReplace, runSearch } from '../../../dev/mock-search';

describe('furigana dialect parity & integration', () => {
  it('matches every parse, projection, and count case in furigana-parity.json', () => {
    expect(fixture.parse_cases.length).toBeGreaterThanOrEqual(8);
    for (const c of fixture.parse_cases) {
      const got = scanFurigana(c.text);
      expect(got.length, c.name).toBe(c.spans.length);
      for (let i = 0; i < got.length; i++) {
        expect(got[i].base, `${c.name} base`).toBe(c.spans[i].base);
        expect(got[i].reading, `${c.name} reading`).toBe(c.spans[i].reading);
        expect(got[i].from, `${c.name} from`).toBe(c.spans[i].from);
        expect(got[i].to, `${c.name} to`).toBe(c.spans[i].to);
      }
    }
    for (const p of fixture.projection_cases) {
      const proj = projectBaseOnly(p.text);
      expect(proj.text, p.name).toBe(p.projected);
      const idx = proj.text.indexOf(p.query);
      expect(idx, p.name).toBeGreaterThanOrEqual(0);
      expect(crossesRubyBoundary(proj, idx, idx + p.query.length), p.name).toBe(p.crosses_boundary);
      expect([proj.origStart[idx], proj.origEnd[idx + p.query.length - 1]], p.name).toEqual(p.expect_orig_utf16);
    }
    for (const cc of fixture.count_cases) {
      expect(countBody(cc.text).words, cc.text).toBe(cc.words);
    }
  });

  it('renders a single ruby wrapper over live text and Codex marks in never mode', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const doc = 'She visited {東京|とうきょう} at dusk.';
    setCodexExtension(
      codexExtension({
        matcher: buildMatcher([{ entry_id: 'p1', text: '東京', case: 'insensitive' }]),
        entries: new Map([['p1', { id: 'p1', kind: 'place', ink: 'ai' }]]),
      }),
    );
    const state = EditorState.create({
      doc,
      extensions: [editorExtensions({})],
    });
    const view = new EditorView({ state, parent: host });
    try {
      const rubies = host.querySelectorAll('ruby.cm-ruby');
      expect(rubies.length).toBe(1);
      const rt = rubies[0].querySelector('rt.cm-ruby-rt');
      expect(rt?.textContent).toBe('とうきょう');
      expect(rubies[0].textContent).toContain('東京');
      expect(rubies[0].querySelector('.cm-codex-mention')).not.toBeNull();
    } finally {
      setCodexExtension([]);
      view.destroy();
      host.remove();
    }
  });

  it('counts base-only words/chars and extracts base-only quotes and readonly ruby', () => {
    const text = 'The {Lentera|ランタン} and {東京|とうきょう} glowed.';
    const plain = 'The Lentera and 東京 glowed.';
    expect(countBody(text)).toEqual(countBody(plain));
    expect(stripToBase(text)).toBe(plain);

    const state = EditorState.create({ doc: text, extensions: [editorExtensions({})] });
    expect(extractQuoteText(state, 0, text.length)).toBe(plain);

    const parsed = parseReadonlyMarkdown(text);
    expect(parsed.blocks.length).toBe(1);
    const first = parsed.blocks[0];
    expect(first.kind).toBe('paragraph');
    if (first.kind === 'paragraph') {
      expect(first.children.some((i) => i.kind === 'ruby' && i.base === 'Lentera' && i.reading === 'ランタン')).toBe(true);
    }
  });

  it('speaks ruby reading for ja+Han+kana and base text for other glosses', () => {
    expect(chooseRubySpoken('漢字', 'かんじ', 'ja')).toBe('かんじ');
    expect(chooseRubySpoken('Lentera', 'ランタン', 'id')).toBe('Lentera');

    const chunks = prepareReadAloudChunks('See {漢字|かんじ} now.', 'ja');
    expect(chunks.length).toBe(1);
    expect(chunks[0].text).toContain('かんじ');
    expect(chunks[0].to).toBeGreaterThan(chunks[0].from);
  });

  it('skips cross-ruby-boundary replacements in scene find and project search', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const body = 'Near {東京|とうきょう} Bay.';
    const opts = { query: 'Near 東', matchCase: false, wholeWord: false, regex: false, marksMode: 'never' as const };
    const state = EditorState.create({ doc: body, extensions: [editorExtensions({})] });
    const view = new EditorView({ state, parent: host });
    try {
      const matches = computeSceneMatches(view.state, opts);
      expect(matches.length).toBe(1);
      expect(isSafeSceneReplace(body, matches[0], 'Far 西')).toBe(false);
      const detailed = applyReplaceAllDetailed(view, opts, 'Far 西');
      expect(detailed.replaced).toBe(0);
      expect(detailed.skippedRubyBoundary).toBe(1);
      expect(view.state.doc.toString()).toBe(body);
    } finally {
      view.destroy();
      host.remove();
    }

    const docs = [{ id: 's1', title: 'S1', path: 'manuscript/s1.md', synopsis: null, body }];
    const q = { text: 'Near 東', regex: false, case: false, whole_word: false, scope: { kind: 'manuscript' as const }, fields: ['body' as const] };
    const preview = runSearch(docs, q, 'Far 西');
    expect(preview.total).toBe(0);
    expect(preview.skipped_ruby_boundary).toBe(1);
    const planned = planReplace(docs, q, 'Far 西', null);
    expect(planned.replaced).toBe(0);
    expect(planned.skippedRubyBoundary).toBe(1);
  });

  it('keeps <rt> directly inside <ruby> for multi-span Codex & Find marks, guards Replace All groups, Format flanking, Popover invalid selection, and Grammar boundary lints', async () => {
    const docText = '{夜神|やがみ}{月|ライト} and {Lentera|ランタン}nya';
    const matcher = buildMatcher([
      { entry_id: 'e1', text: '夜神月', case: 'insensitive' },
      { entry_id: 'e2', text: 'Lenteranya', case: 'insensitive' },
    ]);
    const host = document.createElement('div');
    document.body.appendChild(host);
    setCodexExtension(
      codexExtension({
        matcher,
        entries: new Map([
          ['e1', { id: 'e1', kind: 'character', ink: 'ai' }],
          ['e2', { id: 'e2', kind: 'item', ink: 'koke' }],
        ]),
      }),
    );
    const state = EditorState.create({
      doc: docText,
      extensions: [editorExtensions({}), searchMarks],
    });
    const view = new EditorView({ state, parent: host });
    try {
      setSearchMarks({
        ranges: [
          { from: 1, to: 17 },
          { from: 22, to: 39 },
        ],
      });
      const rts = [...view.dom.querySelectorAll('rt.cm-ruby-rt')];
      expect(rts.length).toBeGreaterThanOrEqual(3);
      for (const rt of rts) {
        expect(rt.parentElement?.tagName).toBe('RUBY');
      }

      view.dispatch({ selection: EditorSelection.range(0, view.state.doc.length) });
      expect(furiganaPopover.openFromView(view)).toBe(false);
      expect(furiganaPopover.target).toBeNull();
    } finally {
      setSearchMarks(null);
      setCodexExtension([]);
      view.destroy();
      host.remove();
    }

    const host2 = document.createElement('div');
    document.body.appendChild(host2);
    const v2 = new EditorView({
      state: EditorState.create({
        doc: '{Lentera|ランタン}nya\nは{漢字|かんじ}を\nA {漢字|かんじ} B\n{aa|えー}',
        extensions: [editorExtensions({})],
      }),
      parent: host2,
    });
    try {
      v2.dispatch({ selection: EditorSelection.range(1, 8) });
      expect(toggleBold(v2)).toBe(false);
      expect(v2.state.doc.line(1).text).toBe('{Lentera|ランタン}nya');

      const l2 = v2.state.doc.line(2);
      v2.dispatch({ selection: EditorSelection.range(l2.from + 2, l2.from + 4) });
      expect(toggleBold(v2)).toBe(false);
      expect(v2.state.doc.line(2).text).toBe('は{漢字|かんじ}を');

      const l3 = v2.state.doc.line(3);
      v2.dispatch({ selection: EditorSelection.range(l3.from + 3, l3.from + 5) });
      expect(toggleBold(v2)).toBe(true);
      expect(v2.state.doc.line(3).text).toBe('A **{漢字|かんじ}** B');

      const l3Bold = v2.state.doc.line(3);
      v2.dispatch({ selection: EditorSelection.range(l3Bold.from + 5, l3Bold.from + 7) });
      expect(toggleItalic(v2)).toBe(true);
      expect(v2.state.doc.line(3).text).toBe('A ***{漢字|かんじ}*** B');

      const res = applyReplaceAllDetailed(
        v2,
        { query: 'a', matchCase: true, wholeWord: false, marksMode: 'never' },
        '',
      );
      expect(res.skippedRubyBoundary).toBe(2);
      expect(v2.state.doc.line(4).text).toBe('{aa|えー}');

      const criticRes = applyReplaceAllDetailed(
        v2,
        { query: 'a', matchCase: true, wholeWord: false, marksMode: 'never' },
        '-',
      );
      expect(criticRes.skippedRubyBoundary).toBe(2);
      expect(v2.state.doc.line(4).text).toBe('{aa|えー}');
    } finally {
      v2.destroy();
      host2.remove();
    }

    const host3 = document.createElement('div');
    document.body.appendChild(host3);
    const v3 = new EditorView({
      state: EditorState.create({
        doc: '**Dia** {月|ライト}nya\n**{月|ライト}nya**',
        extensions: [editorExtensions({})],
      }),
      parent: host3,
    });
    try {
      const l1 = v3.state.doc.line(1);
      v3.dispatch({ selection: EditorSelection.range(2, l1.from + l1.text.indexOf('}') + 1) });
      expect(toggleBold(v3)).toBe(false);
      expect(v3.state.doc.line(1).text).toBe('**Dia** {月|ライト}nya');

      const l2 = v3.state.doc.line(2);
      v3.dispatch({ selection: EditorSelection.range(l2.to - 5, l2.to - 2) });
      expect(toggleBold(v3)).toBe(false);
      expect(v3.state.doc.line(2).text).toBe('**{月|ライト}nya**');
    } finally {
      v3.destroy();
      host3.remove();
    }

    const mockDocs = [{ id: 's1', title: 'S1', path: 'manuscript/s1.md', synopsis: null, body: 'Word {aa|えー} end.' }];
    const qAll = { text: 'a', regex: false, case: true, whole_word: false, scope: { kind: 'manuscript' as const }, fields: ['body' as const] };
    expect(runSearch(mockDocs, qAll, '').skipped_ruby_boundary).toBe(2);
    expect(planReplace(mockDocs, qAll, '', null).replaced).toBe(0);
    expect(runSearch(mockDocs, qAll, '-').skipped_ruby_boundary).toBe(2);

    const eng = new GrammarEngine();
    await eng.init('AGFzbQEAAA==', null, { dialect: 'american', preset: 'fiction', customWords: [], ignoredRules: [] });
    const lintBody = 'She saw {very|ベリー} big and {teh|て} book.';
    const lintRes = eng.lintBody(lintBody);
    expect(lintRes.lints.some((l) => lintBody.slice(l.from, l.to) === 'teh')).toBe(true);
    for (const l of lintRes.lints) {
      const slice = lintBody.slice(l.from, l.to);
      expect(slice).not.toContain('|');
      expect(slice).not.toContain('}');
    }
  });
});
