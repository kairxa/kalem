<script lang="ts">
  import { onMount, tick } from 'svelte';
  import {
    buildFamilyGraph,
    lineageFocusIds,
    type FamilyCluster,
    type PositionedCard,
  } from '../../codex/family-layout';
  import {
    computeCardVisiblePan,
    computeFrameCluster,
    computeTreePinchTransform,
    computeTreeStepZoom,
    directKinLabel,
    filterUnlinkedCharacters,
    formatLineageCaption,
    isSpouseBarVisible,
    nextCardIndex,
  } from '../../codex/family-viewport';
  import { portraitMonogram, portraitPosition, portraitSrc } from '../../codex/portrait';
  import { t } from '../../i18n';
  import type { CodexEntry, FamilyRelation } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { reducedMotion } from '../../actions/motion';
  import { assets } from '../../stores/assets.svelte';
  import { codex, inkOf } from '../../stores/codex.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import { openEntry } from './open';
  import FamilyTreeDock from './family/FamilyTreeDock.svelte';
  import FamilyTreeLinkModal from './family/FamilyTreeLinkModal.svelte';
  import FamilyTreeListView from './family/FamilyTreeListView.svelte';
  import FamilyTreeOverview from './family/FamilyTreeOverview.svelte';
  import FamilyTreeToolbar from './family/FamilyTreeToolbar.svelte';
  import FamilyTreeUnlinkedTray from './family/FamilyTreeUnlinkedTray.svelte';

  const graph = $derived(buildFamilyGraph(codex.entries));
  const characters = $derived(
    codex.entries.filter((e) => e.kind === 'character').sort((a, b) => a.title.localeCompare(b.title)),
  );

  let mode = $state<'canvas' | 'list'>('canvas');
  let overviewAll = $state(false);
  let activeClusterId = $state<string | null>(null);
  let selectedId = $state<string | null>(null);
  let focusedId = $state<string | null>(null);
  let trayOpen = $state(false);
  let unlinkedQuery = $state('');

  let stageEl = $state<HTMLDivElement>();
  let stageWidth = $state(0);
  let stageHeight = $state(0);
  let zoom = $state(1);
  let panX = $state(0);
  let panY = $state(0);
  let fitOverview = $state(false);
  let dragging = $state(false);
  let dragOrigin = { x: 0, y: 0, panX: 0, panY: 0, pointerId: -1, pending: false };
  let suppressCardClick = false;
  const activePointers = new Map<number, { x: number; y: number }>();
  let pinchState: { dist: number; midX: number; midY: number; zoom: number; panX: number; panY: number } | null = null;

  let linkOpen = $state(false);
  let linkFromId = $state('');
  let linkRelation = $state<FamilyRelation>('cousin');
  let linkOfId = $state('');
  let linkSaving = $state(false);

  const activeCluster = $derived<FamilyCluster | null>(
    graph.clusters.find((c) => c.id === activeClusterId) ?? graph.clusters[0] ?? null,
  );
  const visibleListClusters = $derived<FamilyCluster[]>(
    overviewAll ? graph.clusters : activeCluster ? [activeCluster] : [],
  );
  const selectedEntry = $derived<CodexEntry | null>(
    selectedId ? (graph.byId.get(selectedId) ?? null) : null,
  );
  const selectedRelations = $derived(
    selectedId ? (graph.relationsById.get(selectedId) ?? []) : [],
  );
  const focusSet = $derived<Set<string> | null>(
    focusedId && graph.byId.has(focusedId) ? lineageFocusIds(graph, focusedId) : null,
  );
  const filteredUnlinked = $derived(filterUnlinkedCharacters(graph.unlinked, unlinkedQuery));

  $effect(() => {
    const clusters = graph.clusters;
    if (clusters.length === 0) {
      activeClusterId = null;
      selectedId = null;
      focusedId = null;
      return;
    }
    if (!activeClusterId || !clusters.some((c) => c.id === activeClusterId)) {
      activeClusterId = clusters[0].id;
    }
    const cur = clusters.find((c) => c.id === activeClusterId) ?? clusters[0];
    if (selectedId && !cur.memberIds.includes(selectedId)) selectedId = null;
    if (focusedId && !cur.memberIds.includes(focusedId)) focusedId = null;
  });

  const overflowLeft = $derived(stageWidth > 40 && activeCluster !== null && panX < -10);
  const overflowRight = $derived(
    stageWidth > 40 && activeCluster !== null && panX + activeCluster.width * zoom > stageWidth + 10,
  );
  const overflowBottom = $derived(
    stageHeight > 40 && activeCluster !== null && panY + activeCluster.height * zoom > stageHeight + 10,
  );
  const activeCardById = $derived(
    activeCluster ? new Map(activeCluster.cards.map((c) => [c.entry.id, c])) : new Map<string, PositionedCard>(),
  );

  function frameCluster(cluster: FamilyCluster | null, fullOverview = false) {
    if (!cluster || !stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40) return;
    stageWidth = rect.width;
    stageHeight = rect.height;
    const framed = computeFrameCluster({
      cluster,
      graph,
      stageWidth: rect.width,
      stageHeight: rect.height,
      mobileActive: mobile.active,
      isPhone: mobile.isPhone,
      mobileForm: mobile.form,
      mode,
      overviewAll,
      trayOpen,
      selectedId,
      focusSet,
      fullOverview,
    });
    if (!framed) return;
    zoom = framed.zoom;
    panX = framed.panX;
    panY = framed.panY;
  }

  function togglePhoneFit() {
    if (!activeCluster) return;
    fitOverview = !fitOverview;
    frameCluster(activeCluster, fitOverview);
  }

  function ensureCardVisible(card: PositionedCard | null) {
    if (!card || !stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    const next = computeCardVisiblePan(card, rect.width, rect.height, zoom, panX, panY);
    if (!next) return;
    panX = next.panX;
    panY = next.panY;
  }

  $effect(() => {
    const cluster = activeCluster;
    const showCanvas = mode === 'canvas' && !overviewAll;
    void selectedId;
    void focusedId;
    if (!cluster || !showCanvas || !stageEl) return;
    const id = requestAnimationFrame(() => frameCluster(cluster));
    return () => cancelAnimationFrame(id);
  });

  $effect(() => {
    const el = stageEl;
    if (!el) return;
    stageWidth = el.clientWidth;
    stageHeight = el.clientHeight;
    const ro = new ResizeObserver(() => {
      stageWidth = el.clientWidth;
      stageHeight = el.clientHeight;
      if (mode === 'canvas' && !overviewAll && activeCluster) frameCluster(activeCluster, fitOverview);
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  onMount(() => {
    const returnId = ui.codexReturnId;
    if (returnId) {
      ui.codexReturnId = null;
      const cl = graph.clusters.find((c) => c.memberIds.includes(returnId));
      if (cl) {
        activeClusterId = cl.id;
        selectedId = returnId;
        overviewAll = false;
      }
      void tick().then(() => {
        stageEl?.querySelector<HTMLButtonElement>(`[data-entry-id="${CSS.escape(returnId)}"]`)?.focus();
      });
    }
  });

  function selectCluster(clusterId: string) {
    activeClusterId = clusterId;
    overviewAll = false;
    fitOverview = false;
    selectedId = null;
    focusedId = null;
  }

  function toggleFitAll() {
    if (graph.clusters.length > 1) {
      overviewAll = !overviewAll;
      if (overviewAll) {
        selectedId = null;
        focusedId = null;
      }
    } else if (activeCluster) {
      frameCluster(activeCluster);
    }
  }

  function stepZoom(delta: number) {
    if (!stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    const next = computeTreeStepZoom(zoom, delta, rect.width, rect.height, panX, panY);
    if (!next) return;
    zoom = next.zoom;
    panX = next.panX;
    panY = next.panY;
  }

  function onWheel(e: WheelEvent) {
    if (overviewAll) return;
    e.preventDefault();
    if (e.ctrlKey || e.metaKey) {
      stepZoom(e.deltaY < 0 ? 0.12 : -0.12);
    } else {
      panX -= Math.round(e.deltaX);
      panY -= Math.round(e.deltaY);
    }
  }

  function pointerDistance(): { dist: number; midX: number; midY: number } | null {
    if (activePointers.size < 2 || !stageEl) return null;
    const pts = [...activePointers.values()];
    const rect = stageEl.getBoundingClientRect();
    return {
      dist: Math.max(10, Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y)),
      midX: (pts[0].x + pts[1].x) / 2 - rect.left,
      midY: (pts[0].y + pts[1].y) / 2 - rect.top,
    };
  }

  function onStagePointerDown(e: PointerEvent) {
    if (overviewAll) return;
    const target = e.target as HTMLElement;
    if (target.closest('.detail-dock, .focus-chip, .floating-fit, input, select, a')) return;
    activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (activePointers.size === 2) {
      const m = pointerDistance();
      if (m) {
        dragging = true;
        dragOrigin.pending = false;
        pinchState = { dist: m.dist, midX: m.midX, midY: m.midY, zoom, panX, panY };
      }
      return;
    }
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    const onCard = Boolean(target.closest('.tree-card'));
    dragOrigin = { x: e.clientX, y: e.clientY, panX, panY, pointerId: e.pointerId, pending: true };
    if (!onCard) {
      dragging = true;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
  }

  function onStagePointerMove(e: PointerEvent) {
    if (activePointers.has(e.pointerId)) {
      activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    }
    if (pinchState && activePointers.size >= 2) {
      const m = pointerDistance();
      if (!m) return;
      const next = computeTreePinchTransform(pinchState, m.dist, m.midX, m.midY);
      zoom = next.zoom;
      panX = next.panX;
      panY = next.panY;
      suppressCardClick = true;
      return;
    }
    if (!dragOrigin.pending || dragOrigin.pointerId !== e.pointerId) return;
    const dx = e.clientX - dragOrigin.x;
    const dy = e.clientY - dragOrigin.y;
    if (!dragging && (Math.abs(dx) >= 6 || Math.abs(dy) >= 6)) {
      dragging = true;
      suppressCardClick = true;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
    if (dragging) {
      panX = dragOrigin.panX + Math.round(dx);
      panY = dragOrigin.panY + Math.round(dy);
    }
  }

  function onStagePointerUp(e: PointerEvent) {
    activePointers.delete(e.pointerId);
    if (activePointers.size < 2) pinchState = null;
    if (dragOrigin.pointerId === e.pointerId) {
      dragOrigin.pending = false;
      dragging = false;
    }
    if ((e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    }
  }

  function onCardClick(id: string) {
    if (suppressCardClick) {
      suppressCardClick = false;
      return;
    }
    if (selectedId === id) {
      focusedId = focusedId === id ? null : id;
    } else {
      selectedId = id;
      focusedId = id;
    }
  }

  function openFolio(id: string) {
    ui.codexReturnId = id;
    void openEntry(id);
  }

  function onCardKeydown(e: KeyboardEvent, id: string) {
    if (!activeCluster) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      openFolio(id);
      return;
    }
    const nextIdx = nextCardIndex(activeCluster.cards, id, e.key);
    if (nextIdx >= 0) {
      e.preventDefault();
      const targetCard = activeCluster.cards[nextIdx];
      selectedId = targetCard.entry.id;
      ensureCardVisible(targetCard);
      stageEl?.querySelector<HTMLButtonElement>(`[data-entry-id="${CSS.escape(targetCard.entry.id)}"]`)?.focus();
    }
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    if (linkOpen) {
      e.preventDefault();
      linkOpen = false;
      return;
    }
    if (selectedId || focusedId) {
      const returnTarget = selectedId;
      selectedId = null;
      focusedId = null;
      if (returnTarget) {
        void tick().then(() => {
          stageEl?.querySelector<HTMLButtonElement>(`[data-entry-id="${CSS.escape(returnTarget)}"]`)?.focus();
        });
      }
    }
  }

  function openLinkModal(presetFromId?: string | null) {
    const defaultFrom = presetFromId || selectedId || characters[0]?.id || '';
    const defaultOf = characters.find((c) => c.id !== defaultFrom)?.id || '';
    linkFromId = defaultFrom;
    linkOfId = defaultOf;
    linkRelation = 'cousin';
    linkOpen = true;
  }

  async function submitLink(e: Event) {
    e.preventDefault();
    if (!linkFromId || !linkOfId || linkFromId === linkOfId || linkSaving) return;
    linkSaving = true;
    const ok = await codex.familyLink(linkFromId, linkRelation, linkOfId);
    linkSaving = false;
    if (ok) {
      linkOpen = false;
      overviewAll = false;
      await tick();
      const cl = graph.clusters.find((c) => c.memberIds.includes(linkFromId));
      if (cl) {
        activeClusterId = cl.id;
        selectedId = linkFromId;
        focusedId = linkFromId;
      }
    }
  }

  async function removeLink(aId: string, bId: string, relation: FamilyRelation) {
    await codex.familyUnlink(aId, bId, relation);
  }

  function isDimmed(id: string): boolean {
    return focusSet !== null && !focusSet.has(id);
  }

  function isEdgeHighlighted(ids: string[]): boolean {
    return focusSet !== null && ids.every((id) => focusSet.has(id));
  }

  function isEdgeDimmed(ids: string[]): boolean {
    return focusSet !== null && !ids.some((id) => focusSet.has(id));
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="ft-root" class:reduced-motion={reducedMotion()} data-testid="family-tree-view">
  {#if !(mobile.isCompact && (characters.length < 2 || graph.clusters.length === 0))}
    <FamilyTreeToolbar
      {graph}
      characterCount={characters.length}
      {activeCluster}
      {mode}
      {overviewAll}
      {trayOpen}
      {zoom}
      onSelectCluster={selectCluster}
      onToggleFitAll={toggleFitAll}
      onOpenLinkModal={() => openLinkModal()}
      onToggleTray={() => (trayOpen = !trayOpen)}
      onStepZoom={stepZoom}
      onFitCluster={() => frameCluster(activeCluster)}
      onSetMode={(next) => (mode = next)}
    />
  {/if}

  <div class="ft-body">
    {#if characters.length < 2}
      <div class="empty-stage" data-testid="ft-empty">
        <h2>{t('familyTree.emptyTitle')}</h2>
        <p>{t('familyTree.emptyNoChars')}</p>
        <div class="empty-actions">
          <button type="button" class="primary-btn" onclick={() => (ui.codexTab = 'cast')}>
            {t('codex.tab.cast')}
          </button>
          {#if !mobile.isPhone}
            <button type="button" class="quiet-btn" onclick={() => (ui.view = 'names')}>
              <Icon name="dice" size={14} />{t('codex.namesOpen')}
            </button>
          {/if}
        </div>
      </div>
    {:else if graph.clusters.length === 0}
      <div class="empty-stage" data-testid="ft-empty">
        <h2>{t('familyTree.emptyTitle')}</h2>
        <p>{t('familyTree.emptyBody')}</p>
        <div class="empty-actions">
          <button type="button" class="primary-btn" data-testid="ft-empty-link" onclick={() => openLinkModal()}>
            <Icon name="link" size={13} />{t('familyTree.linkRelative')}
          </button>
        </div>
      </div>
    {:else if mode === 'list'}
      <FamilyTreeListView
        clusters={visibleListClusters}
        relationsById={graph.relationsById}
        onOpenFolio={openFolio}
        onRemoveLink={(a, b, rel) => void removeLink(a, b, rel)}
        onOpenLinkModal={(id) => openLinkModal(id)}
      />
    {:else if overviewAll && graph.clusters.length > 1}
      <FamilyTreeOverview clusters={graph.clusters} onSelectCluster={selectCluster} />
    {:else if activeCluster}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div
        class="canvas-stage"
        class:is-dragging={dragging}
        bind:this={stageEl}
        data-testid="ft-canvas-stage"
        role="region"
        aria-label="{t('familyTree.title')}: {activeCluster.name}"
        onwheel={onWheel}
        onpointerdown={onStagePointerDown}
        onpointermove={onStagePointerMove}
        onpointerup={onStagePointerUp}
        onpointercancel={onStagePointerUp}
      >
        <div
          class="canvas-world"
          style:width="{activeCluster.width}px"
          style:height="{activeCluster.height}px"
          style:transform="translate({panX}px, {panY}px) scale({zoom})"
          style:--ft-label-scale={Math.min(1.3, Math.max(1, 1 / Math.max(0.3, zoom))).toFixed(3)}
        >
          {#each activeCluster.bands as band (band.gen)}
            <div
              class="gen-band"
              style:top="{band.y}px"
              style:height="{band.height}px"
              style:width="{activeCluster.width}px"
            >
              <span class="gen-tag">{t('familyTree.genLabel', { roman: band.roman })}</span>
            </div>
          {/each}

          <svg
            class="tree-svg"
            width={activeCluster.width}
            height={activeCluster.height}
            viewBox="0 0 {activeCluster.width} {activeCluster.height}"
            aria-hidden="true"
          >
            {#each activeCluster.spouseBars as bar (bar.id)}
              {#if isSpouseBarVisible(bar, activeCardById, stageWidth, panX, zoom)}
                {@const hi = isEdgeHighlighted([bar.aId, bar.bId])}
                {@const dim = isEdgeDimmed([bar.aId, bar.bId])}
                <g class="edge-spouse" class:hi class:dim>
                  <line x1={bar.x1} y1={bar.y - 2.5} x2={bar.x2} y2={bar.y - 2.5} />
                  <line x1={bar.x1} y1={bar.y + 2.5} x2={bar.x2} y2={bar.y + 2.5} />
                </g>
              {/if}
            {/each}

            {#each activeCluster.parentBuses as bus (bus.id)}
              {@const allIds = [...bus.parentIds, ...bus.childIds]}
              {@const hi = isEdgeHighlighted(allIds)}
              {@const dim = isEdgeDimmed(allIds)}
              {@const minX = Math.min(bus.originX, ...bus.drops.map((d) => d.x))}
              {@const maxX = Math.max(bus.originX, ...bus.drops.map((d) => d.x))}
              <g class="edge-bus" class:hi class:dim>
                <line x1={bus.originX} y1={bus.originY} x2={bus.originX} y2={bus.busY} />
                <line x1={minX} y1={bus.busY} x2={maxX} y2={bus.busY} />
                {#each bus.drops as drop (drop.childId)}
                  <line x1={drop.x} y1={bus.busY} x2={drop.x} y2={drop.y} />
                {/each}
              </g>
            {/each}

            {#each activeCluster.directConnectors as conn (conn.id)}
              {@const hi = isEdgeHighlighted([conn.fromId, conn.toId])}
              {@const dim = isEdgeDimmed([conn.fromId, conn.toId])}
              {@const text = directKinLabel(conn)}
              {@const pillW = Math.max(54, text.length * 7.4 + 18)}
              <g class="edge-direct" class:hi class:dim data-relation={conn.relation}>
                <path d={conn.path} fill="none" />
                <rect
                  class="edge-halo"
                  x={conn.labelX - pillW / 2}
                  y={conn.labelY - 11}
                  width={pillW}
                  height="22"
                  rx="11"
                />
                <text class="edge-label" x={conn.labelX} y={conn.labelY + 4} text-anchor="middle">
                  {text}
                </text>
              </g>
            {/each}
          </svg>

          {#each activeCluster.cards as card (card.entry.id)}
            {@const pic = portraitSrc(card.entry.portrait, assets.version)}
            {@const mono = portraitMonogram(card.entry)}
            {@const roleLine = formatLineageCaption(graph.relationsById, card.entry.id, card.subtitle)}
            <button
              type="button"
              class="tree-card c-{inkOf(card.entry)}"
              class:is-selected={selectedId === card.entry.id}
              class:is-focused={focusedId === card.entry.id}
              class:is-dim={isDimmed(card.entry.id)}
              style:left="{card.x}px"
              style:top="{card.y}px"
              style:width="{card.w}px"
              style:height="{card.h}px"
              data-testid="ft-card"
              data-entry-id={card.entry.id}
              aria-pressed={selectedId === card.entry.id}
              onclick={() => onCardClick(card.entry.id)}
              ondblclick={() => openFolio(card.entry.id)}
              onkeydown={(e) => onCardKeydown(e, card.entry.id)}
            >
              <span class="tc-art" class:has-photo={!!pic} aria-hidden="true">
                {#if pic}
                  <img
                    src={pic}
                    alt=""
                    style:object-position={portraitPosition(card.entry.portrait_focus)}
                    loading="lazy"
                    decoding="async"
                  />
                {:else}
                  <span class="tc-mono" class:cjk={mono.cjk}>{mono.glyph}</span>
                {/if}
              </span>
              <span class="tc-text">
                <span class="tc-name">{card.entry.title}</span>
                {#if roleLine}
                  <span class="tc-sub">{roleLine}</span>
                {/if}
              </span>
            </button>
          {/each}
        </div>

        {#if focusedId && graph.byId.get(focusedId)}
          <div class="focus-chip" data-testid="ft-focus-chip">
            <span>{t('familyTree.focusedOn', { name: graph.byId.get(focusedId)!.title })}</span>
            <button
              type="button"
              class="chip-clear"
              data-testid="ft-clear-focus"
              onclick={() => {
                focusedId = null;
                selectedId = null;
              }}
            >
              {t('familyTree.clearFocus')}
            </button>
          </div>
        {/if}

        {#if overflowLeft}
          <div class="canvas-scrim left" aria-hidden="true"></div>
        {/if}
        {#if overflowRight}
          <div class="canvas-scrim right" aria-hidden="true"></div>
        {/if}
        {#if overflowBottom}
          <div class="canvas-scrim bottom" aria-hidden="true"></div>
        {/if}

        {#if mobile.active && !selectedEntry}
          <button
            type="button"
            class="floating-fit"
            data-testid="ft-floating-fit"
            aria-pressed={fitOverview}
            aria-label={t('familyTree.fitCluster')}
            onclick={togglePhoneFit}
          >
            <Icon name="focus" size={15} />
            <span>{t('familyTree.fitCluster')}</span>
            <span class="fit-pct">{Math.round(zoom * 100)}%</span>
          </button>
        {/if}

        {#if selectedEntry && mobile.isPhone}
          <FamilyTreeDock
            entry={selectedEntry}
            rail={false}
            relations={selectedRelations}
            onClose={() => {
              selectedId = null;
              focusedId = null;
            }}
            onFocusOther={(otherId) => {
              selectedId = otherId;
              focusedId = otherId;
            }}
            onRemoveLink={(a, b, rel) => void removeLink(a, b, rel)}
            onOpenFolio={openFolio}
            onOpenLinkModal={(id) => openLinkModal(id)}
          />
        {/if}
      </div>
    {/if}

    {#if (!mobile.isPhone && selectedEntry && mode === 'canvas' && !overviewAll) || (trayOpen && graph.unlinked.length > 0)}
      <div class="side-rail">
        {#if !mobile.isPhone && selectedEntry && mode === 'canvas' && !overviewAll}
          <FamilyTreeDock
            entry={selectedEntry}
            rail={true}
            relations={selectedRelations}
            onClose={() => {
              selectedId = null;
              focusedId = null;
            }}
            onFocusOther={(otherId) => {
              selectedId = otherId;
              focusedId = otherId;
            }}
            onRemoveLink={(a, b, rel) => void removeLink(a, b, rel)}
            onOpenFolio={openFolio}
            onOpenLinkModal={(id) => openLinkModal(id)}
          />
        {/if}

        {#if trayOpen && graph.unlinked.length > 0}
          <FamilyTreeUnlinkedTray
            totalUnlinked={graph.unlinked.length}
            entries={filteredUnlinked}
            bind:query={unlinkedQuery}
            onClose={() => (trayOpen = false)}
            onOpenFolio={openFolio}
            onOpenLinkModal={(id) => openLinkModal(id)}
          />
        {/if}
      </div>
    {/if}
  </div>

  <FamilyTreeLinkModal
    open={linkOpen}
    {characters}
    byId={graph.byId}
    bind:linkFromId
    bind:linkRelation
    bind:linkOfId
    saving={linkSaving}
    onClose={() => (linkOpen = false)}
    onSubmit={submitLink}
  />
</div>

<style>
  .ft-root {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    min-height: 0;
    position: relative;
  }
  :where(.ft-root) :global(.quiet-btn) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 12.5px;
    cursor: pointer;
    transition: border-color 0.15s var(--ease), color 0.15s var(--ease), background 0.15s var(--ease);
  }
  :where(.ft-root) :global(.quiet-btn:hover) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  :where(.ft-root) :global(.quiet-btn:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  :where(.ft-root) :global(.quiet-btn.sm),
  :where(.ft-root) :global(.primary-btn.sm) {
    height: 28px;
    padding: 0 10px;
    font-size: 12px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  :where(.ft-root) :global(.quiet-btn.xs) {
    height: 26px;
    padding: 0 8px;
    font-size: 11.5px;
    flex-shrink: 0;
  }
  :where(.ft-root) :global(.primary-btn) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 12px;
    border-radius: var(--radius-btn);
    border: 1px solid color-mix(in oklch, var(--akari) 58%, transparent);
    background: transparent;
    color: var(--akari);
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color 0.15s var(--ease), color 0.15s var(--ease);
  }
  :where(.ft-root) :global(.primary-btn:hover:not(:disabled)),
  :where(.ft-root) :global(.primary-btn:focus-visible:not(:disabled)) {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
    color: var(--ink);
  }
  :where(.ft-root) :global(.primary-btn:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  :where(.ft-root) :global(.primary-btn:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }
  :where(.ft-root) :global(.icon-btn) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font-size: 14px;
    cursor: pointer;
  }
  :where(.ft-root) :global(.icon-btn:hover) {
    color: var(--ink);
    background: var(--bg-hover);
  }
  :where(.ft-root) :global(.icon-btn:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -2px;
  }
  :where(.ft-root) :global(.icon-btn.sm) {
    width: 26px;
    height: 26px;
    border-radius: var(--radius-sm);
  }
  .focus-chip {
    position: absolute;
    top: 12px;
    left: var(--room-x);
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 12px;
    border-radius: 999px;
    border: 1px solid var(--akari);
    background: var(--bg-drawer);
    color: var(--ink);
    font-size: 12px;
    box-shadow: 0 4px 14px color-mix(in oklch, var(--shadow) 24%, transparent);
  }
  .chip-clear {
    border: 0;
    background: transparent;
    color: var(--akari);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    padding: 2px 4px;
  }
  .chip-clear:hover {
    text-decoration: underline;
  }
  .chip-clear:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .floating-fit {
    position: absolute;
    right: 12px;
    bottom: 12px;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 44px;
    min-width: 44px;
    padding: 0 14px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    color: var(--ink);
    font-size: 12.5px;
    font-weight: 500;
    box-shadow: 0 6px 18px color-mix(in oklch, var(--shadow) 28%, transparent);
    cursor: pointer;
  }
  .floating-fit:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .fit-pct {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .ft-body {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    position: relative;
    overflow: hidden;
  }
  .canvas-stage {
    flex: 1 1 auto;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow: hidden;
    cursor: grab;
    background: var(--bg);
    touch-action: none;
  }
  .canvas-stage.is-dragging {
    cursor: grabbing;
  }
  .canvas-scrim {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 44px;
    pointer-events: none;
    z-index: 4;
  }
  .canvas-scrim.left {
    left: 0;
    background: linear-gradient(
      to right,
      var(--bg) 0%,
      color-mix(in oklch, var(--bg) 82%, transparent) 42%,
      transparent 100%
    );
  }
  .canvas-scrim.right {
    right: 0;
    background: linear-gradient(
      to left,
      var(--bg) 0%,
      color-mix(in oklch, var(--bg) 82%, transparent) 42%,
      transparent 100%
    );
  }
  .canvas-scrim.bottom {
    top: auto;
    left: 0;
    right: 0;
    bottom: 0;
    width: auto;
    height: 24px;
    background: linear-gradient(
      to top,
      var(--bg) 0%,
      color-mix(in oklch, var(--bg) 78%, transparent) 45%,
      transparent 100%
    );
  }
  .canvas-world {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    text-rendering: geometricPrecision;
    transition: transform 140ms ease-out;
  }
  .canvas-stage.is-dragging .canvas-world,
  .reduced-motion .canvas-world {
    transition: none;
  }
  .gen-band {
    position: absolute;
    left: 0;
    pointer-events: none;
  }
  .gen-band::before {
    content: '';
    position: absolute;
    top: -16px;
    left: 62px;
    right: 12px;
    border-top: 1px dashed var(--line-soft);
  }
  .gen-tag {
    position: absolute;
    left: 10px;
    top: 50%;
    transform: translateY(-50%);
    min-width: 48px;
    font-size: calc(11px * var(--ft-label-scale, 1));
    font-weight: 500;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .tree-svg {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: visible;
  }
  .edge-spouse line,
  .edge-bus line {
    stroke: var(--ink-3);
    stroke-width: 1.5;
    stroke-linecap: round;
    transition: stroke 0.15s var(--ease), opacity 0.15s var(--ease);
  }
  .edge-spouse.hi line,
  .edge-bus.hi line {
    stroke: var(--kaki);
    stroke-width: 2;
  }
  .edge-spouse.dim line,
  .edge-bus.dim line {
    stroke: var(--line);
  }
  .edge-direct path {
    stroke: var(--kaki);
    stroke-width: 1.6;
    stroke-dasharray: 5 4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .edge-direct.hi path {
    stroke-width: 2.2;
  }
  .edge-direct.dim path {
    stroke: var(--line);
  }
  .edge-halo {
    fill: var(--bg);
    stroke: var(--line);
    stroke-width: 1;
  }
  .edge-direct.dim .edge-halo {
    stroke: var(--line-soft);
  }
  .edge-label {
    fill: var(--ink-2);
    font-family: var(--sans);
    font-size: 11px;
    font-weight: 500;
  }
  .edge-direct.dim .edge-label {
    fill: var(--ink-3);
  }
  .tree-card {
    position: absolute;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border-radius: var(--radius-card);
    border: 1px solid var(--line-soft);
    background: transparent;
    color: var(--ink);
    text-align: center;
    cursor: pointer;
    overflow: hidden;
    transition:
      background-color 240ms var(--ease),
      border-color 240ms var(--ease),
      box-shadow 240ms var(--ease),
      transform 240ms var(--ease);
  }
  .tree-card:hover,
  .tree-card:focus-visible {
    background: var(--bg-raise);
    border-color: var(--line);
    box-shadow: 0 10px 22px -16px var(--shadow);
    transform: translateY(-1px);
  }
  .tree-card:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .tree-card.is-selected,
  .tree-card.is-focused {
    background: var(--bg-raise);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    box-shadow: 0 10px 22px -16px var(--shadow);
    transform: translateY(-1px);
  }
  .tree-card.is-dim {
    background: transparent;
    border-color: transparent;
    box-shadow: none;
  }
  .tree-card.is-dim:hover {
    background: var(--bg-raise);
    border-color: var(--line-soft);
  }
  .tree-card.is-dim .tc-name,
  .tree-card.is-dim .tc-sub {
    color: var(--ink-3);
  }
  .tc-art {
    position: absolute;
    left: 0;
    top: 0;
    width: 64px;
    height: 100%;
    opacity: 0;
    transform: translateX(-10px);
    transition: opacity 260ms var(--ease), transform 260ms var(--ease);
    pointer-events: none;
    -webkit-mask-image: linear-gradient(to right, var(--ink) 40%, transparent 100%);
    mask-image: linear-gradient(to right, var(--ink) 40%, transparent 100%);
    display: flex;
    align-items: center;
    justify-content: flex-start;
    padding-left: 9px;
    background: color-mix(in oklch, var(--c, var(--kaki)) 18%, var(--bg-hover));
  }
  .tc-art.has-photo {
    padding: 0;
    background: transparent;
  }
  .tc-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .tc-mono {
    font-family: var(--serif);
    font-size: 19px;
    font-weight: 400;
    letter-spacing: 0.04em;
    color: color-mix(in oklch, var(--c, var(--kaki)) 78%, var(--ink));
    user-select: none;
  }
  .tc-mono.cjk {
    font-size: 22px;
    letter-spacing: 0;
  }
  .tree-card:hover .tc-art,
  .tree-card:focus-visible .tc-art,
  .tree-card.is-selected .tc-art,
  .tree-card.is-focused .tc-art {
    opacity: 1;
    transform: translateX(0);
  }
  .tc-text {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    width: calc(100% - 60px);
    min-width: 0;
    gap: 3px;
    transition: transform 260ms var(--ease);
  }
  .tree-card:hover .tc-text,
  .tree-card:focus-visible .tc-text,
  .tree-card.is-selected .tc-text,
  .tree-card.is-focused .tc-text {
    transform: translateX(24px);
    align-items: flex-start;
    text-align: left;
  }
  .tc-name {
    max-width: 100%;
    font-family: var(--serif);
    font-size: 16px;
    font-weight: 400;
    line-height: 1.2;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tc-sub {
    max-width: 100%;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13.5px;
    line-height: 1.25;
    color: color-mix(in oklch, var(--ink-2) 72%, var(--ink-3));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: color 240ms var(--ease);
  }
  .tree-card:hover .tc-sub,
  .tree-card:focus-visible .tc-sub,
  .tree-card.is-selected .tc-sub,
  .tree-card.is-focused .tc-sub {
    color: var(--ink-2);
  }
  .reduced-motion .tree-card,
  .reduced-motion .tc-art,
  .reduced-motion .tc-text,
  .reduced-motion .tc-sub {
    transition: none;
  }
  .c-kaki { --c: var(--kaki); }
  .c-koke { --c: var(--koke); }
  .c-ai { --c: var(--ai); }
  .c-fuji { --c: var(--fuji); }
  .c-kuchiba { --c: var(--kuchiba); }
  .c-seiji { --c: var(--seiji); }
  .c-nezumi { --c: var(--nezumi); }
  .side-rail {
    width: 288px;
    flex-shrink: 0;
    border-left: 1px solid var(--line-soft);
    background: var(--bg-rail);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }
  .empty-stage {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-start;
    text-align: left;
    padding: 56px var(--room-x-end) 48px var(--room-x);
    gap: 10px;
  }
  .empty-stage h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 20px;
    font-weight: 500;
    color: var(--ink);
  }
  .empty-stage p {
    margin: 0;
    max-width: 420px;
    font-size: 13.5px;
    color: var(--ink-2);
    line-height: 1.5;
  }
  .empty-actions {
    display: flex;
    gap: 10px;
    margin-top: 8px;
  }
</style>
