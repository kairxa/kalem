import type { CodexEntry } from '../lib/ipc/types/CodexEntry';
import type { CodexKind } from '../lib/ipc/types/CodexKind';
import type { DocChange } from '../lib/ipc/types/DocChange';
import type { ProjectInfo } from '../lib/ipc/types/ProjectInfo';
import type { SeriesBookOverview } from '../lib/ipc/types/SeriesBookOverview';
import type { SeriesBookSummary } from '../lib/ipc/types/SeriesBookSummary';
import type { SeriesCodexBookEntry } from '../lib/ipc/types/SeriesCodexBookEntry';
import type { SeriesCodexDetail } from '../lib/ipc/types/SeriesCodexDetail';
import type { SeriesCodexGroup } from '../lib/ipc/types/SeriesCodexGroup';
import type { SeriesCodexSnapshot } from '../lib/ipc/types/SeriesCodexSnapshot';
import type { SeriesCreateBookRequest } from '../lib/ipc/types/SeriesCreateBookRequest';
import type { SeriesCreateBookResult } from '../lib/ipc/types/SeriesCreateBookResult';
import type { SeriesMutationResult } from '../lib/ipc/types/SeriesMutationResult';
import type { SeriesOverview } from '../lib/ipc/types/SeriesOverview';
import type { SeriesPullRequest } from '../lib/ipc/types/SeriesPullRequest';
import type { SeriesPullResult } from '../lib/ipc/types/SeriesPullResult';
import type { SeriesRecord } from '../lib/ipc/types/SeriesRecord';
import type { SeriesRelocateResult } from '../lib/ipc/types/SeriesRelocateResult';
import type { SeriesReorderEntry } from '../lib/ipc/types/SeriesReorderEntry';
import type { SeriesSummary } from '../lib/ipc/types/SeriesSummary';
import type { SeriesTimelineBookGroup } from '../lib/ipc/types/SeriesTimelineBookGroup';
import type { SeriesTimelineItem } from '../lib/ipc/types/SeriesTimelineItem';
import type { SeriesTimelineSnapshot } from '../lib/ipc/types/SeriesTimelineSnapshot';

export interface MockSeriesProjectLike {
  info: ProjectInfo;
  path: string;
  entries: () => CodexEntry[];
  readBody: (id: string) => string;
  wordsAndChars: () => { words: number; chars: number };
  timelineItems: () => {
    id: string;
    kind: 'scene' | 'event' | 'born' | 'died' | 'date';
    title: string;
    when_display: string;
    when_end_display?: string;
    order_day: number;
    circa: boolean;
    is_memory: boolean;
    notes?: string;
  }[];
  calendarSig: () => { sig: string; name: string };
}

export interface MockSeriesHost {
  records: SeriesRecord[];
  openProjectId: () => string | null;
  openInstance: () => string | null;
  projectByPath: (path: string) => MockSeriesProjectLike | null;
  projectById: (id: string) => MockSeriesProjectLike | null;
  setOpenSeriesMeta: (series: string | null, num: string | null, seriesId: string | null) => ProjectInfo;
  createProject: (path: string, title: string, lang: string | null) => MockSeriesProjectLike;
  copyOrUpdateEntry: (
    source: MockSeriesProjectLike,
    entryId: string,
    req: SeriesPullRequest,
  ) => { entry: CodexEntry; docChange: DocChange | null; kindRegistered: boolean };
  hashText: (s: string) => string;
  throwErr: (kind: 'invalid' | 'conflict' | 'not_found' | 'not_a_project', message: string) => never;
}

function foldName(s: string): string {
  return s
    .normalize('NFD')
    .replace(/\u0304/g, '')
    .normalize('NFC')
    .trim()
    .replace(/\s+/g, ' ')
    .toLowerCase();
}

function genSeriesId(records: readonly SeriesRecord[]): string {
  for (let i = 1; i < 100_000; i++) {
    const id = `ser_${i.toString(16).padStart(8, '0')}`;
    if (!records.some((r) => r.id === id)) return id;
  }
  return `ser_${Date.now().toString(16).slice(-8)}`;
}

