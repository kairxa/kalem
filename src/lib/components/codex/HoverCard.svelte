<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { assets } from '../../stores/assets.svelte';
  import { codex, inkOf } from '../../stores/codex.svelte';
  import { entryKey } from '../../codex/kinds';
  import { formatNumber } from '../../stores/stats.svelte';
  import CodexPortrait from './CodexPortrait.svelte';
  import { openEntry } from './open';

  let { entryId, onclose }: { entryId: string; onclose: () => void } = $props();

  const entry = $derived(codex.find(entryId));
  const found = $derived(codex.mentions[entryId]);
  const appears = $derived(
    !found ? null : found.length === 0 ? t('codex.appearsCount0') : found.length === 1 ? t('codex.appearsCount1') : t('codex.appearsCount', { n: formatNumber(found.length) }),
  );

  onMount(() => {
    void codex.ensureMentions(entryId);
    const onkey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      onclose();
    };
    window.addEventListener('keydown', onkey, true);
    return () => window.removeEventListener('keydown', onkey, true);
  });
</script>

{#if entry}
  <div class="card c-{inkOf(entry)}" role="group" aria-label={t('codex.card', { title: entry.title })} data-testid="codex-hover" data-chrome="popover" data-entry-id={entry.id}>
    {#if entry.portrait && assets.has(entry.portrait)}
      <div class="top">
        <CodexPortrait {entry} size="sm" decorative />
        <div class="top-text">
          <div class="nh">{codex.labelFor(entryKey(entry))}</div>
          <div class="nm">{entry.title}</div>
        </div>
      </div>
    {:else}
      <div class="nh">{codex.labelFor(entryKey(entry))}</div>
      <div class="nm">{entry.title}</div>
    {/if}
    {#if entry.summary}
      <p>{entry.summary}</p>
    {:else}
      <p class="none">{t('codex.noSummary')}</p>
    {/if}
    <div class="foot">
      <span class="appears" data-testid="codex-hover-appears">{appears ?? ''}</span>
      <button
        class="open"
        data-testid="codex-hover-open"
        tabindex="-1"
        onmousedown={(e) => e.preventDefault()}
        onclick={() => {
          onclose();
          void openEntry(entryId);
        }}>{t('codex.openEntry')}</button
      >
    </div>
  </div>
{/if}

<style>
  .card {
    width: 264px;
    padding: 11px 14px 10px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 14px 30px -18px var(--shadow);
    font-family: var(--sans);
    font-size: 14px;
    line-height: 1.48;
    color: var(--ink-2);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 4px;
  }
  .top-text {
    min-width: 0;
  }
  .nh {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--c);
    margin-bottom: 3px;
  }
  .top .nh {
    margin-bottom: 2px;
  }
  :global(:root[data-theme='light']) .nh {
    color: color-mix(in oklch, var(--c) 86%, var(--ink));
  }
  .nm {
    font-family: var(--serif);
    font-size: 16px;
    color: var(--ink);
    margin-bottom: 1px;
  }
  p {
    margin: 0;
  }
  .none {
    color: var(--ink-3);
    font-style: italic;
  }
  .foot {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    margin-top: 8px;
    font-size: 13px;
    color: var(--ink-3);
  }
  .open {
    font-size: 13px;
    color: var(--ink-2);
    padding: 1px 6px;
    margin: -1px -6px -1px 0;
    border-radius: var(--radius-sm);
  }
  .open:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
</style>
