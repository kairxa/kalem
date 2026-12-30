import { ipc, type ProjectSnapshot } from '../ipc';
import { t } from '../i18n';
import { binder } from './binder.svelte';
import { conflicts } from './conflicts.svelte';
import { editorSession } from './editorSession.svelte';
import {
  dispatchInlineCommit,
  flushBoards,
  flushSketch,
  flushStoryboardDrafts,
  flushStyle,
  hasDirtyOrFailedWrite,
  settleBatch,
  settleInlineSaves,
} from './sketchFlush';
import { ui } from './ui.svelte';

export interface BackupBarrierContext {
  getSession: () => number;
  hasProject: () => boolean;
  flushPlotAndTargets: () => Promise<boolean>;
}

export interface BackupExportHooks extends BackupBarrierContext {
  getInstance: () => string | null;
  isBusy: () => boolean;
  setBusy: (busy: boolean) => void;
}

export interface BackupImportHooks {
  hasProject: () => boolean;
  adopt: (snapshot: ProjectSnapshot) => void;
  autoOpenMobileScene: () => Promise<void>;
}

export function confirmAndExportBackup(runExport: () => Promise<unknown>): void {
  ui.confirm = {
    title: t('backup.save'),
    items: [],
    more: 0,
    note: t('backup.unencryptedNote'),
    ok: t('backup.save'),
    tone: 'plain',
    run: () => runExport(),
  };
}

export async function runBackupFlushBarrier(ctx: BackupBarrierContext): Promise<boolean> {
  const session = ctx.getSession();
  await settleBatch();
  const commitOk = await dispatchInlineCommit();
  const inlineOk = await settleInlineSaves({ consume: false });
  if (!commitOk || !inlineOk) {
    await binder.settleMeta({ consume: false });
    return false;
  }
  if (!(await flushStoryboardDrafts())) return false;
  if (!(await flushSketch({ closing: false, allowDiscard: false }))) return false;
  const editorsOk = await editorSession.flushAll({ force: true });
  if (!editorsOk || hasDirtyOrFailedWrite(editorSession.docs, Object.keys(editorSession.docs))) {
    return false;
  }
  if (conflicts.list.length > 0) return false;
  if (!(await flushBoards())) return false;
  if (!(await flushStyle())) return false;
  if (!(await binder.settleMeta({ consume: false }))) return false;
  if (!(await ctx.flushPlotAndTargets())) return false;
  return ctx.getSession() === session && ctx.hasProject();
}

export async function runBackupExport(
  hooks: BackupExportHooks,
  session: number,
  instance: string,
): Promise<'saved' | 'cancelled' | 'failed'> {
  try {
    if (!(await runBackupFlushBarrier(hooks))) {
      ui.toast(t('backup.saveFirst'), 'error', { key: 'backup-op' });
      return 'failed';
    }
    if (
      hooks.getSession() !== session ||
      hooks.isBusy() ||
      !hooks.hasProject() ||
      hooks.getInstance() !== instance
    ) {
      return 'failed';
    }
    hooks.setBusy(true);
    const res = await ipc.projectExportBackup(instance, t('backup.dialogSaveTitle'), t('backup.dialogFilterLabel'));
    if (res.kind === 'cancelled') return 'cancelled';
    if (res.skipped && res.skipped.length > 0) {
      const shown = res.skipped.slice(0, 4).join(', ');
      const list = res.skipped.length > 4 ? `${shown} (+${res.skipped.length - 4})` : shown;
      ui.toast(t('backup.savedSkipped', { list }), 'warn', { key: 'backup-op' });
    } else {
      ui.toast(t('backup.saved'), 'info', { key: 'backup-op' });
    }
    return 'saved';
  } catch (e) {
    ui.report(e);
    return 'failed';
  }
}

export async function runBackupImport(
  hooks: BackupImportHooks,
): Promise<'restored' | 'cancelled' | 'failed'> {
  try {
    if (hooks.hasProject()) {
      await settleBatch();
      if (!(await flushSketch({ closing: true, allowDiscard: true }))) return 'failed';
      if (!(await flushStyle())) {
        ui.toast(t('lenses.saveFailedClose'), 'error');
        return 'failed';
      }
      if (!(await editorSession.closeAll())) return 'failed';
      await binder.settleMeta();
    }
    conflicts.beginOpen();
    const res = await ipc.projectImportBackup(
      t('backup.dialogPickZipTitle'),
      t('backup.dialogPickFolderTitle'),
      t('backup.dialogFilterLabel'),
    );
    if (res.kind === 'cancelled') return 'cancelled';
    hooks.adopt(res.snapshot);
    await hooks.autoOpenMobileScene();
    ui.toast(t('backup.restored', { title: res.snapshot.project.title }), 'info', { key: 'backup-op' });
    if (res.warning) ui.toast(t('backup.recentWarn'), 'warn', { key: 'backup-recent-warn' });
    return 'restored';
  } catch (e) {
    ui.report(e);
    return 'failed';
  } finally {
    conflicts.endOpen();
  }
}
