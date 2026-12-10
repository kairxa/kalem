<script lang="ts">
  import { tick } from 'svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import type { SelectOption } from '../ui/select';

  interface Props {
    value: string;
    options: () => SelectOption[];
    shown: string;
    onchange: (value: string) => void;
    testid: string;
    label: string;
    class?: string;
  }

  let { value, options, shown, onchange, testid, label, class: cls = '' }: Props = $props();
  const uid = $props.id();
  let live = $state(false);
  let host = $state<HTMLElement>();

  async function wake() {
    live = true;
    await tick();
    const trigger = host?.querySelector<HTMLButtonElement>('[role="combobox"]');
    trigger?.focus();
    trigger?.click();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter' || e.key === ' ' || e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      void wake();
    }
  }
</script>

<span class="lazy" bind:this={host}>
  {#if live}
    <Select {value} options={options()} {onchange} {testid} {label} width="auto" class="lazy-select {cls}" />
  {:else}
    <button type="button" class="trigger {cls}" role="combobox" aria-haspopup="listbox" aria-expanded="false" aria-controls="{uid}-lb" aria-label={label} data-testid={testid} data-value={value} onclick={() => void wake()} {onkeydown}>
      <span class="val">{shown}</span>
      <span class="chev" aria-hidden="true"><Icon name="chev" size={12} /></span>
    </button>
  {/if}
</span>

<style>
  .lazy {
    display: inline-flex;
    min-width: 0;
    max-width: 100%;
  }
  .trigger,
  .lazy :global(.lazy-select) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    padding: 3px 6px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    color: var(--ink-2);
    font: inherit;
    font-size: 13px;
    line-height: 1.3;
    text-align: left;
    cursor: pointer;
  }
  .trigger:hover,
  .lazy :global(.lazy-select:hover) {
    border-color: var(--line-soft);
    color: var(--ink);
  }
  .trigger:focus-visible {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .val {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chev {
    display: grid;
    flex: none;
    color: var(--ink-3);
    transform: rotate(90deg);
  }
</style>
