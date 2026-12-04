import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import type { GeneratedName, NamesInfo } from '../ipc';
import { TestBackend } from '../test/mock-adapter';
import { FILTER_MS, familyCultures, names, rerollFilter, type NameRow } from './names.svelte';
import { project } from './project.svelte';
import { DEFAULT_NAMES_FILTER, settings } from './settings.svelte';
import { ui } from './ui.svelte';

const SATO: GeneratedName = {
  display: 'Satō Yūki',
  culture: 'ja',
  order: 'family-given',
  gender: 'u',
  parts: [
    { kind: 'family', text: 'Satō', native: '佐藤', culture: 'ja' },
    { kind: 'given', text: 'Yūki', native: '悠希', culture: 'ja' },
  ],
};
const BUDI: GeneratedName = { display: 'Budi', culture: 'jv', order: 'single', gender: 'm', parts: [{ kind: 'single', text: 'Budi', native: null, culture: 'jv' }] };

const INFO: NamesInfo = {
  version: 1,
  cultures: [
    { code: 'id', name: 'Indonesian', order: 'given-family', families: 1, given: 100, family: 60, single: 0, macrons: false },
    { code: 'ja', name: 'Japanese', order: 'family-given', families: 1, given: 100, family: 60, single: 0, macrons: true },
    { code: 'jv', name: 'Javanese', order: 'single', families: 0, given: 0, family: 0, single: 60, macrons: false },
  ],
  sources: [],
};

let backend: TestBackend;
beforeEach(async () => {
  backend = new TestBackend();
  backend.install();
  await project.open('/home/me/lantern');
  settings.namesFilter = { ...DEFAULT_NAMES_FILTER };
  names.info = null;
  names.reset();
  ui.reset();
});

afterEach(() => {
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('names store', () => {
  it('open: the dataset once, the shortlist, and a first list of 20', async () => {
    await backend.call('names_shortlist_set', { names: [SATO] });
    backend.calls = [];
    await names.open();
    expect(names.info?.cultures).toHaveLength(9);
    expect(names.shortlist.map((n) => n.display)).toEqual(['Satō Yūki']);
    expect(names.rows).toHaveLength(20);
    expect(names.rows.map((r) => r.key)).toEqual(Array.from({ length: 20 }, (_, i) => i + 1));
    expect(names.rows[0].name).toEqual({
      display: 'Elizabeth Perry',
      culture: 'en',
      order: 'given-family',
      gender: 'f',
      parts: [
        { kind: 'given', text: 'Elizabeth', native: null, culture: 'en' },
        { kind: 'family', text: 'Perry', native: null, culture: 'en' },
      ],
    });
    const gen = backend.calls.find((c) => c.cmd === 'names_generate')!.args.filter;
    expect(gen).toEqual({ cultures: [], gender: 'any', commonness: 'any', count: 20, mix: false, seed: null, fixed: null });
    backend.calls = [];
    await names.open();
    expect(backend.calls.map((c) => c.cmd).filter((c) => !c.startsWith('plugin:'))).toEqual(['names_shortlist']);
  });

  it('mix only goes out with two cultures that have family names', () => {
    names.info = INFO;
    settings.namesFilter = { cultures: ['ja', 'jv'], gender: 'any', commonness: 'any', mix: true };
    expect(names.nameFilter().mix).toBe(false);
    settings.namesFilter = { cultures: ['ja', 'id'], gender: 'any', commonness: 'any', mix: true };
    expect(names.nameFilter().mix).toBe(true);
    expect(familyCultures(INFO, [])).toEqual(['id', 'ja']);
  });

  it('toggles a culture (kept sorted) and persists the filter', () => {
    names.toggleCulture('ja');
    names.toggleCulture('id');
    expect(settings.namesFilter.cultures).toEqual(['id', 'ja']);
    names.toggleCulture('ja');
    expect(settings.namesFilter.cultures).toEqual(['id']);
  });

  it('review fix: a filter change brings a new list, once, after the last change', async () => {
    vi.useFakeTimers();
    try {
      backend.calls = [];
      names.toggleCulture('ja');
      names.setFilter({ gender: 'f' });
      expect(backend.calls.filter((c) => c.cmd === 'names_generate')).toHaveLength(0);
      await vi.advanceTimersByTimeAsync(FILTER_MS);
      const gen = backend.calls.filter((c) => c.cmd === 'names_generate');
      expect(gen).toHaveLength(1);
      expect(gen[0].args.filter).toMatchObject({ cultures: ['ja'], gender: 'f', count: 20 });
      expect(names.rows).toHaveLength(20);
      expect(names.rows[0].name).toEqual({
        display: 'Andō Naomi',
        culture: 'ja',
        order: 'family-given',
        gender: 'f',
        parts: [
          { kind: 'family', text: 'Andō', native: '安藤', culture: 'ja' },
          { kind: 'given', text: 'Naomi', native: 'なおみ', culture: 'ja' },
        ],
      });
    } finally {
      vi.useRealTimers();
    }
  });

  it('a reroll keeps the locked part and the row (count 1, its own culture)', async () => {
    await names.open();
    const row = names.rows[0];
    names.toggleLock(row.key, 0);
    backend.calls = [];
    await names.reroll(row.key);
    const f = backend.calls.find((c) => c.cmd === 'names_generate')!.args.filter as ReturnType<typeof rerollFilter>;
    expect(f).toMatchObject({ cultures: ['en'], count: 1, mix: false, fixed: { given: row.name.parts[0], family: null } });
    expect(names.rows[0]).toMatchObject({ key: row.key, locked: [0] });
    expect(names.rows[0].name.display).toBe('Elizabeth Ramos');
    expect(names.rows).toHaveLength(20);
  });

  it('rerollFilter: a mixed name keeps mixing; nothing locked fixes nothing', () => {
    const mixed: NameRow = { key: 1, locked: [], name: { ...SATO, culture: 'id+ja' } };
    expect(rerollFilter(mixed, DEFAULT_NAMES_FILTER)).toMatchObject({ cultures: ['id', 'ja'], mix: true, fixed: null });
  });

  it('star and un-star are one toggle each, in order; a failure shows the file as it is', async () => {
    await names.toggleStar(SATO);
    await names.toggleStar(BUDI);
    expect(names.shortlist.map((n) => n.display)).toEqual(['Satō Yūki', 'Budi']);
    expect(backend.calls.filter((c) => c.cmd === 'names_shortlist_toggle').map((c) => [c.args.name, c.args.on])).toEqual([
      [SATO, true],
      [BUDI, true],
    ]);
    await names.toggleStar(SATO);
    expect(names.shortlist.map((n) => n.display)).toEqual(['Budi']);
    backend.m4Fail.set('names_shortlist_toggle', { kind: 'busy', message: 'locked' });
    await names.removeStar('Budi');
    expect(names.shortlist.map((n) => n.display)).toEqual(['Budi']);
    expect(ui.toasts.at(-1)?.kind).toBe('error');
  });

  it('review fix: a star synced from another device stays (the reply is the file, not our list)', async () => {
    await names.open();
    await backend.call('names_shortlist_set', { names: [BUDI] });
    await names.toggleStar(SATO);
    expect(names.shortlist.map((n) => n.display)).toEqual(['Budi', 'Satō Yūki']);
  });
});
