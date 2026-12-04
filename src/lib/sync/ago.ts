import { intlTag } from '../i18n';
import { ts } from './i18n';

const AGO_JUST_NOW_MS = 60_000;

export function agoText(settledAt: number | null, now: number): string {
  if (settledAt === null || settledAt > now || now - settledAt < AGO_JUST_NOW_MS) return ts('sync.ago.justNow');
  const minutes = Math.floor((now - settledAt) / 60_000);
  const fmt = new Intl.RelativeTimeFormat(intlTag(), { numeric: 'auto' });
  if (minutes < 60) return fmt.format(-minutes, 'minute');
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return fmt.format(-hours, 'hour');
  return fmt.format(-Math.floor(hours / 24), 'day');
}

export function formatTime(ms: number): string {
  return new Intl.DateTimeFormat(intlTag(), { hour: '2-digit', minute: '2-digit' }).format(new Date(ms));
}

export function waitText(ms: number): string {
  const minute = ms >= 60_000;
  const unit = minute ? 'minute' : 'second';
  return new Intl.NumberFormat(intlTag(), { style: 'unit', unit, unitDisplay: 'long' })
    .format(Math.ceil(ms / (minute ? 60_000 : 1_000)));
}
