<script lang="ts">
  import { t } from '../../../i18n';
  import { mobile } from '../../../mobile/hooks.svelte';
  import { boards } from '../../../stores/boards.svelte';
  import { formatNumber } from '../../../stores/stats.svelte';
  import Icon from '../../ui/Icon.svelte';
  import Select from '../../ui/Select.svelte';

  interface Props {
    mode: 'canvas' | 'list';
    showKin: boolean;
    trayOpen: boolean;
    moreMenuOpen: boolean;
    unpinnedCount: number;
    zoom: number;
    onSelectBoard: (id: string) => void;
    onOpenCreateBoard: () => void;
    onOpenRenameBoard: () => void;
    onToggleKin: () => void;
    onOpenAddNote: () => void;
    onOpenAddGroup: () => void;
    onToggleTray: () => void;
    onStepZoom: (delta: number) => void;
    onFitBoard: () => void;
    onSetMode: (mode: 'canvas' | 'list') => void;
    onToggleMoreMenu: () => void;
    onCloseMoreMenu: () => void;
    onDeleteBoard: () => void;
    onReloadBoard: () => void;
  }

  let {
    mode,
    showKin,
    trayOpen,
    moreMenuOpen,
    unpinnedCount,
    zoom,
    onSelectBoard,
    onOpenCreateBoard,
    onOpenRenameBoard,
    onToggleKin,
    onOpenAddNote,
    onOpenAddGroup,
    onToggleTray,
    onStepZoom,
    onFitBoard,
    onSetMode,
    onToggleMoreMenu,
    onCloseMoreMenu,
    onDeleteBoard,
    onReloadBoard,
  }: Props = $props();
</script>

