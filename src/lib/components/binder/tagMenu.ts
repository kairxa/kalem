import { t } from '../../i18n';
import type { TagDef } from '../../ipc';
import { binder } from '../../stores/binder.svelte';
import { project } from '../../stores/project.svelte';
import { findTag, tagName, type TagKind } from '../../stores/tags';
import type { MenuChoice, MenuGroup } from './RowMenu.svelte';

function tagChoices(kind: TagKind, current: string | null, set: (id: string | null) => void): MenuChoice[] {
  const defs: readonly TagDef[] = (kind === 'status' ? project.info?.statuses : project.info?.labels) ?? [];
  const list = [...defs];
  const now = findTag(defs, current);
  if (now && !defs.includes(now)) list.push(now);
  return [
    ...list.map((def) => ({
      id: def.id,
      label: tagName(def, kind),
      checked: def === now,
      tint: def.color,
      run: () => set(def.id),
    })),
    { id: 'none', label: t(kind === 'status' ? 'status.none' : 'label.none'), checked: !current, run: () => set(null) },
  ];
}

export function tagGroup(id: string, kind: TagKind, current: string | null): MenuGroup {
  const def = findTag((kind === 'status' ? project.info?.statuses : project.info?.labels) ?? [], current);
  return {
    kind: 'group',
    id: kind,
    label: t(kind === 'status' ? 'binder.status' : 'binder.label'),
    value: def ? tagName(def, kind) : undefined,
    swatch: kind === 'status' ? 'dot' : 'square',
    choices: tagChoices(kind, current, (value) => void binder.setMeta(id, { [kind]: value })),
  };
}
