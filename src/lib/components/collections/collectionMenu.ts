import { t, type MessageKey } from '../../i18n';
import type { Ink } from '../../ipc';
import { collections } from '../../stores/collections.svelte';
import type { MenuGroup } from '../binder/RowMenu.svelte';

export const INKS: readonly Ink[] = ['fuji', 'ai', 'koke', 'kaki', 'kuchiba', 'akari', 'shu', 'nezumi'];

export function collectionGroup(nodeId: string): MenuGroup {
  const manual = collections.list.filter((c) => c.kind === 'manual');
  return {
    kind: 'group',
    id: 'collections',
    label: t('collections.addTo'),
    multi: true,
    swatch: 'square',
    choices: [
      ...manual.map((c) => ({
        id: c.id,
        label: c.name,
        checked: c.items.includes(nodeId),
        tint: c.color,
        run: () => void collections.toggleMember(c.id, nodeId),
      })),
      {
        id: 'new',
        label: t('collections.newWith'),
        checked: false,
        action: true,
        run: async () => {
          const id = await collections.create('manual');
          if (id) await collections.toggleMember(id, nodeId);
        },
      },
    ],
  };
}

export function colorGroup(id: string, current: Ink): MenuGroup {
  return {
    kind: 'group',
    id: 'color',
    label: t('collections.color'),
    value: t(`ink.${current}` as MessageKey),
    swatch: 'square',
    choices: INKS.map((ink) => ({
      id: ink,
      label: t(`ink.${ink}` as MessageKey),
      checked: ink === current,
      tint: ink,
      run: () => void collections.setColor(id, ink),
    })),
  };
}
