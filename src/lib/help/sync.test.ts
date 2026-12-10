import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

import { LOCALE_CODES } from '../i18n/locales';
import syncEntriesJson from './entries-sync.json';
import entriesJson from './entries.json';
import { searchHelp, TOPIC_NAMES, type HelpEntry } from './index';
import { mergeSyncEntries, type SyncHelp } from './sync';

const base = entriesJson as HelpEntry[];
const { entries: syncEntries, topic } = syncEntriesJson as SyncHelp;

const text = (slug: string, topic = 1): HelpEntry => ({
  slug,
  topic,
  en: { q: `${slug}?`, a: 'yes.', where: 'here', keys: '' },
  id: { q: `${slug}?`, a: 'ya.', where: 'sini', keys: '' },
});

describe('mergeSyncEntries', () => {
  it('with no Sync entries is the base list itself', () => {
    expect(mergeSyncEntries(base, [])).toBe(base);
  });

  it('an override replaces its base entry in place (D4.1)', () => {
    const changed: HelpEntry = { ...text('do-i-need-to-save', 7), show: undefined };
    const merged = mergeSyncEntries(base, [changed]);
    expect(merged).toHaveLength(base.length);
    expect(merged.map((e) => e.slug)).toEqual(base.map((e) => e.slug));
    expect(merged.find((e) => e.slug === 'do-i-need-to-save')).toBe(changed);
    expect(base.find((e) => e.slug === 'do-i-need-to-save')).not.toBe(changed);
  });

  it('new entries join at the end, in file order', () => {
    const added = [text('what-is-sync', 13), text('sync-status', 13)];
    const merged = mergeSyncEntries(base, added);
    expect(merged).toHaveLength(base.length + 2);
    expect(merged.slice(0, base.length)).toEqual(base);
    expect(merged.slice(-2)).toEqual(added);
  });
});

describe('the default build holds no Sync Help (D4.2)', () => {
  it('no sync- slug or show, no topic 13', () => {
    expect(base).toHaveLength(37);
    expect(base.some((e) => e.topic === 12 && e.show === 'conflicts')).toBe(true);
    for (const e of base) {
      expect(e.slug.startsWith('sync-'), e.slug).toBe(false);
      expect(e.show?.startsWith('sync-') ?? false, e.slug).toBe(false);
      expect(e.topic, e.slug).toBeLessThanOrEqual(12);
    }
  });

  it('twelve topics', () => {
    for (const lang of LOCALE_CODES) expect(TOPIC_NAMES[lang]).toHaveLength(12);
  });
});

