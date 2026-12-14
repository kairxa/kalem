<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { captureRects, playFlip, viewFade } from '../lib/actions/motion';
  import { sortable } from '../lib/actions/sortable';
  import type { MenuItem } from '../lib/components/binder/RowMenu.svelte';
  import { tagGroup } from '../lib/components/binder/tagMenu';
  import Band from '../lib/components/board/Band.svelte';
  import BoardHeader from '../lib/components/board/BoardHeader.svelte';
  import Card from '../lib/components/board/Card.svelte';
  import FolderCard from '../lib/components/board/FolderCard.svelte';
  import { smartQuerySummary } from '../lib/components/board/text';
  import { collectionGroup } from '../lib/components/collections/collectionMenu';
  import Icon from '../lib/components/ui/Icon.svelte';
  import { isImeKey } from '../lib/editor/ime';
  import { t } from '../lib/i18n';
  import type { BinderNode } from '../lib/ipc';
  import { trashBinderWithUndo } from '../lib/app/trashUndo';
  import { binder } from '../lib/stores/binder.svelte';
  import {
    bandIds,
    boardDropTarget,
    boardMoveTarget,
    collectionBand,
    collectionMoveItems,
    docsIn,
    folderBands,
    gridMove,
    liveFolder,
    moveInList,
    scopeKey,
    type Band as BandT,
    type GridKey,
  } from '../lib/stores/board';
  import { board } from '../lib/stores/board.svelte';
  import { codex } from '../lib/stores/codex.svelte';
  import { collections } from '../lib/stores/collections.svelte';
  import { editorSession } from '../lib/stores/editorSession.svelte';
  import type { DropPosition } from '../lib/stores/tree';
  import { oneLine } from '../lib/stores/fields';
  import { project } from '../lib/stores/project.svelte';
  import { ui } from '../lib/stores/ui.svelte';

  const uid = $props.id();
  let bandsEl = $state<HTMLDivElement>();
  let editingId = $state<string | null>(null);
  let menuFor = $state<string | null>(null);
  let revealed = $state<string | null>(null);
  let revealTimer: ReturnType<typeof setTimeout> | undefined;

  const tree = $derived(binder.tree);
  const scope = $derived(board.current);
  const folder = $derived(tree && scope?.kind === 'folder' ? liveFolder(tree, scope.id) : null);
  const collection = $derived(scope?.kind === 'collection' ? collections.find(scope.id) : null);
  const bands = $derived.by((): BandT[] => {
    if (!tree) return [];
    if (folder) return folderBands(folder);
    if (collection) return [collectionBand(tree, collection.id, collection.name, collections.ids)];
    return [];
  });
  const ids = $derived(bandIds(bands));
  const flat = $derived(ids.flat());
  const docs = $derived(folder ? docsIn(folder) : bands.flatMap((b) => b.items.map((i) => i.node)));
  const counts = $derived(folder ? folder.counts : (bands[0]?.counts ?? { words: 0, chars: 0 }));
  const reorder = $derived(folder ? 'tree' : collection?.kind === 'manual' ? 'items' : 'off');
  const canReorder = $derived(reorder !== 'off');
  const hasNestedFolders = $derived(bands.some((b) => b.kind === 'folder' && b.items.some((it) => it.kind === 'folder')));
  const collectionNote = $derived.by(() => {
    if (!collection) return null;
    if (collection.kind === 'smart') {
      return smartQuerySummary(collection.query, {
        statuses: project.info?.statuses ?? [],
        labels: project.info?.labels ?? [],
        fields: project.info?.fields ?? [],
        mentionName: (id) => codex.refText(id),
      });
    }
    return docs.length ? t('board.manualHint') : null;
  });
  const stop = $derived(
    board.focusId && flat.includes(board.focusId)
      ? board.focusId
      : editorSession.activeId && flat.includes(editorSession.activeId)
        ? editorSession.activeId
        : (flat[0] ?? null),
  );
  const scopeTitle = $derived(collection?.name ?? folder?.title ?? '');

  const cardEl = (id: string) => bandsEl?.querySelector<HTMLElement>(`[data-flip-id="${CSS.escape(id)}"]`) ?? null;

  async function focusCard(id: string | null) {
    if (!id) return;
    board.focusId = id;
    await tick();
    cardEl(id)?.focus();
  }

  $effect(() => {
    void board.showSeq;
    untrack(async () => {
      await tick();
      if (document.getElementById('contents')?.contains(document.activeElement)) return;
      if (stop) cardEl(stop)?.focus();
    });
  });

  onMount(() => () => clearTimeout(revealTimer));

  $effect(() => {
    const seq = board.revealSeq;
    if (seq === board.revealDone) return;
    board.revealDone = seq;
    untrack(async () => {
      const id = board.focusId;
      await tick();
      const el = id ? cardEl(id) : null;
      if (!el) return;
      el.scrollIntoView({ block: 'nearest' });
      revealed = id;
      clearTimeout(revealTimer);
      revealTimer = setTimeout(() => (revealed = null), 1200);
    });
  });

  function columns(): number[] {
    return [...(bandsEl?.querySelectorAll<HTMLElement>('[data-band]') ?? [])].map((list) => {
      const cards = [...list.querySelectorAll<HTMLElement>('[data-flip-id]')];
      if (!cards.length) return 1;
      const top = cards[0].offsetTop;
      return Math.max(1, cards.filter((c) => Math.abs(c.offsetTop - top) < 2).length);
    });
  }

  async function settle(id: string, run: () => Promise<unknown>) {
    const before = captureRects(bandsEl);
    await run();
    await tick();
    playFlip(bandsEl, before);
    await focusCard(id);
  }

  function move(id: string, delta: -1 | 1) {
    if (!tree) return;
    if (reorder === 'tree') {
      if (boardMoveTarget(tree, bands, id, delta)) void settle(id, () => binder.move(id, (t) => boardMoveTarget(t, bands, id, delta)));
    } else if (reorder === 'items' && collection) {
      const items = collectionMoveItems(collection.items, collections.ids, id, delta);
      if (items) void settle(id, () => collections.setItems(collection.id, items));
    }
  }

  function canDrop(id: string, targetId: string, pos: DropPosition): boolean {
    if (!tree) return false;
    if (reorder === 'tree') return boardDropTarget(tree, id, targetId, pos) !== null;
    if (reorder === 'items' && collection && pos !== 'inside') return moveInList(collection.items, id, targetId, pos) !== null;
    return false;
  }

  function onDrop(id: string, targetId: string, pos: DropPosition) {
    if (!tree) return;
    if (reorder === 'tree') {
      const target = boardDropTarget(tree, id, targetId, pos);
      if (target) void settle(id, () => binder.move(id, target));
    } else if (reorder === 'items' && collection && pos !== 'inside') {
      const items = moveInList(collection.items, id, targetId, pos);
      if (items) void settle(id, () => collections.setItems(collection.id, items));
    }
  }

  async function openScene(id: string) {
    board.focusId = id;
    await binder.select(id, { holdInput: true });
    if (binder.selectedId !== id) return;
    ui.view = 'write';
    await tick();
    editorSession.focus();
  }

  const KEYS: Record<string, GridKey> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Home: 'home', End: 'end' };

  function handleAltCardMove(e: KeyboardEvent, id: string, isDoc: boolean) {
    e.preventDefault();
    if (!isDoc) return;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') move(id, -1);
    else if (e.key === 'ArrowRight' || e.key === 'ArrowDown') move(id, 1);
  }

  function handlePlainCardKey(e: KeyboardEvent, id: string, isDoc: boolean) {
    if (e.key in KEYS) {
      e.preventDefault();
      const next = gridMove(ids, columns(), id, KEYS[e.key]);
      if (next) void focusCard(next);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (isDoc) void openScene(id);
      else board.open({ kind: 'folder', id });
    } else if (e.key === 'F2' && isDoc) {
      e.preventDefault();
      editingId = id;
    }
  }

  function onKey(e: KeyboardEvent, node: BinderNode) {
    if (isImeKey(e) || e.target !== e.currentTarget) return;
    const id = node.id;
    const isDoc = node.kind === 'doc';
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      e.preventDefault();
      if (isDoc) menuFor = id;
      return;
    }
    if (e.altKey && e.key in KEYS && !e.ctrlKey && !e.metaKey) {
      handleAltCardMove(e, id, isDoc);
      return;
    }
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    handlePlainCardKey(e, id, isDoc);
  }

  async function saveSynopsis(id: string, text: string | null) {
    if (editingId !== id) return;
    editingId = null;
    const node = binder.find(id)?.node;
    const clean = text === null ? null : oneLine(text);
    if (node && clean !== null && clean !== oneLine(node.synopsis)) await binder.setMeta(id, { synopsis: clean || null });
    if (bandsEl?.contains(document.activeElement) || document.activeElement === document.body) await focusCard(id);
  }

  async function newScene(band: BandT) {
    if (!band.folderId) return;
    const id = await binder.createIn(band.folderId, 'doc');
    if (!id) return;
    board.focusId = id;
    editingId = id;
  }

  function menuItems(node: BinderNode): MenuItem[] {
    const id = node.id;
    const items: MenuItem[] = [
      { id: 'open', label: t('board.openScene'), run: () => void openScene(id) },
      tagGroup(id, 'status', node.status),
      tagGroup(id, 'label', node.label),
      collectionGroup(id),
    ];
    if (collection?.kind === 'manual') {
      const cid = collection.id;
      items.push({ id: 'remove', label: t('collections.removeFrom'), run: () => void collections.toggleMember(cid, id) });
    }
    items.push({ id: 'trash', label: t('binder.moveToTrash'), danger: true, run: () => void trashBinderWithUndo(id) });
    return items;
  }
