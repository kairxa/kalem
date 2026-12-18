import type { PublishUiError } from '../ipc/types/PublishUiError';
import { publishErrorText, tp } from './i18n';

function classifyErrorCode(kind: string | null, msg: string): string {
  const apiMatch = /publish api error \d+:\s*([a-z_]+)/i.exec(msg);
  if (apiMatch) return apiMatch[1].toLowerCase();
  if (kind === 'busy') return 'busy';
  const lower = msg.toLowerCase();
  if (lower.includes('timed out') || lower.includes('timeout')) return 'timeout';
  if (lower.includes('network error') || lower.includes('failed to connect')) return 'network';
  return 'unknown';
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
