import { afterEach, describe, expect, it } from 'vitest';
import { history, redo, undo } from '@codemirror/commands';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { forceParsing, LanguageSupport } from '@codemirror/language';
import { EditorSelection, EditorState, type Extension, type TransactionSpec } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { makeView, setComposing } from '../test/dom';
import {
  activeFormats,
  normalizeUrl,
  removeLink,
  setLink,
  toggleBold,
  toggleHeading,
  toggleItalic,
  toggleQuote,
  toggleStrike,
  wordAt,
  type ActiveFormats,
} from './format';
import { pendingField } from './pendingFormats';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

function parse(spec: string): { doc: string; ranges: { anchor: number; head: number }[] } {
  let doc = '';
  let pos = 0;
  const ranges: { anchor: number; head: number }[] = [];
  let open = -1;
  for (let i = 0; i < spec.length; i++) {
    const c = spec[i];
    if (c === '|') ranges.push({ anchor: pos, head: pos });
    else if (c === '⟦') open = pos;
    else if (c === '⟧') ranges.push({ anchor: open, head: pos });
    else {
      doc += c;
      if (!(c === '\r' && spec[i + 1] === '\n')) pos++;
    }
  }
  return { doc, ranges };
}

function show(state: EditorState): string {
  const marks: [number, string][] = [];
  for (const r of state.selection.ranges) {
    if (r.empty) marks.push([r.head, '|']);
    else marks.push([r.from, '⟦'], [r.to, '⟧']);
  }
  marks.sort((a, b) => b[0] - a[0] || (a[1] === '⟦' ? -1 : 1));
  let out = state.sliceDoc();
  for (const [pos, m] of marks) {
    const at = state.sliceDoc(0, pos).length;
    out = out.slice(0, at) + m + out.slice(at);
  }
  return out;
}

function open(spec: string, extra: Extension[] = []): EditorView {
  const { doc, ranges } = parse(spec);
  const crlf = doc.includes('\r\n');
  view = makeView(
    EditorState.create({
      doc,
      selection: EditorSelection.create(ranges.map((r) => EditorSelection.range(r.anchor, r.head))),
      extensions: [
        new LanguageSupport(markdownLanguage),
        history(),
        pendingField,
        EditorState.allowMultipleSelections.of(true),
        crlf ? EditorState.lineSeparator.of('\r\n') : [],
        ...extra,
      ],
    }),
  );
  forceParsing(view, view.state.doc.length, 5000);
  return view;
}

type Cmd = (v: EditorView) => boolean;
const H = (level: 0 | 1 | 2 | 3): Cmd => toggleHeading(level);
const L = (url: string): Cmd => setLink(url);

interface Case {
  name: string;
  before: string;
  run: Cmd;
  after: string;
  node?: [string, string];
  active?: Partial<ActiveFormats>;
}

