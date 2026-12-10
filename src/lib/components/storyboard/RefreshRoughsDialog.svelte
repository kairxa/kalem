<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { t } from '../../i18n';
  import { ipc, on } from '../../ipc';
  import { STORYBOARD_SCAN_PROGRESS } from '../../ipc/types/events';
  import type { RefreshDecision } from '../../ipc/types/RefreshDecision';
  import type { RefreshScanPlan } from '../../ipc/types/RefreshScanPlan';
  import type { ScanEntryStatus } from '../../ipc/types/ScanEntryStatus';
  import type { StoryboardScanProgress } from '../../ipc/types/StoryboardScanProgress';
  import type { UnusedRoughInfo } from '../../ipc/types/UnusedRoughInfo';
  import { ui } from '../../stores/ui.svelte';
  import type { StoryboardDoc } from '../../storyboard/index';
  import { isSketchPath } from '../../storyboard/sketch';
  import { storyboardStore } from '../../storyboard/store.svelte';
  import Select from '../ui/Select.svelte';

  let {
    docId,
    parsed,
    onclose,
  }: {
    docId: string;
    parsed: StoryboardDoc;
    onclose: () => void;
  } = $props();

  let linkedFolder = $state<string | null>(null);
  let scanPlan = $state<RefreshScanPlan | null>(null);
  let scanning = $state(false);
  let applying = $state(false);
  let progress = $state<{ done: number; total: number } | null>(null);
  let activeScanId = $state<string | null>(null);
  let targets = $state<Record<number, number | ''>>({});

  let unusedList = $state<UnusedRoughInfo[] | null>(null);
  let historyOn = $state(false);
  let pruneChecked = $state<Record<string, boolean>>({});
  let pruning = $state(false);
  let unlisten: (() => void) | null = null;

  const selectableBlocks = $derived(parsed.blocks.filter((b) => b.kind !== 'blank'));
  const selectedDecisions = $derived.by<RefreshDecision[]>(() => {
    if (!scanPlan) return [];
    const out: RefreshDecision[] = [];
    for (const e of scanPlan.entries) {
      if (e.status === 'not_downloaded' || e.status === 'rejected') continue;
      const target = targets[e.entry_index];
      if (typeof target === 'number') {
        out.push({ entry_index: e.entry_index, target_block_index: target });
      }
    }
    return out;
  });
  const selectedPrunePaths = $derived(
    (unusedList ?? []).filter((u) => u.eligible && pruneChecked[u.path]).map((u) => u.path),
  );

  onMount(async () => {
    unlisten = await on<StoryboardScanProgress>(STORYBOARD_SCAN_PROGRESS, (p) => {
      if (p.doc_id === docId) {
        activeScanId = p.scan_id;
        progress = { done: p.done, total: p.total };
      }
    }).catch(() => null);
    try {
      linkedFolder = await ipc.storyboardLinkedFolderGet(docId);
    } catch {
      linkedFolder = null;
    }
    try {
      historyOn = (await ipc.historyStatus()).enabled;
    } catch {
      historyOn = false;
    }
  });

  onDestroy(() => {
    unlisten?.();
  });

  async function pickFolder() {
    try {
      const picked = await ipc.storyboardPickLinkedFolder(docId);
      if (picked) {
        linkedFolder = picked;
        scanPlan = null;
      }
    } catch (e) {
      ui.report(e);
    }
  }

  async function clearFolder() {
    try {
      await ipc.storyboardClearLinkedFolder(docId);
      linkedFolder = null;
      scanPlan = null;
    } catch (e) {
      ui.report(e);
    }
  }

  async function runScan() {
    if (scanning) return;
    scanning = true;
    progress = null;
    try {
      const plan = await storyboardStore.scanLinkedFolder(docId);
      if (!plan) return;
      scanPlan = plan;
      const nextTargets: Record<number, number | ''> = {};
      for (const e of plan.entries) {
        nextTargets[e.entry_index] =
          e.status === 'matched' && e.target_block_index !== null ? e.target_block_index : '';
      }
      targets = nextTargets;
    } catch (e) {
      ui.report(e);
    } finally {
      scanning = false;
      activeScanId = null;
    }
  }

  function cancelScan() {
    if (activeScanId) void ipc.storyboardScanCancel(activeScanId);
  }

  async function commitRefreshDecisions() {
    if (!scanPlan || !selectedDecisions.length || applying) return;
    applying = true;
    try {
      const ok = await storyboardStore.applyAndCommitRefresh(docId, scanPlan.scan_id, selectedDecisions);
      if (ok) onclose();
    } catch (e) {
      ui.report(e);
    } finally {
      applying = false;
    }
  }

  async function applyRefresh() {
    if (!scanPlan || !selectedDecisions.length || applying) return;
    const occupiedPriorCount = selectedDecisions.filter((d) => {
      const blk = parsed.blocks[d.target_block_index];
      if (!blk?.rough || !isSketchPath(blk.rough.path)) return false;
      const priorLead = blk.prior_rough_leading?.path ?? null;
      return Boolean(priorLead && priorLead !== blk.rough.path);
    }).length;
    if (occupiedPriorCount > 0) {
      ui.confirm = {
        title: t('storyboard.refreshPriorOccupiedTitle'),
        items: [],
        more: 0,
        note: t('storyboard.refreshPriorOccupiedNote', { count: occupiedPriorCount }),
        ok: t('storyboard.applyRefresh', { count: selectedDecisions.length }),
        tone: 'danger',
        run: () => void commitRefreshDecisions(),
      };
      return;
    }
    await commitRefreshDecisions();
  }

  async function checkUnused() {
    try {
      const list = await storyboardStore.listUnusedRoughs();
      if (!list) return;
      unusedList = list;
      const checked: Record<string, boolean> = {};
      for (const u of list) checked[u.path] = u.eligible;
      pruneChecked = checked;
    } catch (e) {
      ui.report(e);
    }
  }

  async function runPrune() {
    if (!selectedPrunePaths.length || pruning) return;
    pruning = true;
    try {
      await storyboardStore.pruneUnusedRoughs(selectedPrunePaths);
      await checkUnused();
    } catch (e) {
      ui.report(e);
    } finally {
      pruning = false;
    }
  }

  function statusLabel(status: ScanEntryStatus, reason: string | null): string {
    if (status === 'rejected' && reason === 'kalem_export') {
      return t('storyboard.statusSkippedKalemExport');
    }
    switch (status) {
      case 'matched': return t('storyboard.statusMatched');
      case 'unchanged': return t('storyboard.statusUnchanged');
      case 'conflict': return t('storyboard.statusConflict');
      case 'unmatched': return t('storyboard.statusUnmatched');
      case 'not_downloaded': return t('storyboard.statusNotDownloaded');
      case 'rejected': return t('storyboard.statusRejected');
    }
  }
