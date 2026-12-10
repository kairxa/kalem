<script lang="ts">
  import { tp } from '../i18n';
  import { publishStore } from '../store.svelte';

  const clash = $derived(publishStore.clash);
  const offlineConfirm = $derived(publishStore.offlineConfirm);

  async function refreshCompare() {
    publishStore.clash = null;
    await publishStore.refreshAll();
  }

  async function confirmBringOnline() {
    if (!offlineConfirm) return;
    const req = { ...offlineConfirm.pendingInput, confirm_bring_online: true };
    publishStore.offlineConfirm = null;
    await publishStore.runPublish(req);
  }
</script>

{#if offlineConfirm}
  <div class="clash-box" data-testid="publish-offline-confirm">
    <h3>{tp('publish.offline.title')}</h3>
    <p class="desc">{tp('publish.offline.body', { state: offlineConfirm.remoteState })}</p>
    <div class="row">
      <button
        type="button"
        class="btn-primary"
        data-testid="publish-bring-online-btn"
        disabled={publishStore.busy}
        onclick={() => void confirmBringOnline()}
      >
        {tp('publish.offline.confirm')}
      </button>
      <button
        type="button"
        class="btn-secondary"
        onclick={() => (publishStore.offlineConfirm = null)}
      >
        {tp('publish.cancel')}
      </button>
    </div>
  </div>
{:else if clash}
  <div class="clash-box" data-testid="publish-clash-view">
    <h3>{tp('publish.clash.title')}</h3>
    <p class="desc">{tp('publish.clash.body')}</p>
    {#if clash.metadataChanged}
      <p class="meta-note">{tp('publish.clash.metaChanged')}</p>
    {/if}
    {#if clash.chapters.length > 0}
      <p class="chap-head">{tp('publish.clash.chaptersLabel')}</p>
      <ul class="chap-list">
        {#each clash.chapters as ch (ch.node_id)}
          <li>{ch.title}</li>
        {/each}
      </ul>
    {/if}
    <div class="row">
      <button
        type="button"
        class="btn-primary"
        data-testid="publish-clash-refresh"
        disabled={publishStore.busy}
        onclick={() => void refreshCompare()}
      >
        {tp('publish.clash.refreshCompare')}
      </button>
    </div>
  </div>
{/if}

<style>
  .clash-box {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
  }
  h3 {
    margin: 0;
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 500;
    color: var(--ink);
  }
  .desc,
  .meta-note,
  .chap-head {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .chap-list {
    margin: 0;
    padding-left: 18px;
    font-size: 12.5px;
    color: var(--ink);
  }
  .row {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }
  .btn-primary,
  .btn-secondary {
    padding: 5px 12px;
    min-height: 30px;
    border-radius: var(--radius-btn);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .btn-primary {
    border: 1px solid color-mix(in srgb, var(--akari) 55%, transparent);
    background: color-mix(in srgb, var(--akari) 12%, transparent);
    color: var(--ink);
    font-weight: 500;
  }
  .btn-secondary {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
  }
</style>