<div class="pb-bar" role="toolbar" aria-label={t('pinboard.title')}>
  <div class="pb-bar-left">
    {#if boards.list.length > 0}
      <div class="select-wrap" title={boards.current?.info.name ?? ''}>
        <Select
          class="board-select"
          testid="pb-board-select"
          label={t('pinboard.boardPicker')}
          width="auto"
          value={boards.current?.info.id ?? ''}
          options={boards.list.map((b) => ({ value: b.id, label: b.name }))}
          onchange={onSelectBoard}
        />
      </div>
    {/if}

    {#if !mobile.isPhone}
      <button type="button" class="tool-btn" data-testid="pb-new-board" onclick={onOpenCreateBoard}>
        <Icon name="plus" size={13} />
        <span>{t('pinboard.newBoard')}</span>
      </button>
    {/if}

    {#if boards.current}
      {#if !mobile.isPhone}
        <button type="button" class="tool-btn" data-testid="pb-rename-board" onclick={onOpenRenameBoard}>
          <span>{t('pinboard.renameBoard')}</span>
        </button>
      {/if}
      <button
        type="button"
        class="tool-btn kin-toggle"
        data-testid="pb-kin-toggle"
        aria-pressed={showKin}
        aria-label={t('pinboard.kinOverlay')}
        title={t('pinboard.kinOverlayHint')}
        onclick={onToggleKin}
      >
        <span class="swatch-kin" aria-hidden="true"></span>
        <span>{mobile.isPhone ? t('pinboard.kind.kin') : t('pinboard.kinOverlay')}</span>
      </button>
    {/if}
  </div>

  <div class="pb-bar-right">
    {#if boards.current && !mobile.isPhone}
      <button type="button" class="tool-btn" data-testid="pb-add-note" onclick={onOpenAddNote}>
        <Icon name="note" size={13} />
        <span>{t('pinboard.addNote')}</span>
      </button>
      <button type="button" class="tool-btn" data-testid="pb-add-group" onclick={onOpenAddGroup}>
        <Icon name="folder" size={13} />
        <span>{t('pinboard.addGroup')}</span>
      </button>
      <button
        type="button"
        class="tool-btn"
        data-testid="pb-unpinned-toggle"
        aria-expanded={trayOpen}
        onclick={onToggleTray}
      >
        <Icon name="codex" size={13} />
        <span>{t('pinboard.unpinnedCount', { n: formatNumber(unpinnedCount) })}</span>
      </button>
    {/if}

    {#if boards.current && mode === 'canvas' && !mobile.isPhone}
      <div class="zoom-group" role="group" aria-label={t('familyTree.zoomGroup')}>
        <button
          type="button"
          class="icon-btn"
          aria-label={t('familyTree.zoomOut')}
          onclick={() => onStepZoom(-0.14)}
        >−</button>
        <button
          type="button"
          class="zoom-readout"
          title={t('familyTree.fitCluster')}
          onclick={onFitBoard}
        >
          {Math.round(zoom * 100)}%
        </button>
        <button
          type="button"
          class="icon-btn"
          aria-label={t('familyTree.zoomIn')}
          onclick={() => onStepZoom(0.14)}
        >+</button>
      </div>
    {/if}

    {#if boards.current}
      <div class="seg" role="group" aria-label={t('pinboard.title')}>
        <button
          type="button"
          class="seg-btn"
          data-testid="pb-mode-canvas"
          aria-pressed={mode === 'canvas'}
          aria-label={t('pinboard.viewCanvas')}
          title={t('pinboard.viewCanvas')}
          onclick={() => onSetMode('canvas')}
        >
          <Icon name="grid" size={14} />
        </button>
        <button
          type="button"
          class="seg-btn"
          data-testid="pb-mode-list"
          aria-pressed={mode === 'list'}
          aria-label={t('pinboard.viewList')}
          title={t('pinboard.viewList')}
          onclick={() => onSetMode('list')}
        >
          <Icon name="list" size={14} />
        </button>
      </div>
    {/if}

    {#if mobile.isPhone}
      <div class="more-wrap">
        <button
          type="button"
          class="icon-btn more-btn"
          data-testid="pb-more-menu-btn"
          aria-label={t('pinboard.moreActions')}
          aria-expanded={moreMenuOpen}
          aria-haspopup="menu"
          onclick={onToggleMoreMenu}
        >
          <Icon name="more" size={16} />
        </button>
        {#if moreMenuOpen}
          <div class="more-menu" role="menu" data-testid="pb-more-menu">
            {#if boards.current}
              <button
                type="button"
                role="menuitem"
                class="more-item"
                data-testid="pb-unpinned-toggle"
                onclick={() => {
                  onCloseMoreMenu();
                  onToggleTray();
                }}
              >
                <Icon name="codex" size={14} />
                <span>{t('pinboard.unpinnedCount', { n: formatNumber(unpinnedCount) })}</span>
              </button>
              <button
                type="button"
                role="menuitem"
                class="more-item"
                data-testid="pb-add-note"
                onclick={() => {
                  onCloseMoreMenu();
                  onOpenAddNote();
                }}
              >
                <Icon name="note" size={14} />
                <span>{t('pinboard.addNote')}</span>
              </button>
              <button
                type="button"
                role="menuitem"
                class="more-item"
                data-testid="pb-add-group"
                onclick={() => {
                  onCloseMoreMenu();
                  onOpenAddGroup();
                }}
              >
                <Icon name="folder" size={14} />
                <span>{t('pinboard.addGroup')}</span>
              </button>
              <div class="more-sep" role="separator"></div>
            {/if}
            <button
              type="button"
              role="menuitem"
              class="more-item"
              data-testid="pb-new-board"
              onclick={() => {
                onCloseMoreMenu();
                onOpenCreateBoard();
              }}
            >
              <Icon name="plus" size={14} />
              <span>{t('pinboard.newBoard')}</span>
            </button>
            {#if boards.current}
              <button
                type="button"
                role="menuitem"
                class="more-item"
                data-testid="pb-rename-board"
                onclick={() => {
                  onCloseMoreMenu();
                  onOpenRenameBoard();
                }}
              >
                <span>{t('pinboard.renameBoard')}</span>
              </button>
              <button
                type="button"
                role="menuitem"
                class="more-item danger"
                data-testid="pb-delete-board"
                onclick={onDeleteBoard}
              >
                <Icon name="trash" size={14} />
                <span>{t('pinboard.deleteBoard')}</span>
              </button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

{#if boards.conflict || boards.current?.info.has_conflict}
  <div class="conflict-strip" role="alert" data-testid="pb-conflict-banner">
    <span>
      {boards.conflict ? t('pinboard.conflictBanner') : t('pinboard.conflictCopyNote')}
    </span>
    {#if boards.current}
      <button type="button" class="quiet-btn sm" data-testid="pb-reload-board" onclick={onReloadBoard}>
        {t('pinboard.reloadBoard')}
      </button>
    {/if}
  </div>
{/if}

<style>
  .pb-bar {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 10px 14px;
    flex-wrap: wrap;
    padding: 8px var(--room-x-end) 8px var(--room-x);
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg);
    flex-shrink: 0;
  }
  .pb-bar-right:empty {
    display: none;
  }
  .pb-bar-left,
  .pb-bar-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    min-width: 0;
  }
  .select-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-width: 0;
  }
  .select-wrap :global(.board-select) {
    height: 30px;
    padding: 0 10px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    font-size: 12.5px;
    font-weight: 500;
    max-width: 190px;
  }
  .select-wrap :global(.board-select:hover) {
    border-color: var(--ink-3);
  }
  .swatch-kin {
    width: 14px;
    height: 0;
    border-top: 2px dashed var(--kaki);
  }
  .tool-btn {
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
  .tool-btn:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .tool-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .tool-btn[aria-expanded='true'] {
    border-color: var(--ink-3);
    color: var(--ink);
    background: var(--bg-hover);
  }
  .kin-toggle[aria-pressed='true'] {
    border-color: color-mix(in oklch, var(--kaki) 65%, var(--line));
    color: var(--ink);
    background: var(--bg-hover);
  }
  .more-wrap {
    position: relative;
  }
  .more-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
  }
  .more-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    min-width: 204px;
    padding: 4px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    box-shadow: 0 12px 32px color-mix(in oklch, var(--shadow) 38%, transparent);
    display: flex;
    flex-direction: column;
    gap: 2px;
    z-index: 30;
  }
  .more-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 44px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink);
    font-size: 13.5px;
    text-align: left;
    cursor: pointer;
  }
  .more-item:hover {
    background: var(--bg-hover);
  }
  .more-item.danger {
    color: var(--kuchiba);
  }
  .more-sep {
    height: 1px;
    background: var(--line-soft);
    margin: 4px 6px;
  }
  .zoom-group {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    overflow: hidden;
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
    border-radius: var(--radius-btn);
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
    border-radius: var(--radius-sm);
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
  .conflict-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 24px;
    border-bottom: 1px solid var(--line-soft);
    background: color-mix(in oklch, var(--kuchiba) 12%, var(--bg));
    color: var(--ink);
    font-size: 12.5px;
  }
</style>
