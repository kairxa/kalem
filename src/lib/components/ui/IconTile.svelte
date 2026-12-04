<script lang="ts">
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';

  let { icon, tint, size = 'row' }: { icon: IconName; tint: string; size?: 'row' | 'spine' } = $props();
</script>

<span class="ico tile c-{tint} {size}" data-tint={tint} data-icon={icon}><Icon name={icon} size={size === 'spine' ? 15 : 13} /></span>

<style>
  .ico {
    display: grid;
    place-items: center;
    flex: none;
    color: var(--c, var(--ink-2));
    background: color-mix(in oklch, var(--c, var(--ink-2)) 15%, transparent);
    transition:
      color 0.2s,
      background-color 0.2s;
  }
  .row {
    width: 20px;
    height: 20px;
    border-radius: 5px;
  }
  .spine {
    width: 26px;
    height: 26px;
    border-radius: 7px;
  }
</style>