const CASES: Case[] = [
  { name: 'bold a selection', before: 'x ⟦bold⟧ y', run: toggleBold, after: 'x **⟦bold⟧** y', node: ['StrongEmphasis', 'bold'], active: { bold: true } },
  { name: 'bold trims edge spaces', before: '⟦word ⟧rest', run: toggleBold, after: '**⟦word** ⟧rest', node: ['StrongEmphasis', 'word'], active: { bold: true } },
  { name: 'bold trims both edges', before: 'a⟦ two words ⟧b', run: toggleBold, after: 'a⟦ **two words** ⟧b', node: ['StrongEmphasis', 'two words'] },
  { name: 'bold the word at the caret', before: 'a wo|rd b', run: toggleBold, after: 'a **wo|rd** b', node: ['StrongEmphasis', 'word'], active: { bold: true } },
  { name: 'bold: anak-anak is one word', before: 'anak-an|ak main', run: toggleBold, after: '**anak-an|ak** main', node: ['StrongEmphasis', 'anak-anak'] },
  { name: "bold: don't is one word", before: "I don|'t know", run: toggleBold, after: "I **don|'t** know", node: ['StrongEmphasis', "don't"] },
  { name: 'bold: Kai’s is one word', before: 'Kai’|s lantern', run: toggleBold, after: '**Kai’|s** lantern', node: ['StrongEmphasis', 'Kai’s'] },
  { name: 'bold: punctuation is not part of the word', before: 'St|op. Go', run: toggleBold, after: '**St|op**. Go', node: ['StrongEmphasis', 'Stop'] },
  { name: 'bold on an empty pair from an older version removes it', before: 'a **|** b', run: toggleBold, after: 'a | b' },
  { name: 'bold off from inside a span', before: '**bo|ld**', run: toggleBold, after: 'bo|ld', active: { bold: false } },
  { name: 'bold off: __ is recognised', before: '__bo|ld__ x', run: toggleBold, after: 'bo|ld x', active: { bold: false } },
  { name: 'bold off: selection holding the marks', before: 'x ⟦**bold**⟧ y', run: toggleBold, after: 'x ⟦bold⟧ y', active: { bold: false } },
  { name: 'bold off: selection inside the span', before: 'x **⟦bold⟧** y', run: toggleBold, after: 'x ⟦bold⟧ y' },
  { name: 'bold off part of a span splits it', before: '**a ⟦b⟧ c**', run: toggleBold, after: '**a** ⟦b⟧ **c**', node: ['StrongEmphasis', 'c'], active: { bold: false } },
  { name: 'bold off the start of a span', before: '**⟦ab⟧ cd**', run: toggleBold, after: '⟦ab⟧ **cd**', node: ['StrongEmphasis', 'cd'] },
  { name: 'bold: inner marks go first', before: '⟦a **b** c⟧', run: toggleBold, after: '**⟦a b c⟧**', node: ['StrongEmphasis', 'a b c'], active: { bold: true } },
  { name: 'bold: a partly marked selection becomes fully marked', before: '⟦a **b⟧ c**', run: toggleBold, after: '**⟦a b⟧ c**', node: ['StrongEmphasis', 'a b c'], active: { bold: true } },
  { name: 'bold: an adjacent span is joined', before: '**a**⟦b⟧ c', run: toggleBold, after: '**a⟦b⟧** c', node: ['StrongEmphasis', 'ab'] },
  { name: 'italic a selection', before: 'I said ⟦hello⟧', run: toggleItalic, after: 'I said *⟦hello⟧*', node: ['Emphasis', 'hello'], active: { italic: true } },
  { name: 'italic the word', before: 'so|ft', run: toggleItalic, after: '*so|ft*', node: ['Emphasis', 'soft'] },
  { name: 'italic off: _x_ is recognised', before: '_so|ft_', run: toggleItalic, after: 'so|ft', active: { italic: false } },
  { name: 'italic + bold: *ab* → ***ab***', before: '*a|b*', run: toggleBold, after: '***a|b***', node: ['StrongEmphasis', 'ab'], active: { bold: true, italic: true } },
  { name: 'bold + italic: **ab** → ***ab***', before: '**a|b**', run: toggleItalic, after: '***a|b***', node: ['Emphasis', '**ab**'], active: { bold: true, italic: true } },
  { name: '***ab*** − bold = *ab*', before: '***a|b***', run: toggleBold, after: '*a|b*', node: ['Emphasis', 'ab'], active: { bold: false, italic: true } },
  { name: '***ab*** − italic = **ab**', before: '***a|b***', run: toggleItalic, after: '**a|b**', node: ['StrongEmphasis', 'ab'], active: { bold: true, italic: false } },
  { name: 'italic inside bold text', before: '**a ⟦b⟧ c**', run: toggleItalic, after: '**a *⟦b⟧* c**', node: ['Emphasis', 'b'], active: { bold: true, italic: true } },
  { name: 'strike a selection', before: '⟦gone⟧ now', run: toggleStrike, after: '~~⟦gone⟧~~ now', node: ['Strikethrough', 'gone'], active: { strike: true } },
  { name: 'strike off from inside', before: '~~go|ne~~', run: toggleStrike, after: 'go|ne', active: { strike: false } },
  { name: 'per paragraph, blank line untouched', before: '⟦one\n\ntwo⟧', run: toggleBold, after: '**⟦one**\n\n**two⟧**', node: ['StrongEmphasis', 'two'], active: { bold: true } },
  { name: 'mixed paragraphs → all on', before: '⟦**one**\n\ntwo⟧', run: toggleBold, after: '⟦**one**\n\n**two⟧**', active: { bold: true } },
  { name: 'all on → all off', before: '⟦**one**\n\n**two**⟧', run: toggleBold, after: '⟦one\n\ntwo⟧', active: { bold: false } },
  { name: 'one paragraph over two lines is one span', before: '⟦line one\nline two⟧', run: toggleBold, after: '**⟦line one\nline two⟧**', node: ['StrongEmphasis', 'line one\nline two'] },
  { name: 'several ranges, each on its own', before: '⟦a⟧ b ⟦c⟧', run: toggleBold, after: '**⟦a⟧** b **⟦c⟧**' },
  { name: 'several ranges decide each for itself', before: '⟦**a**⟧ b ⟦c⟧', run: toggleBold, after: '⟦a⟧ b **⟦c⟧**' },
  { name: 'bold inside a list item', before: '- ite|m', run: toggleBold, after: '- **ite|m**', node: ['StrongEmphasis', 'item'] },
  { name: 'bold a whole quoted line leaves "> "', before: '⟦> quoted text⟧', run: toggleBold, after: '⟦> **quoted text⟧**', node: ['StrongEmphasis', 'quoted text'] },
  { name: 'a CRLF doc stays CRLF', before: 'one\r\n\r\n⟦two⟧\r\n', run: toggleBold, after: 'one\r\n\r\n**⟦two⟧**\r\n', node: ['StrongEmphasis', 'two'] },
  { name: 'heading 1 on a paragraph', before: 'Tit|le', run: H(1), after: '# Tit|le', node: ['ATXHeading1', 'Title'], active: { heading: 1 } },
  { name: 'the same level removes it', before: '# Tit|le', run: H(1), after: 'Tit|le', active: { heading: 0 } },
  { name: 'another level replaces it', before: '# Tit|le', run: H(2), after: '## Tit|le', node: ['ATXHeading2', 'Title'], active: { heading: 2 } },
  { name: 'heading 3 with the caret at the line start', before: '|Title', run: H(3), after: '### |Title', node: ['ATXHeading3', 'Title'] },
  { name: 'normal text drops the closing #s', before: '# Ti|tle #', run: H(0), after: 'Ti|tle', active: { heading: 0 } },
  { name: 'a setext heading becomes ATX', before: 'Title|\n=====', run: H(2), after: '## Title|', node: ['ATXHeading2', 'Title'], active: { heading: 2 } },
  { name: 'a setext heading of the same level goes', before: 'Title|\n=====', run: H(1), after: 'Title|', active: { heading: 0 } },
  { name: 'every touched line, blank lines skipped', before: '⟦one\n\ntwo⟧', run: H(3), after: '### ⟦one\n\n### two⟧', node: ['ATXHeading3', 'two'], active: { heading: 3 } },
  { name: 'a heading inside a quote', before: '> quo|te', run: H(2), after: '> ## quo|te', node: ['ATXHeading2', 'quote'] },
  { name: 'quote a line', before: 'wor|ds', run: toggleQuote, after: '> wor|ds', node: ['Blockquote', '> words'], active: { quote: true } },
  { name: 'unquote a line', before: '> wor|ds', run: toggleQuote, after: 'wor|ds', active: { quote: false } },
  { name: 'quote every non-blank line, blank lines stay blank', before: '⟦a\n\nb⟧', run: toggleQuote, after: '> ⟦a\n\n> b⟧', active: { quote: true } },
  { name: 'quote: partly quoted → all quoted', before: '⟦> a\nb⟧', run: toggleQuote, after: '⟦> a\n> b⟧', active: { quote: true } },
  { name: 'quote: all quoted → none', before: '⟦> a\n> b⟧', run: toggleQuote, after: '⟦a\nb⟧', active: { quote: false } },
  { name: 'link the selection, a bare domain gets https', before: 'see ⟦the map⟧ here', run: L('example.com'), after: 'see [⟦the map⟧](https://example.com) here', node: ['Link', 'the map'], active: { link: true } },
  { name: 'link the word, URL trimmed and spaces escaped', before: 'wor|d', run: L('  https://a.b/c d '), after: '[wor|d](https://a.b/c%20d)', node: ['Link', 'word'] },
  { name: 'link: parentheses escaped', before: '⟦paren⟧', run: L('example.com/a_(b)'), after: '[⟦paren⟧](https://example.com/a_%28b%29)', node: ['Link', 'paren'] },
  { name: 'link: mailto kept', before: '⟦mail⟧', run: L('mailto:kai@example.com'), after: '[⟦mail⟧](mailto:kai@example.com)', node: ['Link', 'mail'] },
  { name: 'editing a link changes only its URL', before: '[te|xt](https://old.example)', run: L('new.example'), after: '[te|xt](https://new.example)', active: { link: true } },
  { name: 'editing a link keeps its title', before: '[t|ext](https://x.y "T")', run: L('z.com'), after: '[t|ext](https://z.com "T")' },
  { name: 'remove link keeps the text', before: 'a [te|xt](https://x.y) b', run: removeLink, after: 'a te|xt b', active: { link: false } },
];

