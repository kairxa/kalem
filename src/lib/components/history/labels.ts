import { t, type MessageKey } from '../../i18n';
import { dateLocale } from '../../i18n/dates';
import type { ConflictSource, CountUnit, CountsDelta, Version } from '../../ipc';
import { signed, splitReplace } from '../../stores/history';
import { countText, formatNumber } from '../../stores/stats.svelte';

export function versionLabel(v: Version): string {
  switch (v.kind) {
    case 'snapshot':
      return v.title?.trim() || t('history.untitledSnapshot');
    case 'checkpoint':
      return t('history.checkpoint');
    case 'restore':
      return v.title ? t('history.restoredTo', { title: v.title }) : t('history.restored');
    case 'replace': {
      const pair = splitReplace(v.title);
      return pair ? t('history.replacedPair', pair) : t('history.replaced');
    }
    case 'resolve':
      return t('history.resolved');
    case 'apply':
      return t('history.kind.apply');
  }
}

export function restoreWhat(v: Version): string {
  return v.kind === 'snapshot' && v.title?.trim()
    ? t('history.restoreWhatNamed', { label: v.title.trim() })
    : t('history.restoreWhatAt', { when: dateTime(v.at) });
}

export function reasonLabel(v: Version): string | null {
  if (v.kind === 'apply') return v.title?.trim() || null;
  if (v.kind !== 'checkpoint' || !v.reason) return null;
  return t(`history.reason.${v.reason}` as MessageKey);
}

export function timeOf(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return new Intl.DateTimeFormat(dateLocale(), { hour: '2-digit', minute: '2-digit', hour12: false }).format(d);
}

export function timeSpan(fromIso: string, toIso: string): string {
  const a = timeOf(fromIso);
  const b = timeOf(toIso);
  return a === b ? a : `${a}–${b}`;
}

export function dayLabel(key: string, year?: number): string {
  const [y, m, d] = key.split('-').map(Number);
  const date = new Date(y, (m || 1) - 1, d || 1);
  if (Number.isNaN(date.getTime())) return key;
  return new Intl.DateTimeFormat(dateLocale(), {
    weekday: 'long',
    day: 'numeric',
    month: 'long',
    ...(year !== undefined && y !== year ? { year: 'numeric' } : {}),
  }).format(date);
}

export function shortDay(key: string): string {
  const [y, m, d] = key.split('-').map(Number);
  const date = new Date(y, (m || 1) - 1, d || 1);
  if (Number.isNaN(date.getTime())) return key;
  return new Intl.DateTimeFormat(dateLocale(), { day: 'numeric', month: 'short' }).format(date);
}

export function dateTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat(dateLocale(), { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', hour12: false }).format(d);
}

export function deltaText(delta: CountsDelta, unit: CountUnit): string {
  return countText(signed(delta, unit, formatNumber), Math.abs(delta[unit]) === 1, unit);
}

export function foldLabel(versions: readonly Version[]): string {
  const n = versions.length;
  const plain = versions.every((v) => v.kind === 'checkpoint');
  if (plain) return n === 1 ? t('history.fold1') : t('history.fold', { n: formatNumber(n) });
  return n === 1 ? t('history.foldMixed1') : t('history.foldMixed', { n: formatNumber(n) });
}

export function sourceName(source: ConflictSource): string {
  return t(`conflict.source.${source}` as MessageKey);
}
