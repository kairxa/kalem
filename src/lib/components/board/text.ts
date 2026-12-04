import { t } from '../../i18n';
import type { Counts, FieldDef, SmartQuery, TagDef } from '../../ipc';
import { fieldName } from '../../stores/fields';
import { formatCount, formatNumber, stats } from '../../stores/stats.svelte';
import { findTag, tagName } from '../../stores/tags';

export function scenesText(n: number): string {
  return n === 1 ? t('board.scene1') : t('board.scenes', { n: formatNumber(n) });
}

export function totalText(scenes: number, counts: Counts): string {
  return t('board.total', { scenes: scenesText(scenes), count: formatCount(stats.pick(counts), stats.unit) });
}

export function smartQuerySummary(
  query: SmartQuery | null,
  ctx: {
    statuses: readonly TagDef[];
    labels: readonly TagDef[];
    fields: readonly FieldDef[];
    mentionName: (id: string) => string;
  },
): string | null {
  if (!query) return null;
  const parts: string[] = [];
  if (query.text?.trim()) {
    parts.push(query.regex ? `/${query.text}/` : `“${query.text}”`);
  }
  const f = query.filters ?? {};
  if (f.status?.length) {
    const names = f.status.map((id) => {
      const def = findTag(ctx.statuses, id);
      return def ? tagName(def, 'status') : id;
    });
    parts.push(`${t('smart.statuses')}: ${names.join(', ')}`);
  }
  if (f.label?.length) {
    const names = f.label.map((id) => {
      const def = findTag(ctx.labels, id);
      return def ? tagName(def, 'label') : id;
    });
    parts.push(`${t('smart.labels')}: ${names.join(', ')}`);
  }
  if (f.keywords?.length) {
    parts.push(`${t('smart.keywords')}: ${f.keywords.join(', ')}`);
  }
  for (const [k, vals] of Object.entries(f)) {
    if (!k.startsWith('meta.') || !vals?.length) continue;
    const key = k.slice(5);
    const def = ctx.fields.find((d) => d.key === key);
    const name = def ? fieldName(def) : key;
    const shown = def?.type === 'codex-ref' ? vals.map(ctx.mentionName) : vals;
    parts.push(`${name}: ${shown.join(', ')}`);
  }
  if (f.mentions?.length) {
    parts.push(`${t('smart.mentions')}: ${f.mentions.map(ctx.mentionName).join(', ')}`);
  }
  return parts.length ? parts.join('\n') : null;
}