function kindLabel(kind: CodexKind, custom?: string | null): string {
  return kind === 'custom' && custom ? custom : kind;
}

function summarizeMockSeries(host: MockSeriesHost, rec: SeriesRecord): SeriesSummary {
  const openId = host.openProjectId();
  const books: SeriesBookSummary[] = rec.books.map((b) => {
    const found = host.projectByPath(b.path);
    const status = !found ? 'missing' : found.info.id !== b.project_id ? 'id_mismatch' : 'available';
    return {
      project_id: b.project_id,
      path: b.path,
      title: found ? found.info.title : b.last_known_title,
      book_number: b.book_number,
      status,
      is_open: status === 'available' && openId === b.project_id,
    };
  });
  return { id: rec.id, title: rec.title, book_count: books.length, books };
}

function entryFileHash(host: MockSeriesHost, p: MockSeriesProjectLike, e: CodexEntry): string {
  return host.hashText(`${e.id}:${e.title}:${e.summary ?? ''}:${p.readBody(e.id)}:${JSON.stringify(e.aliases)}`);
}

function diffFields(a: { e: CodexEntry; body: string }, b: { e: CodexEntry; body: string }): string[] {
  const out: string[] = [];
  if (a.e.title !== b.e.title) out.push('title');
  if (JSON.stringify(a.e.aliases) !== JSON.stringify(b.e.aliases)) out.push('aliases');
  if ((a.e.summary ?? null) !== (b.e.summary ?? null)) out.push('summary');
  if (a.body.trimEnd() !== b.body.trimEnd()) out.push('body');
  if (JSON.stringify(a.e.meta) !== JSON.stringify(b.e.meta)) out.push('meta');
  if (JSON.stringify(a.e.family) !== JSON.stringify(b.e.family)) out.push('family');
  if (JSON.stringify(a.e.name ?? null) !== JSON.stringify(b.e.name ?? null)) out.push('name');
  if (a.e.link !== b.e.link) out.push('link');
  if ((a.e.portrait ?? null) !== (b.e.portrait ?? null)) out.push('portrait');
  return out;
}

