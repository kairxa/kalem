import { isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { t } from '../i18n';
import {
  onAssetsChanged,
  onCodexChanged,
  onCollectionsChanged,
  onCommitted,
  onExternalChange,
  onMentionsUpdated,
  onProjectReloaded,
  onResearchChanged,
  onRevisionsChanged,
  onStyleChanged,
  onSyncConflict,
  onConflictArrival,
  type ExternalChange,
} from '../ipc';
import { assets } from './assets.svelte';
import { binder } from './binder.svelte';
import { BlurCheckpoint } from './checkpoint';
import { codex } from './codex.svelte';
import { collections } from './collections.svelte';
import { conflicts } from './conflicts.svelte';
import { craftLenses } from './craftLenses.svelte';
import { cuttings } from './cuttings.svelte';
import { history } from './history.svelte';
import { keepBeside } from './keepBeside.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { research } from './research.svelte';
import { revision } from './revision.svelte';
import { search } from './search.svelte';
import { ui } from './ui.svelte';
import {
  acquireBatchTeardownLock,
  flushSketch,
  flushStoryboardDrafts,
  flushStyle,
  hasActiveBatch,
  hasSketchFlush,
  hasStoryboardDraftFlush,
  settleBatch,
  type SketchFlushOptions,
} from './sketchFlush';
import { stats } from './stats.svelte';

async function handleExternalChange(change: ExternalChange): Promise<void> {
  if (change.kind === 'tree_changed') await binder.refresh();
  else await editorSession.external(change);
  keepBeside.bumpReload();
  stats.refreshSoon();
}

export async function flushDrafts(opts?: SketchFlushOptions): Promise<boolean> {
  if (hasStoryboardDraftFlush()) {
    await flushStoryboardDrafts();
  }
  let sketchOk = true;
  if (hasSketchFlush()) {
    try {
      sketchOk = await flushSketch(opts);
    } catch {
      sketchOk = false;
    }
  }
  const el = document.activeElement;
  if (el instanceof HTMLElement && el !== document.body) el.blur();
  await binder.settleMeta();
  return sketchOk;
}

const blurCheckpoint = new BlurCheckpoint(() => !!project.info);

const closeHooks = new Set<() => void>();

export function onAppClose(hook: () => void): () => void {
  closeHooks.add(hook);
  return () => {
    closeHooks.delete(hook);
  };
}

// adr:frontend-and-tooling-quirks
export async function handleCloseRequest(win: { destroy: () => Promise<void> }): Promise<void> {
  const release = acquireBatchTeardownLock();
  try {
    if (hasActiveBatch()) await settleBatch();
    if (!(await flushDrafts({ closing: true, allowDiscard: true }))) return;
    if (!(await flushStyle())) {
      ui.toast(t('lenses.saveFailedClose'), 'error');
      return;
    }
    if (await editorSession.closeAll()) {
      for (const hook of [...closeHooks]) {
        try {
          hook();
        } catch {
        }
      }
      await win.destroy();
    }
  } finally {
    release();
  }
}

export async function connectBackend(): Promise<() => void> {
  const offs: Array<() => void> = [];
  const flush = () => {
    void flushSketch();
    void editorSession.flushAll();
    blurCheckpoint.blur();
  };
  const back = () => blurCheckpoint.cancel();
  offs.push(editorSession.onSaved((id) => search.onSaved(id)));
  window.addEventListener('blur', flush);
  window.addEventListener('focus', back);
  offs.push(() => {
    window.removeEventListener('blur', flush);
    window.removeEventListener('focus', back);
    blurCheckpoint.cancel();
  });

  try {
    offs.push(await onExternalChange((c) => void handleExternalChange(c)));
    offs.push(await onProjectReloaded((s) => {
      project.reload(s);
      keepBeside.bumpReload();
      if (cuttings.open) void cuttings.refresh();
    }));
    offs.push(await onCollectionsChanged((list) => collections.replace(list)));
    offs.push(
      await onCommitted((c) => {
        history.onCommitted();
        search.onCommitted(c.version);
      }),
    );
    offs.push(await onSyncConflict((list) => conflicts.legacyArrival(list)));
    offs.push(await onConflictArrival((event) => conflicts.arrive(event)));
    offs.push(await onCodexChanged((list) => {
      codex.replace(list);
      keepBeside.bumpReload();
    }));
    offs.push(await onMentionsUpdated((u) => codex.onMentionsUpdated(u.entries)));
    offs.push(await onAssetsChanged((list) => assets.replace(list)));
    offs.push(await onRevisionsChanged((status) => revision.replace(status)));
    offs.push(await onResearchChanged((listing) => {
      void research.replace(listing.items);
      keepBeside.bumpReload();
    }));
    offs.push(await onStyleChanged(() => void craftLenses.onExternalStyleChanged()));
  } catch (e) {
    console.warn('[kalem] events unavailable', e);
  }

  if (isTauri()) {
    const win = getCurrentWindow();
    const off = await win.onCloseRequested(async (event) => {
      event.preventDefault();
      await handleCloseRequest(win);
    });
    offs.push(off);
  }
  return () => offs.forEach((off) => off());
}
