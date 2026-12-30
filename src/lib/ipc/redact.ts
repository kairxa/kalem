import type { ConflictArrival } from './types/ConflictArrival';
import type { ConflictInfo } from './types/ConflictInfo';
import type { PdfPreviewResult } from './types/PdfPreviewResult';
import type { SyncBooks } from './types/SyncBooks';
import type { SyncDevices } from './types/SyncDevices';
import type { SyncSnapshot } from './types/SyncSnapshot';
import { CONFLICT_ARRIVAL, SYNC_CONFLICT, SYNC_STATUS } from './types/events';
import { isSeriesCmd, redactSeriesArgs, redactSeriesResult } from './redactSeries';

const REDACTED = '[redacted]';
const SYNC_PRIVATE_FIELDS = [
  'password',
  'currentPassword',
  'newPassword',
  'recoveryKey',
  'code',
  'label',
  'root',
  'folder',
  'path',
  'archivePath',
  'copyTitleSuffix',
  'versionLabel',
];

const REDACTED_RESULT_CMDS = new Set([
  'sync_kit',
  'sync_passphrase',
  'sync_most_synced',
  'sync_history_list',
  'sync_history_inspect',
  'sync_history_compare',
  'sync_history_restore_scene',
  'docx_review_inspect',
  'docx_review_apply',
  'web_copy_render',
  'import_project',
]);

const AUTHOR_NOTE_KEYS = new Set(['author_note_before', 'author_note_after']);

const isQuoteCardCmd = (cmd: string) => cmd === 'quote_card_save' || cmd === 'quote_card_share';

const isBatch4Cmd = (cmd: string) =>
  cmd === 'scene_split' ||
  cmd === 'scenes_merge_preview' ||
  cmd === 'scenes_merge' ||
  cmd === 'scene_undo_last' ||
  cmd === 'cuttings_list' ||
  cmd.startsWith('cutting_');

export function shouldRedactError(cmd: string): boolean {
  return (
    cmd.startsWith('sync_') ||
    isQuoteCardCmd(cmd) ||
    isBatch4Cmd(cmd) ||
    isSeriesCmd(cmd) ||
    cmd.startsWith('docx_review_') ||
    cmd === 'web_copy_render' ||
    cmd === 'compile_pdf_preview' ||
    cmd === 'import_project'
  );
}

export function redactError(error: unknown): unknown {
  if (error == null) return error;
  if (typeof error === 'object' && 'kind' in error) return { kind: error.kind, message: REDACTED };
  return REDACTED;
}

function redactQuoteCard(args: Record<string, unknown>): Record<string, unknown> {
  const next: Record<string, unknown> = { ...args };
  if ('pngBase64' in next) next.pngBase64 = REDACTED;
  if ('outPath' in next) next.outPath = REDACTED;
  if ('fileName' in next) next.fileName = REDACTED;
  return next;
}

function redactSyncArgs(args: Record<string, unknown>, cmd: string): Record<string, unknown> {
  const next: Record<string, unknown> = { ...args };
  for (const field of SYNC_PRIVATE_FIELDS) {
    if (field in next) next[field] = REDACTED;
  }
  if (typeof next.login === 'string') next.login = REDACTED;
  else if (next.login != null && typeof next.login === 'object') {
    next.login = { ...next.login, value: REDACTED };
  }
  if (cmd === 'sync_answer' && next.id && typeof next.id === 'object' && 'key' in next.id) {
    next.id = { ...next.id, key: REDACTED };
  }
  return next;
}

function redactNoteObject(obj: unknown): unknown {
  if (!obj || typeof obj !== 'object' || Array.isArray(obj)) return obj;
  const rec = obj as Record<string, unknown>;
  if (!('author_note_before' in rec) && !('author_note_after' in rec)) return obj;
  const copy: Record<string, unknown> = { ...rec };
  if ('author_note_before' in copy && copy.author_note_before != null) copy.author_note_before = REDACTED;
  if ('author_note_after' in copy && copy.author_note_after != null) copy.author_note_after = REDACTED;
  return copy;
}

