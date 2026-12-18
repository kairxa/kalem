import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { history } from '@codemirror/commands';
import { EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import * as cmMod from '../editor/codemirror';
import { ipc } from '../ipc';
import { makeView } from '../test/dom';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { registerStoryboardDraftFlush } from '../stores/sketchFlush';
import { ui } from '../stores/ui.svelte';
import { layoutStoryboard, parseStoryboard } from './index';
import { runDeletePageAction, runMergeSpreadAction } from './inspectorSpread';
import { panelDrafts } from './panelDrafts.svelte';
import { storyboardStore } from './store.svelte';
import { checkSketchSheetDrafts, openSketchFromScriptChip, runGuardedStoryboardTransition } from './transitions';

const TWO_PAGE_DOC = [
  '## Page — One',
  '',
  '### Panel',
  'SORA: First line.',
  '',
  '### Panel',
  'REN: Second panel.',
  '',
  '## Page — Two',
  '',
  '### Panel',
  'KAI: Third line.',
].join('\n');

let docBody = '';
let view: EditorView | null = null;
let offFlush: (() => void) | null = null;

function setupDoc(id: string, body: string): void {
  docBody = body;
  vi.spyOn(editorSession, 'bodyOf').mockImplementation((did) => (did === id ? docBody : undefined));
  vi.spyOn(editorSession, 'activeId', 'get').mockReturnValue(id);
  vi.spyOn(editorSession, 'edit').mockImplementation(async (_did, fn) => {
    const state = EditorState.create({ doc: docBody });
    const spec = fn(state);
    if (!spec) return false;
    docBody = state.update(spec).state.sliceDoc();
    return true;
  });
  const parsed = parseStoryboard(docBody);
  const laid = layoutStoryboard(parsed, 'manga', 'left', 1, 16);
  storyboardStore.syncDoc(id, 'manuscript/ch1.md', 'manga', parsed, laid);
  offFlush?.();
  offFlush = registerStoryboardDraftFlush(() => panelDrafts.flushDoc(id));
}

beforeEach(() => {
  ui.reset();
  panelDrafts.reset();
  storyboardStore.reset();
  vi.restoreAllMocks();
});

afterEach(() => {
  offFlush?.();
  offFlush = null;
  view?.destroy();
  view = null;
  panelDrafts.reset();
  storyboardStore.reset();
  ui.reset();
  vi.restoreAllMocks();
});

describe('storyboard draft safety & guarded transitions', () => {
  it('redirects off-page invalid drafts in SketchSheet and guarded transitions without locking out', async () => {
    setupDoc('d1', TWO_PAGE_DOC);
    const parsed = parseStoryboard(docBody);
    panelDrafts.edit({
      docId: 'd1',
      block: parsed.blocks[0],
      panelKey: 0,
      baseBody: 'SORA: First line.',
      draft: '### Panel\nbad heading inside body',
    });

    storyboardStore.selectedBlock = 1;
    const sheetGuard = await checkSketchSheetDrafts('d1', 1, false);
    expect(sheetGuard).toEqual({ ok: false, redirectBlockIndex: 0 });

    const revealed: Array<number | null> = [];
    let ran = false;
    const ok = await runGuardedStoryboardTransition(
      'd1',
      () => {
        ran = true;
      },
      { onRevealUnresolved: (idx) => revealed.push(idx) },
    );
    expect(ok).toBe(false);
    expect(ran).toBe(false);
    expect(storyboardStore.selectedBlock).toBe(0);
    expect(revealed).toEqual([0]);
  });

  it('refuses repeated transitions while a stale draft remains unresolved', async () => {
    setupDoc('d1', TWO_PAGE_DOC);
    const parsed = parseStoryboard(docBody);
    panelDrafts.edit({
      docId: 'd1',
      block: parsed.blocks[0],
      panelKey: 0,
      baseBody: 'SORA: First line.',
      draft: 'SORA: Edited locally.',
    });
    docBody = TWO_PAGE_DOC.replace('SORA: First line.', 'SORA: External sync edit.');

    expect(await panelDrafts.flushDoc('d1')).toBe(false);
    expect(panelDrafts.firstUnresolved('d1', 0)?.reason).toBe('stale');

    let closed = false;
    expect(await runGuardedStoryboardTransition('d1', () => { closed = true; })).toBe(false);
    expect(await runGuardedStoryboardTransition('d1', () => { closed = true; })).toBe(false);
    expect(closed).toBe(false);
  });

  it('exposes orphaned drafts when a panel is removed, block turns blank, or block is deleted externally', async () => {
    setupDoc('d1', TWO_PAGE_DOC);
    const parsed = parseStoryboard(docBody);
    panelDrafts.edit({
      docId: 'd1',
      block: parsed.blocks[0],
      panelKey: 1,
      baseBody: 'REN: Second panel.',
      draft: 'REN: Important line.',
    });
    docBody = TWO_PAGE_DOC.replace('\n\n### Panel\nREN: Second panel.', '');
    await panelDrafts.flushDoc('d1');

    const afterPanelDelete = parseStoryboard(docBody);
    expect(panelDrafts.orphanedFor('d1', afterPanelDelete, 0)).toHaveLength(1);

    const blanked = parseStoryboard('## Blank\n\n## Page — Two\n\n### Panel\nKAI: Third line.\n');
    expect(panelDrafts.orphanedFor('d1', blanked, 1)).toHaveLength(1);

    const deletedAll = parseStoryboard('');
    expect(panelDrafts.orphanedFor('d1', deletedAll, null)).toHaveLength(1);
  });

  it('allows escaping to Script with allowBlocked even when conflict markers arrive over an invalid draft', async () => {
    setupDoc('d1', TWO_PAGE_DOC);
    const parsed = parseStoryboard(docBody);
    panelDrafts.edit({
      docId: 'd1',
      block: parsed.blocks[0],
      panelKey: 0,
      baseBody: 'SORA: First line.',
      draft: '### Panel\ninvalid text',
    });
    await panelDrafts.flushDoc('d1');
    expect(panelDrafts.firstUnresolved('d1', 0)?.reason).toBe('invalid');

    docBody = `<<<<<<< local\n${TWO_PAGE_DOC}\n=======\n## Page\n>>>>>>> remote\n`;
    let escaped = false;
    const ok = await runGuardedStoryboardTransition(
      'd1',
      () => {
        escaped = true;
      },
      { allowBlocked: true },
    );
    expect(ok).toBe(true);
    expect(escaped).toBe(true);
    expect(panelDrafts.firstUnresolved('d1', 0)).not.toBeNull();
    expect(await checkSketchSheetDrafts('d1', 0, true)).toEqual({ ok: true });
  });

  it('resolves canonical AST block when opening Sketch from a Script chip despite fenced fake Page headings', () => {
    const fencedDoc = [
      '~~~',
      '## Page — Fake inside fence',
      '![rough](../_assets/roughs/sk-fake.ksketch.json)',
      '~~~',
      '',
      '## Page — Real',
      '![rough](../_assets/roughs/sk-real.ksketch.json)',
      '',
      '### Panel',
      'SORA: Hi.',
    ].join('\n');
    setupDoc('d1', fencedDoc);
    const reqSpy = vi.spyOn(storyboardStore, 'requestSketchForBlock').mockImplementation(() => {});
    view = makeView(EditorState.create({ doc: fencedDoc }));
    const realOffset = fencedDoc.indexOf('![rough](../_assets/roughs/sk-real.ksketch.json)');
    const fakeOffset = fencedDoc.indexOf('![rough](../_assets/roughs/sk-fake.ksketch.json)');
    const chipEl = document.createElement('span');

    vi.spyOn(view, 'posAtDOM').mockReturnValue(fakeOffset + 2);
    expect(openSketchFromScriptChip(view, 'd1', '../_assets/roughs/sk-fake.ksketch.json', chipEl)).toBe(false);
    expect(reqSpy).not.toHaveBeenCalled();

    vi.spyOn(view, 'posAtDOM').mockReturnValue(realOffset + 2);
    expect(openSketchFromScriptChip(view, 'd1', '../_assets/roughs/sk-real.ksketch.json', chipEl)).toBe(true);
    expect(reqSpy).toHaveBeenCalledWith('d1', 'manuscript/ch1.md', 0, 'manga', '../_assets/roughs/sk-real.ksketch.json');
  });

  it('aborts guarded transition if project session changes mid-flush', async () => {
    setupDoc('d1', TWO_PAGE_DOC);
    let ran = false;
    offFlush?.();
    offFlush = registerStoryboardDraftFlush(async () => {
      project.session += 1;
      return true;
    });
    const ok = await runGuardedStoryboardTransition('d1', () => {
      ran = true;
    });
    expect(ok).toBe(false);
    expect(ran).toBe(false);
  });

  it('refuses SketchSheet redirect when off-page unresolved draft now sits on a Blank block', async () => {
    setupDoc('d1', TWO_PAGE_DOC);
    const parsed = parseStoryboard(docBody);
    panelDrafts.edit({
      docId: 'd1',
      block: parsed.blocks[0],
      panelKey: 0,
      baseBody: 'SORA: First line.',
      draft: 'SORA: Edited.',
    });
    docBody = '## Blank\n\n## Page — Two\n\n### Panel\nKAI: Third line.\n';
    const guard = await checkSketchSheetDrafts('d1', 1, false);
    expect(guard).toEqual({ ok: false, redirectBlockIndex: null });
  });

  it('guards deletePage Undo toast against intervening edits without shifting held drafts', async () => {
    setupDoc('d1', TWO_PAGE_DOC);
    view = makeView(EditorState.create({ doc: docBody, extensions: [history()] }));
    vi.spyOn(cmMod, 'editorView').mockReturnValue(view);
    const runEdit = async (fn: (s: EditorState) => import('@codemirror/state').TransactionSpec | null) => {
      const spec = fn(view!.state);
      if (!spec) return false;
      view!.dispatch(spec);
      docBody = view!.state.sliceDoc();
      editorSession.docRev += 1;
      return true;
    };

    await runDeletePageAction('d1', 2, 0, runEdit, () => {});
    const toastAction = ui.toasts.at(-1)?.action;
    expect(toastAction).toBeDefined();
    expect(parseStoryboard(docBody).blocks).toHaveLength(1);

    view.dispatch({ changes: { from: view.state.doc.length, insert: '\nKAI: Intervening edit.' } });
    docBody = view.state.sliceDoc();
    editorSession.docRev += 1;
    storyboardStore.setHeldDraft({ docId: 'd1', blockIndex: 0, blockKind: 'page', labelDraft: 'Kept', baseLabel: 'Two' });

    toastAction!.run();
    await Promise.resolve();
    await Promise.resolve();

    expect(view.state.sliceDoc()).toContain('Intervening edit.');
    expect(storyboardStore.getHeldDraft('d1', 0, 'page')?.labelDraft).toBe('Kept');
    expect(storyboardStore.getHeldDraft('d1', 1, 'page')).toBeUndefined();
    expect(ui.toasts.at(-1)?.kind).toBe('warn');
  });

  it('preflights merge spread before creating sketch assets when conflict markers exist', async () => {
    const conflictDoc = `<<<<<<< a\n${TWO_PAGE_DOC}\n=======\n## Page\n>>>>>>> b\n`;
    setupDoc('d1', conflictDoc);
    const parsed = parseStoryboard(TWO_PAGE_DOC);
    const createSpy = vi.spyOn(ipc, 'storyboardSketchCreate');
    await runMergeSpreadAction(
      'd1',
      'manuscript/ch1.md',
      'manga',
      0,
      { ...parsed.blocks[0], rough: { alt: 'rough', path: '../_assets/roughs/sk-a.ksketch.json', from: 0, to: 1 } },
      parsed.blocks[1],
      async () => true,
      () => {},
    );
    expect(createSpy).not.toHaveBeenCalled();
  });
});
