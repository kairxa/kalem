import { describe, expect, it } from 'vitest';

import corpus from '../../src-tauri/tests/fixtures/dialect/corpus.json';
import { scanDialect } from '../lib/editor/dialect/scan';
import type { DocRead } from '../lib/ipc/types/DocRead';
import { ANNOTATED_BODY, ANNOTATED_LONG_TITLE, annotateLong, paragraph } from './mock-annotated';
import { MockBackend, longBody, MOCKUP_SCENE, SAMPLE_ROOT, type SeedName } from './mock-backend';
import { timing } from '../lib/testing/timing';
import { countBody, countableText } from './mock-counts';
import { MOCKUP_BODY } from './mock-mockup-prose';
import { MOCK_RESOURCES } from './mock-resources';

async function open(seed: SeedName) {
  const b = new MockBackend(() => {}, { seed, tzOffsetMin: 420 }, { resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  await call('project_open', { path: SAMPLE_ROOT });
  return { b, call };
}

describe('scanDialect is built (not the groundwork stub)', () => {
  it('does not throw on the empty text and finds nothing', () => {
    expect(scanDialect('')).toEqual({ critic: [], refs: [], defs: [] });
  });

  it('a CRLF text keeps its own offsets (the mock slices with them)', () => {
    const text = 'a\r\n{++b++} c\r\n';
    const [span] = scanDialect(text).critic;
    expect(text.slice(span.from, span.to)).toBe('{++b++}');
  });
});

describe('mock counts read CriticMarkup through scanDialect (smoke on corpus cases)', () => {
  const byName = (name: string) => corpus.cases.find((c) => c.name === name)!.md;

  it('the five forms: insert, highlight and the new side stay; delete, comments and the old side go', () => {
    const md = byName('the five forms');
    expect(countableText(md)).toBe('a b c  e g h i k  m\n');
    expect(countBody(md).words).toBe(9);
  });

  it('an unclosed opener is text and counts', () => {
    const md = byName('an unclosed opener is text and scanning goes on');
    expect(countableText(md)).toBe('{++ open and  and {==y\n');
  });

  it('a closer of another kind never closes: the whole line is text', () => {
    const md = byName('a closer of another kind never closes');
    expect(countBody(md).words).toBe(3);
  });

  it('a span in inline code is text (the old scanner dropped it)', () => {
    expect(countBody('say `{--x--}` now').words).toBe(3);
    expect(countBody('say {--x--} now').words).toBe(2);
  });
});

describe('seed annotated', () => {
  it('differs from the mockup only at the six annotated places', () => {
    const was = MOCKUP_BODY.split('\n\n');
    const now = ANNOTATED_BODY.split('\n\n');
    expect(now.length).toBe(was.length + 1);
    expect(now[8]).toBe(was[8].trimEnd());
    const changed = now.slice(0, 8).map((p, i) => (p !== was[i] ? i + 1 : 0)).filter(Boolean);
    expect(changed).toEqual([2, 6, 7, 8]);
    expect(paragraph(2)).toContain('Paper lanterns, {~~hundreds~>dozens~~} of them,');
    expect(paragraph(2)).toContain('steps in {--loose --}constellations');
    expect(paragraph(6)).toBe('“Tokio says the last ferry stopped running in eighty-nine[^1],” he said.');
    expect(paragraph(7)).toBe('“Tokio says a lot of things{++, most of them wrong++}.”');
    expect(paragraph(8)).toContain('burning {==a colour that was not quite orange==}{>>Decide the colour; echo it in ch. 4?<<} and not quite anything else.');
    expect(ANNOTATED_BODY.endsWith('caught.\n\n[^1]: Check against the 1989 ferry timetable in Research.\n')).toBe(true);
  });

  it('the scene is on the mock disk with those exact bytes', async () => {
    const { b, call } = await open('annotated');
    const doc = await call<DocRead>('doc_read', { id: b.findId(MOCKUP_SCENE)! });
    expect(doc.body).toBe(ANNOTATED_BODY);
  });

  it('scanDialect finds exactly the planted spans and the defined reference', () => {
    const scan = scanDialect(ANNOTATED_BODY);
    expect(scan.critic.map((s) => [s.kind, ANNOTATED_BODY.slice(s.from, s.to)])).toEqual([
      ['substitute', '{~~hundreds~>dozens~~}'],
      ['delete', '{--loose --}'],
      ['insert', '{++, most of them wrong++}'],
      ['highlight', '{==a colour that was not quite orange==}'],
      ['comment', '{>>Decide the colour; echo it in ch. 4?<<}'],
    ]);
    expect(scan.refs.map((r) => [r.label, r.defined])).toEqual([['1', true]]);
    expect(scan.defs.map((d) => d.label)).toEqual(['1']);
  });

  it('counts the accepted text: the mockup plus the insertion, one word swapped, one deleted, no comment', () => {
    const words = (s: string) => countBody(s).words;
    expect(words(ANNOTATED_BODY) - words(MOCKUP_BODY)).toBe(4 + 8 - 1);
  });
});

describe('seed perf-annotated', () => {
  it('perf plus a second 60 KB scene; the perf scene is the perf seed\'s', async () => {
    const { b, call } = await open('perf-annotated');
    const perf = await call<DocRead>('doc_read', { id: b.findId('Long Draft (60 KB)')! });
    expect(perf.body).toBe(longBody());
    const long = await call<DocRead>('doc_read', { id: b.findId(ANNOTATED_LONG_TITLE)! });
    const bytes = new TextEncoder().encode(long.body).length;
    expect(bytes).toBeGreaterThan(60_000);
    expect(bytes).toBeLessThan(75_000);
  });

  it('holds 100 comments, 40 footnotes and 100 suggestions, evenly spaced and deterministic', () => {
    const body = annotateLong(longBody());
    expect(annotateLong(longBody())).toBe(body);
    const scan = scanDialect(body);
    const of = (k: string) => scan.critic.filter((s) => s.kind === k);
    expect(of('comment')).toHaveLength(100);
    expect(of('highlight')).toHaveLength(100);
    expect(of('insert').length + of('delete').length + of('substitute').length).toBe(100);
    expect(of('insert').length).toBeGreaterThan(30);
    expect(of('delete').length).toBeGreaterThan(30);
    expect(of('substitute').length).toBeGreaterThan(30);
    expect(scan.refs).toHaveLength(40);
    expect(scan.refs.every((r) => r.defined)).toBe(true);
    expect(scan.defs).toHaveLength(40);
    const at = of('comment').map((s) => s.from);
    const gaps = at.slice(1).map((v, i) => v - at[i]);
    expect(Math.max(...gaps)).toBeLessThan(3 * (body.length / 100));
  });

  timing('scanDialect of the 60 KB annotated scene is fast', () => {
    const body = annotateLong(longBody());
    scanDialect(body);
    scanDialect('');
    const t = performance.now();
    scanDialect(body);
    const ms = performance.now() - t;
    console.log(`scanDialect of ${body.length} chars: ${ms.toFixed(1)} ms`);
    expect(ms).toBeLessThan(150);
  });
});

describe('M9b: tagged comments in the corpus (the mock side)', () => {
  type Case = { name: string; md: string; critic: [string, string][] };
  const tagged = (corpus.cases as unknown as Case[]).filter((c) => c.md.includes('@ai:'));

  it('the corpus has at least 8 cases with a tagged comment, and the mock scans each as the corpus says', () => {
    expect(tagged.length).toBeGreaterThanOrEqual(8);
    for (const c of tagged) {
      const got = scanDialect(c.md).critic.map((s) => [s.kind, c.md.slice(s.from, s.to)]);
      expect(got, c.name).toEqual(c.critic);
    }
  });

  it('a suggestion followed by a tagged comment is two spans, the comment starting where the suggestion ends', () => {
    const md = 'a {~~b~>c~~}{>>@ai: why<<} d {==q==}{>>@ai: x<<}';
    const s = scanDialect(md).critic;
    expect(s.map((x) => x.kind)).toEqual(['substitute', 'comment', 'highlight', 'comment']);
    expect(s[1].from).toBe(s[0].to);
    for (const c of tagged) {
      for (const x of scanDialect(c.md).critic) if (x.kind === 'substitute' || x.kind === 'insert' || x.kind === 'delete') expect(c.md.slice(x.from, x.to), c.name).not.toContain('@ai:');
    }
  });

  it('the mock counts a tagged text as the same text without the prefix', () => {
    for (const c of [...tagged.map((x) => x.md), 'a {~~b~>c~~}{>>@ai: why<<} d', '{==q==}{>>@ai: x<<} y']) {
      expect(countBody(c), c).toEqual(countBody(c.split('@ai: ').join('').split('@ai:').join('')));
    }
  });

  it('stripSpans handles HTML comments, unclosed comments, and adjacent CriticMarkup cleanly', () => {
    expect(countableText('one <!-- hidden --> two')).toBe('one  two\n');
    expect(countableText('one <!-- unclosed two')).toBe('one <!-- unclosed two\n');
    expect(countableText('one <!-- a -->{--drop--}<!-- b --> two')).toBe('one  two\n');
    expect(countableText('one <!-- a {++in++} --> two')).toBe('one  two\n');
    expect(countableText('plain ascii line\twith\nmultiple words 123!')).toBe('plain ascii line\twith\nmultiple words 123!\n');
    expect(countBody('plain ascii line\twith\nmultiple words 123!')).toEqual({ words: 7, chars: 35 });
  });
});
