<script lang="ts">
  import { onMount, tick } from 'svelte';
  import {
    buildFamilyGraph,
    CARD_W,
    lineageFocusIds,
    type DirectKinConnector,
    type FamilyCluster,
    type PositionedCard,
  } from '../../codex/family-layout';
  import { portraitMonogram, portraitPosition, portraitSrc } from '../../codex/portrait';
  import { t, type MessageKey } from '../../i18n';
  import type { CodexEntry, FamilyRelation } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { RELATIONS, relationText } from '../../names/family';
  import { reducedMotion } from '../../actions/motion';
  import { assets } from '../../stores/assets.svelte';
  import { codex, inkOf } from '../../stores/codex.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import { focusDialog, sheetKeys, viewModal } from '../ui/sheet';
  import CodexPortrait from './CodexPortrait.svelte';
  import { openEntry } from './open';

  const uid = $props.id();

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

  const filteredUnlinked = $derived.by(() => {
    const q = unlinkedQuery.trim().toLowerCase();
    if (!q) return graph.unlinked;
    return graph.unlinked.filter(
      (e) =>
        e.title.toLowerCase().includes(q) ||
        (e.summary?.toLowerCase().includes(q) ?? false) ||
        e.aliases.some((a) => a.text.toLowerCase().includes(q)),
    );
  });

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
    if (selectedId && !cur.memberIds.includes(selectedId)) {
      selectedId = null;
    }
    if (focusedId && !cur.memberIds.includes(focusedId)) {
      focusedId = null;
    }
  });

  function snapZoom(raw: number): number {
    if (raw >= 0.96 && raw <= 1.04) return 1;
    return Math.round(raw * 20) / 20;
  }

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

  function spouseBarVisible(bar: { aId: string; bId: string }): boolean {
    if (stageWidth < 40 || !activeCluster) return true;
    const ca = activeCardById.get(bar.aId);
    const cb = activeCardById.get(bar.bId);
    if (!ca || !cb) return true;
    const vis = (c: PositionedCard) => {
      const l = panX + c.x * zoom;
      const r = l + c.w * zoom;
      const shown = Math.max(0, Math.min(r, stageWidth) - Math.max(l, 0));
      return shown >= c.w * zoom * 0.5;
    };
    return vis(ca) && vis(cb);
  }

  function frameCluster(cluster: FamilyCluster | null, fullOverview = false) {
    if (!cluster || !stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40) return;
    stageWidth = rect.width;
    stageHeight = rect.height;
    const isPhoneLand = mobile.form === 'phone-land';
    const padX = rect.width < 600 ? 16 : 24;
    const padY = isPhoneLand ? 8 : rect.width < 600 ? 24 : mobile.active ? 44 : 28;
    const padBottom = isPhoneLand ? 64 : padY;
    const fitW = (rect.width - padX * 2) / Math.max(1, cluster.width);
    const fitH = (rect.height - padY - padBottom) / Math.max(1, cluster.height);
    const rawFit = Math.min(fitW, fitH);

    const railOpen = !mobile.isPhone && ((selectedId !== null && mode === 'canvas' && !overviewAll) || (trayOpen && graph.unlinked.length > 0));
    let targetCards: PositionedCard[] = [];
    if (!fullOverview && !mobile.isPhone) {
      if (focusSet && focusSet.size > 0) {
        targetCards = cluster.cards.filter((c) => focusSet.has(c.entry.id));
      } else if (selectedId) {
        const relIds = new Set<string>([selectedId]);
        for (const r of graph.relationsById.get(selectedId) ?? []) relIds.add(r.otherId);
        targetCards = cluster.cards.filter((c) => relIds.has(c.entry.id));
      }
    }

    if (targetCards.length > 0) {
      const tMinX = Math.min(...targetCards.map((c) => c.x));
      const tMaxX = Math.max(...targetCards.map((c) => c.x + c.w));
      const tbw = Math.max(CARD_W, tMaxX - tMinX);
      const leftPad = 24;
      const rightPad = railOpen ? 52 : 24;
      const availW = Math.max(160, rect.width - leftPad - rightPad);
      const fitBox = Math.min(availW / tbw, fitH);
      const clamped = Math.max(0.70, Math.min(0.85, fitBox));
      zoom = snapZoom(clamped);
      const renderedH = cluster.height * zoom;
      const boxW = tbw * zoom;
      panX = Math.round(leftPad + (availW - boxW) / 2 - tMinX * zoom);
      panY = renderedH < rect.height ? Math.round((rect.height - renderedH) / 2) : padY;
      return;
    }

    const minZoom = fullOverview
      ? 0.28
      : isPhoneLand
        ? 0.55
        : 0.85;
    const clamped = Math.max(minZoom, Math.min(1.0, rawFit));
    zoom = fullOverview
      ? Number(clamped.toFixed(2))
      : isPhoneLand
        ? Math.max(minZoom, Math.floor(clamped * 20) / 20)
        : snapZoom(clamped);
    const renderedW = cluster.width * zoom;
    const renderedH = cluster.height * zoom;
    if (renderedW <= rect.width - padX) {
      panX = Math.round((rect.width - renderedW) / 2);
    } else {
      const topRow = cluster.cards.filter((c) => c.gen === 0);
      const focusCards = topRow.length > 0 ? topRow : cluster.cards.slice(0, 2);
      const targetMidX =
        (Math.min(...focusCards.map((c) => c.x)) + Math.max(...focusCards.map((c) => c.x + c.w))) / 2;
      const rawPanX = Math.round(rect.width / 2 - targetMidX * zoom);
      const minPanX = Math.round(rect.width - renderedW - padX);
      panX = Math.max(minPanX, Math.min(padX, rawPanX));
    }
    if (isPhoneLand) {
      const minCardY = cluster.cards.length ? Math.min(...cluster.cards.map((c) => c.y)) : 0;
      const maxCardY = cluster.cards.length ? Math.max(...cluster.cards.map((c) => c.y + c.h)) : cluster.height;
      const contentH = (maxCardY - minCardY) * zoom;
      const availH = rect.height - padY - padBottom;
      panY =
        contentH < availH
          ? Math.round(padY + (availH - contentH) / 2 - minCardY * zoom)
          : Math.round(padY - minCardY * zoom);
    } else if (mobile.form === 'tablet' && !fullOverview) {
      panY = renderedH < rect.height ? Math.round((rect.height - renderedH) * 0.36) : padY;
    } else if (mobile.isPhone && !fullOverview) {
      panY = padY;
    } else {
      panY = renderedH < rect.height ? Math.round((rect.height - renderedH) / 2) : padY;
    }
  }

  function togglePhoneFit() {
    if (!activeCluster) return;
    fitOverview = !fitOverview;
    frameCluster(activeCluster, fitOverview);
  }

  function ensureCardVisible(card: PositionedCard | null) {
    if (!card || !stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40) return;
    const left = panX + card.x * zoom;
    const right = left + card.w * zoom;
    const top = panY + card.y * zoom;
    const bottom = top + card.h * zoom;
    const pad = 28;
    if (left < pad) panX += Math.round(pad - left);
    else if (right > rect.width - pad) panX -= Math.round(right - (rect.width - pad));
    if (top < pad + 36) panY += Math.round(pad + 36 - top);
    else if (bottom > rect.height - pad) panY -= Math.round(bottom - (rect.height - pad));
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
        const btn = stageEl?.querySelector<HTMLButtonElement>(`[data-entry-id="${CSS.escape(returnId)}"]`);
        btn?.focus();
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
    const prev = zoom;
    const next = Math.max(0.34, Math.min(1.8, Number((prev + delta).toFixed(2))));
    if (next === prev || !stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    const cx = rect.width / 2;
    const cy = rect.height / 2;
    const ratio = next / prev;
    panX = Math.round(cx - (cx - panX) * ratio);
    panY = Math.round(cy - (cy - panY) * ratio);
    zoom = next;
  }

  function onWheel(e: WheelEvent) {
    if (overviewAll) return;
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      stepZoom(e.deltaY < 0 ? 0.12 : -0.12);
    } else {
      e.preventDefault();
      panX -= Math.round(e.deltaX);
      panY -= Math.round(e.deltaY);
    }
  }

  function pointerDistance(): { dist: number; midX: number; midY: number } | null {
    if (activePointers.size < 2 || !stageEl) return null;
    const pts = [...activePointers.values()];
    const rect = stageEl.getBoundingClientRect();
    const dx = pts[1].x - pts[0].x;
    const dy = pts[1].y - pts[0].y;
    return {
      dist: Math.max(10, Math.hypot(dx, dy)),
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
      const ratio = m.dist / pinchState.dist;
      const nextZoom = Math.max(0.34, Math.min(1.8, Number((pinchState.zoom * ratio).toFixed(2))));
      const applied = nextZoom / pinchState.zoom;
      zoom = nextZoom;
      panX = Math.round(m.midX - (pinchState.midX - pinchState.panX) * applied);
      panY = Math.round(m.midY - (pinchState.midY - pinchState.panY) * applied);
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
    const cards = activeCluster.cards;
    const idx = cards.findIndex((c) => c.entry.id === id);
    if (idx < 0) return;
    let nextIdx = -1;
    if (e.key === 'ArrowRight') nextIdx = (idx + 1) % cards.length;
    else if (e.key === 'ArrowLeft') nextIdx = (idx - 1 + cards.length) % cards.length;
    else if (e.key === 'ArrowDown') {
      const cur = cards[idx];
      const below = cards.filter((c) => c.gen > cur.gen).sort((a, b) => a.gen - b.gen || Math.abs(a.x - cur.x) - Math.abs(b.x - cur.x));
      if (below[0]) nextIdx = cards.indexOf(below[0]);
    } else if (e.key === 'ArrowUp') {
      const cur = cards[idx];
      const above = cards.filter((c) => c.gen < cur.gen).sort((a, b) => b.gen - a.gen || Math.abs(a.x - cur.x) - Math.abs(b.x - cur.x));
      if (above[0]) nextIdx = cards.indexOf(above[0]);
    }
    if (nextIdx >= 0) {
      e.preventDefault();
      const targetCard = cards[nextIdx];
      selectedId = targetCard.entry.id;
      ensureCardVisible(targetCard);
      const el = stageEl?.querySelector<HTMLButtonElement>(`[data-entry-id="${CSS.escape(targetCard.entry.id)}"]`);
      el?.focus();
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

  function directLabel(conn: DirectKinConnector): string {
    const keys: Record<DirectKinConnector['labelKey'], MessageKey> = {
      cousin: 'familyTree.directCousin',
      aunt: 'familyTree.directAunt',
      uncle: 'familyTree.directUncle',
      aunt_uncle: 'familyTree.directAuntUncle',
      sibling: 'familyTree.directSibling',
      grandparent: 'familyTree.directGrandparent',
    };
    return t(keys[conn.labelKey]);
  }

  const ROLE_PRIORITY: readonly FamilyRelation[] = [
    'father',
    'mother',
    'parent',
    'aunt',
    'uncle',
    'grandparent',
    'child',
    'spouse',
    'cousin',
    'sibling',
    'nibling',
    'grandchild',
  ];

  function shortName(full: string): string {
    const parts = full.trim().split(/\s+/).filter(Boolean);
    return parts[0] ?? full;
  }

  function lineageCaption(entryId: string, fallback: string): string {
    const rels = graph.relationsById.get(entryId) ?? [];
    if (rels.length === 0) return fallback;
    for (const kind of ROLE_PRIORITY) {
      const matching = rels.filter((r) => r.relation === kind);
      if (matching.length === 0) continue;
      const names = matching.slice(0, 2).map((r) => shortName(r.otherTitle));
      const label = matching.length > 2 ? `${names.join(', ')}, …` : names.join(', ');
      const rawRole = t(`family.rel.${kind}` as MessageKey);
      const role = rawRole.charAt(0).toUpperCase() + rawRole.slice(1);
      return t('familyTree.roleOf', { role, names: label });
    }
    return fallback;
  }

  function capFirst(s: string): string {
    return s ? s.charAt(0).toUpperCase() + s.slice(1) : s;
  }

  function isDimmed(id: string): boolean {
    return focusSet !== null && !focusSet.has(id);
  }

  function isEdgeHighlighted(ids: string[]): boolean {
    if (!focusSet) return false;
    return ids.every((id) => focusSet.has(id));
  }

  function isEdgeDimmed(ids: string[]): boolean {
    if (!focusSet) return false;
    return !ids.some((id) => focusSet.has(id));
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="ft-root" class:reduced-motion={reducedMotion()} data-testid="family-tree-view">
  <div class="ft-bar" role="toolbar" aria-label={t('familyTree.title')}>
    <div class="ft-bar-left">
      {#if graph.clusters.length > 0}
        <div class="cluster-pills" role="group" aria-label={t('familyTree.title')}>
          {#each graph.clusters as cl (cl.id)}
            <button
              type="button"
              class="pill"
              data-testid="ft-cluster-pill"
              data-cluster-id={cl.id}
              aria-pressed={!overviewAll && activeCluster?.id === cl.id}
              onclick={() => selectCluster(cl.id)}
            >
              <span>{cl.name}</span>
              <span class="pill-n">{formatNumber(cl.memberIds.length)}</span>
            </button>
          {/each}
          {#if graph.clusters.length > 1}
            <span class="pill-sep" aria-hidden="true"></span>
            <button
              type="button"
              class="pill fit-pill"
              data-testid="ft-fit-all"
              aria-pressed={overviewAll}
              onclick={toggleFitAll}
            >
              {t('familyTree.fitAll')}
            </button>
          {/if}
        </div>
      {/if}
    </div>

    <div class="ft-bar-right">
      {#if characters.length >= 2}
        <button
          type="button"
          class="tool-btn"
          data-testid="ft-link-open"
          onclick={() => openLinkModal()}
        >
          <Icon name="link" size={13} />
          <span>{t('familyTree.linkRelative')}</span>
        </button>
      {/if}

      {#if graph.unlinked.length > 0}
        <button
          type="button"
          class="tool-btn"
          data-testid="ft-unlinked-toggle"
          aria-expanded={trayOpen}
          onclick={() => (trayOpen = !trayOpen)}
        >
          <Icon name="person" size={13} />
          <span>{t('familyTree.unlinkedCount', { n: formatNumber(graph.unlinked.length) })}</span>
        </button>
      {/if}

      {#if mode === 'canvas' && !overviewAll && activeCluster && !mobile.isPhone}
        <div class="zoom-group" role="group" aria-label={t('familyTree.zoomGroup')}>
          <button
            type="button"
            class="icon-btn"
            data-testid="ft-zoom-out"
            aria-label={t('familyTree.zoomOut')}
            title={t('familyTree.zoomOut')}
            onclick={() => stepZoom(-0.14)}
          >−</button>
          <button
            type="button"
            class="zoom-readout"
            data-testid="ft-zoom-reset"
            title={t('familyTree.fitCluster')}
            onclick={() => frameCluster(activeCluster)}
          >{Math.round(zoom * 100)}%</button>
          <button
            type="button"
            class="icon-btn"
            data-testid="ft-zoom-in"
            aria-label={t('familyTree.zoomIn')}
            title={t('familyTree.zoomIn')}
            onclick={() => stepZoom(0.14)}
          >+</button>
        </div>
      {/if}

      <div class="seg" role="group" aria-label={t('familyTree.title')}>
        <button
          type="button"
          class="seg-btn"
          data-testid="ft-mode-canvas"
          aria-pressed={mode === 'canvas'}
          aria-label={t('familyTree.viewCanvas')}
          title={t('familyTree.viewCanvas')}
          onclick={() => (mode = 'canvas')}
        >
          <Icon name="family" size={14} />
        </button>
        <button
          type="button"
          class="seg-btn"
          data-testid="ft-mode-list"
          aria-pressed={mode === 'list'}
          aria-label={t('familyTree.viewList')}
          title={t('familyTree.viewList')}
          onclick={() => (mode = 'list')}
        >
          <Icon name="list" size={14} />
        </button>
      </div>
    </div>
  </div>

  {#if graph.issues.length > 0}
    <div class="issue-strip" role="status" data-testid="ft-issues">
      {#each graph.issues as issue, i (issue.kind + i)}
        <p class="issue-line">
          {issue.kind === 'cycle'
            ? t('familyTree.issueCycle', { detail: issue.detail })
            : t('familyTree.issueConflict', { detail: issue.detail })}
        </p>
      {/each}
    </div>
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
      <div class="list-stage" aria-label={t('familyTree.title')} data-testid="ft-list-view">
        {#each visibleListClusters as cl (cl.id)}
          <section class="list-cluster" aria-labelledby="{uid}-cl-{cl.id}">
            <div class="list-cluster-head">
              <h2 id="{uid}-cl-{cl.id}">{cl.name}</h2>
              <span class="list-meta">
                {t('familyTree.membersCount', { n: formatNumber(cl.memberIds.length) })} ·
                {t('familyTree.gensCount', { n: formatNumber(cl.generationCount) })}
              </span>
            </div>
            {#each cl.bands as band (band.gen)}
              {@const rowCards = cl.cards.filter((c) => c.gen === band.gen)}
              <div class="list-gen">
                <h3 class="list-gen-label">{t('familyTree.genLabel', { roman: band.roman })}</h3>
                <ul class="list-rows">
                  {#each rowCards as card (card.entry.id)}
                    {@const rels = graph.relationsById.get(card.entry.id) ?? []}
                    <li class="list-row" data-testid="ft-list-row" data-entry-id={card.entry.id}>
                      <div class="list-row-main">
                        <CodexPortrait entry={card.entry} size="sm" />
                        <div class="list-row-text">
                          <button type="button" class="list-name" onclick={() => openFolio(card.entry.id)}>
                            {card.entry.title}
                          </button>
                          {#if rels.length}
                            <div class="list-rels">
                              {#each rels as r (r.relation + r.otherId)}
                                <span class="rel-tag">
                                  <span>{relationText(r.relation, r.otherTitle)}</span>
                                  <button
                                    type="button"
                                    class="rel-x"
                                    aria-label="{t('familyTree.unlink')}: {relationText(r.relation, r.otherTitle)}"
                                    onclick={() => void removeLink(card.entry.id, r.otherId, r.relation)}
                                  >
                                    <Icon name="close" size={10} />
                                  </button>
                                </span>
                              {/each}
                            </div>
                          {/if}
                        </div>
                      </div>
                      <button
                        type="button"
                        class="quiet-btn sm"
                        onclick={() => openLinkModal(card.entry.id)}
                      >
                        {t('familyTree.linkRelative')}
                      </button>
                    </li>
                  {/each}
                </ul>
              </div>
            {/each}
          </section>
        {/each}
      </div>
    {:else if overviewAll && graph.clusters.length > 1}
      <div class="overview-stage" data-testid="ft-overview">
        <div class="overview-grid">
          {#each graph.clusters as cl (cl.id)}
            <button
              type="button"
              class="cluster-block"
              data-testid="ft-cluster-block"
              data-cluster-id={cl.id}
              onclick={() => selectCluster(cl.id)}
            >
              <div class="cb-head">
                <h2 class="cb-name">{cl.name}</h2>
                <span class="cb-count">{t('familyTree.membersCount', { n: formatNumber(cl.memberIds.length) })}</span>
              </div>
              <div class="cb-meta">{t('familyTree.gensCount', { n: formatNumber(cl.generationCount) })}</div>
              <div class="cb-avatars">
                {#each cl.cards.slice(0, 5) as card (card.entry.id)}
                  <span class="cb-av" title={card.entry.title}>
                    <CodexPortrait entry={card.entry} size="sm" />
                  </span>
                {/each}
                {#if cl.memberIds.length > 5}
                  <span class="cb-more" aria-hidden="true">+{formatNumber(cl.memberIds.length - 5)}</span>
                {/if}
              </div>
              <p class="cb-names">
                {cl.previewNames.join(' · ')}{#if cl.memberIds.length > cl.previewNames.length} · +{formatNumber(cl.memberIds.length - cl.previewNames.length)}{/if}
              </p>
              <span class="cb-cta">{t('familyTree.clickToFocusClan')} →</span>
            </button>
          {/each}
        </div>
      </div>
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
              {#if spouseBarVisible(bar)}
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
              {@const text = directLabel(conn)}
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
            {@const roleLine = lineageCaption(card.entry.id, card.subtitle)}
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
          {@render detailDock(selectedEntry, false)}
        {/if}
      </div>
    {/if}

    {#if (!mobile.isPhone && selectedEntry && mode === 'canvas' && !overviewAll) || (trayOpen && graph.unlinked.length > 0)}
      <div class="side-rail">
        {#if !mobile.isPhone && selectedEntry && mode === 'canvas' && !overviewAll}
          {@render detailDock(selectedEntry, true)}
        {/if}

        {#if trayOpen && graph.unlinked.length > 0}
          <aside class="unlinked-tray" data-testid="ft-unlinked-tray" aria-label={t('familyTree.unlinked')}>
            <div class="tray-head">
              <h3>{t('familyTree.unlinked')} ({formatNumber(graph.unlinked.length)})</h3>
              <button
                type="button"
                class="icon-btn sm"
                aria-label={t('family.close')}
                onclick={() => (trayOpen = false)}
              >
                <Icon name="close" size={12} />
              </button>
            </div>
            <label class="tray-search">
              <Icon name="search" size={13} />
              <input
                type="search"
                bind:value={unlinkedQuery}
                data-testid="ft-unlinked-search"
                placeholder={t('familyTree.searchUnlinked')}
                aria-label={t('familyTree.searchUnlinked')}
              />
            </label>
            <ul class="tray-list">
              {#each filteredUnlinked as entry (entry.id)}
                <li class="tray-item" data-testid="ft-unlinked-item" data-entry-id={entry.id}>
                  <button type="button" class="tray-entry" onclick={() => openFolio(entry.id)}>
                    <CodexPortrait {entry} size="xs" />
                    <span class="tray-title">{entry.title}</span>
                  </button>
                  <button
                    type="button"
                    class="quiet-btn xs"
                    data-testid="ft-unlinked-link"
                    onclick={() => openLinkModal(entry.id)}
                  >
                    {t('familyTree.linkRelative')}
                  </button>
                </li>
              {/each}
            </ul>
          </aside>
        {/if}
      </div>
    {/if}
  </div>

  {#if linkOpen}
    <div
      class="modal-scrim"
      role="presentation"
      onclick={(e) => {
        if (e.target === e.currentTarget) linkOpen = false;
      }}
    >
      <div
        class="link-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="{uid}-link-title"
        tabindex="-1"
        data-chrome="sheet"
        data-testid="ft-link-modal"
        {@attach viewModal}
        {@attach focusDialog}
        onkeydown={(e) => sheetKeys(e, e.currentTarget, () => (linkOpen = false))}
      >
        <form class="link-form" onsubmit={submitLink}>
          <h2 id="{uid}-link-title">
            {t('familyTree.linkHeading', { name: graph.byId.get(linkFromId)?.title ?? '' })}
          </h2>

          <div class="form-row">
            <label for="{uid}-from">{t('codex.kind.character')}</label>
            <Select
              id="{uid}-from"
              testid="ft-link-from"
              value={linkFromId}
              options={characters.map((c) => ({ value: c.id, label: c.title }))}
              onchange={(v) => {
                linkFromId = v;
                if (linkOfId === v) linkOfId = characters.find((c) => c.id !== v)?.id ?? '';
              }}
            />
          </div>

          <div class="form-row">
            <label for="{uid}-rel">
              {t('familyTree.linkRolePrompt', { name: graph.byId.get(linkFromId)?.title ?? '' })}
            </label>
            <Select
              id="{uid}-rel"
              testid="ft-link-relation"
              value={linkRelation}
              options={RELATIONS.map((rel) => ({ value: rel, label: t(`family.rel.${rel}` as MessageKey) }))}
              onchange={(v) => (linkRelation = v as FamilyRelation)}
            />
          </div>

          <div class="form-row">
            <label for="{uid}-of">{t('familyTree.linkOfPrompt')}</label>
            <Select
              id="{uid}-of"
              testid="ft-link-of"
              value={linkOfId}
              options={characters.filter((c) => c.id !== linkFromId).map((c) => ({ value: c.id, label: c.title }))}
              onchange={(v) => (linkOfId = v)}
            />
          </div>

          <div class="modal-actions">
            <button type="button" class="quiet-btn" onclick={() => (linkOpen = false)}>
              {t('familyTree.linkCancel')}
            </button>
            <button
              type="submit"
              class="primary-btn"
              data-testid="ft-link-submit"
              disabled={linkSaving || !linkFromId || !linkOfId || linkFromId === linkOfId}
            >
              {t('familyTree.linkSave')}
            </button>
          </div>
        </form>
      </div>
    </div>
  {/if}
</div>

{#snippet detailDock(entry: CodexEntry, rail: boolean)}
  <aside class="detail-dock" class:rail-dock={rail} data-testid="ft-detail-dock" aria-label={entry.title}>
    <div class="dock-head">
      <div class="dock-id">
        <CodexPortrait {entry} size="sm" />
        <div>
          <h3 class="dock-name">{entry.title}</h3>
          {#if entry.summary}
            <p class="dock-sum">{entry.summary}</p>
          {/if}
        </div>
      </div>
      <button
        type="button"
        class="icon-btn sm"
        aria-label={t('family.close')}
        onclick={() => {
          selectedId = null;
          focusedId = null;
        }}
      >
        <Icon name="close" size={12} />
      </button>
    </div>

    <div class="dock-rels">
      <div class="dock-label">{t('familyTree.relationsHeading')}</div>
      {#if selectedRelations.length === 0}
        <p class="dock-empty">{t('familyTree.noTiesYet')}</p>
      {:else}
        <ul class="dock-list">
          {#each selectedRelations as r (r.relation + r.otherId)}
            <li>
              <button
                type="button"
                class="dock-rel-link"
                onclick={() => {
                  selectedId = r.otherId;
                  focusedId = r.otherId;
                }}
              >
                {capFirst(relationText(r.relation, r.otherTitle))}
              </button>
              <button
                type="button"
                class="dock-unlink"
                data-testid="ft-unlink-btn"
                data-other-id={r.otherId}
                aria-label="{t('familyTree.unlink')}: {relationText(r.relation, r.otherTitle)}"
                onclick={() => void removeLink(entry.id, r.otherId, r.relation)}
              >
                {t('familyTree.unlink')}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>

    <div class="dock-actions">
      <button
        type="button"
        class="primary-btn sm"
        data-testid="ft-open-folio"
        onclick={() => openFolio(entry.id)}
      >
        {t('familyTree.openEntry')}
      </button>
      <button
        type="button"
        class="quiet-btn sm"
        data-testid="ft-dock-link"
        onclick={() => openLinkModal(entry.id)}
      >
        <Icon name="link" size={12} />{t('familyTree.linkRelative')}
      </button>
    </div>
  </aside>
{/snippet}

<style>
  .ft-root {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    min-height: 0;
    position: relative;
  }

  .ft-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px 14px;
    flex-wrap: wrap;
    padding: 8px var(--room-x-end) 8px var(--room-x);
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg);
    flex-shrink: 0;
  }

  .ft-bar-left,
  .ft-bar-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    min-width: 0;
  }

  .cluster-pills {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .pill-sep {
    width: 1px;
    height: 18px;
    background: var(--line);
    margin: 0 2px;
    flex-shrink: 0;
  }

  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    transition: border-color 0.15s var(--ease), color 0.15s var(--ease), background 0.15s var(--ease);
  }
  .pill:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .pill:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .pill[aria-pressed='true'] {
    border-color: var(--ink-3);
    color: var(--ink);
    background: var(--bg-hover);
  }
  .pill-n {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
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
    border-radius: 4px;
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
    border-radius: 999px;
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

  .tool-btn,
  .quiet-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 12.5px;
    cursor: pointer;
    transition: border-color 0.15s var(--ease), color 0.15s var(--ease), background 0.15s var(--ease);
  }
  .tool-btn:hover,
  .quiet-btn:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .tool-btn:focus-visible,
  .quiet-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .tool-btn[aria-expanded='true'] {
    border-color: var(--ink-3);
    background: var(--bg-hover);
    color: var(--ink);
  }
  .quiet-btn.sm,
  .primary-btn.sm {
    height: 28px;
    padding: 0 10px;
    font-size: 12px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .quiet-btn.xs {
    height: 26px;
    padding: 0 8px;
    font-size: 11.5px;
    flex-shrink: 0;
  }

  .primary-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 12px;
    border-radius: 999px;
    border: 1px solid color-mix(in oklch, var(--akari) 58%, transparent);
    background: transparent;
    color: var(--akari);
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color 0.15s var(--ease), color 0.15s var(--ease);
  }
  .primary-btn:hover:not(:disabled),
  .primary-btn:focus-visible:not(:disabled) {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
    color: var(--ink);
  }
  .primary-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .primary-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .zoom-group {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-raise);
    overflow: hidden;
  }
  .icon-btn {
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
  .icon-btn:hover {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .icon-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -2px;
  }
  .icon-btn.sm {
    width: 26px;
    height: 26px;
    border-radius: 5px;
  }
  .zoom-readout {
    height: 28px;
    min-width: 44px;
    padding: 0 6px;
    border: 0;
    border-left: 1px solid var(--line-soft);
    border-right: 1px solid var(--line-soft);
    background: transparent;
    color: var(--ink-2);
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }
  .zoom-readout:hover {
    color: var(--ink);
  }
  .zoom-readout:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -2px;
  }

  .seg {
    display: inline-flex;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-raise);
    padding: 2px;
    gap: 2px;
  }
  .seg-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 24px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--ink-3);
    cursor: pointer;
  }
  .seg-btn[aria-pressed='true'] {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .seg-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .issue-strip {
    padding: 8px 24px;
    border-bottom: 1px solid var(--line-soft);
    background: color-mix(in oklch, var(--kuchiba) 10%, var(--bg));
    color: var(--ink);
    font-size: 12.5px;
  }
  .issue-line {
    margin: 0;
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
    border-radius: 3px;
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

  .detail-dock {
    position: absolute;
    left: 16px;
    bottom: 16px;
    width: min(320px, calc(100% - 32px));
    max-height: 52%;
    overflow-y: auto;
    padding: 14px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    box-shadow: 0 8px 24px color-mix(in oklch, var(--shadow) 32%, transparent);
    display: flex;
    flex-direction: column;
    gap: 10px;
    z-index: 4;
  }
  .detail-dock.rail-dock {
    position: static;
    width: auto;
    max-height: 56%;
    border: 0;
    border-radius: 0;
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg-rail);
    box-shadow: none;
    flex-shrink: 0;
  }
  .detail-dock.rail-dock:last-child {
    border-bottom: 0;
    max-height: 100%;
    flex: 1 1 auto;
  }
  .dock-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }
  .dock-id {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .dock-name {
    margin: 0;
    font-family: var(--serif);
    font-size: 16px;
    font-weight: 500;
    color: var(--ink);
  }
  .dock-sum {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .dock-label {
    font-size: 11px;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--ink-3);
    margin-bottom: 4px;
  }
  .dock-empty {
    margin: 0;
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .dock-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .dock-list li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 3px 0;
  }
  .dock-rel-link {
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font-size: 12.5px;
    padding: 0;
    text-align: left;
    cursor: pointer;
  }
  .dock-rel-link:hover {
    color: var(--ink);
    text-decoration: underline;
  }
  .dock-unlink {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 11.5px;
    cursor: pointer;
    padding: 2px 4px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .dock-unlink:hover {
    color: var(--ink);
  }
  .dock-actions {
    display: flex;
    gap: 8px;
    padding-top: 4px;
    border-top: 1px solid var(--line-soft);
  }

  .unlinked-tray {
    width: 100%;
    flex: 1 1 auto;
    background: var(--bg-rail);
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 12px;
    gap: 10px;
  }
  .tray-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .tray-head h3 {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--ink);
  }
  .tray-search {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    height: 30px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--ink-3);
    transition: border-color 0.15s var(--ease), box-shadow 0.15s var(--ease);
  }
  .tray-search:focus-within {
    border-color: var(--akari);
    box-shadow: 0 0 0 2px color-mix(in oklch, var(--akari) 22%, transparent);
  }
  .tray-search input {
    border: 0;
    background: transparent;
    color: var(--ink);
    font-size: 12.5px;
    width: 100%;
    outline: none;
  }
  .tray-search input::placeholder {
    color: var(--ink-3);
    opacity: 1;
  }
  .tray-list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tray-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px;
    border-radius: 6px;
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
  }
  .tray-entry {
    display: flex;
    align-items: center;
    gap: 8px;
    border: 0;
    background: transparent;
    color: var(--ink);
    font-size: 12.5px;
    min-width: 0;
    cursor: pointer;
    padding: 0;
    text-align: left;
  }
  .tray-title {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .overview-stage,
  .list-stage {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 24px;
  }
  .overview-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 16px;
    max-width: 1060px;
    margin: 0 auto;
  }
  .cluster-block {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding: 18px;
    border-radius: 10px;
    border: 1px solid var(--line);
    border-top: 3px solid var(--kaki);
    background: var(--bg-raise);
    color: var(--ink);
    text-align: left;
    cursor: pointer;
    transition: border-color 0.15s var(--ease), transform 0.15s var(--ease);
  }
  .cluster-block:hover {
    border-color: var(--ink-3);
  }
  .cluster-block:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .cb-head {
    width: 100%;
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .cb-name {
    margin: 0;
    font-family: var(--serif);
    font-size: 18px;
    font-weight: 500;
  }
  .cb-count,
  .cb-meta {
    font-size: 12px;
    color: var(--ink-3);
  }
  .cb-avatars {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
  }
  .cb-av {
    display: inline-flex;
  }
  .cb-more {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 28px;
    min-width: 28px;
    padding: 0 7px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 11px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .cb-names {
    margin: 2px 0 0;
    font-size: 12.5px;
    color: var(--ink-2);
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .cb-cta {
    margin-top: auto;
    padding-top: 6px;
    font-size: 12px;
    font-weight: 500;
    color: var(--ink-2);
    transition: color 0.15s var(--ease);
  }
  .cluster-block:hover .cb-cta {
    color: var(--ink);
  }

  .list-cluster {
    max-width: 760px;
    margin: 0 auto 28px;
  }
  .list-cluster-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    border-bottom: 1px solid var(--line);
    padding-bottom: 8px;
    margin-bottom: 14px;
  }
  .list-cluster-head h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 20px;
    font-weight: 500;
  }
  .list-meta {
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .list-gen {
    margin-bottom: 16px;
  }
  .list-gen-label {
    margin: 0 0 8px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .list-rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .list-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 8px;
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
  }
  .list-row-main {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .list-row-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .list-name {
    border: 0;
    background: transparent;
    color: var(--ink);
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 500;
    padding: 0;
    text-align: left;
    cursor: pointer;
  }
  .list-name:hover {
    text-decoration: underline;
  }
  .list-rels {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .rel-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 11.5px;
  }
  .rel-x {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 24px;
    min-height: 24px;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    cursor: pointer;
    padding: 0;
    border-radius: 999px;
  }
  .rel-x:hover {
    color: var(--ink);
  }

  .empty-stage {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    padding: 36px 24px;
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

  .modal-scrim {
    position: fixed;
    inset: 0;
    background: color-mix(in oklch, var(--shadow) 54%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    z-index: 40;
  }
  .link-modal {
    width: min(380px, 100%);
    padding: 20px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
  }
  .link-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .link-modal h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 18px;
    font-weight: 500;
  }
  .form-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .form-row label {
    font-size: 12px;
    color: var(--ink-2);
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
</style>
