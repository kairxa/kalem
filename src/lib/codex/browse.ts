import type { MenuItem } from '../components/binder/RowMenu.svelte';
import { t, type MessageKey } from '../i18n';
import type { CodexEntry } from '../ipc';
import { customId, entryKey, isBuiltin, type KindKey } from './kinds';

const NEW_ENTRY_LABELS: Record<string, MessageKey> = {
  character: 'codex.newCharacter',
  place: 'codex.newPlace',
  item: 'codex.newItem',
  lore: 'codex.newLore',
};

const META_FACT_KEYS = ['role', 'occupation', 'region', 'owner', 'category', 'era'] as const;

export function matchesQuery(e: CodexEntry, q: string): boolean {
  if (!q) return true;
  if (e.title.toLowerCase().includes(q)) return true;
  if (e.summary && e.summary.toLowerCase().includes(q)) return true;
  if (e.aliases.some((a) => a.text.toLowerCase().includes(q))) return true;
  for (const v of Object.values(e.meta)) {
    if (typeof v === 'string' && v.toLowerCase().includes(q)) return true;
  }
  return false;
}

export function entrySubtitle(e: CodexEntry): string {
  if (e.summary) return e.summary;
  const role = typeof e.meta.role === 'string' && e.meta.role.trim() ? e.meta.role.trim() : '';
  const occ = typeof e.meta.occupation === 'string' && e.meta.occupation.trim() ? e.meta.occupation.trim() : '';
  if (role || occ) return [role, occ].filter(Boolean).join(' · ');
  const alias = e.aliases.find((a) => !a.disabled)?.text;
  return alias ?? '';
}

export function firstMetaFact(e: CodexEntry): string {
  for (const k of META_FACT_KEYS) {
    const v = e.meta[k];
    if (typeof v === 'string' && v.trim()) return v.trim();
  }
  return '';
}

export function distinctAliases(e: CodexEntry): string {
  const words = new Set(e.title.toLowerCase().split(/\s+/));
  return e.aliases
    .filter((a) => !a.disabled && !a.text.toLowerCase().split(/\s+/).some((w) => words.has(w)))
    .slice(0, 2)
    .map((a) => a.text)
    .join(' · ');
}

export function kindPatch(kind: KindKey) {
  const id = customId(kind);
  return id === null ? { kind: kind as Exclude<CodexEntry['kind'], 'custom'> } : { kind: 'custom' as const, custom_kind: id };
}

export function newEntryTitle(kind: KindKey, labelFor: (kind: KindKey) => string): string {
  return isBuiltin(kind) ? t(NEW_ENTRY_LABELS[kind]) : t('codexKind.newOf', { kind: labelFor(kind) });
}

interface NewMenuOptions {
  keys: readonly KindKey[];
  labelFor: (kind: KindKey) => string;
  onCreate: (kind: KindKey) => void;
  onCustom: () => void;
  onTemplate: () => void;
}

export function buildNewEntryMenuItems(opts: NewMenuOptions): MenuItem[] {
  return [
    ...opts.keys.map((kind) => ({
      id: kind,
      label: opts.labelFor(kind),
      testid: 'cast-new-kind',
      data: { kind },
      run: () => opts.onCreate(kind),
    })),
    {
      id: 'custom',
      label: t('codexKind.custom'),
      testid: 'cast-new-custom',
      separator: true,
      run: opts.onCustom,
    },
    {
      id: 'template',
      label: t('codex.newFromTemplate'),
      testid: 'cast-new-template',
      run: opts.onTemplate,
    },
  ];
}

interface EntryMenuOptions {
  keys: readonly KindKey[];
  labelFor: (kind: KindKey) => string;
  tintFor: (kind: KindKey) => string;
  onOpen: (id: string) => void;
  onKeepBeside?: (id: string) => void;
  onRename: (entry: CodexEntry) => void;
  onChangeKind: (id: string, kind: KindKey) => void;
  onSaveTemplate: (id: string, title: string) => void;
  onTrash: (id: string) => void;
}

export function buildEntryMenuItems(e: CodexEntry, opts: EntryMenuOptions): MenuItem[] {
  const current = entryKey(e);
  const items: MenuItem[] = [{ id: 'open', label: t('codex.open'), run: () => opts.onOpen(e.id) }];
  if (opts.onKeepBeside) {
    items.push({
      id: 'keep-beside',
      label: t('keepBeside.action'),
      testid: 'codex-keep-beside',
      run: () => opts.onKeepBeside!(e.id),
    });
  }
  items.push(
    { id: 'rename', label: t('codex.rename'), run: () => opts.onRename(e) },
    {
      kind: 'group',
      id: 'kind',
      label: t('codex.kind'),
      value: opts.labelFor(current),
      swatch: 'dot',
      choices: opts.keys.map((kind) => ({
        id: kind,
        label: opts.labelFor(kind),
        checked: kind === current,
        tint: opts.tintFor(kind),
        data: { kind },
        run: () => {
          if (kind !== current) opts.onChangeKind(e.id, kind);
        },
      })),
    },
    { id: 'template', label: t('codex.saveAsTemplate'), run: () => opts.onSaveTemplate(e.id, e.title) },
    { id: 'trash', label: t('codex.trash'), run: () => opts.onTrash(e.id), danger: true, separator: true },
  );
  return items;
}
