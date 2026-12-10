import { clearMocks } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ipc } from '../ipc';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { TestBackend } from '../test/mock-adapter';
import { parseStoryboard } from './index';
import { extractLeadingNotesText, extractPanelBodyText } from './mutationsPanel';
import { panelDrafts } from './panelDrafts.svelte';

let backend: TestBackend;

async function setupComicDoc(body: string): Promise<string> {
  const created = await ipc.nodeCreate('ch1', 'doc', 'Comic Ch1', null, null, { doc_type: 'comic' });
  binder.setTree(created.tree);
  await binder.select(created.id);
  const ok = await editorSession.edit(
    created.id,
    (state) => ({ changes: { from: 0, to: state.doc.length, insert: body } }),
    () => true,
  );
  expect(ok).toBe(true);
  await editorSession.flush(created.id, { force: true });
  return created.id;
}

async function replaceDocText(docId: string, body: string): Promise<void> {
  const ok = await editorSession.edit(
    docId,
    (state) => ({ changes: { from: 0, to: state.doc.length, insert: body } }),
    () => true,
  );
  expect(ok).toBe(true);
}

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  panelDrafts.reset();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  vi.useRealTimers();
  panelDrafts.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('panelDrafts store', () => {
  it('preserves trailing spaces and newlines while focused across debounced commits without false stale', async () => {
    vi.useFakeTimers();
    const docId = await setupComicDoc('## Page\n\n### Panel\nREN:\n');
    const getBlock = () => parseStoryboard(editorSession.bodyOf(docId)!).blocks[0];

    panelDrafts.setFocused(docId, 0, 'page', 0);
    panelDrafts.edit({
      docId,
      block: getBlock(),
      panelKey: 0,
      baseBody: 'REN:',
      draft: 'REN: ',
    });
    expect(panelDrafts.get(docId, 0, 'page', 0)?.draft).toBe('REN: ');

    await vi.advanceTimersByTimeAsync(350);
    expect(panelDrafts.get(docId, 0, 'page', 0)?.draft).toBe('REN: ');
    expect(panelDrafts.get(docId, 0, 'page', 0)?.stale).toBe(false);

    panelDrafts.edit({
      docId,
      block: getBlock(),
      panelKey: 0,
      baseBody: 'REN:',
      draft: 'REN: Hello\n',
    });
    await vi.advanceTimersByTimeAsync(350);
    expect(editorSession.bodyOf(docId)).toContain('REN: Hello');
    expect(panelDrafts.get(docId, 0, 'page', 0)?.draft).toBe('REN: Hello\n');
    expect(panelDrafts.get(docId, 0, 'page', 0)?.stale).toBe(false);

    panelDrafts.edit({
      docId,
      block: getBlock(),
      panelKey: 0,
      baseBody: 'REN: Hello',
      draft: 'REN: Hello\nSecond line',
    });
    await vi.advanceTimersByTimeAsync(350);
    expect(editorSession.bodyOf(docId)).toContain('REN: Hello\nSecond line');
    expect(panelDrafts.get(docId, 0, 'page', 0)).toBeUndefined();

    panelDrafts.edit({
      docId,
      block: getBlock(),
      panelKey: 0,
      baseBody: 'REN: Hello\nSecond line',
      draft: 'REN: Hello\nSecond line   ',
    });
    await vi.advanceTimersByTimeAsync(350);
    expect(panelDrafts.get(docId, 0, 'page', 0)?.draft).toBe('REN: Hello\nSecond line   ');
    await panelDrafts.blur(docId, 0, 'page', 0);
    expect(panelDrafts.get(docId, 0, 'page', 0)).toBeUndefined();
    const parsed = parseStoryboard(editorSession.bodyOf(docId)!);
    expect(extractPanelBodyText(editorSession.bodyOf(docId)!, parsed, 0, 0)).toBe('REN: Hello\nSecond line');
  });

  it('marks stale on external panel edit, supports keepMine when anchor matches, and useLatest to drop', async () => {
    const docId = await setupComicDoc('## Page\n\n### Panel 1\nOriginal.\n\n### Panel 2\nSibling.\n');
    const block = parseStoryboard(editorSession.bodyOf(docId)!).blocks[0];

    panelDrafts.edit({
      docId,
      block,
      panelKey: 0,
      baseBody: 'Original.',
      draft: 'My draft.',
    });

    await replaceDocText(docId, '## Page\n\n### Panel 1\nRemote edit.\n\n### Panel 2\nSibling.\n');

    const flushed = await panelDrafts.flushOne(docId, 0, 'page', 0);
    expect(flushed).toBe(false);
    const entry = panelDrafts.get(docId, 0, 'page', 0);
    expect(entry?.stale).toBe(true);
    expect(entry?.anchorLost).toBe(false);

    const kept = await panelDrafts.keepMine(docId, 0, 'page', 0);
    expect(kept).toBe(true);
    expect(editorSession.bodyOf(docId)).toContain('My draft.');
    expect(panelDrafts.get(docId, 0, 'page', 0)).toBeUndefined();

    const block2 = parseStoryboard(editorSession.bodyOf(docId)!).blocks[0];
    panelDrafts.edit({
      docId,
      block: block2,
      panelKey: 0,
      baseBody: 'My draft.',
      draft: 'Discard me.',
    });
    await replaceDocText(docId, '## Page\n\n### Panel 1\nLatest remote.\n\n### Panel 2\nSibling.\n');
    expect(await panelDrafts.flushOne(docId, 0, 'page', 0)).toBe(false);
    const revBefore = panelDrafts.forceSyncRev;
    panelDrafts.useLatest(docId, 0, 'page', 0);
    expect(panelDrafts.get(docId, 0, 'page', 0)).toBeUndefined();
    expect(panelDrafts.forceSyncRev).toBe(revBefore + 1);
  });

  it('detects anchorLost when unlabelled pages swap or sibling panels change, and re-checks inside keepMine', async () => {
    const docId = await setupComicDoc(
      '## Page\n\n### Panel 1\nAlpha.\n\n### Panel 2\nBeta.\n\n## Page\n\n### Panel 1\nGamma.\n\n### Panel 2\nDelta.\n',
    );
    const block0 = parseStoryboard(editorSession.bodyOf(docId)!).blocks[0];

    panelDrafts.edit({
      docId,
      block: block0,
      panelKey: 0,
      baseBody: 'Alpha.',
      draft: 'Alpha mine.',
    });

    await replaceDocText(
      docId,
      '## Page\n\n### Panel 1\nAlpha remote.\n\n### Panel 2\nBeta.\n\n## Page\n\n### Panel 1\nGamma.\n\n### Panel 2\nDelta.\n',
    );
    expect(await panelDrafts.flushOne(docId, 0, 'page', 0)).toBe(false);
    expect(panelDrafts.get(docId, 0, 'page', 0)?.stale).toBe(true);
    expect(panelDrafts.get(docId, 0, 'page', 0)?.anchorLost).toBe(false);

    await replaceDocText(
      docId,
      '## Page\n\n### Panel 1\nGamma.\n\n### Panel 2\nDelta.\n\n## Page\n\n### Panel 1\nAlpha remote.\n\n### Panel 2\nBeta.\n',
    );
    const kept = await panelDrafts.keepMine(docId, 0, 'page', 0);
    expect(kept).toBe(false);
    expect(panelDrafts.get(docId, 0, 'page', 0)?.anchorLost).toBe(true);
    expect(editorSession.bodyOf(docId)).toContain('### Panel 1\nGamma.');
    expect(editorSession.bodyOf(docId)).not.toContain('Alpha mine.');
  });

  it('deduplicates invalid-text warning toasts and blocks flushDoc until fixed', async () => {
    const toastSpy = vi.spyOn(ui, 'toast');
    const docId = await setupComicDoc('## Page\n\n### Panel\nHello.\n');
    const block = parseStoryboard(editorSession.bodyOf(docId)!).blocks[0];

    panelDrafts.edit({
      docId,
      block,
      panelKey: 0,
      baseBody: 'Hello.',
      draft: 'Hello.\n### Panel\nSneak',
    });

    expect(await panelDrafts.flushOne(docId, 0, 'page', 0)).toBe(false);
    expect(panelDrafts.get(docId, 0, 'page', 0)?.invalidReason).toBe('panel_header');
    expect(toastSpy).toHaveBeenCalledTimes(1);

    expect(await panelDrafts.flushDoc(docId)).toBe(false);
    expect(toastSpy).toHaveBeenCalledTimes(1);

    panelDrafts.edit({
      docId,
      block,
      panelKey: 0,
      baseBody: 'Hello.',
      draft: 'Hello.\n## Notes\nTail leak',
    });
    expect(await panelDrafts.flushOne(docId, 0, 'page', 0)).toBe(false);
    expect(panelDrafts.get(docId, 0, 'page', 0)?.invalidReason).toBe('block_header');
    expect(toastSpy).toHaveBeenCalledTimes(2);
  });

  it('remaps block and panel indices cleanly and clears drafts on project session change', async () => {
    const docId = await setupComicDoc(
      '## Page — One\n\nLead note.\n\n### Panel 1\nP1.\n\n### Panel 2\nP2.\n\n## Page — Two\n\n### Panel\nP3.\n',
    );
    const parsed = parseStoryboard(editorSession.bodyOf(docId)!);

    panelDrafts.edit({
      docId,
      block: parsed.blocks[0],
      panelKey: 1,
      baseBody: 'P2.',
      draft: 'P2 edited.',
    });
    panelDrafts.edit({
      docId,
      block: parsed.blocks[0],
      panelKey: 'leading',
      baseBody: extractLeadingNotesText(editorSession.bodyOf(docId)!, parsed, 0),
      draft: 'Lead edited.',
    });

    panelDrafts.remapPanels(docId, 0, 'page', (i) => (i === 1 ? 0 : 1));
    expect(panelDrafts.get(docId, 0, 'page', 0)?.draft).toBe('P2 edited.');
    expect(panelDrafts.get(docId, 0, 'page', 1)).toBeUndefined();
    expect(panelDrafts.get(docId, 0, 'page', 'leading')?.draft).toBe('Lead edited.');

    panelDrafts.remapBlocks(docId, (idx) => (idx === 0 ? 1 : 0));
    expect(panelDrafts.get(docId, 1, 'page', 0)?.draft).toBe('P2 edited.');
    expect(panelDrafts.get(docId, 1, 'page', 'leading')?.draft).toBe('Lead edited.');
    expect(panelDrafts.get(docId, 0, 'page', 0)).toBeUndefined();

    project.session += 1;
    expect(panelDrafts.get(docId, 1, 'page', 0)).toBeUndefined();
    expect(backend).toBeTruthy();
  });
});
