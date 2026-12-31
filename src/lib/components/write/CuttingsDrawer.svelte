<script lang="ts">
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { binder } from '../../stores/binder.svelte';
  import { chapterFlow } from '../../stores/chapterFlow.svelte';
  import { cuttings } from '../../stores/cuttings.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { describeSceneOpsError } from '../../writing/sceneOpsErrors';
  import Icon from '../ui/Icon.svelte';

  let { overlay = false }: { overlay?: boolean } = $props();

  let editingId = $state<string | null>(null);
  let editTitle = $state('');

  const activeNode = $derived(editorSession.activeId ? binder.find(editorSession.activeId)?.node ?? null : null);
  const canInsert = $derived(
    Boolean(
      !chapterFlow.open &&
        editorSession.activeId &&
        activeNode?.kind === 'doc' &&
        (!activeNode.doc_type || activeNode.doc_type === 'prose'),
    ),
  );
  const hasFilterOrSearch = $derived(
    cuttings.listing.items.length > 0 && (cuttings.search.trim().length > 0 || cuttings.filter === 'scene'),
  );
  const quotaIsCount = $derived(cuttings.listing.items.length >= 500);

  function focusSelect(node: HTMLInputElement) {
    node.focus();
    node.select();
  }

  function startRename(id: string, current: string) {
    editingId = id;
    editTitle = current;
  }

  async function commitRename(id: string) {
    if (editingId !== id) return;
    const next = editTitle.trim();
    editingId = null;
    if (!next) return;
    await cuttings.renameCutting(id, next);
  }

  async function copyBody(id: string) {
    try {
      const detail = await ipc.cuttingRead(id);
      await navigator.clipboard.writeText(detail.body);
      ui.toast(t('cuttings.copiedClipboard'));
    } catch (e) {
      ui.toast(describeSceneOpsError(e), 'error');
    }
  }
</script>

<aside
  class="drawer"
  class:mobile-sheet={overlay || mobile.isCompact}
  class:floating-sheet={(overlay || mobile.isCompact) && !mobile.isPhone}
  class:desktop-overlay={overlay && !mobile.isCompact}
  aria-label={t('cuttings.title')}
  data-testid="cuttings-drawer"
