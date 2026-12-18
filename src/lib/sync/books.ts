import { assertNever } from './assertNever';
import { KalemError } from '../ipc';
import type { ErrorKind } from '../ipc/types/ErrorKind';
import type { SyncKeysWait } from '../ipc/types/SyncKeysWait';
import { os } from '../platform';
import type { SyncMessageKey } from './i18n';

export function sameBookRoot(a: string | null | undefined, b: string | null | undefined): boolean {
  if (!a || !b) return false;
  const windowsPath = (path: string) => path.replaceAll('\\', '/').toLowerCase()
    .replace(/^\/\/\?\/unc\//, '//').replace(/^\/\/\?\//, '').replace(/\/$/, '');
  return os === 'win' ? windowsPath(a) === windowsPath(b) : a === b;
}

export const BOOK_KEYS_WAIT = {
  signed_out: 'sync.keys.signedOut',
  other_account: 'sync.keys.otherAccount',
  store: 'sync.keys.store',
} satisfies Record<SyncKeysWait, SyncMessageKey>;

export function bookAccountError(error: unknown): SyncMessageKey {
  if (error instanceof KalemError) {
    if (error.kind === 'busy') return 'sync.flow.busy';
    if (error.kind === 'invalid') return 'sync.keys.signedOut';
  }
  return 'sync.generic.unreachable';
}

export function enableError(kind: ErrorKind, stopping: boolean): SyncMessageKey {
  if (stopping) return kind === 'busy' ? 'sync.flow.busy' : 'sync.flow.io';
  switch (kind) {
    case 'invalid': return 'sync.books.enableInvalid';
    case 'busy': return 'sync.books.paused';
    case 'conflict': return 'sync.books.enableConflict';
    case 'io':
    case 'no_project':
    case 'not_a_project':
    case 'not_found':
    case 'already_exists':
    case 'format':
    case 'not_implemented':
    case 'unsupported_version':
    case 'backup_too_large':
    case 'internal':
      return 'sync.books.enableIo';
    default: return assertNever(kind);
  }
}

export function fetchError(kind: ErrorKind): SyncMessageKey {
  switch (kind) {
    case 'already_exists': return 'sync.books.emptyFolder';
    case 'not_found': return 'sync.books.fetchNotFound';
    case 'invalid': return 'sync.books.fetchInvalid';
    case 'busy': return 'sync.books.paused';
    case 'format': return 'sync.books.damaged';
    case 'io':
    case 'no_project':
    case 'not_a_project':
    case 'not_implemented':
    case 'conflict':
    case 'unsupported_version':
    case 'backup_too_large':
    case 'internal':
      return 'sync.books.fetchIo';
    default: return assertNever(kind);
  }
}
