import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

import entriesJson from './entries.json';
import { GUIDE_CHAPTERS, searchHelp, TOPIC_NAMES, type HelpEntry } from './index';
import { LOCALE_CODES } from '../i18n/locales';

const root = join(dirname(fileURLToPath(import.meta.url)), '../../..');
const entries = entriesJson as HelpEntry[];
const slugs = (found: HelpEntry[]) => found.map((e) => e.slug);

describe('searchHelp', () => {
  it('an empty query is every entry, in order', () => {
    expect(searchHelp(entries, '', 'en')).toEqual(entries);
    expect(searchHelp(entries, '   ', 'id')).toEqual(entries);
  });

  it('matches words in the question, case-insensitively ("bold" is the formatting topic)', () => {
    expect(slugs(searchHelp(entries, 'bold', 'en'))).toEqual(['import-writing-font', 'make-text-bold', 'make-heading', 'hide-marks']);
    expect(slugs(searchHelp(entries, 'BOLD', 'en'))).toEqual(['import-writing-font', 'make-text-bold', 'make-heading', 'hide-marks']);
  });

  it('matches the answer and the "where" too', () => {
    expect(slugs(searchHelp(entries, 'itself', 'en'))).toEqual(['do-i-need-to-save']);
    expect(slugs(searchHelp(entries, 'chip', 'en'))).toEqual(['track-draft-status']);
  });

  it('ignores punctuation, so the placeholder\'s questions match ("How do I bold text?")', () => {
    expect(slugs(searchHelp(entries, 'How do I bold text?', 'en'))).toEqual(['make-text-bold', 'make-heading']);
    expect(slugs(searchHelp(entries, 'how can I export my book', 'en'))).toEqual(['export-to-word', 'storyboard-chapter-sheet', 'storyboard-comic-pdf']);
  });

  it('ignores the filler words: a query of only those is every entry', () => {
    expect(searchHelp(entries, 'how do i', 'en')).toEqual(entries);
    expect(searchHelp(entries, 'apa', 'id')).toEqual(entries);
    expect(searchHelp(entries, 'Bagaimana cara apa?', 'id')).toEqual(entries);
  });

  it('matches the topic name ("tebal" is the Indonesian formatting topic)', () => {
    expect(slugs(searchHelp(entries, 'tebal', 'id'))).toEqual(['import-writing-font', 'make-text-bold', 'make-heading', 'hide-marks']);
  });

  it('keeps "*" so "**" still finds the marks entry', () => {
    expect(slugs(searchHelp(entries, '**', 'en'))).toEqual(['hide-marks']);
  });

  it('every word must match ("version history" narrows to the history entries)', () => {
    expect(slugs(searchHelp(entries, 'version history', 'en'))).toEqual(['find-version-history', 'get-old-version-back', 'name-version']);
  });

  it('searches the UI language (Indonesian)', () => {
    expect(slugs(searchHelp(entries, 'mengekspor', 'id'))).toEqual(['export-to-word']);
    expect(slugs(searchHelp(entries, 'mengekspor', 'en'))).toEqual([]);
  });

  it('ignores accents (synthetic entries: "café" answers "cafe")', () => {
    const made: HelpEntry[] = [
      { slug: 'cafe', topic: 1, en: { q: 'Where is the café?', a: 'Downstairs.', where: ' foyer ', keys: '' }, id: { q: 'x', a: 'y', where: 'z', keys: '' } },
    ];
    expect(slugs(searchHelp(made, 'cafe', 'en'))).toEqual(['cafe']);
    expect(slugs(searchHelp(made, 'CAFÉ', 'en'))).toEqual(['cafe']);
  });

  it('nonsense matches nothing', () => {
    expect(searchHelp(entries, 'xyzzy-plugh', 'en')).toEqual([]);
  });
});

describe('the bundled entries', () => {
  it('are 42, with unique slugs and topics 1–12', () => {
    expect(entries).toHaveLength(42);
    expect(new Set(entries.map((e) => e.slug)).size).toBe(42);
    for (const e of entries) expect(e.topic).toBeGreaterThanOrEqual(1);
    for (const e of entries) expect(e.topic).toBeLessThanOrEqual(12);
  });

  it('every entry is written in every UI language (the registry, src/lib/i18n/locales.ts)', () => {
    for (const e of entries)
      for (const lang of LOCALE_CODES) {
        const text = (e as unknown as Record<string, { q?: string; a?: string } | undefined>)[lang];
        expect(text?.q?.trim(), `${e.slug} ${lang}`).toBeTruthy();
        expect(text?.a?.trim(), `${e.slug} ${lang}`).toBeTruthy();
      }
  });

  it('topic names are the guide scenes’ `# ` first lines, in order', () => {
    for (const lang of LOCALE_CODES) {
      const files = readdirSync(join(root, `src-tauri/resources/guide/${lang}`))
        .filter((f) => !f.endsWith('.sync.md') && !f.endsWith('.android.md') && !f.startsWith('13-') && !f.startsWith('14-') && !f.startsWith('15-') && !f.startsWith('16-'))
        .sort();
      expect(files).toHaveLength(12);
      expect(files.map((f) => readFileSync(join(root, `src-tauri/resources/guide/${lang}`, f), 'utf8').split('\n')[0].replace(/^# /, ''))).toEqual([
        ...TOPIC_NAMES[lang],
      ]);
      const androidFiles = readdirSync(join(root, `src-tauri/resources/guide/${lang}`))
        .filter((f) => f.endsWith('.android.md'))
        .sort();
      for (const f of androidFiles) {
        const base = f.replace(/\.android\.md$/, '.md');
        const baseHead = readFileSync(join(root, `src-tauri/resources/guide/${lang}`, base), 'utf8').split('\n')[0];
        const androidHead = readFileSync(join(root, `src-tauri/resources/guide/${lang}`, f), 'utf8').split('\n')[0];
        expect(androidHead, `${lang}/${f}`).toBe(baseHead);
      }
    }
  });

  it('chapter names are the Rust guide\'s CHAPTERS_* titles', () => {
    const rs = readFileSync(join(root, 'src-tauri/src/core/guide.rs'), 'utf8');
    for (const lang of LOCALE_CODES) {
      expect(GUIDE_CHAPTERS[lang]).toHaveLength(4);
      for (const chapter of GUIDE_CHAPTERS[lang]) expect(rs).toContain(`"${chapter}"`);
    }
  });
});
