import { afterEach, describe, expect, it } from 'vitest';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { LanguageSupport, forceParsing } from '@codemirror/language';
import { Compartment, EditorState, type Extension } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import fixture from '../../../../src-tauri/tests/fixtures/contract/mentions.json';
import { buildMatcher } from '../../codex/matcher';
import { buildPatterns } from '../../codex/patterns';
import type { Alias } from '../../ipc/types/Alias';
import type { CodexPattern } from '../../ipc/types/CodexPattern';
import { makeView, setComposing } from '../../test/dom';
import { compartments, editorExtensions, proseDialect } from '../setup';
import { markdownHighlight } from './highlight';
import { liveStyling } from './live';
import { buildCodex, caretMention, codexExtension, mentionAt, codexRanges, onCaretMention, type CodexData, type CodexMarkEntry } from './codex';

const INK = { character: 'kaki', place: 'koke', item: 'seiji' } as const;
const patterns = fixture.patterns as CodexPattern[];
const entries = new Map<string, CodexMarkEntry>(
  fixture.entries.map((e) => [e.id, { id: e.id, kind: e.kind as CodexMarkEntry['kind'], ink: INK[e.kind as keyof typeof INK] }]),
);
const data: CodexData = { matcher: buildMatcher(patterns), entries };

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

function ranges(v: EditorView) {
  const out: { start: number; end: number; entry: string; text: string }[] = [];
  codexRanges(v).between(0, v.state.doc.length, (from, to, deco) => {
    out.push({ start: from, end: to, entry: deco.spec.entryId, text: v.state.sliceDoc(from, to) });
  });
  return out;
}

const viewOf = (doc: string, ext: Extension = codexExtension(data), anchor = 0) =>
  (view = makeView(EditorState.create({ doc, selection: { anchor }, extensions: [ext] })));

describe('codex marks (mentions.json)', () => {
  const cm = (text: string, offset: number) => offset - (text.slice(0, offset).match(/\r\n/g)?.length ?? 0);
  for (const c of fixture.cases) {
    it(c.name, () => {
      const v = viewOf(c.text);
      const want = (list: { start: number; end: number; entry: string; text: string }[]) =>
        list.map((m) => ({ ...m, start: cm(c.text, m.start), end: cm(c.text, m.end) }));
      expect(ranges(v)).toEqual(want(c.expect));
      expect(ranges(v)).toEqual(want(data.matcher.matchAll(c.text).map((m) => ({ start: m.start, end: m.end, entry: m.entryId, text: c.text.slice(m.start, m.end) }))));
    });
  }

  it('renders .cm-codex-mention spans with the entry id, kind and ink', () => {
    const v = viewOf('Mara met Kai at the shrine.');
    const spans = [...v.contentDOM.querySelectorAll<HTMLElement>('.cm-codex-mention')];
    expect(spans.map((s) => [s.textContent, s.dataset.entryId, s.dataset.kind])).toEqual([
      ['Mara', 'mara0001', 'character'],
      ['Kai', 'kaia0001', 'character'],
    ]);
    expect(spans[0].getAttribute('style')).toContain('--cx: var(--kaki)');
  });

  it('marks nothing without patterns', () => {
    const v = viewOf('Mara met Kai.', codexExtension({ matcher: buildMatcher([]), entries: new Map() }));
    expect(ranges(v)).toEqual([]);
  });
});

describe('editing and new patterns', () => {
  it('re-matches the edited lines only, and ends where a fresh build would', () => {
    const v = viewOf('Mara waited.\n\nKai came.\n\nNobody else.');
    v.dispatch({ changes: { from: v.state.doc.length, insert: ' Then Sumi.' } });
    v.dispatch({ changes: { from: 0, to: 4, insert: 'Kai' } });
    v.dispatch({ changes: { from: 14, insert: 'X' } });
    const fresh = buildCodex(v);
    const freshList: [number, number][] = [];
    fresh.between(0, v.state.doc.length, (f, t) => void freshList.push([f, t]));
    expect(ranges(v).map((r) => [r.start, r.end])).toEqual(freshList);
    expect(ranges(v).map((r) => r.text)).toEqual(['Kai', 'Sumi']);
  });

  it('a pattern change re-decorates through the compartment, caret and text untouched', () => {
    const slot = new Compartment();
    const doc = 'Bramwell rowed. Bramwell waited.';
    const v = viewOf(doc, slot.of(codexExtension(data)), 8);
    expect(ranges(v)).toEqual([]);
    const withTokio = buildPatterns([...fixture.entries.map((e) => ({ ...e, aliases: e.aliases as Alias[] })), { id: 'bram0001', title: 'Bramwell', aliases: [] }]);
    const next: CodexData = { matcher: buildMatcher(withTokio), entries: new Map([...entries, ['bram0001', { id: 'bram0001', kind: 'character', ink: 'kaki' }]]) };
    v.dispatch({ effects: slot.reconfigure(codexExtension(next)) });
    expect(ranges(v).map((r) => [r.text, r.entry])).toEqual([
      ['Bramwell', 'bram0001'],
      ['Bramwell', 'bram0001'],
    ]);
    expect(v.state.selection.main.head).toBe(8);
    expect(v.state.sliceDoc()).toBe(doc);
  });
});

