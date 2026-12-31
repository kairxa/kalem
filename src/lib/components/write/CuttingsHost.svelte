<script lang="ts">
  import type { Component } from 'svelte';
  import { cuttings } from '../../stores/cuttings.svelte';
  import { ui } from '../../stores/ui.svelte';

  let { deskWidth = 0, shown = true, overlay = false }: { deskWidth?: number; shown?: boolean; overlay?: boolean } = $props();

  let Drawer = $state<Component<{ overlay?: boolean }> | null>(null);
  let activeLoad: Promise<unknown> | null = null;

  $effect(() => {
    if (deskWidth > 0) cuttings.setDeskWidth(deskWidth);
  });

  $effect(() => {
    if (!(shown && cuttings.active)) return;
    return cuttings.acquireVisibleOnScreen();
  });

  $effect(() => {
    if (!shown || !cuttings.active) {
      activeLoad = null;
      return;
    }
    if (!Drawer && !activeLoad) {
      const p = import('./CuttingsDrawer.svelte')
        .then((m) => {
          Drawer = m.default;
        })
        .catch((e) => {
          if (activeLoad === p && shown && cuttings.active && !Drawer) {
            cuttings.close();
            ui.report(e);
          }
        })
        .finally(() => {
          if (activeLoad === p) activeLoad = null;
        });
      activeLoad = p;
    }
  });
</script>

{#if shown && cuttings.active && Drawer}
  <Drawer {overlay} />
{/if}