export function handleMockSeriesCommand(
  host: MockSeriesHost,
  cmd: string,
  a: Record<string, unknown>,
): unknown {
  const str = (k: string) => String(a[k] ?? '');
  const optStr = (k: string) => (typeof a[k] === 'string' && a[k] ? (a[k] as string) : null);

  switch (cmd) {
    case 'series_list':
      return host.records.map((r) => summarizeMockSeries(host, r));

    case 'series_overview': {
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', `series ${str('seriesId')}`);
      const openId = host.openProjectId();
      let totalWords = 0;
      const books: SeriesBookOverview[] = rec.books.map((b) => {
        const found = host.projectByPath(b.path);
        const status = !found ? 'missing' : found.info.id !== b.project_id ? 'id_mismatch' : 'available';
        const isOpen = status === 'available' && openId === b.project_id;
        const counts = status === 'available' && found ? found.wordsAndChars() : { words: 0, chars: 0 };
        totalWords += counts.words;
        const info = found?.info;
        const metaMismatch =
          isOpen &&
          !!info &&
          (info.series !== rec.title ||
            (info.series_number ?? undefined) !== (b.book_number ?? undefined) ||
            info.series_id !== rec.id);
        return {
          project_id: b.project_id,
          path: b.path,
          title: info ? info.title : b.last_known_title,
          book_number: b.book_number,
          status,
          is_open: isOpen,
          words: counts.words,
          chars: counts.chars,
          target: info?.targets.project ?? undefined,
          target_unit: info?.targets.unit ?? 'words',
          meta_mismatch: metaMismatch,
          file_series: info?.series,
          file_series_number: info?.series_number,
          file_series_id: info?.series_id,
        };
      });
      const res: SeriesOverview = {
        id: rec.id,
        title: rec.title,
        books,
        total_words: totalWords,
        words_truncated: false,
        truncated: false,
      };
      return res;
    }

    case 'series_codex': {
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', `series ${str('seriesId')}`);
      const openId = host.openProjectId();
      const unavailable: SeriesBookSummary[] = [];
      const raw: { book: SeriesBookSummary; proj: MockSeriesProjectLike; e: CodexEntry; body: string }[] = [];
      for (const b of rec.books) {
        const found = host.projectByPath(b.path);
        const status = !found ? 'missing' : found.info.id !== b.project_id ? 'id_mismatch' : 'available';
        const book: SeriesBookSummary = {
          project_id: b.project_id,
          path: b.path,
          title: found ? found.info.title : b.last_known_title,
          book_number: b.book_number,
          status,
          is_open: status === 'available' && openId === b.project_id,
        };
        if (status !== 'available' || !found) {
          unavailable.push(book);
          continue;
        }
        for (const e of found.entries()) {
          raw.push({ book, proj: found, e, body: found.readBody(e.id) });
        }
      }
      const grouped: { match: 'id' | 'name'; list: typeof raw }[] = [];
      const byId = new Map<string, number>();
      for (const item of raw) {
        const idIdx = byId.get(item.e.id);
        if (idIdx !== undefined && !grouped[idIdx].list.some((x) => x.book.project_id === item.book.project_id)) {
          grouped[idIdx].list.push(item);
          continue;
        }
        const folded = foldName(item.e.title);
        const kl = kindLabel(item.e.kind, item.e.custom_kind);
        const nameIdx = grouped.findIndex(
          (g) =>
            !g.list.some((x) => x.book.project_id === item.book.project_id) &&
            kindLabel(g.list[0].e.kind, g.list[0].e.custom_kind) === kl &&
            foldName(g.list[0].e.title) === folded,
        );
        if (nameIdx >= 0) {
          grouped[nameIdx].match = 'name';
          grouped[nameIdx].list.push(item);
        } else {
          byId.set(item.e.id, grouped.length);
          grouped.push({ match: 'id', list: [item] });
        }
      }
      const groups: SeriesCodexGroup[] = grouped.map(({ match, list }) => {
        const primary = list.find((x) => x.book.is_open) ?? list[0];
        const diffs = new Set<string>();
        for (const other of list) {
          if (other === primary) continue;
          for (const f of diffFields(primary, other)) diffs.add(f);
        }
        const entries: SeriesCodexBookEntry[] = list.map((x) => ({
          project_id: x.book.project_id,
          book_title: x.book.title,
          book_number: x.book.book_number,
          is_open: x.book.is_open,
          entry_id: x.e.id,
          title: x.e.title,
          kind: x.e.kind,
          custom_kind: x.e.custom_kind ?? undefined,
          aliases: x.e.aliases,
          summary: x.e.summary ?? undefined,
          tint: x.e.tint ?? undefined,
          portrait: x.e.portrait ?? undefined,
          portrait_focus: x.e.portrait_focus ?? undefined,
          link: x.e.link,
          has_family: x.e.family.length > 0,
          has_name: x.e.name != null,
          file_hash: entryFileHash(host, x.proj, x.e),
        }));
        return {
          key: match === 'id' ? `id:${primary.e.id}` : `name:${kindLabel(primary.e.kind, primary.e.custom_kind)}:${foldName(primary.e.title)}`,
          title: primary.e.title,
          kind: primary.e.kind,
          custom_kind: primary.e.custom_kind ?? undefined,
          tint: primary.e.tint ?? undefined,
          match_kind: match,
          differs: diffs.size > 0,
          differing_fields: [...diffs],
          entries,
        };
      });
      const res: SeriesCodexSnapshot = {
        series_id: rec.id,
        series_title: rec.title,
        groups,
        unavailable_books: unavailable,
        truncated: false,
      };
      return res;
    }

    case 'series_codex_read': {
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', `series ${str('seriesId')}`);
      const link = rec.books.find((b) => b.project_id === str('projectId'));
      if (!link) host.throwErr('not_found', 'book');
      const proj = host.projectByPath(link.path);
      if (!proj) host.throwErr('not_found', 'book unavailable');
      const entry = proj.entries().find((e) => e.id === str('entryId'));
      if (!entry) host.throwErr('not_found', 'entry');
      const body = proj.readBody(entry.id);
      const openId = host.openProjectId();
      const openProj = openId && openId !== proj.info.id ? host.projectById(openId) : null;
      let diffs: string[] = [];
      if (openProj) {
        const peer =
          openProj.entries().find((e) => e.id === entry.id) ??
          openProj.entries().find((e) => kindLabel(e.kind, e.custom_kind) === kindLabel(entry.kind, entry.custom_kind) && foldName(e.title) === foldName(entry.title));
        if (peer) diffs = diffFields({ e: peer, body: openProj.readBody(peer.id) }, { e: entry, body });
      }
      const res: SeriesCodexDetail = {
        project_id: proj.info.id,
        book_title: proj.info.title,
        entry_id: entry.id,
        title: entry.title,
        kind: entry.kind,
        custom_kind: entry.custom_kind ?? undefined,
        aliases: entry.aliases,
        summary: entry.summary ?? undefined,
        tint: entry.tint ?? undefined,
        portrait: entry.portrait ?? undefined,
        portrait_focus: entry.portrait_focus ?? undefined,
        link: entry.link,
        name: entry.name ?? undefined,
        family: entry.family,
        meta: entry.meta,
        body,
        file_hash: entryFileHash(host, proj, entry),
        differing_fields: diffs,
      };
      return res;
    }

    case 'series_timeline': {
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', `series ${str('seriesId')}`);
      const openId = host.openProjectId();
      const items: SeriesTimelineItem[] = [];
      const byBook: SeriesTimelineBookGroup[] = [];
      const unavailable: SeriesBookSummary[] = [];
      const sigs = new Set<string>();
      for (const b of rec.books) {
        const found = host.projectByPath(b.path);
        const status = !found ? 'missing' : found.info.id !== b.project_id ? 'id_mismatch' : 'available';
        if (status !== 'available' || !found) {
          unavailable.push({
            project_id: b.project_id,
            path: b.path,
            title: found ? found.info.title : b.last_known_title,
            book_number: b.book_number,
            status,
            is_open: false,
          });
          continue;
        }
        const cal = found.calendarSig();
        sigs.add(cal.sig);
        const isOpen = openId === b.project_id;
        const bItems: SeriesTimelineItem[] = found.timelineItems().map((it) => ({
          id: `${b.project_id}:${it.kind}:${it.id}`,
          project_id: b.project_id,
          book_title: found.info.title,
          book_number: b.book_number,
          is_open: isOpen,
          kind: it.kind,
          title: it.title,
          when_display: it.when_display,
          when_end_display: it.when_end_display,
          order_day: it.order_day,
          circa: it.circa,
          is_memory: it.is_memory,
          notes: it.notes,
        }));
        bItems.sort((x, y) => x.order_day - y.order_day);
        items.push(...bItems);
        byBook.push({
          project_id: b.project_id,
          book_title: found.info.title,
          book_number: b.book_number,
          calendar_name: cal.name,
          items: bItems,
        });
      }
      items.sort((x, y) => x.order_day - y.order_day);
      const res: SeriesTimelineSnapshot = {
        series_id: rec.id,
        series_title: rec.title,
        calendars_compatible: sigs.size <= 1,
        items,
        by_book: byBook,
        unavailable_books: unavailable,
        truncated: false,
      };
      return res;
    }

    case 'series_create': {
      const title = str('title').trim();
      if (!title) host.throwErr('invalid', 'series title is empty');
      const includeOpen = Boolean(a.includeOpenBook);
      const num = optStr('bookNumber');
      let adoptId: string | null = null;
      const books: SeriesRecord['books'] = [];
      let updatedProject: ProjectInfo | undefined;
      if (includeOpen) {
        const exp = optStr('expectedInstance');
        if (!exp) host.throwErr('invalid', 'missing_expected_instance');
        if (exp !== host.openInstance()) host.throwErr('conflict', 'project_changed');
        const openId = host.openProjectId();
        const openProj = openId ? host.projectById(openId) : null;
        if (!openProj) host.throwErr('invalid', 'no open project');
        if (openProj.info.series_id && !host.records.some((r) => r.id === openProj.info.series_id)) {
          adoptId = openProj.info.series_id;
        }
        books.push({
          project_id: openProj.info.id,
          path: openProj.path,
          book_number: num ?? undefined,
          last_known_title: openProj.info.title,
        });
      }
      const id = adoptId ?? genSeriesId(host.records);
      const rec: SeriesRecord = { id, title, books };
      host.records.push(rec);
      if (includeOpen) {
        updatedProject = host.setOpenSeriesMeta(title, num, id);
      }
      const res: SeriesMutationResult = {
        series: summarizeMockSeries(host, rec),
        book_meta_sync_needed: false,
        project: updatedProject,
      };
      return res;
    }

    case 'series_rename': {
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', 'series');
      const title = str('title').trim();
      if (!title) host.throwErr('invalid', 'series title is empty');
      const openId = host.openProjectId();
      const openBook = openId ? rec.books.find((b) => b.project_id === openId) : null;
      if (openBook) {
        const exp = optStr('expectedInstance');
        if (!exp) host.throwErr('invalid', 'missing_expected_instance');
        if (exp !== host.openInstance()) host.throwErr('conflict', 'project_changed');
      }
      rec.title = title;
      const project = openBook ? host.setOpenSeriesMeta(title, openBook.book_number ?? null, rec.id) : undefined;
      return { series: summarizeMockSeries(host, rec), book_meta_sync_needed: false, project } satisfies SeriesMutationResult;
    }

    case 'series_delete': {
      const idx = host.records.findIndex((r) => r.id === str('seriesId'));
      if (idx < 0) host.throwErr('not_found', 'series');
      host.records.splice(idx, 1);
      return null;
    }

    case 'series_link_book': {
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', 'series');
      const bp = str('bookPath');
      const found = host.projectByPath(bp);
      if (!found) host.throwErr('not_a_project', bp);
      for (const s of host.records) {
        for (const b of s.books) {
          if (b.project_id === found.info.id) {
            if (b.path !== found.path) host.throwErr('conflict', 'duplicate_project_id');
            host.throwErr('conflict', 'book_already_linked');
          }
        }
      }
      const num = optStr('bookNumber');
      const isOpen = host.openProjectId() === found.info.id;
      if (isOpen) {
        const exp = optStr('expectedInstance');
        if (!exp) host.throwErr('invalid', 'missing_expected_instance');
        if (exp !== host.openInstance()) host.throwErr('conflict', 'project_changed');
      }
      rec.books.push({
        project_id: found.info.id,
        path: found.path,
        book_number: num ?? undefined,
        last_known_title: found.info.title,
      });
      const project = isOpen ? host.setOpenSeriesMeta(rec.title, num, rec.id) : undefined;
      return { series: summarizeMockSeries(host, rec), book_meta_sync_needed: false, project } satisfies SeriesMutationResult;
    }

    case 'series_unlink_book': {
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', 'series');
      rec.books = rec.books.filter((b) => b.project_id !== str('projectId'));
      return summarizeMockSeries(host, rec);
    }

    case 'series_reorder_books': {
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', 'series');
      const ordered = (a.orderedBooks ?? []) as SeriesReorderEntry[];
      const openId = host.openProjectId();
      const hasOpen = openId ? rec.books.some((b) => b.project_id === openId) : false;
      if (hasOpen) {
        const exp = optStr('expectedInstance');
        if (!exp) host.throwErr('invalid', 'missing_expected_instance');
        if (exp !== host.openInstance()) host.throwErr('conflict', 'project_changed');
      }
      rec.books = ordered.map((item) => {
        const prev = rec.books.find((b) => b.project_id === item.project_id);
        if (!prev) host.throwErr('not_found', item.project_id);
        return { ...prev, book_number: item.book_number };
      });
      const openLink = openId ? rec.books.find((b) => b.project_id === openId) : null;
      const project = openLink ? host.setOpenSeriesMeta(rec.title, openLink.book_number ?? null, rec.id) : undefined;
      return { series: summarizeMockSeries(host, rec), book_meta_sync_needed: false, project } satisfies SeriesMutationResult;
    }

    case 'series_relocate_book': {
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', 'series');
      const book = rec.books.find((b) => b.project_id === str('projectId'));
      if (!book) host.throwErr('not_found', 'book');
      const found = host.projectByPath(str('newPath'));
      if (!found) host.throwErr('not_a_project', str('newPath'));
      if (found.info.id !== book.project_id && !a.acceptNewId) {
        return { kind: 'id_mismatch', found_id: found.info.id, found_title: found.info.title } satisfies SeriesRelocateResult;
      }
      book.project_id = found.info.id;
      book.path = found.path;
      book.last_known_title = found.info.title;
      return { kind: 'relocated', series: summarizeMockSeries(host, rec), book_meta_sync_needed: false } satisfies SeriesRelocateResult;
    }

    case 'series_sync_open_book_meta': {
      const exp = optStr('expectedInstance');
      if (!exp || exp !== host.openInstance()) host.throwErr('conflict', 'project_changed');
      const rec = host.records.find((r) => r.id === str('seriesId'));
      if (!rec) host.throwErr('not_found', 'series');
      const openId = host.openProjectId();
      const link = rec.books.find((b) => b.project_id === openId);
      if (!link) host.throwErr('not_found', 'open book not in series');
      return host.setOpenSeriesMeta(rec.title, link.book_number ?? null, rec.id);
    }

    case 'series_pull_codex_entry': {
      const req = a.req as SeriesPullRequest;
      if (req.expected_instance !== host.openInstance()) host.throwErr('conflict', 'project_changed');
      const rec = host.records.find((r) => r.id === req.series_id);
      if (!rec) host.throwErr('not_found', 'series');
      const link = rec.books.find((b) => b.project_id === req.source_project_id);
      if (!link) host.throwErr('not_found', 'source book');
      const src = host.projectByPath(link.path);
      if (!src) host.throwErr('not_found', 'source book unavailable');
      const srcEntry = src.entries().find((e) => e.id === req.source_entry_id);
      if (!srcEntry) host.throwErr('not_found', 'source entry');
      if (entryFileHash(host, src, srcEntry) !== req.expected_source_file_hash) {
        host.throwErr('conflict', 'entry_changed');
      }
      const { entry, docChange, kindRegistered } = host.copyOrUpdateEntry(src, srcEntry.id, req);
      const res: SeriesPullResult = {
        entry,
        doc_change: docChange ?? undefined,
        partial_failure: undefined,
        durability_warnings: [],
        portrait_skipped: false,
        portrait_imported: false,
        dropped_family_links: [],
        kind_registered: kindRegistered,
        project: undefined,
      };
      return res;
    }

    case 'series_create_book': {
      const req = a.req as SeriesCreateBookRequest;
      const rec = host.records.find((r) => r.id === req.series_id);
      if (!rec) host.throwErr('not_found', 'series');
      const created = host.createProject(req.dest_path, req.title, req.lang ?? null);
      created.info.series = rec.title;
      created.info.series_number = req.book_number;
      created.info.series_id = rec.id;
      rec.books.push({
        project_id: created.info.id,
        path: created.path,
        book_number: req.book_number,
        last_known_title: created.info.title,
      });
      const res: SeriesCreateBookResult = {
        path: created.path,
        project_id: created.info.id,
        registered: true,
        seeded_entries: 0,
        portraits_skipped: 0,
        seed_truncated: false,
        series: summarizeMockSeries(host, rec),
      };
      return res;
    }
  }
  host.throwErr('invalid', `unknown series cmd ${cmd}`);
}
