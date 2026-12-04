import { describe, expect, it } from 'vitest';

import beatsData from '../../../src-tauri/resources/beats.v1.json';
import { messages } from '../i18n';
import { LOCALE_CODES } from '../i18n/locales';
import { TEMPLATES } from './beats';

const BEAT_ID = /^[a-z0-9][a-z0-9-]{0,39}$/;
const langs = messages as Record<string, Record<string, string>>;

describe('beats.v1.json', () => {
  it('is version 1 with the four built-in templates, in the select’s order', () => {
    expect(beatsData.v).toBe(1);
    expect(beatsData.templates.map((t) => t.id)).toEqual(TEMPLATES.filter((t) => t !== 'custom'));
  });

  for (const tpl of beatsData.templates) {
    it(`${tpl.id}: ids keep the beat-id rule, no repeats, 0 ≤ at ≤ end ≤ 100`, () => {
      expect(tpl.beats.length).toBeGreaterThan(0);
      const seen = new Set<string>();
      for (const b of tpl.beats as { id: string; at: number; end?: number }[]) {
        expect(b.id, `${tpl.id}.${b.id}`).toMatch(BEAT_ID);
        expect(seen.has(b.id), `${tpl.id}.${b.id} twice`).toBe(false);
        seen.add(b.id);
        expect(b.at, `${tpl.id}.${b.id} at`).toBeGreaterThanOrEqual(0);
        expect(b.at, `${tpl.id}.${b.id} at`).toBeLessThanOrEqual(100);
        if (b.end !== undefined) {
          expect(b.end, `${tpl.id}.${b.id} end`).toBeGreaterThanOrEqual(b.at);
          expect(b.end, `${tpl.id}.${b.id} end`).toBeLessThanOrEqual(100);
        }
        expect(Object.keys(b).every((k) => ['id', 'at', 'end'].includes(k)), `${tpl.id}.${b.id} keys`).toBe(true);
      }
    });
  }

  for (const lang of LOCALE_CODES) {
    it(`every template and beat has its name in ${lang}.json`, () => {
      const missing: string[] = [];
      for (const tpl of TEMPLATES) if (!langs[lang][`plot.template.${tpl}`]?.trim()) missing.push(`plot.template.${tpl}`);
      for (const tpl of beatsData.templates)
        for (const b of tpl.beats) {
          const key = `beat.${tpl.id}.${b.id}`;
          if (!langs[lang][key]?.trim()) missing.push(key);
        }
      expect(missing).toEqual([]);
    });
  }
});
