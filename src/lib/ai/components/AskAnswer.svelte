<script lang="ts">
  import { ta } from '../i18n';
  import type { AiCite } from '../ipc';
  import { aiTasks } from '../tasks.svelte';

  let { text, cites }: { text: string; cites: AiCite[] } = $props();

  type Part = { text: string } | { cite: AiCite; k: number };

  const parts = $derived.by((): Part[] => {
    const out: Part[] = [];
    let at = 0;
    const used = new Set<number>();
    for (const m of text.matchAll(/\[(\d+)\]/g)) {
      const k = Number(m[1]);
      const cite = cites[k - 1];
      if (!cite) continue;
      if (m.index! > at) out.push({ text: text.slice(at, m.index) });
      out.push({ cite, k });
      used.add(k);
      at = m.index! + m[0].length;
    }
    if (at < text.length) out.push({ text: text.slice(at) });
    cites.forEach((cite, i) => {
      if (!used.has(i + 1)) out.push({ text: ' ' }, { cite, k: i + 1 });
    });
    return out;
  });
</script>

<div class="answer" data-testid="ai-ask-answer">
  {#each parts as part, i (i)}
    {#if 'cite' in part}
      <button
        type="button"
        class="cite"
        class:lost={!part.cite.found}
        data-testid="ai-ask-cite"
        data-doc={part.cite.doc}
        data-found={part.cite.found}
        aria-label={ta('ai.ask.cite', { k: part.k, title: aiTasks.title(part.cite.doc), quote: part.cite.quote })}
        title={part.cite.found ? `${aiTasks.title(part.cite.doc)}: “${part.cite.quote}”` : `${aiTasks.title(part.cite.doc)}: ${ta('ai.ask.citeNotFound')}`}
        onclick={() => void aiTasks.openCite(part.cite)}>{part.k}</button
      >
    {:else}{part.text}{/if}
  {/each}
</div>

<style>
  .answer {
    margin: 4px 0 10px;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.6;
    color: var(--ink);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .cite {
    display: inline-block;
    min-width: 18px;
    padding: 0 4px;
    margin: 0 1px;
    border-radius: var(--radius-sm);
    font-family: var(--sans);
    font-size: 11px;
    line-height: 16px;
    vertical-align: 2px;
    color: var(--akari);
    background: color-mix(in oklch, var(--akari) 12%, transparent);
  }
  .cite.lost {
    color: var(--ink-3);
    background: var(--bg-raise);
  }
  .cite:hover {
    background: color-mix(in oklch, var(--akari) 22%, transparent);
  }
  .cite:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
</style>
