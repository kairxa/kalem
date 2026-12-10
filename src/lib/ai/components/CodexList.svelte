<script lang="ts">
  import { codex } from '../../stores/codex.svelte';
  import { formatInt } from '../format';
  import { ta } from '../i18n';
  import { aiTasks } from '../tasks.svelte';

  const list = $derived(aiTasks.candidates);
</script>

{#if aiTasks.noMemory}
  <button type="button" class="quiet memory" data-testid="ai-memory-needed" onclick={() => aiTasks.openMemorySheet()}>{ta('ai.memory.needed')}</button>
{:else}
  <p class="dim">{list.length ? ta('ai.codex.lead') : ta('ai.codex.none')}</p>
  <ul class="names">
    {#each list as c (c.name)}
      {@const idea = aiTasks.idea(c.name)}
      {@const of = idea?.of ? codex.find(idea.of) : null}
      <li data-testid="ai-codex-suggestion" data-name={c.name} data-kind={idea?.kind ?? ''} data-of={of?.id ?? ''} data-scenes={c.scenes}>
        <p class="name">{c.name} <span class="dim">{ta('ai.codex.scenes', { n: formatInt(c.scenes) })}</span></p>
        {#if c.snippet}<p class="snippet">{c.snippet}</p>{/if}
        <div class="acts">
          <button type="button" class="use" data-testid="ai-codex-suggestion-create" onclick={() => void aiTasks.create(c)}>
            {idea && !of ? ta('ai.codex.createAs', { kind: codex.labelFor(idea.kind) }) : ta('ai.codex.create')}
          </button>
          {#if of}
            <button type="button" class="use" data-testid="ai-codex-suggestion-alias" onclick={() => void aiTasks.alias(c)}>{ta('ai.codex.alias', { title: of.title })}</button>
          {/if}
          <button type="button" class="quiet" data-testid="ai-codex-suggestion-dismiss" onclick={() => void aiTasks.dismiss(c)}>{ta('ai.codex.dismiss')}</button>
        </div>
      </li>
    {/each}
  </ul>
  {#if list.length && !aiTasks.ideas.length}
    <button type="button" class="quiet ask" data-testid="ai-codex-ask" onclick={() => void aiTasks.askModel()}>{ta('ai.codex.ask')}</button>
  {/if}
{/if}

<style>
  .names {
    list-style: none;
    margin: 6px 0 10px;
    padding: 0;
  }
  li {
    padding: 8px 0 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  .name {
    margin: 0 0 2px !important;
    font-family: var(--serif);
    font-size: 15px;
    color: var(--ink);
  }
  .snippet {
    margin: 0 0 6px !important;
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  .dim {
    color: var(--ink-3);
    font-family: var(--sans);
    font-size: 12px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .use {
    padding: 3px 10px;
    border: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--akari);
  }
  .use:hover {
    background: var(--bg-raise);
  }
  .quiet {
    padding: 3px 8px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .quiet:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .ask {
    padding: 3px 10px;
    border: 1px solid var(--line);
  }
  .memory,
  .ask {
    display: block;
    margin: 4px 0 10px;
    font-size: 13px;
    text-align: left;
  }
  button:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
</style>