function redactBatch3Args(cmd: string, args: Record<string, unknown>): Record<string, unknown> {
  if (cmd === 'docx_review_inspect') {
    return 'path' in args ? { ...args, path: REDACTED } : args;
  }
  if (cmd === 'docx_review_apply') {
    return 'req' in args ? { ...args, req: REDACTED } : args;
  }
  if (cmd === 'docx_review_discard') {
    return 'reviewToken' in args ? { ...args, reviewToken: REDACTED } : args;
  }
  if (cmd === 'import_project') {
    const next: Record<string, unknown> = { ...args };
    if ('source' in next) next.source = REDACTED;
    if ('dest' in next) next.dest = REDACTED;
    return next;
  }
  if (cmd === 'doc_set_meta' && 'patch' in args) {
    return { ...args, patch: redactNoteObject(args.patch) };
  }
  if (cmd === 'node_create' && 'meta' in args) {
    return { ...args, meta: redactNoteObject(args.meta) };
  }
  return args;
}

function redactCuttingItem(item: unknown): unknown {
  if (!item || typeof item !== 'object') return item;
  const rec = item as Record<string, unknown>;
  return {
    ...rec,
    ...('title' in rec && rec.title != null ? { title: REDACTED } : {}),
    ...('source_title' in rec && rec.source_title != null ? { source_title: REDACTED } : {}),
    ...('preview' in rec && rec.preview != null ? { preview: REDACTED } : {}),
  };
}

function redactFields(obj: Record<string, unknown>, keys: readonly string[]): Record<string, unknown> {
  const next: Record<string, unknown> = { ...obj };
  for (const k of keys) {
    if (k in next && next[k] != null) next[k] = REDACTED;
  }
  return next;
}

function redactBatch4Args(cmd: string, args: Record<string, unknown>): Record<string, unknown> {
  if (cmd === 'scene_split' && 'newTitle' in args) return { ...args, newTitle: REDACTED };
  if (cmd === 'cutting_rename' && 'title' in args) return { ...args, title: REDACTED };
  if (cmd === 'cutting_create' && args.req && typeof args.req === 'object') {
    return { ...args, req: redactFields(args.req as Record<string, unknown>, ['title', 'body', 'source_title']) };
  }
  if (cmd === 'cutting_restore' && args.detail && typeof args.detail === 'object') {
    const detail = redactFields(args.detail as Record<string, unknown>, ['body']);
    if ('item' in detail) detail.item = redactCuttingItem(detail.item);
    return { ...args, detail };
  }
  return args;
}

export function redactArgs(
  cmd: string,
  args?: Record<string, unknown>,
): Record<string, unknown> | undefined {
  if (!args) return args;
  if (isQuoteCardCmd(cmd)) return redactQuoteCard(args);
  let out = 'key' in args ? { ...args, key: REDACTED } : args;
  if (cmd.startsWith('sync_')) out = redactSyncArgs(out, cmd);
  out = redactBatch3Args(cmd, out);
  out = redactBatch4Args(cmd, out);
  return redactSeriesArgs(cmd, out);
}

function redactConflict(conflict: ConflictInfo): ConflictInfo {
  return conflict.source === 'kalem-sync'
    ? { ...conflict, path: REDACTED, title: REDACTED }
    : conflict;
}

function redactSyncStatus(snapshot: SyncSnapshot): unknown {
  const { ask, book, enable, fetch } = snapshot;
  return {
    ...snapshot,
    ask:
      ask?.kind === 'remote_missing' || ask?.kind === 'older_copy'
        ? { ...ask, id: { kind: ask.kind }, name: null }
        : ask?.kind === 'bulk_delete'
          ? { ...ask, titles: [] }
          : ask?.kind === 'join_existing'
            ? { ...ask, title: REDACTED }
            : ask,
    book: book && {
      ...book,
      key_notices: book.key_notices.map((notice) => ({ ...notice, name: null, node_id: null })),
      round_notices: book.round_notices.map((notice) => ({ ...notice, text: REDACTED })),
    },
    enable: enable.kind === 'failed' ? { ...enable, error: redactError(enable.error) as never } : enable,
    fetch:
      fetch.kind === 'idle'
        ? fetch
        : {
            ...fetch,
            root: REDACTED,
            ...(fetch.kind === 'failed' && { error: redactError(fetch.error) as never }),
          },
  };
}

function scrubAuthorNotes(value: unknown): unknown {
  if (value == null || typeof value !== 'object') return value;
  if (Array.isArray(value)) {
    let changed = false;
    const mapped = value.map((item) => {
      const next = scrubAuthorNotes(item);
      if (next !== item) changed = true;
      return next;
    });
    return changed ? mapped : value;
  }
  const rec = value as Record<string, unknown>;
  let changed = false;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(rec)) {
    if (AUTHOR_NOTE_KEYS.has(k) && v != null) {
      out[k] = REDACTED;
      changed = true;
    } else {
      const next = scrubAuthorNotes(v);
      out[k] = next;
      if (next !== v) changed = true;
    }
  }
  return changed ? out : value;
}

