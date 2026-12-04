import { tick, untrack } from 'svelte';
import { t } from '../i18n';
import { sync } from '../ipc/sync';
import type { SyncRootTool } from '../ipc/types/SyncRootTool';
import { conflicts } from '../stores/conflicts.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { conflictPresentation } from './conflictCopy';
import { ts } from './i18n';

const ROOT = 'sync-open-root';
const ROOT_ERROR = 'sync-open-root-save';

export function startOpenNotices(): () => void {
  const shown = new Set<string>();
  const toastKeys = new Map<string, string>();
  let check = $state.raw<{ session: number; instance: string; key: string; tool: SyncRootTool } | null>(null);
  let compare = $state.raw<{ instance: string; id: string } | null>(null);

  function dismissRoot(): void {
    ui.dismissKey(ROOT);
    ui.dismissKey(ROOT_ERROR);
  }

  function showRoot(warning: NonNullable<typeof check>): void {
    let saving = false;
    const current = () => project.session === warning.session && project.openContext?.instance === warning.instance;
    shown.add(warning.key);
    ui.toast(ts('sync.root.open', { tool: ts(`sync.books.tool.${warning.tool}`) }), 'warn', {
      key: ROOT, ms: 0,
      onDismiss: (hadFocus) => {
        ui.dismissKey(ROOT_ERROR);
        if (hadFocus) void tick().then(() => {
          if (!ui.modalOpen() && document.activeElement === document.body) ui.focusView?.();
        });
      },
      action: {
        label: ts('sync.root.suppress'),
        keepOpen: true,
        async run() {
          if (!current() || saving || ui.modalOpen()) return;
          saving = true;
          try {
            const result = await sync.syncRootWarning(warning.instance, true);
            if (!current()) return;
            if (result.open.instance === warning.instance && result.suppressed) dismissRoot();
            else ui.toast(ts('sync.root.saveFailed'), 'warn', { key: ROOT_ERROR });
          } catch {
            if (current()) ui.toast(ts('sync.root.saveFailed'), 'warn', { key: ROOT_ERROR });
          } finally {
            saving = false;
          }
        },
      },
    });
  }

  const dispose = $effect.root(() => {
    $effect(() => { conflicts.presentation = conflictPresentation(); });
    $effect(() => {
      const session = project.session;
      const open = project.openContext;
      untrack(() => {
        const { root, id } = project.info ?? {};
        dismissRoot();
        check = null;
        if (!root || !id || open?.binding !== 'matching_on') return;
        const key = JSON.stringify([root, id]);
        if (shown.has(key)) return;
        const instance = open.instance;
        void Promise.all([sync.syncRootCheck(root), sync.syncRootWarning(instance)]).then(([result, warning]) => {
          if (result && !warning.suppressed && warning.open.instance === instance &&
            project.session === session && project.openContext?.instance === instance) {
            check = { session, instance, key, tool: result.tool };
          }
        }).catch(() => {});
      });
    });
    $effect(() => {
      const warning = check;
      if (!warning || ui.modalOpen() || project.busy || project.session !== warning.session) return;
      untrack(() => {
        if (!shown.has(warning.key)) showRoot(warning);
      });
    });

    $effect(() => {
      project.session;
      untrack(() => {
        for (const key of toastKeys.values()) ui.dismissKey(key);
        toastKeys.clear();
        compare = null;
      });
    });
    $effect(() => {
      const instance = project.openContext?.instance;
      const unread = conflicts.list.filter((row) => row.notice_unread);
      const blocked = project.busy || ui.modalOpen();
      untrack(() => {
        for (const [id, key] of toastKeys) {
          if (unread.some((row) => row.id === id)) continue;
          ui.dismissKey(key);
          toastKeys.delete(id);
        }
        if (!instance || blocked) return;
        for (const row of unread) {
          if (toastKeys.has(row.id)) continue;
          if (row.source === 'kalem') continue;
          const path = row.path.replaceAll('\\', '/').toLowerCase();
          if (path.startsWith('.kalem/') || path === 'kalem.yaml' || path === 'collections.yaml') continue;
          const message = row.source === 'kalem-sync' && row.cause === 'clash' && row.owner === 'other' ? 'sync.conflict.clash' :
            row.owner === 'earlier_local' && row.cause === 'history_fallback' ? 'sync.conflict.earlierSaved' : 'sync.conflict.saved';
          const key = `sync-conflict:${instance}:${row.id}`;
          toastKeys.set(row.id, key);
          ui.toast(ts(message, { title: row.title }), 'warn', {
            key, ms: 0,
            onClose: () => { void conflicts.acknowledge(row.id, instance); },
            action: { label: t('toast.conflictCompare'), keepOpen: true, run: () => { compare = { instance, id: row.id }; } },
          });
        }
      });
    });
    $effect(() => {
      const selection = compare;
      if (!selection || ui.modalOpen() || project.busy || project.openContext?.instance !== selection.instance) return;
      untrack(() => {
        compare = null;
        ui.openConflict?.(selection.id, selection.instance);
      });
    });
  });
  return () => {
    dispose();
    dismissRoot();
    for (const key of toastKeys.values()) ui.dismissKey(key);
    conflicts.presentation = null;
  };
}
