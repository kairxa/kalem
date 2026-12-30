<script lang="ts">
  import { furiganaPopover } from '../../stores/furiganaPopover.svelte';

  let PopoverComp: (typeof import('./FuriganaPopover.svelte'))['default'] | null = $state(null);

  $effect(() => {
    if (furiganaPopover.target && !PopoverComp) {
      void import('./FuriganaPopover.svelte').then((m) => {
        PopoverComp = m.default;
      });
    }
  });
</script>

{#if furiganaPopover.target && PopoverComp}
  <PopoverComp target={furiganaPopover.target} />
{/if}