function redactPathList(value: unknown): unknown {
  return Array.isArray(value) ? value.map(() => REDACTED) : value;
}

function redactBatch4Result(cmd: string, result: Record<string, unknown>): unknown | null {
  if (cmd === 'scene_split') {
    const newNode =
      result.new_node && typeof result.new_node === 'object'
        ? { ...(result.new_node as Record<string, unknown>), title: REDACTED }
        : result.new_node;
    return scrubAuthorNotes({
      ...result,
      new_node: newNode,
      original_body: REDACTED,
      new_body: REDACTED,
      durability_warnings: redactPathList(result.durability_warnings),
    });
  }
  if (cmd === 'scenes_merge_preview') {
    const items = Array.isArray(result.items)
      ? result.items.map((it) => {
          if (!it || typeof it !== 'object') return it;
          const item = it as Record<string, unknown>;
          return { ...item, title: REDACTED, parent_title: item.parent_title == null ? null : REDACTED };
        })
      : result.items;
    return { ...result, items, metadata_diffs: REDACTED };
  }
  if (cmd === 'scenes_merge') {
    return scrubAuthorNotes({
      ...result,
      target_body: REDACTED,
      durability_warnings: redactPathList(result.durability_warnings),
    });
  }
  if (cmd === 'scene_undo_last') {
    const bodies = Array.isArray(result.bodies)
      ? result.bodies.map((b) => (b && typeof b === 'object' ? { ...(b as Record<string, unknown>), body: REDACTED } : b))
      : result.bodies;
    return scrubAuthorNotes({
      ...result,
      bodies,
      partial_failures: redactPathList(result.partial_failures),
      durability_warnings: redactPathList(result.durability_warnings),
    });
  }
  if (cmd === 'cuttings_list') {
    return { ...result, items: Array.isArray(result.items) ? result.items.map(redactCuttingItem) : result.items };
  }
  if (cmd === 'cutting_read' || cmd === 'cutting_delete') {
    return { ...result, body: REDACTED, item: redactCuttingItem(result.item) };
  }
  if (cmd === 'cutting_create' || cmd === 'cutting_rename' || cmd === 'cutting_restore') {
    return redactCuttingItem(result);
  }
  return null;
}

export function redactResult(cmd: string, result: unknown): unknown {
  if (REDACTED_RESULT_CMDS.has(cmd) || isQuoteCardCmd(cmd)) return REDACTED;
  if (!result) return result;
  if (cmd === 'compile_pdf_preview') {
    const preview = result as PdfPreviewResult;
    return { ...preview, pdf_base64: REDACTED };
  }
  if (cmd === 'sync_books') {
    const reply = result as SyncBooks;
    return reply.kind === 'listed'
      ? {
          ...reply,
          books: reply.books.map((book) => ({
            ...book,
            title: book.title === null ? null : REDACTED,
            here: book.here === null ? null : REDACTED,
          })),
        }
      : reply;
  }
  if (cmd === 'sync_devices') {
    const reply = result as SyncDevices;
    return reply.kind === 'listed'
      ? {
          ...reply,
          devices: reply.devices.map((device) => ({
            ...device,
            label: device.label === null ? null : REDACTED,
          })),
        }
      : reply;
  }
  if (cmd === SYNC_CONFLICT) return (result as ConflictInfo[]).map(redactConflict);
  if (cmd === CONFLICT_ARRIVAL) {
    const arrival = result as ConflictArrival;
    return {
      ...arrival,
      list: { ...arrival.list, conflicts: arrival.list.conflicts.map(redactConflict) },
      fresh: arrival.fresh.map(redactConflict),
    };
  }
  if (cmd === 'sync_status' || cmd === SYNC_STATUS) return redactSyncStatus(result as SyncSnapshot);
  if (typeof result === 'object') {
    const b4 = redactBatch4Result(cmd, result as Record<string, unknown>);
    if (b4 !== null) return b4;
    const s = redactSeriesResult(cmd, result);
    if (s !== null) return s;
  }
  return scrubAuthorNotes(result);
}
