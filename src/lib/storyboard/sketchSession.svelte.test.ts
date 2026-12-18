import { clearMocks } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ipc, KalemError } from '../ipc';
import { installHideFlush } from '../mobile/lifecycle';
import { flushDrafts, handleCloseRequest } from '../stores/backend';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { flushSketch, registerSketchFlush, registerSyncPendingProbe } from '../stores/sketchFlush';
import { ui } from '../stores/ui.svelte';
import { TestBackend } from '../test/mock-adapter';
import { update } from '../update/update.svelte';
import { parseStoryboard } from './ast';
import { newItemId } from './sketch';
import { fingerprintBlock, SketchSession } from './sketchSession.svelte';
import { storyboardStore } from './store.svelte';

let backend: TestBackend;

function makeStroke(x: number) {
  return {
    kind: 'add_stroke' as const,
    stroke: {
      id: newItemId('s'),
      layer: 'ink' as const,
      color: 'black' as const,
      size: 'med' as const,
      pts: [[x, 200, 128], [x + 40, 220, 180]] as [number, number, number][],
    },
  };
}

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  storyboardStore.reset();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  editorSession.reset();
  binder.reset();
  storyboardStore.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

async function setupComicDoc(body: string): Promise<{ docId: string; docPath: string }> {
  const created = await ipc.nodeCreate('ch1', 'doc', 'Comic Ch1', null, null, { doc_type: 'comic' });
  binder.setTree(created.tree);
  const found = binder.find(created.id);
  expect(found).toBeTruthy();
  await binder.select(created.id);
  const ok = await editorSession.edit(
    created.id,
    (state) => ({ changes: { from: 0, to: state.doc.length, insert: body } }),
    () => true,
  );
  expect(ok).toBe(true);
  await editorSession.flush(created.id, { force: true });
  return { docId: created.id, docPath: found!.node.path };
}

