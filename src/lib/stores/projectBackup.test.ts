import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { KalemError, ipc, type BoardData, type ProjectInfo } from '../ipc';
import { binder } from './binder.svelte';
import { boards } from './boards.svelte';
import { conflicts } from './conflicts.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import {
  registerSketchFlush,
  registerStoryboardDraftFlush,
  resetInlineSaveState,
  settleInlineSaves,
  trackInlineSave,
} from './sketchFlush';
import { ui } from './ui.svelte';

function fakeInfo(): ProjectInfo {
  return {
    id: 'p1',
    title: 'Backup Book',
    root: '/tmp/backup-book',
    lang: 'en',
    statuses: [],
    labels: [],
    fields: [],
    plotlines: [],
    targets: { project: 0, session: 0, deadline: null, unit: 'words' },
    codex_kinds: [],
    book: {},
  } as unknown as ProjectInfo;
}

describe('projectBackup flush barrier & export/import orchestration', () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    resetInlineSaveState();
    ui.reset();
    binder.reset();
    boards.reset();
    conflicts.reset();
    project.info = fakeInfo();
    project.openContext = { instance: 'inst-1', binding: 'off' };
  });

  afterEach(async () => {
    vi.restoreAllMocks();
    if (project.info) {
      vi.spyOn(ipc, 'projectClose').mockResolvedValue(undefined);
      vi.spyOn(ipc, 'recentProjects').mockResolvedValue([]);
      await project.close();
    }
    resetInlineSaveState();
    binder.reset();
    boards.reset();
    conflicts.reset();
    ui.reset();
    project.info = null;
    project.openContext = null;
  });

  it('aborts export when inline save, storyboard draft, sketch, editor dirty, or conflict fails', async () => {
    const exportSpy = vi.spyOn(ipc, 'projectExportBackup');

    await trackInlineSave(Promise.resolve(false), 'rename:s1');
    expect(await project.exportBackup()).toBe('failed');
    expect(await settleInlineSaves()).toBe(false);
    expect(await project.exportBackup()).toBe('failed');
    expect(exportSpy).not.toHaveBeenCalled();
    await trackInlineSave(Promise.resolve(true), 'rename:s1');

    vi.spyOn(ipc, 'docSetMeta')
      .mockRejectedValueOnce(new Error('meta io'))
      .mockResolvedValueOnce({ id: 's1' } as never)
      .mockResolvedValueOnce({ id: 's1' } as never);
    expect(await binder.setMeta('s1', { synopsis: 'Unsaved' })).toBe(false);
    expect(await binder.setMeta('s1', { status: 'draft' })).toBe(true);
    expect(await binder.settleMeta()).toBe(true);
    expect(await project.exportBackup()).toBe('failed');
    expect(await project.exportBackup()).toBe('failed');
    expect(exportSpy).not.toHaveBeenCalled();
    expect(await binder.setMeta('s1', { synopsis: 'Saved' })).toBe(true);

    vi.spyOn(ipc, 'docSetMeta')
      .mockRejectedValueOnce(new Error('location io'))
      .mockResolvedValueOnce({ id: 's1' } as never)
      .mockResolvedValueOnce({ id: 's1' } as never);
    expect(await binder.setMeta('s1', { meta: { location: 'Harbour' } })).toBe(false);
    expect(await binder.setMeta('s1', { meta: { pov: 'Mara' } })).toBe(true);
    expect(await binder.settleMeta()).toBe(true);
    expect(await project.exportBackup()).toBe('failed');
    expect(await binder.setMeta('s1', { meta: { location: 'Harbour' } })).toBe(true);
    expect(await project.flushForBackup()).toBe(true);

    vi.spyOn(ipc, 'docSetMeta')
      .mockRejectedValueOnce(new Error('page target io'))
      .mockResolvedValueOnce({ id: 's1' } as never)
      .mockResolvedValueOnce({ id: 's1' } as never);
    expect(await binder.setMeta('s1', { comic: { page_target: 24 } })).toBe(false);
    expect(await binder.setMeta('s1', { comic: { first_folio: 1 } })).toBe(true);
    expect(await binder.settleMeta()).toBe(true);
    expect(await project.exportBackup()).toBe('failed');
    expect(await binder.setMeta('s1', { comic: { page_target: 24 } })).toBe(true);
    expect(await project.flushForBackup()).toBe(true);
    expect(exportSpy).not.toHaveBeenCalled();

    const offDraft = registerStoryboardDraftFlush(async () => false);
    try {
      expect(await project.exportBackup()).toBe('failed');
    } finally {
      offDraft();
    }

    const offSketch = registerSketchFlush(async () => false);
    try {
      expect(await project.exportBackup()).toBe('failed');
    } finally {
      offSketch();
    }

    vi.spyOn(editorSession, 'flushAll').mockResolvedValue(true);
    editorSession.docs['d1'] = {
      id: 'd1',
      title: 'D1',
      dirty: true,
      orphan: false,
      failures: 1,
      error: 'recovery only',
      save: 'unsaved',
    } as unknown as (typeof editorSession.docs)[string];
    try {
      expect(await project.exportBackup()).toBe('failed');
    } finally {
      delete editorSession.docs['d1'];
    }

    conflicts.list = [{ id: 'c1' }] as unknown as typeof conflicts.list;
    expect(await project.exportBackup()).toBe('failed');
    conflicts.reset();
    expect(exportSpy).not.toHaveBeenCalled();
  });

  it('fails backup barrier when board A save fails even if board B subsequently succeeds', async () => {
    boards.list = [
      { id: 'bA', name: 'A', rev: '1', nodes: 0, edges: 0, updated_at: '' },
      { id: 'bB', name: 'B', rev: '1', nodes: 0, edges: 0, updated_at: '' },
    ] as unknown as typeof boards.list;
    const savedB: BoardData = {
      info: { id: 'bB', name: 'B', rev: '2', nodes: 0, edges: 0, updated_at: '' },
      nodes: [],
      edges: [],
    } as unknown as BoardData;

    vi.spyOn(ipc, 'boardSave')
      .mockRejectedValueOnce(new Error('disk full'))
      .mockResolvedValueOnce(savedB);

    boards.current = { info: boards.list[0], nodes: [], edges: [] } as unknown as BoardData;
    const pA = boards.save([], []);
    boards.current = { info: boards.list[1], nodes: [], edges: [] } as unknown as BoardData;
    const pB = boards.save([], []);
    expect(await pA).toBe(false);
    expect(await pB).toBe(true);

    expect(await project.flushForBackup()).toBe(false);
  });

  it('drains pending plot writes cleanly under #backupPending before setting busy, and fails if plot save failed', async () => {
    let resolveBook!: (info: ProjectInfo) => void;
    vi.spyOn(ipc, 'bookSet').mockImplementationOnce(
      () => new Promise<ProjectInfo>((r) => { resolveBook = r; }),
    );
    const exportSpy = vi.spyOn(ipc, 'projectExportBackup').mockResolvedValue({ kind: 'saved' });

    const bookSave = project.setBook({ logline: 'Pending' });
    const exp = project.exportBackup();
    await new Promise((r) => setTimeout(r, 10));
    expect(project.busy).toBe(false);
    expect(await project.open('/tmp/other')).toBe(false);

    resolveBook(fakeInfo());
    expect(await bookSave).toBe(true);
    expect(await exp).toBe('saved');
    expect(exportSpy).toHaveBeenCalledWith('inst-1', expect.any(String), expect.any(String));

    vi.spyOn(ipc, 'bookSet').mockRejectedValueOnce(new Error('disk err'));
    expect(await project.setBook({ logline: 'Fail' })).toBe(false);
    expect(await project.exportBackup()).toBe('failed');
  });

  it('reports BackupTooLarge via ui.report and handles cancelled export/import cleanly', async () => {
    vi.spyOn(ipc, 'projectExportBackup')
      .mockResolvedValueOnce({ kind: 'cancelled' })
      .mockRejectedValueOnce(new KalemError('project_export_backup', 'backup_too_large', 'too big'));

    expect(await project.exportBackup()).toBe('cancelled');
    expect(ui.toasts).toHaveLength(0);

    expect(await project.exportBackup()).toBe('failed');
    expect(ui.toasts.some((toast) => toast.kind === 'error' && toast.text.includes('100 MB'))).toBe(true);

    vi.spyOn(ipc, 'projectImportBackup').mockResolvedValueOnce({ kind: 'cancelled' });
    expect(await project.importBackup()).toBe('cancelled');
  });

  it('shows a warning toast listing skipped non-Kalem root entries on export', async () => {
    vi.spyOn(ipc, 'projectExportBackup').mockResolvedValueOnce({
      kind: 'saved',
      skipped: ['notes.txt', 'extras'],
    });
    expect(await project.exportBackup()).toBe('saved');
    expect(
      ui.toasts.some((toast) => toast.kind === 'warn' && toast.text.includes('notes.txt, extras')),
    ).toBe(true);
  });
});