describe('the Sync Help and guide data', () => {
  const readGuide = (lang: string, file: string) =>
    readFileSync(resolve(__dirname, `../../../src-tauri/resources/guide/${lang}/${file}.md`), 'utf8');

  it('adds fourteen entries, including both destinations, and replaces three in place', () => {
    const merged = mergeSyncEntries(base, syncEntries);
    expect(merged).toHaveLength(51);
    expect(new Set(merged.map((e) => e.slug)).size).toBe(51);
    expect(merged.slice(0, base.length).map((e) => e.slug)).toEqual(base.map((e) => e.slug));
    expect(syncEntries.filter((e) => e.topic !== 13).map((e) => e.slug)).toEqual([
      'do-i-need-to-save', 'edit-at-same-time', 'open-drive-project',
    ]);
    expect(merged.slice(base.length).map(({ slug, topic, show }) => [slug, topic, show])).toEqual([
      ['what-is-sync', 13, undefined],
      ['sync-sign-up', 13, 'sync-settings'],
      ['sync-recovery-kit', 13, 'sync-settings'],
      ['sync-status', 13, 'sync-state'],
      ['sync-stop', 13, 'sync-settings'],
      ['sync-first-choice', 13, 'sync-settings'],
      ['sync-many-deletions', 13, 'sync-settings'],
      ['sync-different-book', 13, 'sync-settings'],
      ['sync-keychain', 13, 'sync-settings'],
      ['sync-history', 13, 'sync-settings'],
      ['sync-storage', 13, 'sync-settings'],
      ['sync-history-paused', 13, 'sync-settings'],
      ['sync-book-paused', 13, 'sync-state'],
      ['sync-heavy-use', 13, 'sync-settings'],
    ]);
    for (const entry of syncEntries) {
      expect(merged.find((e) => e.slug === entry.slug)).toBe(entry);
      for (const lang of LOCALE_CODES) {
        expect(entry[lang].q.trim(), `${entry.slug} ${lang}`).toBeTruthy();
        expect(entry[lang].a.trim(), `${entry.slug} ${lang}`).toBeTruthy();
        expect(entry[lang].where.trim(), `${entry.slug} ${lang}`).toBeTruthy();
      }
    }
  });

  for (const lang of LOCALE_CODES) {
    it(`uses scene 13's title and searches by topic in ${lang}`, () => {
      const [title, ...paragraphs] = readGuide(lang, '13-sync').trimEnd().split('\n\n');
      expect(topic[lang]).toBe('Sync');
      expect(title).toBe(`# ${topic[lang]}`);
      expect(paragraphs).toHaveLength(9);
      const merged = mergeSyncEntries(base, syncEntries);
      const nameOnly = 'syncguidetopic';
      expect(searchHelp(merged, nameOnly, lang, [...TOPIC_NAMES[lang], nameOnly])).toEqual(merged.slice(base.length));
    });

    it(`finds the four new answers in ${lang} only when Sync Help is loaded`, () => {
      const merged = mergeSyncEntries(base, syncEntries);
      for (const slug of ['sync-history', 'sync-storage', 'sync-history-paused', 'sync-book-paused']) {
        const entry = syncEntries.find((entry) => entry.slug === slug)!;
        expect(searchHelp(merged, entry[lang].q, lang).map((hit) => hit.slug)).toContain(slug);
        expect(searchHelp(base, entry[lang].q, lang).map((hit) => hit.slug)).not.toContain(slug);
      }
    });
  }

  for (const [lang, start, oldLength, newLength, digest, l4Digest] of [
    ['en', 77, 53, 65, '4f160c45855830b6b3e0d55b99b73ecf98c1d54a561bfe291f05080c00a9cf5f', 'f1f6b1bd9f3660f2f8f0aaa9941daced784c23fa7a6f323aa5108442f6ac77e5'],
    ['id', 94, 92, 101, '92d327eb09cb6d279ca9c045e85973862cc82940faf735b80326ec250e328995', '471baac2ea021825ddba6ca6406fc31a4f9566ed7ed914b12567f915dedec171'],
  ] as const) {
    it(`keeps both base scenes with just the approved Sync additions in ${lang}`, () => {
      const history = readGuide(lang, '07-history.sync').split('\n\n');
      const [onlineHistory] = history.splice(5, 1);
      const [historyAddition] = history.splice(4, 1);
      expect(history.join('\n\n')).toBe(readGuide(lang, '07-history'));

      const files = readGuide(lang, '12-your-files.sync').split('\n\n');
      const base = readGuide(lang, '12-your-files');
      const localHistory = files[5];
      files[5] = base.split('\n\n')[4];
      const [filesAddition] = files.splice(3, 1);
      const oldClause = base.split('\n\n')[3].slice(start, start + oldLength);
      const newClause = files[3].slice(start, start + newLength);
      files[3] = files[3].slice(0, start) + oldClause + files[3].slice(start + newLength);
      expect(files.join('\n\n')).toBe(base);

      const changes = [historyAddition, filesAddition, newClause].join('\n\n');
      expect(createHash('sha256').update(changes).digest('hex')).toBe(digest);
      const sync = readGuide(lang, '13-sync').split('\n\n');
      const l4Changes = [onlineHistory, localHistory, sync[5]].join('\n\n');
      expect(createHash('sha256').update(l4Changes).digest('hex')).toBe(l4Digest);
    });
  }

  it('keeps the English serial commas and appends the new status paragraph', () => {
    expect(syncEntries.find((entry) => entry.slug === 'sync-history')?.en.a).toContain('drafts, file names, and version titles');
    expect(syncEntries.find((entry) => entry.slug === 'sync-history-paused')?.en.a).toContain('storage, item, or daily upload limit');
    const status = syncEntries.find((entry) => entry.slug === 'sync-status')!;
    expect(status.en.a).toContain('your writing still syncs as usual and the reason appears in Settings › Sync');
    expect(status.id.a).toContain('tulisanmu tetap tersinkron seperti biasa dan alasannya muncul di Pengaturan › Sync');
  });
});
