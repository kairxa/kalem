import { describe, expect, it } from 'vitest';
import type { SyntaxNode } from '@lezer/common';
import { EditorState } from '@codemirror/state';
import { syntaxTree, forceParsing } from '@codemirror/language';
import { insertNewlineContinueMarkup } from '@codemirror/lang-markdown';
import { makeView } from '../../test/dom';
import { timing } from '../../testing/timing';
import { proseDialect } from '../setup';
import { proseParser } from './parser';
import { collectDialect, scanDialect } from './scan';
import type { DialectScan } from './types';
import corpusJson from '../../../../src-tauri/tests/fixtures/dialect/corpus.json';

interface Case {
  name: string;
  md: string;
  critic: [string, string][];
  refs: [string, boolean][];
  defs: [string, string][];
}
const corpus = corpusJson as unknown as { cases: Case[] };

function asCorpus(md: string, scan: DialectScan) {
  return {
    critic: scan.critic.map((s) => [s.kind, md.slice(s.from, s.to)]),
    refs: scan.refs.map((r) => [r.label, r.defined]),
    defs: scan.defs.map((d) => [d.label, md.slice(d.textFrom, d.textTo)]),
  };
}

describe('the dialect corpus (DoD #1)', () => {
  it('has cases', () => expect(corpus.cases.length).toBeGreaterThanOrEqual(30));

  for (const c of corpus.cases) {
    it(c.name, () => {
      const scan = scanDialect(c.md);
      expect(asCorpus(c.md, scan)).toEqual({ critic: c.critic, refs: c.refs, defs: c.defs });
      for (let i = 1; i < scan.critic.length; i++) expect(scan.critic[i].from).toBeGreaterThanOrEqual(scan.critic[i - 1].to);
      for (const s of scan.critic) {
        expect(c.md.slice(s.from, s.innerFrom)).toMatch(/^\{(\+\+|--|~~|==|>>)$/);
        expect(c.md.slice(s.innerTo, s.to)).toMatch(/^(\+\+|--|~~|==|<<)\}$/);
        if (s.kind === 'substitute') expect(c.md.slice(s.arrow!, s.arrow! + 2)).toBe('~>');
      }
      for (const r of scan.refs) expect(c.md.slice(r.from, r.to)).toBe(`[^${r.label}]`);
      for (const d of scan.defs) expect(c.md.slice(d.from, d.from + d.label.length + 4)).toBe(`[^${d.label}]:`);
    });
  }
});

function nodes(md: string): { name: string; from: number; to: number; node: SyntaxNode }[] {
  const out: { name: string; from: number; to: number; node: SyntaxNode }[] = [];
  proseParser.parse(md).iterate({ enter: (n) => void out.push({ name: n.name, from: n.from, to: n.to, node: n.node }) });
  return out;
}

const SPAN = new Set(['CriticInsert', 'CriticDelete', 'CriticSubstitute', 'CriticHighlight', 'CriticComment']);

describe('the syntax nodes', () => {
  it('each span has its marks; a substitution has its sides and arrow', () => {
    const md = 'a {++b++} {~~c~>d~~} {==e==}{>>f<<}';
    const all = nodes(md);
    const sub = all.find((n) => n.name === 'CriticSubstitute')!;
    const kids: string[] = [];
    for (let c = sub.node.firstChild; c; c = c.nextSibling) kids.push(`${c.name}:${md.slice(c.from, c.to)}`);
    expect(kids).toEqual(['CriticMark:{~~', 'CriticOld:c', 'CriticArrow:~>', 'CriticNew:d', 'CriticMark:~~}']);
    const ins = all.find((n) => n.name === 'CriticInsert')!;
    expect(ins.node.getChildren('CriticMark').map((m) => md.slice(m.from, m.to))).toEqual(['{++', '++}']);
    const com = all.find((n) => n.name === 'CriticComment')!;
    expect(com.node.getChildren('CriticMark').map((m) => md.slice(m.from, m.to))).toEqual(['{>>', '<<}']);
  });

  it('the text inside a span is inline Markdown; a comment is never parsed', () => {
    const md = '{++**a** [b](c)[^1]++} {>>**x** [^1]<<}\n\n[^1]: n';
    const all = nodes(md);
    const ins = all.find((n) => n.name === 'CriticInsert')!;
    const inside = all.filter((n) => n.from >= ins.from && n.to <= ins.to && n.node !== ins.node).map((n) => n.name);
    expect(inside).toEqual(expect.arrayContaining(['StrongEmphasis', 'Link', 'FootnoteReference']));
    const com = all.find((n) => n.name === 'CriticComment')!;
    expect(all.filter((n) => n.from >= com.from && n.to <= com.to && n.node !== com.node).map((n) => n.name)).toEqual(['CriticMark', 'CriticMark']);
  });

  it('no span node is ever inside another', () => {
    for (const c of corpus.cases) {
      for (const n of nodes(c.md)) {
        if (!SPAN.has(n.name)) continue;
        for (let p = n.node.parent; p; p = p.parent) expect(SPAN.has(p.name), `${c.name}: ${n.name} inside ${p.name}`).toBe(false);
      }
    }
  });

  it('a reference is never a Link, a definition never a LinkReference', () => {
    const md = 'a[^1] b [^1](x) c\n\n[^1]: x\nmore\n---\n\n[^2]: y';
    const all = nodes(md);
    expect(all.filter((n) => n.name === 'FootnoteReference').length).toBe(2);
    expect(all.some((n) => n.name === 'Link' && md.slice(n.from, n.to).startsWith('[^'))).toBe(false);
    expect(all.some((n) => n.name === 'LinkReference')).toBe(false);
    const defs = all.filter((n) => n.name === 'FootnoteDefinition');
    expect(defs.map((d) => md.slice(d.from, d.to))).toEqual(['[^1]: x\nmore\n---', '[^2]: y']);
    expect(defs[0].node.firstChild!.name).toBe('FootnoteMark');
    expect(defs[0].node.getChild('FootnoteLabel') && md.slice(defs[0].node.getChild('FootnoteLabel')!.from, defs[0].node.getChild('FootnoteLabel')!.to)).toBe('1');
  });

  it('a CRLF text gives offsets into that text', () => {
    const md = 'x {--a\r\nb--} y[^n]\r\n\r\n[^n]: t\r\n';
    const scan = scanDialect(md);
    expect(md.slice(scan.critic[0].from, scan.critic[0].to)).toBe('{--a\r\nb--}');
    expect(md.slice(scan.refs[0].from, scan.refs[0].to)).toBe('[^n]');
    expect(md.slice(scan.defs[0].from, scan.defs[0].to)).toBe('[^n]: t');
  });
});

