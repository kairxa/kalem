<script lang="ts">
  import { tick } from 'svelte';
  import {
    computeBoardBounds,
    computeEdgeGeoms,
    computeFocusNeighbors,
    computeLabelFont,
    computeLabelPlacements,
    computeWorldBounds,
    edgeKindClass,
    nextBoardId,
  } from '../../codex/pinboard-geometry';
  import {
    computeFrameBoard,
    computePinchTransform,
    computeStepZoom,
    createPinnedFileNode,
    createTextOrGroupNode,
    filterUnpinnedEntries,
  } from '../../codex/pinboard-viewport';
  import { t } from '../../i18n';
  import type { BoardEdge, BoardEdgeKind, BoardNode, CodexEntry } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { reducedMotion } from '../../actions/motion';
  import { boards, computeLiveKinEdges, resolveBoardEntry } from '../../stores/boards.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import { openEntry } from './open';
  import PinBoardDock from './pinboard/PinBoardDock.svelte';
  import PinBoardListView from './pinboard/PinBoardListView.svelte';
  import PinBoardModals from './pinboard/PinBoardModals.svelte';
  import PinBoardNodeCard from './pinboard/PinBoardNodeCard.svelte';
  import PinBoardOverlays from './pinboard/PinBoardOverlays.svelte';
  import PinBoardToolbar from './pinboard/PinBoardToolbar.svelte';
  import PinBoardUnpinnedTray from './pinboard/PinBoardUnpinnedTray.svelte';

  let mode = $state<'canvas' | 'list'>('canvas');
  let showKin = $state(true);
  let trayOpen = $state(false);
  let moreMenuOpen = $state(false);
  let unpinnedQuery = $state('');

  let localNodes = $state.raw<BoardNode[]>([]);
  let localEdges = $state.raw<BoardEdge[]>([]);

  let selectedNodeId = $state<string | null>(null);
  let focusNodeId = $state<string | null>(null);
  let connectingFromId = $state<string | null>(null);

  let stageEl = $state<HTMLDivElement>();
  let stageWidth = $state(0);
  let zoom = $state(1);
  let panX = $state(24);
  let panY = $state(24);
  let fitOverview = $state(false);
  let panning = $state(false);
  let panOrigin = { x: 0, y: 0, panX: 0, panY: 0, pointerId: -1, pending: false };
  let suppressClick = false;
  const activePointers = new Map<number, { x: number; y: number }>();
  let pinchState: { dist: number; midX: number; midY: number; zoom: number; panX: number; panY: number } | null = null;
  let lastFramedKey = '';

  let draggingNodeId = $state<string | null>(null);
  let nodeDrag = { startX: 0, startY: 0, origX: 0, origY: 0, moved: false };

  let boardModal = $state<'create' | 'rename' | null>(null);
  let boardNameInput = $state('');
  let edgeModal = $state<{ fromId: string; toId: string } | null>(null);
  let edgeKindInput = $state<BoardEdgeKind>('ally');
  let edgeLabelInput = $state('');
  let textModal = $state<{ kind: 'text' | 'group'; nodeId: string | null } | null>(null);
  let textValueInput = $state('');

  const isTouchForm = $derived(mobile.active);

  $effect(() => {
    const cur = boards.current;
    if (!cur) {
      localNodes = [];
      localEdges = [];
      selectedNodeId = null;
      focusNodeId = null;
      connectingFromId = null;
      lastFramedKey = '';
      return;
    }
    localNodes = cur.nodes.map((n) => ({ ...n }));
    localEdges = cur.edges.map((e) => ({ ...e }));
    if (selectedNodeId && !cur.nodes.some((n) => n.id === selectedNodeId)) selectedNodeId = null;
    if (focusNodeId && !cur.nodes.some((n) => n.id === focusNodeId)) focusNodeId = null;
  });

  $effect(() => {
    const cur = boards.current;
    const inCanvas = mode === 'canvas';
    if (!cur || !inCanvas || !stageEl) return;
    const key = `${cur.info.id}:${cur.nodes.length > 0 ? 'has' : 'empty'}`;
    if (key === lastFramedKey) return;
    lastFramedKey = key;
    const id = requestAnimationFrame(() => frameBoard());
    return () => cancelAnimationFrame(id);
  });

  $effect(() => {
    const pid = project.info?.id ?? null;
    boards.reset();
    if (pid) void boards.loadList();
  });

  $effect(() => {
    const el = stageEl;
    if (!el) return;
    stageWidth = el.clientWidth;
    const ro = new ResizeObserver(() => {
      stageWidth = el.clientWidth;
      if (mode === 'canvas' && boards.current && localNodes.length > 0) frameBoard(fitOverview);
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  const liveKin = $derived(showKin ? computeLiveKinEdges(localNodes, codex.entries) : []);
  const nodeById = $derived(new Map(localNodes.map((n) => [n.id, n])));
  const groupNodes = $derived(localNodes.filter((n) => n.type === 'group'));
  const foregroundNodes = $derived(localNodes.filter((n) => n.type !== 'group'));

  const pinnedEntryIds = $derived.by(() => {
    const set = new Set<string>();
    for (const n of localNodes) {
      const e = resolveBoardEntry(n, codex.entries);
      if (e) set.add(e.id);
    }
    return set;
  });

  const unpinnedEntries = $derived(filterUnpinnedEntries(codex.entries, pinnedEntryIds, unpinnedQuery));

  const selectedNode = $derived<BoardNode | null>(
    selectedNodeId ? (nodeById.get(selectedNodeId) ?? null) : null,
  );
  const selectedEntry = $derived<CodexEntry | null>(
    selectedNode ? resolveBoardEntry(selectedNode, codex.entries) : null,
  );
  const selectedNodeEdges = $derived(
    selectedNodeId ? localEdges.filter((e) => e.fromNode === selectedNodeId || e.toNode === selectedNodeId) : [],
  );
  const connectingNode = $derived(connectingFromId ? (nodeById.get(connectingFromId) ?? null) : null);
  const focusNode = $derived(focusNodeId ? (nodeById.get(focusNodeId) ?? null) : null);

  const focusNeighbors = $derived(computeFocusNeighbors(focusNodeId, nodeById, localEdges, liveKin));
  const showEdgeLabels = $derived(
    focusNodeId !== null || (zoom >= 0.68 && localEdges.length + liveKin.length <= 16),
  );
  const labelFont = $derived(computeLabelFont(mobile.active, zoom));
  const labelPillH = $derived(labelFont * 2);

  const boardBounds = $derived(computeBoardBounds(localNodes));
  const worldBounds = $derived(computeWorldBounds(localNodes));
  const overflowLeft = $derived(
    stageWidth > 40 && localNodes.length > 0 && panX + boardBounds.minX * zoom < -10,
  );
  const overflowRight = $derived(
    stageWidth > 40 && localNodes.length > 0 && panX + boardBounds.maxX * zoom > stageWidth + 10,
  );

  const edgeGeoms = $derived(computeEdgeGeoms(localEdges, liveKin, nodeById, foregroundNodes, groupNodes));
  const labelPlacements = $derived(
    computeLabelPlacements({
      showEdgeLabels,
      focusNodeId,
      localEdges,
      liveKin,
      edgeGeoms,
      foregroundNodes,
      labelFont,
      labelPillH,
      stageWidth,
      panX,
      zoom,
    }),
  );

  async function commit(nodes: BoardNode[], edges: BoardEdge[]) {
    localNodes = nodes;
    localEdges = edges;
    await boards.save(nodes, edges);
  }

  function frameBoard(fullOverview = false) {
    if (!stageEl) {
      zoom = 1;
      panX = 24;
      panY = 24;
      return;
    }
    const rect = stageEl.getBoundingClientRect();
    if (localNodes.length > 0 && rect.width >= 40 && rect.height >= 40) stageWidth = rect.width;
    const framed = computeFrameBoard({
      stageWidth: rect.width,
      stageHeight: rect.height,
      localNodes,
      nodeById,
      selectedNodeId,
      focusNeighbors,
      mobileActive: mobile.active,
      isPhone: mobile.isPhone,
      fullOverview,
    });
    if (!framed) return;
    zoom = framed.zoom;
    panX = framed.panX;
    panY = framed.panY;
  }

  function togglePhoneFit() {
    fitOverview = !fitOverview;
    frameBoard(fitOverview);
  }

  function stepZoom(delta: number) {
    if (!stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    const next = computeStepZoom(zoom, delta, rect.width, rect.height, panX, panY);
    if (!next) return;
    zoom = next.zoom;
    panX = next.panX;
    panY = next.panY;
  }

  function onWheel(e: WheelEvent) {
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
    const target = e.target as HTMLElement;
    if (target.closest('.detail-dock, .focus-chip, .connect-chip, .floating-fit, .pb-drag-handle, input, select, textarea')) return;
    activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (activePointers.size === 2) {
      const m = pointerDistance();
      if (m) {
        draggingNodeId = null;
        panning = true;
        panOrigin.pending = false;
        pinchState = { dist: m.dist, midX: m.midX, midY: m.midY, zoom, panX, panY };
      }
      return;
    }
    const onNode = Boolean(target.closest('.pb-node, .pb-group'));
    if (onNode && !isTouchForm) return;
    if (!onNode && !target.closest('button')) {
      selectedNodeId = null;
      focusNodeId = null;
      moreMenuOpen = false;
    }
    panOrigin = { x: e.clientX, y: e.clientY, panX, panY, pointerId: e.pointerId, pending: true };
    if (!onNode) {
      panning = true;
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
      const next = computePinchTransform(pinchState, m.dist, m.midX, m.midY);
      zoom = next.zoom;
      panX = next.panX;
      panY = next.panY;
      suppressClick = true;
      return;
    }
    if (draggingNodeId) {
      const dx = Math.round((e.clientX - nodeDrag.startX) / zoom);
      const dy = Math.round((e.clientY - nodeDrag.startY) / zoom);
      if (!nodeDrag.moved && (Math.abs(dx) >= 4 || Math.abs(dy) >= 4)) {
        nodeDrag.moved = true;
        stageEl?.setPointerCapture(e.pointerId);
      }
      if (nodeDrag.moved) {
        const id = draggingNodeId;
        localNodes = localNodes.map((n) =>
          n.id === id ? { ...n, x: nodeDrag.origX + dx, y: nodeDrag.origY + dy } : n,
        );
      }
      return;
    }
    if (!panOrigin.pending || panOrigin.pointerId !== e.pointerId) return;
    const dx = e.clientX - panOrigin.x;
    const dy = e.clientY - panOrigin.y;
    if (!panning && (Math.abs(dx) >= 6 || Math.abs(dy) >= 6)) {
      panning = true;
      suppressClick = true;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
    if (panning) {
      panX = panOrigin.panX + Math.round(dx);
      panY = panOrigin.panY + Math.round(dy);
    }
  }

  function onStagePointerUp(e: PointerEvent) {
    activePointers.delete(e.pointerId);
    if (activePointers.size < 2) pinchState = null;
    if (draggingNodeId) {
      const moved = nodeDrag.moved;
      draggingNodeId = null;
      if (stageEl?.hasPointerCapture(e.pointerId)) {
        stageEl.releasePointerCapture(e.pointerId);
      }
      if (moved) void commit(localNodes, localEdges);
      return;
    }
    if (panOrigin.pointerId === e.pointerId) {
      panOrigin.pending = false;
      panning = false;
    }
    if ((e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    }
  }

  function startNodeDrag(e: PointerEvent, node: BoardNode) {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    if (connectingFromId) return;
    e.stopPropagation();
    draggingNodeId = node.id;
    nodeDrag = { startX: e.clientX, startY: e.clientY, origX: node.x, origY: node.y, moved: false };
  }

  function onNodePointerDown(e: PointerEvent, node: BoardNode) {
    if (isTouchForm) return;
    startNodeDrag(e, node);
  }

  function onNodeClick(node: BoardNode) {
    if (nodeDrag.moved) {
      nodeDrag.moved = false;
      return;
    }
    if (suppressClick) {
      suppressClick = false;
      return;
    }
    if (connectingFromId) {
      if (connectingFromId !== node.id) {
        edgeModal = { fromId: connectingFromId, toId: node.id };
        edgeKindInput = 'ally';
        edgeLabelInput = '';
      }
      connectingFromId = null;
      return;
    }
    if (selectedNodeId === node.id) {
      focusNodeId = focusNodeId === node.id ? null : node.id;
    } else {
      selectedNodeId = node.id;
      focusNodeId = node.id;
    }
  }

  function onNodeKeydown(e: KeyboardEvent, node: BoardNode) {
    if (e.key === 'Enter') {
      const entry = resolveBoardEntry(node, codex.entries);
      if (entry) {
        e.preventDefault();
        openFolio(entry.id);
      }
      return;
    }
    if (e.altKey && ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.key)) {
      e.preventDefault();
      const step = e.shiftKey ? 48 : 20;
      const dx = e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0;
      const dy = e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0;
      void nudgeNode(node.id, dx, dy);
    }
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    if (boardModal || edgeModal || textModal || moreMenuOpen || connectingFromId) {
      e.preventDefault();
      if (boardModal) boardModal = null;
      else if (edgeModal) edgeModal = null;
      else if (textModal) textModal = null;
      else if (moreMenuOpen) moreMenuOpen = false;
      else connectingFromId = null;
      return;
    }
    if (selectedNodeId || focusNodeId) {
      const prev = selectedNodeId;
      selectedNodeId = null;
      focusNodeId = null;
      if (prev) {
        void tick().then(() => {
          stageEl?.querySelector<HTMLButtonElement>(`[data-node-id="${CSS.escape(prev)}"]`)?.focus();
        });
      }
    }
  }

  async function nudgeNode(id: string, dx: number, dy: number) {
    const next = localNodes.map((n) => (n.id === id ? { ...n, x: n.x + dx, y: n.y + dy } : n));
    await commit(next, localEdges);
  }

  function openFolio(entryId: string) {
    ui.codexReturnId = entryId;
    void openEntry(entryId);
  }

  async function pinEntry(entry: CodexEntry) {
    if (!boards.current) {
      const created = await boards.create(t('pinboard.defaultName'));
      if (!created) return;
    }
    const node = createPinnedFileNode(entry, localNodes, localEdges);
    selectedNodeId = node.id;
    await commit([...localNodes, node], localEdges);
  }

  async function removeNode(nodeId: string) {
    const nextNodes = localNodes.filter((n) => n.id !== nodeId);
    const nextEdges = localEdges.filter((e) => e.fromNode !== nodeId && e.toNode !== nodeId);
    if (selectedNodeId === nodeId) selectedNodeId = null;
    if (focusNodeId === nodeId) focusNodeId = null;
    await commit(nextNodes, nextEdges);
  }

  async function removeEdge(edgeId: string) {
    await commit(localNodes, localEdges.filter((e) => e.id !== edgeId));
  }

  async function submitBoardModal(e: Event) {
    e.preventDefault();
    const name = boardNameInput.trim();
    if (!name) return;
    if (boardModal === 'create') {
      const created = await boards.create(name);
      if (created) {
        boardModal = null;
        await tick();
        frameBoard();
      }
    } else if (boardModal === 'rename' && boards.current) {
      const renamed = await boards.rename(boards.current.info.id, name);
      if (renamed) boardModal = null;
    }
  }

  async function submitEdgeModal(e: Event) {
    e.preventDefault();
    if (!edgeModal) return;
    const edge: BoardEdge = {
      id: nextBoardId('e', localNodes, localEdges),
      fromNode: edgeModal.fromId,
      toNode: edgeModal.toId,
      kalemKind: edgeKindInput,
      ...(edgeLabelInput.trim() ? { label: edgeLabelInput.trim() } : {}),
    };
    edgeModal = null;
    await commit(localNodes, [...localEdges, edge]);
  }

  async function submitTextModal(e: Event) {
    e.preventDefault();
    if (!textModal) return;
    const clean = textValueInput.trim();
    if (!clean) return;
    if (!boards.current) {
      const created = await boards.create(t('pinboard.defaultName'));
      if (!created) return;
    }
    if (textModal.nodeId) {
      const targetId = textModal.nodeId;
      const modalKind = textModal.kind;
      const next = localNodes.map((n) =>
        n.id === targetId ? (modalKind === 'group' ? { ...n, label: clean } : { ...n, text: clean }) : n,
      );
      textModal = null;
      await commit(next, localEdges);
      return;
    }
    const node = createTextOrGroupNode(textModal.kind, clean, localNodes, localEdges);
    textModal = null;
    selectedNodeId = node.id;
    await commit([...localNodes, node], localEdges);
  }

  async function deleteCurrentBoard() {
    if (!boards.current) return;
    moreMenuOpen = false;
    await boards.remove(boards.current.info.id);
  }

  function nodeDimmed(id: string): boolean {
    return focusNeighbors !== null && !focusNeighbors.has(id);
  }

  function edgeDimmed(a: string, b: string): boolean {
    return focusNodeId !== null && a !== focusNodeId && b !== focusNodeId;
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="pb-root" class:reduced-motion={reducedMotion()} data-testid="pinboard-view">
  {#if !(mobile.isCompact && !boards.current && !boards.loading)}
    <PinBoardToolbar
      {mode}
      {showKin}
      {trayOpen}
      {moreMenuOpen}
      unpinnedCount={unpinnedEntries.length}
      {zoom}
      onSelectBoard={(v) => {
        lastFramedKey = '';
        void boards.open(v).then(() => frameBoard());
      }}
      onOpenCreateBoard={() => {
        boardNameInput = '';
        boardModal = 'create';
      }}
      onOpenRenameBoard={() => {
        boardNameInput = boards.current?.info.name ?? '';
        boardModal = 'rename';
      }}
      onToggleKin={() => (showKin = !showKin)}
      onOpenAddNote={() => {
        textValueInput = '';
        textModal = { kind: 'text', nodeId: null };
      }}
      onOpenAddGroup={() => {
        textValueInput = '';
        textModal = { kind: 'group', nodeId: null };
      }}
      onToggleTray={() => (trayOpen = !trayOpen)}
      onStepZoom={stepZoom}
      onFitBoard={() => frameBoard(false)}
      onSetMode={(next) => (mode = next)}
      onToggleMoreMenu={() => (moreMenuOpen = !moreMenuOpen)}
      onCloseMoreMenu={() => (moreMenuOpen = false)}
      onDeleteBoard={() => void deleteCurrentBoard()}
      onReloadBoard={() => boards.current && void boards.open(boards.current.info.id)}
    />
  {/if}

  <div class="pb-body">
    {#if !boards.current && !boards.loading}
      <div class="empty-stage" data-testid="pb-empty">
        <h2>{t('pinboard.emptyTitle')}</h2>
        <p>{t('pinboard.emptyBody')}</p>
        <div class="empty-actions">
          <button
            type="button"
            class="primary-btn"
            data-testid="pb-create-first"
            onclick={() => {
              boardNameInput = t('pinboard.defaultName');
              boardModal = 'create';
            }}
          >
            <Icon name="plus" size={13} />{t('pinboard.newBoard')}
          </button>
        </div>
      </div>
    {:else if boards.current && mode === 'list'}
      <PinBoardListView
        boardName={boards.current.info.name}
        nodes={localNodes}
        edges={localEdges}
        {nodeById}
        entries={codex.entries}
        onDeleteBoard={() => void deleteCurrentBoard()}
        onRemoveEdge={(id) => void removeEdge(id)}
        onOpenFolio={openFolio}
        onStartConnect={(nodeId) => {
          connectingFromId = nodeId;
          mode = 'canvas';
        }}
        onRemoveNode={(id) => void removeNode(id)}
      />
    {:else if boards.current}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div
        class="canvas-stage"
        class:is-panning={panning}
        bind:this={stageEl}
        data-testid="pb-canvas-stage"
        role="region"
        aria-label="{t('pinboard.title')}: {boards.current.info.name}"
        onwheel={onWheel}
        onpointerdown={onStagePointerDown}
        onpointermove={onStagePointerMove}
        onpointerup={onStagePointerUp}
        onpointercancel={onStagePointerUp}
      >
        <div
          class="canvas-world"
          style:width="{worldBounds.width}px"
          style:height="{worldBounds.height}px"
          style:transform="translate({panX}px, {panY}px) scale({zoom})"
        >
          {#each groupNodes as group (group.id)}
            <button
              type="button"
              class="pb-group"
              class:is-selected={selectedNodeId === group.id}
              style:left="{group.x}px"
              style:top="{group.y}px"
              style:width="{group.width}px"
              style:height="{group.height}px"
              data-testid="pb-group"
              data-node-id={group.id}
              onpointerdown={(e) => onNodePointerDown(e, group)}
              onclick={() => onNodeClick(group)}
            >
              <span class="group-label">{group.label || t('pinboard.addGroup')}</span>
            </button>
          {/each}

          <svg
            class="pb-svg"
            width={worldBounds.width}
            height={worldBounds.height}
            viewBox="0 0 {worldBounds.width} {worldBounds.height}"
            aria-hidden="true"
          >
            {#each liveKin as k (k.id)}
              {@const geom = edgeGeoms.get(`k:${k.id}`)}
              {#if geom}
                <g class="pb-edge ek-kin" class:dim={edgeDimmed(k.fromNodeId, k.toNodeId)} data-edge-kind="kin">
                  <path d={geom.d} fill="none" />
                </g>
              {/if}
            {/each}

            {#each localEdges as edge (edge.id)}
              {@const geom = edgeGeoms.get(`e:${edge.id}`)}
              {#if geom}
                <g
                  class="pb-edge {edgeKindClass(edge.kalemKind)}"
                  class:dim={edgeDimmed(edge.fromNode, edge.toNode)}
                  data-edge-id={edge.id}
                  data-edge-kind={edge.kalemKind ?? 'custom'}
                >
                  <path d={geom.d} fill="none" />
                </g>
              {/if}
            {/each}
          </svg>

          {#each foregroundNodes as node (node.id)}
            <PinBoardNodeCard
              {node}
              entries={codex.entries}
              selected={selectedNodeId === node.id}
              dimmed={nodeDimmed(node.id)}
              dragging={draggingNodeId === node.id}
              {isTouchForm}
              isReducedMotion={reducedMotion()}
              {zoom}
              onPointerDown={onNodePointerDown}
              onStartDrag={startNodeDrag}
              onClick={onNodeClick}
              onOpenFolio={openFolio}
              onEditNote={(n) => {
                textValueInput = n.text ?? '';
                textModal = { kind: 'text', nodeId: n.id };
              }}
              onKeydown={onNodeKeydown}
            />
          {/each}

          {#if labelPlacements.length > 0}
            <svg
              class="pb-svg pb-labels"
              width={worldBounds.width}
              height={worldBounds.height}
              viewBox="0 0 {worldBounds.width} {worldBounds.height}"
              aria-hidden="true"
            >
              {#each labelPlacements as lbl (lbl.id)}
                <g class="pb-label-pill">
                  <rect
                    class="edge-halo"
                    x={lbl.x - lbl.w / 2}
                    y={lbl.y - labelPillH / 2}
                    width={lbl.w}
                    height={labelPillH}
                    rx={labelPillH / 2}
                  />
                  <text
                    class="edge-label"
                    x={lbl.x}
                    y={lbl.y + Math.round(labelFont * 0.36)}
                    text-anchor="middle"
                    style:font-size="{labelFont}px"
                  >
                    {lbl.text}
                  </text>
                </g>
              {/each}
            </svg>
          {/if}
        </div>

        <PinBoardOverlays
          {connectingNode}
          {focusNode}
          entries={codex.entries}
          nodeCount={localNodes.length}
          hasSelectedNode={selectedNode !== null}
          {stageWidth}
          {showKin}
          {overflowLeft}
          {overflowRight}
          {fitOverview}
          {zoom}
          onCancelConnect={() => (connectingFromId = null)}
          onClearFocus={() => {
            focusNodeId = null;
            selectedNodeId = null;
          }}
          onOpenTray={() => (trayOpen = true)}
          onTogglePhoneFit={togglePhoneFit}
        />

        {#if selectedNode && mobile.isPhone}
          <PinBoardDock
            node={selectedNode}
            entry={selectedEntry}
            rail={false}
            edges={selectedNodeEdges}
            {nodeById}
            entries={codex.entries}
            onClose={() => {
              selectedNodeId = null;
              focusNodeId = null;
            }}
            onRemoveEdge={(id) => void removeEdge(id)}
            onNudge={(id, dx, dy) => void nudgeNode(id, dx, dy)}
            onOpenFolio={openFolio}
            onStartConnect={(id) => (connectingFromId = id)}
            onRemoveNode={(id) => void removeNode(id)}
          />
        {/if}
      </div>
    {/if}

    {#if (!mobile.isPhone && selectedNode && mode === 'canvas') || (trayOpen && boards.current)}
      <div class="side-rail">
        {#if !mobile.isPhone && selectedNode && mode === 'canvas'}
          <PinBoardDock
            node={selectedNode}
            entry={selectedEntry}
            rail={true}
            edges={selectedNodeEdges}
            {nodeById}
            entries={codex.entries}
            onClose={() => {
              selectedNodeId = null;
              focusNodeId = null;
            }}
            onRemoveEdge={(id) => void removeEdge(id)}
            onNudge={(id, dx, dy) => void nudgeNode(id, dx, dy)}
            onOpenFolio={openFolio}
            onStartConnect={(id) => (connectingFromId = id)}
            onRemoveNode={(id) => void removeNode(id)}
          />
        {/if}

        {#if trayOpen && boards.current}
          <PinBoardUnpinnedTray
            entries={unpinnedEntries}
            bind:query={unpinnedQuery}
            onClose={() => (trayOpen = false)}
            onPin={(entry) => void pinEntry(entry)}
          />
        {/if}
      </div>
    {/if}
  </div>

  <PinBoardModals
    {boardModal}
    bind:boardNameInput
    {edgeModal}
    bind:edgeKindInput
    bind:edgeLabelInput
    {textModal}
    bind:textValueInput
    onCloseBoard={() => (boardModal = null)}
    onSubmitBoard={submitBoardModal}
    onCloseEdge={() => (edgeModal = null)}
    onSubmitEdge={submitEdgeModal}
    onCloseText={() => (textModal = null)}
    onSubmitText={submitTextModal}
  />
</div>

<style>
  .pb-root {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    min-height: 0;
    position: relative;
  }
  :where(.pb-root) :global(.quiet-btn) {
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
  :where(.pb-root) :global(.quiet-btn:hover) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  :where(.pb-root) :global(.quiet-btn:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  :where(.pb-root) :global(.quiet-btn.sm),
  :where(.pb-root) :global(.primary-btn.sm) {
    height: 28px;
    padding: 0 10px;
    font-size: 12px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  :where(.pb-root) :global(.quiet-btn.xs) {
    height: 26px;
    padding: 0 8px;
    font-size: 11.5px;
    flex-shrink: 0;
  }
  :where(.pb-root) :global(.quiet-btn.danger:hover) {
    border-color: var(--kuchiba);
    color: var(--ink);
  }
  :where(.pb-root) :global(.primary-btn) {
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
  :where(.pb-root) :global(.primary-btn:hover),
  :where(.pb-root) :global(.primary-btn:focus-visible) {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
    color: var(--ink);
  }
  :where(.pb-root) :global(.primary-btn:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  :where(.pb-root) :global(.icon-btn) {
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
  :where(.pb-root) :global(.icon-btn:hover) {
    color: var(--ink);
    background: var(--bg-hover);
  }
  :where(.pb-root) :global(.icon-btn:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -2px;
  }
  :where(.pb-root) :global(.icon-btn.sm) {
    width: 26px;
    height: 26px;
    border-radius: var(--radius-sm);
  }
  .pb-body {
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
    background:
      radial-gradient(circle at 1px 1px, color-mix(in oklch, var(--line) 42%, transparent) 1px, transparent 0);
    background-size: 24px 24px;
    touch-action: none;
  }
  .canvas-stage.is-panning {
    cursor: grabbing;
  }
  .canvas-world {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    text-rendering: geometricPrecision;
  }
  .pb-group {
    position: absolute;
    border-radius: 8px;
    border: 1.5px dashed var(--ink-3);
    background: color-mix(in oklch, var(--bg-raise) 36%, transparent);
    text-align: left;
    padding: 10px 14px;
    cursor: move;
    display: flex;
    align-items: flex-start;
  }
  .pb-group.is-selected {
    border-color: var(--akari);
  }
  .group-label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-2);
  }
  .pb-svg {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: visible;
  }
  .pb-labels {
    z-index: 2;
  }
  .pb-edge path {
    stroke-linecap: round;
    transition: stroke 0.15s var(--ease), opacity 0.15s var(--ease);
  }
  .pb-edge.ek-kin path {
    stroke: var(--kaki);
    stroke-width: 1.7;
    stroke-dasharray: 9 4;
  }
  .pb-edge.ek-ally path {
    stroke: var(--koke);
    stroke-width: 1.9;
  }
  .pb-edge.ek-secret path {
    stroke: var(--fuji);
    stroke-width: 1.9;
    stroke-dasharray: 5 4;
  }
  .pb-edge.ek-tension path {
    stroke: var(--kuchiba);
    stroke-width: 2.1;
    stroke-dasharray: 2.2 4.5;
  }
  .pb-edge.ek-custom path {
    stroke: var(--ai);
    stroke-width: 1.8;
    stroke-dasharray: 7 3 2 3;
  }
  .pb-svg .pb-edge.dim path {
    stroke: var(--line);
  }
  .edge-halo {
    fill: var(--bg);
    stroke: var(--line);
    stroke-width: 1;
  }
  .edge-label {
    fill: var(--ink-2);
    font-family: var(--sans);
    font-size: 11px;
    font-weight: 500;
  }
  .side-rail {
    width: 296px;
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
  }
  .empty-stage p {
    margin: 0;
    max-width: 430px;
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
