import { t } from '../i18n';
import type { BinderNode } from '../ipc';
import { confirmItem } from '../components/binder/trashConfirm';
import { subtreeIds } from '../stores/tree';
import { binder } from '../stores/binder.svelte';
import { codex } from '../stores/codex.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';

const TRASH_UNDO_MS = 9000;

interface UndoSpec {
  session: number;
  rootId: string;
  title: string;
  prevActiveId: string | null;
  nav: number;
  isCodex: boolean;
}

function emitTrashUndo(spec: UndoSpec): void {
  let undoing = false;
  const runUndo = async () => {
    if (undoing) return;
    undoing = true;
    try {
      if (project.session !== spec.session || project.busy) return;
      if (!binder.tree?.trash.some((n) => n.id === spec.rootId)) return;
      const restored = await binder.restore(spec.rootId);
      if (
        !restored ||
        project.session !== spec.session ||
        !spec.prevActiveId ||
        editorSession.activeId ||
        editorSession.openingId !== null ||
        editorSession.openSeq !== spec.nav
      ) {
        return;
      }
      const live = spec.isCodex
        ? !!codex.find(spec.prevActiveId)
        : (() => {
            const hit = binder.find(spec.prevActiveId);
            return !!hit && !hit.inTrash && hit.node.kind === 'doc';
          })();
      if (!live) return;
      await editorSession.open(spec.prevActiveId, {
        shouldApply: () => project.session === spec.session && !editorSession.activeId,
      });
      if (!spec.isCodex && project.session === spec.session && editorSession.activeId === spec.prevActiveId) {
        binder.selectedId = spec.prevActiveId;
      }
    } finally {
      undoing = false;
    }
  };
  ui.toast(t('toast.trashed', { title: spec.title }), 'info', {
    key: `trash-undo:${spec.rootId}`,
    ms: TRASH_UNDO_MS,
    action: {
      label: t('toast.undo'),
      run: () => void runUndo(),
    },
  });
}

export async function trashBinderWithUndo(id: string): Promise<boolean> {
  const hit = binder.find(id);
  if (!hit || hit.inTrash) return false;
  const title = hit.node.title;
  const session = project.session;
  const active = editorSession.activeId;
  const prevActiveId = active && subtreeIds(hit.node).includes(active) ? active : null;
  const ok = await binder.trash(id);
  if (!ok || project.session !== session) return false;
  emitTrashUndo({ session, rootId: id, title, prevActiveId, nav: editorSession.openSeq, isCodex: false });
  return true;
}

export async function trashCodexWithUndo(id: string): Promise<boolean> {
  const entry = codex.find(id);
  if (!entry) return false;
  const title = entry.title;
  const session = project.session;
  const prevActiveId = editorSession.activeId === id ? id : null;
  const ok = await codex.trash(id);
  if (!ok || project.session !== session) return false;
  emitTrashUndo({ session, rootId: id, title, prevActiveId, nav: editorSession.openSeq, isCodex: true });
  return true;
}

export function confirmTrashFolder(node: BinderNode, afterRun?: () => void, onRefuse?: () => void): void {
  const session = project.session;
  const item = confirmItem(node);
  let trashed = false;
  ui.confirm = {
    title: t('confirm.trashFolderTitle', { title: node.title }),
    items: [item],
    more: 0,
    note: t('confirm.trashFolderNote'),
    ok: t('binder.moveToTrash'),
    tone: 'danger',
    run: async () => {
      if (project.session !== session || project.busy) return false;
      trashed = await trashBinderWithUndo(node.id);
      return trashed;
    },
    afterRun:
      afterRun || onRefuse
        ? () => {
            if (project.session !== session) return;
            if (trashed) afterRun?.();
            else onRefuse?.();
          }
        : undefined,
  };
}
