import { t } from '../../i18n';
import { trashedKind } from '../../codex/kinds';
import type { BinderNode } from '../../ipc';
import { binder } from '../../stores/binder.svelte';
import { codex } from '../../stores/codex.svelte';
import { history } from '../../stores/history.svelte';
import { project } from '../../stores/project.svelte';
import { ui, type ConfirmItem } from '../../stores/ui.svelte';

export const CONFIRM_MAX = 8;

function docsBelow(node: BinderNode): number {
  return node.children.reduce((n, c) => n + (c.kind === 'doc' ? 1 : 0) + docsBelow(c), 0);
}

export function confirmItem(node: BinderNode): ConfirmItem {
  const codexKind = trashedKind(node.trashed_from);
  if (codexKind) {
    return { id: node.id, kind: 'entry', title: node.title, icon: codex.iconFor(codexKind), tint: 'trash', detail: codex.labelFor(codexKind) };
  }
  if (node.kind === 'folder') {
    const n = docsBelow(node);
    return { id: node.id, kind: 'folder', title: node.title, icon: 'folder', tint: 'trash', detail: n === 1 ? t('confirm.folderWith1') : t('confirm.folderWith', { count: n }) };
  }
  return {
    id: node.id,
    kind: 'doc',
    title: node.title,
    icon: node.doc_type === 'vn' || node.doc_type === 'comic' ? 'script' : 'doc',
    tint: 'trash',
  };
}

export async function confirmTrashDelete(id: string | null): Promise<void> {
  const session = project.session;
  const trash = binder.tree?.trash ?? [];
  const nodes = id === null ? trash : trash.filter((n) => n.id === id);
  if (!nodes.length) return;
  const enabled = await history.checkEnabled();
  if (project.session !== session) return;
  const items = nodes.map(confirmItem);
  const one = nodes.length === 1 && nodes[0].kind !== 'folder';
  ui.confirm = {
    title: id === null ? t('confirm.emptyTitle') : t('confirm.deleteTitle', { title: nodes[0].title }),
    items: items.slice(0, CONFIRM_MAX),
    more: Math.max(0, items.length - CONFIRM_MAX),
    note: enabled === false ? t('confirm.noteNoHistory') : t(one ? 'confirm.noteHistory1' : 'confirm.noteHistory'),
    ok: id === null ? t('trash.empty') : t('trash.delete'),
    run: () => {
      if (project.session !== session || project.busy) return Promise.resolve(false);
      return id === null ? binder.emptyTrash() : binder.deleteForever(id);
    },
  };
}
