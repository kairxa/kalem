<script lang="ts">
  import { untrack } from 'svelte';
  import { mobile } from '../../mobile/hooks.svelte';
  import { deskDock } from '../../stores/deskDock.svelte';
  import {
    KEEP_BESIDE_DEFAULT_NEED,
    KEEP_BESIDE_PANE_MAX,
    KEEP_BESIDE_PANE_MIN,
    KEEP_BESIDE_TEXT_MIN,
    KEEP_BESIDE_GUTTER,
    keepBeside,
  } from '../../stores/keepBeside.svelte';
  import { settings } from '../../stores/settings.svelte';

  let {
    shown,
    width,
    fullW,
  }: {
    shown: boolean;
    width: number;
    fullW: number;
  } = $props();

  let Pane = $state<(typeof import('./KeepBesidePane.svelte'))['default'] | null>(null);
  let foldedForPin = -1;

  const maxWidth = $derived(
    Math.max(
      KEEP_BESIDE_PANE_MIN,
      Math.min(KEEP_BESIDE_PANE_MAX, fullW - (KEEP_BESIDE_TEXT_MIN + KEEP_BESIDE_GUTTER)),
    ),
  );

  $effect(() => {
    if (!shown) return;
    if (!Pane) {
      void import('./KeepBesidePane.svelte')
        .then((m) => {
          Pane = m.default;
        })
        .catch(() => {});
    }
  });

  $effect(() => {
    const active = keepBeside.active;
    const pinSeq = keepBeside.pinSeq;
    const w = fullW;
    if (!active) {
      foldedForPin = -1;
      return;
    }
    if (mobile.isCompact || w <= 0 || foldedForPin === pinSeq) return;
    foldedForPin = pinSeq;
    untrack(() => {
      if ((settings.contentsOpen || deskDock.hasFoldedContents) && w < KEEP_BESIDE_DEFAULT_NEED && w + 300 >= KEEP_BESIDE_DEFAULT_NEED) {
        deskDock.holdContentsFold('keepBeside');
      }
    });
  });

  $effect(() => {
    if (settings.contentsOpen) {
      untrack(() => deskDock.userOpenedContents());
    }
  });

  $effect(() => {
    keepBeside.deskWidth = fullW;
  });
</script>

{#if shown && Pane}
  <Pane {width} {maxWidth} />
{/if}
