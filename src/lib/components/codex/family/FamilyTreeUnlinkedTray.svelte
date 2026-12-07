<script lang="ts">
  import { t } from '../../../i18n';
  import type { CodexEntry } from '../../../ipc';
  import { formatNumber } from '../../../stores/stats.svelte';
  import Icon from '../../ui/Icon.svelte';
  import CodexPortrait from '../CodexPortrait.svelte';

  interface Props {
    totalUnlinked: number;
    entries: readonly CodexEntry[];
    query: string;
    onClose: () => void;
    onOpenFolio: (id: string) => void;
    onOpenLinkModal: (fromId: string) => void;
  }

  let { totalUnlinked, entries, query = $bindable(), onClose, onOpenFolio, onOpenLinkModal }: Props = $props();
</script>

<aside class="unlinked-tray" data-testid="ft-unlinked-tray" aria-label={t('familyTree.unlinked')}>
  <div class="tray-head">
    <h3>{t('familyTree.unlinked')} ({formatNumber(totalUnlinked)})</h3>
    <button type="button" class="icon-btn sm" aria-label={t('family.close')} onclick={onClose}>
      <Icon name="close" size={12} />
    </button>
  </div>
  <label class="tray-search">
    <Icon name="search" size={13} />
    <input
      type="search"
      bind:value={query}
      data-testid="ft-unlinked-search"
      placeholder={t('familyTree.searchUnlinked')}
      aria-label={t('familyTree.searchUnlinked')}
    />
  </label>
  <ul class="tray-list">
    {#each entries as entry (entry.id)}
      <li class="tray-item" data-testid="ft-unlinked-item" data-entry-id={entry.id}>
        <button type="button" class="tray-entry" onclick={() => onOpenFolio(entry.id)}>
          <CodexPortrait {entry} size="xs" />
          <span class="tray-title">{entry.title}</span>
        </button>
        <button
          type="button"
          class="quiet-btn xs"
          data-testid="ft-unlinked-link"
          onclick={() => onOpenLinkModal(entry.id)}
        >
          {t('familyTree.linkRelative')}
        </button>
      </li>
    {/each}
  </ul>
</aside>

<style>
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
</style>
