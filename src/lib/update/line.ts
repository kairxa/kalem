import { t, type MessageKey } from '../i18n';
import type { UpdateFailure, UpdateStatus } from '../ipc';
import { formatDateTime } from './format';

const failureKey = (f: UpdateFailure): MessageKey => `update.status.${f}` as MessageKey;

export function statusLine(s: UpdateStatus | null): string {
  if (!s) return '';
  const v = s.offer?.version ?? '';
  switch (s.state) {
    case 'disabled':
      return t('update.status.disabled');
    case 'checking':
      return t('update.status.checking');
    case 'none':
      return t('update.status.none');
    case 'downloading':
      return t('update.status.downloading', { version: v });
    case 'ready':
      return s.failure === 'install' ? t('update.status.install') : t('update.status.ready', { version: v });
    case 'installing':
      return t('update.status.installing');
    case 'failed':
      return s.failure ? t(failureKey(s.failure)) : '';
    default:
      return s.checked_at ? t('update.lastChecked', { when: formatDateTime(s.checked_at) }) : t('update.neverChecked');
  }
}

export function progressPct(s: UpdateStatus | null): number {
  return s?.progress?.total ? Math.min(100, Math.round((s.progress.downloaded / s.progress.total) * 100)) : 0;
}
