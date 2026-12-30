import { t } from '../i18n';
import {
  ipc,
  KalemError,
  type ProjectInfo,
  type SeriesBookOverview,
  type SeriesCodexDetail,
  type SeriesCodexSnapshot,
  type SeriesCreateBookRequest,
  type SeriesCreateBookResult,
  type SeriesMutationResult,
  type SeriesOverview,
  type SeriesPullRequest,
  type SeriesPullResult,
  type SeriesRelocateResult,
  type SeriesReorderEntry,
  type SeriesSummary,
  type SeriesTimelineSnapshot,
} from '../ipc';
import { codex } from '../stores/codex.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { series } from '../stores/series.svelte';
import { formatNumber } from '../stores/stats.svelte';

type MsgKey = Parameters<typeof t>[0];

const SERIES_ERR_MAP: readonly [string, MsgKey][] = [
  ['duplicate_project_id', 'series.err.duplicateProjectId'],
  ['sync_bound_regenerate_refused', 'series.err.syncBoundRegenerate'],
  ['book_already_in_series', 'series.err.alreadyInAnotherSeries'],
  ['book_already_linked', 'series.err.alreadyLinked'],
  ['series_limit_reached', 'series.err.seriesLimit'],
  ['series_books_limit_reached', 'series.err.booksLimit'],
  ['series_registry_version', 'series.err.registryVersion'],
  ['series_registry_invalid', 'series.err.registryInvalid'],
  ['series registry could not be read', 'series.err.registryInvalid'],
  ['invalid book number', 'series.err.invalidBookNumber'],
  ['cannot_nest_book_inside_project', 'series.err.nestedBook'],
  ['duplicate_source_codex_id', 'series.err.duplicateSourceCodex'],
  ['rescan_incomplete', 'series.err.rescanIncomplete'],
  ['portrait_import_failed', 'series.pullPortraitSkipped'],
  ['portrait_read_failed', 'series.pullPortraitSkipped'],
  ['entry_changed', 'series.pullConflict'],
  ['config_changed', 'series.pullConflict'],
  ['project_changed', 'series.pullConflict'],
];

export function formatSeriesBookStatus(status: SeriesBookOverview['status']): string {
  return t(
    status === 'id_mismatch'
      ? 'series.statusIdMismatch'
      : status === 'unreadable'
        ? 'series.statusUnreadable'
        : 'series.statusMissing',
  );
}

export function formatSeriesBookMetrics(book: SeriesBookOverview): string {
  if (book.target && book.target > 0) {
    const isChars = book.target_unit === 'chars';
    return t(isChars ? 'series.bookTargetChars' : 'series.bookTargetWords', {
      n: formatNumber(isChars ? book.chars : book.words),
      target: formatNumber(book.target),
    });
  }
  return t('series.bookWords', { n: formatNumber(book.words) });
}