describe('caret mention (the margin card)', () => {
  const line = 'Mara met Kai, then Sumi.';

  it('takes the mention under the caret, else the nearest before it, else the line first', () => {
    expect(caretMention(viewOf(line, codexExtension(data), 10))).toMatchObject({ entryId: 'kaia0001', line: 1 });
    view!.destroy();
    expect(caretMention(viewOf(line, codexExtension(data), 16))).toMatchObject({ entryId: 'kaia0001' });
    view!.destroy();
    expect(caretMention(viewOf(`x\n${line}`, codexExtension(data), 2))).toMatchObject({ entryId: 'mara0001', line: 2 });
    view!.destroy();
    expect(caretMention(viewOf('Nobody here.', codexExtension(data), 3))).toBeNull();
  });

  it('mentionAt: the mark covering a position, from either side (the pointer\'s mention)', () => {
    const v = viewOf(`x\n${line}`, codexExtension(data), 0);
    const kai = 2 + line.indexOf('Kai');
    expect(mentionAt(v, kai)).toMatchObject({ entryId: 'kaia0001', from: kai, to: kai + 3, line: 2 });
    expect(mentionAt(v, kai + 3)).toMatchObject({ entryId: 'kaia0001' });
    expect(mentionAt(v, 2 + line.indexOf('met'))).toBeNull();
  });

  it('tells its listeners when the caret moves to another line', () => {
    const seen: (string | null)[] = [];
    const off = onCaretMention((_v, m) => seen.push(m?.entryId ?? null));
    const v = viewOf(`${line}\n\nNobody.`);
    v.dispatch({ selection: { anchor: v.state.doc.length } });
    v.dispatch({ selection: { anchor: 20 } });
    off();
    expect(seen).toEqual([null, 'sumi0001']);
  });
});