</script>

<div class="dlg-back" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dlg" role="dialog" aria-modal="true" aria-label={t('storyboard.refreshTitle')} data-testid="refresh-roughs-dialog">
    <header class="dlg-head">
      <h2>{t('storyboard.refreshTitle')}</h2>
      <button type="button" class="close-btn" aria-label={t('storyboard.close')} onclick={onclose}>×</button>
    </header>

    <section class="dlg-sec">
      <div class="sec-label">{t('storyboard.linkedFolder')}</div>
      <div class="folder-row">
        <span class="folder-path" data-testid="refresh-folder-path">
          {linkedFolder ?? t('storyboard.noLinkedFolder')}
        </span>
        <button type="button" class="btn" data-testid="refresh-pick-folder" onclick={() => void pickFolder()}>
          {t('storyboard.pickFolder')}
        </button>
        {#if linkedFolder}
          <button type="button" class="btn" data-testid="refresh-clear-folder" onclick={() => void clearFolder()}>
            {t('storyboard.clearFolder')}
          </button>
          <button type="button" class="btn primary" disabled={scanning} data-testid="refresh-scan-btn" onclick={() => void runScan()}>
            {t('storyboard.scanFolder')}
          </button>
        {/if}
      </div>

      {#if scanning}
        <div class="prog-row">
          <span>{t('storyboard.scanning', { done: progress?.done ?? 0, total: progress?.total ?? 0 })}</span>
          <button type="button" class="btn" onclick={cancelScan}>{t('storyboard.cancelScan')}</button>
        </div>
      {/if}

      {#if scanPlan}
        {#if scanPlan.truncated}
          <p class="warn-note">{t('storyboard.scanTruncated')}</p>
        {/if}
        <div class="entry-list" data-testid="refresh-entry-list">
          {#each scanPlan.entries as entry (entry.entry_index)}
            <div class="entry-row" data-testid={`refresh-entry-${entry.entry_index}`}>
              <span class="e-name">{entry.file_name}</span>
              <span class="e-status" class:muted={entry.status === 'rejected' && entry.reason === 'kalem_export'}>
                {statusLabel(entry.status, entry.reason)}
              </span>
              {#if entry.oriented_landscape}
                <span class="e-warn">{t('storyboard.landscapeHint')}</span>
              {/if}
              {#if entry.status !== 'not_downloaded' && entry.status !== 'rejected'}
                <Select
                  label={entry.file_name}
                  testid={`refresh-target-${entry.entry_index}`}
                  width="auto"
                  value={targets[entry.entry_index] === '' ? '' : String(targets[entry.entry_index])}
                  options={[
                    { value: '', label: t('storyboard.skipTarget') },
                    ...selectableBlocks.map((blk) => ({
                      value: String(blk.index),
                      label: `#${blk.index + 1}${blk.label ? ` — ${blk.label}` : ''}`,
                    })),
                  ]}
                  onchange={(v) => {
                    targets = { ...targets, [entry.entry_index]: v === '' ? '' : Number(v) };
                  }}
                />
              {/if}
            </div>
          {/each}
        </div>
        <div class="dlg-foot">
          <button
            type="button"
            class="btn primary"
            disabled={applying || selectedDecisions.length === 0}
            data-testid="refresh-apply-btn"
            onclick={() => void applyRefresh()}
          >{t('storyboard.applyRefresh', { count: selectedDecisions.length })}</button>
        </div>
      {/if}
    </section>

    <section class="dlg-sec prune-sec">
      <div class="prune-head">
        <span class="sec-label">{t('storyboard.unusedTitle')}</span>
        <button type="button" class="btn" data-testid="prune-check-btn" onclick={() => void checkUnused()}>
          {t('storyboard.unusedScan')}
        </button>
      </div>
      <p class="prune-note">
        {historyOn ? t('storyboard.pruneHistoryOn') : t('storyboard.pruneHistoryOff')}
      </p>
      {#if unusedList !== null}
        {#if unusedList.length === 0}
          <p class="muted" data-testid="prune-unused-empty">{t('storyboard.unusedEmpty')}</p>
        {:else}
          <div class="unused-list" data-testid="prune-unused-list">
            {#each unusedList as u (u.path)}
              <label class="unused-row">
                <input
                  type="checkbox"
                  disabled={!u.eligible}
                  checked={Boolean(pruneChecked[u.path])}
                  onchange={(e) => {
                    pruneChecked = { ...pruneChecked, [u.path]: (e.currentTarget as HTMLInputElement).checked };
                  }}
                />
                <span>{u.path}</span>
                <span class="muted">{t('storyboard.sizeKb', { kb: Math.round(u.bytes / 1024) })}</span>
              </label>
            {/each}
          </div>
          <div class="dlg-foot">
            <button
              type="button"
              class="btn danger"
              disabled={pruning || selectedPrunePaths.length === 0}
              data-testid="prune-confirm-btn"
              onclick={() => void runPrune()}
            >{t('storyboard.pruneAction', { count: selectedPrunePaths.length })}</button>
          </div>
        {/if}
      {/if}
    </section>
  </div>
</div>

<style>
  .dlg-back {
    position: fixed;
    inset: 0;
    z-index: 80;
    background: color-mix(in oklch, var(--shadow) 45%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }
  .dlg {
    width: 100%;
    max-width: 640px;
    max-height: 85vh;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg-raise);
    color: var(--ink);
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    font-family: var(--sans);
    font-size: 0.84rem;
  }
  .dlg-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .dlg-head h2 {
    margin: 0;
    font-size: 1rem;
  }
  .close-btn {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 1.2rem;
    cursor: pointer;
  }
  .dlg-sec {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .prune-sec {
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .prune-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .sec-label {
    font-weight: 600;
    font-size: 0.78rem;
    color: var(--ink-2);
  }
  .folder-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .folder-path {
    flex: 1 1 200px;
    font-family: ui-monospace, monospace;
    font-size: 0.76rem;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .prog-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.78rem;
    color: var(--ink-2);
  }
  .entry-list,
  .unused-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 240px;
    overflow-y: auto;
  }
  .entry-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    font-size: 0.78rem;
  }
  .e-name {
    flex: 1 1 auto;
    font-family: ui-monospace, monospace;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .e-status {
    color: var(--ink-2);
    font-size: 0.74rem;
  }
  .e-status.muted {
    color: var(--ink-3);
  }
  .e-warn,
  .warn-note {
    color: var(--shu);
    font-size: 0.74rem;
    margin: 0;
  }
  .unused-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.78rem;
  }
  .prune-note,
  .muted {
    margin: 0;
    color: var(--ink-3);
    font-size: 0.76rem;
  }
  .dlg-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 5px 10px;
    cursor: pointer;
    font: inherit;
    font-size: 0.8rem;
  }
  .btn.primary {
    background: var(--akari);
    border-color: var(--akari);
    color: var(--bg);
  }
  .btn.danger {
    color: var(--shu);
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