describe('SketchSession state machine', () => {
  it('lazy-creates on first stroke, leaves zero files when closed empty, and serializes single-flight saves', async () => {
    const { docId, docPath } = await setupComicDoc('## Page\n\n### Panel\nHello.\n');
    const session = new SketchSession();

    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: null,
      existingUnderlayRaw: null,
    });
    expect(session.status).toBe('ready');
    expect(session.relPath).toBeNull();
    expect(await session.flush()).toBe(true);
    expect(backend.callsOf('storyboard_sketch_create')).toHaveLength(0);

    session.commitCommand(makeStroke(120));
    session.commitCommand(makeStroke(240));
    const [r1, r2] = await Promise.all([session.flush(), session.flush()]);
    expect(r1).toBe(true);
    expect(r2).toBe(true);
    expect(backend.callsOf('storyboard_sketch_create')).toHaveLength(1);
    expect(session.relPath).toMatch(/^_assets\/roughs\/sk-[0-9a-f]{12}\.ksketch\.json$/);
    expect(session.dirty).toBe(false);
    expect(session.liveConflict).toBe(false);

    const parsed = parseStoryboard(editorSession.bodyOf(docId) ?? '');
    expect(parsed.blocks[0].rough?.path).toContain('.ksketch.json');
    session.dispose();
  });

  it('keeps strokes in memory and reports error when relink editorSession.edit returns false', async () => {
    const { docId, docPath } = await setupComicDoc('## Page\n\n### Panel\nHi.\n');
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: null,
      existingUnderlayRaw: null,
    });

    vi.spyOn(editorSession, 'edit').mockResolvedValueOnce(false);
    session.commitCommand(makeStroke(100));
    expect(await session.flush()).toBe(false);
    expect(session.errorMessage).toBeTruthy();
    expect(session.doc?.strokes).toHaveLength(1);
    expect(session.dirty).toBe(true);
    session.dispose();
  });

  it('clones on first write when ref_count > 1 and relinks only current page', async () => {
    const created = await ipc.storyboardSketchCreate('page', 'manga_b5');
    const relLink = `../${created.rel_path}`;
    const { docId, docPath } = await setupComicDoc(
      `## Page — One\n![rough](${relLink})\n\n### Panel\nA.\n\n## Page — Two\n![rough](${relLink})\n\n### Panel\nB.\n`,
    );
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: relLink,
      existingUnderlayRaw: null,
    });
    expect(session.refCount).toBe(2);

    session.commitCommand(makeStroke(150));
    expect(await session.flush()).toBe(true);
    expect(session.relPath).not.toBe(created.rel_path);
    expect(session.refCount).toBe(1);

    const parsed = parseStoryboard(editorSession.bodyOf(docId) ?? '');
    expect(parsed.blocks[0].rough?.path).not.toBe(relLink);
    expect(parsed.blocks[1].rough?.path).toBe(relLink);
    session.dispose();
  });

  it('handles Missing sketch state (Sync waiting vs Remove link / Start new)', async () => {
    const missingLink = '../_assets/roughs/sk-000000000099.ksketch.json';
    const { docId, docPath } = await setupComicDoc(`## Page\n![rough](${missingLink})\n\n### Panel\nA.\n`);
    const session = new SketchSession();

    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: missingLink,
      existingUnderlayRaw: null,
    });
    expect(session.status).toBe('missing');
    expect(session.isSyncWaiting).toBe(false);
    expect(backend.callsOf('storyboard_sketch_create')).toHaveLength(0);

    let pending = true;
    const offProbe = registerSyncPendingProbe(() => pending);
    expect(session.isSyncWaiting).toBe(true);

    pending = false;
    expect(session.isSyncWaiting).toBe(false);
    offProbe();
    session.startNewAfterMissing();
    expect(session.status).toBe('ready');
    expect(session.relPath).toBeNull();
    session.dispose();
  });

  it('writes recovery on Error::Conflict, deduplicates recovery, and resolves live combine', async () => {
    const created = await ipc.storyboardSketchCreate('page', 'manga_b5');
    const relLink = `../${created.rel_path}`;
    const { docId, docPath } = await setupComicDoc(`## Page\n![rough](${relLink})\n\n### Panel\nA.\n`);
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: relLink,
      existingUnderlayRaw: null,
    });

    const remoteDoc = {
      ...created.sketch,
      strokes: [
        {
          id: 's-0194f1a2b300111111111111',
          layer: 'rough' as const,
          color: 'blue' as const,
          size: 'med' as const,
          pts: [[300, 300, 128]] as [number, number, number][],
        },
      ],
    };
    backend.mock.externalSketchEdit(created.rel_path, remoteDoc);

    session.commitCommand(makeStroke(120));
    expect(await session.flush()).toBe(true);
    expect(session.liveConflict).toBe(true);
    expect(backend.callsOf('storyboard_sketch_keep_recovery')).toHaveLength(1);

    expect(await session.flush()).toBe(true);
    expect(backend.callsOf('storyboard_sketch_keep_recovery')).toHaveLength(1);

    expect(await session.resolveLive('combine')).toBe(true);
    expect(session.liveConflict).toBe(false);
    expect(session.doc?.strokes).toHaveLength(2);
    session.dispose();
  });

  it('enforces #discardUntil second-close escape when both save and recovery fail, but refuses update.restart', async () => {
    const created = await ipc.storyboardSketchCreate('page', 'manga_b5');
    const relLink = `../${created.rel_path}`;
    const { docId, docPath } = await setupComicDoc(`## Page\n![rough](${relLink})\n\n### Panel\nA.\n`);
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: relLink,
      existingUnderlayRaw: null,
    });

    vi.spyOn(ipc, 'storyboardSketchSave').mockRejectedValue(
      new KalemError('storyboard_sketch_save', 'io', 'disk full'),
    );
    vi.spyOn(ipc, 'storyboardSketchKeepRecovery').mockRejectedValue(
      new KalemError('storyboard_sketch_keep_recovery', 'io', 'disk full'),
    );

    session.commitCommand(makeStroke(200));

    expect(await flushSketch({ closing: false, allowDiscard: false })).toBe(false);
    expect(await flushSketch({ closing: true, allowDiscard: false })).toBe(false);

    const refused: string[] = [];
    expect(
      await flushSketch({
        closing: true,
        allowDiscard: true,
        onCloseRefused: (m) => refused.push(m),
      }),
    ).toBe(false);
    expect(refused).toHaveLength(1);

    expect(await flushSketch({ closing: true, allowDiscard: true })).toBe(true);
    session.dispose();
  });

  it('refuses close when a newer stroke arrives during the final deferred recovery await', async () => {
    const created = await ipc.storyboardSketchCreate('page', 'manga_b5');
    const relLink = `../${created.rel_path}`;
    const { docId, docPath } = await setupComicDoc(`## Page\n![rough](${relLink})\n\n### Panel\nA.\n`);
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: relLink,
      existingUnderlayRaw: null,
    });

    vi.spyOn(ipc, 'storyboardSketchSave').mockRejectedValue(
      new KalemError('storyboard_sketch_save', 'io', 'disk full'),
    );

    let releaseRecovery!: () => void;
    let rejectFinalRecovery!: () => void;
    let recoveryCall = 0;
    const realRecovery = ipc.storyboardSketchKeepRecovery.bind(ipc);
    vi.spyOn(ipc, 'storyboardSketchKeepRecovery').mockImplementation((path, doc) => {
      recoveryCall += 1;
      if (recoveryCall === 1) {
        return Promise.reject(new KalemError('storyboard_sketch_keep_recovery', 'io', 'busy'));
      }
      if (recoveryCall === 2) {
        return new Promise((resolve, reject) => {
          releaseRecovery = () => {
            void realRecovery(path, doc).then(resolve, reject);
          };
        });
      }
      if (recoveryCall === 3 || recoveryCall === 4) {
        return Promise.reject(new KalemError('storyboard_sketch_keep_recovery', 'io', 'disk full'));
      }
      if (recoveryCall === 5) {
        return Promise.reject(new KalemError('storyboard_sketch_keep_recovery', 'io', 'disk full'));
      }
      if (recoveryCall === 6) {
        return new Promise((_, reject) => {
          rejectFinalRecovery = () => reject(new KalemError('storyboard_sketch_keep_recovery', 'io', 'disk full'));
        });
      }
      return Promise.reject(new KalemError('storyboard_sketch_keep_recovery', 'io', 'disk full'));
    });

    session.commitCommand(makeStroke(120));
    const closeRecovery = session.flush({ closing: true, allowDiscard: true });
    await vi.waitFor(() => expect(recoveryCall).toBe(2));
    session.commitCommand(makeStroke(240));
    releaseRecovery();
    expect(await closeRecovery).toBe(false);

    expect(await session.flush({ closing: true, allowDiscard: true })).toBe(false);
    expect(recoveryCall).toBe(4);

    const closeDiscard = session.flush({ closing: true, allowDiscard: true });
    await vi.waitFor(() => expect(recoveryCall).toBe(6));
    session.commitCommand(makeStroke(360));
    rejectFinalRecovery();
    expect(await closeDiscard).toBe(false);

    session.dispose();
  });

  it('reloads cleanly on external ASSETS_CHANGED when clean and resolves .kalem/conflicts/ copy via combine', async () => {
    const { emit } = await import('@tauri-apps/api/event');
    const { events } = await import('../ipc');
    const created = await ipc.storyboardSketchCreate('page', 'manga_b5');
    const relLink = `../${created.rel_path}`;
    const { docId, docPath } = await setupComicDoc(`## Page\n![rough](${relLink})\n\n### Panel\nA.\n`);
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: relLink,
      existingUnderlayRaw: null,
    });

    const updated = {
      ...created.sketch,
      strokes: [
        {
          id: 's-0194f1a2b300aaaaaaaaaaaa',
          layer: 'rough' as const,
          color: 'blue' as const,
          size: 'med' as const,
          pts: [[120, 140, 128]] as [number, number, number][],
        },
      ],
    };
    backend.mock.externalSketchEdit(created.rel_path, updated);
    await emit(events.ASSETS_CHANGED, []);
    await vi.waitFor(() => expect(session.doc?.strokes).toHaveLength(1));

    const theirs = {
      ...created.sketch,
      strokes: [
        {
          id: 's-0194f1a2b300bbbbbbbbbbbb',
          layer: 'ink' as const,
          color: 'black' as const,
          size: 'bold' as const,
          pts: [[400, 500, 200]] as [number, number, number][],
        },
      ],
    };
    const conflict = backend.mock.plantSketchConflict(created.rel_path, theirs);
    expect(conflict).not.toBeNull();
    await emit(events.ASSETS_CHANGED, []);
    await vi.waitFor(() => expect(session.conflictCopies).toHaveLength(1));

    expect(await session.resolveConflictCopy(session.conflictCopies[0].id, 'combine')).toBe(true);
    expect(session.conflictCopies).toHaveLength(0);
    expect(session.doc?.strokes).toHaveLength(2);
    session.dispose();
  });

  it('reuses pending created sketch on relink retry, flushes on unmount, and awaits closing flush on reopen', async () => {
    const { docId, docPath } = await setupComicDoc('## Page — Intro\n\n### Panel\nFirst.\n');
    const parsed0 = parseStoryboard(editorSession.bodyOf(docId) ?? '');
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: null,
      existingUnderlayRaw: null,
      blockFingerprint: fingerprintBlock(parsed0.blocks[0]),
    });

    const editSpy = vi.spyOn(editorSession, 'edit').mockResolvedValueOnce(false);
    session.commitCommand(makeStroke(100));
    expect(await session.flush({ closing: true, allowDiscard: true })).toBe(false);
    expect(backend.callsOf('storyboard_sketch_create')).toHaveLength(1);
    expect(session.dirty).toBe(true);

    editSpy.mockRestore();
    expect(await session.flush()).toBe(true);
    expect(backend.callsOf('storyboard_sketch_create')).toHaveLength(1);
    const relLink = parseStoryboard(editorSession.bodyOf(docId) ?? '').blocks[0].rough?.path ?? null;
    expect(relLink).toBeTruthy();

    session.commitCommand(makeStroke(260));
    expect(session.dirty).toBe(true);
    session.dispose();

    const session2 = new SketchSession();
    await session2.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: relLink,
      existingUnderlayRaw: null,
    });
    expect(session2.doc?.strokes).toHaveLength(2);
    session2.dispose();
  });

  it('refuses blank-page lazy attach when blockFingerprint shifted before save', async () => {
    const { docId, docPath } = await setupComicDoc('## Page — Original\n\n### Panel\nOriginal text.\n');
    const parsed0 = parseStoryboard(editorSession.bodyOf(docId) ?? '');
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: null,
      existingUnderlayRaw: null,
      blockFingerprint: fingerprintBlock(parsed0.blocks[0]),
    });

    await editorSession.edit(
      docId,
      (state) => ({
        changes: {
          from: 0,
          to: state.doc.length,
          insert: '## Page — Inserted\n\n### Panel\nNew page.\n\n## Page — Original\n\n### Panel\nOriginal text.\n',
        },
      }),
      () => true,
    );

    session.commitCommand(makeStroke(120));
    expect(await session.flush()).toBe(false);
    expect(backend.callsOf('storyboard_sketch_create')).toHaveLength(0);
    expect(session.errorMessage).toBeTruthy();
    session.dispose();
  });

  it('recovers from missing state when Sync delivers the sketch file, blocks edits while resolving, and combines recovery copies', async () => {
    const { emit } = await import('@tauri-apps/api/event');
    const { events } = await import('../ipc');
    const missingLink = '../_assets/roughs/sk-0000000000ab.ksketch.json';
    const { docId, docPath } = await setupComicDoc(`## Page\n![rough](${missingLink})\n\n### Panel\nA.\n`);
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: missingLink,
      existingUnderlayRaw: null,
    });
    expect(session.status).toBe('missing');

    const delivered = await ipc.storyboardSketchCreate('page', 'manga_b5');
    const deliveredDoc = {
      ...delivered.sketch,
      id: 'sk-0000000000ab',
      strokes: [
        {
          id: 's-0194f1a2b300cccccccccccc',
          layer: 'rough' as const,
          color: 'blue' as const,
          size: 'med' as const,
          pts: [[100, 100, 128]] as [number, number, number][],
        },
      ],
    };
    backend.mock.externalSketchEdit('_assets/roughs/sk-0000000000ab.ksketch.json', deliveredDoc);
    await emit(events.ASSETS_CHANGED, []);
    await vi.waitFor(() => expect(session.status).toBe('ready'));
    expect(session.doc?.strokes).toHaveLength(1);

    const recDoc = {
      ...deliveredDoc,
      strokes: [
        {
          id: 's-0194f1a2b300dddddddddddd',
          layer: 'ink' as const,
          color: 'red' as const,
          size: 'bold' as const,
          pts: [[220, 220, 180]] as [number, number, number][],
        },
      ],
    };
    const savedRec = await ipc.storyboardSketchKeepRecovery(
      '_assets/roughs/sk-0000000000ab.ksketch.json',
      recDoc,
    );
    const recName = savedRec.split('/').pop()!;
    await emit(events.ASSETS_CHANGED, []);
    await vi.waitFor(() => expect(session.recoveryCopies).toHaveLength(1));

    let resolveDeferred: (() => void) | null = null;
    const origCombineRec = ipc.storyboardSketchCombineRecovery.bind(ipc);
    vi.spyOn(ipc, 'storyboardSketchCombineRecovery').mockImplementationOnce(
      async (rel, name, local) => {
        await new Promise<void>((r) => {
          resolveDeferred = r;
        });
        return origCombineRec(rel, name, local);
      },
    );

    const combinePromise = session.combineRecovery(recName);
    expect(session.resolving).toBe(true);
    expect(session.commitCommand(makeStroke(500))).toBe(false);
    await vi.waitFor(() => expect(resolveDeferred).not.toBeNull());
    resolveDeferred!();
    expect(await combinePromise).toBe(true);
    expect(session.resolving).toBe(false);
    expect(session.recoveryCopies).toHaveLength(0);
    expect(session.doc?.strokes).toHaveLength(2);
    session.dispose();
  });

  it('keeps untouched blank-page toggles clean and prevents clearUnderlay desync when relink fails', async () => {
    const { docId, docPath } = await setupComicDoc('## Page\n\n### Panel\nHi.\n');
    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: null,
      existingUnderlayRaw: null,
      initialUnderlayRel: '_assets/roughs/p01-aaaaaaaaaaaa.jpg',
    });

    session.toggleLayerVisible('rough');
    session.setLayerOpacity('rough', 50);
    session.toggleUnderlayVisible();
    session.setUnderlayOpacity(40);
    expect(await session.clearUnderlay()).toBe(true);
    expect(session.dirty).toBe(false);
    expect(await session.flush()).toBe(true);
    expect(backend.callsOf('storyboard_sketch_create')).toHaveLength(0);
    session.dispose();

    const created = await ipc.storyboardSketchCreate('page', 'manga_b5', 'p01-aaaaaaaaaaaa.jpg');
    const relLink = `../${created.rel_path}`;
    const doc2 = await setupComicDoc(
      `## Page\n![rough](${relLink})\n![rough underlay](../_assets/roughs/p01-aaaaaaaaaaaa.jpg)\n\n### Panel\nA.\n`,
    );
    const session2 = new SketchSession();
    await session2.open({
      docId: doc2.docId,
      docPath: doc2.docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: relLink,
      existingUnderlayRaw: '../_assets/roughs/p01-aaaaaaaaaaaa.jpg',
    });
    vi.spyOn(editorSession, 'edit').mockResolvedValueOnce(false);
    expect(await session2.clearUnderlay()).toBe(false);
    expect(session2.doc?.underlay).toBe('p01-aaaaaaaaaaaa.jpg');
    expect(session2.errorMessage).toBeTruthy();
    session2.dispose();
  });

  it('opens sketchPrompt with missing: true when a JPG rough link is missing on disk', async () => {
    const { docId, docPath } = await setupComicDoc(
      '## Page\n![rough](../_assets/roughs/missing-1234567890ab.jpg)\n\n### Panel\nA.\n',
    );
    storyboardStore.requestSketchForBlock(
      docId,
      docPath,
      0,
      'manga',
      '../_assets/roughs/missing-1234567890ab.jpg',
    );
    expect(storyboardStore.sketchPrompt).not.toBeNull();
    expect(storyboardStore.sketchPrompt?.missing).toBe(true);
    expect(storyboardStore.sketchTarget).toBeNull();
  });

  it('preserves strokes without double-cloning when dispose interrupts mid-editorSession.edit on blank and shared sketches', async () => {
    const blank = await setupComicDoc('## Page — Blank\n\n### Panel\nA.\n');
    const sBlank = new SketchSession();
    await sBlank.open({
      docId: blank.docId,
      docPath: blank.docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: null,
      existingUnderlayRaw: null,
    });

    const origEdit = editorSession.edit.bind(editorSession);
    let releaseBlankEdit: (() => void) | null = null;
    vi.spyOn(editorSession, 'edit').mockImplementationOnce(async (id, fn, guard) => {
      await new Promise<void>((r) => {
        releaseBlankEdit = r;
      });
      return origEdit(id, fn, guard);
    });

    sBlank.commitCommand(makeStroke(180));
    const blankFlush = sBlank.flush();
    await vi.waitFor(() => expect(releaseBlankEdit).not.toBeNull());
    sBlank.dispose();
    releaseBlankEdit!();
    await blankFlush;

    const blankLink = parseStoryboard(editorSession.bodyOf(blank.docId) ?? '').blocks[0].rough?.path ?? null;
    expect(blankLink).toBeTruthy();
    const sBlankReopen = new SketchSession();
    await sBlankReopen.open({
      docId: blank.docId,
      docPath: blank.docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: blankLink,
      existingUnderlayRaw: null,
    });
    expect(sBlankReopen.status).toBe('ready');
    expect(sBlankReopen.doc?.strokes).toHaveLength(1);
    sBlankReopen.dispose();

    const shared = await ipc.storyboardSketchCreate('page', 'manga_b5');
    const sharedLink = `../${shared.rel_path}`;
    const sharedDoc = await setupComicDoc(
      `## Page — One\n![rough](${sharedLink})\n\n### Panel\nA.\n\n## Page — Two\n![rough](${sharedLink})\n\n### Panel\nB.\n`,
    );
    const createsBefore = backend.callsOf('storyboard_sketch_create').length;
    const sShared = new SketchSession();
    await sShared.open({
      docId: sharedDoc.docId,
      docPath: sharedDoc.docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: sharedLink,
      existingUnderlayRaw: null,
    });
    expect(sShared.refCount).toBe(2);

    let releaseSharedEdit: (() => void) | null = null;
    vi.spyOn(editorSession, 'edit').mockImplementationOnce(async (id, fn, guard) => {
      await new Promise<void>((r) => {
        releaseSharedEdit = r;
      });
      return origEdit(id, fn, guard);
    });

    sShared.commitCommand(makeStroke(320));
    const sharedFlush = sShared.flush();
    await vi.waitFor(() => expect(releaseSharedEdit).not.toBeNull());
    sShared.dispose();
    releaseSharedEdit!();
    await sharedFlush;

    const sharedParsed = parseStoryboard(editorSession.bodyOf(sharedDoc.docId) ?? '');
    const forkedLink = sharedParsed.blocks[0].rough?.path ?? null;
    expect(forkedLink).toBeTruthy();
    expect(forkedLink).not.toBe(sharedLink);
    expect(sharedParsed.blocks[1].rough?.path).toBe(sharedLink);
    expect(backend.callsOf('storyboard_sketch_create').length - createsBefore).toBe(1);

    const sSharedReopen = new SketchSession();
    await sSharedReopen.open({
      docId: sharedDoc.docId,
      docPath: sharedDoc.docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: forkedLink,
      existingUnderlayRaw: null,
    });
    expect(sSharedReopen.status).toBe('ready');
    expect(sSharedReopen.doc?.strokes).toHaveLength(1);
    sSharedReopen.dispose();
  });

  it('transitions from missing to ready when combineRecovery restores a missing sketch', async () => {
    const missingRel = '_assets/roughs/sk-0000000000cd.ksketch.json';
    const missingLink = `../${missingRel}`;
    const { docId, docPath } = await setupComicDoc(`## Page\n![rough](${missingLink})\n\n### Panel\nA.\n`);
    const sample = await ipc.storyboardSketchCreate('page', 'manga_b5');
    const recSaved = await ipc.storyboardSketchKeepRecovery(missingRel, {
      ...sample.sketch,
      id: 'sk-0000000000cd',
      strokes: [
        {
          id: 's-0194f1a2b300eeeeeeeeeeee',
          layer: 'ink',
          color: 'black',
          size: 'med',
          pts: [[140, 140, 128]],
        },
      ],
    });
    const recName = recSaved.split('/').pop()!;

    const session = new SketchSession();
    await session.open({
      docId,
      docPath,
      blockIndex: 0,
      format: 'manga',
      blockKind: 'page',
      existingRoughRaw: missingLink,
      existingUnderlayRaw: null,
    });
    expect(session.status).toBe('missing');
    expect(session.recoveryCopies).toHaveLength(1);

    expect(await session.combineRecovery(recName)).toBe(true);
    expect(session.status).toBe('ready');
    expect(session.missingRelPath).toBeNull();
    expect(session.doc?.strokes).toHaveLength(1);
    expect(session.recoveryCopies).toHaveLength(0);
    session.dispose();
  });
});

