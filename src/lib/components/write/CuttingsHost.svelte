<script lang="ts">
  import type { Component } from 'svelte';
  import { cuttings } from '../../stores/cuttings.svelte';

  let { deskWidth = 0, shown = true }: { deskWidth?: number; shown?: boolean } = $props();

  let Drawer = $state<Component | null>(null);
  let loading = false;

  $effect(() => {
    if (deskWidth > 0) cuttings.setDeskWidth(deskWidth);
  });

  $effect(() => {
    const visible = shown && cuttings.active;
    if (visible) cuttings.setVisibleOnScreen(true);
    return () => {
      if (visible) cuttings.setVisibleOnScreen(false);
    };
  });

  $effect(() => {
    if (shown && cuttings.active && !Drawer && !loading) {
      loading = true;
      void import('./CuttingsDrawer.svelte')
        .then((m) => {
          Drawer = m.default;
        })
        .catch(() => {})
        .finally(() => {
          loading = false;
        });
    }
  });
</script>

{#if shown && cuttings.active && Drawer}
  <Drawer />
{/if}
