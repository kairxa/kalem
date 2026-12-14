<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '../../i18n';
  import type { BinderNode, Collection } from '../../ipc';
  import { binder } from '../../stores/binder.svelte';
  import { board } from '../../stores/board.svelte';
  import { collections } from '../../stores/collections.svelte';
  import { project } from '../../stores/project.svelte';
  import { tagName } from '../../stores/tags';
  import { locate } from '../../stores/tree';
  import type { BoardView } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import RoomSwitch, { type RoomSwitchOption } from '../ui/RoomSwitch.svelte';
  import { totalText } from './text';

  let {
    view,
    folder,
    collection,
    scenes,
    counts,
    titleId,
    hideEditSearch = false,
    extra,
  }: {
    view: BoardView;
    folder: BinderNode | null;
    collection: Collection | null;
    scenes: number;
    counts: { words: number; chars: number };
    titleId: string;
    hideEditSearch?: boolean;
    extra?: Snippet;
  } = $props();

  const root = $derived(binder.tree?.manuscript.id);
  const parent = $derived(folder && binder.tree ? (locate(binder.tree, folder.id)?.parent ?? null) : null);
  const title = $derived(collection ? collection.name : folder?.id === root ? (project.info?.title ?? folder?.title) : folder?.title);
  const parentName = $derived(parent ? (parent.id === root ? t('binder.manuscript') : parent.title) : null);
  const showEditSearch = $derived(collection?.kind === 'smart' && !hideEditSearch);
  const boardOptions = $derived<RoomSwitchOption[]>([
    {
      id: 'corkboard',
      label: t('view.corkboard'),
      active: view === 'corkboard',
      testid: 'board-switch-corkboard',
      run: () => void board.show('corkboard'),
    },
    {
      id: 'outliner',
      label: t('view.outliner'),
      active: view === 'outliner',
      testid: 'board-switch-outliner',
      run: () => void board.show('outliner'),
    },
  ]);
</script>

<header class="bhead">
  <div class="name">
    <div class="kicker-row">
      <div class="kicker room-kicker" data-testid="board-kicker">
        {#if parent && parentName}
          <button class="up" data-testid="board-up" title={t('board.up', { title: parentName })} onclick={() => board.open({ kind: 'folder', id: parent.id })}>
            <Icon name="chev" size={10} class="back" />{parentName}
          </button>
        {:else}
          <span>{collection ? t('collections.title') : t('binder.manuscript')}</span>
        {/if}
        <span class="dot" aria-hidden="true"></span>
        <span>{t(view === 'corkboard' ? 'view.corkboard' : 'view.outliner')}</span>
      </div>
      <RoomSwitch label={t('board.switch')} testid="room-switch-board" options={boardOptions} />
    </div>
    <h1 class="room-title" id={titleId} data-testid="board-title">{title}</h1>
    {#if collection?.kind === 'smart' && collections.error}
      <p class="err" role="status" data-testid="board-search-error">
        {t(collections.errorKind === 'invalid' ? 'smart.badRegex' : 'board.searchFailed')}
      </p>
    {/if}
  </div>
  <div class="legend">
    <span class="tot" data-testid="board-total">{totalText(scenes, counts)}</span>
    {#if view === 'corkboard' && scenes > 0}
      <ul class="keys" aria-label={t('board.legend')}>
        {#each project.info?.statuses ?? [] as def (def.id)}
          <li><i class="c-{def.color}" aria-hidden="true"></i>{tagName(def, 'status')}</li>
        {/each}
      </ul>
    {/if}
    {#if showEditSearch || extra}
      <div class="extra">
        {#if showEditSearch && collection}
          <button class="edit" data-testid="board-edit-search" onclick={() => collections.openEditor(collection)}>
            <Icon name="research" size={13} />{t('collections.editSearch')}
          </button>
        {/if}
        {@render extra?.()}
      </div>
    {/if}
  </div>
</header>

<style>
  .bhead {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 16px 32px;
    margin-bottom: 34px;
  }
  .name {
    min-width: 0;
  }
  .kicker-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 20px;
    min-height: 22px;
  }
  .dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .up {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: -2px -6px -2px -22px;
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    letter-spacing: inherit;
    text-transform: inherit;
    color: var(--ink-3);
    transition:
      color 0.18s,
      background-color 0.18s;
  }
  .up:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .up:focus-visible {
    color: var(--ink);
    background: var(--bg-raise);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  :global(html:is([data-platform='android'], [data-platform='ios']):is([data-mobile-form='phone'], [data-mobile-form='phone-land'])) .up {
    margin-left: -6px;
  }
  .up :global(.back) {
    transform: rotate(180deg);
  }
  h1 {
    overflow-wrap: anywhere;
  }
  .err {
    margin: 12px 0 0;
    padding-left: 10px;
    border-left: 2px solid var(--shu);
    max-width: 54ch;
    font-size: 13px;
    color: var(--shu);
  }
  .legend {
    display: flex;
    gap: 10px 20px;
    font-size: 12px;
    color: var(--ink-3);
    align-items: center;
    flex-wrap: wrap;
  }
  .tot {
    color: var(--ink-2);
    font-size: 14px;
    font-variant-numeric: tabular-nums;
  }
  .keys {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 18px;
    margin: 0;
    padding: 0 0 0 20px;
    border-left: 1px solid var(--line);
    list-style: none;
  }
  .keys li {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .keys i {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--c);
  }
  .extra {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    padding-left: 18px;
    border-left: 1px solid var(--line);
  }
  .edit {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 4px 12px 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
    transition:
      color 0.18s,
      border-color 0.18s,
      background-color 0.18s;
  }
  .edit:hover {
    color: var(--ink);
    border-color: var(--ink-3);
    background: color-mix(in oklch, var(--bg-raise) 65%, transparent);
  }
  .edit:focus-visible {
    color: var(--ink);
    border-color: var(--ink-3);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  @container (max-width: 780px) {
    .bhead {
      margin-bottom: 24px;
      gap: 12px 20px;
    }
  }
  @container (max-width: 520px) {
    .keys {
      padding-left: 0;
      border-left: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .up,
    .edit {
      transition: none;
    }
  }
</style>
