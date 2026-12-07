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

function tagFilterLabel(
  ids: readonly string[] | undefined,
  defs: readonly TagDef[],
  kind: 'status' | 'label',
  heading: string,
): string | null {
  if (!ids?.length) return null;
  const names = ids.map((id) => {
    const def = findTag(defs, id);
    return def ? tagName(def, kind) : id;
  });
  return `${heading}: ${names.join(', ')}`;
}

function metaFilterLabels(
  filters: Record<string, string[] | undefined>,
  fields: readonly FieldDef[],
  mentionName: (id: string) => string,
): string[] {
  const out: string[] = [];
  for (const [k, vals] of Object.entries(filters)) {
    if (!k.startsWith('meta.') || !vals?.length) continue;
    const key = k.slice(5);
    const def = fields.find((d) => d.key === key);
    const name = def ? fieldName(def) : key;
    const shown = def?.type === 'codex-ref' ? vals.map(mentionName) : vals;
    out.push(`${name}: ${shown.join(', ')}`);
  }
  return out;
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
  if (query.text?.trim()) parts.push(query.regex ? `/${query.text}/` : `“${query.text}”`);
  const f = query.filters ?? {};
  const statusLine = tagFilterLabel(f.status, ctx.statuses, 'status', t('smart.statuses'));
  if (statusLine) parts.push(statusLine);
  const labelLine = tagFilterLabel(f.label, ctx.labels, 'label', t('smart.labels'));
  if (labelLine) parts.push(labelLine);
  if (f.keywords?.length) parts.push(`${t('smart.keywords')}: ${f.keywords.join(', ')}`);
  parts.push(...metaFilterLabels(f, ctx.fields, ctx.mentionName));
  if (f.mentions?.length) parts.push(`${t('smart.mentions')}: ${f.mentions.map(ctx.mentionName).join(', ')}`);
  return parts.length ? parts.join('\n') : null;
}
