<script lang="ts">
  import { tp } from '../i18n';
  import { publishStore } from '../store.svelte';

  let { onopen }: { onopen: () => void } = $props();

  const site = $derived(publishStore.status?.site ?? null);

  function handleOpen() {
    onopen();
    publishStore.openSheet();
  }
</script>

<section class="pub-card" data-testid="publish-compile-card">
  <div class="pub-card-head">
    <span class="eyebrow">{tp('publish.compile.eyebrow')}</span>
    <h3>{tp('publish.compile.heading')}</h3>
  </div>
  <p class="pub-card-body">
    {#if site}
      {tp('publish.compile.bodyLinked', { url: site.live_url })}
    {:else}
      {tp('publish.compile.bodyUnlinked')}
    {/if}
  </p>
  <div class="pub-card-actions">
    <button type="button" class="pub-cta" data-testid="publish-compile-cta" onclick={handleOpen}>
      {site ? tp('publish.compile.ctaLinked') : tp('publish.compile.ctaUnlinked')}
    </button>
  </div>
</section>

<style>
  .pub-card {
    margin-top: 14px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
  }
  .pub-card-head {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-bottom: 6px;
  }
  .eyebrow {
    font-size: 10.5px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  h3 {
    margin: 0;
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 500;
    color: var(--ink);
  }
  .pub-card-body {
    margin: 0 0 10px;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .pub-card-actions {
    display: flex;
    justify-content: flex-end;
  }
  .pub-cta {
    padding: 5px 12px;
    min-height: 28px;
    border-radius: var(--radius-btn);
    border: 1px solid color-mix(in srgb, var(--akari) 55%, transparent);
    background: color-mix(in srgb, var(--akari) 12%, transparent);
    color: var(--ink);
    font: inherit;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
  }
  .pub-cta:hover {
    background: color-mix(in srgb, var(--akari) 20%, transparent);
    border-color: var(--akari);
  }
</style>
