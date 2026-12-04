import { t } from '../../../i18n';
import { formatIsoDate, formatSortKey, parseUserDate } from '../../../i18n/dates';
import { formatPercent } from '../../../plot/beats';
import { NO_PLOTLINE, type Column, type GridRow } from '../../../plot/grid';

export function columnLabel(col: Column): string {
  switch (col.kind) {
    case 'loose':
      return t('plot.loose');
    case 'unsorted':
      return t('plot.unsorted');
    case 'placeholder':
      return col.title?.trim() || t('plot.untitledColumn');
    case 'sort':
      return whenLabel(col.title ?? '');
    default:
      return col.title ?? '';
  }
}

export function whenLabel(raw: string): string {
  const text = raw.trim();
  if (!text) return '';
  const iso = parseUserDate(text);
  return formatSortKey(text) ?? (iso ? formatIsoDate(iso) : null) ?? text;
}

export function sceneWhen(date: string, sort: string): { text: string; sort: boolean } {
  const text = whenLabel(date);
  if (text) return { text, sort: false };
  const key = formatSortKey(sort);
  return { text: key ?? '', sort: !!key };
}

export function rowLabel(row: GridRow): string {
  return row.id === NO_PLOTLINE ? t('plot.noPlotline') : row.name?.trim() || row.id;
}

export { formatPercent };

export const fraction = (x: number | null) => (x === null ? '' : x.toFixed(3));
