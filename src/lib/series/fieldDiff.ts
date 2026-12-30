import { t } from '../i18n';
import type { FamilyRelation, SeriesCodexDetail } from '../ipc';

export interface FieldDiffRow {
  field: string;
  label: string;
  source: string;
  target: string;
}

type MsgKey = Parameters<typeof t>[0];

function summarizeMeta(meta: Record<string, unknown>): string {
  const entries = Object.entries(meta);
  if (!entries.length) return t('series.fieldEmpty');
  return entries.map(([k, v]) => `${k}: ${typeof v === 'string' ? v : JSON.stringify(v)}`).join('; ');
}

function summarizeName(detail: SeriesCodexDetail): string {
  const n = detail.name;
  if (!n) return t('series.fieldEmpty');
  return [n.given, n.family, n.single, n.patronym, n.native].filter(Boolean).join(' ') || t('series.fieldEmpty');
}

const RELATION_KEYS: Record<FamilyRelation, MsgKey> = {
  father: 'family.rel.father',
  mother: 'family.rel.mother',
  parent: 'family.rel.parent',
  child: 'family.rel.child',
  sibling: 'family.rel.sibling',
  spouse: 'family.rel.spouse',
  grandparent: 'family.rel.grandparent',
  grandchild: 'family.rel.grandchild',
  cousin: 'family.rel.cousin',
  aunt: 'family.rel.aunt',
  uncle: 'family.rel.uncle',
  nibling: 'family.rel.nibling',
};

const FIELD_LABEL_KEYS: Record<string, MsgKey> = {
  title: 'series.field.title',
  aliases: 'series.field.aliases',
  summary: 'series.field.summary',
  body: 'series.field.body',
  meta: 'series.field.meta',
  family: 'series.field.family',
  name: 'series.field.name',
  link: 'series.field.link',
  portrait: 'series.field.portrait',
};

function formatFamily(detail: SeriesCodexDetail, titleById?: ReadonlyMap<string, string>): string {
  if (!detail.family.length) return t('series.fieldEmpty');
  return detail.family
    .map((f) => {
      const relKey = RELATION_KEYS[f.relation];
      const rel = relKey ? t(relKey) : f.relation;
      const who = titleById?.get(f.of) ?? f.of;
      return `${rel} (${who})`;
    })
    .join(', ');
}

function formatDetailField(
  detail: SeriesCodexDetail,
  field: string,
  titleById?: ReadonlyMap<string, string>,
): string {
  switch (field) {
    case 'title':
      return detail.title || t('series.fieldEmpty');
    case 'aliases':
      return detail.aliases.length ? detail.aliases.map((a) => a.text).join(', ') : t('series.fieldEmpty');
    case 'summary':
      return detail.summary?.trim() || t('series.fieldEmpty');
    case 'meta':
      return summarizeMeta(detail.meta as Record<string, unknown>);
    case 'family':
      return formatFamily(detail, titleById);
    case 'name':
      return summarizeName(detail);
    case 'link':
      return detail.link ? t('series.autoLinkOn') : t('series.autoLinkOff');
    case 'portrait':
      return detail.portrait ? t('series.portraitSet') : t('series.fieldEmpty');
    default:
      return t('series.fieldEmpty');
  }
}

export function buildFieldDiffRows(
  source: SeriesCodexDetail,
  target: SeriesCodexDetail | null,
  differingFields: readonly string[],
  titleById?: ReadonlyMap<string, string>,
): FieldDiffRow[] {
  const rows: FieldDiffRow[] = [];
  for (const field of differingFields) {
    if (field === 'body') continue;
    const key = FIELD_LABEL_KEYS[field];
    if (field === 'portrait' && source.portrait && target?.portrait && source.portrait !== target.portrait) {
      rows.push({
        field,
        label: key ? t(key) : field,
        source: t('series.portraitDifferent'),
        target: t('series.portraitCurrent'),
      });
      continue;
    }
    rows.push({
      field,
      label: key ? t(key) : field,
      source: formatDetailField(source, field, titleById),
      target: target ? formatDetailField(target, field, titleById) : t('series.fieldEmpty'),
    });
  }
  return rows;
}
