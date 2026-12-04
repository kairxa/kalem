import { describe, expect, it } from 'vitest';

import type { DocRead } from '../lib/ipc/types/DocRead';
import type { Mention } from '../lib/ipc/types/Mention';
import { MockBackend, MOCKUP_KEYWORDS, MOCKUP_META, MOCKUP_SCENE, MOCKUP_SYNOPSIS, SAMPLE_ROOT, type SeedName } from './mock-backend';
import { MOCKUP_BODY } from './mock-mockup-prose';
import { MOCK_RESOURCES } from './mock-resources';
import mockupHtml from '../../design-demos/3-designer.html?raw';

const TZ = 7 * 60;

async function open(seed: SeedName) {
  const b = new MockBackend(() => {}, { seed, tzOffsetMin: TZ }, { resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  await call('project_open', { path: SAMPLE_ROOT });
  return { b, call };
}

function mockupParagraphs(): string[] {
  const art = mockupHtml.match(/<article class="prose"[^>]*>([\s\S]*?)<\/article>/)![1];
  return [...art.matchAll(/<p>([\s\S]*?)<\/p>/g)].map((m) =>
    m[1].replace(/<sup[^>]*>[\s\S]*?<\/sup>/g, '').replace(/<[^>]+>/g, '').trim(),
  );
}

describe('mock seed mockup (P1.5-margin)', () => {
  it('the scene body is the mockup prose: nine plain Markdown paragraphs, curly quotes kept', async () => {
    const { b, call } = await open('mockup');
    const r = await call<DocRead>('doc_read', { id: b.findId(MOCKUP_SCENE) });
    const paras = mockupParagraphs();
    expect(paras).toHaveLength(9);
    expect(r.body).toBe(MOCKUP_BODY);
    expect(r.body).toBe(`${paras.join('\n\n')}\n`);
    expect(r.body).toMatch(/[“”’]/);
    expect(r.body).not.toMatch(/[<>]|\[\^|\{[-+~>=]{2}|\{>>/);
  });

  it('synopsis, POV, When, Where and keywords as in the mockup', async () => {
    const { b, call } = await open('mockup');
    const { meta } = await call<DocRead>('doc_read', { id: b.findId(MOCKUP_SCENE) });
    expect(meta.synopsis).toBe(MOCKUP_SYNOPSIS);
    expect(meta.keywords).toEqual(MOCKUP_KEYWORDS);
    expect(meta.meta).toEqual(MOCKUP_META);
    expect(MOCKUP_META).toEqual({ pov: 'Mara', story_date: '1989-08-14', location: 'Shiomi Harbour' });
  });

  it('every other file is byte-identical to the sample seed', async () => {
    const sample = (await open('sample')).b.disk();
    const mockup = (await open('mockup')).b.disk();
    expect(Object.keys(mockup).sort()).toEqual(Object.keys(sample).sort());
    const changed = Object.keys(mockup).filter((k) => mockup[k] !== sample[k]);
    expect(changed).toHaveLength(1);
    expect(changed[0]).toMatch(/Lanterns on the Water\.md$/);
  });

  it('the sample Codex marks the scene on several lines, and nothing is pending in history', async () => {
    const { b, call } = await open('mockup');
    const doc = b.findId(MOCKUP_SCENE);
    const count = async (entryId: string) => (await call<Mention[]>('mentions', { entryId })).find((m) => m.doc === doc)?.count ?? 0;
    expect(await count('kaiasano')).toBeGreaterThanOrEqual(2);
    expect(await count('maraksrg')).toBeGreaterThanOrEqual(2);
    expect(await count('tokiofry')).toBe(2);
    const lines = MOCKUP_BODY.split('\n').filter((l) => /\b(Kai|Mara|Sumi|Tokio|Shiomi)\b/.test(l));
    expect(lines.length).toBeGreaterThanOrEqual(5);
    expect(await call<{ pending: boolean }>('history_status')).toMatchObject({ pending: false });
  });
});
