<script lang="ts">
  import { binder } from '../../stores/binder.svelte';
  import { ta } from '../i18n';
  import { aiTasks, type Proposal } from '../tasks.svelte';

  const list = $derived(aiTasks.proposals);
  const open = $derived(list.filter((p) => p.state === 'open' && !aiTasks.stale(p)));
  const now = (p: Proposal) => binder.find(p.id)?.node.synopsis?.trim() || null;
</script>

<ul class="proposals">
  {#each list as p (p.id)}
    {@const stale = p.state === 'open' && aiTasks.stale(p)}
    <li data-testid="ai-synopsis-proposal" data-id={p.id} data-stale={stale} data-state={p.state}>
      <h3>{p.title}</h3>
      <p class="label">{ta('ai.synopsis.current')}</p>
      <p class="current" class:none={!now(p)}>{now(p) ?? ta('ai.synopsis.none')}</p>
      <p class="label">{ta('ai.synopsis.proposed')}</p>
      <p class="proposed">{p.text}</p>
      {#if stale}
        <p class="note">{ta('ai.synopsis.stale')}</p>
      {:else if p.state === 'used'}
        <p class="note">{ta('ai.synopsis.used')}</p>
      {:else if p.state === 'open'}
        <div class="acts">
          <button type="button" class="use" data-testid="ai-synopsis-proposal-use" onclick={() => void aiTasks.use([p])}>{ta('ai.synopsis.use')}</button>
          <button type="button" class="quiet" data-testid="ai-synopsis-proposal-discard" onclick={() => aiTasks.discard(p)}>{ta('ai.synopsis.discard')}</button>
        </div>
      {/if}
    </li>
  {/each}
</ul>
{#if list.length > 1 && open.length}
  <button type="button" class="use all" data-testid="ai-synopsis-use-all" onclick={() => void aiTasks.use(open)}>{ta('ai.synopsis.useAll')}</button>
{/if}

<style>
  .proposals {
    list-style: none;
    margin: 6px 0 10px;
    padding: 0;
  }
  li {
    padding: 10px 0 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  li[data-state='discarded'] {
    opacity: 0.55;
  }
  h3 {
    margin: 0 0 6px;
    font-weight: 500;
    font-size: 13px;
    color: var(--ink);
  }
  .label {
    margin: 6px 0 2px !important;
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .current,
  .proposed {
    margin: 0 !important;
    font-family: var(--serif);
    font-size: 14px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .current {
    color: var(--ink-2);
  }
  .current.none {
    color: var(--ink-3);
    font-style: italic;
  }
  .proposed {
    color: var(--ink);
  }
  .note {
    margin: 8px 0 0 !important;
    font-size: 12px;
    color: var(--ink-3);
  }
  .acts {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
  .use {
    padding: 4px 12px;
    border: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--akari);
  }
  .use:hover {
    background: var(--bg-raise);
  }
  .all {
    margin: 4px 0 8px;
  }
  .quiet {
    padding: 4px 10px;
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
  }
  .quiet:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  button:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
</style>
