<script lang="ts">
  import { tick } from 'svelte';
  import { setTypewriterScroll, setVeilMode } from '../../editor/setup';
  import { drafting } from '../../stores/drafting.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { sprint } from '../../stores/sprint.svelte';
  import { ui } from '../../stores/ui.svelte';

  let {
    inert = false,
    onrestore,
  }: {
    inert?: boolean;
    onrestore: (el: HTMLElement | null) => void;
  } = $props();

  let quoteCardShown = $state(false);
  let sprintShown = $state(false);
  let cachedQuoteCard: Promise<typeof import('./QuoteCardModal.svelte')> | null = null;
  let cachedSprint: Promise<typeof import('./SprintHost.svelte')> | null = null;

  function loadQuoteCard(): Promise<typeof import('./QuoteCardModal.svelte')> {
    return (cachedQuoteCard ??= import('./QuoteCardModal.svelte').catch((e) => {
      cachedQuoteCard = null;
      const opener = ui.quoteCardOpener;
      quoteCardShown = false;
      ui.closeQuoteCard();
      ui.report(e);
      onrestore(opener);
      throw e;
    }));
  }

  function loadSprintHost(): Promise<typeof import('./SprintHost.svelte')> {
    return (cachedSprint ??= import('./SprintHost.svelte').catch((e) => {
      cachedSprint = null;
      sprintShown = false;
      ui.sprintPopoverOpen = false;
      ui.report(e);
      throw e;
    }));
  }

  function closeQuoteCard(): void {
    const opener = ui.quoteCardOpener;
    ui.closeQuoteCard();
    void tick().then(() => onrestore(opener));
  }

  $effect.pre(() => {
    if (ui.quoteCardOpen) quoteCardShown = true;
    if (ui.sprintPopoverOpen || sprint.status !== 'idle') sprintShown = true;
  });

  $effect(() => {
    void sprint.status;
    setVeilMode(ui.focus && drafting.veilActive ? settings.veilScope : null);
  });

  $effect(() => {
    setTypewriterScroll(settings.typewriterScroll);
  });
</script>

{#if sprintShown}
  {#await loadSprintHost() then mod}
    <mod.default {inert} />
  {:catch}{/await}
{/if}
{#if quoteCardShown}
  {#await loadQuoteCard() then mod}
    <mod.default open={ui.quoteCardOpen} onclose={closeQuoteCard} />
  {:catch}{/await}
{/if}
