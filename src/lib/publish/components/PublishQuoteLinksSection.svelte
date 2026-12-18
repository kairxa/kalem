<script lang="ts">
  import { tick } from 'svelte';
  import { ui } from '../../stores/ui.svelte';
  import { publishErrorText, tp } from '../i18n';
  import { publishQuoteLinks } from '../quoteLinks.svelte';
  import { publishStore } from '../store.svelte';

  let open = $state(false);
  let copiedId = $state<string | null>(null);
  let summaryEl = $state<HTMLElement | null>(null);

  const items = $derived(publishQuoteLinks.items);
  const loading = $derived(publishQuoteLinks.loading);
  const err = $derived(publishQuoteLinks.error);
  const revokingId = $derived(publishQuoteLinks.revokingId);

  $effect(() => {
    if (
      open &&
      !publishQuoteLinks.loaded &&
      !publishQuoteLinks.loading &&
      !publishQuoteLinks.error &&
      publishStore.signedIn &&
      publishStore.isLinked
    ) {
      void publishQuoteLinks.load(true);
    }
  });

  function onToggle(e: Event): void {
    const el = e.currentTarget as HTMLDetailsElement;
    open = el.open;
    if (open && !publishQuoteLinks.loaded && !publishQuoteLinks.loading) {
      void publishQuoteLinks.load(publishStore.signedIn && publishStore.isLinked);
    }
  }

  async function copyUrl(quoteId: string, url: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(url);
      copiedId = quoteId;
      ui.toast(tp('publish.quoteLinks.copiedToast'), 'info');
      setTimeout(() => {
        if (copiedId === quoteId) copiedId = null;
      }, 2000);
    } catch (e) {
      ui.report(e);
    }
  }

  async function revoke(quoteId: string): Promise<void> {
    const out = await publishQuoteLinks.remove(quoteId);
    if (out.kind === 'deleted') {
      ui.toast(tp('publish.quoteLinks.revokedToast'), 'info');
      void tick().then(() => summaryEl?.focus());
    }
  }
</script>

<details class="ql-sec" {open} ontoggle={onToggle} data-testid="publish-quote-links-section">
  <summary bind:this={summaryEl} class="ql-summary" data-testid="publish-quote-links-toggle">
    <span class="ql-title">{tp('publish.quoteLinks.heading')}</span>
    {#if publishQuoteLinks.loaded}
      <span class="ql-count">{items.length}</span>
    {/if}
  </summary>

  <div class="ql-body">
    <div class="ql-bar">
      <p class="ql-hint">{tp('publish.quoteLinks.hint')}</p>
      <button
        type="button"
        class="ql-refresh"
        disabled={loading}
        data-testid="publish-quote-links-refresh"
        onclick={() => void publishQuoteLinks.load(publishStore.signedIn && publishStore.isLinked)}
      >
        {tp('publish.refresh')}
      </button>
    </div>

    {#if err}
      <p class="ql-err" role="alert" data-testid="publish-quote-links-error">
        {publishErrorText(err.code, err.message, err.chapter_titles)}
      </p>
    {/if}

    {#if loading && !publishQuoteLinks.loaded}
      <p class="ql-empty">{tp('publish.quoteLinks.loading')}</p>
    {:else if publishQuoteLinks.loaded && items.length === 0 && !err}
      <p class="ql-empty" data-testid="publish-quote-links-empty">{tp('publish.quoteLinks.empty')}</p>
    {:else if items.length > 0}
      <ul class="ql-list" data-testid="publish-quote-links-list">
        {#each items as item (item.quote_id)}
          <li class="ql-item" data-testid="publish-quote-link-row-{item.quote_id}">
            <p class="ql-quote">“{item.quote_text}”</p>
            <div class="ql-meta">
              <span class="ql-theme">{item.theme_id}</span>
              <div class="ql-actions">
                <button
                  type="button"
                  class="ql-btn"
                  data-testid="publish-quote-link-copy-{item.quote_id}"
                  onclick={() => void copyUrl(item.quote_id, item.url)}
                >
                  {copiedId === item.quote_id ? tp('publish.copied') : tp('publish.copyLink')}
                </button>
                <button
                  type="button"
                  class="ql-btn"
                  data-testid="publish-quote-link-open-{item.quote_id}"
                  onclick={() => void publishStore.openLiveUrl(item.url)}
                >
                  {tp('publish.viewSite')}
                </button>
                <button
                  type="button"
                  class="ql-btn danger"
                  disabled={revokingId !== null}
                  data-testid="publish-quote-link-revoke-{item.quote_id}"
                  onclick={() => void revoke(item.quote_id)}
                >
                  {tp('publish.quoteLinks.revoke')}
                </button>
              </div>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</details>

<style>
  .ql-sec {
    margin-top: 8px;
    border-top: 1px solid var(--line-soft);
    padding-top: 10px;
  }
  .ql-summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    cursor: pointer;
    font-size: 12.5px;
    font-weight: 500;
    color: var(--ink-2);
    list-style: none;
    padding: 4px 2px;
  }
  .ql-summary::-webkit-details-marker {
    display: none;
  }
  .ql-summary:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .ql-count {
    font-family: ui-monospace, monospace;
    font-size: 11px;
    color: var(--ink-3);
    padding: 1px 6px;
    border-radius: 999px;
    border: 1px solid var(--line-soft);
  }
  .ql-body {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 8px;
  }
  .ql-bar {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }
  .ql-hint {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--ink-3);
  }
  .ql-refresh {
    flex: none;
    padding: 3px 8px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 11.5px;
    cursor: pointer;
  }
  .ql-refresh:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .ql-err {
    margin: 0;
    font-size: 12px;
    color: var(--shu);
  }
  .ql-empty {
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .ql-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ql-item {
    padding: 9px 10px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ql-quote {
    margin: 0;
    font-family: var(--serif);
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink);
    display: -webkit-box;
    line-clamp: 3;
    -webkit-line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .ql-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    flex-wrap: wrap;
  }
  .ql-theme {
    font-family: ui-monospace, monospace;
    font-size: 10.5px;
    color: var(--ink-3);
  }
  .ql-actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .ql-btn {
    padding: 3px 7px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 11px;
    cursor: pointer;
  }
  .ql-btn:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .ql-btn.danger {
    color: var(--shu);
    border-color: color-mix(in srgb, var(--shu) 35%, var(--line));
  }
  .ql-btn.danger:hover:not(:disabled) {
    background: color-mix(in srgb, var(--shu) 10%, transparent);
  }
</style>