</script>

<section
  class="board"
  aria-labelledby="{uid}-title"
  data-testid="corkboard"
  data-scope={scope ? scopeKey(scope) : undefined}
  data-sortable-scroll
  in:viewFade
  out:viewFade
>
  <div class="board-in">
    <BoardHeader
      view="corkboard"
      {folder}
      {collection}
      scenes={docs.length}
      {counts}
      titleId="{uid}-title"
      hideEditSearch={collection?.kind === 'smart' && docs.length === 0}
    />
    <div
      class="bands"
      bind:this={bandsEl}
      use:sortable={{ layout: 'grid', onDrop, canDrop, disabled: reorder === 'off' || editingId !== null }}
    >
    {#each bands as band (band.key)}
      {@const singleAnonymous = !band.title && bands.length === 1}
      {@const singleCollection = band.kind === 'collection' && bands.length === 1}
      <Band
        {band}
        {scopeTitle}
        isPart={hasNestedFolders}
        hideHeading={singleAnonymous}
        hideTotal={singleAnonymous || singleCollection}
        note={band.kind === 'collection' ? collectionNote : null}
        kicker={band.kind === 'collection' ? t(collection?.kind === 'smart' ? 'collections.smart' : 'collections.manual') : undefined}
      >
        {#each band.items as item (item.node.id)}
          {#if item.kind === 'card'}
            <Card
              node={item.node}
              num={item.num}
              open={editorSession.activeId === item.node.id}
              focusable={stop === item.node.id}
              editing={editingId === item.node.id}
              revealed={revealed === item.node.id}
              sortable={canReorder}
              menu={menuFor === item.node.id ? menuItems(item.node) : null}
              onkey={(e) => onKey(e, item.node)}
              onopen={() => void openScene(item.node.id)}
              onfocus={() => (board.focusId = item.node.id)}
              onedit={() => (editingId = item.node.id)}
              onsave={(text) => void saveSynopsis(item.node.id, text)}
              oncancel={() => {
                editingId = null;
                void focusCard(item.node.id);
              }}
              onmenu={(open, reason) => {
                menuFor = open ? item.node.id : null;
                if (!open && reason !== 'scroll') void focusCard(item.node.id);
              }}
            />
          {:else}
            <FolderCard
              node={item.node}
              focusable={stop === item.node.id}
              onkey={(e) => onKey(e, item.node)}
              onopen={() => board.open({ kind: 'folder', id: item.node.id })}
              onfocus={() => (board.focusId = item.node.id)}
            />
          {/if}
        {/each}
        {#if band.folderId && !band.items.length}
          {#if singleAnonymous}
            <p class="empty in-band empty-folder">{t('board.emptyFolder')}</p>
          {/if}
          <div class="new-slot" role="listitem" data-sortable-id={band.folderId} data-sortable-inside data-no-drag>
            <button class="new" data-testid="card-new" data-folder-id={band.folderId} onclick={() => void newScene(band)}>
              <Icon name="plus" size={13} />{t('board.newScene')}
            </button>
          </div>
        {/if}
        {#snippet foot()}
          {#if band.folderId && band.items.length}
            <button class="new-link" data-testid="card-new" data-folder-id={band.folderId} onclick={() => void newScene(band)}>
              <Icon name="plus" size={11} />{t('board.newScene')}
            </button>
          {:else if band.kind === 'collection' && !band.items.length}
            <div class="empty-smart">
              <p class="empty in-band">{t(collection?.kind === 'smart' ? 'board.emptySmart' : 'board.empty')}</p>
              {#if collection?.kind === 'smart'}
                <button class="empty-action" data-testid="board-edit-search" onclick={() => collections.openEditor(collection)}>
                  <Icon name="research" size={13} />{t('collections.editSearch')}
                </button>
              {/if}
            </div>
          {/if}
        {/snippet}
      </Band>
    {:else}
      <p class="empty">{t('board.empty')}</p>
    {/each}
    </div>
  </div>
</section>

<style>
  .board {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    container-type: inline-size;
    container-name: board;
    padding: var(--room-top) 0 48px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .board-in {
    padding: 0 var(--room-x-end) 0 var(--room-x);
  }
  .bands {
    position: relative;
  }
  .new-slot {
    display: flex;
    align-self: start;
  }
  .new {
    flex: 1;
    height: 64px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    border: 1px dashed var(--line);
    border-radius: var(--radius-card);
    font-size: 13px;
    color: var(--ink-2);
    transition:
      color 0.2s,
      border-color 0.2s,
      background-color 0.2s;
  }
  .new:hover {
    color: var(--ink);
    border-color: var(--ink-3);
    background: color-mix(in oklch, var(--bg-raise) 48%, transparent);
  }
  .new:focus-visible {
    color: var(--ink);
    border-color: var(--ink-3);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .new-link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 14px 0 0 -6px;
    padding: 3px 6px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--ink-3);
    transition: color 0.2s;
  }
  .new-link:hover,
  .new-link:focus-visible {
    color: var(--ink-2);
  }
  .new-link:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .empty {
    margin: 24px 4px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 17px;
    color: var(--ink-3);
  }
  .empty.in-band {
    margin: 2px 0 0;
  }
  .empty-folder {
    grid-column: 1 / -1;
    margin: 0 0 -8px;
  }
  .empty-smart {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
  }
  .empty-action {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 13px 5px 11px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
    transition:
      color 0.18s,
      border-color 0.18s,
      background-color 0.18s;
  }
  .empty-action:hover {
    color: var(--ink);
    border-color: var(--ink-3);
    background: color-mix(in oklch, var(--bg-raise) 65%, transparent);
  }
  .empty-action:focus-visible {
    color: var(--ink);
    border-color: var(--ink-3);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .bands :global(.sortable-indicator) {
    background: var(--akari);
    border-radius: 2px;
    box-shadow: 0 0 8px color-mix(in oklch, var(--akari) 45%, transparent);
    z-index: 5;
  }
  .bands :global(.sortable-indicator[data-pos='inside']) {
    background: color-mix(in oklch, var(--akari) 10%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--akari) 60%, transparent);
    border-radius: 3px;
  }
  :global(.sortable-ghost.card) {
    opacity: 0.94;
    transform-origin: top left;
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    box-shadow: 0 22px 40px -20px var(--shadow);
  }
  @container board (max-width: 820px) {
    .board-in {
      padding-inline: 24px;
    }
  }
  @media (max-width: 900px) {
    .board {
      padding: var(--room-top) 0 40px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .new,
    .new-link,
    .empty-action {
      transition: none;
    }
  }
</style>