export function normalizeBookPath(p: string | null | undefined): string {
  if (!p) return '';
  let out = p.trim();
  if (out.startsWith('\\\\?\\UNC\\')) out = `\\\\${out.slice(8)}`;
  else if (out.startsWith('\\\\?\\')) out = out.slice(4);
  out = out.replace(/[\\/]+$/, '');
  if (/^[A-Za-z]:/.test(out)) {
    out = out[0].toLowerCase() + out.slice(1).replace(/\//g, '\\');
  }
  return out;
}

export function mapSeriesError(err: unknown): string {
  const msg = err instanceof KalemError ? err.message : err instanceof Error ? err.message : String(err);
  for (const [needle, key] of SERIES_ERR_MAP) {
    if (msg.includes(needle)) return t(key);
  }
  if (err instanceof KalemError) {
    if (err.kind === 'not_a_project') return t('toast.err.notProject');
    if (err.kind === 'already_exists') return t('toast.err.alreadyExists');
    if (err.kind === 'not_found') return t('toast.err.notFound');
    if (err.kind === 'busy') return t('toast.err.busy');
  }
  return t('series.err.generic');
}

export async function fetchSeriesOverview(seriesId: string): Promise<SeriesOverview> {
  return await ipc.seriesOverview(seriesId);
}

export async function fetchSeriesCodex(seriesId: string): Promise<SeriesCodexSnapshot> {
  return await ipc.seriesCodex(seriesId);
}

export async function fetchSeriesCodexPair(
  seriesId: string,
  src: { project_id: string; entry_id: string },
  openEntry: { project_id: string; entry_id: string } | null,
): Promise<{ flushed: false } | { flushed: true; sourceDetail: SeriesCodexDetail; openDetail: SeriesCodexDetail | null }> {
  const flushed = await editorSession.flushAll({ force: true });
  if (!flushed) return { flushed: false };
  const [sourceDetail, openDetail] = await Promise.all([
    ipc.seriesCodexRead(seriesId, src.project_id, src.entry_id),
    openEntry ? ipc.seriesCodexRead(seriesId, openEntry.project_id, openEntry.entry_id) : Promise.resolve(null),
  ]);
  return { flushed: true, sourceDetail, openDetail };
}

export async function fetchSeriesTimeline(seriesId: string): Promise<SeriesTimelineSnapshot> {
  return await ipc.seriesTimeline(seriesId);
}

export async function pullSeriesCodexEntry(
  req: SeriesPullRequest,
): Promise<{ flushed: false } | { flushed: true; result: SeriesPullResult }> {
  const flushed = await editorSession.flushAll({ force: true });
  if (!flushed) return { flushed: false };
  const session = project.session;
  const result = await editorSession.rewriting(async () => {
    const res = await ipc.seriesPullCodexEntry(req);
    if (project.session !== session) return res;
    if (res.project) project.info = res.project;
    if (res.doc_change) await editorSession.applyChanges([res.doc_change]);
    await codex.load();
    return res;
  });
  return { flushed: true, result };
}

export async function createSeriesRecord(
  title: string,
  includeOpenBook = false,
  bookNumber: string | null = null,
): Promise<SeriesMutationResult> {
  const session = project.session;
  const instance = project.openContext?.instance ?? null;
  const created = await ipc.seriesCreate(instance, title, includeOpenBook, bookNumber);
  if (created.project && project.session === session) project.info = created.project;
  await series.refreshList();
  return created;
}

export async function renameSeriesRecord(seriesId: string, title: string): Promise<SeriesMutationResult> {
  const session = project.session;
  const instance = project.openContext?.instance ?? null;
  const res = await ipc.seriesRename(instance, seriesId, title);
  if (res.project && project.session === session) project.info = res.project;
  await series.refreshList();
  return res;
}

export async function deleteSeriesRecord(seriesId: string): Promise<void> {
  await ipc.seriesDelete(seriesId);
  await series.refreshList();
}

export async function linkSeriesBook(
  seriesId: string,
  bookPath: string,
  bookNumber: string | null,
): Promise<SeriesMutationResult> {
  const session = project.session;
  const instance = project.openContext?.instance ?? null;
  const res = await ipc.seriesLinkBook(instance, seriesId, bookPath, bookNumber);
  if (res.project && project.session === session) project.info = res.project;
  await series.refreshList();
  return res;
}

export async function unlinkSeriesBook(seriesId: string, projectId: string): Promise<SeriesSummary> {
  const res = await ipc.seriesUnlinkBook(seriesId, projectId);
  await series.refreshList();
  return res;
}

export async function reorderSeriesBooks(
  seriesId: string,
  orderedBooks: SeriesReorderEntry[],
): Promise<SeriesMutationResult> {
  const session = project.session;
  const instance = project.openContext?.instance ?? null;
  const res = await ipc.seriesReorderBooks(instance, seriesId, orderedBooks);
  if (res.project && project.session === session) project.info = res.project;
  await series.refreshList();
  return res;
}

export async function relocateSeriesBook(
  seriesId: string,
  projectId: string,
  newPath: string,
  acceptNewId = false,
): Promise<SeriesRelocateResult> {
  const res = await ipc.seriesRelocateBook(seriesId, projectId, newPath, acceptNewId);
  if (res.kind === 'relocated') {
    await series.refreshList();
  }
  return res;
}

export async function syncOpenSeriesMeta(seriesId: string): Promise<ProjectInfo | null> {
  const session = project.session;
  const instance = project.openContext?.instance;
  if (!instance) return null;
  const info = await ipc.seriesSyncOpenBookMeta(instance, seriesId);
  if (project.session === session) project.info = info;
  await series.refreshList();
  return info;
}

export async function createSeriesBook(req: SeriesCreateBookRequest): Promise<SeriesCreateBookResult> {
  const res = await ipc.seriesCreateBook(req);
  await series.refreshList();
  await project.loadRecent();
  return res;
}

export async function regenerateOpenProjectId(): Promise<ProjectInfo | null> {
  const session = project.session;
  const instance = project.openContext?.instance;
  if (!instance) return null;
  const info = await ipc.projectRegenerateId(instance);
  if (project.session === session) project.info = info;
  await series.refreshList();
  return info;
}
