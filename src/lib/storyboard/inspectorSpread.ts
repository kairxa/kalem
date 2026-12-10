import { resolveAsset } from '../assets';
import { t } from '../i18n';
import { ipc } from '../ipc';
import { open } from '../ipc/dialog';
import type { ComicFormat } from '../ipc/types/ComicFormat';
import { ui } from '../stores/ui.svelte';
import type { PageBlock } from './index';
import {
  buildDeleteBlockSpec,
  buildMergeSpreadSpec,
  buildSplitSpreadSpec,
} from './mutations';
import { resolveSplitRoughs } from './mutationsBlock';
import { aspectForFormat, isSketchPath, isValidSketchRelPath } from './sketch';
import { storyboardStore, toRelativeRoughLink } from './store.svelte';

export type InspectorEditRunner = (
  fn: (state: import('@codemirror/state').EditorState) => import('@codemirror/state').TransactionSpec | null,
  targetIndices?: number[],
) => Promise<boolean>;

export async function pickRoughForBlock(docId: string, blockIndex: number): Promise<void> {
  const picked = await open({
    multiple: false,
    filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tif', 'tiff'] }],
  });
  if (typeof picked === 'string' && picked) {
    await storyboardStore.attachRoughFromPath(docId, blockIndex, picked);
  }
}

export function promptMergePriorConflict(onConfirm: () => void): void {
  ui.confirm = {
    title: t('storyboard.mergePriorWarnTitle'),
    items: [],
    more: 0,
    note: t('storyboard.mergePriorWarnNote'),
    ok: t('storyboard.mergeSpread'),
    tone: 'danger',
    run: onConfirm,
  };
}

export async function runMergeSpreadAction(
  docId: string,
  docPath: string,
  format: ComicFormat,
  idx: number,
  a: PageBlock,
  b: PageBlock,
  runEdit: InspectorEditRunner,
  onDone: (nextIdx: number) => void,
): Promise<void> {
  const aPath = a.rough?.path ?? null;
  const bPath = b.rough?.path ?? null;
  const seeded = await seedMergedSpreadSketch(docPath, format, aPath, bPath);
  if (!seeded.ok) return;
  const ok = await runEdit(
    (state) =>
      buildMergeSpreadSpec(state, idx, {
        roughPath: seeded.link,
        expectedLeadRough: aPath,
        expectedTrailRough: bPath,
      }),
    [idx, idx + 1],
  );
  if (!ok) return;
  storyboardStore.remapHeldDrafts(docId, (i) =>
    i === idx || i === idx + 1 ? null : i > idx + 1 ? i - 1 : i,
  );
  onDone(idx);
  if (seeded.link) void storyboardStore.refreshRoughs();
}

export async function runSplitSpreadAction(
  docId: string,
  docPath: string,
  block: PageBlock,
  runEdit: InspectorEditRunner,
  onDone: (nextIdx: number) => void,
): Promise<void> {
  const idx = block.index;
  const { p1Rough, p2Rough } = resolveSplitRoughs(block);
  const [p1Underlay, p2Underlay] = await Promise.all([
    readSketchUnderlayLink(docPath, p1Rough),
    readSketchUnderlayLink(docPath, p2Rough),
  ]);
  if (await runEdit((state) => buildSplitSpreadSpec(state, idx, { p1Underlay, p2Underlay }))) {
    storyboardStore.remapHeldDrafts(docId, (i) => (i === idx ? null : i > idx ? i + 1 : i));
    onDone(idx);
  }
}

export async function runDeletePageAction(
  docId: string,
  blockCount: number,
  idx: number,
  runEdit: InspectorEditRunner,
  onDone: (nextIdx: number | null) => void,
): Promise<void> {
  const nextIdx = blockCount <= 1 ? null : Math.max(0, Math.min(idx, blockCount - 2));
  if (await runEdit((state) => buildDeleteBlockSpec(state, idx))) {
    storyboardStore.remapHeldDrafts(docId, (i) => (i === idx ? null : i > idx ? i - 1 : i));
    onDone(nextIdx);
  }
}

export function hasPreservedPriorConflict(a: PageBlock, b: PageBlock): boolean {
  const check = (blk: PageBlock): boolean => {
    const active = blk.rough?.path ?? null;
    const lead = blk.prior_rough_leading?.path ?? null;
    const trail = blk.prior_rough_trailing?.path ?? null;
    return Boolean((lead && lead !== active) || (trail && trail !== active));
  };
  return check(a) || check(b);
}

async function seedMergedSpreadSketch(
  docPath: string,
  format: ComicFormat,
  aPath: string | null,
  bPath: string | null,
): Promise<{ ok: true; link: string | null } | { ok: false }> {
  const aIsSketch = Boolean(aPath && isSketchPath(aPath));
  const bIsSketch = Boolean(bPath && isSketchPath(bPath));
  const hasRaster = Boolean((aPath && !aIsSketch) || (bPath && !bIsSketch));
  if ((!aIsSketch && !bIsSketch) || hasRaster) {
    return { ok: true, link: null };
  }
  const leadRel = aPath ? resolveAsset(docPath, aPath) : null;
  const trailRel = bPath ? resolveAsset(docPath, bPath) : null;
  try {
    const created = await ipc.storyboardSketchCreate(
      'spread',
      aspectForFormat(format),
      null,
      {
        leading: leadRel && isValidSketchRelPath(leadRel) ? leadRel : null,
        trailing: trailRel && isValidSketchRelPath(trailRel) ? trailRel : null,
        is_rtl: format === 'manga',
      },
      null,
    );
    storyboardStore.updateSketchPreview(created.rel_path, created.rev_hash, created.sketch);
    return { ok: true, link: toRelativeRoughLink(docPath, created.rel_path) };
  } catch (e) {
    ui.report(e);
    return { ok: false };
  }
}

async function readSketchUnderlayLink(
  docPath: string,
  rawRoughPath: string | null,
): Promise<string | null> {
  if (!rawRoughPath || !isSketchPath(rawRoughPath)) return null;
  const resolved = resolveAsset(docPath, rawRoughPath);
  if (!resolved || !isValidSketchRelPath(resolved)) return null;
  try {
    const outcome = await ipc.storyboardSketchRead(resolved);
    if (outcome.status === 'loaded' && outcome.sketch.underlay) {
      return toRelativeRoughLink(docPath, `_assets/roughs/${outcome.sketch.underlay}`);
    }
  } catch {
  }
  return null;
}
