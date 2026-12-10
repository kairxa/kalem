<script lang="ts">
  import { t } from '../../i18n';
  import type { PlotlineDef } from '../../ipc';
  import type { FieldKey } from './FieldControl.svelte';

  let {
    plotlines,
    value,
    label,
    labelledby,
    testid = 'inspector-plotline',
    ontoggle,
    onkey,
  }: {
    plotlines: readonly PlotlineDef[];
    value: readonly string[];
    label?: string;
    labelledby?: string;
    testid?: string;
    ontoggle: (id: string) => void;
    onkey?: (key: FieldKey) => void;
  } = $props();

  const chips = $derived([
    ...plotlines.map((p) => ({ id: p.id, name: p.name || p.id })),
    ...value.filter((id) => !plotlines.some((p) => p.id === id)).map((id) => ({ id, name: id })),
  ]);

  function onkeydown(e: KeyboardEvent) {
    if (!onkey) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onkey('escape');
    } else if (e.key === 'Tab') {
      e.preventDefault();
      onkey(e.shiftKey ? 'shift-tab' : 'tab');
    }
  }
</script>

<div class="chips" role="group" aria-label={label} aria-labelledby={labelledby}>
  {#each chips as chip (chip.id)}
    <button
      type="button"
      class="chip"
      aria-pressed={value.includes(chip.id)}
      data-id={chip.id}
      data-testid={testid || undefined}
      onclick={() => ontoggle(chip.id)}
      {onkeydown}>{chip.name}</button
    >
  {:else}
    <span class="none">{t('inspector.noPlotlines')}</span>
  {/each}
</div>

<style>
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 2px 0;
  }
  .chip {
    padding: 1px 9px;
    border: 1px solid var(--line);
    border-radius: var(--radius-pill);
    font-size: 13px;
    color: var(--ink-3);
    transition:
      color 0.2s,
      border-color 0.2s,
      background-color 0.2s;
  }
  .chip:hover {
    color: var(--ink-2);
    border-color: var(--ink-3);
  }
  .chip[aria-pressed='true'] {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    background: color-mix(in oklch, var(--akari) 10%, transparent);
  }
  .chip:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .none {
    font-size: 13px;
    color: var(--ink-3);
  }
  @media (prefers-reduced-motion: reduce) {
    .chip {
      transition: none;
    }
  }
</style>