function wrapped(doc: string, node: SyntaxNode): string {
  if (node.name === 'Blockquote') return doc.slice(node.from, node.to);
  if (node.name.startsWith('ATXHeading')) return doc.slice(node.from, node.to).replace(/^#+\s*/, '');
  if (node.name === 'Link') {
    const marks: SyntaxNode[] = [];
    for (let c = node.firstChild; c; c = c.nextSibling) if (c.name === 'LinkMark') marks.push(c);
    return doc.slice(marks[0].to, marks[1].from);
  }
  return doc.slice(node.firstChild!.to, node.lastChild!.from);
}

function nodesNamed(doc: string, name: string): string[] {
  const out: string[] = [];
  markdownLanguage.parser.parse(doc).iterate({
    enter(ref) {
      if (ref.name === name) out.push(wrapped(doc, ref.node));
    },
  });
  return out;
}

describe('format commands (DoD #1)', () => {
  it('has at least 40 cases', () => expect(CASES.length).toBeGreaterThanOrEqual(40));

  for (const c of CASES) {
    it(c.name, () => {
      const v = open(c.before);
      const before = v.state;
      const specs: TransactionSpec[] = [];
      const dispatch = v.dispatch.bind(v);
      v.dispatch = ((spec: TransactionSpec) => {
        specs.push(spec);
        dispatch(spec);
      }) as EditorView['dispatch'];
      expect(c.run(v)).toBe(true);
      expect(show(v.state)).toBe(c.after);
      expect(specs).toHaveLength(1);
      expect(specs[0].userEvent).toMatch(/^input\.format\./);
      if (c.node) {
        const doc = v.state.sliceDoc().replace(/\r\n/g, '\n');
        expect(nodesNamed(doc, c.node[0])).toContain(c.node[1]);
      }
      if (c.active) expect(activeFormats(v.state)).toMatchObject(c.active);
      const after = v.state.sliceDoc();
      expect(undo(v)).toBe(true);
      expect(show(v.state)).toBe(c.before);
      expect(v.state.sliceDoc()).toBe(before.sliceDoc());
      expect(redo(v)).toBe(true);
      expect(v.state.sliceDoc()).toBe(after);
    });
  }
});

describe('round trips', () => {
  const twice: [string, Cmd][] = [
    ['x ⟦bold⟧ y', toggleBold],
    ['a wo|rd b', toggleBold],
    ['a | b', toggleBold],
    ['I said ⟦hello there⟧.', toggleItalic],
    ['so|ft', toggleItalic],
    ['⟦gone⟧ now', toggleStrike],
    ['⟦one\n\ntwo⟧', toggleBold],
    ['⟦one\n\ntwo⟧', toggleItalic],
    ['Tit|le', H(1)],
    ['Tit|le', H(2)],
    ['⟦one\n\ntwo⟧', H(3)],
    ['wor|ds', toggleQuote],
    ['⟦a\n\nb⟧', toggleQuote],
    ['one\r\n\r\n⟦two⟧\r\n', toggleBold],
  ];
  for (const [spec, cmd] of twice) {
    it(`toggling twice gives back ${JSON.stringify(spec)}`, () => {
      const v = open(spec);
      cmd(v);
      forceParsing(v, v.state.doc.length, 5000);
      cmd(v);
      expect(show(v.state)).toBe(spec);
    });
  }

  it('link then remove link gives the text back', () => {
    const v = open('see ⟦the map⟧ here');
    setLink('example.com')(v);
    forceParsing(v, v.state.doc.length, 5000);
    removeLink(v);
    expect(show(v.state)).toBe('see ⟦the map⟧ here');
  });
});

describe('when commands do nothing', () => {
  const all: [string, Cmd][] = [
    ['bold', toggleBold],
    ['italic', toggleItalic],
    ['strike', toggleStrike],
    ['heading', H(1)],
    ['quote', toggleQuote],
    ['link', L('example.com')],
  ];
  for (const [name, cmd] of all) {
    it(`${name}: no transaction while composing`, () => {
      const v = open('a ⟦word⟧ b');
      setComposing(v, true);
      const before = v.state;
      expect(cmd(v)).toBe(false);
      expect(v.state).toBe(before);
    });
    it(`${name}: no transaction in a read-only state`, () => {
      const v = open('a ⟦word⟧ b', [EditorState.readOnly.of(true)]);
      const before = v.state;
      expect(cmd(v)).toBe(false);
      expect(v.state).toBe(before);
    });
  }
});

describe('helpers', () => {
  it('wordAt', () => {
    const state = EditorState.create({ doc: 'Kai’s anak-anak, don’t stop' });
    const word = (pos: number) => {
      const w = wordAt(state, pos);
      return w && state.sliceDoc(w.from, w.to);
    };
    expect(word(2)).toBe('Kai’s');
    expect(word(10)).toBe('anak-anak');
    expect(word(16)).toBeNull();
    expect(word(19)).toBe('don’t');
  });

  it('normalizeUrl', () => {
    expect(normalizeUrl('  example.com  ')).toBe('https://example.com');
    expect(normalizeUrl('http://x.y/a b')).toBe('http://x.y/a%20b');
    expect(normalizeUrl('mailto:kai@example.com')).toBe('mailto:kai@example.com');
    expect(normalizeUrl('kai@example.com')).toBe('mailto:kai@example.com');
    expect(normalizeUrl('//cdn.example/x')).toBe('https://cdn.example/x');
    expect(normalizeUrl('#notes')).toBe('#notes');
    expect(normalizeUrl('a(b)')).toBe('https://a%28b%29');
    expect(normalizeUrl('   ')).toBe('');
  });

  it('activeFormats on plain text and on a heading in a quote', () => {
    expect(activeFormats(open('pla|in').state)).toEqual({ bold: false, italic: false, strike: false, heading: 0, quote: false, link: false });
    view?.destroy();
    expect(activeFormats(open('> ## Ti|tle').state)).toMatchObject({ heading: 2, quote: true });
  });
});