describe('the editor language (DoD #1)', () => {
  it('is CommonMark + GFM + the dialect, and list continuation still works', () => {
    const doc = '- one {++two++}[^1]\n\n[^1]: x';
    const view = makeView(EditorState.create({ doc, selection: { anchor: '- one {++two++}[^1]'.length }, extensions: [proseDialect()] }));
    forceParsing(view, doc.length, 5000);
    const names = new Set<string>();
    syntaxTree(view.state).iterate({ enter: (n) => void names.add(n.name) });
    expect([...names]).toEqual(expect.arrayContaining(['BulletList', 'CriticInsert', 'FootnoteReference', 'FootnoteDefinition']));
    expect(proseParser.parse('~~x~~').toString()).toContain('Strikethrough');
    expect(insertNewlineContinueMarkup(view)).toBe(true);
    expect(view.state.sliceDoc(0, view.state.selection.main.head)).toBe('- one {++two++}[^1]\n- ');
    view.destroy();
  });
});

describe('speed (DoD #1)', () => {
  const scene = () => {
    const para =
      'Paper lanterns, {~~hundreds~>dozens~~} of them, drifted out from the shrine steps in {--loose --}constellations, and the water took them as if it had been waiting. ' +
      '“Tokio says a lot of things{++, most of them wrong++}.” Its flame burning {==a colour==}{>>Decide<<} and not quite anything else[^1].\n\n';
    let md = '';
    while (md.length < 60_000) md += para;
    return md + '[^1]: Check against the 1989 ferry timetable.\n';
  };

  it('scans a 60 KB annotated scene', () => {
    expect(scanDialect(scene()).critic.length).toBeGreaterThan(100);
  });

  it('incremental scanDialect matches a fresh parse across edits and isolates caller mutations', () => {
    const base = scene();
    const first = scanDialect(base);
    first.critic.push({ kind: 'insert', from: 0, to: 1, innerFrom: 0, innerTo: 1 });
    const repeated = scanDialect(base);
    expect(repeated.critic.length).toBe(first.critic.length - 1);

    const mid = Math.floor(base.length / 2);
    const edits = [
      base.slice(0, mid) + ' inserted text ' + base.slice(mid),
      base.slice(0, mid) + '{++new span++}\n\n' + base.slice(mid),
      base.slice(0, mid - 20) + base.slice(mid + 20),
      base.replaceAll('\n', '\r\n'),
    ];
    for (const edited of edits) {
      const got = scanDialect(edited);
      const src = edited.includes('\r') ? edited.replace(/\r(?=\n)/g, ' ') : edited;
      const freshTree = proseParser.parse(src);
      const trimEnd = (pos: number) => {
        while (pos > 0 && edited.charCodeAt(pos - 1) === 13) pos--;
        return pos;
      };
      const expected = collectDialect(freshTree, (a, b) => edited.slice(a, b), 0, freshTree.length, trimEnd);
      expect(got).toEqual(expected);
    }
  });

  timing('scans a 60 KB annotated scene in ≤ 30 ms', () => {
    const md = scene();
    scanDialect(md);
    const runs: number[] = [];
    for (let i = 0; i < 12; i++) {
      scanDialect('');
      const t0 = performance.now();
      const scan = scanDialect(md);
      runs.push(performance.now() - t0);
      expect(scan.critic.length).toBeGreaterThan(100);
    }
    const best = Math.min(...runs);
    console.log(`scanDialect 60 KB: best ${best.toFixed(1)} ms, runs ${runs.map((r) => r.toFixed(1)).join(' ')}`);
    expect(best).toBeLessThanOrEqual(30);
  });
});