describe('links (P1.5-margin DoD #17)', () => {
  const prose = (doc: string, anchor = 0) =>
    viewOf(doc, [new LanguageSupport(markdownLanguage), markdownHighlight, liveStyling, codexExtension(data)], anchor);
  const link = `[Kai's old chart](https://example.com/kai "Kai's chart")`;
  const texts = (v: EditorView) => ranges(v).map((r) => [r.text, r.start]);

  it('marks the link text only, with the caret on the line and off it', () => {
    const doc = `${link} by Mara.\n\nNext line.`;
    for (const anchor of [0, doc.length]) {
      const v = prose(doc, anchor);
      expect(texts(v)).toEqual([
        ['Kai', 1],
        ['Mara', link.length + 4],
      ]);
      v.destroy();
    }
  });

  it('no marks in an autolink, a bare URL or an e-mail address', () => {
    const v = prose('See <https://kai.example/mara> and https://example.com/Kai or www.kai.example, mail kai@example.com. Kai waved.');
    expect(ranges(v).map((r) => r.text)).toEqual(['Kai']);
    expect(ranges(v)[0].start).toBe(v.state.doc.toString().lastIndexOf('Kai'));
  });

  it('no marks in a link title, in either quote style, or in a reference definition', () => {
    const v = prose(`[chart](x "Mara's") [map](y 'Kai') [z](q (Sumi))\n\n[ref]: https://kai.example "Mara"`);
    expect(ranges(v)).toEqual([]);
  });

  it('no marks in a link title carried over onto the next line (inline and reference)', () => {
    let v = prose('[ref]: https://x.example\n  "Kai title"\n\nKai waved.');
    expect(texts(v)).toEqual([['Kai', v.state.doc.toString().lastIndexOf('Kai')]]);
    v.destroy();
    v = prose('[a](https://x.example "first\nKai second")\n\nKai waved.');
    expect(texts(v)).toEqual([['Kai', v.state.doc.toString().lastIndexOf('Kai')]]);
    const at = v.state.doc.toString().indexOf('second');
    v.dispatch({ changes: { from: at, insert: 'Mara ' } });
    expect(texts(v)).toEqual([['Kai', v.state.doc.toString().lastIndexOf('Kai')]]);
    v.destroy();
  });

  it('a line without link syntax is matched as before (no tree walk needed)', () => {
    const v = prose('Mara met Kai at the shrine.');
    expect(ranges(v).map((r) => r.text)).toEqual(['Mara', 'Kai']);
  });

  it('editing keeps the rule: a URL typed around a name drops its mark', () => {
    const v = prose('Kai waved.');
    expect(ranges(v).map((r) => r.text)).toEqual(['Kai']);
    v.dispatch({ changes: { from: 0, insert: '[x](https://' } });
    v.dispatch({ changes: { from: v.state.doc.length - ' waved.'.length, insert: ')' } });
    expect(v.state.doc.toString()).toBe('[x](https://Kai) waved.');
    expect(ranges(v)).toEqual([]);
  });

  it('the mention span wraps the link span: one underline (the dotted one)', () => {
    const v = prose(`Off the line.\n\n${link}`, 0);
    const mention = v.contentDOM.querySelector<HTMLElement>('.cm-codex-mention')!;
    expect(mention.textContent).toBe('Kai');
    expect(mention.closest('.cm-md-link')).toBeNull();
    expect(mention.querySelector('.cm-md-link')?.textContent).toBe('Kai');
    expect(v.contentDOM.querySelectorAll('.cm-codex-mention .cm-md-url, .cm-md-url .cm-codex-mention')).toHaveLength(0);
  });

  it('the app setup nests the same way (editorExtensions, codex through its compartment)', () => {
    const v = viewOf(`Off the line.\n\n${link}`, editorExtensions());
    v.dispatch({ effects: compartments.codex.reconfigure(codexExtension(data)) });
    const mention = v.contentDOM.querySelector<HTMLElement>('.cm-codex-mention')!;
    expect(mention.textContent).toBe('Kai');
    expect(mention.closest('.cm-md-link')).toBeNull();
    expect(mention.querySelector('.cm-md-link')).not.toBeNull();
  });

  it('marks follow the parser: a new tree (no edit) rebuilds, but not during composition', () => {
    const doc = 'Go to https://example.com/Kai now.';
    const slot = new Compartment();
    const v = viewOf(doc, [slot.of([]), codexExtension(data)]);
    expect(ranges(v).map((r) => r.text)).toEqual(['Kai']);
    v.dispatch({ effects: slot.reconfigure(proseDialect()) });
    expect(ranges(v)).toEqual([]);
    v.destroy();

    const slot2 = new Compartment();
    const w = viewOf(doc, [slot2.of([]), codexExtension(data)]);
    setComposing(w, true);
    w.dispatch({ effects: slot2.reconfigure(proseDialect()) });
    expect(ranges(w).map((r) => r.text)).toEqual(['Kai']);
    setComposing(w, false);
  });
});

describe('M6a: no marks in text that is not the scene’s (mentions.json › critic, DoD #14)', () => {
  const cm = (text: string, offset: number) => offset - (text.slice(0, offset).match(/\r\n/g)?.length ?? 0);
  const critic = ((fixture as { critic?: { name: string; text: string; expect: { start: number; end: number; entry: string; text: string }[] }[] }).critic ?? []);
  for (const c of critic) {
    it(c.name, () => {
      const v = viewOf(c.text, [proseDialect(), codexExtension(data)]);
      forceParse(v);
      expect(ranges(v)).toEqual(c.expect.map((m) => ({ ...m, start: cm(c.text, m.start), end: cm(c.text, m.end) })));
    });
  }

  it('on the active line too (a comment shown as text)', () => {
    const doc = 'Kai said {>>ask Kai<<} and {--Kai--} left.';
    const v = viewOf(doc, [proseDialect(), codexExtension(data)], 3);
    forceParse(v);
    expect(ranges(v).map((r) => r.start)).toEqual([0]);
  });
});

function forceParse(v: EditorView): void {
  forceParsing(v, v.state.doc.length, 5000);
}
