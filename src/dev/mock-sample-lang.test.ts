import { describe, expect, it } from 'vitest';

import { MockBackend, SAMPLE_TITLE, type MockConfig } from './mock-backend';
import { SAMPLE_LANGS, translate, type SampleLang } from './mock-sample-lang';
import { SAMPLE_LANG } from './mock-sample-lang.data';

function strings(b: MockBackend): Set<string> {
  const out = new Set<string>();
  const seen = new WeakSet<object>();
  const walk = (v: unknown): void => {
    if (typeof v === 'string') return void out.add(v);
    if (!v || typeof v !== 'object' || seen.has(v)) return;
    seen.add(v);
    if (v instanceof Map) for (const x of v.values()) walk(x);
    else if (Array.isArray(v)) v.forEach(walk);
    else Object.values(v).forEach(walk);
  };
  for (const p of (b as unknown as { projects: Map<string, unknown> }).projects.values()) walk(p);
  return out;
}

const SEEDS = ['sample', 'mockup', 'revised', 'plot'] as const;
const make = (seed: (typeof SEEDS)[number], sampleLang?: SampleLang) =>
  new MockBackend(() => {}, { seed, tzOffsetMin: 420, ...(sampleLang ? { sampleLang } : {}) } as MockConfig);

describe('the one-language sample', () => {
  it('the default sample is untouched (the mixed title, the Indonesian scene)', () => {
    const all = strings(make('sample'));
    expect(all).toContain(SAMPLE_TITLE);
    expect(all).toContain('Toko Alat Tulis Kisaragi');
  });

  for (const lang of SAMPLE_LANGS) {
    it(`${lang}: no sample string is left that the table translates differently`, () => {
      for (const seed of SEEDS) {
        const left = [...strings(make(seed, lang))].filter((s) => SAMPLE_LANG[s] && SAMPLE_LANG[s][lang] !== s);
        expect(left.map((s) => s.slice(0, 40)), `${seed}`).toEqual([]);
      }
    });
  }

  it('the titles the site shows', () => {
    expect(translate(SAMPLE_TITLE, 'en')).toBe('The Lantern Ferry');
    expect(translate(SAMPLE_TITLE, 'id')).toBe('Kapal Lentera');
    expect(translate('Bab 2: Surat Garam', 'en')).toBe('Chapter 2: Letters by Sea');
    expect(translate('research/Shiomi map.png', 'id')).toBe('research/Peta Shiomi.png');
  });
});
