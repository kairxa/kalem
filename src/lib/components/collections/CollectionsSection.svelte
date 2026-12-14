<script lang="ts">
  import { tick } from 'svelte';
  import { focusSelect } from '../../actions/focusSelect';
  import { longPress } from '../../actions/longPress';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import type { Collection } from '../../ipc';
  import { board, isBoardView } from '../../stores/board.svelte';
  import { collections } from '../../stores/collections.svelte';
  import { ui } from '../../stores/ui.svelte';
  import RowMenu, { type MenuItem } from '../binder/RowMenu.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconTile from '../ui/IconTile.svelte';
  import { colorGroup } from './collectionMenu';

  const uid = $props.id();
  let listEl: HTMLUListElement;
  let menuFor = $state<string | null>(null);

  const shownId = $derived(isBoardView(ui.view) && board.current?.kind === 'collection' ? board.current.id : null);

  async function focusRow(id: string) {
    await tick();
    listEl?.querySelector<HTMLElement>(`[data-testid="collection-row"][data-collection-id="${CSS.escape(id)}"]`)?.focus();
  }

  async function newManual() {
    const id = await collections.create('manual');
    if (id) collections.renamingId = id;
  }

  function items(c: Collection): MenuItem[] {
    const list: MenuItem[] = [{ id: 'rename', label: t('collections.rename'), run: () => (collections.renamingId = c.id) }];
    if (c.kind === 'smart') list.push({ id: 'edit', label: t('collections.editSearch'), run: () => collections.openEditor(c) });
    list.push(colorGroup(c.id, c.color), {
        id: 'delete',
        label: t('collections.delete'),
        confirm: t('collections.deleteConfirm', { name: c.name }),
        run: () => void collections.remove(c.id),
        danger: true,
      });
    return list;
  }

  function onRenameKey(e: KeyboardEvent, id: string) {
    if (isImeKey(e)) return;
    const input = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter') {
      e.preventDefault();
      collections.renamingId = null;
      void collections.rename(id, input.value).then(() => focusRow(id));
    } else if (e.key === 'Escape') {
      e.preventDefault();
      collections.renamingId = null;
      void focusRow(id);
    }
    e.stopPropagation();
  }

  function onRowKey(e: KeyboardEvent, c: Collection) {
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      e.preventDefault();
      menuFor = c.id;
    } else if (e.key === 'F2') {
      e.preventDefault();
      collections.renamingId = c.id;
    }
  }
</script>

<section class="colls" id="contents-collections" data-testid="binder-collections" aria-labelledby="{uid}-h">
  <div class="sec">
    <span id="{uid}-h" data-section-head="collections" tabindex="-1">{t('collections.title')}</span>
    <span class="tools">
      <button title={t('collections.new')} aria-label={t('collections.new')} data-testid="collection-new" onclick={newManual}>
        <Icon name="collection" size={13} /><Icon name="plus" size={9} class="plus" />
      </button>
      <button title={t('collections.newSmart')} aria-label={t('collections.newSmart')} data-testid="collection-new-smart" onclick={() => collections.openEditor()}>
        <Icon name="research" size={13} /><Icon name="plus" size={9} class="plus" />
      </button>
    </span>
  </div>
  <ul class="list" bind:this={listEl}>
    {#each collections.list as c (c.id)}
      <li class="item" class:is-selected={shownId === c.id}>
        {#if collections.renamingId === c.id}
          <span class="row">
            <IconTile icon={c.kind === 'smart' ? 'research' : 'collection'} tint={c.color} />
            <input
              class="rename"
              data-testid="collection-rename-input"
              aria-label={t('collections.renameLabel')}
              value={c.name}
              use:focusSelect
              onkeydown={(e) => onRenameKey(e, c.id)}
              onblur={(e) => {
                if (collections.renamingId !== c.id) return;
                collections.renamingId = null;
                void collections.rename(c.id, e.currentTarget.value);
              }}
            />
          </span>
        {:else}
          <button
            class="row"
            data-testid="collection-row"
            data-collection-id={c.id}
            data-kind={c.kind}
            aria-current={shownId === c.id ? 'true' : undefined}
            title={c.kind === 'smart' ? t('collections.smart') : t('collections.manual')}
            onclick={() => {
              ui.closeNarrowContents();
              board.open({ kind: 'collection', id: c.id });
            }}
            onkeydown={(e) => onRowKey(e, c)}
            oncontextmenu={(e) => {
              e.preventDefault();
              menuFor = c.id;
            }}
            use:longPress={{ enabled: collections.renamingId !== c.id, onPress: () => (menuFor = c.id) }}
          >
            <IconTile icon={c.kind === 'smart' ? 'research' : 'collection'} tint={c.color} />
            <span class="lbl">{c.name}</span>
          </button>
          <button
            class="more"
            class:shown={menuFor === c.id}
            tabindex="-1"
            data-testid="collection-menu"
            aria-label={t('collections.actions', { name: c.name })}
            aria-haspopup="menu"
            aria-expanded={menuFor === c.id}
            onclick={() => (menuFor = menuFor === c.id ? null : c.id)}
          >
            <Icon name="more" size={14} />
          </button>
          {#if menuFor === c.id}
            <RowMenu
              label={t('collections.actions', { name: c.name })}
              testid="collection-menu-list"
              items={items(c)}
              onclose={(reason) => {
                menuFor = null;
                if (reason !== 'scroll') void focusRow(c.id);
              }}
            />
          {/if}
        {/if}
      </li>
    {:else}
      <li class="empty">{t('collections.empty')}</li>
    {/each}
  </ul>
</section>

<style>
  .colls {
    margin-top: 10px;
  }
  .sec {
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
    padding: 11px 8px 4px;
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .tools {
    display: flex;
    gap: 2px;
  }
  .tools button {
    position: relative;
    width: 26px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .tools button:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .tools button:focus-visible {
    background: var(--bg-raise);
    color: var(--ink);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .tools :global(.plus) {
    position: absolute;
    right: 2px;
    bottom: 2px;
    stroke-width: 2;
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    position: relative;
  }
  .row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 26px;
    padding: 0 30px 0 8px;
    border-radius: var(--radius-btn);
    color: var(--ink-2);
    font-size: 14px;
    white-space: nowrap;
    text-align: left;
    cursor: default;
  }
  button.row:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  button.row:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .is-selected .row {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .is-selected .row::before {
    content: '';
    position: absolute;
    left: -12px;
    top: 7px;
    bottom: 7px;
    width: 2px;
    background: var(--akari);
    border-radius: 2px;
  }
  .lbl {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rename {
    flex: 1;
    min-width: 0;
    height: 22px;
    padding: 0 6px;
    margin-left: -6px;
    background: var(--bg);
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    border-radius: 4px;
    outline: none;
    font-size: 14px;
  }
  .more {
    position: absolute;
    right: 4px;
    top: 3px;
    width: 22px;
    height: 20px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
  }
  .item:hover .more,
  .item:focus-within .more,
  .more.shown,
  .more:focus-visible {
    opacity: 1;
  }
  .more:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .more:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  @media (prefers-reduced-motion: reduce) {
    .tools button {
      transition: none;
    }
  }
  .empty {
    margin: 4px 8px;
    font-size: 13px;
    color: var(--ink-3);
  }
</style>