describe('app-wide sketchFlush lifecycle wiring', () => {
  it('guards handleCloseRequest, update.restart, project.close, project.open, project.importProject, and installHideFlush', async () => {
    let allow = false;
    const calls: Array<{ closing?: boolean; allowDiscard?: boolean }> = [];
    const off = registerSketchFlush(async (opts) => {
      calls.push({ closing: opts?.closing, allowDiscard: opts?.allowDiscard });
      return allow;
    });

    const win = { destroy: vi.fn().mockResolvedValue(undefined) };
    await handleCloseRequest(win);
    expect(win.destroy).not.toHaveBeenCalled();
    expect(calls.at(-1)).toEqual({ closing: true, allowDiscard: true });

    update.status = {
      state: 'ready',
      version: '0.2.0',
      channel: 'alpha',
      flavour: 'plain',
      disabled: null,
      checked_at: null,
      offer: { version: '0.2.1', notes: '', pub_date: null },
      failure: null,
      progress: null,
      settings: { auto: true, note_seen: true },
    };
    await update.restart();
    expect(backend.callsOf('update_install')).toHaveLength(0);
    expect(calls.at(-1)).toEqual({ closing: true, allowDiscard: false });

    await project.close();
    expect(backend.callsOf('project_close')).toHaveLength(0);

    expect(await project.open('/other/path')).toBe(false);
    expect(await project.importProject('markdown', '/src', '/dst', 'en')).toBeNull();

    await binder.select('s1');
    editorSession.markDirty('s1');
    const callsBeforeHide = calls.length;
    const stopHide = installHideFlush();
    Object.defineProperty(document, 'visibilityState', { value: 'hidden', configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.waitFor(() => expect(backend.callsOf('doc_write')).toHaveLength(1));
    expect(calls.length - callsBeforeHide).toBe(1);
    expect(calls.at(-1)).toEqual({ closing: undefined, allowDiscard: undefined });
    stopHide();

    allow = true;
    expect(await flushDrafts({ closing: true, allowDiscard: true })).toBe(true);
    await handleCloseRequest(win);
    expect(win.destroy).toHaveBeenCalledTimes(1);

    off();
  });
});
