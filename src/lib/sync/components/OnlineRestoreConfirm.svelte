<script lang="ts">
  import { t } from '../../i18n';
  import type { SyncOnlineHistoryCompare } from '../../ipc/types/SyncOnlineHistoryCompare';
  import type { SyncOnlineRestoreMode } from '../../ipc/types/SyncOnlineRestoreMode';
  import { ts } from '../i18n';

  let {
    mode,
    cmp,
    displayTitle,
    restoring,
    confirmBtn = $bindable(),
    oncancel,
    onconfirm,
  }: {
    mode: SyncOnlineRestoreMode;
    cmp: SyncOnlineHistoryCompare;
    displayTitle: string;
    restoring: boolean;
    confirmBtn?: HTMLButtonElement;
    oncancel: () => void;
    onconfirm: (mode: SyncOnlineRestoreMode, allowWithout: boolean) => void;
  } = $props();

  const uid = $props.id();

  function onAskKey(e: KeyboardEvent): void {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    oncancel();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Esc cancels restore confirmation) -->
<div class="asking" role="group" aria-labelledby="{uid}-ask" data-testid="online-restore-confirm-box" onkeydown={onAskKey}>
  <p class="ask" id="{uid}-ask">
    {#if mode === 'replace_scene' && !cmp.local_history_on}
      {ts('sync.onlineHistory.replaceNoHistoryAsk', { title: displayTitle })}
    {:else if mode === 'replace_scene'}
      {ts('sync.onlineHistory.replaceAsk', { title: displayTitle })}
    {:else}
      {ts('sync.onlineHistory.saveAsNewAsk', { title: displayTitle })}
    {/if}
  </p>
  {#if cmp.missing_rough_refs > 0}
    <p class="warn" data-testid="online-history-roughs-warn">
      {cmp.missing_rough_refs === 1
        ? ts('sync.onlineHistory.missingRoughsWarnOne')
        : ts('sync.onlineHistory.missingRoughsWarn', { n: cmp.missing_rough_refs })}
    </p>
  {/if}
  <div class="ask-acts">
    <button type="button" class="act" disabled={restoring} onclick={oncancel}>
      {t('history.restoreCancel')}
    </button>
    {#if mode === 'replace_scene' && !cmp.local_history_on}
      <button
        type="button"
        class="act primary"
        data-testid="online-restore-confirm-new"
        bind:this={confirmBtn}
        disabled={restoring}
        onclick={() => onconfirm('save_as_new_scene', false)}
      >
        {ts('sync.onlineHistory.saveAsNewScene')}
      </button>
      <button
        type="button"
        class="act"
        data-testid="online-restore-confirm"
        disabled={restoring}
        onclick={() => onconfirm('replace_scene', true)}
      >
        {ts('sync.onlineHistory.replaceAnyway')}
      </button>
    {:else}
      <button
        type="button"
        class="act primary"
        data-testid="online-restore-confirm"
        bind:this={confirmBtn}
        disabled={restoring}
        onclick={() => onconfirm(mode, false)}
      >
        {mode === 'replace_scene' ? ts('sync.onlineHistory.restoreVersion') : ts('sync.onlineHistory.saveAsNewScene')}
      </button>
    {/if}
  </div>
</div>

<style>
  .asking {
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-drawer);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ask,
  .warn {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .warn {
    color: var(--ink);
  }
  .ask-acts {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .act {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    font-size: 13px;
    cursor: pointer;
  }
  .act:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .act.primary {
    border-color: var(--akari);
    color: var(--akari);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .act {
    min-height: 44px;
  }
</style>
