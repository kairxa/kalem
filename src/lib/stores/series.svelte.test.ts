import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../test/mock-adapter';
import { KalemError } from '../ipc';
import {
  createSeriesBook,
  createSeriesRecord,
  deleteSeriesRecord,
  fetchSeriesCodex,
  fetchSeriesCodexPair,
  fetchSeriesOverview,
  fetchSeriesTimeline,
  linkSeriesBook,
  mapSeriesError,
  normalizeBookPath,
  pullSeriesCodexEntry,
  renameSeriesRecord,
  unlinkSeriesBook,
} from '../series/seriesData';
import { codex } from './codex.svelte';
import { deskDock } from './deskDock.svelte';
import { project } from './project.svelte';
import { series } from './series.svelte';
import { ui } from './ui.svelte';

describe('series store and lazy data operations', () => {
  beforeEach(async () => {
    new TestBackend().install();
    await project.open('/home/me/lantern');
    await series.refreshList();
  });

  afterEach(async () => {
    await project.close();
    clearMocks();
  });

  it('creates, links, renames, scans, pulls entries, creates a sibling book, and cleans up', async () => {
    const createdEntry = await codex.create('character', 'Mara', [], null);
    expect(createdEntry).toBeTruthy();

    const created = await createSeriesRecord('Harbour Cycle', true, '1');
    expect(created.series.title).toBe('Harbour Cycle');
    expect(series.currentSeries?.id).toBe(created.series.id);

    const book2 = await createSeriesBook({
      series_id: created.series.id,
      dest_path: '/home/me/harbour-2',
      title: 'High Tide',
      book_number: '2',
      lang: 'en',
      seed_codex: false,
      seed_calendar: false,
    });
    expect(book2.registered).toBe(true);
    expect(series.siblingBooks.length).toBe(1);

    await project.open('/home/me/harbour-2');
    await series.refreshList();
    expect(series.currentSeries?.id).toBe(created.series.id);

    const ov = await fetchSeriesOverview(created.series.id);
    expect(ov.books.length).toBe(2);
    expect(ov.total_words).toBeGreaterThan(0);

    const sc = await fetchSeriesCodex(created.series.id);
    expect(sc.groups.length).toBeGreaterThan(0);
    const firstGroup = sc.groups[0];
    const srcEntry = firstGroup.entries.find((e) => !e.is_open)!;
    const detailRes = await fetchSeriesCodexPair(
      created.series.id,
      { project_id: srcEntry.project_id, entry_id: srcEntry.entry_id },
      null,
    );
    expect(detailRes.flushed).toBe(true);
    if (!detailRes.flushed) return;

    const pullRes = await pullSeriesCodexEntry({
      series_id: created.series.id,
      expected_instance: project.openContext!.instance,
      source_project_id: srcEntry.project_id,
      source_entry_id: srcEntry.entry_id,
      expected_source_file_hash: detailRes.sourceDetail.file_hash,
      mode: 'copy',
      fields: {
        title: true,
        aliases: true,
        summary: true,
        body: true,
        meta: false,
        family: false,
        name: false,
        link: true,
        portrait: false,
      },
    });
    expect(pullRes.flushed).toBe(true);
    expect(codex.entries.some((e) => e.title === srcEntry.title)).toBe(true);

    const tl = await fetchSeriesTimeline(created.series.id);
    expect(tl.calendars_compatible).toBe(true);

    await renameSeriesRecord(created.series.id, 'Harbour Trilogy');
    expect(series.currentSeries?.title).toBe('Harbour Trilogy');

    ui.codexTab = 'series';
    await unlinkSeriesBook(created.series.id, project.info!.id);
    expect(ui.codexTab).toBe('cast');

    await linkSeriesBook(created.series.id, '/home/me/harbour-2', '2');
    expect(series.currentSeries?.id).toBe(created.series.id);

    await deleteSeriesRecord(created.series.id);
    expect(series.list).toHaveLength(0);
  });

  it('ignores stale project.info mutations after project session changes', async () => {
    const created = await createSeriesRecord('Session Guard', true, '1');
    const origInfo = project.info!;
    const renamePromise = renameSeriesRecord(created.series.id, 'Stale Rename');
    project.session += 1;
    await renamePromise;
    expect(project.info?.series).toBe(origInfo.series);
  });

  it('normalizes Windows extended-length paths, maps common errors, and separates in-desk back from desk modals', () => {
    expect(normalizeBookPath('\\\\?\\C:\\Books\\Lantern\\')).toBe(normalizeBookPath('c:/Books/Lantern'));
    expect(normalizeBookPath('\\\\?\\UNC\\server\\share\\book\\')).toBe('\\\\server\\share\\book');

    expect(mapSeriesError(new KalemError('series_link_book', 'not_a_project', 'not a project'))).toContain('kalem.yaml');
    expect(mapSeriesError(new KalemError('series_create_book', 'already_exists', 'exists'))).toContain('already exists');
    expect(mapSeriesError(new KalemError('series_link_book', 'invalid', 'invalid book number `2a`'))).toContain('1.5');
    expect(mapSeriesError(new KalemError('series_list', 'invalid', 'series registry could not be read: bad json'))).toContain('damaged');

    let open = true;
    const dispose = deskDock.registerInDeskBack(
      'series-codex-detail',
      () => open,
      () => {
        open = false;
        return true;
      },
    );
    expect(deskDock.hasInDeskBack()).toBe(true);
    expect(deskDock.hasDeskModal()).toBe(false);
    expect(deskDock.dismissInDeskBack()).toBe(true);
    expect(open).toBe(false);
    dispose();
  });
});
