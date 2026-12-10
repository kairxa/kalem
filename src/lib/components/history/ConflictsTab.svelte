<script lang="ts">
  import { tick } from 'svelte';
  import { resolveAsset } from '../../assets';
  import { isEnabled } from '../../flags';
  import { t } from '../../i18n';
  import { ipc, type Resolution, type SketchDoc } from '../../ipc';
  import type { ConflictOrder } from '../../ipc/types/ConflictOrder';
  import { conflicts } from '../../stores/conflicts.svelte';
  import { mobile } from '../../mobile/hooks.svelte';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { MAX_FRAMES, MAX_STROKES, MAX_TOTAL_POINTS, SKETCH_PAPER } from '../../storyboard/sketch';
  import { sketchToSvgDataUri } from '../../storyboard/sketchRender';
  import Icon from '../ui/Icon.svelte';
  import { listMove, paragraphRows } from '../../stores/history';
  import { countText, formatNumber, stats } from '../../stores/stats.svelte';
  import { trail } from '../../stores/tree';
  import { ui } from '../../stores/ui.svelte';
  import Select from '../ui/Select.svelte';
  import DiffText from './DiffText.svelte';
  import { dateTime, sourceName } from './labels';

  const uid = $props.id();
  let listEl = $state<HTMLElement>();
  let mergeEl = $state<HTMLTextAreaElement>();
  let viewEl = $state<HTMLElement>();
  let theirsEl = $state<HTMLPreElement>();
  let keepBtn = $state<HTMLButtonElement>();
  let takeBtn = $state<HTMLButtonElement>();
  let cleanupBtn = $state<HTMLButtonElement>();
  let discardBtn = $state<HTMLButtonElement>();
  let heading = $state<HTMLHeadingElement>();
  let confirmingTake = $state(false);
  let keepConfirmBtn = $state<HTMLButtonElement>();
  let viewScrolled = $state(false);
  let theirsOverflowRight = $state(false);
  let lastAutoScroll = 0;
  let userScrolled = false;
  let lastDetailId: string | null = null;

  const detail = $derived(conflicts.detail);
  const copy = $derived(conflicts.guarded ? conflicts.presentation : null);
  const comparison = $derived(conflicts.comparison);
  const folder = $derived(copy !== null && detail?.info.kind === 'folder');
  const sketch = $derived(detail?.info.kind === 'sketch');
  const cleanup = $derived(comparison?.cleanup_pending ?? false);
  const refused = $derived(comparison?.saved_refusal ?? null);
  const recoveryOnly = $derived(refused !== null);
  const labels = $derived(detail && copy ? copy.labels(detail.info, recoveryOnly) : null);
  const visible = $derived(conflicts.visible);
  const guardedLine = $derived(copy && (cleanup ? copy.cleanup : refused === 'deferred' ? copy.firstPending :
    refused === 'unsafe_target' ? copy.unsafe : refused ? (folder ? copy.invalidOrder : copy.unsafe) : ''));
  const confirming = $derived(conflicts.confirmingMine || confirmingTake);
  $effect(() => {
    conflicts.selectedId;
    confirmingTake = false;
  });
  const rows = $derived(detail ? paragraphRows(detail.diff.ops) : []);
  const unit = $derived(stats.unit);
  const same = $derived(!!detail && !sketch && detail.diff.ops.every((op) => op.kind === 'equal'));
  let sketchBusy = $state(false);

  function parseSketchPreview(raw: string | null): { uri: string; strokes: number; frames: number } | null {
    if (!raw) return null;
    try {
      const parsed = JSON.parse(raw) as Partial<SketchDoc>;
      if (
        parsed?.v !== 1 ||
        !Array.isArray(parsed.vb) ||
        parsed.vb.length !== 2 ||
        !Number.isFinite(Number(parsed.vb[0])) ||
        !Number.isFinite(Number(parsed.vb[1])) ||
        Number(parsed.vb[0]) <= 0 ||
        Number(parsed.vb[1]) <= 0 ||
        !parsed.layers?.rough ||
        !parsed.layers?.ink ||
        !Array.isArray(parsed.strokes) ||
        !Array.isArray(parsed.frames)
      ) {
        return null;
      }
      if (parsed.strokes.length > MAX_STROKES || parsed.frames.length > MAX_FRAMES) return null;
      let totalPts = 0;
      for (const s of parsed.strokes) {
        if (!s || !Array.isArray(s.pts)) return null;
        totalPts += s.pts.length;
        if (totalPts > MAX_TOTAL_POINTS) return null;
      }
      const doc = parsed as SketchDoc;
      return {
        uri: sketchToSvgDataUri(doc),
        strokes: doc.strokes.length,
        frames: doc.frames.length,
      };
    } catch {
      return null;
    }
  }

  const sketchMine = $derived(sketch ? parseSketchPreview(detail?.mine ?? null) : null);
  const sketchTheirs = $derived(sketch ? parseSketchPreview(detail?.theirs ?? null) : null);

  async function combineSketchConflict() {
    if (!detail || detail.info.kind !== 'sketch' || sketchBusy || conflicts.busy) return;
    sketchBusy = true;
    try {
      await ipc.storyboardSketchCombine(
        detail.info.path,
        detail.info.id,
        comparison?.revision ?? null,
        'combine',
        null,
      );
      await conflicts.load();
    } catch (e) {
      ui.report(e);
    } finally {
      sketchBusy = false;
    }
  }

  async function openConflictInSketch() {
    if (!detail || detail.info.kind !== 'sketch' || !isEnabled('storyboardCanvas')) return;
    const targetRel = detail.info.path;
    const comicRows = binder.rows.filter((r) => r.node.kind === 'doc' && r.node.doc_type === 'comic');
    const { parseStoryboard } = await import('../../storyboard/ast');
    const { storyboardStore } = await import('../../storyboard/store.svelte');
    for (const row of comicRows) {
      let body = editorSession.bodyOf(row.node.id);
      if (body === undefined) {
        try {
          body = (await ipc.docRead(row.node.id)).body;
        } catch {
          continue;
        }
      }
      const parsed = parseStoryboard(body);
      const blk = parsed.blocks.find(
        (b) => b.rough && resolveAsset(row.node.path, b.rough.path) === targetRel,
      );
      if (blk) {
        await binder.select(row.node.id);
        ui.view = 'write';
        if (!storyboardStore.checkAttachAllowed(row.node.id, blk.index)) return;
        const fmt = row.node.comic?.format ?? project.info?.storyboard?.format ?? 'manga';
        storyboardStore.selectedBlock = blk.index;
        storyboardStore.openSketch({
          docId: row.node.id,
          docPath: row.node.path,
          blockIndex: blk.index,
          format: fmt,
        });
        return;
      }
    }
    ui.toast(t('storyboard.sketchConflictUnlinked'), 'info');
  }
  const both = $derived(!!detail && !detail.diff.inserted[unit] && !detail.diff.deleted[unit]);
  const added = $derived(detail ? countText(`+${formatNumber(detail.diff.inserted[unit])}`, detail.diff.inserted[unit] === 1, unit) : '');
  const removed = $derived(detail ? countText(`\u2212${formatNumber(detail.diff.deleted[unit])}`, detail.diff.deleted[unit] === 1, unit) : '');

  function toastClearance(box: DOMRect): number {
    let clearance = 24;
    for (const toast of document.querySelectorAll<HTMLElement>('[data-testid="toast"]')) {
      const tr = toast.getBoundingClientRect();
      if (tr.width <= 0 || tr.height <= 0) continue;
      if (tr.left < box.right && tr.right > box.left && tr.top < box.bottom && tr.bottom > box.top) {
        clearance = Math.max(clearance, Math.ceil(box.bottom - tr.top) + 16);
      }
    }
    return clearance;
  }

  function onViewScroll() {
    const top = viewEl?.scrollTop ?? 0;
    viewScrolled = top > 0;
    if (Math.abs(top - lastAutoScroll) > 2) userScrolled = true;
  }

  function syncTheirsOverflow() {
    const el = theirsEl;
    theirsOverflowRight = !!el && el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
  }

  $effect(() => {
    const el = theirsEl;
    void detail?.theirs;
    void conflicts.merging;
    if (!el) {
      theirsOverflowRight = false;
      return;
    }
    syncTheirsOverflow();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(syncTheirsOverflow);
    ro.observe(el);
    return () => ro.disconnect();
  });

  let arrivalSeq = 0;

  function isArrivalTargetCurrent(id: string, seq: number): boolean {
    return (
      seq === arrivalSeq &&
      !userScrolled &&
      conflicts.merging === null &&
      detail?.info.id === id &&
      detail?.info.id === conflicts.selectedId
    );
  }

  function findArrivalAnchorTop(col: HTMLElement, crTop: number, frBottom: number, ceiling: number, limit: number): number {
    const cells = [...col.querySelectorAll<HTMLElement>('.cview .cell')];
    for (let i = 0; i < cells.length; i += 2) {
      const top = cells[i].getBoundingClientRect().top;
      if (top > crTop) break;
      const shift = top - ceiling;
      if (frBottom - shift <= limit) return top;
    }
    return crTop;
  }

  function applyArrivalScroll(id: string, seq: number) {
    if (!isArrivalTargetCurrent(id, seq)) return;
    const col = viewEl;
    if (!col || !col.isConnected) return;
    col.scrollTop = 0;
    lastAutoScroll = 0;
    viewScrolled = false;
    const first = col.querySelector<HTMLElement>('.cview ins, .cview del');
    if (!first) return;
    const box = col.getBoundingClientRect();
    if (box.height <= 0) return;
    const chead = col.querySelector<HTMLElement>('.chead');
    const colheads = col.querySelector<HTMLElement>('.colheads');
    const ch = chead ? chead.getBoundingClientRect().height : headH;
    const colheadsH = colheads ? colheads.getBoundingClientRect().height : 0;
    const ceiling = box.top + Math.max(0, ch - 2) + colheadsH + 24;
    const limit = box.bottom - toastClearance(box);
    const cell = first.closest<HTMLElement>('.cell') ?? first;
    const fr = first.getBoundingClientRect();
    const cr = cell.getBoundingClientRect();
    const currentCeiling = (colheads ? colheads.getBoundingClientRect().bottom : box.top + ch) + 12;
    if (cr.top >= currentCeiling && fr.bottom <= limit) return;
    const anchorTop = findArrivalAnchorTop(col, cr.top, fr.bottom, ceiling, limit);
    const nextTop = Math.max(0, Math.round(col.scrollTop + anchorTop - ceiling));
    col.scrollTop = nextTop;
    lastAutoScroll = col.scrollTop;
    viewScrolled = col.scrollTop > 0;
  }

  $effect(() => {
    const id = detail?.info.id ?? null;
    const merging = conflicts.merging !== null;
    void ui.toasts.length;
    const col = viewEl;
    if (!id) {
      arrivalSeq++;
      lastDetailId = null;
      userScrolled = false;
      viewScrolled = false;
      return;
    }
    const switched = id !== lastDetailId;
    if (switched) {
      lastDetailId = id;
      userScrolled = false;
    }
    if (merging || userScrolled || !col) {
      arrivalSeq++;
      return;
    }
    const seq = ++arrivalSeq;
    let cancelled = false;
    let frame: number | null = null;
    const schedule = () => {
      if (cancelled || seq !== arrivalSeq || userScrolled || conflicts.merging !== null) return;
      if (frame !== null) cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        frame = null;
        if (!cancelled) applyArrivalScroll(id, seq);
      });
    };
    void tick().then(() => {
      if (!cancelled) applyArrivalScroll(id, seq);
    });
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(schedule) : null;
    ro?.observe(col);
    for (const toast of document.querySelectorAll<HTMLElement>('[data-testid="toast"]')) ro?.observe(toast);
    return () => {
      cancelled = true;
      arrivalSeq++;
      if (frame !== null) cancelAnimationFrame(frame);
      ro?.disconnect();
    };
  });
  const current = $derived(conflicts.selectedId ?? visible[0]?.id ?? null);
  const where = $derived.by(() => {
    const info = detail?.info;
    if (!info || folder) return '';
    if (info.kind !== 'doc') return info.path;
    return (info.doc_id && binder.tree ? trail(binder.tree, info.doc_id) : []).slice(0, -1).join(' › ');
  });

  $effect(() => {
    void conflicts.merging;
    if (!mergeEl) return;
    mergeEl.style.height = 'auto';
    mergeEl.style.height = `${mergeEl.scrollHeight + 2}px`;
  });

  async function onkeydown(e: KeyboardEvent) {
    if (conflicts.busy) return;
    const ids = visible.map((c) => c.id);
    const next = listMove(e.key, Math.max(0, current ? ids.indexOf(current) : 0), ids.length);
    if (next === null) return;
    e.preventDefault();
    await conflicts.open(ids[next]);
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-conflict-id="${CSS.escape(ids[next])}"]`)?.focus();
  }

  async function startMerge() {
    conflicts.startMerge();
    await tick();
    mergeEl?.focus({ preventScroll: true });
    mergeEl?.setSelectionRange(0, 0);
    if (mergeEl) mergeEl.scrollTop = 0;
    if (viewEl) viewEl.scrollTop = 0;
  }

  let headH = $state(0);

  async function askChoice(take = false) {
    if (conflicts.busy) return;
    if (take) confirmingTake = true;
    else conflicts.confirmingMine = true;
    await tick();
    keepConfirmBtn?.focus();
    keepConfirmBtn?.closest('.asking')?.scrollIntoView({ block: 'nearest' });
  }

  async function unaskChoice() {
    if (conflicts.busy) return;
    const take = confirmingTake;
    confirmingTake = false;
    conflicts.confirmingMine = false;
    await tick();
    ((take ? takeBtn : keepBtn) ?? cleanupBtn ?? keepBtn ?? viewEl?.querySelector<HTMLElement>('h2'))?.focus();
  }

  function onAskKey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    void unaskChoice();
  }

  function conflictsTab(): HTMLElement | null {
    return document.querySelector<HTMLElement>('[data-testid="history-tab-conflicts"]');
  }

  async function finishPrepared(choice: Resolution) {
    if (conflicts.busy) return;
    const id = conflicts.selectedId;
    const tab = conflictsTab();
    tab?.focus({ preventScroll: true });
    await resolve(choice, true);
    if (id === conflicts.selectedId && document.activeElement === tab) {
      (cleanupBtn ?? (comparison?.pending_finishable ? heading : discardBtn) ?? heading)?.focus();
    }
  }

  async function discardPrepared(choice: Resolution) {
    if (conflicts.busy) return;
    const tab = conflictsTab();
    tab?.focus({ preventScroll: true });
    const id = conflicts.selectedId;
    const discarded = await conflicts.discardPrepared(choice);
    if (discarded && id === conflicts.selectedId) confirmingTake = false;
    await tick();
    if (document.activeElement !== tab && document.activeElement !== document.body) return;
    if (id === conflicts.selectedId && heading?.isConnected) {
      (discarded ? keepBtn ?? heading : heading).focus();
    } else {
      (listEl?.querySelector<HTMLElement>('[tabindex="0"]') ?? tab)?.focus();
    }
  }

  async function handleUnresolvedFocus() {
    if (copy && (cleanup || recoveryOnly || conflicts.notice === copy.stale)) {
      confirmingTake = false;
      conflicts.confirmingMine = false;
      await tick();
    }
    if (copy && document.activeElement === document.body) {
      (cleanupBtn ?? keepBtn ?? mergeEl ?? viewEl?.querySelector<HTMLElement>('h2'))?.focus();
    }
  }

  async function focusAfterResolve(index: number) {
    const adjacent = copy && visible[Math.min(Math.max(0, index), visible.length - 1)];
    const next = adjacent
      ? listEl?.querySelector<HTMLElement>(`[data-conflict-id="${CSS.escape(adjacent.id)}"]`)
      : listEl?.querySelector<HTMLElement>('[tabindex="0"]');
    if (next && adjacent) {
      await conflicts.open(adjacent.id);
      await tick();
    }
    if (!viewEl?.isConnected) return;
    if (next?.isConnected) next.focus();
    else conflictsTab()?.focus();
  }

  async function resolve(resolution: Resolution, preparedOnly?: true) {
    const index = visible.findIndex((row) => row.id === conflicts.selectedId);
    const resolved = await conflicts.resolve(resolution, preparedOnly);
    await tick();
    if (!viewEl?.isConnected) return;
    if (!resolved) {
      await handleUnresolvedFocus();
      return;
    }
    await focusAfterResolve(index);
  }
</script>

{#snippet preparedChoice(choice: Resolution, testid: string)}
  {#if copy && labels}
    <div class="prepared">
      <p class="ask" role="status" data-testid={testid}>
        {comparison?.pending_finishable
          ? copy.prepared(choice.kind === 'mine' ? labels.keep : choice.kind === 'theirs' ? labels.take : t('conflict.merge'))
          : copy.stale}
      </p>
      <div class="actions end">
        <button class="quiet" data-testid="conflict-discard-prepared" bind:this={discardBtn} aria-disabled={conflicts.busy}
          onclick={() => void discardPrepared(choice)}>{copy.discardPrepared}</button>
        {#if comparison?.pending_finishable}
          <button class="act primary" data-testid="conflict-finish-prepared" aria-disabled={conflicts.busy}
            onclick={() => void finishPrepared(choice)}>{copy.finishPrepared}</button>
        {/if}
      </div>
    </div>
  {/if}
{/snippet}

{#snippet orderList(order: ConflictOrder | undefined, other: ConflictOrder | undefined)}
  {#if copy && order?.kind === 'order'}
    {#if order.entries.length}
      <ol data-testid="conflict-order-list">
        {#each order.entries as entry (entry.position)}
          {@const title = entry.title ?? copy.itemUnavailable}
          {@const otherAt = other?.kind === 'order' ? other.entries.find((e) => e.position === entry.position) : undefined}
          {@const moved = other?.kind === 'order' && (!otherAt || otherAt.id !== entry.id)}
          <li class:moved value={entry.position} aria-label={copy.position(title, entry.position, order.entries.length)}>{title}</li>
        {/each}
      </ol>
    {:else}
      <p class="empty">{copy.emptyOrder}</p>
    {/if}
  {:else if order?.kind === 'missing'}
    <p class="empty">{t('conflict.mineGone')}</p>
  {/if}
{/snippet}

<div class="conflicts" data-phone-detail={mobile.isPhone && detail && detail.info.id === conflicts.selectedId ? 'true' : undefined}>
  <div class="list-col">
    {#if copy}
      <div class="filter">
        <span id="{uid}-source">{copy.filter}</span>
        <Select testid="conflict-source-filter" labelledby="{uid}-source" value={conflicts.filter} disabled={conflicts.busy}
          options={[{ value: 'all', label: copy.all }, { value: 'kalem-sync', label: sourceName('kalem-sync') }]}
          onchange={(value) => conflicts.setFilter(value === 'kalem-sync' ? 'kalem-sync' : 'all')} />
      </div>
    {/if}
    {#if visible.length}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions (arrow keys move between the buttons inside) -->
      <ul class="clist" aria-label={t('conflict.listLabel')} data-testid="conflict-list" bind:this={listEl} {onkeydown}>
        {#each visible as c (c.id)}
          <li>
            <button
              class="row"
              class:sel={c.id === conflicts.selectedId}
              data-testid="conflict-row"
              data-source={c.source}
              data-conflict-id={c.id}
              tabindex={c.id === current ? 0 : -1}
              aria-current={c.id === conflicts.selectedId ? 'true' : undefined}
              onclick={() => void conflicts.open(c.id)}
            >
              <span class="dot" aria-hidden="true"></span>
              <span class="body">
                <span class="name">{c.title}</span>
                <span class="meta"><span>{sourceName(c.source)}</span><span>{dateTime(c.found_at)}</span></span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="empty" data-testid="conflict-empty">{t('conflict.none')}</p>
    {/if}
  </div>

  <div class="view-col" bind:this={viewEl} onscroll={onViewScroll} style:scroll-padding-top="{headH + 46}px">
    {#if copy}<p class="notice" role="status" data-testid="conflict-feedback">{
      comparison?.pending_resolution && !comparison.pending_finishable && !cleanup && conflicts.merging === null &&
        conflicts.notice === copy.stale ? '' : conflicts.notice
    }</p>{/if}
    {#if detail && detail.info.id === conflicts.selectedId}
      {@const info = detail.info}
      {#if mobile.isPhone}
        <button type="button" class="back-list" data-testid="conflict-back-list" disabled={conflicts.busy} onclick={() => conflicts.close()}>
          <Icon name="chev" size={12} class="back-chev" /><span>{t('conflict.backToList')}</span>
        </button>
      {/if}
      <section class="cview" data-testid="conflict-view" data-layout="side" aria-labelledby="{uid}-h">
        <header class="chead" bind:clientHeight={headH}>
          <div>
            <span class="label-caps">{t('conflict.kicker', { source: sourceName(info.source), when: dateTime(info.found_at) })}</span>
            {#if copy}
              <h2 id="{uid}-h" tabindex="-1" bind:this={heading} data-testid="conflict-heading">{info.title}</h2>
            {:else}
              <h2 id="{uid}-h">{info.title}</h2>
            {/if}
            {#if where}<p class="path" title={info.path || undefined}>{where}</p>{/if}
            {#if !folder && !sketch && conflicts.merging === null}
              <p class="sum" data-testid="conflict-summary">
                {#if same}
                  {t('compare.same')}
                {:else}
                  {#if both || detail.diff.inserted[unit]}<span class="plus">{added}</span>{/if}
                  {#if both || detail.diff.deleted[unit]}<span class="minus">{removed}</span>{/if}
                {/if}
              </p>
            {/if}
          </div>
          {#if cleanup && copy && comparison?.pending_resolution}
            <button class="act" data-testid="conflict-cleanup-retry" bind:this={cleanupBtn}
              aria-disabled={conflicts.busy} onclick={() => void resolve(comparison!.pending_resolution!)}>{copy.retryCleanup}</button>
          {:else if conflicts.merging === null && !confirming}
            {#if copy && comparison?.pending_resolution}
              {@render preparedChoice(comparison.pending_resolution, 'conflict-prepared')}
            {/if}
            <div class="actions">
              <button class="act" data-testid="conflict-keep-mine" bind:this={keepBtn}
                disabled={!copy && conflicts.busy} aria-disabled={copy ? conflicts.busy : undefined} onclick={() => void askChoice()}>
                {labels?.keep ?? t('conflict.keepMine')}
              </button>
              {#if !recoveryOnly}
                <button class="act" data-testid="conflict-take-theirs" bind:this={takeBtn}
                  disabled={!copy && conflicts.busy} aria-disabled={copy ? conflicts.busy : undefined}
                  onclick={() => { if (copy) void askChoice(true); else void resolve({ kind: 'theirs' }); }}>
                  {labels?.take ?? t('conflict.takeTheirs')}
                </button>
                {#if sketch}
                  <button
                    class="act primary"
                    data-testid="conflict-sketch-combine"
                    disabled={conflicts.busy || sketchBusy || !sketchMine || !sketchTheirs}
                    onclick={() => void combineSketchConflict()}
                  >
                    {t('storyboard.sketchCombineBoth')}
                  </button>
                  {#if isEnabled('storyboardCanvas')}
                    <button
                      class="act"
                      data-testid="conflict-sketch-open"
                      disabled={conflicts.busy || sketchBusy}
                      onclick={() => void openConflictInSketch()}
                    >
                      {t('storyboard.sketchOpenInSketch')}
                    </button>
                  {/if}
                {:else if !folder}
                  <button class="act" data-testid="conflict-merge" disabled={conflicts.busy} onclick={() => void startMerge()}>
                    {t('conflict.merge')}
                  </button>
                {/if}
              {/if}
            </div>
          {/if}
        </header>
        {#if confirming && !cleanup && conflicts.merging === null}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions (Esc cancels the question) -->
          <div class="asking" role="group" aria-labelledby="{uid}-ask" onkeydown={onAskKey}>
            <p class="ask" id="{uid}-ask">{confirmingTake ? labels?.confirmTake :
              labels?.confirmKeep ?? t('conflict.keepMineAsk', { source: sourceName(info.source) })}</p>
            {#if copy && comparison?.pending_resolution}
              {@render preparedChoice(comparison.pending_resolution, 'conflict-prepared-before-choice')}
            {/if}
            {#if confirmingTake && comparison?.folder?.metadata_changed && copy}
              <p class="ask">{copy.metadata}</p>
            {/if}
            <div class="actions end">
              <button class="quiet" onclick={() => void unaskChoice()}>{t('conflict.cancel')}</button>
              <button class="act primary" data-testid={confirmingTake ? 'conflict-take-theirs-confirm' : 'conflict-keep-mine-confirm'}
                bind:this={keepConfirmBtn} disabled={!copy && conflicts.busy} aria-disabled={copy ? conflicts.busy : undefined}
                onclick={() => void resolve({ kind: confirmingTake ? 'theirs' : 'mine' })}>
                {confirmingTake ? labels?.take : labels?.keep ?? t('conflict.keepMine')}
              </button>
            </div>
          </div>
        {/if}
        {#if !guardedLine || guardedLine !== conflicts.notice}
          <p class="lede" class:ruled={conflicts.merging !== null || folder}>
            {guardedLine || (folder && copy ? copy.order : labels?.intro ?? t('conflict.lede'))}
          </p>
        {/if}
        {#if folder}
          <div class="cols" data-testid="conflict-order-compare">
            <div class="col"><h3 class="label-caps">{labels?.current}</h3>{@render orderList(comparison?.folder?.current, comparison?.folder?.saved)}</div>
            <div class="col"><h3 class="label-caps">{labels?.saved}</h3>{@render orderList(comparison?.folder?.saved, comparison?.folder?.current)}</div>
          </div>
        {:else if sketch}
          <div class="cols sketch-compare" data-testid="conflict-sketch-compare">
            <div class="col sketch-side">
              <h3 class="label-caps">{labels?.current ?? t('conflict.mine')}</h3>
              {#if sketchMine}
                <img class="sketch-cmp-img" style:background={SKETCH_PAPER} src={sketchMine.uri} alt={t('conflict.mine')} />
                <p class="sketch-cmp-meta">{t('storyboard.sketchStats', { strokes: sketchMine.strokes, frames: sketchMine.frames })}</p>
              {:else}
                <p class="empty">{t('conflict.mineGone')}</p>
              {/if}
            </div>
            <div class="col sketch-side">
              <h3 class="label-caps">{labels?.saved ?? t('conflict.theirs', { source: sourceName(info.source) })}</h3>
              {#if sketchTheirs}
                <img class="sketch-cmp-img" style:background={SKETCH_PAPER} src={sketchTheirs.uri} alt={t('conflict.theirs', { source: sourceName(info.source) })} />
                <p class="sketch-cmp-meta">{t('storyboard.sketchStats', { strokes: sketchTheirs.strokes, frames: sketchTheirs.frames })}</p>
              {:else}
                <p class="empty">{t('storyboard.missingRough')}</p>
              {/if}
            </div>
          </div>
        {:else if conflicts.merging !== null}
          <div class="cols">
            <div class="col">
              <label class="label-caps" for="{uid}-merge">{t('conflict.mergeLabel')}</label>
              <textarea
                id="{uid}-merge"
                class="merge"
                class:code={info.kind !== 'doc'}
                data-testid="conflict-merge-text"
                spellcheck="false"
                bind:this={mergeEl}
                bind:value={conflicts.merging}
                aria-invalid={conflicts.error ? 'true' : undefined}
                aria-describedby={conflicts.error ? `${uid}-err` : undefined}
              ></textarea>
              {#if conflicts.error}
                <p class="err" id="{uid}-err" role="alert" data-testid="conflict-merge-error">{conflicts.error}</p>
              {/if}
              <div class="actions end">
                <button class="quiet" onclick={() => { if (!conflicts.busy) conflicts.cancelMerge(); }}>{t('conflict.mergeCancel')}</button>
                <button class="act primary" data-testid="conflict-merge-save" disabled={!copy && conflicts.busy} aria-disabled={copy ? conflicts.busy : undefined} onclick={() => void resolve({ kind: 'merged', text: conflicts.merging ?? '' })}>
                  {t('conflict.mergeSave')}
                </button>
              </div>
            </div>
            <div class="col">
              <h3 class="label-caps">{labels?.saved ?? t('conflict.theirs', { source: sourceName(info.source) })}</h3>
              <div class:theirs-frame={info.kind !== 'doc'} class:overflow-r={info.kind !== 'doc' && theirsOverflowRight}>
                <!-- svelte-ignore a11y_no_noninteractive_tabindex (scrollable code region for keyboard users) -->
                <pre
                  class="theirs"
                  class:code={info.kind !== 'doc'}
                  bind:this={theirsEl}
                  onscroll={syncTheirsOverflow}
                  role={info.kind !== 'doc' ? 'region' : undefined}
                  aria-label={info.kind !== 'doc' ? (labels?.saved ?? t('conflict.theirs', { source: sourceName(info.source) })) : undefined}
                  tabindex={info.kind !== 'doc' ? 0 : undefined}
                >{detail.theirs}</pre>
              </div>
            </div>
          </div>
        {:else}
          <div class="cols rows">
            <div class="colheads" class:scrolled={viewScrolled} style:top="{Math.max(0, headH - 24)}px">
              <h3 class="label-caps">{labels?.current ?? t('conflict.mine')}</h3>
              <h3 class="label-caps">{labels?.saved ?? t('conflict.theirs', { source: sourceName(info.source) })}</h3>
            </div>
            {#if detail.mine === null}
              <p class="empty">{t('conflict.mineGone')}</p>
              <div class="cell"><DiffText ops={detail.diff.ops} side="new" /></div>
            {:else}
              {#each rows as row, i (i)}
                <div class="cell"><DiffText ops={row} side="old" /></div>
                <div class="cell"><DiffText ops={row} side="new" /></div>
              {/each}
            {/if}
          </div>
        {/if}
      </section>
    {:else if visible.length}
      <p class="hint">{t('conflict.chooseHint')}</p>
    {/if}
  </div>
</div>

<style>
  .conflicts {
    display: grid;
    grid-template-columns: minmax(240px, 300px) minmax(0, 1fr);
    gap: 36px;
    height: 100%;
  }
  .list-col,
  .view-col {
    min-height: 0;
    overflow-y: auto;
    padding: 22px 8px 48px 10px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .view-col {
    padding-bottom: 180px;
  }
  .filter {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0 0 12px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .notice {
    position: relative;
    z-index: 2;
    color: var(--ink-2);
    font-size: 13px;
    margin: 0 0 22px;
  }
  .notice:empty { margin: 0; }
  .col ol {
    margin: 0;
    padding-inline-start: 20px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.45;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .col ol li {
    padding: 2px 6px;
    border-radius: 4px;
  }
  .col ol li::marker {
    font-family: var(--sans);
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .col ol li.moved {
    background: color-mix(in oklch, var(--kuchiba) 11%, transparent);
  }
  .col ol li.moved::marker {
    color: var(--kuchiba);
  }
  .clist {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .row {
    position: relative;
    width: 100%;
    display: flex;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 6px;
    text-align: left;
    color: var(--ink-2);
  }
  .row:hover,
  .row.sel {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .row.sel::before {
    content: '';
    position: absolute;
    left: -9px;
    top: 10px;
    bottom: 10px;
    width: 2px;
    border-radius: 2px;
    background: var(--akari);
  }
  .row:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .dot {
    flex: none;
    width: 6px;
    height: 6px;
    margin: 8px 5px 0;
    border-radius: 50%;
    background: color-mix(in oklch, var(--kuchiba) 62%, var(--shu));
  }
  .body {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-family: var(--serif);
    font-size: 16px;
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    gap: 10px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .chead {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    flex-wrap: wrap;
    gap: 12px 24px;
    position: sticky;
    top: -22px;
    z-index: 2;
    margin: -22px -8px 0 -10px;
    padding: 22px 8px 12px 10px;
    background: var(--bg);
    border-bottom: 1px solid var(--line-soft);
  }

  .chead h2 {
    margin: 6px 0 2px;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 24px;
    line-height: 1.25;
    color: var(--ink);
    text-wrap: balance;
  }
  .path {
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .lede {
    margin: 14px 0 18px;
    font-size: 13px;
    color: var(--ink-3);
  }
  .lede.ruled {
    margin-bottom: 22px;
    padding-bottom: 14px;
    border-bottom: 1px solid var(--line-soft);
  }
  .sum {
    margin: 8px 0 0;
    display: flex;
    gap: 12px;
    align-items: center;
    font-size: 12.5px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .plus {
    background: var(--ins-bg);
    color: var(--ink);
    padding: 0 5px;
    border-radius: 2px;
    text-decoration: underline 1px var(--ins-line);
    text-underline-offset: 3px;
  }
  .minus {
    background: color-mix(in oklch, var(--del-ink) 16%, transparent);
    color: var(--ink-2);
    padding: 0 5px;
    border-radius: 2px;
  }
  .asking {
    margin: 14px 0 0;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg-raise);
  }
  .ask {
    margin: 0 0 10px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .prepared { margin-bottom: 10px; }
  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    align-items: center;
  }
  .actions.end {
    justify-content: flex-end;
  }
  .act {
    padding: 4px 13px;
    border-radius: 999px;
    border: 1px solid var(--line);
    font-size: 13px;
    color: var(--ink-2);
    transition:
      color 0.15s,
      border-color 0.15s,
      background-color 0.15s;
  }
  .act:hover,
  .act:focus-visible {
    color: var(--ink);
    border-color: var(--ink-3);
    background: var(--bg-raise);
  }
  .act.primary {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--akari);
  }
  .act.primary:hover,
  .act.primary:focus-visible {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    border-color: var(--akari);
    color: var(--ink);
  }
  .quiet {
    padding: 4px 10px;
    border-radius: 6px;
    font-size: 13px;
    color: var(--ink-2);
    transition:
      color 0.15s,
      background-color 0.15s;
  }
  .quiet:hover {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .cols {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    column-gap: 40px;
    row-gap: calc(16px * var(--prose-leading));
    align-items: start;
  }
  .cols::before {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: 50%;
    border-left: 1px solid var(--line-soft);
  }
  .colheads {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    column-gap: 40px;
    position: sticky;
    z-index: 1;
    background: var(--bg);
    margin: -14px -8px calc(12px - 16px * var(--prose-leading)) -10px;
    padding: 14px 8px 9px 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  .colheads::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: calc(100% + 1px);
    height: 22px;
    background: linear-gradient(
      to bottom,
      var(--bg) 0%,
      color-mix(in oklch, var(--bg) 72%, transparent) 45%,
      transparent 100%
    );
    opacity: 0;
    transition: opacity 120ms ease;
    pointer-events: none;
  }
  .colheads.scrolled::after {
    opacity: 1;
  }
  .colheads h3 {
    margin: 0;
    font-weight: 400;
  }
  .cell {
    min-width: 0;
  }
  .col {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .col h3,
  .col label {
    margin: 0;
    font-weight: 400;
  }
  .cols :global(.diff) {
    font-size: 16px;
  }
  .merge {
    min-height: 320px;
    resize: none;
    overflow: hidden;
    padding: 10px 12px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.6;
    caret-color: var(--akari);
  }
  .merge:focus {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, var(--line));
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
  }
  .merge[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .merge[aria-invalid='true']:focus {
    border-color: var(--shu);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--shu);
  }
  .err {
    margin: 0;
    font-size: 13px;
    color: var(--shu);
  }
  .theirs-frame {
    position: relative;
    border: 1px solid var(--line-soft);
    border-radius: 4px;
    background: var(--bg-drawer);
    overflow: hidden;
  }
  .theirs-frame:has(> .theirs.code:focus-visible) {
    border-color: color-mix(in oklch, var(--akari) 60%, var(--line));
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
  }
  .theirs-frame.overflow-r::after {
    content: '';
    position: absolute;
    top: 0;
    right: 0;
    bottom: 8px;
    width: 20px;
    background: linear-gradient(to right, transparent, var(--bg-drawer) 88%);
    pointer-events: none;
  }
  .theirs {
    margin: 0;
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.6;
    color: var(--ink-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .merge.code,
  .theirs.code {
    font-family: ui-monospace, 'Cascadia Mono', 'DejaVu Sans Mono', monospace;
    font-size: 13.5px;
    line-height: 1.55;
    white-space: pre;
    overflow-wrap: normal;
    overflow-x: auto;
    tab-size: 2;
  }
  .theirs.code {
    padding: 10px 12px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .theirs.code:focus-visible {
    outline: none;
  }
  .merge.code {
    overflow-y: hidden;
  }
  .empty,
  .hint {
    margin: 8px 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    color: var(--ink-3);
    max-width: 46ch;
  }
  .hint {
    margin-top: 12vh;
  }
  @container history (max-width: 860px) {
    .conflicts {
      grid-template-columns: minmax(200px, 236px) minmax(0, 1fr);
      gap: 20px;
    }
    .cols,
    .colheads {
      column-gap: 24px;
    }
  }
  @container history (max-width: 680px) {
    .conflicts {
      grid-template-columns: minmax(185px, 208px) minmax(0, 1fr);
      gap: 14px;
    }
  }
  .sketch-side {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sketch-cmp-img {
    max-width: 100%;
    max-height: 320px;
    object-fit: contain;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .sketch-cmp-meta {
    margin: 0;
    font-size: 0.78rem;
    color: var(--ink-2);
  }
</style>