>
  <header class="head">
    <div class="title-row">
      <Icon name="scissors" size={15} />
      <h2>{t('cuttings.title')}</h2>
    </div>
    <button
      type="button"
      class="icon-btn"
      aria-label={t('common.close')}
      data-testid="cuttings-close"
      onclick={() => cuttings.close()}
    >
      <Icon name="close" size={15} />
    </button>
  </header>

  <div class="controls">
    <div class="tabs" role="tablist">
      <button
        type="button"
        role="tab"
        aria-selected={cuttings.filter === 'scene'}
        class:active={cuttings.filter === 'scene'}
        data-testid="cuttings-tab-scene"
        onclick={() => (cuttings.filter = 'scene')}
      >
        {t('cuttings.thisScene')}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={cuttings.filter === 'all'}
        class:active={cuttings.filter === 'all'}
        data-testid="cuttings-tab-all"
        onclick={() => (cuttings.filter = 'all')}
      >
        {t('cuttings.all')}
      </button>
    </div>
    <input
      type="search"
      class="search"
      placeholder={t('cuttings.searchPlaceholder')}
      aria-label={t('cuttings.searchPlaceholder')}
      bind:value={cuttings.search}
      data-testid="cuttings-search"
    />
  </div>

  {#if cuttings.listing.quota_exceeded}
    <p class="banner" data-testid="cuttings-quota-banner">
      {quotaIsCount ? t('cuttings.quotaReached') : t('cuttings.quotaSizeReached')}
    </p>
  {/if}

  {#if cuttings.listing.scan_truncated}
    <p class="banner" data-testid="cuttings-scan-truncated">{t('cuttings.scanTruncated')}</p>
  {/if}

  {#if cuttings.unreadableCount > 0}
    <p class="banner" data-testid="cuttings-unreadable-banner">
      {cuttings.unreadableCount === 1
        ? t('cuttings.unreadableOne')
        : t('cuttings.unreadableMany', { n: cuttings.unreadableCount })}
    </p>
  {/if}

  <div class="list">
    {#if cuttings.loading && cuttings.listing.items.length === 0}
      <p class="empty">{t('common.loading')}</p>
    {:else if cuttings.filteredItems.length === 0}
      <p class="empty" data-testid="cuttings-empty">
        {hasFilterOrSearch ? t('cuttings.noMatches') : t('cuttings.empty')}
      </p>
    {:else}
      {#each cuttings.filteredItems as item (item.id)}
        <article class="item" data-testid="cutting-item">
          <div class="item-head">
            {#if editingId === item.id}
              <input
                type="text"
                class="rename-input"
                use:focusSelect
                aria-label={t('binder.rename')}
                bind:value={editTitle}
                maxlength="160"
                data-testid="cutting-rename-input"
                onkeydown={(e) => {
                  if (e.isComposing || e.keyCode === 229) return;
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    void commitRename(item.id);
                  } else if (e.key === 'Escape') {
                    e.preventDefault();
                    e.stopPropagation();
                    editingId = null;
                  }
                }}
                onblur={() => void commitRename(item.id)}
              />
            {:else}
              <h3 class="item-title">{item.title}</h3>
            {/if}
            {#if item.kind === 'scrivener_version'}
              <span class="badge">{t('cuttings.scrivenerVersion')}</span>
            {/if}
          </div>
          {#if item.source_title}
            <p class="source">{item.source_title}</p>
          {/if}
          <p class="preview">{item.preview}</p>
          <div class="item-actions">
            <button
              type="button"
              class="act"
              disabled={!canInsert}
              data-testid="cutting-insert"
              onclick={() => void cuttings.insertAtCursor(item.id, undefined, { compact: mobile.isCompact })}
            >
              {t('cuttings.insertAtCursor')}
            </button>
            <button
              type="button"
              class="act"
              data-testid="cutting-copy"
              onclick={() => void copyBody(item.id)}
            >
              {t('cuttings.copyText')}
            </button>
            <button
              type="button"
              class="act"
              data-testid="cutting-rename"
              onclick={() => startRename(item.id, item.title)}
            >
              {t('binder.rename')}
            </button>
            <button
              type="button"
              class="act danger"
              data-testid="cutting-delete"
              onclick={() => void cuttings.deleteCutting(item.id)}
            >
              {t('common.delete')}
            </button>
          </div>
        </article>
      {/each}
    {/if}
  </div>
</aside>

<style>
  .drawer {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: var(--keep-beside-w, 340px);
    max-width: 100%;
    z-index: 26;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .drawer.mobile-sheet {
    position: fixed;
    inset: 0;
    width: 100%;
    z-index: 36;
    border-left: none;
    padding-top: var(--safe-top, 0px);
    padding-bottom: var(--safe-bottom, 0px);
    padding-left: var(--safe-left, 0px);
    padding-right: var(--safe-right, 0px);
  }
  .drawer.desktop-overlay {
    top: var(--titlebar-h, 0px);
  }
  .drawer.floating-sheet {
    left: auto;
    width: min(400px, calc(100vw - 24px));
    border-left: 1px solid var(--line);
    box-shadow: -12px 0 36px -16px var(--shadow);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 14px;
    border-bottom: 1px solid var(--line);
  }
  .title-row {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--ink);
  }
  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }
  .icon-btn {
    min-width: 32px;
    min-height: 32px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: none;
    background: transparent;
    color: var(--ink-2);
    border-radius: 6px;
    cursor: pointer;
  }
  .controls {
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-bottom: 1px solid var(--line);
  }
  .tabs {
    display: flex;
    gap: 4px;
    background: var(--bg-raise);
    padding: 3px;
    border-radius: 8px;
  }
  .tabs button {
    flex: 1;
    min-height: 30px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .tabs button.active {
    background: var(--bg);
    color: var(--ink);
    font-weight: 500;
  }
  .search {
    width: 100%;
    min-height: 32px;
    padding: 4px 10px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 12.5px;
    box-sizing: border-box;
  }
  .banner {
    margin: 8px 12px 0;
    padding: 7px 10px;
    border-radius: 6px;
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 12px;
  }
  .list {
    flex: 1;
    overflow-y: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .empty {
    margin: 24px 8px;
    text-align: center;
    color: var(--ink-2);
    font-size: 13px;
  }
  .item {
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 10px;
    background: var(--bg);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .item-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .item-title {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rename-input {
    width: 100%;
    min-height: 28px;
    padding: 2px 6px;
    border: 1px solid var(--akari);
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
  .badge {
    font-size: 12px;
    padding: 2px 6px;
    border-radius: 999px;
    background: var(--bg-raise);
    color: var(--ink-2);
    white-space: nowrap;
  }
  .source {
    margin: 0;
    font-size: 11.5px;
    color: var(--ink-2);
  }
  .preview {
    margin: 0;
    font-family: var(--prose-font);
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink-2);
    display: -webkit-box;
    line-clamp: 3;
    -webkit-line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .item-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 2px;
  }
  .act {
    min-height: 28px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    font: inherit;
    font-size: 11.5px;
    cursor: pointer;
  }
  .act.danger {
    color: var(--shu);
  }
  .act:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .mobile-sheet .icon-btn {
    min-width: 44px;
    min-height: 44px;
  }
  .mobile-sheet .tabs button,
  .mobile-sheet .act,
  .mobile-sheet .search,
  .mobile-sheet .rename-input {
    min-height: 44px;
  }
</style>
