import { clearMocks } from '@tauri-apps/api/mocks';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import '../../test/dom';
import { ipc, KalemError } from '../../ipc';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { ui } from '../../stores/ui.svelte';
import { layoutStoryboard, parseStoryboard } from '../../storyboard/index';
import { storyboardStore, toRelativeRoughLink } from '../../storyboard/store.svelte';
import { TestBackend } from '../../test/mock-adapter';
import SketchSheet from './SketchSheet.svelte';

let backend: TestBackend;

const settle = async () => {
  for (let i = 0; i < 40; i++) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 15));
  await tick();
};

async function mountExistingSketch(bodySuffix = '') {
  const created = await ipc.storyboardSketchCreate('page', 'manga_b5');
  const doc = await ipc.nodeCreate('ch1', 'doc', 'Comic Ch1', null, null, { doc_type: 'comic' });
  binder.setTree(doc.tree);
  const found = binder.find(doc.id)!;
  const relLink = toRelativeRoughLink(found.node.path, created.rel_path);
  const body = `## Page — One\n![rough](${relLink})\n\n### Panel\nOpening beat.\n${bodySuffix}`;
  await binder.select(doc.id);
  await editorSession.edit(
    doc.id,
    (state) => ({ changes: { from: 0, to: state.doc.length, insert: body } }),
    () => true,
  );
  await editorSession.flush(doc.id, { force: true });

  const parsed = parseStoryboard(body);
  const spreadLayout = layoutStoryboard(parsed, 'manga', 'left', 1);
  const onclose = vi.fn();
  render(SketchSheet, {
    props: {
      target: { docId: doc.id, docPath: found.node.path, blockIndex: 0, format: 'manga' },
      parsed,
      spreadLayout,
      onclose,
    },
  });
  await settle();
  return { onclose, created };
}

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  storyboardStore.reset();
  await project.open('/home/me/lantern');
});

afterEach(async () => {
  cleanup();
  await settle();
  editorSession.reset();
  binder.reset();
  storyboardStore.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('SketchSheet close and navigation save-failure guards', () => {
  it('closes cleanly when save fails but the recovery copy succeeds', async () => {
    const { onclose } = await mountExistingSketch();
    vi.spyOn(ipc, 'storyboardSketchSave').mockRejectedValue(
      new KalemError('storyboard_sketch_save', 'io', 'disk full'),
    );

    await fireEvent.click(screen.getByTestId('sketch-layer-ink-eye'));
    await settle();

    await fireEvent.click(screen.getByTestId('sketch-done'));
    await settle();

    expect(backend.callsOf('storyboard_sketch_keep_recovery')).toHaveLength(1);
    expect(onclose).toHaveBeenCalledTimes(1);
  });

  it('requires a second close within the discard window when both save and recovery fail', async () => {
    const { onclose } = await mountExistingSketch();
    vi.spyOn(ipc, 'storyboardSketchSave').mockRejectedValue(
      new KalemError('storyboard_sketch_save', 'io', 'disk full'),
    );
    vi.spyOn(ipc, 'storyboardSketchKeepRecovery').mockRejectedValue(
      new KalemError('storyboard_sketch_keep_recovery', 'io', 'disk full'),
    );

    await fireEvent.click(screen.getByTestId('sketch-layer-ink-eye'));
    await settle();

    await fireEvent.click(screen.getByTestId('sketch-done'));
    await settle();
    expect(onclose).not.toHaveBeenCalled();

    await fireEvent.click(screen.getByTestId('sketch-done'));
    await settle();
    expect(onclose).toHaveBeenCalledTimes(1);
  });

  it('blocks page navigation when save fails even if recovery copy succeeds', async () => {
    const { onclose } = await mountExistingSketch('\n## Page — Two\n\n### Panel\nSecond beat.\n');
    vi.spyOn(ipc, 'storyboardSketchSave').mockRejectedValue(
      new KalemError('storyboard_sketch_save', 'io', 'disk full'),
    );

    await fireEvent.click(screen.getByTestId('sketch-layer-ink-eye'));
    await settle();

    const beforeFolio = screen.getByTestId('sketch-folio').textContent;
    await fireEvent.click(screen.getByTestId('sketch-next-page'));
    await settle();

    expect(screen.getByTestId('sketch-folio').textContent).toBe(beforeFolio);
    expect(onclose).not.toHaveBeenCalled();
  });
});
