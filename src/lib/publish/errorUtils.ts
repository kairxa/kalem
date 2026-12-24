import type { PublishUiError } from '../ipc/types/PublishUiError';
import { publishErrorText, tp } from './i18n';

const BARE_CODES = new Set([
  'sync_sign_in_required',
  'sync_unavailable',
  'keychain_unavailable',
  'client_too_old',
  'network',
  'timeout',
  'unauthorized',
  'invalid_assertion',
  'held',
  'unavailable',
  'busy',
]);

const SUBSTRING_RULES: ReadonlyArray<[string, ReadonlyArray<string>]> = [
  ['sync_sign_in_required', ['sign in to sync first', 'sync_session_changed']],
  ['sync_unavailable', ['sync is not running', 'sync is closing']],
  ['client_too_old', ['client too old', 'newer kalem', 'update kalem']],
  ['keychain_unavailable', ['keychain']],
  ['timeout', ['timed out', 'timeout']],
  ['network', ['network error', 'network failed', 'failed to connect']],
  ['unavailable', ['service unavailable']],
  ['rate', ['rate limited']],
  ['contract_mismatch', ['server contract']],
];

function classifyErrorCode(kind: string | null, msg: string): string {
  const trimmed = msg.trim();
  if (BARE_CODES.has(trimmed)) return trimmed;
  const apiMatch = /publish api error \d+:\s*([a-z_]+)/i.exec(msg);
  if (apiMatch) return apiMatch[1].toLowerCase();
  const lower = trimmed.toLowerCase();
  for (const [code, patterns] of SUBSTRING_RULES) {
    if (patterns.some((p) => lower.includes(p))) return code;
  }
  return kind === 'busy' ? 'busy' : 'unknown';
}

export function toUiError(err: unknown): PublishUiError {
  if (err && typeof err === 'object' && 'message' in err) {
    const rec = err as { message: unknown; kind?: unknown };
    const msg = String(rec.message);
    const kind = typeof rec.kind === 'string' ? rec.kind : null;
    const code = classifyErrorCode(kind, msg);
    return {
      code,
      message: publishErrorText(code, msg),
      retry_after_secs: null,
      chapter_titles: [],
      hard_stop: false,
    };
  }
  return {
    code: 'unknown',
    message: tp('publish.err.unknown'),
    retry_after_secs: null,
    chapter_titles: [],
    hard_stop: false,
  };
}
